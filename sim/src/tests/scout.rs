//! Scouts: trained at a barracks, spared attrition, and able to explore by
//! themselves. And what each player has seen of the map, which they go by.

use super::economy::{command, finish_at_nearest_site, me, rich_runtime, snapshot, step, ME};
use super::{spawn_finished, spawn_unit_at};
use crate::components::{Explorer, MoveTarget};
use crate::systems::Exploration;
use crate::*;
use shared::*;

const RIVAL: PlayerId = PlayerId::PLAYER_2;

fn entity(runtime: &SimRuntime, id: EntityId) -> &EntitySnapshot {
    snapshot(runtime)
        .entities
        .iter()
        .find(|e| e.id == id)
        .expect("entity in the snapshot")
}

fn at(runtime: &SimRuntime, id: EntityId) -> (f32, f32) {
    let [x, _, z] = entity(runtime, id).position;
    (x, z)
}

fn seen(runtime: &mut SimRuntime) -> Exploration {
    runtime.world_mut().resource::<Exploration>().clone()
}

fn explorer(runtime: &mut SimRuntime, scout: EntityId) -> Explorer {
    let entity = runtime
        .sim_world_mut()
        .get_bevy_entity(scout)
        .expect("the scout");
    runtime
        .world_mut()
        .get::<Explorer>(entity)
        .expect("a scout explores")
        .clone()
}

fn order(runtime: &mut SimRuntime, sequence: u64, order: GameCommand) {
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![command(tick + 1, sequence, order)]);
    step(runtime, 1);
}

fn explore(scouts: &[EntityId]) -> GameCommand {
    GameCommand::Explore {
        scouts: scouts.to_vec(),
    }
}

/// A scout of mine on the land beside my town center.
fn scout_at_home(runtime: &mut SimRuntime, layout: &SkirmishLayout) -> EntityId {
    let spot = runtime
        .map()
        .nearest_land(layout.start.0 + 3.0, layout.start.1 + 3.0, 6)
        .expect("land by the town center");
    let scout = spawn_unit_at(runtime, UnitType::Scout, ME, spot);
    runtime.capture_snapshot();
    scout
}

/// Every tile of the land the start is on.
fn home_island(runtime: &SimRuntime, layout: &SkirmishLayout) -> Vec<(i32, i32)> {
    let map = runtime.map();
    let regions = map.land_regions();
    let home = regions.at(layout.start.0, layout.start.1).expect("land");
    let half = map.half();
    (-half..=half)
        .flat_map(|z| (-half..=half).map(move |x| (x, z)))
        .filter(|&(x, z)| regions.at(x as f32, z as f32) == Some(home))
        .collect()
}

#[test]
fn a_barracks_trains_scouts() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (_, barracks) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Barracks);
    let before = me(&runtime).population;
    order(
        &mut runtime,
        0,
        GameCommand::QueueUnit {
            building: barracks,
            unit_type: UnitType::Scout,
        },
    );
    let def = runtime.unit_def(UnitType::Scout).unwrap().clone();
    assert_eq!(me(&runtime).resources.food, 5000 - def.cost.food);
    step(&mut runtime, def.train_time_ticks + 2);

    let scouts: Vec<&EntitySnapshot> = snapshot(&runtime)
        .entities
        .iter()
        .filter(|e| e.entity_type == EntityType::Unit(UnitType::Scout))
        .collect();
    let [scout] = scouts[..] else {
        panic!("one scout, not {}", scouts.len());
    };
    assert_eq!(scout.owner, Some(ME));
    assert_eq!(scout.health, Some((def.hp, def.hp)));
    assert!(!scout.exploring, "it waits for orders");
    assert_eq!(me(&runtime).population, before + 1);
    // Quicker and farther-sighted than anyone else on land.
    let citizen = runtime.unit_def(UnitType::Citizen).unwrap();
    assert!(def.speed > citizen.speed && def.sight > citizen.sight);

    // A town center trains none.
    order(
        &mut runtime,
        1,
        GameCommand::QueueUnit {
            building: layout.town_center,
            unit_type: UnitType::Scout,
        },
    );
    let queue = entity(&runtime, layout.town_center)
        .production_queue
        .as_ref()
        .expect("a queue");
    assert!(queue.items.is_empty());
}

#[test]
fn scouts_are_spared_attrition() {
    let (mut runtime, layout) = rich_runtime(12345);
    // A rival town center on my island, and a spot well inside its borders.
    let (sx, sz) = layout.start;
    let rival_at = home_island(&runtime, &layout)
        .into_iter()
        .map(|(x, z)| (x as f32, z as f32))
        .filter(|&(x, z)| {
            let d = distance(x, z, sx, sz);
            (22.0..26.0).contains(&d)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)))
        .expect("room for a rival on the island");
    let town = runtime
        .building_def(BuildingType::TownCenter)
        .unwrap()
        .clone();
    spawn_finished(&mut runtime, &town, RIVAL, rival_at);
    let inside = runtime
        .map()
        .nearest_land(rival_at.0 + 4.0, rival_at.1, 6)
        .expect("land by the rival");
    let scout = spawn_unit_at(&mut runtime, UnitType::Scout, ME, inside);
    // A citizen: a soldier would attack the town center, and an army
    // fighting within reach is spared attrition.
    let soldier = spawn_unit_at(
        &mut runtime,
        UnitType::Citizen,
        ME,
        (inside.0, inside.1 + 1.0),
    );
    step(&mut runtime, 1);
    assert_eq!(
        runtime.territory().owner_at(inside.0, inside.1),
        Some(RIVAL),
        "{inside:?} is the rival's land"
    );

    // Ten seconds inside: the soldier is worn down, the scout is not.
    step(&mut runtime, 200);
    let (scout_hp, scout_max) = entity(&runtime, scout).health.unwrap();
    let (soldier_hp, soldier_max) = entity(&runtime, soldier).health.unwrap();
    assert_eq!(scout_hp, scout_max);
    assert_eq!(soldier_hp, soldier_max - 10 * systems::ATTRITION_PER_SECOND);

    // Long enough to kill the soldier, the scout is still whole.
    step(&mut runtime, 20 * soldier_max);
    assert!(snapshot(&runtime).entities.iter().all(|e| e.id != soldier));
    assert_eq!(entity(&runtime, scout).health, Some((scout_max, scout_max)));
}

#[test]
fn players_see_what_their_units_and_buildings_see() {
    let (mut runtime, layout) = rich_runtime(12345);
    step(&mut runtime, 1);
    let (sx, sz) = layout.start;
    let start = seen(&mut runtime);
    let town_sight = runtime
        .building_def(BuildingType::TownCenter)
        .unwrap()
        .sight;
    // Around the town center, and all of my own land.
    assert!(start.has_seen(ME, sx, sz));
    assert!(start.has_seen(ME, sx + town_sight - 1.0, sz));
    assert!(start.has_seen(ME, sx, sz - (BORDER_RADIUS - 1.0)));
    // Not the far side of the map, and nobody else has seen any of it.
    assert!(!start.has_seen(ME, -sx, -sz));
    assert!(!start.has_seen(ME, sx + BORDER_RADIUS + 12.0, sz));
    assert_eq!(start.seen_tiles(RIVAL), 0);
    assert!(start.seen_tiles(ME) > 900, "{}", start.seen_tiles(ME));

    // Standing still shows nothing new.
    step(&mut runtime, 40);
    assert_eq!(seen(&mut runtime).seen_tiles(ME), start.seen_tiles(ME));

    // A citizen walking out of my land shows what it passes.
    let citizen = layout.citizens[0];
    let far = home_island(&runtime, &layout)
        .into_iter()
        .map(|(x, z)| (x as f32, z as f32))
        .filter(|&(x, z)| distance(x, z, sx, sz) < 30.0)
        .max_by(|a, b| {
            distance(a.0, a.1, sx, sz)
                .total_cmp(&distance(b.0, b.1, sx, sz))
                .then(a.0.total_cmp(&b.0))
                .then(a.1.total_cmp(&b.1))
        })
        .expect("land away from the town");
    assert!(!start.has_seen(ME, far.0, far.1), "{far:?}");
    order(
        &mut runtime,
        0,
        GameCommand::Move {
            entities: vec![citizen],
            target_x: far.0,
            target_z: far.1,
            facing: None,
        },
    );
    step(&mut runtime, 400);
    let after = seen(&mut runtime);
    let (cx, cz) = at(&runtime, citizen);
    assert!(distance(cx, cz, far.0, far.1) < 1.0, "it got to {far:?}");
    assert!(after.has_seen(ME, far.0, far.1));
    assert!(after.seen_tiles(ME) > start.seen_tiles(ME));
    // Exactly as far as it sees, from where it stands.
    let sight = runtime.unit_def(UnitType::Citizen).unwrap().sight;
    assert!(after.has_seen(ME, cx.round() + sight - 1.0, cz.round()));
    assert_eq!(after.seen_tiles(RIVAL), 0);
}

#[test]
fn a_scout_sent_to_explore_finds_new_ground_until_told_otherwise() {
    let (mut runtime, layout) = rich_runtime(12345);
    let scout = scout_at_home(&mut runtime, &layout);
    step(&mut runtime, 2);
    let home = at(&runtime, scout);
    assert!(!entity(&runtime, scout).exploring);
    let before = seen(&mut runtime).seen_tiles(ME);
    // Left alone it stays put.
    step(&mut runtime, 40);
    assert_eq!(at(&runtime, scout), home);

    order(&mut runtime, 0, explore(&[scout]));
    assert!(entity(&runtime, scout).exploring);
    let going = explorer(&mut runtime, scout);
    assert!(going.exploring && going.goal.is_some() && going.leg.is_some());
    step(&mut runtime, 300);
    let after = seen(&mut runtime).seen_tiles(ME);
    assert!(entity(&runtime, scout).exploring);
    let (x, z) = at(&runtime, scout);
    assert!(
        distance(x, z, home.0, home.1) > 10.0,
        "it went off: ({x}, {z})"
    );
    assert!(runtime.map().is_land(x, z), "and stayed ashore");
    // Fifteen seconds of exploring shows a good deal.
    assert!(after > before + 600, "{before} -> {after}");

    // Another order ends the exploring.
    order(
        &mut runtime,
        1,
        GameCommand::Move {
            entities: vec![scout],
            target_x: home.0,
            target_z: home.1,
            facing: None,
        },
    );
    assert!(!entity(&runtime, scout).exploring);
    assert_eq!(explorer(&mut runtime, scout), Explorer::default());
    step(&mut runtime, 400);
    let (x, z) = at(&runtime, scout);
    assert!(
        distance(x, z, home.0, home.1) < 1.0,
        "back home: ({x}, {z})"
    );

    // So does a stop.
    order(&mut runtime, 2, explore(&[scout]));
    step(&mut runtime, 20);
    assert!(entity(&runtime, scout).exploring);
    order(
        &mut runtime,
        3,
        GameCommand::Stop {
            entities: vec![scout],
        },
    );
    assert!(!entity(&runtime, scout).exploring);
    let stopped = at(&runtime, scout);
    step(&mut runtime, 40);
    assert_eq!(at(&runtime, scout), stopped);
}

#[test]
fn only_my_own_scouts_take_the_order() {
    let (mut runtime, layout) = rich_runtime(12345);
    let mine = scout_at_home(&mut runtime, &layout);
    let (x, z) = at(&runtime, mine);
    let theirs = spawn_unit_at(&mut runtime, UnitType::Scout, RIVAL, (x + 1.0, z));
    let citizen = layout.citizens[0];
    order(&mut runtime, 0, explore(&[theirs, citizen, mine]));
    assert!(entity(&runtime, mine).exploring);
    assert!(!entity(&runtime, theirs).exploring, "not mine to order");
    // A citizen can't explore, and keeps what it was doing.
    assert!(!entity(&runtime, citizen).exploring);
    let before = at(&runtime, citizen);
    step(&mut runtime, 40);
    assert_eq!(at(&runtime, citizen), before);
}

#[test]
fn a_scout_explores_its_whole_island_and_then_stops() {
    let (mut runtime, layout) = rich_runtime(12345);
    let scout = scout_at_home(&mut runtime, &layout);
    order(&mut runtime, 0, explore(&[scout]));
    let island = home_island(&runtime, &layout);

    let land_seen = |runtime: &mut SimRuntime| {
        let record = seen(runtime);
        island
            .iter()
            .filter(|&&(x, z)| record.has_seen(ME, x as f32, z as f32))
            .count()
    };
    let mut ticks = 0;
    let mut most_seen_at = None;
    while entity(&runtime, scout).exploring {
        step(&mut runtime, 20);
        ticks += 20;
        let (x, z) = at(&runtime, scout);
        assert!(runtime.map().is_land(x, z), "at sea at ({x}, {z})");
        assert!(ticks < 30 * 60 * 20, "still exploring after 30 minutes");
        if most_seen_at.is_none() && land_seen(&mut runtime) * 20 >= island.len() * 19 {
            most_seen_at = Some(ticks);
        }
    }
    // It doesn't dawdle: nineteen tiles in twenty of an island this size
    // (over 45,000 tiles) within ten minutes. Walking rows a sight apart,
    // never crossing its own tracks, would take about six.
    let most_seen_at = most_seen_at.expect("most of the island seen");
    assert!(most_seen_at <= 10 * 60 * 20, "{most_seen_at} ticks");

    // Nothing of the island is left unseen.
    let record = seen(&mut runtime);
    let unseen: Vec<(i32, i32)> = island
        .iter()
        .copied()
        .filter(|&(x, z)| !record.has_seen(ME, x as f32, z as f32))
        .collect();
    assert!(
        unseen.is_empty(),
        "{} of {} tiles unseen after {ticks} ticks, such as {:?}",
        unseen.len(),
        island.len(),
        &unseen[..unseen.len().min(5)]
    );
    // It has stopped where it finished, and stays there.
    let entity_id = runtime.sim_world_mut().get_bevy_entity(scout).unwrap();
    assert!(runtime.world_mut().get::<MoveTarget>(entity_id).is_none());
    assert_eq!(explorer(&mut runtime, scout), Explorer::default());
    let rest = at(&runtime, scout);
    step(&mut runtime, 40);
    assert_eq!(at(&runtime, scout), rest);

    // Told to explore again, it finds nothing and stops at once.
    order(&mut runtime, 1, explore(&[scout]));
    step(&mut runtime, 2);
    assert!(!entity(&runtime, scout).exploring);
    assert_eq!(at(&runtime, scout), rest);
}

#[test]
fn a_scout_goes_for_the_one_patch_left() {
    let (mut runtime, layout) = rich_runtime(12345);
    let scout = scout_at_home(&mut runtime, &layout);
    step(&mut runtime, 1);
    let (sx, sz) = layout.start;
    // Everything seen but a patch on the far side of the island.
    let patch = home_island(&runtime, &layout)
        .into_iter()
        .map(|(x, z)| (x as f32, z as f32))
        .max_by(|a, b| {
            distance(a.0, a.1, sx, sz)
                .total_cmp(&distance(b.0, b.1, sx, sz))
                .then(a.0.total_cmp(&b.0))
                .then(a.1.total_cmp(&b.1))
        })
        .expect("land");
    runtime
        .world_mut()
        .resource_mut::<Exploration>()
        .see_all_but(ME, patch.0, patch.1, 3.0);
    assert!(!seen(&mut runtime).has_seen(ME, patch.0, patch.1));

    order(&mut runtime, 0, explore(&[scout]));
    let plan = explorer(&mut runtime, scout);
    let goal = plan.goal.expect("somewhere to look from");
    let sight = runtime.unit_def(UnitType::Scout).unwrap().sight;
    assert!(distance(goal.0 as f32, goal.1 as f32, patch.0, patch.1) <= sight + 3.0);
    // Too far for one stretch: it starts with part of the way.
    assert!(plan.steps > 24 && plan.leg != plan.goal, "{plan:?}");

    let mut ticks = 0;
    while entity(&runtime, scout).exploring {
        step(&mut runtime, 10);
        ticks += 10;
        assert!(ticks < 4000, "still looking for {patch:?}");
    }
    let record = seen(&mut runtime);
    assert_eq!(record.seen_tiles(ME), record.of(ME).unwrap().total());
    // It never had to stop on the way.
    assert!(explorer(&mut runtime, scout).skipped.is_empty());
}

#[test]
fn a_scout_gives_up_on_what_it_cannot_reach() {
    let (mut runtime, layout) = rich_runtime(12345);
    let scout = scout_at_home(&mut runtime, &layout);
    step(&mut runtime, 1);
    // All that is left is open sea, far from any land this scout can reach.
    let map = runtime.map().clone();
    let half = map.half();
    let island = home_island(&runtime, &layout);
    let sea = (-half..=half)
        .flat_map(|z| (-half..=half).map(move |x| (x, z)))
        .filter(|&(x, z)| !map.is_land(x as f32, z as f32))
        .find(|&(x, z)| {
            island
                .iter()
                .all(|&(ix, iz)| (ix - x).pow(2) + (iz - z).pow(2) > 30 * 30)
        })
        .expect("open sea");
    runtime
        .world_mut()
        .resource_mut::<Exploration>()
        .see_all_but(ME, sea.0 as f32, sea.1 as f32, 2.0);
    let home = at(&runtime, scout);

    order(&mut runtime, 0, explore(&[scout]));
    step(&mut runtime, 3);
    assert!(!entity(&runtime, scout).exploring, "nowhere to look from");
    assert_eq!(at(&runtime, scout), home);
    assert!(!seen(&mut runtime).has_seen(ME, sea.0 as f32, sea.1 as f32));
}

#[test]
fn two_scouts_go_different_ways() {
    let (mut runtime, layout) = rich_runtime(12345);
    let first = scout_at_home(&mut runtime, &layout);
    let (x, z) = at(&runtime, first);
    let second = spawn_unit_at(&mut runtime, UnitType::Scout, ME, (x + 1.0, z));
    order(&mut runtime, 0, explore(&[first, second]));
    let (a, b) = (
        explorer(&mut runtime, first).goal.expect("a goal"),
        explorer(&mut runtime, second).goal.expect("a goal"),
    );
    let sight = runtime.unit_def(UnitType::Scout).unwrap().sight;
    // Neither goes to stand where the other will already be looking.
    let apart = distance(a.0 as f32, a.1 as f32, b.0 as f32, b.1 as f32);
    assert!(apart > sight, "{a:?} and {b:?} are {apart} apart");

    // Between them they see more than one does alone in the same time.
    step(&mut runtime, 300);
    let together = seen(&mut runtime).seen_tiles(ME);
    let (mut alone, alone_layout) = rich_runtime(12345);
    let only = scout_at_home(&mut alone, &alone_layout);
    order(&mut alone, 0, explore(&[only]));
    step(&mut alone, 300);
    let single = seen(&mut alone).seen_tiles(ME);
    assert!(together > single, "{together} with two, {single} with one");
}

#[test]
fn exploring_is_deterministic_and_part_of_the_state() {
    let run = |exploring: bool| {
        let (mut runtime, layout) = rich_runtime(777);
        let scout = scout_at_home(&mut runtime, &layout);
        if exploring {
            order(&mut runtime, 0, explore(&[scout]));
        }
        let mut hashes = Vec::new();
        for _ in 0..6 {
            step(&mut runtime, 100);
            hashes.push(snapshot(&runtime).compute_hash());
        }
        (hashes, at(&runtime, scout))
    };
    let (first, first_at) = run(true);
    let (second, second_at) = run(true);
    assert_eq!(first, second);
    assert_eq!(first_at, second_at);
    let (idle, _) = run(false);
    assert_ne!(first, idle);
}

#[test]
fn what_a_player_has_seen_is_part_of_the_state() {
    let (mut runtime, layout) = rich_runtime(4242);
    scout_at_home(&mut runtime, &layout);
    step(&mut runtime, 5);
    let before = snapshot(&runtime).compute_hash();
    // The same world, but for one more tile seen.
    runtime.world_mut().resource_mut::<Exploration>().see(
        ME,
        -layout.start.0,
        -layout.start.1,
        0.0,
    );
    runtime.capture_snapshot();
    assert_ne!(snapshot(&runtime).compute_hash(), before);
}

#[test]
fn a_scout_rows_out_once_its_owner_has_a_dockyard() {
    let (mut runtime, layout) = rich_runtime(12345);
    let scout = scout_at_home(&mut runtime, &layout);
    step(&mut runtime, 1);
    // All that is left to see is a patch of sea out of sight of the island.
    let map = runtime.map().clone();
    let island = home_island(&runtime, &layout);
    let (sx, sz) = (layout.start.0 as i32, layout.start.1 as i32);
    let far_from_shore = |x: i32, z: i32| {
        island
            .iter()
            .all(|&(ix, iz)| (ix - x).pow(2) + (iz - z).pow(2) > 20 * 20)
    };
    let sea = (0..=120)
        .flat_map(|d| [(sx + d, sz), (sx - d, sz), (sx, sz + d), (sx, sz - d)])
        .find(|&(x, z)| {
            map.on_map(x as f32, z as f32)
                && !map.is_land(x as f32, z as f32)
                && far_from_shore(x, z)
        })
        .expect("open sea");
    runtime
        .world_mut()
        .resource_mut::<Exploration>()
        .see_all_but(ME, sea.0 as f32, sea.1 as f32, 2.0);

    // No dockyard: nowhere to look from.
    order(&mut runtime, 0, explore(&[scout]));
    step(&mut runtime, 3);
    assert!(!entity(&runtime, scout).exploring);

    // With one, it takes to the water and has its look.
    finish_at_nearest_site(&mut runtime, &layout, BuildingType::Dockyard);
    step(&mut runtime, 2);
    order(&mut runtime, 1, explore(&[scout]));
    assert!(entity(&runtime, scout).exploring);
    let mut ticks = 0;
    let mut went_to_sea = false;
    while entity(&runtime, scout).exploring {
        step(&mut runtime, 10);
        ticks += 10;
        let (x, z) = at(&runtime, scout);
        went_to_sea |= !runtime.map().is_land(x, z);
        assert!(ticks < 6000, "still looking for {sea:?}");
    }
    assert!(went_to_sea);
    assert!(seen(&mut runtime).has_seen(ME, sea.0 as f32, sea.1 as f32));
}
