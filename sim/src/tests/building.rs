//! Building placement: dry land only, no overlaps, paid for up front; and
//! units trained by the shore step onto land.

use crate::*;
use shared::*;

fn rich_runtime(seed: u64) -> (SimRuntime, SkirmishLayout) {
    let mut runtime = SimRuntime::init(20, seed);
    let layout = runtime.bootstrap_skirmish();
    runtime
        .sim_world_mut()
        .get_player_mut(PlayerId::PLAYER_1)
        .expect("player 1")
        .resources = ResourceBundle::new(5000, 5000, 5000, 5000);
    (runtime, layout)
}

fn build(tick: u64, sequence: u64, building_type: BuildingType, x: i32, z: i32) -> StampedCommand {
    StampedCommand::new(
        tick,
        PlayerId::PLAYER_1,
        sequence,
        GameCommand::Build {
            builder: EntityId::INVALID,
            building_type,
            tile_x: x,
            tile_z: z,
        },
    )
}

fn buildings_at(runtime: &SimRuntime, x: f32, z: f32) -> Vec<BuildingType> {
    runtime
        .get_snapshot()
        .expect("snapshot")
        .entities
        .iter()
        .filter(|e| e.position[0] == x && e.position[2] == z)
        .filter_map(|e| match e.entity_type {
            EntityType::Building(b) => Some(b),
            _ => None,
        })
        .collect()
}

fn resources(runtime: &SimRuntime) -> ResourceBundle {
    runtime
        .get_snapshot()
        .expect("snapshot")
        .players
        .iter()
        .find(|p| p.id == PlayerId::PLAYER_1)
        .expect("player 1")
        .resources
        .clone()
}

/// Last land tile walking east from the start, along the start's row.
fn east_shore(runtime: &SimRuntime, start: (f32, f32)) -> i32 {
    let map = runtime.map();
    let (mut x, z) = (start.0 as i32, start.1 as i32);
    while map.terrain(x + 1, z) == Terrain::Land {
        x += 1;
    }
    x
}

#[test]
fn building_on_land_is_placed_and_paid_for() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (sx, sz) = (layout.start.0 as i32 + 10, layout.start.1 as i32 - 12);
    runtime.enqueue_commands(vec![build(1, 0, BuildingType::Barracks, sx, sz)]);
    runtime.step();
    runtime.step();

    assert_eq!(
        buildings_at(&runtime, sx as f32, sz as f32),
        vec![BuildingType::Barracks]
    );
    let left = resources(&runtime);
    let cost = BuildingType::Barracks.cost();
    assert_eq!(left.wood, 5000 - cost.wood);
    assert_eq!(left.stone, 5000 - cost.stone);
}

#[test]
fn building_on_water_is_refused() {
    let (mut runtime, layout) = rich_runtime(12345);
    let shore = east_shore(&runtime, layout.start);
    let z = layout.start.1 as i32;
    // Centred on the shore tile, a barracks hangs over the water; three
    // tiles out it is entirely in the sea.
    runtime.enqueue_commands(vec![
        build(1, 0, BuildingType::Barracks, shore, z),
        build(1, 1, BuildingType::Barracks, shore + 3, z),
    ]);
    runtime.step();
    runtime.step();

    for x in [shore, shore + 3] {
        assert!(
            buildings_at(&runtime, x as f32, z as f32).is_empty(),
            "built at {x}"
        );
    }
    assert_eq!(
        resources(&runtime),
        ResourceBundle::new(5000, 5000, 5000, 5000)
    );
}

#[test]
fn overlapping_buildings_are_refused() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (sx, sz) = (layout.start.0 as i32, layout.start.1 as i32);
    let site = (sx + 10, sz - 12);
    runtime.enqueue_commands(vec![
        // On top of the starting town center.
        build(1, 0, BuildingType::Barracks, sx + 2, sz),
        // Two barracks on one site in the same tick: only the first stands.
        build(1, 1, BuildingType::Barracks, site.0, site.1),
        build(1, 2, BuildingType::Barracks, site.0 + 1, site.1),
    ]);
    runtime.step();
    runtime.step();

    assert!(buildings_at(&runtime, (sx + 2) as f32, sz as f32).is_empty());
    assert_eq!(
        buildings_at(&runtime, site.0 as f32, site.1 as f32),
        vec![BuildingType::Barracks]
    );
    assert!(buildings_at(&runtime, (site.0 + 1) as f32, site.1 as f32).is_empty());
}

#[test]
fn building_needs_resources() {
    let mut runtime = SimRuntime::init(20, 12345);
    let layout = runtime.bootstrap_skirmish();
    let (x, z) = (layout.start.0 as i32 + 10, layout.start.1 as i32 - 12);
    // The skirmish starts with 200 wood and no stone: not enough for a town center.
    runtime.enqueue_commands(vec![build(1, 0, BuildingType::TownCenter, x, z)]);
    runtime.step();
    runtime.step();
    assert!(buildings_at(&runtime, x as f32, z as f32).is_empty());
}

#[test]
fn units_trained_by_the_shore_spawn_on_land() {
    let (mut runtime, layout) = rich_runtime(12345);
    let map = runtime.map();
    let (sx, sz) = (layout.start.0 as i32, layout.start.1 as i32);

    // Find a town center site on land whose spawn point (2.5 tiles towards +z)
    // lands in the water.
    let obstacles: Vec<Obstacle> = runtime
        .get_snapshot()
        .map(|snapshot| {
            snapshot
                .entities
                .iter()
                .map(|e| Obstacle {
                    x: e.position[0],
                    z: e.position[2],
                    size: match e.entity_type {
                        EntityType::Building(b) => b.footprint(),
                        _ => 1,
                    },
                })
                .collect()
        })
        .unwrap_or_default();
    let site = (-40..=40)
        .flat_map(|dx| (-60..=60).map(move |dz| (sx + dx, sz + dz)))
        .find(|&(x, z)| {
            check_site(
                map,
                BuildingType::TownCenter,
                x,
                z,
                obstacles.iter().copied(),
            )
            .is_ok()
                && !map.is_land(x as f32, z as f32 + 2.5)
        })
        .expect("a coastal town center site near the start");

    runtime.enqueue_commands(vec![build(1, 0, BuildingType::TownCenter, site.0, site.1)]);
    runtime.step();
    runtime.step();
    let town = runtime
        .get_snapshot()
        .unwrap()
        .entities
        .iter()
        .find(|e| e.position[0] == site.0 as f32 && e.position[2] == site.1 as f32)
        .map(|e| e.id)
        .expect("coastal town center placed");
    runtime.enqueue_commands(vec![StampedCommand::new(
        3,
        PlayerId::PLAYER_1,
        1,
        GameCommand::QueueUnit {
            building: town,
            unit_type: UnitType::Citizen,
        },
    )]);

    let before = runtime.get_snapshot().unwrap().entities.len();
    for _ in 0..200 {
        runtime.step();
    }
    let snapshot = runtime.get_snapshot().unwrap();
    let new_citizens: Vec<_> = snapshot
        .entities
        .iter()
        .filter(|e| e.entity_type == EntityType::Unit(UnitType::Citizen))
        .filter(|e| !layout.citizens.contains(&e.id))
        .collect();
    assert_eq!(snapshot.entities.len(), before + 1);
    let [citizen] = new_citizens[..] else {
        panic!("expected one trained citizen, got {new_citizens:?}");
    };
    let [x, _, z] = citizen.position;
    assert!(
        runtime.map().is_land(x, z),
        "spawned in the water at ({x}, {z})"
    );
}
