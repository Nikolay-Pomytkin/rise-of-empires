//! How much searching for paths a player's units get (`PathWork`), and
//! whether an order gets them to the other side of the map.

use bevy_ecs::prelude::*;
use shared::{
    AiDifficulty, Domain, EntityId, GameCommand, GameMap, MapKind, PlayerId, SkirmishSetup,
    StampedCommand, UnitType,
};

use super::spawn_unit_at;
use crate::components::{MoveTarget, Path, PathDue, SimEntity, SimPosition, Unreached};
use crate::systems::{
    cell_of, find_path, Obstacles, PathWork, Roads, Walker, MAX_EXPANSIONS, WORK_AT_ONCE,
    WORK_FOR_UNREACHED, WORK_IN_A_TICK, WORK_PER_TICK, WORK_TO_PLAN,
};
use crate::SimRuntime;

const TICK_RATE: u32 = 20;
const ME: PlayerId = PlayerId::PLAYER_1;
const RIVAL: PlayerId = PlayerId::PLAYER_2;
/// More soldiers than a player's searching covers at once, when every
/// search goes the whole way.
const ARMY: usize = 60;

/// Two people on an island each. The first has an army by a ring of their
/// own wall with nothing inside it, and the second one soldier by their
/// town center. Also the middle of the ring: on the army's own island, and
/// nowhere a soldier can walk to, so a search for the way goes on until it
/// has spent all it may.
pub(super) fn an_army_and_a_place_out_of_reach() -> (SimRuntime, Vec<EntityId>, EntityId, (f32, f32))
{
    use super::combat::{no_mans_land, two_player_match};
    const HALF: i32 = 10;
    let (mut runtime, bases) = two_player_match(shared::VictoryCondition::default());
    let centre = no_mans_land(&runtime, &bases[0], 15.0);
    let centre = (centre.0.round(), centre.1.round());
    let wall = runtime
        .building_def(shared::BuildingType::Wall)
        .expect("walls")
        .clone();
    let half = HALF as f32;
    for step in -HALF..=HALF {
        let step = step as f32;
        for at in [
            (centre.0 + step, centre.1 - half),
            (centre.0 + step, centre.1 + half),
            (centre.0 - half, centre.1 + step),
            (centre.0 + half, centre.1 + step),
        ] {
            super::spawn_finished(&mut runtime, &wall, ME, at);
        }
    }
    let army = (0..ARMY)
        .map(|index| {
            let at = (
                centre.0 + half + 3.0 + (index % 4) as f32,
                centre.1 + (index / 4) as f32 - 7.0,
            );
            assert!(runtime.map().is_land(at.0, at.1), "no land at {at:?}");
            spawn_unit_at(&mut runtime, UnitType::Infantry, ME, at)
        })
        .collect();
    let (x, z) = bases[1].start;
    let at = runtime
        .map()
        .nearest_land(x + 4.0, z + 4.0, 8)
        .expect("land by the town center");
    let rival = spawn_unit_at(&mut runtime, UnitType::Infantry, RIVAL, at);
    (runtime, army, rival, centre)
}

/// Two people on an island each. The first has an army by their town
/// center. Also where the second started: across the sea.
fn an_army_and_another_island() -> (SimRuntime, Vec<EntityId>, (f32, f32)) {
    let setup = SkirmishSetup {
        map: MapKind::Islands,
        extra_humans: 1,
        // The tests know the land this seed gives without.
        fair_starts: false,
        geography: shared::Geography::Original,
        ..SkirmishSetup::default()
    };
    let (mut runtime, bases) = SimRuntime::start_match(TICK_RATE, 31, &setup);
    let (mine, theirs) = (bases[0].start, bases[1].start);
    let army = (0..ARMY)
        .map(|index| {
            let (dx, dz) = ((index % 10) as f32, (index / 10) as f32);
            let at = runtime
                .map()
                .nearest_land(mine.0 + 4.0 + dx, mine.1 + 4.0 + dz, 8)
                .expect("land by the town center");
            spawn_unit_at(&mut runtime, UnitType::Infantry, ME, at)
        })
        .collect();
    (runtime, army, theirs)
}

/// Whether `unit` is on its way somewhere.
fn under_way(runtime: &mut SimRuntime, unit: EntityId) -> bool {
    let world = runtime.world_mut();
    let mut moving = world.query_filtered::<&SimEntity, With<MoveTarget>>();
    moving.iter(world).any(|sim| sim.id == unit)
}

/// `player` has had so much searching that their units wait `ticks` ticks
/// for a path.
fn spend_for(runtime: &mut SimRuntime, player: PlayerId, ticks: u32) {
    *runtime.world_mut().resource_mut::<PathWork>() =
        PathWork::restored(&[(player, WORK_AT_ONCE + ticks * WORK_PER_TICK)]);
}

/// How far ahead of (x, z) the water is, on the way to `to`, in tiles: up
/// to `most`.
fn water_ahead(runtime: &SimRuntime, (x, z): (f32, f32), to: (f32, f32), most: f32) -> Option<f32> {
    let (dx, dz) = (to.0 - x, to.1 - z);
    let far = (dx * dx + dz * dz).sqrt();
    (1..=(most * 4.0) as u32)
        .map(|step| step as f32 / 4.0)
        .find(|ahead| {
            !runtime
                .map()
                .is_land(x + dx / far * ahead, z + dz / far * ahead)
        })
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

/// Which of `units` have a path to walk by.
fn on_a_path(runtime: &mut SimRuntime, units: &[EntityId]) -> Vec<EntityId> {
    let world = runtime.world_mut();
    let mut paths = world.query_filtered::<&SimEntity, With<Path>>();
    let mut ids: Vec<EntityId> = paths
        .iter(world)
        .map(|unit| unit.id)
        .filter(|id| units.contains(id))
        .collect();
    ids.sort();
    ids
}

/// How many ticks the one of `units` that has waited longest for its path
/// has waited.
fn longest_wait(runtime: &mut SimRuntime, units: &[EntityId]) -> u64 {
    let now = runtime.current_tick();
    let world = runtime.world_mut();
    let mut due = world.query::<(&SimEntity, &PathDue)>();
    due.iter(world)
        .filter(|(unit, _)| units.contains(&unit.id))
        .map(|(_, due)| now.saturating_sub(due.since))
        .max()
        .unwrap_or(0)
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

    // One order for the whole army is more searching than a player gets in
    // a tick: the soldiers it runs out for wait, the highest ids last.
    send(&mut runtime, ME, &army, across);
    send(&mut runtime, RIVAL, &[rival], (home.0 + 3.0, home.1));
    runtime.step();
    let held = waiting(&mut runtime, &army);
    assert!(held.len() < ARMY, "none of the army was planned");
    let planned = ARMY - held.len();
    assert!(
        planned <= (WORK_IN_A_TICK / MAX_EXPANSIONS as u32) as usize + 1,
        "{planned} planned in one tick"
    );
    assert_eq!(held, army[planned..], "the last of them wait");
    assert!(behind(&mut runtime, ME) <= WORK_IN_A_TICK + LAST_SEARCH);
    // The other player's soldier, ordered on the same tick and with a
    // higher id than any of them, has its path.
    assert!(waiting(&mut runtime, &[rival]).is_empty());
    assert!(behind(&mut runtime, RIVAL) < MAX_EXPANSIONS as u32);

    // The same order every tick, as fast as a client may send them. No tick
    // has more than a tick's worth, and all of them together have what a
    // player may be behind by and what the ticks gave back.
    const TICKS: u32 = 150;
    let mut all = 0;
    for _ in 0..TICKS {
        let before = behind(&mut runtime, ME);
        send(&mut runtime, ME, &army, across);
        runtime.step();
        let after = behind(&mut runtime, ME);
        assert!(after <= WORK_AT_ONCE + LAST_SEARCH, "{after} cells behind");
        let searched = after.saturating_sub(before.saturating_sub(WORK_PER_TICK));
        assert!(
            searched <= WORK_IN_A_TICK + LAST_SEARCH,
            "{searched} cells searched in a tick"
        );
        all += searched;
    }
    assert!(
        all <= WORK_AT_ONCE + TICKS * WORK_PER_TICK + LAST_SEARCH,
        "{all} cells searched in {TICKS} ticks"
    );
    // Every soldier had its turn all the same, the longest wait first: not
    // the lowest ids over and over, which would leave the highest waiting
    // since the orders began.
    assert_eq!(fell_short(&mut runtime, &army), ARMY);
    let longest = longest_wait(&mut runtime, &army);
    assert!(
        longest <= 2 * ARMY as u64,
        "a soldier has waited {longest} ticks"
    );
    // And the other player's soldier is planned as ever.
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
fn units_whose_searches_keep_falling_short_do_not_hold_up_the_players_others() {
    // Soldiers who keep making for somewhere out of reach (an enemy behind
    // a wall does it without the player sending a thing) use up all the
    // searching they are given. An order to another unit is planned at
    // once, though its id is higher than theirs.
    let (mut runtime, mut army, _, across) = an_army_and_a_place_out_of_reach();
    let runner = army.pop().expect("an army");
    let from = place(&mut runtime, runner);
    for _ in 0..80 {
        send(&mut runtime, ME, &army, across);
        runtime.step();
    }
    assert!(!waiting(&mut runtime, &army).is_empty(), "the army waits");
    assert!(behind(&mut runtime, ME) >= WORK_FOR_UNREACHED - WORK_PER_TICK);

    let to = runtime
        .map()
        .nearest_land(from.0 + 6.0, from.1 + 6.0, 8)
        .expect("land on the same island");
    let tick = runtime.current_tick() + 1;
    runtime.enqueue_commands(vec![
        order(tick, 0, &army, across),
        order(tick, 1, &[runner], to),
    ]);
    runtime.step();
    assert!(waiting(&mut runtime, &[runner]).is_empty());
    for _ in 0..10 {
        send(&mut runtime, ME, &army, across);
        runtime.step();
    }
    assert_ne!(place(&mut runtime, runner), from, "the runner set off");
    assert_eq!(fell_short(&mut runtime, &[runner]), 0);
}

#[test]
fn a_unit_told_to_stop_while_it_waits_no_longer_waits() {
    let (mut runtime, army, _, across) = an_army_and_a_place_out_of_reach();
    send(&mut runtime, ME, &army, across);
    runtime.step();
    let last = *army.last().expect("an army");
    assert!(waiting(&mut runtime, &army).contains(&last));
    let stood = place(&mut runtime, last);

    let tick = runtime.current_tick() + 1;
    runtime.enqueue_commands(vec![StampedCommand::new(
        tick,
        ME,
        0,
        GameCommand::Stop {
            entities: vec![last],
        },
    )]);
    for _ in 0..3 {
        runtime.step();
    }
    assert!(!waiting(&mut runtime, &army).contains(&last));
    // And it has no path to come: with the rest of the army planned, it is
    // still where it stood, going nowhere.
    for _ in 0..(2 * ARMY) {
        runtime.step();
    }
    assert!(waiting(&mut runtime, &army).is_empty());
    // (The soldiers setting off beside it may nudge it aside.)
    let at = place(&mut runtime, last);
    let moved = ((at.0 - stood.0).powi(2) + (at.1 - stood.1).powi(2)).sqrt();
    assert!(moved < 2.0, "it went {moved} tiles");
    let world = runtime.world_mut();
    let mut moving = world.query_filtered::<&SimEntity, With<MoveTarget>>();
    assert!(moving.iter(world).all(|unit| unit.id != last));
}

#[test]
fn an_army_sent_where_it_can_walk_is_planned_at_once() {
    // What a player's own orders ask for is well short of the limit: the
    // whole army has its paths on the tick of the order.
    let (mut runtime, army, _, _) = an_army_and_a_place_out_of_reach();
    let from = place(&mut runtime, army[0]);
    let to = runtime
        .map()
        .nearest_land(from.0 + 14.0, from.1, 8)
        .expect("land on the same island");
    send(&mut runtime, ME, &army, to);
    runtime.step();
    assert!(waiting(&mut runtime, &army).is_empty());
    assert_eq!(fell_short(&mut runtime, &army), 0);
    assert!(behind(&mut runtime, ME) < WORK_AT_ONCE / 4);
}

#[test]
fn an_army_ordered_across_the_sea_with_a_dockyard_does_not_fill_a_tick() {
    // Two hundred soldiers, able to cross, each need a real path over the
    // water. A tick plans only as many as [`WORK_IN_A_TICK`] allows; the
    // rest wait. A soldier whose owner has no dockyard is still planned
    // by the shore shortcut, in the same tick.
    const MANY: usize = 200;
    let setup = SkirmishSetup {
        map: MapKind::Islands,
        extra_humans: 1,
        ..SkirmishSetup::default()
    };
    let (mut runtime, bases) = SimRuntime::start_match(TICK_RATE, 31, &setup);
    let (mine, theirs) = (bases[0].start, bases[1].start);
    let dock = runtime
        .building_def(shared::BuildingType::Dockyard)
        .expect("a dockyard")
        .clone();
    let yard = runtime
        .map()
        .nearest_land(mine.0 + 2.0, mine.1, 8)
        .expect("land for the dockyard");
    super::spawn_finished(&mut runtime, &dock, ME, yard);
    let army: Vec<EntityId> = (0..MANY)
        .map(|index| {
            let (dx, dz) = ((index % 14) as f32, (index / 14) as f32);
            let at = runtime
                .map()
                .nearest_land(mine.0 + 4.0 + dx, mine.1 + 4.0 + dz, 12)
                .expect("land by the town center");
            spawn_unit_at(&mut runtime, UnitType::Infantry, ME, at)
        })
        .collect();
    let rival_at = runtime
        .map()
        .nearest_land(theirs.0 + 4.0, theirs.1, 8)
        .expect("land by the other town center");
    let rival = spawn_unit_at(&mut runtime, UnitType::Infantry, RIVAL, rival_at);

    send(&mut runtime, ME, &army, theirs);
    send(&mut runtime, RIVAL, &[rival], mine);
    runtime.step();
    assert!(
        !waiting(&mut runtime, &army).is_empty(),
        "every sea path was searched in one tick"
    );
    assert!(behind(&mut runtime, ME) <= WORK_IN_A_TICK + LAST_SEARCH);
    assert!(waiting(&mut runtime, &[rival]).is_empty());
    assert_eq!(fell_short(&mut runtime, &[rival]), 0);
}

#[test]
fn an_army_ordered_to_another_island_sets_off_at_once_and_stops_at_the_water() {
    // The map says no walk gets there, so nothing is searched for but the
    // way to the shore: every soldier is planned within three ticks, for a
    // small part of what the player gets, and none is marked as having
    // fallen short.
    let (mut runtime, army, across) = an_army_and_another_island();
    let began: Vec<(f32, f32)> = army.iter().map(|&unit| place(&mut runtime, unit)).collect();
    send(&mut runtime, ME, &army, across);
    let mut cost = 0;
    for _ in 0..3 {
        let before = behind(&mut runtime, ME).saturating_sub(WORK_PER_TICK);
        runtime.step();
        cost += behind(&mut runtime, ME).saturating_sub(before);
        for (&unit, &from) in army.iter().zip(&began) {
            assert_ne!(place(&mut runtime, unit), from, "{unit:?} stood");
        }
    }
    assert!(waiting(&mut runtime, &army).is_empty());
    assert_eq!(fell_short(&mut runtime, &army), 0);
    assert!(cost < WORK_AT_ONCE / 3, "{cost} cells searched");

    // They all go the same way: to the water on the way there, and stop.
    let mut ticks = 0;
    while army.iter().any(|&unit| under_way(&mut runtime, unit)) {
        runtime.step();
        ticks += 1;
        assert!(ticks < 4_000, "some of the army never stopped");
    }
    assert!(waiting(&mut runtime, &army).is_empty());
    assert_eq!(fell_short(&mut runtime, &army), 0);
    for (&unit, &from) in army.iter().zip(&began) {
        let at = place(&mut runtime, unit);
        assert!(runtime.map().is_land(at.0, at.1), "{unit:?} is in the sea");
        assert_ne!(at, from, "{unit:?} never set off");
        let ahead = water_ahead(&runtime, at, across, 6.0);
        assert!(
            ahead.is_some(),
            "{unit:?} stopped at {at:?}, short of the water"
        );
    }
}

#[test]
fn a_scout_rounds_a_shore_corner_without_stepping_into_water() {
    // The path runs along x = -130.5. From just left of that line the
    // first diagonal step used to hit water and cancel the entire order.
    let mut runtime = SimRuntime::init_with_map(TICK_RATE, 12345, MapKind::Islands);
    runtime.bootstrap_skirmish();
    let from = (-130.52422, -106.53658);
    let to = (-141., -95.);
    assert!(runtime.map().is_land(from.0, from.1));
    assert!(!runtime.map().is_land(from.0, -106.33));
    let scout = spawn_unit_at(&mut runtime, UnitType::Scout, ME, from);
    send(&mut runtime, ME, &[scout], to);
    let mut last = from;
    let stride = runtime.unit_def(UnitType::Scout).unwrap().speed / TICK_RATE as f32;
    for _ in 0..160 {
        runtime.step();
        let (x, z) = place(&mut runtime, scout);
        assert!(runtime.map().is_land(x, z));
        assert!(shared::distance(last.0, last.1, x, z) <= stride + 0.0001);
        last = (x, z);
    }
    assert!(
        shared::distance(last.0, last.1, to.0, to.1) < 0.1,
        "{last:?}"
    );
}

#[test]
fn a_soldier_ordered_to_another_island_walks_to_the_water_on_the_way_there() {
    let (mut runtime, army, across) = an_army_and_another_island();
    // Start in a file with a clear line past the capital's foothill.
    let runner = army[6];
    let from = place(&mut runtime, runner);
    send(&mut runtime, ME, &[runner], across);
    runtime.step();
    let cost = behind(&mut runtime, ME);
    assert!(cost < MAX_EXPANSIONS as u32 / 2, "{cost} cells searched");
    let mut ticks = 0;
    while under_way(&mut runtime, runner) {
        runtime.step();
        ticks += 1;
        assert!(ticks < 4_000, "the soldier never stopped");
    }
    // It stands at the water's edge, on the straight line from where it
    // was to where it was sent.
    let at = place(&mut runtime, runner);
    assert!(runtime.map().is_land(at.0, at.1));
    let ahead = water_ahead(&runtime, at, across, 6.0);
    assert!(
        ahead.is_some_and(|ahead| ahead <= 1.0),
        "{ahead:?} tiles from the water"
    );
    let (gone, whole) = (
        (at.0 - from.0, at.1 - from.1),
        (across.0 - from.0, across.1 - from.1),
    );
    let length = (whole.0 * whole.0 + whole.1 * whole.1).sqrt();
    let off = (gone.0 * whole.1 - gone.1 * whole.0).abs() / length;
    assert!(off < 1.0, "{off} tiles off the line, at {at:?}");
    let along = (gone.0 * whole.0 + gone.1 * whole.1) / length;
    assert!(along > 5.0, "it went {along} tiles towards the island");
    assert_eq!(fell_short(&mut runtime, &[runner]), 0);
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

    // Left alone, every scout is planned for in turn and sets off.
    for _ in 0..400 {
        runtime.step();
    }
    for (&scout, &from) in scouts.iter().zip(&began) {
        assert_ne!(place(&mut runtime, scout), from, "{scout:?} never set off");
    }
}

#[test]
fn soldiers_at_a_wall_they_cannot_pass_do_not_keep_the_players_other_units_waiting() {
    // Nobody sends these searches: soldiers standing by an enemy behind a
    // wall keep making for it by themselves, and each search goes the whole
    // way. All of it is their own player's searching. A unit that player
    // then orders somewhere it can walk to is planned for at once.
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
    let mut waited = 0;
    let mut set_off = None;
    for tick in 1..=200 {
        runtime.step();
        if !waiting(&mut runtime, &[runner]).is_empty() {
            waited += 1;
        }
        if set_off.is_none() && place(&mut runtime, runner) != far {
            set_off = Some(tick);
        }
    }
    assert_eq!(waited, 0, "the runner waited {waited} ticks");
    assert!(
        set_off.is_some_and(|tick| tick <= 3),
        "the runner set off after {set_off:?} ticks"
    );
}

#[test]
fn a_unit_that_waits_for_its_path_sets_off_straight_and_goes_round_once_it_has_it() {
    // A soldier sent to the far side of a wall while its player has no
    // searching left. It does not stand where it is: it walks up to the
    // wall, is held there with its order kept, and goes round when its
    // turn comes.
    use super::combat::{no_mans_land, two_player_match};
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
    spend_for(&mut runtime, ME, 120);
    send(&mut runtime, ME, &[runner], to);
    runtime.step();
    assert_eq!(waiting(&mut runtime, &[runner]), [runner]);
    for _ in 0..3 {
        runtime.step();
    }
    assert!(place(&mut runtime, runner).0 > from.0, "it has not set off");

    for _ in 0..96 {
        runtime.step();
    }
    // Still waiting, at the wall, on the straight line, with its order.
    assert_eq!(waiting(&mut runtime, &[runner]), [runner]);
    assert!(under_way(&mut runtime, runner));
    let at = place(&mut runtime, runner);
    assert!(at.0 < centre.0, "it got past the wall, to {at:?}");
    assert!(
        centre.0 - at.0 < 2.0,
        "it stopped short of the wall, at {at:?}"
    );
    assert!(
        (at.1 - centre.1).abs() < 0.6,
        "it left the straight line: {at:?}"
    );

    for _ in 0..600 {
        runtime.step();
    }
    assert!(waiting(&mut runtime, &[runner]).is_empty());
    let at = place(&mut runtime, runner);
    let short = ((at.0 - to.0).powi(2) + (at.1 - to.1).powi(2)).sqrt();
    assert!(short < 0.5, "it got to {at:?}");
}

/// A match on open ground and one soldier of mine, sent to the far side of
/// a wall and under way round it. Also the middle of the wall, and where the
/// soldier was sent.
fn a_soldier_on_its_way_round_a_wall() -> (SimRuntime, EntityId, (f32, f32), (f32, f32)) {
    use super::combat::{no_mans_land, two_player_match};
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
    let to = (centre.0 + 9.0, centre.1);
    let soldier = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, from);
    send(&mut runtime, ME, &[soldier], to);
    runtime.step();
    assert!(waiting(&mut runtime, &[soldier]).is_empty());
    (runtime, soldier, centre, to)
}

#[test]
fn a_soldier_ordered_on_over_and_over_walks_on() {
    // A new order on every tick, to one of two places close to where it is
    // going, while its player has no searching left: it is never planned
    // again. It goes on round the wall by the path it has. Heading straight
    // for each new place, it would come to stand at the wall.
    let (mut runtime, soldier, centre, to) = a_soldier_on_its_way_round_a_wall();
    for _ in 0..13 {
        // Half a second, and it has come most of the way it can in that.
        let from = place(&mut runtime, soldier);
        for tick in 0..10 {
            spend_for(&mut runtime, ME, 100);
            let aside = if tick % 2 == 0 { 1.5 } else { -1.5 };
            send(&mut runtime, ME, &[soldier], (to.0, to.1 + aside));
            runtime.step();
            assert_eq!(waiting(&mut runtime, &[soldier]), [soldier]);
        }
        let at = place(&mut runtime, soldier);
        let walked = shared::distance(at.0, at.1, from.0, from.1);
        assert!(walked > 0.8, "it came {walked} tiles, to {at:?}");
    }
    let at = place(&mut runtime, soldier);
    assert!(at.0 > centre.0 + 4.0, "it only got to {at:?}");
}

#[test]
fn a_soldier_sent_somewhere_else_while_it_waits_turns_at_once() {
    // The path it has goes the wrong way, so it doesn't follow it: not when
    // the order comes, and not when it waits already, on its way to a place
    // that path would still do for.
    for waits_already in [false, true] {
        let (mut runtime, soldier, centre, to) = a_soldier_on_its_way_round_a_wall();
        for _ in 0..30 {
            runtime.step();
        }
        spend_for(&mut runtime, ME, 200);
        if waits_already {
            send(&mut runtime, ME, &[soldier], (to.0, to.1 + 1.0));
            runtime.step();
            assert_eq!(waiting(&mut runtime, &[soldier]), [soldier]);
            assert_eq!(on_a_path(&mut runtime, &[soldier]), [soldier]);
        }
        let back = (centre.0 - 12.0, centre.1);
        let left = |runtime: &mut SimRuntime| {
            let at = place(runtime, soldier);
            shared::distance(at.0, at.1, back.0, back.1)
        };
        let far = left(&mut runtime);
        send(&mut runtime, ME, &[soldier], back);
        for _ in 0..20 {
            runtime.step();
        }
        assert_eq!(waiting(&mut runtime, &[soldier]), [soldier]);
        // A second's walk, all of it the right way.
        let nearer = far - left(&mut runtime);
        assert!(nearer > 2.5, "it came only {nearer} tiles nearer");
    }
}

#[test]
fn a_soldier_whose_path_ran_into_something_does_not_keep_it_while_it_waits() {
    // A wall goes up across its way while its player has no searching left.
    // The path it has only leads into that wall.
    let (mut runtime, soldier, _, _) = a_soldier_on_its_way_round_a_wall();
    for _ in 0..10 {
        runtime.step();
    }
    let ahead = {
        let world = runtime.world_mut();
        let mut paths = world.query::<(&SimEntity, &Path)>();
        let (_, path) = paths
            .iter(world)
            .find(|(unit, _)| unit.id == soldier)
            .expect("a path");
        path.waypoints[0]
    };
    let wall = runtime
        .building_def(shared::BuildingType::Wall)
        .expect("walls")
        .clone();
    super::spawn_finished(
        &mut runtime,
        &wall,
        RIVAL,
        (ahead.0.round(), ahead.1.round()),
    );
    spend_for(&mut runtime, ME, 200);
    for _ in 0..60 {
        runtime.step();
    }
    assert_eq!(waiting(&mut runtime, &[soldier]), [soldier]);
    assert!(on_a_path(&mut runtime, &[soldier]).is_empty());
}

#[test]
fn a_unit_that_waits_at_the_water_keeps_its_order_until_its_turn() {
    // A soldier standing at the shore, sent across the water while its
    // player has no searching left. The water holds it where it is, and it
    // is still planned for when its turn comes: only then has it done all
    // the order can do, and stops.
    let (mut runtime, army, across) = an_army_and_another_island();
    let runner = army[0];
    send(&mut runtime, ME, &[runner], across);
    let mut ticks = 0;
    while ticks == 0 || under_way(&mut runtime, runner) {
        runtime.step();
        ticks += 1;
        assert!(ticks < 4_000, "the soldier never stopped");
    }
    let shore = place(&mut runtime, runner);
    assert!(water_ahead(&runtime, shore, across, 6.0).is_some_and(|ahead| ahead <= 1.0));

    spend_for(&mut runtime, ME, 40);
    send(&mut runtime, ME, &[runner], across);
    for _ in 0..20 {
        runtime.step();
    }
    assert_eq!(waiting(&mut runtime, &[runner]), [runner]);
    assert!(under_way(&mut runtime, runner), "it lost its order");
    let at = place(&mut runtime, runner);
    assert!(runtime.map().is_land(at.0, at.1));

    for _ in 0..200 {
        runtime.step();
    }
    assert!(waiting(&mut runtime, &[runner]).is_empty());
    assert!(!under_way(&mut runtime, runner));
    let at = place(&mut runtime, runner);
    assert!(runtime.map().is_land(at.0, at.1));
    assert!(water_ahead(&runtime, at, across, 6.0).is_some_and(|ahead| ahead <= 1.0));
}

/// A match on `map` against one opponent who never attacks, with `count` of
/// my units by my town center: also somewhere a little short of the
/// opponent's, on the same land and with water across the way.
fn an_army_and_the_far_side(
    map: MapKind,
    seed: u64,
    kind: UnitType,
    count: usize,
) -> (SimRuntime, Vec<EntityId>, (f32, f32)) {
    // These recorded routes put water between two armies at specific seeds.
    let setup = SkirmishSetup {
        map,
        geography: shared::Geography::Original,
        ..SkirmishSetup::against_ai(1, AiDifficulty::Peaceful)
    };
    let (mut runtime, bases) = SimRuntime::start_match(TICK_RATE, seed, &setup);
    let (mine, theirs) = (bases[0].start, bases[1].start);
    let far = shared::distance(mine.0, mine.1, theirs.0, theirs.1);
    let along = 1.0 - 34.0 / far;
    let to = (
        mine.0 + (theirs.0 - mine.0) * along,
        mine.1 + (theirs.1 - mine.1) * along,
    );
    let to = runtime.map().nearest_land(to.0, to.1, 12).expect("land");
    let land = runtime.map().land_regions();
    assert_eq!(land.at(to.0, to.1), land.at(mine.0, mine.1), "one land");
    assert!(water_ahead(&runtime, mine, to, far).is_some(), "dry");
    let rows = (count as f32).sqrt().ceil() as usize;
    let army = (0..count)
        .map(|index| {
            let (dx, dz) = ((index % rows) as f32, (index / rows) as f32);
            let at = (mine.0 + 5.0 + 0.8 * dx, mine.1 + 5.0 + 0.8 * dz);
            let at = runtime.map().nearest_land(at.0, at.1, 8).expect("land");
            spawn_unit_at(&mut runtime, kind, ME, at)
        })
        .collect();
    (runtime, army, to)
}

/// One attack-move takes a troop of riders from one side of `map` to the
/// other, every one of them, with water across the straight line.
fn one_order_takes_a_troop_round_the_water(map: MapKind, seed: u64) {
    let (mut runtime, troop, to) = an_army_and_the_far_side(map, seed, UnitType::Cavalry, 6);
    let tick = runtime.current_tick() + 1;
    runtime.enqueue_commands(vec![StampedCommand::new(
        tick,
        ME,
        0,
        GameCommand::AttackMove {
            entities: troop.clone(),
            target_x: to.0,
            target_z: to.1,
        },
    )]);
    runtime.step();
    assert_eq!(fell_short(&mut runtime, &troop), 0, "no path all the way");
    while troop.iter().any(|&unit| under_way(&mut runtime, unit)) {
        runtime.step();
        assert!(runtime.current_tick() < 3_000, "still on their way");
    }
    for &unit in &troop {
        let at = place(&mut runtime, unit);
        let short = shared::distance(at.0, at.1, to.0, to.1);
        assert!(short < 3.0, "{unit:?} stopped at {at:?}, {short} tiles off");
    }
}

#[test]
fn one_order_takes_a_troop_round_the_river() {
    one_order_takes_a_troop_round_the_water(MapKind::Riverlands, 6);
}

#[test]
fn one_order_takes_a_troop_round_the_inland_sea() {
    one_order_takes_a_troop_round_the_water(MapKind::InlandSea, 39);
}

#[test]
fn one_order_takes_a_troop_round_the_bays() {
    one_order_takes_a_troop_round_the_water(MapKind::TwinBays, 42);
}

/// Whether nothing but `domain`'s own ground lies straight between two
/// places.
fn clear_between(map: &GameMap, domain: Domain, a: (f32, f32), b: (f32, f32)) -> bool {
    let looks = (2.0 * shared::distance(a.0, a.1, b.0, b.1)).ceil() as i32;
    (0..=looks).all(|look| {
        let t = look as f32 / looks as f32;
        domain.allows(map, a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
    })
}

/// Every tile a walk (or a voyage) from `home` gets to, in no order that
/// matters.
fn tiles_from(map: &GameMap, domain: Domain, home: (f32, f32)) -> Vec<(i32, i32)> {
    let half = map.half();
    let side = (2 * half + 1) as usize;
    let mut seen = vec![false; side * side];
    let mut tiles = vec![(home.0 as i32, home.1 as i32)];
    let mut next = 0;
    while let Some(&(x, z)) = tiles.get(next) {
        next += 1;
        for (x, z) in [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)] {
            if domain.allows(map, x as f32, z as f32) {
                let seen = &mut seen[(z + half) as usize * side + (x + half) as usize];
                if !std::mem::replace(seen, true) {
                    tiles.push((x, z));
                }
            }
        }
    }
    tiles
}

#[test]
fn soldiers_and_ships_are_planned_all_the_way_round_whatever_lies_between() {
    // From a capital, and from the sea, to places all over the same land or
    // the same water, and back, with the other lying between.
    let (obstacles, roads) = (Obstacles::default(), Roads::default());
    for (kind, seed) in [
        (MapKind::Riverlands, 9_231),
        (MapKind::InlandSea, 9_385),
        (MapKind::TwinBays, 9_539),
    ] {
        let map = GameMap::generate(kind, seed, 256);
        for domain in [Domain::Land, Domain::Sea] {
            let walker = Walker::default().on(domain);
            let home = match (domain, kind) {
                (Domain::Land, _) => map.starts()[0],
                (_, MapKind::InlandSea) => (0.0, 0.0),
                _ => (-250.0, -250.0),
            };
            let home = map.nearest_for(domain, home.0, home.1, 60).expect("home");
            let mut places: Vec<(f32, f32)> = tiles_from(&map, domain, home)
                .into_iter()
                .map(|(x, z)| (x as f32, z as f32))
                .filter(|&(x, z)| {
                    shared::distance(home.0, home.1, x, z) > 80.0
                        && !clear_between(&map, domain, home, (x, z))
                })
                .collect();
            places.sort_by(|a, b| a.partial_cmp(b).expect("numbers"));
            assert!(places.len() > 500, "{kind:?} {domain:?}: {}", places.len());
            for to in places.iter().step_by(places.len() / 5) {
                for (from, to) in [(home, *to), (*to, home)] {
                    let (from, to) = (cell_of(from.0, from.1), cell_of(to.0, to.1));
                    let way = find_path(&map, &obstacles, &roads, &walker, from, to);
                    assert_eq!(
                        way.as_ref().and_then(|cells| cells.last()),
                        Some(&to),
                        "{kind:?}, by {domain:?} from {from:?}"
                    );
                }
            }
        }
    }
}

/// Put `unit` at `at`, on its way to `to` with nothing but that ahead of it,
/// as another unit's push can leave it: off the line its path was planned
/// along. The path it would plan from there is not asked for.
fn left_at(runtime: &mut SimRuntime, unit: EntityId, at: (f32, f32), to: (f32, f32)) {
    let entity = runtime.sim_world_mut().get_bevy_entity(unit).expect("it");
    let world = runtime.world_mut();
    world.entity_mut(entity).insert(MoveTarget::new(to.0, to.1));
    runtime.step();
    let mut unit = runtime.world_mut().entity_mut(entity);
    *unit.get_mut::<SimPosition>().expect("a place") = SimPosition::new(at.0, at.1);
    unit.get_mut::<Path>().expect("a path").waypoints = vec![to];
}

/// The first tile of my island that `fits`, given whether each tile near it
/// is land.
fn shore_where(
    runtime: &SimRuntime,
    fits: impl Fn((f32, f32), &dyn Fn(i32, i32) -> bool) -> bool,
) -> (f32, f32) {
    let map = runtime.map();
    let land = map.land_regions();
    let mine = land.at(map.starts()[0].0, map.starts()[0].1);
    let half = map.half();
    (-half..half)
        .flat_map(|z| (-half..half).map(move |x| (x as f32, z as f32)))
        .filter(|&(x, z)| land.at(x, z) == mine)
        .find(|&(x, z)| fits((x, z), &|dx, dz| map.is_land(x + dx as f32, z + dz as f32)))
        .expect("such a shore")
}

#[test]
fn a_soldier_pushed_off_its_line_goes_along_the_shore_and_on() {
    // Water on its right, and its waypoint past the corner of it: a straight
    // step ends in the water. It used to forget its order there.
    let (mut runtime, army, _) = an_army_and_another_island();
    let (x, z) = shore_where(&runtime, |_, land| {
        !land(1, 0) && (1..=2).all(|dz| (-1..=2).all(|dx| land(dx, dz)))
    });
    let (at, to) = ((x + 0.45, z), (x + 2.0, z + 2.0));
    assert!(!clear_between(runtime.map(), Domain::Land, at, to));
    let soldier = army[0];
    left_at(&mut runtime, soldier, at, to);
    for _ in 0..60 {
        runtime.step();
        let (x, z) = place(&mut runtime, soldier);
        assert!(runtime.map().is_land(x, z));
    }
    let at = place(&mut runtime, soldier);
    let short = shared::distance(at.0, at.1, to.0, to.1);
    assert!(short < 0.2, "it stopped at {at:?}, {short} tiles off");
}

#[test]
fn a_soldier_pushed_into_a_corner_of_the_shore_finds_its_way_out() {
    // In a notch of the coast, with water ahead of it and beside it: there
    // is no step it can take towards its waypoint, only a new way round.
    let (mut runtime, army, _) = an_army_and_another_island();
    let (obstacles, roads) = (Obstacles::default(), Roads::default());
    let map = runtime.map().clone();
    let way = |(x, z): (f32, f32)| {
        let (from, to) = (cell_of(x, z), cell_of(x + 2.0, z - 4.0));
        find_path(&map, &obstacles, &roads, &Walker::default(), from, to)
            .filter(|cells| cells.last() == Some(&to))
    };
    let (x, z) = shore_where(&runtime, |at, land| {
        !land(1, 0) && !land(0, -1) && land(2, -4) && way(at).is_some_and(|cells| cells.len() < 20)
    });
    let (at, to) = ((x + 0.45, z - 0.45), (x + 2.0, z - 4.0));
    let soldier = army[0];
    left_at(&mut runtime, soldier, at, to);
    for _ in 0..120 {
        runtime.step();
        let (x, z) = place(&mut runtime, soldier);
        assert!(runtime.map().is_land(x, z));
    }
    let at = place(&mut runtime, soldier);
    let short = shared::distance(at.0, at.1, to.0, to.1);
    assert!(short < 0.2, "it stopped at {at:?}, {short} tiles off");
}

#[test]
fn soldiers_sent_to_a_walled_place_over_the_river_stop_at_its_walls() {
    // Nobody can get in, but the place is on their own land. So they walk
    // all the way round to its walls, which are what is in their way, and
    // not down to the river across from it.
    let (mut runtime, army, to) =
        an_army_and_the_far_side(MapKind::Riverlands, 6, UnitType::Cavalry, 2);
    let wall = runtime
        .building_def(shared::BuildingType::Wall)
        .expect("walls")
        .clone();
    let middle = (to.0.round(), to.1.round());
    for step in -4..=4 {
        let step = step as f32;
        for at in [
            (middle.0 + step, middle.1 - 4.0),
            (middle.0 + step, middle.1 + 4.0),
            (middle.0 - 4.0, middle.1 + step),
            (middle.0 + 4.0, middle.1 + step),
        ] {
            super::spawn_finished(&mut runtime, &wall, ME, at);
        }
    }
    send(&mut runtime, ME, &army, middle);
    runtime.step();
    // The search knows there is no way in long before it has spent all it
    // may.
    assert_eq!(fell_short(&mut runtime, &army), army.len());
    let cost = behind(&mut runtime, ME) as usize / army.len();
    assert!(cost < MAX_EXPANSIONS / 2, "{cost} cells a soldier");
    while army.iter().any(|&unit| under_way(&mut runtime, unit)) {
        runtime.step();
        assert!(runtime.current_tick() < 3_000, "still on their way");
    }
    for &unit in &army {
        let at = place(&mut runtime, unit);
        let off = (at.0 - middle.0).abs().max((at.1 - middle.1).abs());
        assert!(off < 6.5, "{unit:?} stopped at {at:?}, {off} tiles off");
    }
}

#[test]
fn an_army_sent_round_the_river_is_planned_in_a_few_ticks() {
    // Two hundred soldiers at once. They share what the way round costs to
    // find out, no tick has more than its share of searching, and none of
    // them is left waiting. Those whose turn comes last are on their way
    // from the first tick like the rest.
    let (mut runtime, army, to) =
        an_army_and_the_far_side(MapKind::Riverlands, 6, UnitType::Infantry, 200);
    let began: Vec<(f32, f32)> = army.iter().map(|&unit| place(&mut runtime, unit)).collect();
    send(&mut runtime, ME, &army, to);
    let mut ticks = 0;
    while ticks == 0 || !waiting(&mut runtime, &army).is_empty() {
        let before = behind(&mut runtime, ME).saturating_sub(WORK_PER_TICK);
        runtime.step();
        ticks += 1;
        let searched = behind(&mut runtime, ME).saturating_sub(before);
        // In cells, not in [`WORK_IN_A_TICK`]: this is the time a tick takes.
        assert!(searched <= 60_000, "{searched} cells");
        assert!(ticks <= 5, "some of them still wait");
        for (&unit, &from) in army.iter().zip(&began).filter(|_| ticks == 1) {
            assert_ne!(place(&mut runtime, unit), from, "{unit:?} stood");
        }
    }
    assert_eq!(fell_short(&mut runtime, &army), 0);
    assert!(behind(&mut runtime, ME) < WORK_AT_ONCE);
}

#[test]
fn a_march_round_the_river_goes_on_the_same_in_a_restored_match() {
    // Saved while part of the army still waits for its path, and carried on
    // by a thread that has never planned one: nothing a match learned of the
    // ways round the water in earlier ticks may show in the paths it finds.
    const TICKS: usize = 60;
    let (mut runtime, army, to) =
        an_army_and_the_far_side(MapKind::Riverlands, 6, UnitType::Infantry, 200);
    // Somewhere else round the river first, near enough to share a flood
    // with the order that follows. The last of the army: they wait longest,
    // on the paths this order gave them.
    let last = &army[180..];
    send(&mut runtime, ME, last, (to.0 + 3.0, to.1 + 3.0));
    runtime.step();
    send(&mut runtime, ME, &army, to);
    runtime.step();
    assert_eq!(waiting(&mut runtime, last), last, "they are planned");
    assert_eq!(on_a_path(&mut runtime, last), last);
    let saved = runtime.save().expect("a match that was set up");
    let hashes = |runtime: &mut SimRuntime| -> Vec<u64> {
        (0..TICKS)
            .map(|_| {
                runtime.step();
                runtime.get_snapshot().expect("a snapshot").compute_hash()
            })
            .collect()
    };
    let restored = std::thread::scope(|scope| {
        let carried_on = || hashes(&mut SimRuntime::restore(&saved).expect("restores"));
        scope.spawn(carried_on).join().expect("runs")
    });
    assert_eq!(hashes(&mut runtime), restored);
}
