//! Units on their way past citizens at work, who don't make way.

use super::combat::{at, order, two_player_match, until};
use super::economy::{spawn_citizen, step, ME};
use super::{spawn_finished, spawn_unit_at};
use crate::components::{CitizenTask, MoveTarget, Path, Task};
use crate::*;
use shared::*;

type Spot = (f32, f32);

/// A match, and the middle of a stretch of open land in it that nobody owns,
/// ten tiles to every side.
fn open_ground() -> (SimRuntime, Spot) {
    let (runtime, _) = two_player_match(VictoryCondition::Capital);
    let map = runtime.map();
    let nodes = runtime.nodes();
    let open = |x: f32, z: f32| {
        map.is_land(x, z)
            && runtime.territory().owner_at(x, z).is_none()
            && !nodes.iter().any(|node| {
                let [nx, _, nz] = node.position;
                (nx - x).abs() < 2.5 && (nz - z).abs() < 2.5
            })
    };
    let half = WORLD_HALF_EXTENT as i32;
    let middle = (-half..half)
        .step_by(4)
        .flat_map(|z| (-half..half).step_by(4).map(move |x| (x as f32, z as f32)))
        .find(|&(x, z)| {
            (-5..=5).all(|i| (-5..=5).all(|j| open(x + 2.0 * i as f32, z + 2.0 * j as f32)))
        })
        .expect("open land");
    (runtime, middle)
}

fn build(runtime: &mut SimRuntime, kind: BuildingType, at: Spot) -> EntityId {
    let def = runtime.building_def(kind).expect("a definition").clone();
    spawn_finished(runtime, &def, ME, at)
}

/// A citizen of player 1's at work at `spot`, for a farm somewhere else.
fn worker(runtime: &mut SimRuntime, farm: EntityId, spot: Spot) -> EntityId {
    let citizen = spawn_citizen(runtime, ME, spot);
    let entity = runtime.sim_world_mut().get_bevy_entity(citizen).unwrap();
    runtime.world_mut().entity_mut(entity).insert(CitizenTask {
        task: Task::Work {
            building: farm,
            slot: 0,
        },
        goal: spot,
        facing: spot,
        arrived: true,
    });
    citizen
}

fn go(runtime: &mut SimRuntime, unit: EntityId, to: Spot) {
    let walk = GameCommand::Move {
        entities: vec![unit],
        target_x: to.0,
        target_z: to.1,
        facing: None,
    };
    order(runtime, ME, walk);
}

fn apart(a: Spot, b: Spot) -> f32 {
    distance(a.0, a.1, b.0, b.1)
}

/// A dead end a tile wide, `long` tiles deep, that opens to the north at
/// `mouth`.
fn dead_end(runtime: &mut SimRuntime, mouth: Spot, long: i32) {
    for deep in 0..=long {
        for side in [-1, 0, 1] {
            if side != 0 || deep == long {
                let tile = (mouth.0 + side as f32, mouth.1 + 1.0 + deep as f32);
                build(runtime, BuildingType::Wall, tile);
            }
        }
    }
}

#[test]
fn a_soldier_gets_out_past_a_citizen_who_works_in_the_only_gap() {
    let spots = [
        (0.0, 0.0),
        (-0.1, 0.05),
        (0.15, -0.1),
        (0.0, 0.2),
        (-0.21, 0.11),
        (0.21, 0.11),
    ];
    for (dx, dz) in spots {
        for far in [(9.0, 0.0), (-9.0, 0.0), (8.0, -5.0), (0.0, -9.0)] {
            let (mut runtime, (x, z)) = open_ground();
            let farm = build(&mut runtime, BuildingType::Farm, (x - 7.0, z + 7.0));
            dead_end(&mut runtime, (x, z), 1);
            let spot = (x + dx, z + dz);
            let citizen = worker(&mut runtime, farm, spot);
            let soldier = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, (x, z + 1.0));
            step(&mut runtime, 1);
            let to = (x + far.0, z + far.1);
            go(&mut runtime, soldier, to);
            until(&mut runtime, 20 * 8, |r| apart(at(r, soldier), to) < 0.5);
            assert_eq!(at(&runtime, citizen), spot, "the citizen stays at work");
        }
    }
}

#[test]
fn a_soldier_goes_round_a_citizen_at_work_in_the_open() {
    // How long it takes, and how near it comes to the citizen.
    let walk = |past: Option<f32>| {
        let (mut runtime, (x, z)) = open_ground();
        let farm = build(&mut runtime, BuildingType::Farm, (x - 7.0, z + 7.0));
        let citizen = past.map(|aside| worker(&mut runtime, farm, (x, z + aside)));
        let soldier = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, (x - 6.0, z));
        step(&mut runtime, 1);
        let to = (x + 6.0, z);
        go(&mut runtime, soldier, to);
        let mut nearest = f32::MAX;
        for ticks in 1..20 * 8 {
            step(&mut runtime, 1);
            let here = at(&runtime, soldier);
            if let Some(citizen) = citizen {
                nearest = nearest.min(apart(here, at(&runtime, citizen)));
            }
            if apart(here, to) < 0.3 {
                return (ticks, nearest);
            }
        }
        panic!("not there in eight seconds");
    };
    let (alone, _) = walk(None);
    for aside in [0.0, 0.2, 0.4, 0.55] {
        let (ticks, nearest) = walk(Some(aside));
        assert!(nearest > 0.2, "{nearest} tiles");
        assert!((alone..alone + 20).contains(&ticks), "{ticks} ticks");
    }
}

#[test]
fn a_soldier_sent_to_where_a_citizen_works_stops_beside_it() {
    let (mut runtime, (x, z)) = open_ground();
    let farm = build(&mut runtime, BuildingType::Farm, (x - 7.0, z + 7.0));
    worker(&mut runtime, farm, (x, z));
    let soldier = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, (x - 6.0, z));
    step(&mut runtime, 1);
    go(&mut runtime, soldier, (x, z));
    until(&mut runtime, 20 * 8, |r| {
        apart(at(r, soldier), (x, z)) < 0.6
    });
    step(&mut runtime, 20);
    let entity = runtime.sim_world_mut().get_bevy_entity(soldier).unwrap();
    assert!(runtime.world_mut().get::<MoveTarget>(entity).is_none());
    let gap = apart(at(&runtime, soldier), (x, z));
    assert!((0.3..0.8).contains(&gap), "{gap} tiles");
}

#[test]
fn two_engines_who_want_the_same_corner_of_their_path_both_get_on() {
    for unit in [UnitType::Catapult, UnitType::Trebuchet] {
        let (mut runtime, (x, z)) = open_ground();
        // Pushed to either side of the corner they both turn at.
        let engines: Vec<EntityId> = [(-0.12, 0.15), (0.09, -0.13)]
            .into_iter()
            .map(|(dx, dz)| spawn_unit_at(&mut runtime, unit, ME, (x + dx, z + dz)))
            .collect();
        step(&mut runtime, 1);
        let to = (x + 5.0, z + 2.0);
        for &engine in &engines {
            go(&mut runtime, engine, to);
            let entity = runtime.sim_world_mut().get_bevy_entity(engine).unwrap();
            let world = runtime.world_mut();
            let mut path = world.get_mut::<Path>(entity).expect("on its way");
            path.waypoints = vec![(x, z), to];
        }
        until(&mut runtime, 20 * 15, |r| {
            engines.iter().all(|&engine| apart(at(r, engine), to) < 1.5)
        });
    }
}

#[test]
fn citizens_who_work_side_by_side_hold_nobody_off() {
    for unit in [UnitType::Catapult, UnitType::Infantry, UnitType::Cavalry] {
        for gap in [0.2, 0.4, 0.6, 0.8] {
            for slant in [-0.1, 0.0, 0.1] {
                let (mut runtime, (x, z)) = open_ground();
                let farm = build(&mut runtime, BuildingType::Farm, (x - 7.0, z + 7.0));
                worker(&mut runtime, farm, (x + slant, z - gap / 2.0));
                worker(&mut runtime, farm, (x - slant, z + gap / 2.0));
                let walker = spawn_unit_at(&mut runtime, unit, ME, (x - 3.0, z));
                step(&mut runtime, 1);
                let to = (x + 5.0, z);
                go(&mut runtime, walker, to);
                until(&mut runtime, 20 * 9, |r| apart(at(r, walker), to) < 0.5);
            }
        }
    }
}
