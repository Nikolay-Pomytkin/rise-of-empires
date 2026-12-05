//! Player settings: camera, interface and display preferences.
//!
//! Settings are saved whenever they change: to `settings.ron` in the user's
//! config folder on desktop, and to `localStorage` in the browser. They are
//! presentation only and never reach the sim.

use bevy::prelude::*;
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode};
use bevy_egui::EguiContextSettings;
use serde::{Deserialize, Serialize};

use crate::camera::CameraSettings;

/// Camera pan speed at a multiplier of 1.
const BASE_PAN_SPEED: f32 = 900.0;
/// Key for the browser's `localStorage`.
#[cfg(target_arch = "wasm32")]
const STORAGE_KEY: &str = "rise-rts.settings";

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

#[derive(Resource, Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Pan when the cursor touches the screen edge.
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
    /// Size of the command panel (bottom left), as a multiple of the default.
    pub command_panel_size: f32,
    /// Size of the minimap (bottom centre), as a multiple of the default.
    pub minimap_size: f32,
    /// Size of the selection panel (bottom right), as a multiple of the
    /// default.
    pub selection_panel_size: f32,
    /// The name other players see in multiplayer.
    pub player_name: String,
    /// The multiplayer server last connected to; empty for the default.
    pub server_url: String,
    /// Ask at startup whether a newer version is out, and say so on the
    /// main menu (desktop only; see `update.rs`).
    pub check_for_updates: bool,
    /// Bring up the tips at the start of a match (`ui::tips`).
    pub show_tips: bool,
    /// The tip the next match opens on: the one after the last seen.
    pub next_tip: usize,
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
            command_panel_size: 1.0,
            minimap_size: 1.0,
            selection_panel_size: 1.0,
            player_name: String::new(),
            server_url: String::new(),
            check_for_updates: true,
            show_tips: true,
            next_tip: 0,
        }
    }
}

impl Settings {
    pub const PAN_SPEED_RANGE: std::ops::RangeInclusive<f32> = 0.5..=2.5;
    pub const UI_SCALE_RANGE: std::ops::RangeInclusive<f32> = 0.8..=1.5;
    /// Sizes the bottom panels may take, as multiples of their defaults.
    pub const PANEL_SIZE_RANGE: std::ops::RangeInclusive<f32> = 0.7..=1.5;
    /// The choices the settings menu offers for each bottom panel.
    pub const PANEL_SIZES: [(&'static str, f32); 3] =
        [("Small", 0.85), ("Normal", 1.0), ("Large", 1.2)];

    /// Read a saved file, keeping defaults for anything missing and pulling
    /// out-of-range numbers back into range.
    fn parse(text: &str) -> Option<Self> {
        let mut settings: Settings = ron::from_str(text).ok()?;
        settings.pan_speed = clamp_to(settings.pan_speed, Self::PAN_SPEED_RANGE, 1.0);
        settings.ui_scale = clamp_to(settings.ui_scale, Self::UI_SCALE_RANGE, 1.0);
        for size in [
            &mut settings.command_panel_size,
            &mut settings.minimap_size,
            &mut settings.selection_panel_size,
        ] {
            *size = clamp_to(*size, Self::PANEL_SIZE_RANGE, 1.0);
        }
        Some(settings)
    }

    /// The defaults, but still knowing which tip comes next: that is
    /// where the player has got to, not a preference.
    pub fn defaults(&self) -> Self {
        Self {
            next_tip: self.next_tip,
            ..Self::default()
        }
    }

    fn encode(&self) -> Option<String> {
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
        app.insert_resource(load())
            .init_resource::<SettingsMenu>()
            .add_systems(
                Update,
                (
                    toggle_debug,
                    apply_camera,
                    apply_window,
                    apply_ui_scale,
                    save,
                )
                    .chain(),
            );
    }
}

/// F3 shows or hides the debug readout.
fn toggle_debug(keyboard: Res<ButtonInput<KeyCode>>, mut settings: ResMut<Settings>) {
    if keyboard.just_pressed(KeyCode::F3) {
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

/// Scale menus and the HUD through bevy_egui, which owns egui's pixels per
/// point (setting egui's zoom directly fights it every frame).
fn apply_ui_scale(settings: Res<Settings>, mut contexts: Query<&mut EguiContextSettings>) {
    for mut egui_settings in &mut contexts {
        if (egui_settings.scale_factor - settings.ui_scale).abs() > f32::EPSILON {
            egui_settings.scale_factor = settings.ui_scale;
        }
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
        let settings = Settings {
            edge_pan: false,
            pan_speed: 1.75,
            health_bars: HealthBars::Damaged,
            ui_scale: 1.25,
            fullscreen: true,
            show_debug: true,
            command_panel_size: 1.2,
            minimap_size: 0.85,
            selection_panel_size: 1.0,
            player_name: "Ada".to_owned(),
            server_url: "wss://play.example/ws".to_owned(),
            check_for_updates: false,
            show_tips: false,
            next_tip: 7,
        };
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
        // Settings saved before the panel sizes existed get the defaults.
        assert_eq!(settings.command_panel_size, 1.0);
        assert!(settings.edge_pan);
        assert!(!settings.show_debug);
        // And so do those saved before the tips.
        assert!(settings.show_tips);
        assert_eq!(settings.next_tip, 0);
        assert_eq!(Settings::parse("not ron"), None);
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
