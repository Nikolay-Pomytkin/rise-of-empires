//! Capture a fixed scene to PNG without creating a native window (native debug).
//!
//!   `cargo run -p client -- --dev-capture <scene> <output.png> [WIDTHxHEIGHT]`
//!
//! One pixel per logical point by default. Set ROE_CAPTURE_SCALE=2 for HiDPI.
//!
//! Stage regional soldiers with `regiments`, forest and deposit layouts with `groves`,
//! or five gate levels with `gates_row_diag_medieval`. Set ROE_CAPTURE_SEQUENCE=1
//! for a two-second sequence on `losses`, `march`, `fleet`, `armour`,
//! `signature_blades`, `signature_ranks`, `signature_fleet`, `signature_modern`,
//! `signature_armour` or `signature_navy`.
//! `library_projects` and `library_projects_tree` show a fully researched Library.
//! `silo_ready`, `silo_warning`, `silo_impact` and `silo_last` stage the missile HUD.
//! `streets` compares the same lots and farm approach on real terrain.
//! `hud_citizen+library+army` photographs the lower panels over a real town,
//! one picture per thing selected: see [`hud`]. `air_card+aim+raid` does the
//! same for aircraft, in a match played on by a player's orders: see [`air`].
//! `walk` goes through the menus, or through that town's panels, by a script:
//! see [`walk`].
//! ROE_ERA selects antiquity, medieval (default), industrial or modern.
//! ROE_BIOME selects temperate (default), winter or desert. `streets_ai`
//! instead freezes a real opponent's city at ROE_CAPTURE_TICK (default 4 min).

#[cfg(any(test, all(not(target_arch = "wasm32"), debug_assertions)))]
use shared::{
    AgeId, EntityId, EntitySnapshot, EntityType, PlayerId, PlayerSnapshot, ResourceBundle,
};

/// Decide before adding any plugins. A malformed or unsupported capture
/// request must never fall through to a normal interactive launch.
#[cfg(not(target_arch = "wasm32"))]
pub fn configure(
    app: &mut bevy::prelude::App,
    plugins: bevy::app::PluginGroupBuilder,
    mut args: impl Iterator<Item = std::ffi::OsString>,
) -> Result<bevy::app::PluginGroupBuilder, &'static str> {
    if !args.any(|arg| arg == "--dev-capture") {
        return Ok(plugins);
    }
    #[cfg(debug_assertions)]
    {
        let capture = DevCapture::parse_args(args)
            .ok_or("Usage: --dev-capture <scene> <output.png> [WIDTHxHEIGHT]")?;
        let steps = walk::steps();
        if capture.scene == "walk" {
            let steps = steps.ok_or("ROE_STEPS says where to walk")?;
            walk::Walk::new(&steps, capture.output, false).install(app);
            return Ok(windowless(app, plugins, capture.window_size));
        }
        if let Some(steps) = steps {
            walk::Walk::new(&steps, capture.output.clone(), true).install(app);
        }
        Ok(capture.install(app, plugins))
    }
    #[cfg(not(debug_assertions))]
    {
        let _ = app;
        Err("--dev-capture requires a debug build")
    }
}

#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
pub(crate) mod air;
#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
mod field_review;
#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
pub(crate) mod hud;
#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
mod walk;

/// The HUD and game camera still need a primary Window for layout. Keep that
/// ECS entity, but never create an OS window or activate the application. A
/// timer drives frames without a window event loop.
#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
fn windowless(
    app: &mut bevy::prelude::App,
    plugins: bevy::app::PluginGroupBuilder,
    (width, height): (u32, u32),
) -> bevy::app::PluginGroupBuilder {
    use bevy::prelude::*;
    let mut resolution = bevy::window::WindowResolution::new(width, height);
    if std::env::var("ROE_CAPTURE_SCALE").as_deref() == Ok("2") {
        resolution.set_scale_factor(2.0);
        resolution.set(width as f32, height as f32);
    }
    // The text input system would look for a native window every frame.
    app.insert_resource(bevy_egui::EguiGlobalSettings {
        enable_ime: false,
        ..default()
    });
    plugins
        .disable::<bevy::winit::WinitPlugin>()
        .set(WindowPlugin {
            primary_window: Some(Window {
                visible: false,
                focused: false,
                resolution,
                ..default()
            }),
            ..default()
        })
        .add(bevy::app::ScheduleRunnerPlugin::run_loop(
            std::time::Duration::from_secs_f64(1.0 / 60.0),
        ))
}

#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
pub(crate) fn people_roster(scene: &str) -> crate::session::MatchRoster {
    use crate::session::{MatchRoster, Seat, SeatKind};
    use shared::Culture::*;
    let cultures: &[shared::Culture] = if scene == "team_colors" {
        &[Asian; 8]
    } else {
        &[Asian, European, Mediterranean]
    };
    let seats = cultures
        .iter()
        .copied()
        .enumerate()
        .map(|(i, culture)| Seat {
            player: PlayerId(i as u8 + 1),
            kind: if i == 0 {
                SeatKind::Human
            } else {
                SeatKind::Other
            },
            name: String::new(),
            empire: culture.key().into(),
            empire_id: None,
            leader: String::new(),
            culture,
        })
        .collect();
    MatchRoster { seats }
}

/// A staged scene has a player and finished pieces, without live orders.
#[cfg(any(test, all(not(target_arch = "wasm32"), debug_assertions)))]
pub(crate) fn scene_player(id: PlayerId, age: &str) -> PlayerSnapshot {
    PlayerSnapshot {
        id,
        resources: ResourceBundle::ZERO,
        population: 0,
        population_cap: 50,
        current_age: AgeId::new(age.to_owned()),
        researched_techs: vec![age.to_owned()],
        storage: ResourceBundle::ZERO,
        income: ResourceBundle::ZERO,
        ordered: vec![],
        status: shared::PlayerStatus::Playing,
        capital: None,
        land_share: 0,
        settled_share: 0,
        wins_at: None,
        classic: Default::default(),
        trade_roads: vec![],
        ruler: None,
        rares: vec![],
        looted: ResourceBundle::ZERO,
        goals: vec![],
        resigned: false,
    }
}

#[cfg(any(test, all(not(target_arch = "wasm32"), debug_assertions)))]
pub(crate) fn scene_piece(
    eid: EntityId,
    owner: PlayerId,
    entity_type: EntityType,
    x: f32,
    z: f32,
) -> EntitySnapshot {
    EntitySnapshot {
        id: eid,
        entity_type,
        position: [x, 0.0, z],
        owner: Some(owner),
        health: Some((500, 500)),
        selected_by: Vec::new(),
        citizen: None,
        production_queue: None,
        construction: None,
        workplace: None,
        fishing: None,
        inside: None,
        exploring: false,
        combat: None,
        assimilating: None,
        trade: None,
        facing: None,
        vocation: None,
        standing: None,
        merchant: None,
        gate_upgrades: Vec::new(),
        air: None,
        air_base: None,
    }
}

/// A fixed map for comparing the same lots, workers and colours at different hours.
#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
fn courtyard() -> shared::WorldSnapshot {
    use shared::{BuildingType::*, ResourceType, UnitType};
    let mut world = shared::WorldSnapshot::new(100);
    let owner = PlayerId(1);
    world.players.push(scene_player(owner, "medieval_age"));
    world.players[0].capital = Some(EntityId(1));
    for (i, (kind, x, z)) in [
        (TownCenter, 2., 2.),
        (Library, -3.5, 2.5),
        (Temple, 2.5, -3.5),
        (University, -3.5, -3.5),
        (Stable, -8., 2.),
        (Barracks, 2., -8.),
        (Market, 7., 2.),
        (Granary, 2., 7.),
        (Farm, -8., -3.),
        (Farm, -3., -8.),
    ]
    .into_iter()
    .enumerate()
    {
        let mut p = scene_piece(
            EntityId(i as u64 + 1),
            owner,
            EntityType::Building(kind),
            x,
            z,
        );
        if kind == University {
            p.workplace = Some(shared::WorkplaceState {
                resource: ResourceType::Knowledge,
                workers: 5,
                slots: 6,
                city_boost: 0,
                nodes: vec![],
            });
        }
        world.entities.push(p);
    }
    for (i, (kind, x, z, dx, dz)) in [
        (UnitType::Citizen, -1.30, 2.2, 1., 0.),
        (UnitType::Citizen, -1.2, 1.3, 1., 0.),
        (UnitType::Merchant, 0.85, -1.36, -1., 0.),
        (UnitType::Citizen, -2.6, -1.32, 0., -1.),
        (UnitType::Scout, -1.15, -3.1, 0., -1.),
        (UnitType::Citizen, 4.35, -1.25, 0., -1.),
        (UnitType::Citizen, 0.15, -4.4, 1., 0.),
        (UnitType::Citizen, -5.75, 0.3, 0., 1.),
        (UnitType::Citizen, -2.85, -5.9, 0., 1.),
        (UnitType::Citizen, -4.9, -5.7, 0., 1.),
        (UnitType::Citizen, 6.15, 0.08, -1., 0.),
        (UnitType::Citizen, -4.1, -0.26, 0., 1.),
    ]
    .into_iter()
    .enumerate()
    {
        let mut p = scene_piece(
            EntityId(100 + i as u64),
            owner,
            EntityType::Unit(kind),
            x,
            z,
        );
        p.facing = Some([dx, dz]);
        world.entities.push(p);
    }
    for (i, (x, z)) in [
        (-6.5, 6.),
        (-5.2, 7.4),
        (-3.9, 6.),
        (-2.2, 7.1),
        (-7.7, 7.6),
        (6., -4.5),
        (7.8, -5.3),
        (8.75, -3.4),
        (7., -7.4),
        (8.2, 7.4),
        (6.25, 7.2),
        (-9.3, -6.4),
        (-9., -7.8),
        (-6.6, -10.),
        (-5.5, 10.),
        (-9.6, 5.1),
        (10., -5.4),
    ]
    .into_iter()
    .enumerate()
    {
        world.entities.push(
            shared::MapNode {
                id: EntityId(1000 + i as u64),
                resource: ResourceType::Wood,
                position: [x, 0., z],
            }
            .entity(),
        );
    }
    world
}

/// The street study leaves all routes to the game's normal road solver.
/// Put trees in MatchInfo so routes respect their footprints.
#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
pub(crate) fn streets() -> (shared::WorldSnapshot, Vec<shared::MapNode>) {
    let age = match std::env::var("ROE_ERA").as_deref() {
        Ok("antiquity") => "classical_age",
        Ok("industrial") => "industrial_age",
        Ok("modern") => "modern_age",
        _ => "medieval_age",
    };
    let biome = match std::env::var("ROE_BIOME").as_deref() {
        Ok("winter") => shared::Biome::Winter,
        Ok("desert") => shared::Biome::Desert,
        _ => shared::Biome::Temperate,
    };
    street_lots(age, biome)
}

#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
fn street_lots(age: &str, biome: shared::Biome) -> (shared::WorldSnapshot, Vec<shared::MapNode>) {
    use shared::{Biome, BuildingType::*, ResourceType, UnitType::*};
    // Interior patches of the fixed Open map, aligned to the same chunk seams.
    let (ox, oz) = match biome {
        Biome::Winter => (192., -192.),
        Biome::Desert => (0., 192.),
        Biome::Temperate => (0., 0.),
    };
    let mut world = shared::WorldSnapshot::new(100);
    let owner = PlayerId::PLAYER_1;
    world.players.push(scene_player(owner, age));
    world.players[0].capital = Some(EntityId(1));
    for (i, (kind, x, z)) in [
        (TownCenter, 3., 3.),
        (Market, -3., 3.),
        (Stable, 3., -3.),
        (Library, -1., -8.),
        (Farm, -8., -1.),
        (Granary, -3., 9.),
        (Temple, 9., -3.),
        // An offscreen trade partner gives the country lane room to run.
        (TownCenter, -23., -13.),
    ]
    .into_iter()
    .enumerate()
    {
        world.entities.push(scene_piece(
            EntityId(i as u64 + 1),
            owner,
            EntityType::Building(kind),
            x + ox,
            z + oz,
        ));
    }
    world.players[0]
        .trade_roads
        .push((EntityId(1), EntityId(8)));
    for (i, (kind, x, z)) in [
        (Citizen, -1.75_f32, -0.82_f32),
        (Merchant, -4.9, 0.12),
        (Citizen, 1.96, -0.15),
        (Citizen, 3.12, -4.99),
        (Citizen, -4.49, 2.2),
        (Citizen, 0.16, -3.3),
        (Citizen, -2.45, 0.67),
        (Citizen, 0.27, 2.25),
        (Scout, -6.18, -4.25),
    ]
    .into_iter()
    .enumerate()
    {
        let mut person = scene_piece(
            EntityId(100 + i as u64),
            owner,
            EntityType::Unit(kind),
            x + ox,
            z + oz,
        );
        person.facing = Some([-x.signum(), -z.signum()]);
        world.entities.push(person);
    }
    let trees = [
        (-7., 5.),
        (-6.26, 6.2),
        (-6.6, 3.88),
        (-7.7, 2.5),
        (-7.8, 4.34),
        (-6.47, 8.8),
        (-8., 7.3),
        (-9., 3.5),
        (-3.8, -6.6),
        (-6.2, -7.9),
        (-4.33, -8.32),
        (-7.5, -7.4),
        (-5.3, -9.),
        (7.8, 3.4),
        (8.48, 2.),
        (10.23, 1.25),
        (9.86, 4.45),
        (9.62, 6.65),
        (7.3, -7.45),
        (8.04, -6.11),
        (5.65, -7.01),
        (5.27, -8.64),
        (0., 8.),
        (-1., 9.6),
        (0.62, 10.1),
        (3.25, 9.02),
        (1.5, 8.27),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (x, z))| shared::MapNode {
        id: EntityId(1000 + i as u64),
        resource: ResourceType::Wood,
        position: [x + ox, 0., z + oz],
    })
    .collect();
    (world, trees)
}

/// Hold culture, pose and ground constant across all eight player tints.
#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
fn team_colors() -> shared::WorldSnapshot {
    use shared::UnitType::*;
    let mut world = shared::WorldSnapshot::new(100);
    for id in 1..=8 {
        let owner = PlayerId(id);
        let mut player = scene_player(owner, "medieval_age");
        player.researched_techs.push("scout_2".into());
        world.players.push(player);
        let col = (f32::from(id) - 4.5) * 0.98;
        for (i, kind) in [Citizen, Scout, Cavalry].into_iter().enumerate() {
            let row = (1. - i as f32) * 2.55 - 0.96;
            let mut unit = scene_piece(
                EntityId(10 * u64::from(id) + i as u64),
                owner,
                EntityType::Unit(kind),
                row + col,
                row - col,
            );
            unit.facing = Some([-1., -1.]);
            world.entities.push(unit);
        }
    }
    world
}

/// A real west-facing shoreline on the fixed five-player Islands map.
#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
fn waterfront() -> shared::WorldSnapshot {
    use shared::{BuildingType::*, ResourceType, UnitType::*};
    let mut world = shared::WorldSnapshot::new(100);
    let owner = PlayerId::PLAYER_1;
    world.players.push(scene_player(owner, "medieval_age"));
    world.players[0].capital = Some(EntityId(1));
    for (i, (kind, x, z)) in [
        (TownCenter, 55., 31.),
        (Dockyard, 50., 30.),
        (Market, 50., 26.),
        (Temple, 55., 26.),
        (Library, 50., 35.),
        (University, 55., 36.),
    ]
    .into_iter()
    .enumerate()
    {
        let mut lot = scene_piece(
            EntityId(i as u64 + 1),
            owner,
            EntityType::Building(kind),
            x,
            z,
        );
        if kind == University {
            lot.workplace = Some(shared::WorkplaceState {
                resource: ResourceType::Knowledge,
                workers: 3,
                slots: 6,
                city_boost: 0,
                nodes: vec![],
            });
        }
        world.entities.push(lot);
    }
    for (i, (kind, x, z, dx, dz)) in [
        (FishingBoat, 44.55, 30., 0., -1.),
        (FishingBoat, 46.45, 34.6, 0., 1.),
        (Merchant, 50.65, 32.08, 0., -1.),
        (Citizen, 51.95, 33.6, 0., 1.),
        (Citizen, 48.9, 27.85, -1., 0.),
        (Citizen, 53.18, 28., 1., 0.),
        (Citizen, 49.43, 31.9, 1., 0.),
        (Citizen, 49.1, 32.45, -1., 0.),
        (Scout, 54.6, 28., -1., 0.),
        (Citizen, 53.3, 34.1, 1., 0.),
        (Citizen, 48.93, 33.21, 0., -1.),
        (Citizen, 48.18, 25.38, 0., 1.),
    ]
    .into_iter()
    .enumerate()
    {
        let mut person = scene_piece(
            EntityId(100 + i as u64),
            owner,
            EntityType::Unit(kind),
            x,
            z,
        );
        person.facing = Some([dx, dz]);
        world.entities.push(person);
    }
    for (i, (x, z)) in [
        (50., 37.6),
        (50.9, 38.7),
        (52.2, 38.),
        (56.2, 38.3),
        (58.7, 35.2),
        (59., 32.5),
        (59.3, 30.7),
        (58.6, 29.),
        (57.3, 24.1),
        (52.4, 24.),
        (50.2, 21.15),
        (49.35, 22.3),
        (51.7, 22.55),
        (57.9, 23.7),
    ]
    .into_iter()
    .enumerate()
    {
        world.entities.push(
            shared::MapNode {
                id: EntityId(1000 + i as u64),
                resource: ResourceType::Wood,
                position: [x, 0., z],
            }
            .entity(),
        );
    }
    world
}

#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
fn people_scene() -> shared::WorldSnapshot {
    use shared::{BuildingType, UnitType};
    let mut world = shared::WorldSnapshot::new(100);
    for id in 1..=3 {
        world
            .players
            .push(scene_player(PlayerId(id), "medieval_age"));
    }
    world.players[0].researched_techs.push("scout_2".into());
    for (i, (owner, kind, x, z)) in [
        (1, EntityType::Building(BuildingType::Barracks), -2., 2.),
        (1, EntityType::Building(BuildingType::Stable), 2., -2.),
        (1, EntityType::Unit(UnitType::Citizen), -4.28, 2.58),
        (1, EntityType::Unit(UnitType::Citizen), -4.13, 1.32),
        (3, EntityType::Unit(UnitType::Citizen), 2.65, -4.),
    ]
    .into_iter()
    .enumerate()
    {
        world.entities.push(scene_piece(
            EntityId(1 + i as u64),
            PlayerId(owner),
            kind,
            x,
            z,
        ));
    }
    world.entities[4].facing = Some([0., 1.]);
    for piece in &mut world.entities[2..4] {
        piece.citizen = Some(shared::CitizenState {
            activity: shared::CitizenActivity::Building,
            building: Some(EntityId(1)),
            facing: Some([-2., 2.]),
        });
    }
    for (i, (owner, kind)) in [
        (1, UnitType::Citizen),
        (2, UnitType::Citizen),
        (3, UnitType::Citizen),
        (1, UnitType::Scout),
        (2, UnitType::Merchant),
    ]
    .into_iter()
    .enumerate()
    {
        let u = i as f32 * 1.5 - 3.0;
        let mut piece = scene_piece(
            EntityId(6 + i as u64),
            PlayerId(owner),
            EntityType::Unit(kind),
            (u - 3.35) * std::f32::consts::FRAC_1_SQRT_2,
            (-u - 3.35) * std::f32::consts::FRAC_1_SQRT_2,
        );
        piece.facing = Some([-1., -1.]);
        world.entities.push(piece);
    }
    world
}

/// Same footprint and owner, with just the construction progress changing.
#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
fn worksites() -> shared::WorldSnapshot {
    use shared::BuildingType;
    let owner = PlayerId::PLAYER_1;
    let mut world = shared::WorldSnapshot::new(100);
    world.players.push(scene_player(owner, "medieval_age"));
    for (i, (x, z, progress)) in [
        (-9., 7., Some(0.12)),
        (-4., 2., Some(0.42)),
        (1., -3., Some(0.76)),
        (6., -8., None),
    ]
    .into_iter()
    .enumerate()
    {
        let mut piece = scene_piece(
            EntityId(i as u64 + 1),
            owner,
            EntityType::Building(BuildingType::Barracks),
            x,
            z,
        );
        piece.construction = progress;
        world.entities.push(piece);
    }
    world
}

/// The camera sees both types of motion, with citizens for scale.
#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
fn breeze() -> shared::WorldSnapshot {
    use shared::{BuildingType, ResourceType, UnitType};
    let owner = PlayerId::PLAYER_1;
    let tick = std::env::var("ROE_CAPTURE_TICK")
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0);
    let mut world = shared::WorldSnapshot::new(tick);
    world.players.push(scene_player(owner, "medieval_age"));
    world.players[0].capital = Some(EntityId(1));
    for (id, kind, x, z) in [
        (1, BuildingType::TownCenter, -5., 3.),
        (2, BuildingType::Barracks, 0., -2.),
    ] {
        world.entities.push(scene_piece(
            EntityId(id),
            owner,
            EntityType::Building(kind),
            x,
            z,
        ));
    }
    for (i, (x, z)) in [(-5., -4.), (-3., -4.), (-2., -7.)].into_iter().enumerate() {
        let mut citizen = scene_piece(
            EntityId(10 + i as u64),
            owner,
            EntityType::Unit(UnitType::Citizen),
            x,
            z,
        );
        citizen.facing = Some([0., 1.]);
        world.entities.push(citizen);
    }
    // Ids 1000, 1001 and 1002 select tree_4, tree_5 and tree_0.
    for (i, (x, z)) in [(0., -6.), (2., -5.), (4., -5.)].into_iter().enumerate() {
        world.entities.push(
            shared::MapNode {
                id: EntityId(1000 + i as u64),
                resource: ResourceType::Wood,
                position: [x, 0., z],
            }
            .entity(),
        );
    }
    world
}

#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
mod imp {
    use bevy::camera::RenderTarget;
    use bevy::ecs::system::NonSendMut;
    use bevy::prelude::*;
    use bevy::render::view::screenshot::{save_to_disk, Capturing, Screenshot};
    use bevy::window::PrimaryWindow;
    use shared::walls::{snap_to_border, wall_plan, TileGround, WallGround};
    use shared::{
        AgeId, BuildingType, EntityId, EntitySnapshot, EntityType, GateUpgrade, MapKind, Occupant,
        OccupantKind, PlayerId, PlayerSnapshot, ResourceBundle, UnitType, WorldSnapshot,
        BORDER_RADIUS, SITE_SIZE,
    };

    /// Fixed seed and open map so capture scenes land on a predictable map.
    pub const DEV_CAPTURE_SEED: u64 = 9_001_337;
    /// After art and terrain are up, wait this many frames (~1s) before the shot.
    const CAPTURE_WAIT_FRAMES: u32 = 60;

    use crate::camera::MainCamera;
    use crate::fog::FogOfWar;
    use crate::game_state::{GameSetupData, GameState};
    use crate::iso::{grid_to_screen, screen_to_grid};
    use crate::render::{ArtAssets, MatchArtLoading};
    use crate::session::SimSession;

    /// Selected building for the gate and silo command cards.
    pub const PANEL_GATE: EntityId = EntityId(42);
    /// Dockyard selected in the `army_afloat` capture.
    pub const AFLOAT_DOCK: EntityId = EntityId(80);

    #[derive(Resource, Clone)]
    pub struct DevCapture {
        pub scene: String,
        pub output: std::path::PathBuf,
        pub shots: Vec<(f32, std::path::PathBuf)>,
        /// Show the in-game HUD (command card) during capture.
        pub show_hud: bool,
        /// Also save the last two seconds of staged movement at 20 fps.
        pub sequence: bool,
        /// Logical layout size, independent of the desktop and monitor.
        pub window_size: (u32, u32),
        shot_index: usize,
        awaiting_save: bool,
        /// Off-screen target shared by the camera and screenshot reader.
        capture_target: Option<Handle<Image>>,
        capture_scale: f32,
        phase: Phase,
        settle_frames: u32,
        late_promoted: bool,
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Phase {
        WaitingArt,
        Settled,
    }

    fn scene_uses_late_promotion(name: &str) -> bool {
        name.starts_with("gatehouse_late") || name.starts_with("gates_stepped_late")
    }

    impl DevCapture {
        pub(super) fn install(
            self,
            app: &mut App,
            plugins: bevy::app::PluginGroupBuilder,
        ) -> bevy::app::PluginGroupBuilder {
            let air = super::air::is_air(&self.scene);
            if self.sequence || air {
                // A sequence saves a frame a tick; what flies between ticks
                // is otherwise shown as smoothly as in play.
                let millis = if self.sequence { 50.0 } else { 50.0 / 3.0 };
                app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                    std::time::Duration::from_secs_f32(millis / 1000.0),
                ));
            }
            if air {
                app.add_systems(
                    Update,
                    super::air::hold_the_order
                        .after(prep_capture)
                        .before(crate::input::handle_pointer),
                );
            }
            let plugins = super::windowless(app, plugins, self.window_size);
            app.insert_resource(self)
                .add_systems(Startup, boot_dev_capture)
                .add_systems(Update, prep_capture.before(crate::session::drive_sim))
                .add_systems(
                    Update,
                    stage_last_screen
                        .after(crate::ui::watch_the_war)
                        .run_if(in_state(GameState::InGame)),
                )
                .add_systems(
                    PreUpdate,
                    rest_the_pointer
                        .after(bevy_egui::EguiPreUpdateSet::ProcessInput)
                        .before(bevy_egui::EguiPreUpdateSet::BeginPass),
                )
                .add_systems(
                    Update,
                    (
                        // Stage the next snapshot only after both the
                        // weapon pose and its projectile used this one.
                        dev_capture_tick
                            .after(crate::arrows::fly_arrows)
                            .after(crate::render::curved_walls::sync_curved_walls),
                        quit_after_screenshot,
                    )
                        .run_if(in_state(GameState::InGame))
                        .run_if(resource_exists::<DevCapture>),
                )
                .add_systems(
                    Update,
                    point_camera_at_capture_target
                        .run_if(not(resource_exists::<super::walk::Walk>)),
                );
            plugins
        }
    }

    /// Draw the capture into an image instead of the window.
    ///
    /// Bevy only copies a window screenshot when that window has a swap-chain
    /// texture. A window that is occluded never gets one, and the saved image
    /// is then all zeros. An image target is copied on its own.
    fn point_camera_at_capture_target(
        mut capture: Option<ResMut<DevCapture>>,
        windows: Query<&Window, With<PrimaryWindow>>,
        mut images: ResMut<Assets<Image>>,
        mut camera: Query<&mut RenderTarget, With<MainCamera>>,
    ) {
        let Some(capture) = capture.as_mut() else {
            return;
        };
        if capture.capture_target.is_some() {
            return;
        }
        let Ok(window) = windows.single() else {
            return;
        };
        let width = window.physical_width();
        let height = window.physical_height();
        if width == 0 || height == 0 {
            return;
        }
        let mut image = Image::new_target_texture(
            width,
            height,
            bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
            None,
        );
        image.data = None;
        image.copy_on_resize = false;
        let handle = images.add(image);
        let scale = window.scale_factor();
        let Ok(mut target) = camera.single_mut() else {
            return;
        };
        *target = RenderTarget::Image(bevy::camera::ImageRenderTarget {
            handle: handle.clone(),
            scale_factor: scale,
        });
        capture.capture_target = Some(handle);
        capture.capture_scale = scale;
    }

    /// No window means no mouse: a hover is given to the interface directly.
    fn rest_the_pointer(
        capture: Option<Res<DevCapture>>,
        mut inputs: Query<&mut bevy_egui::EguiInput>,
    ) {
        let Some(capture) = capture.filter(|cfg| super::hud::subjects(&cfg.scene).is_some()) else {
            return;
        };
        if capture.phase == Phase::WaitingArt {
            return;
        }
        let all = if super::air::is_air(&capture.scene) {
            super::air::frames(capture.sequence)
        } else {
            CAPTURE_WAIT_FRAMES
        };
        let frame = all.saturating_sub(capture.settle_frames);
        let subject = super::hud::subjects(&capture.scene)
            .and_then(|subjects| subjects.get(capture.shot_index).copied())
            .unwrap_or_default();
        for mut input in &mut inputs {
            let events = super::hud::pointer(subject, frame as usize);
            input.events.extend(events);
        }
    }

    pub fn not_capturing(capture: Option<Res<DevCapture>>) -> bool {
        capture.is_none()
    }

    impl DevCapture {
        /// Which of a match's last screens the next shot is of, if it is.
        fn last_screen(&self) -> Option<Option<f64>> {
            let subjects = super::hud::subjects(&self.scene)?;
            super::hud::last_screen(subjects.get(self.shot_index)?)
        }
    }

    /// The end-of-match screen, in a match or in a picture of it.
    pub fn end_allowed(capture: Option<Res<DevCapture>>) -> bool {
        capture.is_none_or(|cfg| cfg.last_screen().is_some())
    }

    fn stage_last_screen(
        capture: Option<Res<DevCapture>>,
        mut news: ResMut<crate::ui::BattleNews>,
        session: NonSend<SimSession>,
        roster: Res<crate::session::MatchRoster>,
        empires: Res<sim::EmpireData>,
        mut cities: ResMut<crate::cities::CityNames>,
        mut staged: Local<Option<usize>>,
    ) {
        use crate::chronicle::What;
        let (Some(capture), Some(info)) = (capture, session.info.as_ref()) else {
            return;
        };
        let Some(moment) = capture.last_screen() else {
            return;
        };
        if *staged == Some(capture.shot_index) {
            return;
        }
        *staged = Some(capture.shot_index);
        // Each city has the name its founder gave it, though the pictures'
        // first look at the match is at its end.
        let borders = info.chronicle();
        let first = borders.claims(1).into_iter();
        let first = first.map(|claim| (EntityId(claim.id), claim.owner));
        let later = borders.events().into_iter().filter_map(|event| {
            let What::Founded { by } = event.what else {
                return None;
            };
            Some((event.city, by))
        });
        let order: Vec<(EntityId, PlayerId)> = first.chain(later).collect();
        cities.resume(session.seed, &roster, &empires, &order);
        news.stage_end(&session, &roster, &cities, moment);
    }

    /// Command card and related HUD while capturing a gate panel scene.
    pub fn hud_allowed(capture: Option<Res<DevCapture>>) -> bool {
        capture.as_ref().is_none_or(|cfg| cfg.show_hud)
    }

    fn capture_shots(scene: &str, output: &std::path::Path) -> Vec<(f32, std::path::PathBuf)> {
        let stem = output
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("capture");
        let ext = output.extension().and_then(|s| s.to_str()).unwrap_or("png");
        let parent = output.parent().unwrap_or(std::path::Path::new("."));
        if let Some(subjects) = super::hud::subjects(scene) {
            return subjects
                .into_iter()
                .map(|subject| {
                    let subject = subject.replace(['@', ',', ';'], "-");
                    (1.0, parent.join(format!("{stem}_{subject}.{ext}")))
                })
                .collect();
        }
        if super::field_review::origin(scene).is_some() || scene.starts_with("gates_row_diag") {
            let scale = match scene {
                "regiments" | "losses" => 0.48,
                "groves" => 0.87,
                "march" => 0.66,
                "fleet" => 0.56,
                "armour" => 0.50,
                "signature_blades" | "signature_ranks" | "signature_modern" => 0.40,
                "signature_armour" | "signature_navy" => 0.50,
                "signature_fleet" => 0.48,
                _ => 0.78,
            };
            return vec![(scale, output.to_path_buf())];
        }
        if scene.starts_with("library_projects") {
            return vec![(0.68, output.to_path_buf())];
        }
        if matches!(scene, "worksites" | "breeze") {
            return vec![(1.0, output.to_path_buf())];
        }
        if scene.starts_with("silo_") {
            let scale = if scene == "silo_ready" { 0.52 } else { 1.05 };
            return vec![(scale, output.to_path_buf())];
        }
        if scene == "team_colors" {
            return vec![
                (1.6, parent.join(format!("{stem}_far.{ext}"))),
                (1.0, output.to_path_buf()),
                (0.46, parent.join(format!("{stem}_close.{ext}"))),
            ];
        }
        if scene.starts_with("wall_transitions_") {
            return vec![
                (1.0, parent.join(format!("{stem}_build_normal.{ext}"))),
                (0.55, parent.join(format!("{stem}_build_close.{ext}"))),
                (
                    1.0,
                    parent.join(format!("{stem}_damage_destroy_normal.{ext}")),
                ),
                (
                    0.55,
                    parent.join(format!("{stem}_damage_destroy_close.{ext}")),
                ),
                (1.0, parent.join(format!("{stem}_upgrade_normal.{ext}"))),
                (0.55, parent.join(format!("{stem}_upgrade_close.{ext}"))),
                (1.0, parent.join(format!("{stem}_fog_normal.{ext}"))),
                (0.55, parent.join(format!("{stem}_fog_close.{ext}"))),
            ];
        }
        if is_real_empire_scene(scene) {
            return vec![
                (1.85, output.to_path_buf()),
                (1.0, parent.join(format!("{stem}_face_on.{ext}"))),
            ];
        }
        let close = parent.join(format!("{stem}_close.{ext}"));
        let (wide, tight) = capture_zoom_pair(scene);
        vec![(wide, output.to_path_buf()), (tight, close)]
    }

    fn scene_stem(name: &str) -> &str {
        name.strip_suffix("_a")
            .or_else(|| name.strip_suffix("_b"))
            .or_else(|| name.strip_suffix("_c"))
            .unwrap_or(name)
    }

    pub(crate) fn is_real_empire_scene(name: &str) -> bool {
        let stem = scene_stem(name);
        stem.starts_with("empire_wall_") || stem == "ring_curved_industrial"
    }

    pub(crate) fn empire_scene_age(name: &str) -> &'static str {
        if name.contains("modern") {
            "modern_age"
        } else if name.contains("industrial") {
            "industrial_age"
        } else {
            "classical_age"
        }
    }

    /// Game default zoom, then a closer framing of the same scene.
    fn capture_zoom_pair(scene: &str) -> (f32, f32) {
        if scene == "streets" {
            (0.78, 0.374)
        } else if scene == "streets_ai" {
            (1.34, 0.77)
        } else if scene == "courtyard" {
            (0.76, 0.445)
        } else if scene == "waterfront" {
            (0.73, 0.405)
        } else if scene == "medieval_people" {
            (1.0, 0.48)
        } else if scene.starts_with("gates_row") {
            (1.0, 0.52)
        } else if scene.starts_with("gate_panel") {
            (1.2, 0.85)
        } else if scene == "army_afloat" {
            // The shore and the army together; then close on the catapult.
            (1.45, 0.42)
        } else if scene.starts_with("gates_stair") {
            (1.05, 0.62)
        } else if scene == "real_plan" {
            (1.0, 0.58)
        } else if scene.starts_with("gatehouse_ends") || scene.starts_with("gatehouse_late") {
            (1.0, 0.45)
        } else if scene.starts_with("gates_stepped_late") {
            (1.0, 0.5)
        } else if scene.contains("border_diag") || scene.starts_with("diag_") {
            (1.05, 0.62)
        } else if scene.starts_with("ring_") {
            (1.0, 0.62)
        } else if scene.starts_with("curved_") {
            (1.0, 0.55)
        } else {
            (1.0, 0.6)
        }
    }

    impl DevCapture {
        pub(super) fn parse_args(
            mut args: impl Iterator<Item = std::ffi::OsString>,
        ) -> Option<Self> {
            let scene = args.next()?.into_string().ok()?;
            let output: std::path::PathBuf = args.next()?.into();
            if scene.is_empty() || output.as_os_str().is_empty() {
                return None;
            }
            let window_size = match args.next() {
                Some(spec) => parse_window_size(spec.to_str()?)?,
                None => match scene.as_str() {
                    "worksites" => (1300, 318),
                    "breeze" => (920, 370),
                    "streets" | "streets_ai" => (1300, 790),
                    _ => (1280, 720),
                },
            };
            if args.next().is_some() {
                return None;
            }
            Some(Self {
                scene: scene.clone(),
                output: output.clone(),
                shots: capture_shots(&scene, &output),
                sequence: (matches!(scene.as_str(), "losses" | "march" | "fleet" | "armour")
                    || super::field_review::signatures(&scene).is_some()
                    || super::air::is_air(&scene))
                    && std::env::var_os("ROE_CAPTURE_SEQUENCE").is_some(),
                show_hud: scene.starts_with("gate_panel_")
                    || scene.starts_with("silo_")
                    || scene.starts_with("library_projects")
                    || scene == "army_afloat"
                    || super::hud::subjects(&scene).is_some(),
                window_size,
                shot_index: 0,
                awaiting_save: false,
                capture_target: None,
                capture_scale: 1.0,
                phase: Phase::WaitingArt,
                settle_frames: 0,
                late_promoted: false,
            })
        }
    }

    fn parse_window_size(spec: &str) -> Option<(u32, u32)> {
        let (w, h) = spec.split_once('x')?;
        let size = (w.parse().ok()?, h.parse().ok()?);
        (size.0 > 0 && size.1 > 0).then_some(size)
    }

    fn boot_dev_capture(
        capture: Option<Res<DevCapture>>,
        mut setup: ResMut<GameSetupData>,
        mut settings: ResMut<crate::settings::Settings>,
        mut next: ResMut<NextState<GameState>>,
    ) {
        if capture.is_none() {
            return;
        }
        // Romans are Mediterranean. These reviews need European sprites.
        let european = capture
            .as_ref()
            .is_some_and(|cfg| matches!(cfg.scene.as_str(), "worksites" | "breeze" | "streets"));
        let (empire, leader) = if european {
            ("french", "louis_xiv")
        } else {
            ("romans", "julius_caesar")
        };
        setup.selected_empire = Some(shared::EmpireId(empire.to_string()));
        setup.selected_leader = Some(shared::LeaderId(leader.to_string()));
        setup.player_setup = Some(shared::PlayerSetup::new(
            shared::EmpireId(empire.to_string()),
            shared::LeaderId(leader.to_string()),
        ));
        setup.ai_opponents = match capture.as_ref().map(|cfg| cfg.scene.as_str()) {
            Some("team_colors") => 7,
            Some(name) if name.starts_with("silo_") || name.starts_with("library_projects") => 1,
            Some("streets_ai") => {
                setup.difficulty = shared::AiDifficulty::Hard;
                1
            }
            _ => 4,
        };
        setup.tutorial = false;
        let islands_empire = capture
            .as_ref()
            .is_some_and(|cfg| cfg.scene.starts_with("empire_wall_"));
        setup.map = if islands_empire
            || capture.as_ref().is_some_and(|cfg| {
                matches!(
                    cfg.scene.as_str(),
                    "army_afloat" | "waterfront" | "fleet" | "signature_fleet" | "signature_navy"
                )
            }) {
            // Islands: a real shore. Open land has no water at all.
            MapKind::Islands
        } else {
            MapKind::Open
        };
        // Fixed reference shots predate the opening selector.
        setup.opening = shared::Opening::Waterside;
        setup.seed = DEV_CAPTURE_SEED;
        settings.scenery = std::env::var_os("ROE_SCENERY").is_some();
        if capture
            .as_ref()
            .is_some_and(|cfg| super::hud::subjects(&cfg.scene).is_some())
        {
            *settings = super::hud::settings();
            setup.map = MapKind::Riverlands;
            setup.ai_opponents = super::hud::opponents();
            setup.difficulty = shared::AiDifficulty::Hard;
        }
        next.set(GameState::InGame);
    }

    fn prep_capture(
        capture: Option<Res<DevCapture>>,
        mut fog: Option<ResMut<FogOfWar>>,
        tips: ResMut<crate::ui::Tips>,
        mut fields: Query<(
            &crate::presentation::SimVisual,
            &mut crate::crops::FarmCrops,
        )>,
    ) {
        let Some(cfg) = capture else {
            return;
        };
        crate::ui::suppress_tips_for_capture(tips);
        // Keep fields at two different stages while the snapshot is still.
        if matches!(cfg.scene.as_str(), "courtyard" | "streets") {
            for (root, mut field) in &mut fields {
                field.progress = if root.sim_id == EntityId(9) {
                    0.68
                } else {
                    0.49
                };
            }
        }
        let fog_shot = cfg.scene.starts_with("wall_transitions_") && cfg.shot_index >= 6;
        if let Some(fog) = fog.as_mut() {
            fog.reveal_all = !fog_shot;
        }
    }

    pub(crate) fn snapshot_for_scene(name: &str) -> WorldSnapshot {
        let finished_wings = !scene_uses_late_promotion(name);
        build_scene(name, finished_wings)
    }

    fn build_scene(name: &str, finished_wings: bool) -> WorldSnapshot {
        if name.starts_with("library_projects") {
            return library_scene();
        }
        if name.starts_with("silo_") {
            return silo_scene(name);
        }
        if let Some(snapshot) = super::field_review::scene(name) {
            return snapshot;
        }
        if name == "courtyard" {
            return super::courtyard();
        }
        if name == "waterfront" {
            return super::waterfront();
        }
        if name == "team_colors" {
            return super::team_colors();
        }
        if name == "medieval_people" {
            return super::people_scene();
        }
        if name == "worksites" {
            return super::worksites();
        }
        if name == "breeze" {
            return super::breeze();
        }
        let mut snapshot = WorldSnapshot::new(100);
        snapshot.players = players_for_scene(name);
        let mut id = 1u64;
        let mut next_id = || {
            id += 1;
            EntityId(id - 1)
        };
        snapshot.entities = if name.starts_with("gates_row_x") || name.starts_with("gates_row_diag")
        {
            build_gates_row(&mut next_id, true, name)
        } else if name.starts_with("gates_row_z") {
            build_gates_row(&mut next_id, false, name)
        } else if name.starts_with("gates_stair") {
            build_gates_stair(&mut next_id)
        } else if name.starts_with("real_plan") {
            build_real_plan(&mut next_id)
        } else if name.starts_with("gatehouse_late_x") {
            build_gatehouse_late(true, finished_wings)
        } else if name.starts_with("gatehouse_late_z") {
            build_gatehouse_late(false, finished_wings)
        } else if name.starts_with("gates_stepped_late") {
            build_gates_stepped(finished_wings)
        } else if name.starts_with("gatehouse_ends_x") {
            build_gatehouse_ends(&mut next_id, true)
        } else if name.starts_with("gatehouse_ends_z") {
            build_gatehouse_ends(&mut next_id, false)
        } else if name.starts_with("border_diag") {
            build_diagonal_border(&mut next_id, PlayerId::PLAYER_1)
        } else if scene_stem(name) == "diag_ew_industrial" {
            build_diag_ew_industrial(&mut next_id)
        } else if scene_stem(name) == "diag_ns_industrial" {
            build_diag_ns_industrial(&mut next_id)
        } else if scene_stem(name) == "diag_bend_industrial" {
            build_diag_bend_industrial(&mut next_id)
        } else if scene_stem(name) == "diag_turn_industrial" {
            build_diag_turn_industrial(&mut next_id)
        } else if scene_stem(name) == "ring_industrial" {
            build_ring_industrial(&mut next_id)
        } else if name == "ring_stairs_industrial" {
            build_ring_stairs_industrial(&mut next_id)
        } else if scene_stem(name) == "curved_joints_industrial" {
            build_curved_joints_industrial(&mut next_id)
        } else if name.starts_with("wall_transitions_") {
            build_wall_transitions_stage(name, 0)
        } else if name == "gate_panel_classical" {
            build_gate_panel(0)
        } else if name == "gate_panel_classical_fitted" {
            build_gate_panel(1)
        } else if name == "gate_panel_medieval" {
            build_gate_panel(1)
        } else if name == "gate_panel_modern" {
            build_gate_panel(2)
        } else if name == "gate_panel_modern_full" {
            build_gate_panel(4)
        } else if name == "army_afloat" {
            build_army_afloat()
        } else {
            Vec::new()
        };
        snapshot.entities.sort_by_key(|entity| entity.id);
        snapshot
    }

    fn library_scene() -> WorldSnapshot {
        let data = sim::GameData::embedded();
        let mut world = WorldSnapshot::new(600 * u64::from(crate::session::DEFAULT_TICK_RATE));
        let mut player = rich_player_for_scene("modern");
        player.current_age = AgeId::new("information_age");
        player.researched_techs = data
            .tech_tree
            .techs
            .iter()
            .filter(|tech| tech.library_level())
            .map(|tech| tech.id.clone())
            .collect();
        let owner = player.id;
        world.players.push(player);
        world
            .players
            .push(super::scene_player(PlayerId(2), "modern_age"));
        for (id, kind, x, z) in [
            (PANEL_GATE, BuildingType::Library, 0., 0.),
            (EntityId(43), BuildingType::University, -5., 0.),
            (EntityId(44), BuildingType::Market, -1., 5.),
            (EntityId(45), BuildingType::Temple, 5., 0.),
            (EntityId(46), BuildingType::TownCenter, 4., 5.),
        ] {
            let mut building = super::scene_piece(id, owner, EntityType::Building(kind), x, z);
            let hp = data.building_defs.for_type(kind).unwrap().hp;
            building.health = Some((hp, hp));
            if kind == BuildingType::Library {
                building.production_queue = Some(shared::ProductionQueueState::default());
            }
            world.entities.push(building);
        }
        world
    }

    /// Fixed review snapshots. The warning and the impact use the same target.
    fn silo_scene(name: &str) -> WorldSnapshot {
        use shared::{Silo, SiloState, Strike};
        let rate = u64::from(crate::session::DEFAULT_TICK_RATE);
        let mut world = WorldSnapshot::new(600 * rate);
        let owner = PlayerId::PLAYER_1;
        let enemy = PlayerId(2);
        let mut player = rich_player_for_scene("modern");
        player.researched_techs.push("military_7".into());
        world.players.push(player);
        world.players.push(super::scene_player(enemy, "modern_age"));
        let ready = name == "silo_ready";
        let hit = name == "silo_impact";
        let state = if ready {
            SiloState::Preparing {
                ready_at: world.tick,
            }
        } else {
            world.missiles.fired = if name == "silo_last" {
                shared::launch_limit(2) as u8
            } else {
                1
            };
            let impact = if hit {
                world.tick - rate / 2
            } else {
                world.tick + 7 * rate
            };
            world.missiles.strikes.push(Strike {
                silo: PANEL_GATE,
                owner,
                target: (5, -5),
                impact,
            });
            SiloState::Reloading {
                empty_at: impact + (shared::RELOAD_SECONDS - shared::WARNING_SECONDS) * rate,
            }
        };
        world.missiles.silos.push(Silo {
            id: PANEL_GATE,
            owner,
            state,
        });
        let data = sim::GameData::embedded();
        for (id, who, kind, x, z) in [
            (PANEL_GATE, owner, BuildingType::MissileSilo, -6., 6.),
            (EntityId(43), owner, BuildingType::AntiAirGun, -4., 3.),
            (EntityId(44), owner, BuildingType::Barracks, -6., 10.),
            (EntityId(45), owner, BuildingType::SiegeFactory, -1., 6.),
            (EntityId(46), enemy, BuildingType::TownCenter, 6., -4.),
            (EntityId(47), enemy, BuildingType::Market, 5., -10.),
            (EntityId(48), enemy, BuildingType::Library, 1., -5.),
            (EntityId(49), enemy, BuildingType::AntiAirGun, 8., -8.),
        ] {
            if hit && who == enemy && kind != BuildingType::TownCenter {
                continue;
            }
            let mut e = super::scene_piece(id, who, EntityType::Building(kind), x, z);
            let hp = data.building_defs.for_type(kind).unwrap().hp;
            e.health = Some((
                if hit && who == enemy {
                    hp.saturating_sub(shared::BLAST_DAMAGE)
                        .max(shared::city_floor(hp))
                } else {
                    hp
                },
                hp,
            ));
            world.entities.push(e);
        }
        world
    }

    fn players_for_scene(name: &str) -> Vec<PlayerSnapshot> {
        if name.starts_with("gates_row") || name.starts_with("gate_panel") || name == "army_afloat"
        {
            return vec![rich_player_for_scene(name)];
        }
        let make = |id| super::scene_player(id, &scene_age_id(name));
        if name.starts_with("wall_transitions_") {
            vec![make(PlayerId::PLAYER_1), make(PlayerId::PLAYER_2)]
        } else {
            vec![make(PlayerId::PLAYER_1)]
        }
    }

    fn rich_player_for_scene(name: &str) -> PlayerSnapshot {
        PlayerSnapshot {
            id: PlayerId::PLAYER_1,
            resources: ResourceBundle::new(5000, 5000, 5000)
                .with_gold(5000)
                .with_knowledge(5000)
                .with_oil(5000),
            storage: ResourceBundle::new(10_000, 10_000, 10_000)
                .with_gold(10_000)
                .with_knowledge(10_000)
                .with_oil(10_000),
            population: 0,
            population_cap: 50,
            current_age: AgeId::new(scene_age_id(name)),
            researched_techs: vec![scene_age_id(name)],
            income: ResourceBundle::ZERO,
            ordered: vec![],
            status: shared::PlayerStatus::Playing,
            capital: None,
            land_share: 0,
            settled_share: 0,
            wins_at: None,
            classic: Default::default(),
            trade_roads: vec![],
            ruler: None,
            rares: vec![],
            looted: ResourceBundle::ZERO,
            goals: vec![],
            resigned: false,
        }
    }

    fn scene_age_id(name: &str) -> String {
        if name.contains("modern") {
            "modern_age".to_string()
        } else if name.contains("medieval") {
            "medieval_age".to_string()
        } else if name.contains("industrial") {
            "industrial_age".to_string()
        } else {
            "classical_age".to_string()
        }
    }

    /// Five gatehouses in a row (0–4 ladder rungs fitted), one owner.
    fn build_gates_row(
        next_id: &mut impl FnMut() -> EntityId,
        along_x: bool,
        name: &str,
    ) -> Vec<EntitySnapshot> {
        let diagonal = name.starts_with("gates_row_diag");
        let centers = if diagonal {
            [-6, -3, 0, 3, 6]
        } else {
            [-16, -8, 0, 8, 16]
        };
        let owner = PlayerId::PLAYER_1;
        let mut out = Vec::new();
        for (i, &c) in centers.iter().enumerate() {
            let (gx, gz) = if diagonal {
                (c, -c)
            } else if along_x {
                (c, 0)
            } else {
                (0, c)
            };
            let mut gate = wall_piece(next_id(), owner, gx, gz);
            gate.entity_type = EntityType::Building(BuildingType::Gate);
            gate.gate_upgrades = GateUpgrade::ALL.iter().take(i).copied().collect();
            out.push(gate);
        }
        if diagonal {
            for x in -10..=10 {
                if !centers.contains(&x) {
                    out.push(wall_piece(next_id(), owner, x, -x));
                }
            }
        } else if along_x {
            for x in -24..=24 {
                if centers.contains(&x) {
                    continue;
                }
                out.push(wall_piece(next_id(), owner, x, 0));
            }
        } else {
            for z in -24..=24 {
                if centers.contains(&z) {
                    continue;
                }
                out.push(wall_piece(next_id(), owner, 0, z));
            }
        }
        out
    }

    /// One gate for a command-card capture (`PANEL_GATE`), with `rungs` fitted.
    fn build_gate_panel(rungs: usize) -> Vec<EntitySnapshot> {
        let owner = PlayerId::PLAYER_1;
        let mut out = Vec::new();
        let mut next = 42u64;
        let mut next_id = || {
            next += 1;
            EntityId(next)
        };
        let mut gate = wall_piece(PANEL_GATE, owner, 0, 0);
        gate.entity_type = EntityType::Building(BuildingType::Gate);
        gate.gate_upgrades = GateUpgrade::ALL.iter().take(rungs).copied().collect();
        out.push(gate);
        for x in -4..=4 {
            if x == 0 {
                continue;
            }
            out.push(wall_piece(next_id(), owner, x, 0));
        }
        out
    }

    fn build_gatehouse_ends(
        next_id: &mut impl FnMut() -> EntityId,
        along_x: bool,
    ) -> Vec<EntitySnapshot> {
        let _ = next_id;
        build_gatehouse_late(along_x, true)
    }

    /// Straight run with one gate; fixed ids. Early: wing walls under construction.
    fn build_gatehouse_late(along_x: bool, finished_wings: bool) -> Vec<EntitySnapshot> {
        let owner = PlayerId::PLAYER_1;
        let mut out = Vec::new();
        let wing = |x: i32, z: i32| (x, z);
        if along_x {
            for x in -5_i32..=5 {
                let id = EntityId(600 + (x + 5) as u64);
                if x == 0 {
                    let mut gate = wall_piece(id, owner, x, 0);
                    gate.entity_type = EntityType::Building(BuildingType::Gate);
                    out.push(gate);
                } else {
                    let mut piece = wall_piece(id, owner, x, 0);
                    if !finished_wings && (wing(-1, 0) == (x, 0) || wing(1, 0) == (x, 0)) {
                        piece.construction = Some(0.5);
                    }
                    out.push(piece);
                }
            }
        } else {
            for z in -5_i32..=5 {
                let id = EntityId(700 + (z + 5) as u64);
                if z == 0 {
                    let mut gate = wall_piece(id, owner, 0, z);
                    gate.entity_type = EntityType::Building(BuildingType::Gate);
                    out.push(gate);
                } else {
                    let mut piece = wall_piece(id, owner, 0, z);
                    if !finished_wings && (wing(0, -1) == (0, z) || wing(0, 1) == (0, z)) {
                        piece.construction = Some(0.5);
                    }
                    out.push(piece);
                }
            }
        }
        out
    }

    /// Nikolay's stepped wall; fixed ids on every tile. Early: wing walls under construction.
    fn build_gates_stepped(finished_wings: bool) -> Vec<EntitySnapshot> {
        let owner = PlayerId::PLAYER_1;
        #[derive(Clone, Copy)]
        enum Kind {
            Wall,
            Wing,
            Gate,
        }
        const LAYOUT: [(u64, i32, i32, Kind); 18] = [
            (801, -1, 4, Kind::Wall),
            (802, 0, 4, Kind::Wall),
            (810, 0, 2, Kind::Gate),
            (811, 0, 3, Kind::Wing),
            (812, 0, 1, Kind::Wing),
            (820, 0, 0, Kind::Wall),
            (821, 1, 0, Kind::Wall),
            (822, 1, -1, Kind::Wall),
            (823, 1, -2, Kind::Wall),
            (824, 2, -2, Kind::Wall),
            (825, 2, -3, Kind::Wall),
            (826, 2, -4, Kind::Wall),
            (830, 3, -5, Kind::Gate),
            (831, 3, -4, Kind::Wing),
            (832, 3, -6, Kind::Wing),
            (840, 4, -6, Kind::Wall),
            (841, 4, -7, Kind::Wall),
            (842, 5, -7, Kind::Wall),
        ];
        LAYOUT
            .into_iter()
            .map(|(id, x, z, kind)| {
                let mut piece = wall_piece(EntityId(id), owner, x, z);
                match kind {
                    Kind::Gate => {
                        piece.entity_type = EntityType::Building(BuildingType::Gate);
                    }
                    Kind::Wing if !finished_wings => {
                        piece.construction = Some(0.5);
                    }
                    _ => {}
                }
                piece
            })
            .collect()
    }

    fn build_gates_stair(next_id: &mut impl FnMut() -> EntityId) -> Vec<EntitySnapshot> {
        let owner = PlayerId::PLAYER_1;
        let mut out = build_diagonal_border(next_id, owner);
        out.push(wall_piece(next_id(), owner, 22, 34));
        let mut corner_gate = wall_piece(next_id(), owner, 23, 34);
        corner_gate.entity_type = EntityType::Building(BuildingType::Gate);
        out.push(corner_gate);
        let mut stair_gate = wall_piece(next_id(), owner, 28, 28);
        stair_gate.entity_type = EntityType::Building(BuildingType::Gate);
        out.push(stair_gate);
        out
    }

    fn build_real_plan(next_id: &mut impl FnMut() -> EntityId) -> Vec<EntitySnapshot> {
        let map = shared::GameMap::generate(shared::map::MapKind::Open, 1, 40);
        let claims = [shared::territory::Claim {
            radius: 12.0,
            ..shared::territory::Claim::new(1, PlayerId::PLAYER_1, 0.0, 0.0)
        }];
        let territory = shared::Territory::compute(map.half(), &claims);
        let me = PlayerId::PLAYER_1;
        let from = snap_to_border(&map, &territory, me, 14.0, 0.0).unwrap();
        let to = snap_to_border(&map, &territory, me, 0.0, 14.0).unwrap();
        let plan = wall_plan(
            &map,
            &territory,
            me,
            from,
            to,
            &TileGround::default(),
            |_, _| false,
        )
        .unwrap();
        plan.into_iter()
            .map(|piece| {
                let mut e = wall_piece(next_id(), me, piece.tile.0, piece.tile.1);
                if piece.gate {
                    e.entity_type = EntityType::Building(BuildingType::Gate);
                }
                e
            })
            .collect()
    }

    fn build_diagonal_border(
        next_id: &mut impl FnMut() -> EntityId,
        owner: PlayerId,
    ) -> Vec<EntitySnapshot> {
        let mut out = Vec::new();
        let (mut x, mut z) = (22, 34);
        out.push(wall_piece(next_id(), owner, x, z));
        x += 1;
        out.push(wall_piece(next_id(), owner, x, z));
        for _ in 0..10 {
            z -= 1;
            out.push(wall_piece(next_id(), owner, x, z));
            x += 1;
            out.push(wall_piece(next_id(), owner, x, z));
        }
        z -= 1;
        out.push(wall_piece(next_id(), owner, x, z));
        x += 1;
        out.push(wall_piece(next_id(), owner, x, z));
        out
    }

    fn border_diag_focus() -> (f32, f32) {
        (27.0, 30.0)
    }

    fn wall_centroid(entities: &[EntitySnapshot]) -> (f32, f32) {
        let (mut sx, mut sz, mut n) = (0.0_f32, 0.0_f32, 0.0_f32);
        for entity in entities {
            if matches!(
                entity.entity_type,
                EntityType::Building(b) if b.is_wall() || b == BuildingType::Gate
            ) {
                sx += entity.position[0];
                sz += entity.position[2];
                n += 1.0;
            }
        }
        if n > 0.0 {
            (sx / n, sz / n)
        } else {
            (0.0, 0.0)
        }
    }

    fn real_plan_gatehouse_focus(entities: &[EntitySnapshot]) -> (f32, f32) {
        if let Some(gate) = entities
            .iter()
            .find(|e| e.entity_type == EntityType::Building(BuildingType::Gate))
        {
            return (gate.position[0], gate.position[2]);
        }
        wall_centroid(entities)
    }

    fn capture_selection(scene: &str) -> Vec<EntityId> {
        if scene == "army_afloat" {
            vec![AFLOAT_DOCK]
        } else {
            vec![PANEL_GATE]
        }
    }

    /// What the next shot has selected.
    fn shot_selection(capture: &DevCapture, session: &SimSession) -> Vec<EntityId> {
        if super::air::is_air(&capture.scene) {
            return super::air::selected();
        }
        match (super::hud::subjects(&capture.scene), &session.current) {
            (Some(subjects), Some(world)) => {
                super::hud::select(subjects[capture.shot_index], world)
            }
            _ => capture_selection(&capture.scene),
        }
    }

    /// A dockyard and a mixed army. Positions are placeholders: the capture
    /// moves the dockyard onto a shore and the army onto the water beside it.
    fn build_army_afloat() -> Vec<EntitySnapshot> {
        let owner = PlayerId::PLAYER_1;
        let mut dock = wall_piece(AFLOAT_DOCK, owner, 0, 0);
        dock.entity_type = EntityType::Building(BuildingType::Dockyard);
        dock.health = Some((1500, 1500));
        let mut units = Vec::new();
        for (id, kind) in [
            (81, UnitType::Infantry),
            (82, UnitType::Archer),
            (83, UnitType::Cavalry),
            (84, UnitType::Catapult),
        ] {
            let mut unit = soldier_piece(EntityId(id), owner, 0, 0);
            unit.entity_type = EntityType::Unit(kind);
            units.push(unit);
        }
        let mut all = vec![dock];
        all.extend(units);
        all
    }

    fn soldier_piece(eid: EntityId, owner: PlayerId, x: i32, z: i32) -> EntitySnapshot {
        let mut e = wall_piece(eid, owner, x, z);
        e.entity_type = EntityType::Unit(UnitType::Infantry);
        e
    }

    fn build_diag_ew_industrial(next_id: &mut impl FnMut() -> EntityId) -> Vec<EntitySnapshot> {
        let owner = PlayerId::PLAYER_1;
        let mut out = Vec::new();
        let mut pos = (0, 0);
        out.push(wall_piece(next_id(), owner, pos.0, pos.1));
        for _ in 0..3 {
            pos.0 += 1;
            out.push(wall_piece(next_id(), owner, pos.0, pos.1));
        }
        let mut diag = Vec::new();
        for _ in 0..7 {
            pos = (pos.0 + 1, pos.1 - 1);
            diag.push(pos);
        }
        let gate_tile = diag[3];
        for &tile in &diag {
            if tile == gate_tile {
                let mut gate = wall_piece(next_id(), owner, tile.0, tile.1);
                gate.entity_type = EntityType::Building(BuildingType::Gate);
                out.push(gate);
            } else {
                out.push(wall_piece(next_id(), owner, tile.0, tile.1));
            }
        }
        for _ in 0..3 {
            pos.1 -= 1;
            out.push(wall_piece(next_id(), owner, pos.0, pos.1));
        }
        let (gx, gz) = gate_tile;
        out.push(soldier_piece(next_id(), owner, gx + 1, gz + 1));
        out.push(soldier_piece(next_id(), owner, gx - 1, gz - 1));
        out
    }

    fn build_diag_ns_industrial(next_id: &mut impl FnMut() -> EntityId) -> Vec<EntitySnapshot> {
        let owner = PlayerId::PLAYER_1;
        let mut out = Vec::new();
        let mut pos = (0, 0);
        out.push(wall_piece(next_id(), owner, pos.0, pos.1));
        for _ in 0..3 {
            pos.0 += 1;
            out.push(wall_piece(next_id(), owner, pos.0, pos.1));
        }
        let mut diag = Vec::new();
        for _ in 0..7 {
            pos = (pos.0 + 1, pos.1 + 1);
            diag.push(pos);
        }
        let gate_tile = diag[3];
        for &tile in &diag {
            if tile == gate_tile {
                let mut gate = wall_piece(next_id(), owner, tile.0, tile.1);
                gate.entity_type = EntityType::Building(BuildingType::Gate);
                out.push(gate);
            } else {
                out.push(wall_piece(next_id(), owner, tile.0, tile.1));
            }
        }
        for _ in 0..3 {
            pos.1 += 1;
            out.push(wall_piece(next_id(), owner, pos.0, pos.1));
        }
        let (gx, gz) = gate_tile;
        out.push(soldier_piece(next_id(), owner, gx + 1, gz - 1));
        out.push(soldier_piece(next_id(), owner, gx - 1, gz + 1));
        out
    }

    fn build_diag_bend_industrial(next_id: &mut impl FnMut() -> EntityId) -> Vec<EntitySnapshot> {
        let owner = PlayerId::PLAYER_1;
        let mut out = Vec::new();
        let mut pos = (0, 0);
        for _ in 0..5 {
            pos = (pos.0, pos.1 + 1);
            out.push(wall_piece(next_id(), owner, pos.0, pos.1));
            pos = (pos.0 + 1, pos.1 + 1);
            out.push(wall_piece(next_id(), owner, pos.0, pos.1));
        }
        pos = (5, 4);
        for _ in 0..5 {
            pos = (pos.0 + 1, pos.1);
            out.push(wall_piece(next_id(), owner, pos.0, pos.1));
            pos = (pos.0 + 1, pos.1 - 1);
            out.push(wall_piece(next_id(), owner, pos.0, pos.1));
        }
        out
    }

    fn build_diag_turn_industrial(next_id: &mut impl FnMut() -> EntityId) -> Vec<EntitySnapshot> {
        let owner = PlayerId::PLAYER_1;
        let mut out = Vec::new();
        let mut pos = (0, 0);
        out.push(wall_piece(next_id(), owner, pos.0, pos.1));
        for _ in 0..4 {
            pos = (pos.0 + 1, pos.1 - 1);
            out.push(wall_piece(next_id(), owner, pos.0, pos.1));
        }
        for _ in 0..4 {
            pos = (pos.0 + 1, pos.1 + 1);
            out.push(wall_piece(next_id(), owner, pos.0, pos.1));
        }
        for _ in 0..4 {
            pos = (pos.0 + 1, pos.1 - 1);
            out.push(wall_piece(next_id(), owner, pos.0, pos.1));
        }
        out
    }

    /// Whole octagonal enclosure centred on clear grass `(0, 0)`: four 5-tile
    /// straight sides, four 3-tile diagonal sides, one straight gatehouse on
    /// `z = +6`, one face-on diagonal gatehouse at `(+4, +4)`, and one
    /// stepped straight gatehouse at `(+4, -4)` on the end-on side.
    fn build_ring_industrial(next_id: &mut impl FnMut() -> EntityId) -> Vec<EntitySnapshot> {
        let owner = PlayerId::PLAYER_1;
        let (cx, cz) = (0, 0);
        let gates = [(cx, cz + 6), (cx + 4, cz + 4), (cx + 4, cz - 4)];
        let mut tiles = std::collections::BTreeSet::new();
        for x in (cx - 2)..=(cx + 2) {
            tiles.insert((x, cz - 6));
            tiles.insert((x, cz + 6));
        }
        for z in (cz - 2)..=(cz + 2) {
            tiles.insert((cx - 6, z));
            tiles.insert((cx + 6, z));
        }
        for &(dx, dz) in &[
            // NE, end-on, right of the picture (+ stepped wings for straight gate at +4, -4)
            (3, -5),
            (4, -5),
            (4, -4),
            (4, -3),
            (5, -3),
            // SE, face-on
            (5, 3),
            (4, 4),
            (3, 5),
            // SW, end-on, left of the picture
            (-3, 5),
            (-4, 4),
            (-5, 3),
            // NW, face-on
            (-5, -3),
            (-4, -4),
            (-3, -5),
        ] {
            tiles.insert((cx + dx, cz + dz));
        }
        tiles
            .into_iter()
            .map(|(x, z)| {
                let mut e = wall_piece(next_id(), owner, x, z);
                if gates.contains(&(x, z)) {
                    e.entity_type = EntityType::Building(BuildingType::Gate);
                }
                e
            })
            .collect()
    }

    /// Same outline as `build_ring_industrial`, with every diagonal step filled
    /// by its outer tile and both diagonal-side gates using stepped straight
    /// gatehouses, for rendering with `ScreenDiagonalWallSpans` off.
    fn build_ring_stairs_industrial(next_id: &mut impl FnMut() -> EntityId) -> Vec<EntitySnapshot> {
        let owner = PlayerId::PLAYER_1;
        let (cx, cz) = (0, 0);
        let gates = [(cx, cz + 6), (cx + 4, cz + 4), (cx + 4, cz - 4)];
        let mut tiles = std::collections::BTreeSet::new();
        for x in (cx - 2)..=(cx + 2) {
            tiles.insert((x, cz - 6));
            tiles.insert((x, cz + 6));
        }
        for z in (cz - 2)..=(cz + 2) {
            tiles.insert((cx - 6, z));
            tiles.insert((cx + 6, z));
        }
        for &(dx, dz) in &[
            // NE: straight AlongZ gate at (+4, -4), outer fillers (+3, -6) and (+6, -3)
            (3, -6),
            (3, -5),
            (4, -5),
            (4, -4),
            (4, -3),
            (5, -3),
            (6, -3),
            // SE: straight AlongX gate at (+4, +4) with stepped wings (+5, +4)/(+3, +4),
            // outer fillers (+6, +3) and (+3, +6)
            (6, 3),
            (5, 3),
            (5, 4),
            (4, 4),
            (3, 4),
            (3, 5),
            (3, 6),
            // SW: outer fillers (-3, +6), (-4, +5), (-5, +4), (-6, +3)
            (-3, 6),
            (-3, 5),
            (-4, 5),
            (-4, 4),
            (-5, 4),
            (-5, 3),
            (-6, 3),
            // NW: outer fillers (-6, -3), (-5, -4), (-4, -5), (-3, -6)
            (-6, -3),
            (-5, -3),
            (-5, -4),
            (-4, -4),
            (-4, -5),
            (-3, -5),
            (-3, -6),
        ] {
            tiles.insert((cx + dx, cz + dz));
        }
        tiles
            .into_iter()
            .map(|(x, z)| {
                let mut e = wall_piece(next_id(), owner, x, z);
                if gates.contains(&(x, z)) {
                    e.entity_type = EntityType::Building(BuildingType::Gate);
                }
                e
            })
            .collect()
    }

    /// Real multi-transition curved-wall verification scene for each era:
    /// - stage 0 (initial snapshot): curved arc starting mostly under
    ///   construction, bare `gate_small_ew` + `gate_small_x`, 2-tile-thick
    ///   wall block, rival curved wall revealed by Player 1's scout.
    /// - stage 1 (`_build`): piece-by-piece build progress — 4 pieces finish,
    ///   2 remain mid-build (`construction = Some(0.55)`).
    /// - stage 2 (`_damage_destroy`): damaged curved wall piece (`hp = 35%`,
    ///   weathered tint + health bar + selection ring at drawn position) and
    ///   neighbour piece destroyed/removed so the curve cleanly re-forms.
    /// - stage 3 (`_upgrade`): both bare gates upgraded with era-appropriate
    ///   weapon fittings (selection ring on the upgraded `gate_small_ew`).
    /// - stage 4 (`_fog`): scout retreats so real fog of war closes over half
    ///   of the rival's curved wall while the other half stays revealed.
    const TRANSITION_DAMAGED_ID: EntityId = EntityId(105);
    const TRANSITION_EW_GATE_ID: EntityId = EntityId(108);

    fn build_wall_transitions_stage(name: &str, stage: u8) -> Vec<EntitySnapshot> {
        let p1 = PlayerId::PLAYER_1;
        let p2 = PlayerId::PLAYER_2;
        let mut out = Vec::new();

        // Main curved arc for Player 1: sweeps horizontally across the bottom
        // (`gate_small_ew` at index 7) then curves up along X (`gate_small_x`
        // at index 12). Fixed stable IDs 101..=115 across all stages.
        let arc: &[(i32, i32, bool)] = &[
            (-7, 5, false),  // 101
            (-6, 4, false),  // 102
            (-5, 3, false),  // 103
            (-4, 2, false),  // 104
            (-3, 1, false),  // 105: damaged in stage 2+
            (-2, 0, false),  // 106: destroyed/removed in stage 2+
            (-1, -1, false), // 107
            (0, -2, true),   // 108: gate_small_ew (bare -> upgraded stage 3+)
            (1, -3, false),  // 109
            (2, -4, false),  // 110
            (3, -4, false),  // 111
            (4, -4, false),  // 112
            (5, -4, true),   // 113: gate_small_x (bare -> upgraded stage 3+)
            (6, -4, false),  // 114
            (7, -4, false),  // 115
        ];

        for (i, &(x, z, is_gate)) in arc.iter().enumerate() {
            let id = EntityId(101 + i as u64);
            // Stage 2+: piece 106 is destroyed/removed so the curve re-forms.
            if stage >= 2 && id == EntityId(106) {
                continue;
            }
            let mut e = wall_piece(id, p1, x, z);
            if is_gate {
                e.entity_type = EntityType::Building(BuildingType::Gate);
            }
            // Stage 0: pieces 103..=108 under construction (0.25).
            // Stage 1: pieces 103..=106 finished, 107..=108 mid-build (0.55).
            // Stage 2+: all remaining pieces finished.
            if stage == 0 && (2..=7).contains(&i) {
                e.construction = Some(0.25);
                e.health = Some((120, 500));
            } else if stage == 1 && (6..=7).contains(&i) {
                e.construction = Some(0.55);
                e.health = Some((260, 500));
            }
            // Stage 2+: piece 105 is heavily damaged (35% HP).
            if stage >= 2 && id == TRANSITION_DAMAGED_ID {
                e.health = Some((175, 500));
            }
            // Stage 3+: both gates fitted with weapon upgrades.
            if stage >= 3 && is_gate {
                e.gate_upgrades = if name.contains("modern") {
                    vec![
                        GateUpgrade::Arrows,
                        GateUpgrade::Crossbows,
                        GateUpgrade::GunPorts,
                        GateUpgrade::MachineGuns,
                    ]
                } else if name.contains("industrial") {
                    vec![
                        GateUpgrade::Arrows,
                        GateUpgrade::Crossbows,
                        GateUpgrade::GunPorts,
                    ]
                } else {
                    vec![GateUpgrade::Arrows]
                };
            }
            out.push(e);
        }

        // Two-tile-thick wall block (2x3) belonging to Player 1 beside the arc
        // to verify multi-link thick walls render cleanly across all 3 eras.
        let thick: &[(i32, i32)] = &[(-7, -1), (-6, -1), (-5, -1), (-7, 0), (-6, 0), (-5, 0)];
        for (i, &(x, z)) in thick.iter().enumerate() {
            out.push(wall_piece(EntityId(201 + i as u64), p1, x, z));
        }

        // Rival (Player 2, red) curved wall with a gate positioned far enough
        // behind Player 1's wall that when the scout retreats in stage 4, real
        // fog of war closes right across the middle of the rival wall.
        let rival_arc: &[(i32, i32, bool)] = &[
            (-2, 13, false),
            (-1, 12, false),
            (0, 11, false),
            (1, 10, true),
            (2, 9, false),
            (3, 8, false),
            (4, 7, false),
            (5, 6, false),
            (6, 5, false),
            (7, 4, false),
        ];
        for (i, &(x, z, is_gate)) in rival_arc.iter().enumerate() {
            let mut e = wall_piece(EntityId(301 + i as u64), p2, x, z);
            if is_gate {
                e.entity_type = EntityType::Building(BuildingType::Gate);
            }
            out.push(e);
        }

        // Player 1 scout: stands beside the rival wall in stages 0..=3, then
        // moves to the left end in stage 4 so the left half of the rival wall
        // stays revealed while the right half disappears into fog.
        let (sx, sz) = if stage < 4 { (2, 8) } else { (-5, 11) };
        let mut scout = wall_piece(EntityId(401), p1, sx, sz);
        scout.entity_type = EntityType::Unit(UnitType::Scout);
        scout.health = Some((100, 100));
        out.push(scout);

        out
    }

    /// Hand-laid curved wall joint test scene: free ends, straight run with
    /// gate, L corner, T junction, face-on and end-on diagonal runs with gates,
    /// a two-along-one-diagonal stretch, and soldiers in front of / behind walls.
    fn build_curved_joints_industrial(
        next_id: &mut impl FnMut() -> EntityId,
    ) -> Vec<EntitySnapshot> {
        let owner = PlayerId::PLAYER_1;
        let mut out = Vec::new();
        let gates = [(2, 0), (7, 7), (6, -7)];
        let wall_tiles = [
            // Strip A: free end -> straight + gate -> L corner -> T junction -> end-on NS diagonal + gate
            (0, 0),
            (1, 0),
            (2, 0),
            (3, 0),
            (4, 0),
            (5, 0),
            (5, 1),
            (5, 2),
            (5, 3),
            (4, 3),
            (3, 3),
            (5, 4),
            (5, 5),
            (6, 6),
            (7, 7),
            (8, 8),
            (9, 9),
            // Strip B: face-on EW diagonal + gate -> two along +X then one diagonal (+x, -z) repeated
            (4, -5),
            (5, -6),
            (6, -7),
            (7, -8),
            (8, -9),
            (9, -9),
            (10, -9),
            (11, -10),
            (12, -10),
            (13, -10),
            (14, -11),
            (15, -11),
            (16, -11),
        ];
        for (x, z) in wall_tiles {
            let mut e = wall_piece(next_id(), owner, x, z);
            if gates.contains(&(x, z)) {
                e.entity_type = EntityType::Building(BuildingType::Gate);
            }
            out.push(e);
        }
        // Soldiers standing just in front of and just behind the walls.
        for (sx, sz) in [
            (3.2, -0.75),  // in front of straight wall
            (3.8, 0.85),   // behind straight brick wall
            (4.7, -6.5),   // in front of face-on diagonal
            (7.5, -7.2),   // behind face-on diagonal
            (10.5, -10.5), // in front of slanted 2-along-1-diag stretch
            (12.6, -9.2),  // behind slanted stretch
            (6.0, 6.9),    // beside end-on diagonal
            (8.0, 7.1),    // opposite side of end-on diagonal
        ] {
            let mut s = soldier_piece(next_id(), owner, 0, 0);
            s.position = [sx, 0.0, sz];
            out.push(s);
        }
        out
    }

    fn wall_piece(eid: EntityId, owner: PlayerId, x: i32, z: i32) -> EntitySnapshot {
        super::scene_piece(
            eid,
            owner,
            EntityType::Building(BuildingType::Wall),
            x as f32,
            z as f32,
        )
    }

    /// Plan and append finished wall/gate entities around player 1's real
    /// starting territory in stretches within `MAX_WALL_TILES`.
    pub(crate) fn wall_real_empire_snapshot(
        snapshot: &mut WorldSnapshot,
        info: &crate::session::MatchInfo,
        tc: (f32, f32),
        age_id: &str,
    ) {
        let player = PlayerId::PLAYER_1;
        if let Some(p) = snapshot.players.iter_mut().find(|p| p.id == player) {
            p.current_age = AgeId::new(age_id);
            if !p.researched_techs.iter().any(|t| t == age_id) {
                p.researched_techs.push(age_id.to_string());
            }
        }
        let map = info.map();
        let territory = info.territory();
        let roads = info.roads();
        let mut occupants: Vec<Occupant> = snapshot
            .entities
            .iter()
            .filter_map(|e| {
                let EntityType::Building(b) = e.entity_type else {
                    return None;
                };
                let size = info.building_def(b)?.footprint;
                Some(Occupant {
                    x: e.position[0],
                    z: e.position[2],
                    size,
                    kind: OccupantKind::Building(b),
                    owner: e.owner,
                    claimed: false,
                })
            })
            .collect();
        for n in info.nodes() {
            occupants.push(Occupant {
                x: n.position[0],
                z: n.position[2],
                size: n.resource.footprint(),
                kind: OccupantKind::Resource(n.resource),
                owner: None,
                claimed: false,
            });
        }
        for site in info.rares() {
            occupants.push(Occupant {
                x: site.position[0],
                z: site.position[2],
                size: SITE_SIZE,
                kind: OccupantKind::Rare,
                owner: None,
                claimed: false,
            });
        }
        let initial_ground = TileGround::new(&occupants);
        let reach = BORDER_RADIUS as i32 + 6;
        let (cx, cz) = (tc.0.round() as i32, tc.1.round() as i32);
        let mut border_tiles = std::collections::BTreeSet::new();
        for z in (cz - reach)..=(cz + reach) {
            for x in (cx - reach)..=(cx + reach) {
                if shared::walls::on_border(map, territory, player, x, z) {
                    border_tiles.insert((x, z));
                }
            }
        }

        // Group border tiles into 4-connected components (closed ring or coast-to-coast arcs).
        let mut unvisited = border_tiles;
        let mut stretches: Vec<((i32, i32), (i32, i32))> = Vec::new();
        while let Some(&seed) = unvisited.iter().next() {
            let mut comp = Vec::new();
            let mut queue = std::collections::VecDeque::from([seed]);
            unvisited.remove(&seed);
            while let Some(t) = queue.pop_front() {
                comp.push(t);
                for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let n = (t.0 + dx, t.1 + dz);
                    if unvisited.remove(&n) {
                        queue.push_back(n);
                    }
                }
            }
            if comp.len() < 4 {
                continue;
            }
            let angle = |t: (i32, i32)| (t.1 as f32 - tc.1).atan2(t.0 as f32 - tc.0);
            comp.sort_by(|&a, &b| angle(a).total_cmp(&angle(b)));
            let m = comp.len();
            let (gap_idx, max_gap) = (0..m)
                .map(|i| {
                    let a = angle(comp[i]);
                    let b = angle(comp[(i + 1) % m]);
                    let mut d = b - a;
                    if d < 0.0 {
                        d += std::f32::consts::TAU;
                    }
                    (i, d)
                })
                .max_by(|x, y| x.1.total_cmp(&y.1))
                .unwrap();
            let is_open_arc = max_gap > 0.25;
            let ordered: Vec<(i32, i32)> = if is_open_arc {
                ((gap_idx + 1)..m)
                    .chain(0..=gap_idx)
                    .map(|i| comp[i])
                    .filter(|&(x, z)| initial_ground.at(x, z) == WallGround::Open)
                    .collect()
            } else {
                comp.into_iter()
                    .filter(|&(x, z)| initial_ground.at(x, z) == WallGround::Open)
                    .collect()
            };
            if ordered.len() < 2 {
                continue;
            }
            if is_open_arc {
                let parts = (ordered.len() / 50).max(1);
                for p in 0..parts {
                    let a = ordered[p * (ordered.len() - 1) / parts];
                    let b = ordered[(p + 1) * (ordered.len() - 1) / parts];
                    if a != b {
                        stretches.push((a, b));
                    }
                }
            } else {
                let parts = 4;
                let anchors: Vec<(i32, i32)> = (0..parts)
                    .map(|p| ordered[(p * ordered.len() / parts) % ordered.len()])
                    .collect();
                for p in 0..parts {
                    stretches.push((anchors[p], anchors[(p + 1) % parts]));
                }
            }
        }

        let mut next_id = snapshot.entities.iter().map(|e| e.id.0).max().unwrap_or(0) + 1;
        let mut placed_tiles = std::collections::BTreeSet::new();
        let mut total_pieces = 0usize;
        let mut total_gates = 0usize;
        for &(from, to) in &stretches {
            let ground = TileGround::new(&occupants);
            let is_road = |x: i32, z: i32| roads.is_road(x, z);
            let plan = wall_plan(map, territory, player, from, to, &ground, is_road);
            let Some(plan) = plan else {
                continue;
            };
            for piece in plan {
                if !placed_tiles.insert(piece.tile) {
                    continue;
                }
                let kind = if piece.gate {
                    total_gates += 1;
                    BuildingType::Gate
                } else {
                    BuildingType::Wall
                };
                total_pieces += 1;
                occupants.push(Occupant {
                    x: piece.tile.0 as f32,
                    z: piece.tile.1 as f32,
                    size: 1,
                    kind: OccupantKind::Building(kind),
                    owner: Some(player),
                    claimed: false,
                });
                let mut entity = wall_piece(EntityId(next_id), player, piece.tile.0, piece.tile.1);
                next_id += 1;
                entity.entity_type = EntityType::Building(kind);
                snapshot.entities.push(entity);
            }
        }
        info!(
            "Empire wall capture (age={age_id}): tc=({:.1},{:.1}), stretches={}, pieces={}, gates={}",
            tc.0, tc.1, stretches.len(), total_pieces, total_gates
        );
    }

    fn town_focus(entities: &[EntitySnapshot], owner: PlayerId) -> (f32, f32) {
        entities
            .iter()
            .find(|e| {
                e.owner == Some(owner)
                    && e.entity_type == EntityType::Building(BuildingType::TownCenter)
            })
            .map(|e| (e.position[0], e.position[2]))
            .unwrap_or((0.0, 0.0))
    }

    fn empire_shot_focus(shot_stem: &str, entities: &[EntitySnapshot]) -> (f32, f32) {
        let tc = town_focus(entities, PlayerId::PLAYER_1);
        let shot_base = shot_stem
            .strip_suffix("_2t")
            .or_else(|| shot_stem.strip_suffix("_3t"))
            .or_else(|| shot_stem.strip_suffix("_4t"))
            .unwrap_or(shot_stem);
        if shot_base.ends_with("_face_on") {
            // Arc nearest the camera (lowest x + z).
            (tc.0 - 15.5, tc.1 - 15.5)
        } else if shot_base.ends_with("_end_on") {
            // Right-hand end-on arc (highest x - z).
            (tc.0 + 15.5, tc.1 - 15.5)
        } else if shot_base.ends_with("_straight_gate") {
            // Stretch between face-on and right end-on arcs (z ≈ tc.1 - 21.5).
            (tc.0, tc.1 - 21.5)
        } else if shot_base.ends_with("_left") {
            // Left-hand end-on arc of the Open ring (lowest x - z).
            (tc.0 - 15.5, tc.1 + 15.5)
        } else if shot_base.ends_with("_right") {
            // Right-hand end-on arc of the Open ring (highest x - z).
            (tc.0 + 15.5, tc.1 - 15.5)
        } else if shot_base.ends_with("_top") {
            // Far face-on arc of the Open ring (highest x + z).
            (tc.0 + 15.5, tc.1 + 15.5)
        } else {
            tc
        }
    }

    fn scene_camera_focus(scene: &str, entities: &[EntitySnapshot], shot_stem: &str) -> (f32, f32) {
        if scene.starts_with("library_projects") {
            return (0., 0.);
        }
        if scene.starts_with("silo_") {
            return if scene == "silo_ready" {
                (-6., 6.)
            } else {
                (-1., -1.)
            };
        }
        if let Some(origin) = super::field_review::origin(scene) {
            return origin;
        }
        let close = shot_stem.ends_with("_close");
        if scene == "streets_ai" {
            town_focus(entities, PlayerId::PLAYER_2)
        } else if scene == "streets" {
            // Town at (3, 3) in the study. The close shot follows the farm lane.
            let (x, z) = town_focus(entities, PlayerId::PLAYER_1);
            if close {
                (x - 8.70, z - 4.72)
            } else {
                (x - 2.12, z - 2.12)
            }
        } else if scene == "courtyard" {
            (0.55, 0.55)
        } else if scene == "waterfront" {
            if close {
                (50.25, 30.2)
            } else {
                (53.2, 30.4)
            }
        } else if matches!(scene, "medieval_people" | "team_colors") {
            (0., 0.)
        } else if is_real_empire_scene(scene) {
            empire_shot_focus(shot_stem, entities)
        } else if scene.starts_with("gate_panel") || scene.starts_with("gates_row") {
            wall_centroid(entities)
        } else if scene.starts_with("gates_stair") {
            border_diag_focus()
        } else if scene == "real_plan" {
            if close {
                real_plan_gatehouse_focus(entities)
            } else {
                wall_centroid(entities)
            }
        } else if scene.starts_with("gatehouse_ends") || scene.starts_with("gatehouse_late") {
            wall_centroid(entities)
        } else if scene.starts_with("gates_stepped_late") {
            (1.0, -1.5)
        } else if scene.starts_with("border_diag") {
            border_diag_focus()
        } else if scene_stem(scene).starts_with("diag_") {
            wall_centroid(entities)
        } else if scene == "army_afloat" {
            let at = |kind: EntityType| {
                entities
                    .iter()
                    .find(|e| e.entity_type == kind)
                    .map(|e| (e.position[0], e.position[2]))
            };
            if close {
                at(EntityType::Unit(UnitType::Catapult)).unwrap_or((0.0, 0.0))
            } else {
                // The dockyard and the army, not the middle of the island.
                let (mut sx, mut sz, mut n) = (0.0_f32, 0.0_f32, 0.0_f32);
                for entity in entities {
                    sx += entity.position[0];
                    sz += entity.position[2];
                    n += 1.0;
                }
                if n > 0.0 {
                    (sx / n, sz / n)
                } else {
                    (0.0, 0.0)
                }
            }
        } else if scene.starts_with("wall_transitions_") {
            if shot_stem.contains("_fog_") {
                (2.0, 9.0)
            } else {
                (-1.0, -1.0)
            }
        } else if scene == "worksites" {
            // Ground points sit low-left of the scaffold sprites.
            framed_focus(-32., 0.)
        } else if scene == "breeze" {
            framed_focus(-32., -12.)
        } else {
            wall_centroid(entities)
        }
    }

    fn framed_focus(screen_x: f32, screen_y: f32) -> (f32, f32) {
        let grid = screen_to_grid(Vec2::new(screen_x, screen_y));
        (grid.x, grid.y)
    }

    fn dev_capture_tick(
        mut capture: ResMut<DevCapture>,
        mut commands: Commands,
        mut session: NonSendMut<SimSession>,
        mut placement: ResMut<crate::input::BuildingPlacementState>,
        mut selection: ResMut<crate::input::SelectionState>,
        mut groups: ResMut<crate::control_groups::ControlGroups>,
        walk: Option<ResMut<super::walk::Walk>>,
        art: Option<Res<ArtAssets>>,
        loading: Res<MatchArtLoading>,
        terrain: Query<(), With<crate::render::TerrainChunk>>,
        mut camera: Query<
            (
                &mut Transform,
                &mut Projection,
                &mut crate::camera::CameraState,
            ),
            With<crate::camera::MainCamera>,
        >,
    ) {
        if capture.awaiting_save || capture.shot_index >= capture.shots.len() {
            return;
        }
        if capture.phase == Phase::WaitingArt {
            if loading.waiting() || art.is_none() || terrain.is_empty() {
                return;
            }
            let air = super::hud::subjects(&capture.scene)
                .filter(|_| super::air::is_air(&capture.scene))
                .map(|subjects| super::air::stage(subjects[capture.shot_index], capture.sequence));
            if capture.show_hud {
                selection.active_player = session.player;
                selection.select(shot_selection(&capture, &session));
                if capture.scene == "library_projects_tree" {
                    placement.research_tree = Some(PANEL_GATE);
                }
            }
            if let Some(world) = &session.current {
                for (i, members) in super::hud::groups(world).into_iter().enumerate() {
                    groups.set(i + 1, members);
                }
            }
            let zoom = air.map_or(capture.shots[capture.shot_index].0, |(_, zoom)| zoom);
            if let Ok((mut transform, mut projection, mut state)) = camera.single_mut() {
                state.zoom = zoom;
                if let Projection::Orthographic(ref mut ortho) = *projection {
                    ortho.scale = zoom;
                }
                let shot_stem = capture.shots[capture.shot_index]
                    .1
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("");
                let entities = session
                    .current
                    .as_ref()
                    .map(|snapshot| snapshot.entities.as_slice())
                    .unwrap_or(&[]);
                let (fx, fz) = match &session.current {
                    _ if air.is_some() => air.map_or((0., 0.), |(focus, _)| focus.into()),
                    Some(world) if super::hud::subjects(&capture.scene).is_some() => {
                        super::hud::focus(&selection.selected, world)
                    }
                    _ => scene_camera_focus(&capture.scene, entities, shot_stem),
                };
                let screen = grid_to_screen(fx, fz);
                transform.translation = Vec3::new(screen.x, screen.y, transform.translation.z);
            }
            capture.phase = Phase::Settled;
            if let Some(mut walk) = walk {
                // The match is ready: the script takes over from here.
                walk.held = false;
                return;
            }
            // Unit sheets load after the terrain. The army needs them.
            capture.settle_frames = if air.is_some() {
                super::air::frames(capture.sequence)
            } else if matches!(
                capture.scene.as_str(),
                "army_afloat"
                    | "medieval_people"
                    | "courtyard"
                    | "waterfront"
                    | "team_colors"
                    | "worksites"
                    | "streets"
                    | "streets_ai"
                    | "breeze"
            ) {
                CAPTURE_WAIT_FRAMES * 3
            } else {
                CAPTURE_WAIT_FRAMES
            };
            return;
        }
        if walk.is_some() {
            return;
        }
        if capture.scene.starts_with("wall_transitions_") {
            // Each pair of shots (normal, close) advances the snapshot to the
            // next real transition stage:
            // shots 0..1 -> stage 1 (build progress after stage 0)
            // shots 2..3 -> stage 2 (damaged + destroyed after stage 1)
            // shots 4..5 -> stage 3 (gates upgraded after stage 2)
            // shots 6..7 -> stage 4 (fog closing over rival wall after stage 3)
            let wanted_stage = (capture.shot_index / 2 + 1) as u8;
            let wanted_tick = 100 + wanted_stage as u64;
            let cur_tick = session.current.as_ref().map_or(0, |s| s.tick);
            if cur_tick < wanted_tick {
                let mut next_snap = WorldSnapshot::new(wanted_tick);
                next_snap.players = players_for_scene(&capture.scene);
                next_snap.entities = build_wall_transitions_stage(&capture.scene, wanted_stage);
                next_snap.entities.sort_by_key(|e| e.id);
                session.show(next_snap, true);
                selection.active_player = PlayerId::PLAYER_1;
                if wanted_stage == 2 {
                    selection.select(vec![TRANSITION_DAMAGED_ID]);
                } else if wanted_stage == 3 {
                    selection.select(vec![TRANSITION_EW_GATE_ID]);
                } else {
                    selection.select(Vec::new());
                }
                capture.settle_frames = CAPTURE_WAIT_FRAMES;
                return;
            }
        }
        // How many of the last frames a sequence saves.
        let mut filmed = 40;
        if capture.settle_frames > 0 {
            super::field_review::advance(
                &capture.scene,
                capture.settle_frames,
                capture.sequence,
                &mut session,
            );
            if super::air::is_air(&capture.scene) {
                filmed = super::air::frames(true);
                let all = super::air::frames(capture.sequence);
                super::air::advance(all - capture.settle_frames, capture.sequence, &mut session);
            }
            if capture.show_hud {
                selection.active_player = session.player;
                selection.select(shot_selection(&capture, &session));
            }
            capture.settle_frames -= 1;
            if capture.settle_frames > 0 && !(capture.sequence && capture.settle_frames < filmed) {
                return;
            }
            if scene_uses_late_promotion(&capture.scene) && !capture.late_promoted {
                if let Some(current) = session.current.as_ref() {
                    let mut late = build_scene(&capture.scene, true);
                    late.tick = current.tick + 1;
                    session.show(late, true);
                }
                capture.late_promoted = true;
                capture.settle_frames = CAPTURE_WAIT_FRAMES;
                return;
            }
        }
        let mut path = capture.shots[capture.shot_index].1.clone();
        if capture.sequence {
            let stem = path.file_stem().unwrap().to_string_lossy();
            let frame = filmed - 1 - capture.settle_frames;
            path = path.with_file_name(format!("{stem}-{frame:02}.png"));
        }
        let Some(target) = capture.capture_target.clone() else {
            return;
        };
        // The screenshot target has to be the same render target the camera
        // uses, including scale. `Screenshot::image` always uses scale 1,
        // which would miss a retina camera and copy an untouched texture.
        commands
            .spawn(Screenshot(RenderTarget::Image(
                bevy::camera::ImageRenderTarget {
                    handle: target,
                    scale_factor: capture.capture_scale,
                },
            )))
            .observe(save_to_disk(path));
        capture.awaiting_save = capture.settle_frames == 0;
    }

    fn quit_after_screenshot(
        mut capture: Option<ResMut<DevCapture>>,
        saving: Query<Entity, With<Capturing>>,
        mut exit: MessageWriter<AppExit>,
    ) {
        let Some(capture) = capture.as_mut() else {
            return;
        };
        if capture.awaiting_save && saving.is_empty() {
            capture.awaiting_save = false;
            capture.shot_index += 1;
            if capture.shot_index < capture.shots.len() {
                capture.phase = Phase::WaitingArt;
                capture.settle_frames = 0;
                return;
            }
        }
        if capture.shot_index >= capture.shots.len() && !capture.awaiting_save && saving.is_empty()
        {
            exit.write(AppExit::Success);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn capture_replaces_the_native_event_loop_before_startup() {
            let mut app = App::new();
            let launch = |app: &mut App, args: &[&str]| {
                crate::dev_capture::configure(
                    app,
                    crate::configured_plugins(),
                    args.iter().map(std::ffi::OsString::from),
                )
            };
            let normal = launch(&mut app, &[]).unwrap();
            assert!(normal.enabled::<bevy::winit::WinitPlugin>());
            assert!(!normal.enabled::<bevy::app::ScheduleRunnerPlugin>());
            assert!(!app.world().contains_resource::<DevCapture>());

            let headless = launch(
                &mut app,
                &["--dev-capture", "army_afloat", "hud.png", "800x600"],
            )
            .unwrap();
            assert!(!headless.enabled::<bevy::winit::WinitPlugin>());
            assert!(headless.enabled::<bevy::app::ScheduleRunnerPlugin>());
            assert!(headless.enabled::<WindowPlugin>());
            let capture = app.world().resource::<DevCapture>();
            assert_eq!(capture.window_size, (800, 600));
            assert!(capture.show_hud);
            assert_eq!(capture.shots.len(), 2);
        }

        #[test]
        fn incomplete_capture_commands_never_start_interactive_play() {
            for args in [
                &["--dev-capture"][..],
                &["--dev-capture", "breeze"],
                &["--dev-capture", "breeze", "shot.png", "0x600"],
                &["--dev-capture", "breeze", "shot.png", "bad"],
            ] {
                assert!(crate::dev_capture::configure(
                    &mut App::new(),
                    crate::configured_plugins(),
                    args.iter().map(std::ffi::OsString::from),
                )
                .is_err());
            }
        }

        #[test]
        fn street_study_sits_in_each_biome_with_trees_off_the_roads() {
            use shared::{AiDifficulty, Biome, SkirmishSetup};
            let setup = SkirmishSetup {
                map: MapKind::Open,
                ..SkirmishSetup::against_ai(4, AiDifficulty::Medium)
            };
            for biome in Biome::ALL {
                let (world, trees) = super::super::street_lots("medieval_age", biome);
                let mut info =
                    crate::session::MatchInfo::new(DEV_CAPTURE_SEED, &setup, (trees, vec![]));
                info.observe(&world);
                for e in world.entities {
                    let [x, _, z] = e.position;
                    assert_eq!(info.map().biome_at(x, z), biome);
                }
                assert!(info
                    .roads()
                    .tiles()
                    .all(|tile| !info.node_tiles().contains(&tile)));
                assert!(!info.roads().is_empty());
            }
        }

        #[test]
        fn waterfront_lots_and_boats_fit_the_island_and_light_maps() {
            use shared::{Biome, GameMap, Side};
            let setup = shared::SkirmishSetup {
                map: MapKind::Islands,
                ai_opponents: 4,
                fair_starts: false,
                geography: shared::Geography::Original,
                ..Default::default()
            };
            let map = GameMap::for_match(&setup, DEV_CAPTURE_SEED, crate::iso::MAP_HALF);
            let scene = build_scene("waterfront", true);
            for piece in scene.entities {
                let [x, _, z] = piece.position;
                assert_eq!(map.biome_at(x, z), Biome::Desert);
                assert_eq!(
                    map.is_land(x, z),
                    piece.entity_type != EntityType::Unit(UnitType::FishingBoat),
                    "{piece:?}"
                );
                if let EntityType::Building(kind) = piece.entity_type {
                    let side = if kind == BuildingType::TownCenter {
                        5
                    } else {
                        3
                    };
                    for (u, v) in shared::footprint_tiles(side, x, z) {
                        assert!(map.is_land(u as f32, v as f32), "{kind:?} at {u},{v}");
                    }
                    if kind == BuildingType::Dockyard {
                        assert_eq!(shared::coast_side(&map, side, x, z), Some(Side::MinusX));
                    }
                }
            }
        }

        const SCENES: &[&str] = &[
            "silo_ready",
            "library_projects",
            "library_projects_tree",
            "silo_warning",
            "silo_last",
            "silo_impact",
            "gates_row_x",
            "gates_row_z",
            "gates_stair",
            "real_plan",
            "gatehouse_ends_x",
            "gatehouse_ends_z",
            "gatehouse_late_x_industrial",
            "gatehouse_late_x_modern",
            "gatehouse_late_z_industrial",
            "gatehouse_late_z_modern",
            "gates_stepped_late_industrial",
            "gates_stepped_late_modern",
            "gate_panel_classical",
            "gate_panel_classical_fitted",
            "gate_panel_medieval",
            "gate_panel_modern",
            "gate_panel_modern_full",
            "diag_ew_industrial_a",
            "diag_ew_industrial_b",
            "diag_ew_industrial_c",
            "diag_ns_industrial_a",
            "diag_ns_industrial_b",
            "diag_ns_industrial_c",
            "diag_bend_industrial_a",
            "diag_bend_industrial_b",
            "diag_bend_industrial_c",
            "diag_turn_industrial_a",
            "diag_turn_industrial_b",
            "diag_turn_industrial_c",
            "ring_industrial_a",
            "ring_industrial_b",
            "ring_industrial_c",
            "ring_stairs_industrial",
            "curved_joints_industrial",
            "wall_transitions_classical",
            "wall_transitions_industrial",
            "wall_transitions_modern",
            "army_afloat",
            "waterfront",
            "team_colors",
            "courtyard",
            "medieval_people",
            "worksites",
            "breeze",
        ];

        #[test]
        fn transition_scenes_advance_through_build_destroy_upgrade_and_fog() {
            for scene in [
                "wall_transitions_classical",
                "wall_transitions_industrial",
                "wall_transitions_modern",
            ] {
                let s0 = build_wall_transitions_stage(scene, 0);
                let s1 = build_wall_transitions_stage(scene, 1);
                let s2 = build_wall_transitions_stage(scene, 2);
                let s3 = build_wall_transitions_stage(scene, 3);
                let s4 = build_wall_transitions_stage(scene, 4);
                assert!(s0.iter().filter(|e| e.construction.is_some()).count() >= 6);
                assert!(
                    s1.iter().filter(|e| e.construction.is_some()).count()
                        < s0.iter().filter(|e| e.construction.is_some()).count()
                );
                assert!(s2.len() < s1.len(), "expected piece destroyed in stage 2");
                assert!(s2.iter().any(|e| {
                    e.id == TRANSITION_DAMAGED_ID && e.health.is_some_and(|(cur, max)| cur < max)
                }));
                assert!(s3
                    .iter()
                    .any(|e| e.id == TRANSITION_EW_GATE_ID && !e.gate_upgrades.is_empty()));
                let scout3 = s3.iter().find(|e| e.id == EntityId(401)).unwrap();
                let scout4 = s4.iter().find(|e| e.id == EntityId(401)).unwrap();
                assert_ne!(scout3.position, scout4.position);
            }
        }

        #[test]
        fn wall_scenes_with_era_suffixes_still_build() {
            for scene in [
                "gates_stair_medieval",
                "real_plan_industrial",
                "gatehouse_late_x_medieval",
                "gates_stepped_late_medieval",
            ] {
                assert!(!build_scene(scene, true).entities.is_empty(), "{scene}");
            }
        }

        #[test]
        fn every_capture_scene_has_entities_sorted_by_id() {
            for scene in SCENES {
                let snapshot = build_scene(scene, true);
                let ids: Vec<_> = snapshot.entities.iter().map(|e| e.id).collect();
                let mut sorted = ids.clone();
                sorted.sort_by_key(|id| id.0);
                assert_eq!(ids, sorted, "scene {scene}");
            }
        }

        #[test]
        fn gate_panel_scenes_include_the_panel_gate() {
            for scene in [
                "gate_panel_classical",
                "gate_panel_classical_fitted",
                "gate_panel_medieval",
                "gate_panel_modern",
                "gate_panel_modern_full",
            ] {
                let snapshot = build_scene(scene, true);
                assert!(
                    snapshot.entities.iter().any(|e| e.id == PANEL_GATE),
                    "{scene}"
                );
            }
        }
    }
}

#[cfg(not(all(not(target_arch = "wasm32"), debug_assertions)))]
#[allow(dead_code)]
mod imp {
    use bevy::prelude::*;

    pub fn not_capturing(_capture: Option<Res<DevCapture>>) -> bool {
        true
    }

    #[derive(Resource, Clone)]
    pub struct DevCapture;

    #[allow(dead_code)]
    pub(crate) fn snapshot_for_scene(_name: &str) -> shared::WorldSnapshot {
        shared::WorldSnapshot::new(0)
    }
}

#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
pub use imp::{
    end_allowed, hud_allowed, not_capturing, DevCapture, AFLOAT_DOCK, DEV_CAPTURE_SEED, PANEL_GATE,
};

#[cfg(not(all(not(target_arch = "wasm32"), debug_assertions)))]
pub use imp::{not_capturing, DevCapture};

#[cfg(not(all(not(target_arch = "wasm32"), debug_assertions)))]
pub fn hud_allowed(_capture: Option<bevy::prelude::Res<DevCapture>>) -> bool {
    true
}

#[cfg(not(all(not(target_arch = "wasm32"), debug_assertions)))]
pub fn end_allowed(_capture: Option<bevy::prelude::Res<DevCapture>>) -> bool {
    true
}

#[cfg(not(all(not(target_arch = "wasm32"), debug_assertions)))]
#[allow(dead_code)]
pub const PANEL_GATE: shared::EntityId = shared::EntityId(42);

#[cfg(not(all(not(target_arch = "wasm32"), debug_assertions)))]
#[allow(dead_code)]
pub const DEV_CAPTURE_SEED: u64 = 9_001_337;

#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
pub(crate) fn snapshot_for_scene(name: &str) -> shared::WorldSnapshot {
    imp::snapshot_for_scene(name)
}

#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
pub(crate) fn is_real_empire_scene(name: &str) -> bool {
    imp::is_real_empire_scene(name)
}

#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
pub(crate) fn empire_scene_age(name: &str) -> &'static str {
    imp::empire_scene_age(name)
}

#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
pub(crate) fn wall_real_empire_snapshot(
    snapshot: &mut shared::WorldSnapshot,
    info: &crate::session::MatchInfo,
    tc: (f32, f32),
    age_id: &str,
) {
    imp::wall_real_empire_snapshot(snapshot, info, tc, age_id)
}
