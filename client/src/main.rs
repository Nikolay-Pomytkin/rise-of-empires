//! Rise RTS client.
//!
//! The Bevy app renders snapshots from [`sim::SimRuntime`]. It does not run
//! the simulation schedule and it does not treat sprites as authoritative.

use bevy::asset::AssetMetaCheck;
use bevy::prelude::*;
use bevy_egui::EguiPlugin;

mod camera;
mod fog;
mod game_state;
mod input;
mod iso;
mod presentation;
mod render;
mod save_load;
mod session;
mod ui;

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
    app.add_plugins(configured_plugins())
        .insert_resource(ClearColor(Color::srgb(0.07, 0.1, 0.12)))
        .add_plugins(EguiPlugin::default())
        .add_plugins(GameStatePlugin)
        .add_plugins((
            CameraPlugin,
            InputPlugin,
            SessionPlugin,
            PresentationPlugin,
            fog::FogPlugin,
            RenderPlugin,
            UiPlugin,
            SaveLoadPlugin,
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
                meta_check: AssetMetaCheck::Never,
                watch_for_changes_override: Some(true),
                ..default()
            })
    }
}

fn load_game_data(mut commands: Commands) {
    let empire_data = sim::load_empire_data();
    info!("Loaded {} empires", empire_data.empires.len());
    commands.insert_resource(empire_data);
}
