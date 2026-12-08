//! Stances (how far a soldier goes after an enemy it took on by itself) and
//! patrols.

use super::combat::{at, entity, hp, no_mans_land, order, two_player_match, until, RIVAL};
use super::economy::{snapshot, step, ME};
use super::spawn_unit_at;
use crate::systems::{LEASH, PATROL_MIN};
use crate::*;
use shared::*;

fn stance_of(runtime: &SimRuntime, id: EntityId) -> Option<Stance> {
    entity(runtime, id)
        .and_then(|e| e.standing)
        .map(|s| s.stance)
}

fn patrol_of(runtime: &SimRuntime, id: EntityId) -> Option<[[f32; 2]; 2]> {
    entity(runtime, id)
        .and_then(|e| e.standing)
        .and_then(|s| s.patrol)
}

fn apart(a: (f32, f32), b: (f32, f32)) -> f32 {
    shared::distance(a.0, a.1, b.0, b.1)
}

fn set_stance(runtime: &mut SimRuntime, player: PlayerId, unit: EntityId, stance: Stance) {
    order(
        runtime,
        player,
        GameCommand::SetStance {
            entities: vec![unit],
            stance,
        },
    );
}

fn walk(runtime: &mut SimRuntime, player: PlayerId, unit: EntityId, to: (f32, f32)) {
    order(
        runtime,
        player,
        GameCommand::Move {
            entities: vec![unit],
            target_x: to.0,
            target_z: to.1,
            facing: None,
        },
    );
}

fn patrol(runtime: &mut SimRuntime, unit: EntityId, to: (f32, f32)) {
    order(
        runtime,
        ME,
        GameCommand::Patrol {
            entities: vec![unit],
            target_x: to.0,
            target_z: to.1,
        },
    );
}

/// A soldier of player 1's standing at its post in open land with `stance`,
/// and a rival citizen four tiles off that walks away from it, as fast as
/// the soldier and so never out of its sight, to a place twenty-eight tiles
/// from the post. How far the soldier got from its post in forty seconds,
/// and how far from it it was at the end.
fn chase(stance: Stance) -> (f32, f32) {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Capital);
    let post = no_mans_land(&runtime, &bases[0], 0.0);
    let mine = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, post);
    let ahead = no_mans_land(&runtime, &bases[0], 4.0);
    let runner = spawn_unit_at(&mut runtime, UnitType::Citizen, RIVAL, ahead);
    set_stance(&mut runtime, ME, mine, stance);
    assert_eq!(stance_of(&runtime, mine), Some(stance));
    let far = no_mans_land(&runtime, &bases[0], 28.0);
    walk(&mut runtime, RIVAL, runner, far);
    let mut furthest = 0.0_f32;
    for _ in 0..20 * 40 {
        step(&mut runtime, 1);
        furthest = furthest.max(apart(at(&runtime, mine), post));
    }
    (furthest, apart(at(&runtime, mine), post))
}

#[test]
fn a_defensive_soldier_gives_up_the_chase_at_the_leash_and_goes_back() {
    let (furthest, ended) = chase(Stance::Defensive);
    // It went after the citizen, turned back once the chase had drawn it
    // the leash from its post, though the citizen was still in sight, and
    // stands at its post again.
    assert!(
        furthest > LEASH - 0.5 && furthest < LEASH + 0.5,
        "{furthest} tiles from its post"
    );
    assert!(ended < 0.5, "it ended {ended} tiles from its post");
}

#[test]
fn an_aggressive_soldier_chases_as_far_as_it_takes_and_stays_there() {
    let (furthest, ended) = chase(Stance::Aggressive);
    assert!(furthest > 2.0 * LEASH, "{furthest} tiles from its post");
    assert!(ended > 2.0 * LEASH, "it ended {ended} tiles from its post");
}

#[test]
fn a_soldier_holding_its_ground_goes_after_nobody() {
    let (furthest, _) = chase(Stance::HoldGround);
    assert_eq!(furthest, 0.0);
}

#[test]
fn a_soldier_holding_its_ground_strikes_what_comes_within_its_reach() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Capital);
    let from = no_mans_land(&runtime, &bases[0], 0.0);
    let to = no_mans_land(&runtime, &bases[0], 30.0);
    // An archer two tiles to the side of the middle of the way a rival
    // citizen walks.
    let along = ((to.0 - from.0) / 30.0, (to.1 - from.1) / 30.0);
    let post = (
        from.0 + along.0 * 15.0 - along.1 * 2.0,
        from.1 + along.1 * 15.0 + along.0 * 2.0,
    );
    let archer = spawn_unit_at(&mut runtime, UnitType::Archer, ME, post);
    set_stance(&mut runtime, ME, archer, Stance::HoldGround);
    let walker = spawn_unit_at(&mut runtime, UnitType::Citizen, RIVAL, from);
    // Nine tiles off it is in the archer's sight, and left alone.
    let near = (from.0 + along.0 * 6.0, from.1 + along.1 * 6.0);
    walk(&mut runtime, RIVAL, walker, near);
    let whole = hp(&runtime, walker).unwrap();
    step(&mut runtime, 20 * 8);
    assert!(apart(at(&runtime, walker), post) < 9.5);
    assert_eq!(hp(&runtime, walker), Some(whole));
    assert_eq!(at(&runtime, archer), post);
    // Walking by within its reach it is shot at, and the archer stays put
    // when it has gone by.
    walk(&mut runtime, RIVAL, walker, to);
    step(&mut runtime, 20 * 12);
    assert!(hp(&runtime, walker).is_none_or(|left| left < whole));
    assert_eq!(at(&runtime, archer), post);
}

#[test]
fn a_stance_outlasts_orders_and_only_a_players_own_soldiers_take_one() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Capital);
    let post = no_mans_land(&runtime, &bases[0], 0.0);
    let mine = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, post);
    assert_eq!(stance_of(&runtime, mine), None, "before its first snapshot");
    step(&mut runtime, 1);
    assert_eq!(stance_of(&runtime, mine), Some(Stance::Defensive));

    set_stance(&mut runtime, ME, mine, Stance::Aggressive);
    let there = no_mans_land(&runtime, &bases[0], 3.0);
    walk(&mut runtime, ME, mine, there);
    assert_eq!(stance_of(&runtime, mine), Some(Stance::Aggressive));
    order(
        &mut runtime,
        ME,
        GameCommand::Stop {
            entities: vec![mine],
        },
    );
    assert_eq!(stance_of(&runtime, mine), Some(Stance::Aggressive));
    order(
        &mut runtime,
        ME,
        GameCommand::AttackMove {
            entities: vec![mine],
            target_x: post.0,
            target_z: post.1,
        },
    );
    patrol(&mut runtime, mine, there);
    assert_eq!(stance_of(&runtime, mine), Some(Stance::Aggressive));

    // Nobody else sets it.
    set_stance(&mut runtime, RIVAL, mine, Stance::HoldGround);
    assert_eq!(stance_of(&runtime, mine), Some(Stance::Aggressive));
    // And a citizen has none.
    let citizen = bases[0].citizens[0];
    set_stance(&mut runtime, ME, citizen, Stance::Aggressive);
    assert_eq!(stance_of(&runtime, citizen), None);
    order(
        &mut runtime,
        ME,
        GameCommand::Patrol {
            entities: vec![citizen],
            target_x: post.0,
            target_z: post.1,
        },
    );
    step(&mut runtime, 20);
    let before = at(&runtime, citizen);
    step(&mut runtime, 20);
    assert_eq!(at(&runtime, citizen), before, "a citizen doesn't patrol");
}

#[test]
fn a_patrol_walks_back_and_forth_fights_on_its_way_and_ends_with_another_order() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Capital);
    let a = no_mans_land(&runtime, &bases[0], 0.0);
    let b = no_mans_land(&runtime, &bases[0], 12.0);
    let rider = spawn_unit_at(&mut runtime, UnitType::Cavalry, ME, a);
    patrol(&mut runtime, rider, b);
    assert_eq!(
        patrol_of(&runtime, rider),
        Some([[a.0, a.1], [b.0, b.1]]),
        "from where it stood to where it was sent"
    );
    let near = |r: &SimRuntime, end: (f32, f32)| apart(at(r, rider), end) < 0.5;
    until(&mut runtime, 20 * 6, |r| near(r, b));
    until(&mut runtime, 20 * 6, |r| near(r, a));
    until(&mut runtime, 20 * 6, |r| near(r, b));

    // A rival scout by the way: it is taken on, and the patrol goes on
    // when it has fallen.
    let along = ((b.0 - a.0) / 12.0, (b.1 - a.1) / 12.0);
    let beside = (
        a.0 + along.0 * 6.0 - along.1 * 2.0,
        a.1 + along.1 * 6.0 + along.0 * 2.0,
    );
    let scout = spawn_unit_at(&mut runtime, UnitType::Scout, RIVAL, beside);
    until(&mut runtime, 20 * 60, |r| entity(r, scout).is_none());
    assert!(patrol_of(&runtime, rider).is_some());
    until(&mut runtime, 20 * 6, |r| near(r, a) || near(r, b));
    let other = if near(&runtime, a) { b } else { a };
    until(&mut runtime, 20 * 6, |r| near(r, other));

    // Any other order ends it.
    order(
        &mut runtime,
        ME,
        GameCommand::Stop {
            entities: vec![rider],
        },
    );
    assert_eq!(patrol_of(&runtime, rider), None);
    let stopped = at(&runtime, rider);
    step(&mut runtime, 20 * 3);
    assert_eq!(at(&runtime, rider), stopped);
}

#[test]
fn a_patrol_too_short_to_walk_is_not_begun() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Capital);
    let a = no_mans_land(&runtime, &bases[0], 0.0);
    let rider = spawn_unit_at(&mut runtime, UnitType::Cavalry, ME, a);
    patrol(&mut runtime, rider, (a.0 + PATROL_MIN * 0.5, a.1));
    assert_eq!(patrol_of(&runtime, rider), None);
    step(&mut runtime, 20);
    assert_eq!(at(&runtime, rider), a);
}

#[test]
fn a_defensive_patrol_drawn_too_far_goes_back_to_where_it_left_its_way() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Capital);
    let a = no_mans_land(&runtime, &bases[0], 0.0);
    let b = no_mans_land(&runtime, &bases[0], 6.0);
    let soldier = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, a);
    // A rival citizen past the far end, seen from part of the way there.
    let bait = no_mans_land(&runtime, &bases[0], 11.0);
    let runner = spawn_unit_at(&mut runtime, UnitType::Citizen, RIVAL, bait);
    patrol(&mut runtime, soldier, b);
    until(&mut runtime, 20 * 10, |r| {
        entity(r, soldier).and_then(|e| e.combat).map(|c| c.target) == Some(runner)
    });
    let left_at = apart(at(&runtime, soldier), a);
    assert!(left_at < 6.0, "it saw the citizen {left_at} tiles along");
    // The citizen runs, as fast as the soldier.
    let far = no_mans_land(&runtime, &bases[0], 30.0);
    walk(&mut runtime, RIVAL, runner, far);
    let mut furthest = 0.0_f32;
    let mut back_on_its_way = false;
    for _ in 0..20 * 30 {
        step(&mut runtime, 1);
        let from_a = apart(at(&runtime, soldier), a);
        furthest = furthest.max(from_a);
        // After the chase it passes the far end of its patrol and comes
        // back to the near one.
        back_on_its_way |= furthest > 10.0 && from_a < 0.5;
    }
    assert!(
        furthest > left_at + LEASH - 0.5 && furthest < left_at + LEASH + 0.5,
        "it left its way {left_at} tiles along and got {furthest} tiles from the start"
    );
    assert!(back_on_its_way, "it never came back to its patrol");
    assert!(patrol_of(&runtime, soldier).is_some());
    assert_eq!(
        hp(&runtime, runner),
        entity(&runtime, runner).unwrap().health.map(|h| h.1)
    );
}

/// A defensive soldier of player 1's on patrol, drawn off its way by a rival
/// citizen that runs from it, at the tick it gives the chase up at its
/// leash and turns back: the match, the soldier and the patrol's two ends.
fn a_patrol_turning_back() -> (SimRuntime, EntityId, [[f32; 2]; 2]) {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Capital);
    let a = no_mans_land(&runtime, &bases[0], 0.0);
    let b = no_mans_land(&runtime, &bases[0], 6.0);
    let soldier = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, a);
    let bait = no_mans_land(&runtime, &bases[0], 11.0);
    let runner = spawn_unit_at(&mut runtime, UnitType::Citizen, RIVAL, bait);
    patrol(&mut runtime, soldier, b);
    let ends = patrol_of(&runtime, soldier).expect("on patrol");
    until(&mut runtime, 20 * 10, |r| after(r, soldier) == Some(runner));
    let far = no_mans_land(&runtime, &bases[0], 30.0);
    walk(&mut runtime, RIVAL, runner, far);
    until(&mut runtime, 20 * 30, |r| after(r, soldier).is_none());
    assert!(apart(at(&runtime, soldier), a) > LEASH - 0.5);
    (runtime, soldier, ends)
}

/// Whom `unit` is after.
fn after(runtime: &SimRuntime, unit: EntityId) -> Option<EntityId> {
    entity(runtime, unit)
        .and_then(|e| e.combat)
        .map(|c| c.target)
}

#[test]
fn a_patrol_walking_back_made_aggressive_takes_on_whom_it_sees() {
    let (mut runtime, soldier, ends) = a_patrol_turning_back();
    // Walking back, it takes on nobody: not a rival three tiles off.
    let (x, z) = at(&runtime, soldier);
    let idler = spawn_unit_at(&mut runtime, UnitType::Citizen, RIVAL, (x + 3.0, z));
    step(&mut runtime, 5);
    assert_eq!(after(&runtime, soldier), None);
    // Aggressive, it has no place to go back to: it is after the rival at
    // once, and gets it.
    set_stance(&mut runtime, ME, soldier, Stance::Aggressive);
    until(&mut runtime, 20, |r| after(r, soldier) == Some(idler));
    until(&mut runtime, 20 * 60, |r| entity(r, idler).is_none());
    // Its patrol is the one it was given.
    assert_eq!(patrol_of(&runtime, soldier), Some(ends));
}

#[test]
fn a_patrol_walking_back_told_to_hold_its_ground_goes_on_with_its_patrol() {
    let (mut runtime, soldier, ends) = a_patrol_turning_back();
    set_stance(&mut runtime, ME, soldier, Stance::HoldGround);
    // On to the end it was heading for and back to the other: the place it
    // had left its way at is not taken for an end of the patrol.
    let [from, to] = ends.map(|[x, z]| (x, z));
    until(&mut runtime, 20 * 60, |r| apart(at(r, soldier), to) < 0.5);
    assert_eq!(patrol_of(&runtime, soldier), Some(ends));
    until(&mut runtime, 20 * 60, |r| apart(at(r, soldier), from) < 0.5);
    assert_eq!(patrol_of(&runtime, soldier), Some(ends));
}

#[test]
fn a_patrol_to_a_place_it_cant_reach_turns_round_where_it_had_to_stop() {
    // Each player on an island of their own: a soldier can't walk to the
    // other's.
    let setup = SkirmishSetup {
        map: MapKind::Islands,
        extra_humans: 1,
        ..SkirmishSetup::default()
    };
    let (mut runtime, bases) = SimRuntime::start_match(20, 4242, &setup);
    runtime.capture_snapshot();
    let home = bases[0].start;
    let post = runtime
        .map()
        .nearest_land(home.0 + 5.0, home.1, 6)
        .expect("land by the town");
    let soldier = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, post);
    let over_the_sea = bases[1].start;
    patrol(&mut runtime, soldier, over_the_sea);
    let asked = patrol_of(&runtime, soldier).expect("on patrol");
    // It walks as near as it can get, and that is the far end from then on.
    until(&mut runtime, 20 * 120, |r| {
        patrol_of(r, soldier) != Some(asked)
    });
    let [from, to] = patrol_of(&runtime, soldier).expect("still on patrol");
    assert_eq!(from, asked[0]);
    assert!(runtime.map().is_land(to[0], to[1]));
    assert!(apart(at(&runtime, soldier), (to[0], to[1])) < 0.5);
    // Then back to where it set out, and out again.
    until(&mut runtime, 20 * 120, |r| {
        apart(at(r, soldier), post) < 0.5
    });
    until(&mut runtime, 20 * 120, |r| {
        apart(at(r, soldier), (to[0], to[1])) < 1.5
    });
    assert_eq!(patrol_of(&runtime, soldier), Some([from, to]));
}

#[test]
fn stances_and_patrols_replay_exactly() {
    let run = || {
        let (mut runtime, bases) = two_player_match(VictoryCondition::Capital);
        let a = no_mans_land(&runtime, &bases[0], 0.0);
        let b = no_mans_land(&runtime, &bases[0], 10.0);
        let mine: Vec<EntityId> = [UnitType::Infantry, UnitType::Archer, UnitType::Cavalry]
            .into_iter()
            .map(|unit| spawn_unit_at(&mut runtime, unit, ME, a))
            .collect();
        let theirs = spawn_unit_at(&mut runtime, UnitType::Infantry, RIVAL, b);
        set_stance(&mut runtime, ME, mine[0], Stance::Aggressive);
        set_stance(&mut runtime, RIVAL, theirs, Stance::HoldGround);
        order(
            &mut runtime,
            ME,
            GameCommand::Patrol {
                entities: mine.clone(),
                target_x: b.0,
                target_z: b.1,
            },
        );
        step(&mut runtime, 20 * 20);
        snapshot(&runtime).compute_hash()
    };
    assert_eq!(run(), run());
}
