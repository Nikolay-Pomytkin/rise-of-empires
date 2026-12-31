//! Crown settings, shared between the title screen and the paused match.
//! Only the controls scroll. Navigation and Done stay within reach.

mod controls;
mod frame;
mod keys_page;

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiTextureHandle};
use egui::{pos2, vec2, Color32, Rect, TextureId};

use super::{fullscreen, theme};
use crate::game_state::GameState;
use crate::keys::Action;
use crate::save_load::AUTOSAVE_MINUTES;
use crate::settings::{
    FogStyle, FrameLimit, HealthBars, HudLayout, MarkerStyle, RenderScale, Settings, SettingsMenu,
};
use crate::sound::{AudioPreview, Sample};
use controls::Rows;

const GOLD: Color32 = Color32::from_rgb(227, 182, 104);
const PALE: Color32 = Color32::from_rgb(255, 225, 166);
const TEXT: Color32 = Color32::from_rgb(246, 235, 215);
const CAPTION: Color32 = Color32::from_rgb(186, 195, 201);
const LINE: Color32 = Color32::from_rgba_premultiplied(32, 26, 18, 38);

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Page {
    #[default]
    Graphics,
    Interface,
    Audio,
    Gameplay,
    Keys,
    Privacy,
}

impl Page {
    const ALL: [Self; 6] = [
        Self::Graphics,
        Self::Interface,
        Self::Audio,
        Self::Gameplay,
        Self::Keys,
        Self::Privacy,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Graphics => "Graphics",
            Self::Interface => "Interface",
            Self::Audio => "Audio",
            Self::Gameplay => "Gameplay",
            Self::Keys => "Keys",
            Self::Privacy => "Privacy",
        }
    }

    /// Its icon on the painted sheet. The keys have one drawn instead.
    fn icon(self) -> Option<usize> {
        match self {
            Self::Graphics => Some(0),
            Self::Interface => Some(1),
            Self::Audio => Some(2),
            Self::Gameplay => Some(3),
            Self::Keys => None,
            Self::Privacy => Some(4),
        }
    }

    fn controls(
        self,
        rows: &mut Rows,
        s: &mut Settings,
        preview: &mut AudioPreview,
        asking: &mut keys_page::Asking,
        desktop: bool,
    ) {
        match self {
            Self::Graphics => {
                if desktop {
                    rows.section("DISPLAY");
                } else {
                    // Escape, the corner button and F11 can all change this while
                    // Settings is open. Only the desktop window has a preference.
                    let active = fullscreen::is_fullscreen();
                    if rows.browser_display(active, fullscreen::available()) {
                        fullscreen::set_fullscreen(!active);
                    }
                }
                let hint = match s.render_scale {
                    RenderScale::Sharp => "Draw every pixel on the map.",
                    RenderScale::Auto => "Adjust detail as the match runs.",
                    RenderScale::Balanced => "Limit detail on dense displays.",
                    RenderScale::Fast => "Reduce the map’s rendering cost.",
                };
                rows.choices(
                    "Map resolution",
                    hint,
                    &mut s.render_scale,
                    &RenderScale::ALL.map(|scale| (scale.label(), scale)),
                );
                rows.choices(
                    "Frame rate",
                    "",
                    &mut s.frame_limit,
                    &FrameLimit::ALL.map(|limit| (limit.label(), limit)),
                );
                if desktop {
                    rows.toggle("Fullscreen", "", &mut s.fullscreen);
                }
                rows.section("WORLD");
                rows.paired_toggles(
                    ("Reduce interface motion", &mut s.reduce_motion),
                    ("Scenery and building effects", &mut s.scenery),
                );
                rows.toggle(
                    "Day and night cycle",
                    "Turn off for steady afternoon light.",
                    &mut s.day_night_cycle,
                );
                rows.fog(&mut s.fog_style);
            }
            Self::Interface => {
                rows.section("LAYOUT AND SCALE");
                let hint = match s.hud_layout {
                    HudLayout::Crown => "Floating panels with the minimap on the right.",
                    HudLayout::Classic => "One bar with the minimap between the panels.",
                };
                rows.choices(
                    "HUD layout",
                    hint,
                    &mut s.hud_layout,
                    &[("Crown", HudLayout::Crown), ("Classic", HudLayout::Classic)],
                );
                rows.choices(
                    "Interface size",
                    "",
                    &mut s.ui_scale,
                    &[("Small", 0.9), ("Normal", 1.), ("Large", 1.2)],
                );
                for (label, value) in [
                    ("Command panel", &mut s.command_panel_size),
                    ("Minimap", &mut s.minimap_size),
                    ("Selection panel", &mut s.selection_panel_size),
                ] {
                    rows.choices(label, "", value, &Settings::PANEL_SIZES);
                }
                rows.section("ON THE MAP");
                let hint = match s.health_bars {
                    HealthBars::Always => "Show all unit and building health bars.",
                    HealthBars::Damaged => "Show damaged, selected and hovered targets.",
                    HealthBars::Selected => "Show selected and hovered targets.",
                };
                rows.choices(
                    "Health bars",
                    hint,
                    &mut s.health_bars,
                    &HealthBars::ALL.map(|mode| (mode.label(), mode)),
                );
                rows.marker(&mut s.move_marker);
                let hint = format!("Press {} during a match.", s.keys.name(Action::Debug));
                rows.toggle("Debug readout", &hint, &mut s.show_debug);
            }
            Self::Audio => {
                rows.section("VOLUME");
                rows.toggle(
                    "Mute all",
                    "Keep your volume levels while muted.",
                    &mut s.muted,
                );
                let any = s.music_volume > 0. || s.effects_volume > 0. || s.ambience_volume > 0.;
                rows.volume(
                    "Master",
                    "All channels combined.",
                    &mut s.master_volume,
                    Sample::Master,
                    !s.muted && any,
                    preview,
                );
                rows.section("CHANNELS");
                for (channel, label, hint, volume) in [
                    (
                        Sample::Music,
                        "Music",
                        "Menu and match themes.",
                        &mut s.music_volume,
                    ),
                    (
                        Sample::Effects,
                        "Effects",
                        "Units, combat, alerts and controls.",
                        &mut s.effects_volume,
                    ),
                    (
                        Sample::Ambience,
                        "Ambience",
                        "Work, birds, wind and water.",
                        &mut s.ambience_volume,
                    ),
                ] {
                    rows.volume(
                        label,
                        hint,
                        volume,
                        channel,
                        !s.muted && s.master_volume > 0.,
                        preview,
                    );
                }
            }
            Self::Gameplay => {
                rows.section("CAMERA");
                rows.toggle(
                    "Edge scrolling",
                    "Pan when the pointer reaches the edge of the screen.",
                    &mut s.edge_pan,
                );
                rows.speed(&mut s.pan_speed);
                rows.section("DURING A MATCH");
                rows.toggle(
                    "Autosave",
                    &format!(
                        "Replace the quick save every {AUTOSAVE_MINUTES} minutes in single player."
                    ),
                    &mut s.autosave,
                );
                rows.toggle(
                    "Tips at match start",
                    "Show a tip in new matches. Multiplayer keeps running.",
                    &mut s.show_tips,
                );
                rows.toggle(
                    "Hints during a match",
                    "Show a hint the first time a situation comes up.",
                    &mut s.show_hints,
                );
            }
            Self::Keys => rows.keys(&mut s.keys, asking),
            Self::Privacy => {
                rows.section("MATCH DATA");
                rows.toggle("Usage reports", "Share which mode is open, even in the background, plus match activity, crashes and tutorial progress. No names or typed text.", &mut s.share_usage);
                rows.toggle("Match history", "Add single-player matches to your private profile history alongside multiplayer matches.", &mut s.match_history);
                if desktop {
                    rows.section("DESKTOP APP");
                    rows.toggle(
                        "Check for updates",
                        "Check for a new version when you start the game.",
                        &mut s.check_for_updates,
                    );
                    #[cfg(all(feature = "native-updater", not(target_arch = "wasm32")))]
                    if crate::update::managed::enabled() && s.check_for_updates {
                        rows.toggle(
                            "Download updates automatically",
                            "Download in the background. You choose when to restart.",
                            &mut s.auto_download_updates,
                        );
                    }
                }
            }
        }
    }
}

#[derive(Default, Clone, Copy)]
struct Art {
    frame: Option<TextureId>,
    sheet: Option<TextureId>,
}

impl Art {
    fn sprite(&self, p: &egui::Painter, dst: Rect, src: Rect, tint: Color32) {
        if let Some(texture) = self.sheet {
            let uv = egui::emath::RectTransform::from_to(
                Rect::from_min_size(egui::Pos2::ZERO, vec2(672., 128.)),
                Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
            );
            p.image(texture, dst, uv.transform_rect(src), tint);
        }
    }

    fn icon(&self, p: &egui::Painter, index: usize, dst: Rect, tint: Color32) {
        self.sprite(
            p,
            dst,
            Rect::from_min_size(pos2(4. + index as f32 * 32., 100.), vec2(24., 24.)),
            tint,
        );
    }
}

#[derive(Default)]
pub(super) struct Panel {
    page: Page,
    sheets: Option<[Handle<Image>; 2]>,
    asking: keys_page::Asking,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn ui_settings_menu(
    mut contexts: EguiContexts,
    mut menu: ResMut<SettingsMenu>,
    mut settings: ResMut<Settings>,
    keyboard: Res<ButtonInput<KeyCode>>,
    state: Res<State<GameState>>,
    server: Res<AssetServer>,
    images: Res<Assets<Image>>,
    mut panel: Local<Panel>,
    mut telemetry: ResMut<crate::telemetry::Telemetry>,
    mut preview: ResMut<AudioPreview>,
) {
    if !menu.open {
        return;
    }
    let sheets = panel.sheets.get_or_insert_with(|| {
        [
            server.load("menu/pause.png"),
            server.load("menu/settings.webp"),
        ]
    });
    let [frame, sheet] = sheets.each_ref().map(|handle| {
        images
            .contains(handle.id())
            .then(|| contexts.add_image(EguiTextureHandle::Weak(handle.id())))
    });
    let Ok(ctx) = contexts.ctx_mut() else { return };
    // Only changing Settings should cause a save. Browsing pages and listening
    // to samples are transient, even with immediate application of changes.
    let mut edited = settings.clone();
    // A key pressed for an action is no more than that: Esc keeps the menu
    // open, and Tab and the arrows stay where they are.
    let asked = panel.asking.about.is_some();
    if asked {
        for &key in keyboard.get_just_pressed() {
            panel.asking.answer(&mut edited.keys, key);
        }
        keys_page::swallow(ctx);
    }
    let close = panel.show(
        ctx,
        Art { frame, sheet },
        &mut edited,
        &mut preview,
        *state.get() == GameState::Paused,
        !cfg!(target_arch = "wasm32"),
    );
    if edited != *settings {
        if settings.share_usage && !edited.share_usage {
            edited.install_id = None;
            telemetry.hush();
        }
        *settings = edited;
    }
    if close || keyboard.just_pressed(KeyCode::Escape) && !asked {
        preview.stop();
        panel.asking = default();
        menu.open = false;
    }
}

#[cfg(test)]
mod tests;
