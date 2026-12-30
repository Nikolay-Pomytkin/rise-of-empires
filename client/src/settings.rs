//! Player settings: camera, audio, interface and display preferences.
//!
//! Settings are saved whenever they change: to `settings.ron` in the user's
//! config folder on desktop, and to `localStorage` in the browser. They are
//! presentation only and never reach the sim.

use bevy::prelude::*;
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode};
use bevy_egui::EguiContexts;
use serde::{Deserialize, Serialize};

use crate::camera::CameraSettings;
use crate::keys::{Action, Keys};

/// Camera pan speed at a multiplier of 1.
const BASE_PAN_SPEED: f32 = 900.0;
/// Key for the browser's `localStorage`.
#[cfg(target_arch = "wasm32")]
const STORAGE_KEY: &str = "rise-rts.settings";

/// The treatment of unseen land. All styles share a visibility mask.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum FogStyle {
    #[default]
    Clouds,
    Atlas,
    Shroud,
}

/// Ground feedback on issuing a move order.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum MarkerStyle {
    #[default]
    Compass,
    Ripple,
}

/// Placement of the lower match panels. Both layouts use the Crown top bar.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum HudLayout {
    /// Floating selection and orders on the left, minimap on the right.
    #[default]
    Crown,
    /// A single bar with the minimap between orders and selection.
    Classic,
}

/// When unit and building health bars are drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum HealthBars {
    /// Every unit and building.
    Always,
    /// When hurt, selected or under the cursor.
    #[default]
    Damaged,
    /// When selected or under the cursor.
    Selected,
}

impl HealthBars {
    pub const ALL: [HealthBars; 3] = [
        HealthBars::Always,
        HealthBars::Damaged,
        HealthBars::Selected,
    ];

    pub fn label(self) -> &'static str {
        match self {
            HealthBars::Always => "Always",
            HealthBars::Damaged => "Damaged",
            HealthBars::Selected => "Selection only",
        }
    }

    /// Whether to draw a bar for something at `ratio` health that is
    /// `selected` or `hovered` (under the cursor).
    pub fn shows(self, ratio: f32, selected: bool, hovered: bool) -> bool {
        match self {
            HealthBars::Always => true,
            HealthBars::Damaged => selected || hovered || ratio < 1.0,
            HealthBars::Selected => selected || hovered,
        }
    }
}

/// How many of the display's pixels the map is drawn with. A display with
/// more than one pixel to a point (a laptop's or a phone's, most of all)
/// has several times the pixels to fill every frame, for a picture that is
/// only a little sharper.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum RenderScale {
    /// As many as the machine draws in time, found out as a match goes
    /// (`render::AutoScale`).
    Auto,
    /// Every pixel the display has.
    Sharp,
    /// At most one and a half pixels to a point.
    Balanced,
    /// At most one pixel to a point.
    Fast,
}

impl Default for RenderScale {
    fn default() -> Self {
        Self::default_for(cfg!(target_arch = "wasm32"))
    }
}

impl RenderScale {
    pub const ALL: [RenderScale; 4] = [
        RenderScale::Auto,
        RenderScale::Sharp,
        RenderScale::Balanced,
        RenderScale::Fast,
    ];

    /// What a player starts with. In a `browser` the game finds out for
    /// itself: a page opens on whatever machine there is, drawing through
    /// the browser, and its player has chosen neither. The downloaded game
    /// draws every pixel until told otherwise.
    pub fn default_for(browser: bool) -> Self {
        if browser {
            RenderScale::Auto
        } else {
            RenderScale::Sharp
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            RenderScale::Auto => "Auto",
            RenderScale::Sharp => "Sharp",
            RenderScale::Balanced => "Balanced",
            RenderScale::Fast => "Fast",
        }
    }

    /// The most pixels to a point the map is drawn with, if there is a
    /// limit: `auto` is `render::AutoScale`'s, for when it is left to that.
    pub fn cap(self, auto: f32) -> Option<f32> {
        match self {
            RenderScale::Auto => Some(auto),
            RenderScale::Sharp => None,
            RenderScale::Balanced => Some(1.5),
            RenderScale::Fast => Some(1.0),
        }
    }

    /// The pixels to a point to draw the map with on a display that has
    /// `display_scale` of them, or `None` to draw it with the display's own:
    /// only a display above the cap is drawn with fewer.
    pub fn reduced(self, display_scale: f32, auto: f32) -> Option<f32> {
        let cap = self.cap(auto).filter(|cap| *cap > 0.0)?;
        (display_scale.is_finite() && display_scale > cap + 0.01).then_some(cap)
    }

    /// The size in pixels of the picture the map is drawn into, for a window
    /// of `physical` pixels on a display of `display_scale`, or `None` if it
    /// is drawn straight to the window.
    pub fn picture_size(self, physical: UVec2, display_scale: f32, auto: f32) -> Option<UVec2> {
        let scale = self.reduced(display_scale, auto)?;
        if physical.x == 0 || physical.y == 0 {
            return None;
        }
        let size = (physical.as_vec2() * scale / display_scale).ceil();
        Some(size.as_uvec2().max(UVec2::ONE))
    }
}

/// The most frames a second a match is drawn at (`pacing::update_mode`), on
/// a display that would show more (`pacing::Watched`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum FrameLimit {
    /// Every frame the display shows.
    Display,
    /// As smooth as most displays show, at half the work or less on one
    /// that shows more.
    #[default]
    Sixty,
    Thirty,
}

impl FrameLimit {
    pub const ALL: [FrameLimit; 3] = [FrameLimit::Display, FrameLimit::Sixty, FrameLimit::Thirty];

    pub fn label(self) -> &'static str {
        match self {
            FrameLimit::Display => "Display",
            FrameLimit::Sixty => "60 FPS",
            FrameLimit::Thirty => "30 FPS",
        }
    }

    /// The limit in frames a second, if there is one.
    pub fn fps(self) -> Option<u32> {
        match self {
            FrameLimit::Display => None,
            FrameLimit::Sixty => Some(60),
            FrameLimit::Thirty => Some(30),
        }
    }
}

#[derive(Resource, Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Only a custom start records these. No seed, saved game or online seats.
    pub last_match: Option<LastMatch>,
    /// Pan when the cursor is near the screen's left, right or top edge, or
    /// rests above a lower panel or along the exposed bottom edge.
    pub edge_pan: bool,
    /// Camera pan speed, as a multiple of the default.
    pub pan_speed: f32,
    pub health_bars: HealthBars,
    /// Size of menus and the HUD, as a multiple of the default.
    pub ui_scale: f32,
    /// Borderless fullscreen (desktop only).
    pub fullscreen: bool,
    /// The developer readout in the top-right corner (F3).
    pub show_debug: bool,
    pub hud_layout: HudLayout,
    /// Size of the command panel, as a multiple of the default.
    pub command_panel_size: f32,
    /// Size of the minimap, as a multiple of the default.
    pub minimap_size: f32,
    /// Size of the selection panel, as a multiple of the default.
    pub selection_panel_size: f32,
    /// The name other players see in multiplayer.
    pub player_name: String,
    /// The multiplayer server last connected to; empty for the default.
    pub server_url: String,
    /// Ask at startup whether a newer version is out, and say so on the
    /// main menu (desktop only; see `update.rs`).
    pub check_for_updates: bool,
    /// Opt in to staging verified updates. Restarting always takes a click.
    pub auto_download_updates: bool,
    /// Bring up the tips at the start of a match (`ui::tips`).
    pub show_tips: bool,
    /// The tip the next match opens on: the one after the last seen.
    pub next_tip: usize,
    /// Whether the main menu has offered the tutorial yet: it does once, the
    /// first time the game starts (`ui::tutorial`).
    pub tutorial_offered: bool,
    /// The parts of the tutorial the player has finished, by key: ticked off
    /// in the main menu's list, which goes on with the next.
    pub tutorial_done: Vec<String>,
    /// Bring up a hint when something happens in a match that it explains
    /// (`ui::hints`): stores full, the population cap, the first attack.
    pub show_hints: bool,
    /// The hints already shown, by key: each comes up once, ever.
    pub hints_seen: Vec<String>,
    /// How many of the display's pixels the map is drawn with
    /// (`render::apply_render_scale`). Saved as `map_resolution`: the
    /// `render_scale` of files written before there was `Auto` is whatever
    /// the default then was, not something the player chose.
    #[serde(rename = "map_resolution")]
    pub render_scale: RenderScale,
    /// The pixels to a point `RenderScale::Auto` last came to rest on on
    /// this machine (`render::AutoScale`), where it starts the next time.
    pub auto_scale: Option<f32>,
    /// The most frames a second a match is drawn at.
    pub frame_limit: FrameLimit,
    /// Small details scattered over the ground, the ground textures' second
    /// sample that hides their repeat, surf, building activity and the
    /// map's colour grade and darkened corners (`render::Scenery`). Off
    /// draws the map plainer and a little faster.
    pub scenery: bool,
    /// Show menu and HUD changes immediately, without their short transitions.
    pub reduce_motion: bool,
    /// Follow the match clock from morning to night. Off keeps afternoon light.
    pub day_night_cycle: bool,
    pub fog_style: FogStyle,
    pub move_marker: MarkerStyle,
    /// Write a single-player match into the quick save every few minutes
    /// (`save_load::autosave`).
    pub autosave: bool,
    /// Send the game's server usage reports (`telemetry.rs`): that the
    /// game started, what kind of match was begun and how it went.
    pub share_usage: bool,
    /// This copy of the game in those reports: a random number, made while
    /// they are on and thrown away when they are switched off.
    pub install_id: Option<String>,
    /// Report single-player matches to the game's server, for the player's
    /// match history (`history.rs`). Multiplayer matches the server records
    /// itself.
    pub match_history: bool,
    /// Silence every sound. The volumes stay as they are.
    pub muted: bool,
    /// Overall loudness, linear in [`Self::VOLUME_RANGE`].
    pub master_volume: f32,
    /// Menu and match music, linear in [`Self::VOLUME_RANGE`].
    pub music_volume: f32,
    /// Units, combat, the interface and alerts, linear in [`Self::VOLUME_RANGE`].
    pub effects_volume: f32,
    /// People and workshops at work, and nature, linear in [`Self::VOLUME_RANGE`].
    pub ambience_volume: f32,
    pub keys: Keys,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct LastMatch {
    pub setup: shared::SkirmishSetup,
    pub color: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            edge_pan: true,
            pan_speed: 1.0,
            health_bars: HealthBars::Damaged,
            ui_scale: 1.0,
            fullscreen: false,
            show_debug: false,
            hud_layout: HudLayout::default(),
            command_panel_size: 1.0,
            minimap_size: 1.0,
            selection_panel_size: 1.0,
            player_name: String::new(),
            server_url: String::new(),
            check_for_updates: true,
            auto_download_updates: false,
            show_tips: true,
            next_tip: 0,
            last_match: None,
            tutorial_offered: false,
            tutorial_done: Vec::new(),
            show_hints: true,
            hints_seen: Vec::new(),
            render_scale: RenderScale::default(),
            auto_scale: None,
            frame_limit: FrameLimit::Sixty,
            scenery: true,
            reduce_motion: false,
            day_night_cycle: true,
            fog_style: FogStyle::default(),
            move_marker: MarkerStyle::default(),
            autosave: true,
            share_usage: true,
            install_id: None,
            match_history: true,
            muted: false,
            master_volume: Self::MASTER_VOLUME,
            music_volume: Self::MUSIC_VOLUME,
            effects_volume: Self::EFFECTS_VOLUME,
            ambience_volume: Self::AMBIENCE_VOLUME,
            keys: Keys::default(),
        }
    }
}

impl Settings {
    pub const PAN_SPEED_RANGE: std::ops::RangeInclusive<f32> = 0.5..=2.5;
    pub const UI_SCALE_RANGE: std::ops::RangeInclusive<f32> = 0.8..=1.5;
    /// Sizes the bottom panels may take, as multiples of their defaults.
    pub const PANEL_SIZE_RANGE: std::ops::RangeInclusive<f32> = 0.7..=1.5;
    /// Linear loudness for master, music, effects and ambience: silent to full.
    pub const VOLUME_RANGE: std::ops::RangeInclusive<f32> = 0.0..=1.0;
    const MASTER_VOLUME: f32 = 0.72;
    const MUSIC_VOLUME: f32 = 0.5;
    const EFFECTS_VOLUME: f32 = 0.8;
    const AMBIENCE_VOLUME: f32 = 0.55;

    /// The choices the settings menu offers for each bottom panel.
    pub const PANEL_SIZES: [(&'static str, f32); 3] =
        [("Small", 0.85), ("Normal", 1.0), ("Large", 1.2)];

    /// Read a saved file, keeping defaults for anything missing and pulling
    /// out-of-range numbers back into range.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let mut settings: Settings = ron::from_str(text)
            .ok()
            .or_else(|| Self::piece_by_piece(text))?;
        settings.pan_speed = clamp_to(settings.pan_speed, Self::PAN_SPEED_RANGE, 1.0);
        settings.ui_scale = clamp_to(settings.ui_scale, Self::UI_SCALE_RANGE, 1.0);
        for size in [
            &mut settings.command_panel_size,
            &mut settings.minimap_size,
            &mut settings.selection_panel_size,
        ] {
            *size = clamp_to(*size, Self::PANEL_SIZE_RANGE, 1.0);
        }
        settings.master_volume = clamp_to(
            settings.master_volume,
            Self::VOLUME_RANGE,
            Self::MASTER_VOLUME,
        );
        settings.music_volume = clamp_to(
            settings.music_volume,
            Self::VOLUME_RANGE,
            Self::MUSIC_VOLUME,
        );
        settings.effects_volume = clamp_to(
            settings.effects_volume,
            Self::VOLUME_RANGE,
            Self::EFFECTS_VOLUME,
        );
        settings.ambience_volume = clamp_to(
            settings.ambience_volume,
            Self::VOLUME_RANGE,
            Self::AMBIENCE_VOLUME,
        );
        settings.auto_scale = settings
            .auto_scale
            .filter(|scale| scale.is_finite() && *scale > 0.0);
        settings.install_id = settings
            .install_id
            .filter(|id| crate::telemetry::is_install_id(id));
        Some(settings)
    }

    /// A file this version can't read whole, because another version wrote
    /// it, with choices this one doesn't have, or it was cut short. One such
    /// value must not cost the player all their others: each that can be
    /// read is kept, and only the rest go back to the defaults.
    fn piece_by_piece(text: &str) -> Option<Self> {
        let mut kept = std::collections::BTreeMap::new();
        for (name, value) in crate::by_field::fields(text)? {
            if ron::from_str::<Settings>(&format!("({name}:{value})")).is_ok() {
                kept.insert(name, value);
            } else {
                warn!("The settings' {name} is not one this version knows");
            }
        }
        let kept: Vec<String> = kept
            .iter()
            .map(|(name, value)| format!("{name}:{value}"))
            .collect();
        ron::from_str(&format!("({})", kept.join(","))).ok()
    }

    /// The defaults, but still knowing which tip comes next, which hints
    /// were shown, whether the tutorial was offered and what of it is done,
    /// what the machine was found to draw in time and what is printed on its
    /// keys: those are where the player has got to and what they play on,
    /// not preferences. And usage
    /// reports stay as they were set: a player who switched them off must
    /// not find them on again for having asked for the defaults.
    pub fn defaults(&self) -> Self {
        let mut keys = self.keys.clone();
        keys.reset_all();
        Self {
            keys,
            next_tip: self.next_tip,
            last_match: self.last_match.clone(),
            tutorial_offered: self.tutorial_offered,
            tutorial_done: self.tutorial_done.clone(),
            hints_seen: self.hints_seen.clone(),
            auto_scale: self.auto_scale,
            share_usage: self.share_usage,
            install_id: self.install_id.clone(),
            match_history: self.match_history,
            ..Self::default()
        }
    }

    pub(crate) fn encode(&self) -> Option<String> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default()).ok()
    }
}

fn clamp_to(value: f32, range: std::ops::RangeInclusive<f32>, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(*range.start(), *range.end())
    } else {
        fallback
    }
}

/// Whether the settings screen is open, over the main menu or the pause menu.
#[derive(Resource, Default)]
pub struct SettingsMenu {
    pub open: bool,
}

pub fn settings_closed(menu: Res<SettingsMenu>) -> bool {
    !menu.open
}

pub fn debug_enabled(settings: Res<Settings>) -> bool {
    settings.show_debug
}

pub struct SettingsPlugin;

impl Plugin for SettingsPlugin {
    fn build(&self, app: &mut App) {
        let settings = load();
        app.insert_resource(crate::render::AutoScale::new(settings.auto_scale))
            .insert_resource(settings)
            .init_resource::<SettingsMenu>()
            .init_resource::<crate::pacing::Seen>()
            .add_systems(
                Update,
                (
                    crate::keys::learn,
                    toggle_debug,
                    apply_camera,
                    apply_window.run_if(crate::dev_capture::not_capturing),
                    apply_interface,
                    crate::pacing::watch_window.run_if(crate::dev_capture::not_capturing),
                    crate::render::watch_frames,
                    crate::render::apply_render_scale,
                    crate::pacing::rest_cameras,
                    crate::pacing::apply_pacing.run_if(crate::dev_capture::not_capturing),
                    save.run_if(crate::dev_capture::not_capturing),
                )
                    .chain(),
            );
    }
}

/// F3 (unless the player changed it) shows or hides the debug readout.
fn toggle_debug(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut settings: ResMut<Settings>,
    mut contexts: EguiContexts,
) {
    if settings.keys.just_pressed(Action::Debug, &keyboard)
        && !contexts
            .ctx_mut()
            .is_ok_and(|ctx| crate::ui::blocks_shortcuts(ctx))
    {
        settings.show_debug = !settings.show_debug;
    }
}

fn apply_camera(settings: Res<Settings>, mut camera: ResMut<CameraSettings>) {
    if !settings.is_changed() {
        return;
    }
    camera.pan_speed = BASE_PAN_SPEED * settings.pan_speed;
    camera.edge_pan_enabled = settings.edge_pan;
}

fn apply_window(settings: Res<Settings>, mut windows: Query<&mut Window, With<PrimaryWindow>>) {
    if !settings.is_changed() || cfg!(target_arch = "wasm32") {
        return;
    }
    let Ok(mut window) = windows.single_mut() else {
        return;
    };
    let mode = if settings.fullscreen {
        WindowMode::BorderlessFullscreen(MonitorSelection::Current)
    } else {
        WindowMode::Windowed
    };
    if window.mode != mode {
        window.mode = mode;
    }
}

/// Apply interface motion and size. Keep checking even when Settings hasn't
/// changed: the browser's reduced-motion preference can change independently.
fn apply_interface(settings: Res<Settings>, mut contexts: EguiContexts) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    crate::ui::motion::set_reduced(ctx, settings.reduce_motion);
    if (ctx.zoom_factor() - settings.ui_scale).abs() > f32::EPSILON {
        ctx.set_zoom_factor(settings.ui_scale);
    }
}

fn save(settings: Res<Settings>) {
    if !settings.is_changed() || settings.is_added() {
        return;
    }
    let Some(text) = settings.encode() else {
        return;
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        let Some(path) = settings_path() else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(err) = std::fs::write(&path, text) {
            warn!("Could not save settings to {}: {err}", path.display());
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = storage.set_item(STORAGE_KEY, &text);
        }
    }
}

fn load() -> Settings {
    #[cfg(not(target_arch = "wasm32"))]
    let text = settings_path().and_then(|path| std::fs::read_to_string(path).ok());
    #[cfg(target_arch = "wasm32")]
    let text = web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|storage| storage.get_item(STORAGE_KEY).ok().flatten());
    text.and_then(|text| Settings::parse(&text))
        .unwrap_or_default()
}

#[cfg(not(target_arch = "wasm32"))]
fn settings_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("rise-rts").join("settings.ron"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_is_off_by_default() {
        assert!(!Settings::default().show_debug);
    }

    #[test]
    fn settings_round_trip() {
        let mut keys = Keys::default();
        keys.choose(Action::AttackMove, KeyCode::KeyQ).unwrap();
        let settings = Settings {
            edge_pan: false,
            pan_speed: 1.75,
            health_bars: HealthBars::Damaged,
            ui_scale: 1.25,
            fullscreen: true,
            show_debug: true,
            hud_layout: HudLayout::Classic,
            command_panel_size: 1.2,
            minimap_size: 0.85,
            selection_panel_size: 1.0,
            player_name: "Ada".to_owned(),
            server_url: "wss://play.example/ws".to_owned(),
            check_for_updates: false,
            auto_download_updates: true,
            show_tips: false,
            next_tip: 7,
            last_match: Some(LastMatch {
                setup: shared::SkirmishSetup {
                    rulers: vec![Some(shared::Ruler {
                        empire: shared::EmpireId::new("romans"),
                        leader: shared::LeaderId::new("augustus"),
                    })],
                    ..shared::SkirmishSetup::against_ai(3, shared::AiDifficulty::Hard)
                },
                color: 2,
            }),
            tutorial_offered: true,
            tutorial_done: vec!["basics".to_owned()],
            show_hints: false,
            hints_seen: vec!["storage_full".to_owned()],
            render_scale: RenderScale::Balanced,
            auto_scale: Some(1.25),
            frame_limit: FrameLimit::Thirty,
            scenery: false,
            reduce_motion: true,
            day_night_cycle: false,
            fog_style: FogStyle::Atlas,
            move_marker: MarkerStyle::Ripple,
            autosave: false,
            share_usage: false,
            install_id: Some("0123456789abcdef0123456789abcdef".to_owned()),
            match_history: false,
            muted: true,
            master_volume: 0.25,
            music_volume: 0.0,
            effects_volume: 1.0,
            ambience_volume: 0.4,
            keys,
        };
        assert_eq!(settings.defaults().last_match, settings.last_match);
        assert_eq!(settings.defaults().hud_layout, HudLayout::Crown);
        assert!(settings.defaults().keys.all_usual());
        let text = settings.encode().unwrap();
        assert_eq!(Settings::parse(&text), Some(settings));
    }

    #[test]
    fn missing_and_bad_values_fall_back() {
        let settings =
            Settings::parse("(pan_speed: 40.0, ui_scale: inf, minimap_size: 9.0)").unwrap();
        assert_eq!(settings.pan_speed, *Settings::PAN_SPEED_RANGE.end());
        assert_eq!(settings.ui_scale, 1.0);
        assert_eq!(settings.minimap_size, *Settings::PANEL_SIZE_RANGE.end());
        assert_eq!(settings.hud_layout, HudLayout::Crown);
        assert!(settings.last_match.is_none());
        // Settings saved before the panel sizes existed get the defaults.
        assert_eq!(settings.command_panel_size, 1.0);
        assert!(settings.edge_pan);
        assert!(!settings.show_debug);
        // And so do those saved before the tips.
        assert!(settings.show_tips);
        assert_eq!(settings.next_tip, 0);
        // Or before the tutorial and the hints: offered the one, shown the
        // others.
        assert!(!settings.tutorial_offered);
        assert!(settings.tutorial_done.is_empty());
        assert!(settings.show_hints);
        assert!(settings.hints_seen.is_empty());
        // Or before the map's resolution could be chosen, or a frame limit.
        assert_eq!(settings.render_scale, RenderScale::default());
        assert_eq!(settings.auto_scale, None);
        assert_eq!(settings.frame_limit, FrameLimit::Sixty);
        assert_eq!(settings.frame_limit.fps(), Some(60));
        // Or before the ground details: they are on.
        assert!(settings.scenery);
        assert!(!settings.reduce_motion);
        assert_eq!(settings.fog_style, FogStyle::Clouds);
        assert_eq!(settings.move_marker, MarkerStyle::Compass);
        // One written by hand comes back as it was written.
        let unlimited = Settings::parse("(frame_limit: Display, map_resolution: Fast)").unwrap();
        assert_eq!(unlimited.frame_limit, FrameLimit::Display);
        assert_eq!(unlimited.frame_limit.fps(), None);
        assert_eq!(unlimited.render_scale, RenderScale::Fast);
        // And the Defaults button puts both back.
        assert_eq!(unlimited.defaults(), Settings::default());
        assert_eq!(Settings::parse("not ron"), None);
    }

    #[test]
    fn audio_levels_keep_old_files_and_stay_in_range() {
        let fresh = Settings::default();
        assert!(!fresh.muted);
        assert_eq!(fresh.master_volume, 0.72);
        assert_eq!(fresh.music_volume, 0.5);
        assert_eq!(fresh.effects_volume, 0.8);
        assert_eq!(fresh.ambience_volume, 0.55);

        // A file from before there was audio keeps what it set and gains
        // the default levels, unmuted. One level on its own leaves the rest.
        let old = Settings::parse("(edge_pan: false, pan_speed: 1.5)").unwrap();
        assert!(!old.edge_pan);
        assert_eq!(old.pan_speed, 1.5);
        assert!(!old.muted);
        assert_eq!(old.master_volume, fresh.master_volume);
        assert_eq!(old.music_volume, fresh.music_volume);
        assert_eq!(old.effects_volume, fresh.effects_volume);
        assert_eq!(old.ambience_volume, fresh.ambience_volume);
        let music_only = Settings::parse("(music_volume: 0.2)").unwrap();
        assert_eq!(music_only.music_volume, 0.2);
        assert_eq!(music_only.master_volume, fresh.master_volume);
        assert!(!music_only.muted);

        // The ends of the range are kept. Past either end comes back to the
        // end. A number that is not one comes back to that level's default.
        // Mute does not clear the levels.
        let ends = Settings::parse("(master_volume: 0.0, ambience_volume: 1.0)").unwrap();
        assert_eq!(ends.master_volume, 0.0);
        assert_eq!(ends.ambience_volume, 1.0);
        let odd = Settings::parse(
            "(muted: true, master_volume: 2.0, music_volume: -0.2, \
             effects_volume: inf, ambience_volume: NaN)",
        )
        .unwrap();
        assert!(odd.muted);
        assert_eq!(odd.master_volume, *Settings::VOLUME_RANGE.end());
        assert_eq!(odd.music_volume, *Settings::VOLUME_RANGE.start());
        assert_eq!(odd.effects_volume, fresh.effects_volume);
        assert_eq!(odd.ambience_volume, fresh.ambience_volume);

        let set = Settings {
            muted: true,
            master_volume: 0.25,
            music_volume: 0.0,
            effects_volume: 1.0,
            ambience_volume: 0.4,
            ..Settings::default()
        };
        let saved = Settings::parse(&set.encode().unwrap()).unwrap();
        assert!(saved.muted);
        assert_eq!(saved.master_volume, 0.25);
        assert_eq!(saved.music_volume, 0.0);
        assert_eq!(saved.effects_volume, 1.0);
        assert_eq!(saved.ambience_volume, 0.4);
        // The Defaults button restores the levels and the mute.
        let restored = saved.defaults();
        assert!(!restored.muted);
        assert_eq!(restored.master_volume, fresh.master_volume);
        assert_eq!(restored.music_volume, fresh.music_volume);
        assert_eq!(restored.effects_volume, fresh.effects_volume);
        assert_eq!(restored.ambience_volume, fresh.ambience_volume);
    }

    #[test]
    fn the_day_night_cycle_is_on_for_new_and_existing_players() {
        assert!(Settings::default().day_night_cycle);
        let mut settings = Settings::parse("(scenery: false)").unwrap();
        assert!(settings.day_night_cycle);
        assert!(!settings.scenery);
        settings.day_night_cycle = false;
        let saved = Settings::parse(&settings.encode().unwrap()).unwrap();
        assert!(!saved.day_night_cycle);
        assert!(saved.defaults().day_night_cycle);
    }

    #[test]
    fn the_browser_leaves_the_maps_resolution_to_the_game() {
        assert_eq!(RenderScale::default_for(true), RenderScale::Auto);
        assert_eq!(RenderScale::default_for(false), RenderScale::Sharp);
        assert_eq!(
            Settings::default().render_scale,
            RenderScale::default_for(cfg!(target_arch = "wasm32"))
        );
        // A file from before there was Auto says `render_scale: Sharp`
        // whether or not its player ever saw the choice: it is passed over,
        // and the rest of the file kept.
        let before = Settings::parse("(render_scale: Sharp, frame_limit: Thirty)").unwrap();
        assert_eq!(before.render_scale, RenderScale::default());
        assert_eq!(before.frame_limit, FrameLimit::Thirty);
        // A choice made since is kept.
        for scale in RenderScale::ALL {
            let chosen = Settings {
                render_scale: scale,
                ..Settings::default()
            };
            let text = chosen.encode().unwrap();
            assert!(text.contains("map_resolution"), "{text}");
            assert_eq!(Settings::parse(&text).unwrap().render_scale, scale);
        }
    }

    #[test]
    fn what_auto_learnt_outlasts_the_defaults_button() {
        let learnt = Settings::parse("(auto_scale: Some(1.25), map_resolution: Fast)").unwrap();
        assert_eq!(learnt.auto_scale, Some(1.25));
        assert_eq!(learnt.defaults().auto_scale, Some(1.25));
        // Nor does it offer the tutorial again, or show hints already seen.
        let seasoned = Settings {
            tutorial_offered: true,
            tutorial_done: vec!["basics".to_owned()],
            show_hints: false,
            hints_seen: vec!["pop_cap".to_owned()],
            ..Settings::default()
        };
        assert!(seasoned.defaults().tutorial_offered);
        assert_eq!(seasoned.defaults().tutorial_done, ["basics"]);
        assert!(seasoned.defaults().show_hints);
        assert_eq!(seasoned.defaults().hints_seen, ["pop_cap"]);
        assert_eq!(learnt.defaults().render_scale, RenderScale::default());
        // Nonsense is nothing learnt.
        for bad in ["Some(0.0)", "Some(-2.0)", "Some(inf)", "Some(NaN)", "None"] {
            let settings = Settings::parse(&format!("(auto_scale: {bad})")).unwrap();
            assert_eq!(settings.auto_scale, None, "{bad}");
        }
    }

    #[test]
    fn match_history_stays_as_the_player_set_it() {
        // On unless switched off; a settings file from before it was there
        // has it on.
        let new = Settings::parse("()").unwrap();
        assert!(new.match_history);
        // Switched off, the defaults button does not switch it on again.
        let off = Settings::parse("(match_history: false)").unwrap();
        assert!(!off.defaults().match_history);
        // A file written while the main menu still had a notice of the
        // history names a setting that is gone. It is read all the same,
        // and the rest of it kept.
        let old = Settings::parse("(match_history: false, history_notice_seen: true)").unwrap();
        assert!(!old.match_history);
    }

    #[test]
    fn usage_reports_stay_as_the_player_set_them() {
        // On unless switched off, with no id until the game makes one.
        let new = Settings::parse("()").unwrap();
        assert!(new.share_usage);
        assert_eq!(new.install_id, None);

        // Switched off, the defaults button does not switch them on again.
        let off = Settings::parse("(share_usage: false)").unwrap();
        assert!(!off.defaults().share_usage);

        // The id is written and read back, and outlasts the defaults.
        let id = "0123456789abcdef0123456789abcdef";
        let known = Settings {
            install_id: Some(id.to_owned()),
            ..Settings::default()
        };
        let read = Settings::parse(&known.encode().unwrap()).unwrap();
        assert_eq!(read.install_id.as_deref(), Some(id));
        assert_eq!(read.defaults().install_id.as_deref(), Some(id));

        // Something else in its place is no id.
        let odd = Settings::parse("(install_id: Some(\"<script>\"))").unwrap();
        assert_eq!(odd.install_id, None);
    }

    #[test]
    fn only_a_display_above_the_cap_is_drawn_with_fewer_pixels() {
        // Sharp is the display's own, whatever it is.
        for display in [1.0, 1.5, 2.0, 3.0] {
            assert_eq!(RenderScale::Sharp.reduced(display, 1.0), None);
        }
        // An ordinary display is drawn as it is at every fixed choice.
        assert_eq!(RenderScale::Balanced.reduced(1.0, 1.0), None);
        assert_eq!(RenderScale::Fast.reduced(1.0, 1.0), None);
        // At the cap exactly, too, and a hair above it.
        assert_eq!(RenderScale::Balanced.reduced(1.5, 1.0), None);
        assert_eq!(RenderScale::Balanced.reduced(1.505, 1.0), None);
        assert_eq!(RenderScale::Fast.reduced(1.25, 2.0), Some(1.0));
        assert_eq!(RenderScale::Balanced.reduced(2.0, 1.0), Some(1.5));
        assert_eq!(RenderScale::Fast.reduced(2.0, 1.5), Some(1.0));
        assert_eq!(RenderScale::Balanced.reduced(3.0, 1.0), Some(1.5));
        assert_eq!(RenderScale::Fast.reduced(3.0, 1.5), Some(1.0));
        // A scale that is no number changes nothing.
        assert_eq!(RenderScale::Fast.reduced(f32::NAN, 1.0), None);
        assert_eq!(RenderScale::Fast.reduced(f32::INFINITY, 1.0), None);
    }

    #[test]
    fn auto_draws_with_what_it_is_handed() {
        // Its own cap, which the fixed choices never look at; and below one
        // pixel to a point, where they never go.
        assert_eq!(RenderScale::Auto.reduced(2.0, 1.25), Some(1.25));
        assert_eq!(RenderScale::Auto.reduced(1.0, 0.75), Some(0.75));
        assert_eq!(RenderScale::Auto.reduced(1.0, 1.5), None);
        assert_eq!(RenderScale::Auto.reduced(2.0, 2.0), None);
        assert_eq!(RenderScale::Auto.reduced(2.0, 0.0), None);
        assert_eq!(
            RenderScale::Auto.picture_size(UVec2::new(1280, 720), 1.0, 0.75),
            Some(UVec2::new(960, 540))
        );
        assert_eq!(
            RenderScale::Auto.picture_size(UVec2::new(1280, 720), 1.0, 1.5),
            None
        );
    }

    #[test]
    fn the_maps_picture_shrinks_by_the_cap_over_the_displays_scale() {
        let window = UVec2::new(2560, 1440);
        assert_eq!(RenderScale::Sharp.picture_size(window, 2.0, 1.0), None);
        assert_eq!(
            RenderScale::Balanced.picture_size(window, 2.0, 1.0),
            Some(UVec2::new(1920, 1080))
        );
        assert_eq!(
            RenderScale::Fast.picture_size(window, 2.0, 1.5),
            Some(UVec2::new(1280, 720))
        );
        // Nothing to shrink on an ordinary display.
        assert_eq!(
            RenderScale::Fast.picture_size(UVec2::new(1280, 720), 1.0, 1.5),
            None
        );
        // Odd sizes round up, and a minimised window draws nothing.
        assert_eq!(
            RenderScale::Fast.picture_size(UVec2::new(1001, 3), 3.0, 1.5),
            Some(UVec2::new(334, 1))
        );
        assert_eq!(
            RenderScale::Fast.picture_size(UVec2::new(0, 720), 2.0, 1.5),
            None
        );
    }

    #[test]
    fn health_bar_modes() {
        // The default: hidden at full health unless selected or hovered.
        let default = Settings::default().health_bars;
        assert_eq!(default, HealthBars::Damaged);
        assert!(!default.shows(1.0, false, false));
        assert!(default.shows(0.99, false, false));
        assert!(default.shows(1.0, true, false));
        assert!(default.shows(1.0, false, true));

        assert!(HealthBars::Always.shows(1.0, false, false));
        assert!(!HealthBars::Selected.shows(0.2, false, false));
        assert!(HealthBars::Selected.shows(1.0, true, false));
        assert!(HealthBars::Selected.shows(1.0, false, true));
    }
}
