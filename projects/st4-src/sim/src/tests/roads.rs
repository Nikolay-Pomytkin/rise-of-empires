//! Roads round buildings and from them to the town center, and units
//! walking faster on them.

use super::economy::{
    build, building_at, command, find_site, rich_runtime, snapshot, spawn_citizen, step, ME,
};
use super::spawn_finished;
use crate::*;
use shared::*;

/// The tiles just outside the footprint of a building of `size` at (x, z).
fn ring(size: u32, x: f32, z: f32) -> Vec<(i32, i32)> {
    let covered: Vec<(i32, i32)> = footprint_tiles(size, x, z).collect();
    let (x0, x1) = (
        covered.iter().map(|t| t.0).min().unwrap(),
        covered.iter().map(|t| t.0).max().unwrap(),
    );
    let (z0, z1) = (
        covered.iter().map(|t| t.1).min().unwrap(),
        covered.iter().map(|t| t.1).max().unwrap(),
    );
    (z0 - 1..=z1 + 1)
        .flat_map(|tz| (x0 - 1..=x1 + 1).map(move |tx| (tx, tz)))
        .filter(|t| !covered.contains(t))
        .collect()
}

/// Tiles nothing stands on, as of now: no building, tree or peak, and dry
/// land.
fn open_tiles(runtime: &SimRuntime) -> impl Fn((i32, i32)) -> bool {
    let map = runtime.map().clone();
    let taken: std::collections::BTreeSet<(i32, i32)> = super::everything(runtime)
        .iter()
        .flat_map(|e| {
            let (x, z) = (e.position[0], e.position[2]);
            let size = match e.entity_type {
                EntityType::Building(b) => runtime.building_def(b).unwrap().footprint,
                EntityType::ResourceNode(r) if r.solid_half() > 0.0 => r.footprint(),
                _ => 0,
            };
            footprint_tiles(size, x, z)
                .filter(move |_| size > 0)
                .collect::<Vec<_>>()
        })
        .collect();
    move |(x, z)| map.is_land(x as f32, z as f32) && !taken.contains(&(x, z))
}

/// Whether road joins tile `a` to tile `b`, four ways.
fn joined(roads: &RoadNetwork, a: (i32, i32), b: (i32, i32)) -> bool {
    let mut seen = std::collections::BTreeSet::from([a]);
    let mut next = vec![a];
    while let Some((x, z)) = next.pop() {
        if (x, z) == b {
            return true;
        }
        for n in [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)] {
            if roads.is_road(n.0, n.1) && seen.insert(n) {
                next.push(n);
            }
        }
    }
    false
}

#[test]
fn roads_appear_once_a_building_finishes() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (sx, sz) = layout.start;
    // From the start, a ring of road round the town center.
    let town_ring = ring(
        runtime
            .building_def(BuildingType::TownCenter)
            .unwrap()
            .footprint,
        sx,
        sz,
    );
    let open = open_tiles(&runtime);
    let town_road: Vec<(i32, i32)> = town_ring.iter().copied().filter(|&t| open(t)).collect();
    assert!(town_road.len() >= town_ring.len() / 2);
    assert!(town_road
        .iter()
        .all(|&(x, z)| runtime.roads().is_road(x, z)));

    // A farm a little way off.
    let away = |x: i32, z: i32| (x as f32 - sx).powi(2) + (z as f32 - sz).powi(2) >= 64.0;
    let site = find_site(&runtime, &layout, BuildingType::Farm, away);
    runtime.enqueue_commands(vec![command(
        1,
        0,
        build(&layout.citizens[..2], BuildingType::Farm, site),
    )]);
    step(&mut runtime, 2);
    let (fx, fz) = (site.0 as f32, site.1 as f32);
    let footprint = runtime.building_def(BuildingType::Farm).unwrap().footprint;
    let farm_ring = ring(footprint, fx, fz);
    assert_eq!(building_at(&runtime, site).unwrap().construction, Some(0.0));
    // A construction site has no road yet.
    assert!(farm_ring
        .iter()
        .all(|&(x, z)| !runtime.roads().is_road(x, z)));

    let mut ticks = 0;
    while building_at(&runtime, site).unwrap().construction.is_some() {
        step(&mut runtime, 1);
        ticks += 1;
        assert!(ticks < 2000, "the farm never finished");
    }
    // Roads are laid out at the start of the next tick.
    step(&mut runtime, 1);
    let roads = runtime.roads();
    let open = open_tiles(&runtime);
    let farm_road: Vec<(i32, i32)> = farm_ring.iter().copied().filter(|&t| open(t)).collect();
    assert!(!farm_road.is_empty());
    for &(x, z) in &farm_road {
        assert!(roads.is_road(x, z), "({x}, {z}) round the farm");
    }
    for (x, z) in footprint_tiles(footprint, fx, fz) {
        assert!(!roads.is_road(x, z), "({x}, {z}) in the field");
    }
    assert!(joined(roads, farm_road[0], town_road[0]));
}

#[test]
fn a_citizen_covers_more_ground_on_a_road() {
    // Keep both parallel runs clear of the changing coast and deposits.
    let mut runtime = SimRuntime::init_with_map(20, 12345, MapKind::Open);
    let layout = runtime.bootstrap_skirmish();
    runtime.capture_snapshot();
    let (sx, sz) = layout.start;
    // A barracks at the edge of the city, for a ring of road.
    let away = |x: i32, z: i32| (x as f32 - sx).powi(2) + (z as f32 - sz).powi(2) >= 49.0;
    let site = find_site(&runtime, &layout, BuildingType::Barracks, away);
    let def = runtime
        .building_def(BuildingType::Barracks)
        .unwrap()
        .clone();
    let (bx, bz) = (site.0 as f32, site.1 as f32);
    spawn_finished(&mut runtime, &def, ME, (bx, bz));
    step(&mut runtime, 1);

    // A straight run of road along one side of its ring, and a run of open
    // ground with no road the same length, further out.
    let roads = runtime.roads().clone();
    let open = open_tiles(&runtime);
    let ring_tiles = ring(def.footprint, bx, bz);
    let (x0, x1) = (
        ring_tiles.iter().map(|t| t.0).min().unwrap(),
        ring_tiles.iter().map(|t| t.0).max().unwrap(),
    );
    let (z0, z1) = (
        ring_tiles.iter().map(|t| t.1).min().unwrap(),
        ring_tiles.iter().map(|t| t.1).max().unwrap(),
    );
    // Nobody else within two tiles of the walk, to push the walker about.
    let units: Vec<(f32, f32)> = snapshot(&runtime)
        .entities
        .iter()
        .filter(|e| matches!(e.entity_type, EntityType::Unit(_)))
        .map(|e| (e.position[0], e.position[2]))
        .collect();
    let alone = |z: i32| {
        units.iter().all(|&(ux, uz)| {
            (uz - z as f32).abs() > 2.0 || ux < x0 as f32 - 2.0 || ux > x1 as f32 + 2.0
        })
    };
    let run = |z: i32, road: bool| {
        alone(z) && (x0..=x1).all(|x| open((x, z)) && roads.is_road(x, z) == road)
    };
    let on = [z0, z1]
        .into_iter()
        .find(|&z| run(z, true))
        .expect("a straight side of road");
    // Off the road, with a row of open ground either side too, so the walk
    // is nowhere near one.
    let off = (4..16)
        .flat_map(|d| [z0 - d, z1 + d])
        .find(|&z| run(z - 1, false) && run(z, false) && run(z + 1, false))
        .expect("open ground nearby");

    let walkers = [on, off].map(|z| {
        let id = spawn_citizen(&mut runtime, ME, (x0 as f32, z as f32));
        (id, (x0 as f32, z as f32))
    });
    let tick = runtime.current_tick() + 1;
    runtime.enqueue_commands(
        walkers
            .iter()
            .enumerate()
            .map(|(i, &(id, (_, z)))| {
                command(
                    tick,
                    i as u64,
                    GameCommand::Move {
                        entities: vec![id],
                        target_x: x1 as f32,
                        target_z: z,
                        facing: None,
                    },
                )
            })
            .collect(),
    );
    step(&mut runtime, 4);
    let covered = walkers.map(|(id, (x, z))| {
        let e = snapshot(&runtime)
            .entities
            .iter()
            .find(|e| e.id == id)
            .unwrap();
        distance(e.position[0], e.position[2], x, z)
    });
    let speed = runtime.unit_def(UnitType::Citizen).unwrap().speed;
    let off_road = speed * runtime.tick_duration() * 4.0;
    assert!((covered[1] - off_road).abs() < 1e-3, "{covered:?}");
    assert!(
        (covered[0] - off_road * 1.5).abs() < 1e-3,
        "on the road {} against {} off it",
        covered[0],
        covered[1]
    );
}
