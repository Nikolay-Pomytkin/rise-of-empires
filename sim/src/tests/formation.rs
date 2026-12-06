//! Formations: a move order with a facing lines a group up in ranks, and
//! each unit turns that way once it stands on its spot.

use super::combat::{at, entity, no_mans_land};
use super::economy::{command, rich_runtime, step, ME};
use super::spawn_unit_at;
use shared::*;

#[test]
fn a_formation_puts_foot_soldiers_in_front_and_faces_the_way_dragged() {
    let (mut runtime, layout) = rich_runtime(31);
    let (x, z) = no_mans_land(&runtime, &layout, 0.0);
    // Mixed up, the catapult in front.
    let catapult = spawn_unit_at(&mut runtime, UnitType::Catapult, ME, (x + 2.0, z));
    let rider = spawn_unit_at(&mut runtime, UnitType::Cavalry, ME, (x + 1.0, z));
    let archer = spawn_unit_at(&mut runtime, UnitType::Archer, ME, (x, z + 1.0));
    let hoplites: Vec<EntityId> = (0..3)
        .map(|i| {
            spawn_unit_at(
                &mut runtime,
                UnitType::Infantry,
                ME,
                (x - 1.0, z + i as f32),
            )
        })
        .collect();
    step(&mut runtime, 1);

    // Ten tiles along the clear run, facing back the way they came (-x).
    let target = (x + 8.0, z + 15.0);
    let facing = [-1.0, 0.0];
    let mut group = vec![catapult, rider, archer];
    group.extend(&hoplites);
    let tick = runtime.current_tick() + 1;
    runtime.enqueue_commands(vec![command(
        tick,
        0,
        GameCommand::Move {
            entities: group.clone(),
            target_x: target.0,
            target_z: target.1,
            facing: Some(facing),
        },
    )]);
    step(&mut runtime, 20 * 20);

    // How far forward (toward -x) each one stands.
    let ahead = |id| -at(&runtime, id).0;
    for &hoplite in &hoplites {
        assert!(ahead(hoplite) > ahead(archer), "the foot in front");
    }
    assert!(ahead(archer) > ahead(rider) && ahead(rider) > ahead(catapult));
    for &id in &group {
        let unit = entity(&runtime, id).expect("still there");
        assert_eq!(unit.facing, Some(facing), "{id:?} faces the way dragged");
    }

    // Any other order forgets the facing.
    let tick = runtime.current_tick() + 1;
    runtime.enqueue_commands(vec![command(
        tick,
        1,
        GameCommand::Move {
            entities: vec![archer],
            target_x: target.0,
            target_z: target.1 + 2.0,
            facing: None,
        },
    )]);
    step(&mut runtime, 20 * 10);
    assert_eq!(entity(&runtime, archer).unwrap().facing, None);
}

#[test]
fn a_unit_whose_spot_is_on_a_building_still_faces_the_way_dragged() {
    let (mut runtime, layout) = rich_runtime(31);
    let (sx, sz) = layout.start;
    // Dragged out right over the town center: the middle spots are inside
    // it, and pathfinding moves those units to the nearest clear ground.
    let hoplites: Vec<EntityId> = (0..6)
        .map(|i| {
            let at = runtime
                .map()
                .nearest_land(sx + 6.0, sz + i as f32 - 3.0, 6)
                .expect("land");
            spawn_unit_at(&mut runtime, UnitType::Infantry, ME, at)
        })
        .collect();
    step(&mut runtime, 1);
    let facing = [0.0, 1.0];
    let tick = runtime.current_tick() + 1;
    runtime.enqueue_commands(vec![command(
        tick,
        0,
        GameCommand::Move {
            entities: hoplites.clone(),
            target_x: sx,
            target_z: sz,
            facing: Some(facing),
        },
    )]);
    step(&mut runtime, 20 * 20);
    for &id in &hoplites {
        let unit = entity(&runtime, id).expect("still there");
        assert_eq!(
            unit.facing,
            Some(facing),
            "{id:?} at {:?}",
            at(&runtime, id)
        );
    }
}
