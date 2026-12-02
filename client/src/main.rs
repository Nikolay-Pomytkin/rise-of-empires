//! Rise RTS client.
//!
//! The Bevy app renders snapshots from [`sim::SimRuntime`]. It does not run
//! the simulation schedule and it does not treat sprites as authoritative.

// Release builds on Windows are a GUI app: no console window behind the game.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use bevy::asset::AssetMetaCheck;
use bevy::prelude::*;
use bevy_egui::EguiPlugin;

mod camera;
mod fog;
mod game_state;
mod input;
mod iso;
mod net;
mod overlays;
mod presentation;
mod render;
mod save_load;
mod session;
mod settings;
mod ui;
#[cfg(any(target_arch = "wasm32", test))]
mod web_assets;

use camera::CameraPlugin;
use game_state::GameStatePlugin;
use input::InputPlugin;
use presentation::PresentationPlugin;
use render::RenderPlugin;
use save_load::SaveLoadPlugin;
use session::SessionPlugin;
use ui::UiPlugin;

fn main() {
    #[cfg(target_arch = "wasm32")]
    console_error_panic_hook::set_once();

    let mut app = App::new();
    // Before the default plugins: the asset plugin keeps this source.
    #[cfg(target_arch = "wasm32")]
    web_assets::register(&mut app);
    app.add_plugins(configured_plugins())
        .insert_resource(ClearColor(Color::srgb(0.07, 0.1, 0.12)))
        .add_plugins(EguiPlugin::default())
        .add_plugins(GameStatePlugin)
        .add_plugins((
            CameraPlugin,
            InputPlugin,
            SessionPlugin,
            net::NetPlugin,
            PresentationPlugin,
            fog::FogPlugin,
            RenderPlugin,
            UiPlugin,
            SaveLoadPlugin,
            settings::SettingsPlugin,
        ))
        .add_systems(Startup, load_game_data)
        .run();
}

fn configured_plugins() -> bevy::app::PluginGroupBuilder {
    #[cfg(target_arch = "wasm32")]
    {
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Rise of Empires".to_string(),
                    fit_canvas_to_parent: true,
                    prevent_default_event_handling: true,
                    ..default()
                }),
                ..default()
            })
            .set(AssetPlugin {
                meta_check: AssetMetaCheck::Never,
                ..default()
            })
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Rise of Empires".to_string(),
                    resolution: bevy::window::WindowResolution::new(1280, 720),
                    ..default()
                }),
                ..default()
            })
            .set(AssetPlugin {
                file_path: native_asset_path(),
                meta_check: AssetMetaCheck::Never,
                // Hot reload while developing; shipped builds don't watch.
                watch_for_changes_override: Some(cfg!(debug_assertions)),
                ..default()
            })
    }
}

/// Where the native game finds its assets, as an absolute path when packaged.
///
/// - A macOS app bundle keeps them in `Contents/Resources/assets`, beside
///   `Contents/MacOS/<binary>`.
/// - The Windows zip puts `assets/` next to the executable.
///
/// Both resolve from the executable's location, so the game finds its assets
/// whatever the working directory or environment (Bevy's own fallback for a
/// relative path changes if `BEVY_ASSET_ROOT` or `CARGO_MANIFEST_DIR` is set).
/// Under `cargo run` neither exists, and the relative `assets` resolves to the
/// crate's folder as usual.
#[cfg(not(target_arch = "wasm32"))]
fn native_asset_path() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|exe| packaged_asset_dir(&exe))
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|| "assets".to_owned())
}

/// The packaged asset folder for an executable at `exe`, if there is one.
#[cfg(not(target_arch = "wasm32"))]
fn packaged_asset_dir(exe: &std::path::Path) -> Option<std::path::PathBuf> {
    let exe_dir = exe.parent()?;
    let bundled = exe_dir.parent()?.join("Resources").join("assets");
    let beside = exe_dir.join("assets");
    [bundled, beside].into_iter().find(|dir| dir.is_dir())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::packaged_asset_dir;

    #[test]
    fn finds_assets_beside_the_executable_or_in_the_app_bundle() {
        let root = std::env::temp_dir().join(format!("roe-assets-{}", std::process::id()));
        let windows = root.join("Rise of Empires");
        std::fs::create_dir_all(windows.join("assets")).unwrap();
        let mac = root.join("Rise of Empires.app").join("Contents");
        std::fs::create_dir_all(mac.join("MacOS")).unwrap();
        std::fs::create_dir_all(mac.join("Resources").join("assets")).unwrap();

        let found = packaged_asset_dir(&windows.join("Rise of Empires.exe")).unwrap();
        assert_eq!(found, windows.join("assets"));
        assert!(found.is_absolute());
        let found = packaged_asset_dir(&mac.join("MacOS").join("rise-of-empires")).unwrap();
        assert_eq!(found, mac.join("Resources").join("assets"));
        // A development build in target/ has neither: fall back to Bevy's default.
        assert_eq!(
            packaged_asset_dir(&root.join("target").join("client")),
            None
        );

        std::fs::remove_dir_all(root).unwrap();
    }
}

fn load_game_data(mut commands: Commands) {
    let empire_data = sim::load_empire_data();
    info!("Loaded {} empires", empire_data.empires.len());
    commands.insert_resource(empire_data);
}
