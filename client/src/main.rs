//! Rise RTS client.
//!
//! The Bevy app renders snapshots from [`sim::SimRuntime`]. It does not run
//! the simulation schedule and it does not treat sprites as authoritative.

// Release builds on Windows are a GUI app: no console window behind the game.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use bevy::asset::AssetMetaCheck;
use bevy::prelude::*;
use bevy_egui::EguiPlugin;

mod account;
mod aircraft;
mod arrows;
mod by_field;
mod camera;
mod chronicle;
mod cities;
#[cfg(not(target_arch = "wasm32"))]
mod compatibility;
mod conquest;
mod control_groups;
mod crops;
mod cursor;
mod dev_capture;
mod fog;
mod game_state;
mod graphics_loss;
mod history;
mod http;
mod input;
mod iso;
mod keys;
mod net;
#[cfg(test)]
mod older_files;
mod overlays;
mod pacing;
mod planning;
mod presentation;
mod rare_sites;
mod render;
mod replay;
mod save_load;
mod session;
mod settings;
mod shipped_assets;
mod sound;
mod telemetry;
#[cfg(not(target_arch = "wasm32"))]
mod threads;
#[cfg(not(target_arch = "wasm32"))]
mod trouble;
mod ui;
mod update;

use camera::CameraPlugin;
use game_state::GameStatePlugin;
use input::InputPlugin;
use presentation::PresentationPlugin;
use render::RenderPlugin;
use save_load::SaveLoadPlugin;
use session::SessionPlugin;
use ui::UiPlugin;

/// The art loads a few hundred images at once at startup, and macOS starts
/// programs allowed only 256 open files: past that, loads fail with "Too
/// many open files" and those sprites never appear. Raise the soft limit
/// toward the hard one (the system allows that without privileges).
#[cfg(unix)]
fn raise_open_file_limit() {
    const WANTED: libc::rlim_t = 4096;
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: getrlimit and setrlimit only read and write the struct passed.
    unsafe {
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) != 0 {
            return;
        }
        let target = WANTED.min(limit.rlim_max);
        if limit.rlim_cur < target {
            limit.rlim_cur = target;
            libc::setrlimit(libc::RLIMIT_NOFILE, &limit);
        }
    }
}

/// Run the program's static constructors, once. Bevy's crates register
/// their reflected types with 552 of them, and nothing in this build ever
/// calls them. The linker then takes the build for a program that is
/// entered once, and makes the entry points the browser's glue uses (to
/// free a string, say) run every constructor again first. Today that is
/// twice a frame and costs microseconds. In a build whose glue hands the
/// browser's objects over through a table, as one that kept its function
/// names did, it is every object: a tenth of a frame's work in a profile.
/// A call from the program itself tells the linker they are seen to.
#[cfg(target_arch = "wasm32")]
fn run_constructors() {
    unsafe extern "C" {
        fn __wasm_call_ctors();
    }
    // SAFETY: the linker provides this function to every program. All it
    // runs here is `inventory` adding entries to its lists, and that skips
    // an entry already added.
    unsafe { __wasm_call_ctors() };
}

fn main() {
    // Installer callbacks can exit before there are assets or a game window.
    #[cfg(all(feature = "native-updater", not(target_arch = "wasm32")))]
    velopack::VelopackApp::build()
        .set_auto_apply_on_startup(false)
        .run();

    // The page's helpers run this program, too, and only to unpack pictures
    // (render/pictures/helpers.rs).
    #[cfg(target_arch = "wasm32")]
    if web_sys::window().is_none() {
        return;
    }
    #[cfg(target_arch = "wasm32")]
    run_constructors();
    #[cfg(target_arch = "wasm32")]
    console_error_panic_hook::set_once();
    #[cfg(target_arch = "wasm32")]
    render::leave_out_repeats();
    telemetry::hook_panics();
    #[cfg(unix)]
    raise_open_file_limit();
    #[cfg(not(target_arch = "wasm32"))]
    if !has_assets() {
        eprintln!("{}", trouble::NO_ASSETS);
        trouble::tell(trouble::NO_ASSETS);
        std::process::exit(1);
    }

    let mut app = App::new();
    let plugins = configured_plugins();
    #[cfg(not(target_arch = "wasm32"))]
    let plugins = dev_capture::configure(&mut app, plugins, std::env::args_os().skip(1))
        .unwrap_or_else(|message| {
            eprintln!("{message}");
            std::process::exit(2);
        });
    // Before the default plugins: the asset plugin keeps this source.
    #[cfg(target_arch = "wasm32")]
    shipped_assets::register(&mut app);
    app.add_plugins(plugins)
        .insert_resource(ClearColor(Color::srgb(0.07, 0.1, 0.12)))
        .add_plugins(EguiPlugin::default())
        .add_systems(Startup, load_game_data);
    #[cfg(target_arch = "wasm32")]
    app.add_plugins(shipped_assets::AheadPlugin);
    app.add_plugins(GameStatePlugin)
        .add_plugins(conquest::ConquestPlugin)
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
            cities::CitiesPlugin,
            cursor::CursorPlugin,
            update::UpdatePlugin,
            telemetry::TelemetryPlugin,
            control_groups::ControlGroupsPlugin,
        ))
        .add_plugins((sound::SoundPlugin, graphics_loss::GraphicsLossPlugin))
        // The account on the game's server, and the matches it keeps.
        .add_plugins((
            account::AccountPlugin,
            history::HistoryPlugin,
            replay::ReplayPlugin,
        ));
    // Last, once every schedule is there.
    #[cfg(not(target_arch = "wasm32"))]
    app.add_plugins(threads::ThreadsPlugin);
    #[cfg(not(target_arch = "wasm32"))]
    app.run();
    #[cfg(target_arch = "wasm32")]
    run_web(app);
}

#[cfg(target_arch = "wasm32")]
fn run_web(mut app: App) {
    use wasm_bindgen::prelude::wasm_bindgen;
    use web_sys::AbortController;

    #[wasm_bindgen(module = "/src/web_runner.js")]
    extern "C" {
        #[wasm_bindgen(js_name = spawnGame)]
        fn spawn_game(spawn: &mut dyn FnMut(), lifetime: &AbortController);
    }

    // Bevy clears the world on exit. Remove our pagehide listener then,
    // before Winit drops the callback it forwards to.
    struct PageHide(AbortController);
    impl Drop for PageHide {
        fn drop(&mut self) {
            self.0.abort();
        }
    }

    let Ok(lifetime) = AbortController::new() else {
        app.run();
        return;
    };
    app.insert_non_send(PageHide(lifetime.clone()));
    spawn_game(
        &mut || {
            app.run();
        },
        &lifetime,
    );
}

fn configured_plugins() -> bevy::app::PluginGroupBuilder {
    let log = bevy::log::LogPlugin {
        // Two loaders read pictures, ours and the engine's, and it warns that
        // files have to say which. They needn't: the last one registered is
        // asked, which is ours (render/pictures.rs).
        filter: format!(
            "bevy_asset::server::loaders=error,{}",
            bevy::log::DEFAULT_FILTER
        ),
        ..default()
    };
    #[cfg(target_arch = "wasm32")]
    {
        DefaultPlugins
            .set(log)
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
            // It would take the place of the hook `main` has set.
            .disable::<bevy::app::PanicHandlerPlugin>()
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        DefaultPlugins
            .set(log)
            .set(threads::pools())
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

/// Whether the game has its assets: in its package, or where Bevy looks for
/// `assets` without one. A player who starts the game from within the zip
/// file has the program alone, and would play with an empty screen.
#[cfg(not(target_arch = "wasm32"))]
fn has_assets() -> bool {
    use bevy::asset::io::file::FileAssetReader;
    FileAssetReader::get_base_path()
        .join(native_asset_path())
        .is_dir()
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

    /// Bevy's list of the types it can reflect on is `shared/inventory`,
    /// which stays empty. Cargo no more than warns when a patch has stopped
    /// fitting, and the browser's program would be a fifth larger again.
    #[test]
    fn the_engine_keeps_no_list_of_its_types() {
        let locked = include_str!("../../Cargo.lock");
        let lists: Vec<&str> = locked
            .split("\n[[")
            .filter(|package| package.contains("\nname = \"inventory\""))
            .collect();
        assert_eq!(lists.len(), 1, "one crate of that name: {lists:?}");
        assert!(
            lists[0].starts_with("package]]") && !lists[0].contains("\nsource = "),
            "not the one in shared/inventory: {}",
            lists[0]
        );
    }
}

fn load_game_data(mut commands: Commands) {
    let empire_data = sim::load_empire_data();
    info!("Loaded {} empires", empire_data.empires.len());
    commands.insert_resource(empire_data);
}

#[cfg(all(test, unix))]
mod open_file_limit {
    #[test]
    fn the_open_file_limit_is_raised() {
        super::raise_open_file_limit();
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: getrlimit only writes the struct passed.
        assert_eq!(
            unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) },
            0
        );
        assert!(
            limit.rlim_cur >= 4096.min(limit.rlim_max),
            "{}",
            limit.rlim_cur
        );
    }
}
