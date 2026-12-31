//! The two ways to play the ruler already rolled for Quick Battle.
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiTextureHandle};
use egui::{vec2, Color32, Rect, StrokeKind, TextureId};

use super::{Action, Layout, UPDATE_BOTTOM, UPDATE_BUTTON_SIZE};
use crate::game_state::GameSetupData;
use crate::ui::{
    play_menu::frame::{self, Canvas},
    theme::{self, palette::*},
};

#[derive(SystemParam)]
pub(in crate::ui) struct Featured<'w> {
    pub(super) empires: Option<Res<'w, sim::EmpireData>>,
    art: Option<Res<'w, crate::render::ArtAssets>>,
    campaign: ResMut<'w, crate::conquest::Conquest>,
}

impl Featured<'_> {
    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        menu: &Layout,
        contexts: &mut EguiContexts,
        images: &Assets<Image>,
        setup: &mut GameSetupData,
    ) -> Option<Action> {
        let canvas = layout(menu, ctx.viewport_rect())?;
        let empires = self.empires.as_deref()?;
        let roll = setup.quick_roll(empires);
        let ruler = roll.ruler()?;
        let (empire, leader) = empires.get_leader(&ruler.leader)?;
        let portrait = self
            .art
            .as_ref()
            .and_then(|art| art.leader_portrait(&leader.id))
            .filter(|image| images.contains(image.id()))
            .map(|image| contexts.add_image(EguiTextureHandle::Weak(image.id())));
        match card(ctx, canvas, &leader.name, &empire.name, portrait)? {
            Pick::Cycle(by) => {
                roll.cycle(by);
                None
            }
            Pick::Campaign => {
                self.campaign.preset(ruler);
                Some(Action::Campaign)
            }
            Pick::QuickBattle => Some(Action::QuickBattle),
        }
    }
}

const SIZE: egui::Vec2 = vec2(376., 286.);

/// Reserve the notice even while the release check is pending. Neither its
/// arrival nor the changing painting should move a target under the pointer.
fn layout(menu: &Layout, screen: Rect) -> Option<Canvas> {
    let scale = (screen.height() / 980.).clamp(0.82, 1.2);
    let notice = UPDATE_BUTTON_SIZE.y;
    #[cfg(all(feature = "native-updater", not(target_arch = "wasm32")))]
    let notice = if crate::update::managed::enabled() {
        178.
    } else {
        notice
    };
    let bottom = UPDATE_BOTTOM + notice + 16. * scale;
    let origin = screen.right_bottom() - vec2(38. * scale, bottom) - SIZE * scale;
    // Leave some of the painting between the two controls.
    (origin.x >= menu.rail.right() + 160. * scale && screen.height() >= 540.)
        .then_some(Canvas { origin, scale })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pick {
    Cycle(isize),
    Campaign,
    QuickBattle,
}

fn card(
    ctx: &egui::Context,
    c: Canvas,
    name: &str,
    empire: &str,
    portrait: Option<TextureId>,
) -> Option<Pick> {
    egui::Area::new(egui::Id::new("featured_ruler"))
        .fixed_pos(c.origin)
        .movable(false)
        .constrain(false)
        .fade_in(false)
        .show(ctx, |ui| {
            let s = c.scale;
            let panel = c.at(0., 0., SIZE.x, SIZE.y);
            ui.set_min_size(panel.size());
            let p = ui.painter();
            p.rect(
                panel,
                5.,
                INK_DEEP.gamma_multiply(0.95),
                (1., GOLD_DIM),
                StrokeKind::Inside,
            );
            p.rect(
                panel.shrink(6. * s),
                2.,
                INK.gamma_multiply(0.65),
                (1., GOLD.gamma_multiply(0.6)),
                StrokeKind::Inside,
            );
            let center = panel.center_top() + vec2(0., 84. * s);
            theme::paint_medallion(p, center, 54. * s, portrait, true);
            frame::title(
                ui,
                c.at(18., 151., 340., 33.),
                name,
                25. * s,
                GOLD_BRIGHT,
                true,
            );
            frame::notice(ui, c.at(18., 184., 340., 23.), empire, 17. * s);

            // Space and horizontal arrows always belong to the gallery.
            let enter = ctx.current_pass_index() == 0
                && ctx.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::Enter));
            let activated = |response: &egui::Response| {
                response.clicked_by(egui::PointerButton::Primary)
                    || (enter && ui.memory(|m| m.has_focus(response.id)))
            };
            let mut pick = None;
            for (by, label) in [(-1, "Previous ruler"), (1, "Next ruler")] {
                let dx = by as f32;
                let at = center + vec2(dx * 114., 0.) * s;
                let hit = Rect::from_center_size(at, vec2(64., 76.) * s);
                let response = frame::button(ui, hit, label).on_hover_text(label);
                let hot = response.hovered() || response.has_focus();
                if hot {
                    p.circle_filled(at, 23. * s, GOLD.gamma_multiply(0.14));
                }
                for y in [-10., 10.] {
                    p.line_segment(
                        [at + vec2(dx * 4., 0.) * s, at + vec2(-dx * 5., y) * s],
                        (2.3 * s, if hot { Color32::WHITE } else { GOLD_BRIGHT }),
                    );
                }
                if activated(&response) {
                    pick = Some(Pick::Cycle(by));
                }
            }
            for (choice, label, x) in [
                (Pick::Campaign, "Campaign", 21.),
                (Pick::QuickBattle, "Quick Battle", 193.),
            ] {
                let rect = c.at(x, 222., 162., 42.);
                // Quick Battle already has a keyboard stop in the left column.
                let response = if choice == Pick::QuickBattle {
                    ui.interact(rect, ui.id().with(label), egui::Sense::CLICK)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                } else {
                    frame::button(ui, rect, label)
                };
                let hot = response.hovered() || response.has_focus();
                frame::paint_action(ui, rect, label, None, false, true, hot);
                if activated(&response) {
                    pick = Some(choice);
                }
            }
            pick
        })
        .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_clears_the_column_and_update_or_stays_out_of_the_way() {
        for (w, h, visible) in [
            (1920., 1080., true),
            (1280., 720., true),
            (840., 560., true),
            (640., 480., false),
            (750., 1024., false),
        ] {
            let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(w, h));
            let menu = Layout::new(screen);
            let canvas = layout(&menu, screen);
            assert_eq!(canvas.is_some(), visible);
            if let Some(c) = canvas {
                let panel = c.at(0., 0., SIZE.x, SIZE.y);
                assert!(screen.contains_rect(panel));
                assert!(!panel.intersects(menu.rail));
                assert!(panel.bottom() < h - UPDATE_BOTTOM - UPDATE_BUTTON_SIZE.y);
            }
        }
    }

    #[test]
    fn tab_reaches_the_new_controls_once_and_arrows_still_belong_to_the_menu() {
        use egui::Key::*;
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(1280., 720.));
        let menu = Layout::new(screen);
        let c = layout(&menu, screen).unwrap();
        let mut selected = Action::Play;
        let mut key = |key| {
            ctx.begin_pass(egui::RawInput {
                screen_rect: Some(screen),
                // The native capture harness injects real key events with
                // no focused OS window.
                focused: false,
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: default(),
                }],
                ..default()
            });
            let row = menu.choices(&ctx, &mut selected, ("Profile", ""), true);
            let pick = card(&ctx, c, "Tokugawa Ieyasu", "Japanese Shogunate", None);
            ctx.end_pass().drop_without_applying_deltas();
            (row, pick)
        };
        key(H);
        for row in Action::ALL {
            key(Tab);
            assert_eq!(key(Enter), (Some(row), None));
        }
        key(Tab);
        for gallery in [ArrowRight, ArrowLeft, H, Space] {
            assert_eq!(key(gallery), (None, None));
        }
        assert_eq!(key(Enter), (None, Some(Pick::Cycle(-1))));
        key(Tab);
        assert_eq!(key(Enter), (None, Some(Pick::Cycle(1))));
        key(Tab);
        assert_eq!(key(Enter), (None, Some(Pick::Campaign)));
        key(ArrowDown);
        assert_eq!(key(Enter), (Some(Action::Play), None));
    }
}
