//! Classic combines capital elimination and two independent, pausable races.

use super::*;
use crate::components::Assimilating;
use crate::tests::{save::carried_on_from, spawn_site};
use HoldClock::{Idle, Paused, Running};
use VictoryCondition::{Capital, Classic, Territory, Wonders};

const THREE_MINUTES: u64 = 180 * 20;

/// Finished wonders on open ground. Their distinct positions follow their
/// place in the list, so each can be taken over independently.
fn wonder(runtime: &mut SimRuntime, player: PlayerId, index: usize) -> EntityId {
    let def = runtime
        .building_def(BuildingType::WONDERS[index])
        .unwrap()
        .clone();
    spawn_finished(runtime, &def, player, (-100.0 + 8.0 * index as f32, 120.0))
}

fn three_wonders(runtime: &mut SimRuntime, player: PlayerId) {
    for i in 0..3 {
        wonder(runtime, player, i);
    }
}

#[test]
fn land_banks_only_the_hold_time_and_waits_for_the_minimum() {
    let mut game = starting(Classic, 1);
    found(&mut game, ME, 2);
    count_the_land(&mut game);
    let me = standing(&game, ME);
    assert!(me.settled_share >= TERRITORY_WIN_PERMILLE);
    assert_eq!(me.classic.land, Idle); // Still short a city.
    found(&mut game, ME, 1);
    count_the_land(&mut game);
    let me = standing(&game, ME);
    assert_eq!(
        me.classic.land,
        Running(game.current_tick() + THREE_MINUTES)
    );
    assert_eq!(me.wins_at, Some(EARLIEST));
    game.world_mut()
        .resource_mut::<TickScheduler>()
        .current_tick = EARLIEST - 21;
    step(&mut game, 20);
    assert_eq!(status(&game, ME), PlayerStatus::Playing);
    step(&mut game, 1);
    assert_eq!(standing(&game, ME).classic_win(), Some(Territory));
}

#[test]
fn two_clocks_run_and_only_the_lost_lead_pauses_even_across_a_save() {
    let mut game = two_players(Classic);
    found(&mut game, ME, 3);
    count_the_land(&mut game);
    let end = standing(&game, ME).wins_at.unwrap();
    step(&mut game, 20 * 10);
    three_wonders(&mut game, ME);
    step(&mut game, 1);
    let wonders = Running(game.current_tick() + THREE_MINUTES);
    assert_eq!(
        standing(&game, ME).classic,
        ClassicClocks {
            land: Running(end),
            wonders
        }
    );

    // Four cities of seven. Land pauses while the wonder clock ticks on.
    found(&mut game, RIVAL, 2);
    count_the_land(&mut game);
    let left = end - game.current_tick();
    let paused = ClassicClocks {
        land: Paused(left),
        wonders,
    };
    assert_eq!(standing(&game, ME).classic, paused);
    assert_eq!(standing(&game, ME).wins_at, None);
    let mut changed = snapshot(&game).clone();
    let hash = changed.compute_hash();
    changed.players[0].classic.land = Running(left);
    assert_ne!(changed.compute_hash(), hash);
    changed.players[0].classic = paused;
    changed.players[0].classic.wonders = Idle;
    assert_ne!(changed.compute_hash(), hash);
    let now = game.current_tick();
    let mut game = carried_on_from(game, &[now], 40);
    assert_eq!(standing(&game, ME).classic, paused);

    found(&mut game, ME, 2);
    count_the_land(&mut game);
    let resumed = game.current_tick() + left;
    assert_eq!(standing(&game, ME).classic.land, Running(resumed));
    assert_eq!(standing(&game, ME).wins_at, Some(resumed));
    assert!(resumed > end && resumed < wonders.ends().unwrap());
    // As the winning clock runs out, the second one is cleared.
    game.world_mut()
        .resource_mut::<TickScheduler>()
        .current_tick = resumed - 2;
    step(&mut game, 1);
    assert_eq!(status(&game, ME), PlayerStatus::Playing);
    step(&mut game, 2);
    assert_eq!(standing(&game, ME).classic_win(), Some(Territory));
    assert_eq!(standing(&game, ME).classic.wonders, Idle);
}

#[test]
fn only_a_lead_over_the_runner_up_counts_and_only_settled_wonders() {
    let third = PlayerId(3);
    let mut game = starting(Classic, 2);
    three_wonders(&mut game, ME);
    let def = game.building_def(BuildingType::WONDERS[4]).unwrap().clone();
    spawn_site(&mut game, &def, RIVAL, (20.0, 120.0));
    let taken = wonder(&mut game, third, 3);
    let entity = game.sim_world_mut().get_bevy_entity(taken).unwrap();
    game.world_mut().entity_mut(entity).insert(Assimilating {
        ticks_left: 42,
        from: ME,
    });
    step(&mut game, 41);
    let end = 1 + THREE_MINUTES;
    assert_eq!(standing(&game, ME).classic.wonders, Running(end));

    // Now 3-0-1. A lead of three over just the weakest is not enough.
    step(&mut game, 1);
    let left = end - game.current_tick();
    assert_eq!(standing(&game, ME).classic.wonders, Paused(left));
    step(&mut game, 50);
    order(&mut game, third, GameCommand::Resign);
    let resumed = game.current_tick() + left;
    assert_eq!(standing(&game, ME).classic.wonders, Running(resumed));
    // Enough even if the heir to the resigned player's wonder is our rival.
    wonder(&mut game, ME, 5);
    step(&mut game, left as u32 - 1);
    assert_eq!(status(&game, ME), PlayerStatus::Playing);
    step(&mut game, 1);
    assert_eq!(standing(&game, ME).classic_win(), Some(Wonders));
    assert_eq!(status(&game, RIVAL), PlayerStatus::Defeated);
    assert_eq!(status(&game, third), PlayerStatus::Defeated);
}

#[test]
fn capture_on_the_deadline_can_take_the_lead_even_with_four_cities_left() {
    let mut game = two_players(Classic);
    found(&mut game, ME, 4);
    found(&mut game, RIVAL, 2);
    count_the_land(&mut game);
    let end = standing(&game, ME).wins_at.unwrap();
    let city = cities(&game, Some(ME))[4].0;
    game.world_mut()
        .resource_mut::<TickScheduler>()
        .current_tick = end - 1;
    falls_to(&mut game, city, RIVAL);
    let me = standing(&game, ME);
    assert!(me.settled_share < TERRITORY_WIN_PERMILLE);
    assert_eq!(me.status, PlayerStatus::Playing);
    assert_eq!(me.classic.land, Paused(0));
    assert_eq!(me.wins_at, None);
}

#[test]
fn capital_can_be_recaptured_for_a_minute_then_defeat_stops_both_clocks() {
    let mut game = two_players(Classic);
    found(&mut game, ME, 3);
    let capital = standing(&game, ME).capital.unwrap();
    count_the_land(&mut game);
    three_wonders(&mut game, ME);
    falls_to(&mut game, capital, RIVAL);
    step(&mut game, 20 * ASSIMILATION_SECONDS - 2);
    assert_eq!(status(&game, ME), PlayerStatus::Playing);
    falls_to(&mut game, capital, ME);
    step(&mut game, 20 * ASSIMILATION_SECONDS);
    assert_eq!(status(&game, ME), PlayerStatus::Playing);
    falls_to(&mut game, capital, RIVAL);
    step(&mut game, 20 * ASSIMILATION_SECONDS - 1);
    let me = standing(&game, ME);
    assert_eq!(me.status, PlayerStatus::Defeated);
    assert_eq!(me.classic, ClassicClocks::default());
    assert_eq!(me.wins_at, None);
    assert_eq!(standing(&game, RIVAL).classic_win(), Some(Capital));
}

#[test]
fn a_captor_who_resigns_leaves_no_capital_to_retake() {
    let mut game = starting(Classic, 2);
    found(&mut game, ME, 1);
    let capital = standing(&game, ME).capital.unwrap();
    falls_to(&mut game, capital, RIVAL);
    assert_eq!(status(&game, ME), PlayerStatus::Playing);
    order(&mut game, RIVAL, GameCommand::Resign);
    assert_eq!(status(&game, ME), PlayerStatus::Defeated);
    assert!(!standing(&game, ME).resigned);
    assert_eq!(standing(&game, PlayerId(3)).classic_win(), Some(Capital));
}

#[test]
fn last_standing_then_land_then_wonders_on_the_same_tick() {
    for resign in [false, true] {
        let mut game = two_players(Classic);
        found(&mut game, RIVAL, 3);
        step(&mut game, 16);
        three_wonders(&mut game, ME);
        step(&mut game, 1);
        let end = standing(&game, RIVAL).wins_at.unwrap();
        assert_eq!(standing(&game, ME).classic.wonders, Running(end));
        game.world_mut()
            .resource_mut::<TickScheduler>()
            .current_tick = end - 1;
        let reason = if resign {
            order(&mut game, ME, GameCommand::Resign);
            Capital
        } else {
            step(&mut game, 1);
            Territory
        };
        // A losing wonder race cannot win even for the lower player id.
        assert_eq!(standing(&game, RIVAL).classic_win(), Some(reason));
        assert_eq!(standing(&game, ME).classic, ClassicClocks::default());
        assert_eq!(status(&game, ME), PlayerStatus::Defeated);
    }
}

#[test]
fn a_solo_empire_cannot_start_either_clock() {
    let mut game = late(starting(Classic, 0));
    found(&mut game, ME, 3);
    three_wonders(&mut game, ME);
    count_the_land(&mut game);
    let me = standing(&game, ME);
    assert_eq!(me.settled_share, 1000);
    assert_eq!(me.classic, ClassicClocks::default());
    assert_eq!(me.wins_at, None);
    assert_eq!(me.status, PlayerStatus::Playing);
}

#[test]
fn the_final_strike_preempts_classic_and_keeps_an_earlier_resignation() {
    let mut game = late(starting(Classic, 2));
    let third = PlayerId(3);
    order(&mut game, third, GameCommand::Resign);
    found(&mut game, ME, 3);
    three_wonders(&mut game, ME);
    count_the_land(&mut game);
    let me = standing(&game, ME);
    let deadline = me.classic.wonders.ends().unwrap();
    assert!(me.wins_at.is_some());
    game.world_mut()
        .resource_mut::<TickScheduler>()
        .current_tick = deadline - 1;
    {
        let mut world = game.sim_world_mut();
        world.missiles.fired = launch_limit(world.players.len()) as u8;
        world.missiles.strikes.push(Strike {
            silo: EntityId(999),
            owner: RIVAL,
            target: (150, 150),
            impact: deadline + 1,
        });
    }
    step(&mut game, 1);
    assert_eq!(status(&game, ME), PlayerStatus::Playing);
    assert_eq!(standing(&game, ME).wins_at, None);
    assert_eq!(standing(&game, ME).classic, ClassicClocks::default());
    step(&mut game, 1);
    assert_eq!(status(&game, ME), PlayerStatus::Draw);
    assert_eq!(status(&game, RIVAL), PlayerStatus::Draw);
    assert_eq!(status(&game, third), PlayerStatus::Defeated);
    assert!(standing(&game, third).resigned);
}
