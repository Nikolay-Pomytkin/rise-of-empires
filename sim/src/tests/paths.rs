//! How much searching for paths a player's units get (`PathWork`).

use bevy_ecs::prelude::*;
use shared::{EntityId, GameCommand, MapKind, PlayerId, SkirmishSetup, StampedCommand, UnitType};

use super::spawn_unit_at;
use crate::components::{MoveTarget, Path, SimEntity, SimPosition, Unreached};
use crate::systems::{
    PathWork, MAX_EXPANSIONS, WORK_AT_ONCE, WORK_FOR_UNREACHED, WORK_PER_TICK, WORK_TO_PLAN,
};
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
        0,
        GameCommand::Move {
            entities: units.to_vec(),
            target_x: to.0,
            target_z: to.1,
            facing: None,
        },
    )]);
}

/// My order for `units` to go to `to`, on `tick`.
fn order(tick: u64, sequence: u64, units: &[EntityId], to: (f32, f32)) -> StampedCommand {
    StampedCommand::new(
        tick,
        ME,
        sequence,
        GameCommand::Move {
            entities: units.to_vec(),
            target_x: to.0,
            target_z: to.1,
            facing: None,
        },
    )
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

/// Which of `units` have a path that was searched for.
fn planned(runtime: &mut SimRuntime, units: &[EntityId]) -> Vec<EntityId> {
    let world = runtime.world_mut();
    let mut with = world.query_filtered::<&SimEntity, With<Path>>();
    let mut ids: Vec<EntityId> = with
        .iter(world)
        .map(|unit| unit.id)
        .filter(|id| units.contains(id))
        .collect();
    ids.sort();
    ids
}

/// Whether `unit` is on its way somewhere.
fn under_way(runtime: &mut SimRuntime, unit: EntityId) -> bool {
    let world = runtime.world_mut();
    let mut moving = world.query_filtered::<&SimEntity, With<MoveTarget>>();
    moving.iter(world).any(|sim| sim.id == unit)
}

/// `player` has had so much searching that none is left for a long while.
fn spend_all(runtime: &mut SimRuntime, player: PlayerId) {
    *runtime.world_mut().resource_mut::<PathWork>() =
        PathWork::restored(&[(player, 1000 * WORK_AT_ONCE)]);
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

/// Which of `units` have had a search that fell short of its goal.
fn fell_short(runtime: &mut SimRuntime, units: &[EntityId]) -> usize {
    let world = runtime.world_mut();
    let mut marked = world.query_filtered::<&SimEntity, With<Unreached>>();
    marked
        .iter(world)
        .filter(|unit| units.contains(&unit.id))
        .count()
}

/// What the last search to start may cost past a limit: it may go the
/// whole way twice (the second time for a unit hemmed in).
const LAST_SEARCH: u32 = 2 * MAX_EXPANSIONS as u32 + WORK_TO_PLAN;

#[test]
fn a_player_who_orders_an_army_out_of_reach_over_and_over_gets_only_so_much_searching() {
    let (mut runtime, army, rival, across) = an_army_and_a_place_out_of_reach();
    let began: Vec<(f32, f32)> = army.iter().map(|&unit| place(&mut runtime, unit)).collect();
    let home = place(&mut runtime, rival);

    // One order for the whole army is more searching than a player gets at
    // once. The lowest ids are searched for; there is none for the rest.
    send(&mut runtime, ME, &army, across);
    send(&mut runtime, RIVAL, &[rival], (home.0 + 3.0, home.1));
    runtime.step();
    let searched = fell_short(&mut runtime, &army);
    assert!(searched > 0, "none of the army was searched for");
    assert!(
        searched <= (WORK_AT_ONCE / MAX_EXPANSIONS as u32) as usize + 1,
        "{searched} searched for in one tick"
    );
    assert_eq!(planned(&mut runtime, &army), army[..searched]);
    assert!(behind(&mut runtime, ME) <= WORK_AT_ONCE + LAST_SEARCH);
    // The other player's soldier, ordered on the same tick and with a
    // higher id than any of them, has its path.
    assert_eq!(planned(&mut runtime, &[rival]), [rival]);
    assert!(behind(&mut runtime, RIVAL) < MAX_EXPANSIONS as u32);

    // The same order every tick, as fast as a client may send them. All of
    // them together have what a player may be behind by and what the ticks
    // gave back.
    const TICKS: u32 = 150;
    let mut all = 0;
    for _ in 0..TICKS {
        let before = behind(&mut runtime, ME);
        send(&mut runtime, ME, &army, across);
        runtime.step();
        let after = behind(&mut runtime, ME);
        assert!(after <= WORK_AT_ONCE + LAST_SEARCH, "{after} cells behind");
        all += after.saturating_sub(before.saturating_sub(WORK_PER_TICK));
    }
    assert!(
        all <= WORK_AT_ONCE + TICKS * WORK_PER_TICK + LAST_SEARCH,
        "{all} cells searched in {TICKS} ticks"
    );
    // The soldiers there was no searching for were not left standing: each
    // headed straight for where it was sent, as far as it could get.
    let moved = army
        .iter()
        .zip(&began)
        .filter(|&(&unit, &from)| place(&mut runtime, unit) != from)
        .count();
    assert!(moved > ARMY * 3 / 4, "{moved} of the army set off");
    // And the other player's soldier is planned as ever.
    send(&mut runtime, RIVAL, &[rival], home);
    runtime.step();
    assert_eq!(planned(&mut runtime, &[rival]), [rival]);

    // Once the orders stop, the player is caught up before long. (A soldier
    // that walked into a building on its way is searched for when there is
    // searching again.)
    for _ in 0..(2 * ARMY + 200) {
        runtime.step();
    }
    assert_eq!(behind(&mut runtime, ME), 0);
}

#[test]
fn a_unit_ordered_past_the_limit_walks_straight_until_something_stops_it() {
    let (mut runtime, army, _, across) = an_army_and_a_place_out_of_reach();
    let runner = army[0];
    let from = place(&mut runtime, runner);
    spend_all(&mut runtime, ME);
    let spent = behind(&mut runtime, ME);

    send(&mut runtime, ME, &[runner], across);
    runtime.step();
    // Nothing was searched for it,
    assert!(planned(&mut runtime, &[runner]).is_empty());
    assert_eq!(fell_short(&mut runtime, &[runner]), 0);
    assert_eq!(behind(&mut runtime, ME), spent - WORK_PER_TICK);
    // and it is on its way all the same, along the line to where it was
    // sent.
    let mut last = from;
    let mut ticks = 0;
    while under_way(&mut runtime, runner) {
        runtime.step();
        ticks += 1;
        assert!(ticks < 2_000, "the runner never stopped");
        let at = place(&mut runtime, runner);
        let (gone, whole) = (
            (at.0 - from.0, at.1 - from.1),
            (across.0 - from.0, across.1 - from.1),
        );
        let off = (gone.0 * whole.1 - gone.1 * whole.0).abs() / whole.0.hypot(whole.1);
        assert!(off < 0.6, "{off} tiles off the straight line at {at:?}");
        last = at;
    }
    // It got a good way, and stopped on its own island at the first thing
    // in its way, having searched for nothing.
    let gone = (last.0 - from.0).hypot(last.1 - from.1);
    assert!(gone > 10.0, "the runner went {gone} tiles");
    assert!(runtime.map().is_land(last.0, last.1));
    let short = (across.0 - last.0).hypot(across.1 - last.1);
    assert!(
        short > 5.0,
        "the runner is {short} tiles from across the sea"
    );
    assert!(planned(&mut runtime, &[runner]).is_empty());
    assert_eq!(fell_short(&mut runtime, &[runner]), 0);
}

#[test]
fn a_unit_ordered_past_the_limit_stops_at_a_building_in_its_way() {
    // With searching to spare the soldier walks round the wall. Without, it
    // walks up to it and stops there.
    use super::combat::{no_mans_land, two_player_match};
    let wall_in_the_way = |spent: bool| {
        let (mut runtime, bases) = two_player_match(shared::VictoryCondition::default());
        let centre = no_mans_land(&runtime, &bases[0], 15.0);
        let centre = (centre.0.round(), centre.1.round());
        let wall = runtime
            .building_def(shared::BuildingType::Wall)
            .expect("walls")
            .clone();
        for step in -4..=4 {
            super::spawn_finished(&mut runtime, &wall, ME, (centre.0, centre.1 + step as f32));
        }
        let from = (centre.0 - 5.0, centre.1);
        let to = (centre.0 + 5.0, centre.1);
        let runner = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, from);
        runtime.step();
        if spent {
            spend_all(&mut runtime, ME);
        }
        send(&mut runtime, ME, &[runner], to);
        for _ in 0..600 {
            runtime.step();
        }
        let at = place(&mut runtime, runner);
        (at, to, centre, under_way(&mut runtime, runner))
    };

    let (at, to, _, _) = wall_in_the_way(false);
    assert!((at.0 - to.0).hypot(at.1 - to.1) < 0.5, "it got to {at:?}");

    let (at, _, centre, under_way) = wall_in_the_way(true);
    assert!(!under_way, "the soldier is still making for it");
    assert!(at.0 < centre.0, "it got past the wall, to {at:?}");
    assert!(
        centre.0 - at.0 < 2.0,
        "it stopped short of the wall, at {at:?}"
    );
    assert!(
        (at.1 - centre.1).abs() < 0.6,
        "it left the straight line: {at:?}"
    );
}

#[test]
fn units_whose_searches_keep_falling_short_do_not_use_up_what_the_players_others_get() {
    // Soldiers who keep making for somewhere out of reach (an enemy behind
    // a wall does it without the player sending a thing) use up all the
    // searching they are given. An order to another unit is searched for
    // all the same, though its id is higher than theirs.
    let (mut runtime, mut army, _, across) = an_army_and_a_place_out_of_reach();
    let runner = army.pop().expect("an army");
    let from = place(&mut runtime, runner);
    for _ in 0..80 {
        send(&mut runtime, ME, &army, across);
        runtime.step();
    }
    assert_eq!(fell_short(&mut runtime, &army), army.len());
    assert!(behind(&mut runtime, ME) >= WORK_FOR_UNREACHED - WORK_PER_TICK);

    let to = runtime
        .map()
        .nearest_land(from.0 - 6.0, from.1 - 6.0, 8)
        .expect("land on the same island");
    let tick = runtime.current_tick() + 1;
    runtime.enqueue_commands(vec![
        order(tick, 0, &army, across),
        order(tick, 1, &[runner], to),
    ]);
    runtime.step();
    assert_eq!(planned(&mut runtime, &[runner]), [runner]);
    for _ in 0..10 {
        send(&mut runtime, ME, &army, across);
        runtime.step();
    }
    assert_ne!(place(&mut runtime, runner), from, "the runner set off");
    assert_eq!(fell_short(&mut runtime, &[runner]), 0);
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
    assert_eq!(planned(&mut runtime, &army), army);
    assert_eq!(fell_short(&mut runtime, &army), 0);
    assert!(behind(&mut runtime, ME) < WORK_AT_ONCE / 4);
}

#[test]
fn scouts_told_to_explore_over_and_over_get_only_so_much_looking() {
    // Looking for somewhere to explore is a search over the map too. Forty
    // scouts told to stop and explore again on every tick each look afresh
    // on every tick, unless looking comes out of what the player gets.
    const SCOUTS: usize = 40;
    const TICKS: u32 = 100;
    let setup = SkirmishSetup {
        map: MapKind::Islands,
        extra_humans: 1,
        ..SkirmishSetup::default()
    };
    let (mut runtime, bases) = SimRuntime::start_match(TICK_RATE, 31, &setup);
    let (x, z) = bases[0].start;
    let scouts: Vec<EntityId> = (0..SCOUTS)
        .map(|index| {
            let (dx, dz) = ((index % 10) as f32, (index / 10) as f32);
            let at = runtime
                .map()
                .nearest_land(x + 4.0 + dx, z + 4.0 + dz, 8)
                .expect("land by the town center");
            spawn_unit_at(&mut runtime, UnitType::Scout, ME, at)
        })
        .collect();
    let began: Vec<(f32, f32)> = scouts
        .iter()
        .map(|&scout| place(&mut runtime, scout))
        .collect();
    // One look reaches every tile of the map at most, twice over when the
    // first finds nowhere that is the scout's own.
    let side = 2 * runtime.map().half() as u32 + 1;
    let one_look = 2 * side * side + WORK_TO_PLAN;

    let mut all = 0;
    for _ in 0..TICKS {
        let before = behind(&mut runtime, ME);
        let tick = runtime.current_tick() + 1;
        runtime.enqueue_commands(vec![
            StampedCommand::new(
                tick,
                ME,
                0,
                GameCommand::Stop {
                    entities: scouts.clone(),
                },
            ),
            StampedCommand::new(
                tick,
                ME,
                1,
                GameCommand::Explore {
                    scouts: scouts.clone(),
                },
            ),
        ]);
        runtime.step();
        let after = behind(&mut runtime, ME);
        assert!(after <= WORK_AT_ONCE + one_look, "{after} cells behind");
        all += after.saturating_sub(before.saturating_sub(WORK_PER_TICK));
    }
    assert!(all > 0, "looking is counted");
    assert!(
        all <= WORK_AT_ONCE + TICKS * WORK_PER_TICK + one_look,
        "{all} cells searched in {TICKS} ticks"
    );

    // Left alone, every scout is planned for in time and sets off.
    for _ in 0..400 {
        runtime.step();
    }
    for (&scout, &from) in scouts.iter().zip(&began) {
        assert_ne!(place(&mut runtime, scout), from, "{scout:?} never set off");
    }
}

#[test]
fn soldiers_at_a_wall_they_cannot_pass_do_not_use_up_what_the_players_other_units_get() {
    // Nobody sends these searches: soldiers standing by an enemy behind a
    // wall keep making for it by themselves, and each search goes the whole
    // way. All of it is their own player's searching. A unit that player
    // then orders somewhere it can walk to is searched for all the same.
    use super::combat::{no_mans_land, two_player_match};
    const SOLDIERS: i32 = 32;
    const HALF: i32 = 10;
    let (mut runtime, bases) = two_player_match(shared::VictoryCondition::default());
    let centre = no_mans_land(&runtime, &bases[0], 15.0);
    let centre = (centre.0.round(), centre.1.round());
    let wall = runtime
        .building_def(shared::BuildingType::Wall)
        .expect("walls")
        .clone();
    // A ring of the rival's wall with one of their soldiers inside,
    let half = HALF as f32;
    for step in -HALF..=HALF {
        let step = step as f32;
        for at in [
            (centre.0 + step, centre.1 - half),
            (centre.0 + step, centre.1 + half),
            (centre.0 - half, centre.1 + step),
            (centre.0 + half, centre.1 + step),
        ] {
            super::spawn_finished(&mut runtime, &wall, RIVAL, at);
        }
    }
    spawn_unit_at(
        &mut runtime,
        UnitType::Infantry,
        RIVAL,
        (centre.0 + half - 3.0, centre.1),
    );
    // mine standing just outside it,
    let army: Vec<EntityId> = (0..SOLDIERS)
        .map(|index| {
            let at = (
                centre.0 + half + 3.0 + (index % 2) as f32,
                centre.1 + (index / 2 - SOLDIERS / 4) as f32,
            );
            spawn_unit_at(&mut runtime, UnitType::Infantry, ME, at)
        })
        .collect();
    // and one more of mine, trained after them, some way off.
    let far = runtime
        .map()
        .nearest_land(centre.0 + half + 22.0, centre.1, 8)
        .expect("land");
    let runner = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, far);

    let mut searched = 0u64;
    for _ in 0..100 {
        let before = behind(&mut runtime, ME);
        runtime.step();
        let after = behind(&mut runtime, ME);
        searched += u64::from(after.saturating_sub(before.saturating_sub(WORK_PER_TICK)));
    }
    // The soldiers do search, a good deal, and get the half that is theirs.
    assert!(
        searched > 20 * MAX_EXPANSIONS as u64,
        "{searched} cells searched: the soldiers are not making for the enemy"
    );
    assert!(fell_short(&mut runtime, &army) > 0);
    assert!(behind(&mut runtime, ME) < WORK_AT_ONCE);

    send(&mut runtime, ME, &[runner], (far.0 + 6.0, far.1));
    runtime.step();
    assert_eq!(planned(&mut runtime, &[runner]), [runner]);
    for _ in 0..3 {
        runtime.step();
    }
    assert_ne!(place(&mut runtime, runner), far, "the runner set off");
}
