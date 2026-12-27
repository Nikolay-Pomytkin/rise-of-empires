//! Who is out of a match, and when, in the cases that seldom come up: a city
//! that changes hands twice in a minute, a captor who gives up, two capitals
//! that settle at once. A match has to be able to end in every one of them.

use super::combat::{entity, order, status};
use super::economy::{snapshot, step, ME};
use super::spawn_finished;
use crate::components::LastHit;
use crate::*;
use shared::*;

const SECOND: PlayerId = PlayerId(2);
const THIRD: PlayerId = PlayerId(3);

/// A match between `people`, each with a base.
fn match_of(people: u8, victory: VictoryCondition) -> (SimRuntime, Vec<SkirmishLayout>) {
    let setup = SkirmishSetup {
        map: MapKind::Open,
        extra_humans: people - 1,
        victory,
        fair_starts: false,
        ..SkirmishSetup::default()
    };
    let (mut runtime, bases) = SimRuntime::start_match(20, 4242, &setup);
    runtime.capture_snapshot();
    (runtime, bases)
}

fn owner(runtime: &SimRuntime, id: EntityId) -> Option<PlayerId> {
    entity(runtime, id).and_then(|e| e.owner)
}

/// Each captor strikes the last blow at their town on the next tick.
fn take(runtime: &mut SimRuntime, towns: &[(EntityId, PlayerId)]) {
    let world = runtime.world_mut();
    for &(town, captor) in towns {
        let entity = world.resource::<SimWorld>().get_bevy_entity(town).unwrap();
        world.get_mut::<Health>(entity).unwrap().current = 0;
        world.entity_mut(entity).insert(LastHit(captor));
    }
    step(runtime, 1);
    for &(town, captor) in towns {
        assert_eq!(owner(runtime, town), Some(captor));
    }
}

fn nobody_out_owns_anything(runtime: &SimRuntime) {
    let world = snapshot(runtime);
    for player in &world.players {
        if player.status == PlayerStatus::Defeated {
            let theirs = world.entities.iter().filter(|e| e.owner == Some(player.id));
            assert_eq!(theirs.count(), 0, "player {} is out", player.id.0);
        }
    }
}

#[test]
fn a_final_missile_does_not_turn_a_lost_capital_into_a_draw() {
    let (mut game, bases) = match_of(3, VictoryCondition::Capital);
    take(&mut game, &[(bases[0].town_center, SECOND)]);
    step(&mut game, 20 * 61);
    assert_eq!(status(&game, ME), PlayerStatus::Defeated);
    let impact = game.current_tick() + 1;
    {
        let mut sim = game.sim_world_mut();
        sim.missiles.fired = launch_limit(3) as u8;
        sim.missiles.strikes.push(Strike {
            silo: EntityId(9999),
            owner: SECOND,
            target: (0, 0),
            impact,
        });
    }
    game.step();
    assert_eq!(status(&game, ME), PlayerStatus::Defeated);
    assert!(!snapshot(&game).players[0].resigned);
    assert_eq!(status(&game, SECOND), PlayerStatus::Draw);
    assert_eq!(status(&game, THIRD), PlayerStatus::Draw);
    assert!(game.take_snapshot().unwrap().drawn());
    game.enqueue_for_next_tick(SECOND, 0, vec![GameCommand::Resign]);
    game.step();
    assert_eq!(game.current_tick(), impact);
    assert!(game.save().unwrap().commands.is_empty());
}

#[test]
fn a_city_taken_twice_in_a_minute_still_puts_its_first_owner_out() {
    for victory in VictoryCondition::ALL {
        let (mut runtime, bases) = match_of(3, victory);
        let capital = bases[0].town_center;
        take(&mut runtime, &[(capital, SECOND)]);
        step(&mut runtime, 200);
        take(&mut runtime, &[(capital, THIRD)]);
        // They still have the minute to take it back.
        step(&mut runtime, 20 * 58);
        assert_eq!(status(&runtime, ME), PlayerStatus::Playing, "{victory:?}");
        step(&mut runtime, 20 * 3);
        assert_eq!(status(&runtime, ME), PlayerStatus::Defeated, "{victory:?}");
        assert_eq!(status(&runtime, SECOND), PlayerStatus::Playing);
        assert_eq!(status(&runtime, THIRD), PlayerStatus::Playing);
        nobody_out_owns_anything(&runtime);
    }
}

#[test]
fn whoever_loses_their_last_city_to_one_who_gives_up_is_out() {
    let (mut runtime, bases) = match_of(3, VictoryCondition::Conquest);
    take(&mut runtime, &[(bases[0].town_center, SECOND)]);
    step(&mut runtime, 200);
    assert_eq!(status(&runtime, ME), PlayerStatus::Playing);
    // The city goes with whoever took it, and nothing is left to take back.
    order(&mut runtime, SECOND, GameCommand::Resign);
    assert_eq!(owner(&runtime, bases[0].town_center), None);
    step(&mut runtime, 1);
    assert_eq!(status(&runtime, ME), PlayerStatus::Defeated);
    assert_eq!(status(&runtime, THIRD), PlayerStatus::Won);
    nobody_out_owns_anything(&runtime);
}

#[test]
fn of_two_who_take_each_others_capital_at_once_one_wins() {
    let (mut runtime, bases) = match_of(2, VictoryCondition::Capital);
    let (first, second) = (bases[0].town_center, bases[1].town_center);
    take(&mut runtime, &[(first, SECOND), (second, ME)]);
    step(&mut runtime, 20 * 62);
    let players = &snapshot(&runtime).players;
    let won = players.iter().filter(|p| p.status == PlayerStatus::Won);
    assert_eq!(won.count(), 1);
    nobody_out_owns_anything(&runtime);
}

#[test]
fn whoever_has_won_can_no_longer_give_up() {
    let (mut runtime, _) = match_of(3, VictoryCondition::Conquest);
    order(&mut runtime, ME, GameCommand::Resign);
    order(&mut runtime, SECOND, GameCommand::Resign);
    assert_eq!(status(&runtime, THIRD), PlayerStatus::Won);
    // Their own order to, given a moment before they knew, comes too late.
    order(&mut runtime, THIRD, GameCommand::Resign);
    step(&mut runtime, 5);
    assert_eq!(status(&runtime, THIRD), PlayerStatus::Won);
    let world = snapshot(&runtime);
    assert!(world.entities.iter().any(|e| e.owner == Some(THIRD)));
}

/// Another city for player 1, far from the first.
fn another_city(runtime: &mut SimRuntime, bases: &[SkirmishLayout]) -> EntityId {
    let town = runtime.building_def(BuildingType::TownCenter).unwrap();
    let town = town.clone();
    let (sx, sz) = bases[0].start;
    let map = runtime.map();
    let away = map.nearest_land(sx - 2.0 * BORDER_RADIUS, sz, 10);
    let city = spawn_finished(runtime, &town, ME, away.expect("land for another city"));
    step(runtime, 1);
    city
}

#[test]
fn a_capital_taken_twice_puts_its_first_owner_out_with_other_cities_left() {
    let (mut runtime, bases) = match_of(3, VictoryCondition::Capital);
    let other = another_city(&mut runtime, &bases);
    let capital = bases[0].town_center;
    take(&mut runtime, &[(capital, SECOND)]);
    step(&mut runtime, 200);
    take(&mut runtime, &[(capital, THIRD)]);
    step(&mut runtime, 20 * 62);
    // Whoever holds their capital in the end gets the rest.
    assert_eq!(status(&runtime, ME), PlayerStatus::Defeated);
    assert_eq!(owner(&runtime, other), Some(THIRD));
    nobody_out_owns_anything(&runtime);
}

#[test]
fn a_capital_that_was_passed_on_can_still_be_taken_back_when_another_city_settles() {
    let (mut runtime, bases) = match_of(3, VictoryCondition::Conquest);
    let other = another_city(&mut runtime, &bases);
    let capital = bases[0].town_center;
    take(&mut runtime, &[(other, SECOND)]);
    step(&mut runtime, 200);
    take(&mut runtime, &[(capital, SECOND)]);
    step(&mut runtime, 200);
    take(&mut runtime, &[(capital, THIRD)]);
    // The other has settled, the capital hasn't.
    step(&mut runtime, 20 * 45);
    let settling = |runtime: &SimRuntime, id| entity(runtime, id).unwrap().assimilating.is_some();
    assert!(!settling(&runtime, other) && settling(&runtime, capital));
    assert_eq!(status(&runtime, ME), PlayerStatus::Playing);
    step(&mut runtime, 20 * 17);
    assert_eq!(status(&runtime, ME), PlayerStatus::Defeated);
}
