//! How much searching for paths a player's units get (`PathWork`).

use bevy_ecs::prelude::*;
use shared::{EntityId, GameCommand, MapKind, PlayerId, SkirmishSetup, StampedCommand, UnitType};

use super::spawn_unit_at;
use crate::components::{PathDue, SimEntity, SimPosition};
use crate::systems::{PathWork, MAX_EXPANSIONS, WORK_AT_ONCE, WORK_PER_TICK, WORK_TO_PLAN};
use crate::SimRuntime;

const TICK_RATE: u32 = 20;
const ME: PlayerId = PlayerId::PLAYER_1;
const RIVAL: PlayerId = PlayerId::PLAYER_2;
/// More soldiers than a player's searching covers at once, when every
/// search goes the whole way.
const ARMY: usize = 60;

/// Two people on an island each. The first has an army by their town
/// center and the second one soldier by theirs. Also where the second
/// started: across the sea, where no soldier of the first can walk.
pub(super) fn an_army_and_a_place_out_of_reach() -> (SimRuntime, Vec<EntityId>, EntityId, (f32, f32))
{
    let setup = SkirmishSetup {
        map: MapKind::Islands,
        extra_humans: 1,
        ..SkirmishSetup::default()
    };
    let (mut runtime, bases) = SimRuntime::start_match(TICK_RATE, 31, &setup);
    let (mine, theirs) = (bases[0].start, bases[1].start);
    let near = |runtime: &SimRuntime, (x, z): (f32, f32), index: usize| {
        let (dx, dz) = ((index % 10) as f32, (index / 10) as f32);
        runtime
            .map()
            .nearest_land(x + 4.0 + dx, z + 4.0 + dz, 8)
            .expect("land by the town center")
    };
    let army = (0..ARMY)
        .map(|index| {
            let at = near(&runtime, mine, index);
            spawn_unit_at(&mut runtime, UnitType::Infantry, ME, at)
        })
        .collect();
    let at = near(&runtime, theirs, 0);
    let rival = spawn_unit_at(&mut runtime, UnitType::Infantry, RIVAL, at);
    (runtime, army, rival, theirs)
}

/// `player` orders `units` to `to`, on the next tick.
pub(super) fn send(runtime: &mut SimRuntime, player: PlayerId, units: &[EntityId], to: (f32, f32)) {
    let tick = runtime.current_tick() + 1;
    runtime.enqueue_commands(vec![StampedCommand::new(
        tick,
        player,
        tick,
        GameCommand::Move {
            entities: units.to_vec(),
            target_x: to.0,
            target_z: to.1,
            facing: None,
        },
    )]);
}

/// How many cells of searching `player`'s units are behind by.
fn behind(runtime: &mut SimRuntime, player: PlayerId) -> u32 {
    runtime
        .world_mut()
        .resource::<PathWork>()
        .saved()
        .into_iter()
        .find(|&(whose, _)| whose == player)
        .map_or(0, |(_, cells)| cells)
}

/// Which of `units` wait for a path.
fn waiting(runtime: &mut SimRuntime, units: &[EntityId]) -> Vec<EntityId> {
    let world = runtime.world_mut();
    let mut due = world.query_filtered::<&SimEntity, With<PathDue>>();
    let mut ids: Vec<EntityId> = due
        .iter(world)
        .map(|unit| unit.id)
        .filter(|id| units.contains(id))
        .collect();
    ids.sort();
    ids
}

fn place(runtime: &mut SimRuntime, unit: EntityId) -> (f32, f32) {
    let world = runtime.world_mut();
    let mut units = world.query::<(&SimEntity, &SimPosition)>();
    units
        .iter(world)
        .find(|(sim, _)| sim.id == unit)
        .map(|(_, at)| (at.x, at.z))
        .expect("the unit is there")
}

/// The most a player's units can be behind by: no search starts at
/// `WORK_AT_ONCE`, and the last to start may go the whole way twice (the
/// second time for a unit hemmed in).
const MOST_BEHIND: u32 = WORK_AT_ONCE + 2 * MAX_EXPANSIONS as u32 + WORK_TO_PLAN;

#[test]
fn a_player_who_orders_an_army_out_of_reach_over_and_over_gets_only_so_much_searching() {
    let (mut runtime, army, rival, across) = an_army_and_a_place_out_of_reach();
    let began: Vec<(f32, f32)> = army.iter().map(|&unit| place(&mut runtime, unit)).collect();
    let home = place(&mut runtime, rival);

    // One order for the whole army is more searching than a player gets at
    // once: the soldiers it runs out for wait, the highest ids last.
    send(&mut runtime, ME, &army, across);
    send(&mut runtime, RIVAL, &[rival], (home.0 + 3.0, home.1));
    runtime.step();
    let held = waiting(&mut runtime, &army);
    assert!(!held.is_empty(), "the whole army was planned at once");
    assert!(held.len() < ARMY / 2, "{} of {ARMY} wait", held.len());
    assert_eq!(held, army[ARMY - held.len()..], "the last of them wait");
    assert!(behind(&mut runtime, ME) <= MOST_BEHIND);
    // The other player's soldier, ordered on the same tick and with a
    // higher id than any of them, has its path.
    assert!(waiting(&mut runtime, &[rival]).is_empty());
    assert!(behind(&mut runtime, RIVAL) < MAX_EXPANSIONS as u32);

    // One who waits stands where it is.
    let last = *army.last().expect("an army");
    let stood = place(&mut runtime, last);
    runtime.step();
    assert_eq!(place(&mut runtime, last), stood);

    // The same order every tick, as fast as a client may send them: each
    // tick's searching is what a tick gives back and no more.
    for _ in 0..100 {
        let before = behind(&mut runtime, ME);
        send(&mut runtime, ME, &army, across);
        runtime.step();
        let after = behind(&mut runtime, ME);
        assert!(after <= MOST_BEHIND, "{after} cells behind");
        let searched = after.saturating_sub(before.saturating_sub(WORK_PER_TICK));
        assert!(
            searched <= WORK_PER_TICK + 2 * MAX_EXPANSIONS as u32 + WORK_TO_PLAN,
            "{searched} cells searched in a tick"
        );
    }
    // And the other player's soldier walked on all the while.
    send(&mut runtime, RIVAL, &[rival], home);
    runtime.step();
    assert!(waiting(&mut runtime, &[rival]).is_empty());

    // Once the orders stop, every soldier has its turn and sets off.
    for _ in 0..(2 * ARMY + 200) {
        runtime.step();
    }
    assert!(waiting(&mut runtime, &army).is_empty());
    assert_eq!(behind(&mut runtime, ME), 0);
    for (&unit, &from) in army.iter().zip(&began) {
        assert_ne!(place(&mut runtime, unit), from, "{unit:?} never set off");
    }
}

#[test]
fn an_army_sent_where_it_can_walk_is_planned_at_once() {
    // What a player's own orders ask for is well short of the limit: the
    // whole army has its paths on the tick of the order.
    let (mut runtime, army, _, _) = an_army_and_a_place_out_of_reach();
    let from = place(&mut runtime, army[0]);
    let to = runtime
        .map()
        .nearest_land(from.0 - 14.0, from.1 - 14.0, 8)
        .expect("land on the same island");
    send(&mut runtime, ME, &army, to);
    runtime.step();
    assert!(waiting(&mut runtime, &army).is_empty());
    assert!(behind(&mut runtime, ME) < WORK_AT_ONCE / 4);
}
