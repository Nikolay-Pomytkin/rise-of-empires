//! Goals: reached once a second, paid in full past the storage cap, a
//! race closed to the rest once won.

use super::combat::{two_player_match, RIVAL};
use super::economy::{step, ME};
use crate::data::GameData;
use crate::*;
use shared::*;

fn player(runtime: &SimRuntime, who: PlayerId) -> PlayerSnapshot {
    let snapshot = runtime.get_snapshot().expect("a snapshot");
    snapshot
        .players
        .iter()
        .find(|p| p.id == who)
        .unwrap()
        .clone()
}

/// Make the match's goals `goals`.
fn with_goals(runtime: &mut SimRuntime, goals: Vec<GoalDef>) {
    runtime.world_mut().resource_mut::<GameData>().goals = goals;
}

fn population_goal(id: &str, count: u32, race: bool, reward: Reward) -> GoalDef {
    GoalDef {
        id: id.to_owned(),
        name: id.to_owned(),
        requires: vec![Requirement::Population { count }],
        reward,
        race,
    }
}

#[test]
fn a_goal_reached_pays_its_reward_in_full_and_once() {
    let (mut runtime, _) = two_player_match(VictoryCondition::default());
    let gold = Reward {
        resources: ResourceBundle {
            gold: 5000,
            ..ResourceBundle::ZERO
        },
        units: vec![(UnitType::Citizen, 2)],
    };
    with_goals(
        &mut runtime,
        vec![population_goal("anyone", 1, false, gold)],
    );
    step(&mut runtime, 1);
    let before = player(&runtime, ME);
    assert!(before.storage.gold < 5000, "{:?}", before.storage);
    let second = runtime.tick_rate();
    step(&mut runtime, second);
    let after = player(&runtime, ME);
    assert_eq!(after.goals, vec!["anyone".to_owned()]);
    // Past the cap, and two citizens more.
    assert!(after.resources.gold >= before.resources.gold + 5000);
    assert_eq!(after.population, before.population + 2);
    // Both players reached it: it isn't a race.
    assert_eq!(player(&runtime, RIVAL).goals, vec!["anyone".to_owned()]);

    // Never paid twice.
    step(&mut runtime, 3 * second);
    let later = player(&runtime, ME);
    assert_eq!(later.goals, vec!["anyone".to_owned()]);
    assert_eq!(later.population, after.population);
}

#[test]
fn a_race_is_closed_once_someone_wins_it() {
    let (mut runtime, _) = two_player_match(VictoryCondition::default());
    let reward = Reward {
        resources: ResourceBundle {
            food: 10,
            ..ResourceBundle::ZERO
        },
        units: Vec::new(),
    };
    step(&mut runtime, 1);
    // Just past my population: only I am there.
    let mine = player(&runtime, ME).population;
    let theirs = player(&runtime, RIVAL).population;
    assert_eq!(mine, theirs);
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .population += 1;
    with_goals(
        &mut runtime,
        vec![population_goal("first", mine + 1, true, reward)],
    );
    let second = runtime.tick_rate();
    step(&mut runtime, second);
    assert_eq!(player(&runtime, ME).goals, vec!["first".to_owned()]);
    // The rival gets there later, and is too late.
    runtime
        .sim_world_mut()
        .get_player_mut(RIVAL)
        .unwrap()
        .population += 1;
    step(&mut runtime, second);
    assert!(player(&runtime, RIVAL).goals.is_empty());
}

#[test]
fn a_match_without_goals_pays_none() {
    let setup = SkirmishSetup {
        extra_humans: 1,
        goals: false,
        ..SkirmishSetup::default()
    };
    let (mut runtime, _) = SimRuntime::start_match(20, 4242, &setup);
    let reward = Reward {
        resources: ResourceBundle {
            food: 10,
            ..ResourceBundle::ZERO
        },
        units: Vec::new(),
    };
    with_goals(
        &mut runtime,
        vec![population_goal("anyone", 1, false, reward)],
    );
    let ticks = 2 * runtime.tick_rate();
    step(&mut runtime, ticks);
    assert!(player(&runtime, ME).goals.is_empty());
}
