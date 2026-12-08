//! Transports: soldiers carried across the water, put ashore, and lost with
//! their ship.

use super::combat::{order, RIVAL};
use super::economy::{command, me, step, ME};
use super::naval::{by_the_water, entity};
use super::{spawn_site, spawn_unit_at};
use crate::components::{Boarding, Health};
use crate::*;
use shared::*;

/// An islands map with player 1 rich, a finished dockyard on their shore,
/// a transport just off the beach beside it, and `soldiers` infantry on
/// that beach.
fn a_transport_and_soldiers(soldiers: usize) -> (SimRuntime, EntityId, Vec<EntityId>) {
    a_transport_out_and_soldiers(0, soldiers)
}

/// The same, with the transport out on the water `out` tiles beyond the
/// dockyard's waterside instead (none: just off the beach).
fn a_transport_out_and_soldiers(
    out: i32,
    soldiers: usize,
) -> (SimRuntime, EntityId, Vec<EntityId>) {
    let mut runtime = SimRuntime::init_with_map(20, 12345, MapKind::Islands);
    let layout = runtime.bootstrap_skirmish();
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .expect("player 1")
        .resources = ResourceBundle::splat(5000);
    runtime.capture_snapshot();
    let (water, shore) = by_the_water(&mut runtime, &layout, out.max(1));
    // The water nearest the beach, or further out.
    let ship_at = if out > 0 {
        water
    } else {
        runtime
            .map()
            .nearest_for(Domain::Sea, shore.0, shore.1, 4)
            .expect("water off the beach")
    };
    let ship = spawn_unit_at(&mut runtime, UnitType::Transport, ME, ship_at);
    // They spread out on the beach by themselves.
    let soldiers = (0..soldiers)
        .map(|_| spawn_unit_at(&mut runtime, UnitType::Infantry, ME, shore))
        .collect();
    step(&mut runtime, 2);
    (runtime, ship, soldiers)
}

fn board(runtime: &mut SimRuntime, entities: &[EntityId], ship: EntityId) {
    order(
        runtime,
        ME,
        GameCommand::Board {
            entities: entities.to_vec(),
            ship,
        },
    );
}

fn aboard(runtime: &SimRuntime, id: EntityId) -> Option<EntityId> {
    entity(runtime, id).inside
}

fn at(runtime: &SimRuntime, id: EntityId) -> (f32, f32) {
    let [x, _, z] = entity(runtime, id).position;
    (x, z)
}

/// Step until `done`, at most `limit` ticks.
fn until(runtime: &mut SimRuntime, limit: u32, done: impl Fn(&SimRuntime) -> bool) {
    for _ in 0..limit {
        if done(runtime) {
            return;
        }
        step(runtime, 1);
    }
}

#[test]
fn soldiers_stay_ashore_with_a_dockyard_and_cross_aboard_a_transport() {
    let (mut runtime, ship, soldiers) = a_transport_and_soldiers(3);
    let regions = runtime.map().land_regions();
    let (sx, sz) = at(&runtime, soldiers[0]);
    let home = regions.at(sx, sz);
    // The next start is on another island.
    let across = runtime.map().starts()[1];
    assert_ne!(regions.at(across.0, across.1), home, "another island");

    // A soldier told to go there by himself, dockyard or not, stays ashore.
    order(
        &mut runtime,
        ME,
        GameCommand::Move {
            entities: vec![soldiers[2]],
            target_x: across.0,
            target_z: across.1,
            facing: None,
        },
    );
    step(&mut runtime, 300);
    let (x, z) = at(&runtime, soldiers[2]);
    assert!(runtime.map().is_land(x, z), "stayed ashore at ({x}, {z})");
    assert_eq!(regions.at(x, z), home);

    // Aboard the transport: out of sight, carried with it.
    board(&mut runtime, &soldiers, ship);
    until(&mut runtime, 400, |r| {
        soldiers.iter().all(|&s| aboard(r, s) == Some(ship))
    });
    for &soldier in &soldiers {
        assert_eq!(aboard(&runtime, soldier), Some(ship), "{soldier:?} aboard");
    }
    let population = me(&runtime).population;

    // Sent to the far island, the ship sails there and puts them ashore.
    order(
        &mut runtime,
        ME,
        GameCommand::Unload {
            ship,
            target_x: across.0,
            target_z: across.1,
        },
    );
    step(&mut runtime, 20);
    assert_eq!(
        at(&runtime, soldiers[0]),
        at(&runtime, ship),
        "carried along"
    );
    until(&mut runtime, 20 * 300, |r| aboard(r, soldiers[0]).is_none());
    for &soldier in &soldiers {
        assert_eq!(aboard(&runtime, soldier), None, "{soldier:?} ashore");
        let (x, z) = at(&runtime, soldier);
        assert!(runtime.map().is_land(x, z), "on land at ({x}, {z})");
        assert_eq!(
            regions.at(x, z),
            regions.at(across.0, across.1),
            "on the far island"
        );
    }
    assert_eq!(me(&runtime).population, population, "nobody lost");
}

#[test]
fn a_transport_carries_only_what_it_has_room_for() {
    let (mut runtime, ship, soldiers) = a_transport_and_soldiers(28);
    let room = runtime.unit_def(UnitType::Transport).unwrap().carries;
    assert!(soldiers.len() as u32 > room, "more than it holds");
    board(&mut runtime, &soldiers, ship);
    step(&mut runtime, 900);
    let carried = soldiers
        .iter()
        .filter(|&&s| aboard(&runtime, s) == Some(ship))
        .count() as u32;
    assert_eq!(carried, room, "a full ship");
    // The rest gave up and stand on the beach.
    for &soldier in &soldiers {
        if aboard(&runtime, soldier).is_none() {
            let (x, z) = at(&runtime, soldier);
            assert!(runtime.map().is_land(x, z));
        }
    }
    // Ships, buildings and a rival's ship take nobody aboard.
    let beside = at(&runtime, ship);
    let rival_ship = spawn_unit_at(&mut runtime, UnitType::Transport, RIVAL, beside);
    let left: Vec<EntityId> = soldiers
        .iter()
        .copied()
        .filter(|&s| aboard(&runtime, s).is_none())
        .collect();
    step(&mut runtime, 1);
    board(&mut runtime, &left, rival_ship);
    step(&mut runtime, 300);
    for &soldier in &left {
        assert_eq!(aboard(&runtime, soldier), None);
    }
}

#[test]
fn unloading_beside_the_shore_puts_them_ashore_at_once_and_any_order_calls_boarding_off() {
    let (mut runtime, ship, soldiers) = a_transport_and_soldiers(2);
    board(&mut runtime, &soldiers[..1], ship);
    until(&mut runtime, 400, |r| aboard(r, soldiers[0]) == Some(ship));
    assert_eq!(aboard(&runtime, soldiers[0]), Some(ship));
    // Orders to someone aboard are refused: it stays aboard.
    let (x, z) = at(&runtime, ship);
    order(
        &mut runtime,
        ME,
        GameCommand::Move {
            entities: vec![soldiers[0]],
            target_x: x + 10.0,
            target_z: z,
            facing: None,
        },
    );
    step(&mut runtime, 5);
    assert_eq!(aboard(&runtime, soldiers[0]), Some(ship));

    // The second is told to board, then at once to stop: it stays ashore.
    let tick = runtime.current_tick();
    let orders = [
        GameCommand::Board {
            entities: vec![soldiers[1]],
            ship,
        },
        GameCommand::Stop {
            entities: vec![soldiers[1]],
        },
    ];
    runtime.enqueue_commands(
        orders
            .into_iter()
            .enumerate()
            .map(|(sequence, order)| command(tick + 1, sequence as u64, order))
            .collect(),
    );
    step(&mut runtime, 300);
    assert_eq!(aboard(&runtime, soldiers[1]), None);

    // Unloaded where it lies: everyone ashore within a few ticks, beside it.
    order(
        &mut runtime,
        ME,
        GameCommand::Unload {
            ship,
            target_x: x,
            target_z: z,
        },
    );
    until(&mut runtime, 100, |r| aboard(r, soldiers[0]).is_none());
    assert_eq!(aboard(&runtime, soldiers[0]), None);
    let (lx, lz) = at(&runtime, soldiers[0]);
    let (sx, sz) = at(&runtime, ship);
    assert!(runtime.map().is_land(lx, lz));
    assert!(distance(lx, lz, sx, sz) <= crate::systems::UNLOAD_REACH + 0.01);
}

#[test]
fn those_aboard_go_down_with_their_ship() {
    let (mut runtime, ship, soldiers) = a_transport_and_soldiers(2);
    board(&mut runtime, &soldiers, ship);
    until(&mut runtime, 400, |r| {
        soldiers.iter().all(|&s| aboard(r, s) == Some(ship))
    });
    let population = me(&runtime).population;
    let entity_of = runtime.sim_world_mut().get_bevy_entity(ship).unwrap();
    runtime
        .world_mut()
        .get_mut::<Health>(entity_of)
        .unwrap()
        .current = 0;
    step(&mut runtime, 1);
    let snapshot = runtime.get_snapshot().unwrap();
    for id in soldiers.iter().chain([&ship]) {
        assert!(snapshot.entities.iter().all(|e| e.id != *id), "{id:?} gone");
    }
    // Three places freed: the ship's and its two soldiers'.
    assert_eq!(me(&runtime).population, population - 3);

    // Deleting a loaded transport takes them with it too.
    let (mut runtime, ship, soldiers) = a_transport_and_soldiers(1);
    board(&mut runtime, &soldiers, ship);
    until(&mut runtime, 400, |r| aboard(r, soldiers[0]) == Some(ship));
    order(
        &mut runtime,
        ME,
        GameCommand::Delete {
            entities: vec![ship],
        },
    );
    step(&mut runtime, 2);
    let snapshot = runtime.get_snapshot().unwrap();
    assert!(snapshot.entities.iter().all(|e| e.id != soldiers[0]));
}

#[test]
fn those_making_for_a_ship_give_up_when_the_last_transport_is_gone() {
    let (mut runtime, ship, soldiers) = a_transport_out_and_soldiers(6, 2);
    let boarding = |runtime: &mut SimRuntime, id: EntityId| {
        let entity = runtime.sim_world_mut().get_bevy_entity(id).unwrap();
        runtime.world_mut().get::<Boarding>(entity).is_some()
    };
    board(&mut runtime, &soldiers, ship);
    step(&mut runtime, 3);
    for &soldier in &soldiers {
        assert!(boarding(&mut runtime, soldier), "{soldier:?} making for it");
    }
    // The only transport there is goes.
    order(
        &mut runtime,
        ME,
        GameCommand::Delete {
            entities: vec![ship],
        },
    );
    step(&mut runtime, 2);
    for &soldier in &soldiers {
        assert!(
            !boarding(&mut runtime, soldier),
            "{soldier:?} still making for a ship that is gone"
        );
        assert_eq!(aboard(&runtime, soldier), None);
    }
}

#[test]
fn a_transport_lying_out_of_reach_comes_in_for_those_boarding() {
    let (mut runtime, ship, soldiers) = a_transport_out_and_soldiers(6, 2);
    let (sx, sz) = at(&runtime, soldiers[0]);
    let (bx, bz) = at(&runtime, ship);
    assert!(distance(sx, sz, bx, bz) > crate::systems::BOARD_REACH + 1.0);
    board(&mut runtime, &soldiers, ship);
    until(&mut runtime, 600, |r| {
        soldiers.iter().all(|&s| aboard(r, s) == Some(ship))
    });
    for &soldier in &soldiers {
        assert_eq!(aboard(&runtime, soldier), Some(ship), "{soldier:?} aboard");
    }
}

#[test]
fn a_citizen_aboard_is_not_sent_off_to_work() {
    let (mut runtime, ship, soldiers) = a_transport_and_soldiers(1);
    let beach = at(&runtime, soldiers[0]);
    let citizen = spawn_unit_at(&mut runtime, UnitType::Citizen, ME, beach);
    step(&mut runtime, 1);
    board(&mut runtime, &[citizen], ship);
    until(&mut runtime, 400, |r| aboard(r, citizen) == Some(ship));
    assert_eq!(aboard(&runtime, citizen), Some(ship));
    // A site nobody is building, which an idle citizen ashore would go to.
    let town = runtime.map().starts()[0];
    let farm = runtime.building_def(BuildingType::Farm).unwrap().clone();
    spawn_site(&mut runtime, &farm, ME, (town.0 + 6.0, town.1 + 6.0));
    // Long past the wait after which an idle citizen looks for work.
    let rate = runtime.tick_rate();
    step(
        &mut runtime,
        (crate::systems::FIND_WORK_AFTER_SECONDS + 3) * rate,
    );
    assert_eq!(aboard(&runtime, citizen), Some(ship));
    let activity = entity(&runtime, citizen)
        .citizen
        .as_ref()
        .map(|c| c.activity);
    assert_eq!(activity, Some(CitizenActivity::Idle));
}
