//! Keep one painting on screen while Bevy loads its successor. Only the
//! visible pair has strong handles. The current painting can cover the opening wait.
//! A painted tip can request its own 1080p copy while visible.

use bevy::{asset::LoadState, prelude::*};
use bevy_egui::{egui, EguiContexts, EguiTextureHandle};
use egui::{vec2, Color32, Rect};

use super::motion;

const HOLD: f32 = 15.0;
const AUTO_FADE: f32 = 3.0;
const PICK_FADE: f32 = 1.2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::ui) enum Scene {
    Thebes,
    Rome,
    Lantern,
    Harbor,
    Express,
    Terrace,
}

impl Scene {
    const ALL: [Self; 6] = [
        Self::Thebes,
        Self::Rome,
        Self::Lantern,
        Self::Harbor,
        Self::Express,
        Self::Terrace,
    ];

    fn step(self, by: isize) -> Self {
        Self::ALL[(self as isize + by).rem_euclid(Self::ALL.len() as isize) as usize]
    }

    pub(in crate::ui) fn path(self, tier: u32) -> String {
        let name = match self {
            Self::Thebes => "thebes",
            Self::Rome => "rome",
            Self::Lantern => "lantern",
            Self::Harbor => "harbor",
            Self::Express => "express",
            Self::Terrace => "terrace",
        };
        format!("menu/{name}-{tier}.webp")
    }
}

fn resolution(physical: egui::Vec2, web: bool) -> u32 {
    if web || (physical.x <= 1920.0 && physical.y <= 1080.0) {
        1080
    } else if physical.x <= 2560.0 && physical.y <= 1440.0 {
        1440
    } else {
        2160
    }
}

/// Keep the quiet left side under the menu. Crop vertically on ultrawide
/// windows. Scene effects use this same rectangle, including the overhang.
fn cover(screen: Rect) -> Rect {
    let width = screen.width().max(screen.height() * 16.0 / 9.0);
    let size = vec2(width, width * 9.0 / 16.0);
    Rect::from_center_size(screen.left_center() + vec2(width * 0.5, 0.0), size)
}

struct Layer {
    scene: Scene,
    tier: u32,
    image: Handle<Image>,
}

#[derive(Resource)]
pub(in crate::ui) struct Gallery {
    scene: Scene,
    visible: Option<Layer>,
    incoming: Option<Layer>,
    wordmark: Option<Handle<Image>>,
    time: f32,
    held_for: f32,
    fade: f32,
    manual: bool,
    hold: bool,
    paused: bool,
    failed: [bool; Scene::ALL.len()],
}

impl Default for Gallery {
    fn default() -> Self {
        Self {
            scene: Scene::ALL[crate::game_state::random_u64() as usize % Scene::ALL.len()],
            visible: None,
            incoming: None,
            wordmark: None,
            time: 0.0,
            held_for: 0.0,
            fade: 0.0,
            manual: false,
            hold: false,
            paused: false,
            failed: [false; Scene::ALL.len()],
        }
    }
}

const UV: Rect = Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.));

impl Gallery {
    pub(in crate::ui) fn take_painting(&mut self) -> Option<Handle<Image>> {
        self.wordmark = None;
        self.failed.fill(false);
        self.reset_transition();
        let next = self.incoming.take();
        self.visible.take().or(next).map(|layer| layer.image)
    }

    fn reset_transition(&mut self) {
        self.fade = 0.0;
        self.held_for = 0.0;
        self.manual = false;
    }

    fn choose(&mut self, direction: isize, manual: bool) {
        if let Some(scene) = (1..=Scene::ALL.len())
            .map(|n| self.scene.step(n as isize * direction))
            .find(|s| !self.failed[*s as usize])
        {
            self.scene = scene;
            self.manual = manual;
            self.held_for = 0.0;
        }
    }

    pub(super) fn controls(&mut self, input: &egui::InputState) {
        if input.key_pressed(egui::Key::ArrowLeft) {
            self.choose(-1, true);
        }
        if input.key_pressed(egui::Key::ArrowRight) {
            self.choose(1, true);
        }
        if input.key_pressed(egui::Key::H) {
            self.hold = !self.hold;
            self.held_for = 0.0;
            if self.hold && !self.manual && self.fade == 0.0 {
                if let Some(layer) = &self.visible {
                    self.scene = layer.scene;
                }
            }
        }
        if input.key_pressed(egui::Key::Space) {
            self.paused = !self.paused;
        }
    }

    fn clock(&mut self, dt: f32) {
        if self.paused {
            return;
        }
        self.time += dt;
        if !self.hold && self.incoming.is_none() && self.visible.is_some() {
            self.held_for += dt;
            if self.held_for >= HOLD {
                self.choose(1, false);
            }
        }
    }

    fn request(&mut self, server: &AssetServer, tier: u32) {
        // A rapid sequence of key presses can replace a pending download.
        // Once blending starts, finish that transition before changing layers.
        if self.fade > 0.0 {
            return;
        }
        let wanted = |layer: &Layer| layer.scene == self.scene && layer.tier == tier;
        if self.visible.as_ref().is_some_and(wanted) || self.failed[self.scene as usize] {
            self.incoming = None;
        } else if !self.incoming.as_ref().is_some_and(wanted) {
            self.incoming = Some(Layer {
                scene: self.scene,
                tier,
                image: server.load(self.scene.path(tier)),
            });
        }
    }

    fn advance_ready(&mut self, dt: f32) {
        let Some(next) = &self.incoming else { return };
        if self
            .visible
            .as_ref()
            .is_none_or(|old| old.scene == next.scene)
        {
            // First load or a DPI change. Keep the clock on a resize.
            self.visible = self.incoming.take();
            return;
        }
        if self.paused && !self.manual {
            return;
        }
        let queued = next.scene != self.scene;
        let duration = if queued {
            0.2
        } else if self.manual {
            PICK_FADE
        } else {
            AUTO_FADE
        };
        self.fade += dt / duration;
        if self.fade >= 1.0 || self.paused {
            self.visible = self.incoming.take();
            self.reset_transition();
            self.manual = queued;
        }
    }

    /// Borrow the current scene for the first-run invitation without
    /// requesting a second painting or retaining it beyond the menu.
    pub(super) fn banner(&self, contexts: &mut EguiContexts) -> (Scene, Option<egui::TextureId>) {
        let Some(layer) = self.visible.as_ref() else {
            return (self.scene, None);
        };
        (
            layer.scene,
            Some(contexts.add_image(EguiTextureHandle::Weak(layer.image.id()))),
        )
    }

    /// Returns the wordmark texture for the stationary foreground.
    pub(in crate::ui) fn paint(
        &mut self,
        ctx: &egui::Context,
        contexts: &mut EguiContexts,
        server: &AssetServer,
        images: &Assets<Image>,
        dt: f32,
    ) -> Option<egui::TextureId> {
        let screen = ctx.viewport_rect();
        let tier = resolution(
            screen.size() * ctx.pixels_per_point(),
            cfg!(target_arch = "wasm32"),
        );
        let logo = self
            .wordmark
            .get_or_insert_with(|| server.load("menu/wordmark.png"));
        let title = images
            .contains(logo.id())
            .then(|| contexts.add_image(EguiTextureHandle::Weak(logo.id())));
        self.clock(dt);
        self.request(server, tier);
        if let Some(next) = &self.incoming {
            if images.contains(next.image.id()) {
                self.advance_ready(dt);
            } else if matches!(server.load_state(next.image.id()), LoadState::Failed(_)) {
                self.failed[next.scene as usize] = true;
                self.incoming = None;
                self.reset_transition();
                self.choose(1, false);
            }
        }

        let painter = ctx.layer_painter(egui::LayerId::background());
        let rect = cover(screen);
        let mut draw = |layer: &Layer, opacity: f32| {
            let texture = contexts.add_image(EguiTextureHandle::Weak(layer.image.id()));
            painter.image(texture, rect, UV, Color32::WHITE.gamma_multiply(opacity));
            motion::paint(&painter, rect, layer.scene, self.time, opacity);
        };
        if let Some(layer) = &self.visible {
            // Only the incoming image needs alpha. Fading both would expose
            // the clear color at the midpoint and darken the whole screen.
            draw(layer, 1.0);
            if let Some(next) = &self.incoming {
                if self.fade > 0.0 {
                    draw(next, self.fade * self.fade * (3.0 - 2.0 * self.fade));
                }
            }
        } else {
            super::theme::paint_atlas_backdrop(ctx);
        }
        title
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(scene: Scene) -> Layer {
        Layer {
            scene,
            tier: 1080,
            image: Handle::default(),
        }
    }

    #[test]
    fn native_covers_the_physical_window_and_web_stays_at_1080p() {
        for (size, native) in [
            (vec2(1280., 720.), 1080),
            (vec2(1920., 1080.), 1080),
            (vec2(1920., 1200.), 1440),
            (vec2(2560., 1440.), 1440),
            (vec2(3440., 1440.), 2160),
            (vec2(1920., 1080.) * 2., 2160),
            (vec2(5120., 2880.), 2160),
        ] {
            assert_eq!(resolution(size, false), native);
            assert_eq!(resolution(size, true), 1080);
            let screen = Rect::from_min_size(egui::Pos2::ZERO, size);
            let image = cover(screen);
            assert_eq!(image.left(), 0.);
            assert!(image.contains_rect(screen));
            assert!((image.aspect_ratio() - 16. / 9.).abs() < 0.001);
        }
    }

    #[test]
    fn full_cycle_waits_for_decode_and_keeps_the_outgoing_scene_to_the_end() {
        let mut gallery = Gallery {
            scene: Scene::Thebes,
            ..default()
        };
        gallery.clock(30.);
        assert_eq!(gallery.scene, Scene::Thebes);
        gallery.visible = Some(layer(gallery.scene));
        for expected in [
            Scene::Rome,
            Scene::Lantern,
            Scene::Harbor,
            Scene::Express,
            Scene::Terrace,
            Scene::Thebes,
        ] {
            let old = gallery.scene;
            gallery.clock(14.);
            assert_eq!(gallery.scene, old);
            gallery.clock(1.);
            assert_eq!(gallery.scene, expected);
            gallery.incoming = Some(layer(expected));
            gallery.clock(35.); // A slow connection must never skip the requested scene.
            assert_eq!(gallery.scene, expected);
            assert_eq!(gallery.fade, 0.);
            gallery.advance_ready(1.5);
            assert_eq!(gallery.fade, 0.5);
            assert_eq!(gallery.visible.as_ref().unwrap().scene, old);
            gallery.advance_ready(1.5);
            assert_eq!(gallery.visible.as_ref().unwrap().scene, expected);
            assert!(gallery.incoming.is_none());
        }
    }

    #[test]
    fn hold_allows_manual_picks_and_pause_freezes_motion() {
        let mut gallery = Gallery {
            scene: Scene::Thebes,
            visible: Some(layer(Scene::Thebes)),
            hold: true,
            ..default()
        };
        gallery.clock(20.);
        assert_eq!(gallery.scene, Scene::Thebes);
        assert_eq!(gallery.time, 20.);
        gallery.choose(-1, true);
        assert_eq!(gallery.scene, Scene::Terrace);
        gallery.incoming = Some(layer(gallery.scene));
        gallery.advance_ready(0.6);
        assert_eq!(gallery.fade, 0.5);
        gallery.advance_ready(0.6);
        assert!(gallery.incoming.is_none());
        gallery.paused = true;
        gallery.clock(10.);
        assert_eq!(gallery.time, 20.);
        gallery.failed[Scene::Thebes as usize] = true;
        gallery.choose(1, true);
        assert_eq!(gallery.scene, Scene::Rome);
        gallery.incoming = Some(layer(gallery.scene));
        gallery.advance_ready(0.);
        assert_eq!(gallery.visible.unwrap().scene, Scene::Rome);
    }

    #[test]
    fn changing_monitors_does_not_restart_the_hold() {
        let mut gallery = Gallery {
            scene: Scene::Rome,
            visible: Some(layer(Scene::Rome)),
            held_for: 14.,
            ..default()
        };
        gallery.incoming = Some(Layer {
            tier: 2160,
            ..layer(Scene::Rome)
        });
        gallery.advance_ready(0.);
        assert_eq!(gallery.visible.as_ref().unwrap().tier, 2160);
        assert_eq!(gallery.fade, 0.);
        gallery.clock(1.);
        assert_eq!(gallery.scene, Scene::Lantern);
    }
}
