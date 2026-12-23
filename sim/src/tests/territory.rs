//! A match won by land: most of what is settled, enough cities, and the
//! three minutes a rival has to stop it.

use super::combat::{order, status, RIVAL};
use super::economy::{snapshot, step, ME};
use super::spawn_finished;
use crate::components::LastHit;
use crate::*;
use shared::*;

const HOLD: u64 = TERRITORY_HOLD_SECONDS as u64 * 20;
const EARLIEST: u64 = TERRITORY_EARLIEST_SECONDS as u64 * 20;

/// Two humans on open land, where every city claims as much as the next,
/// late enough in the match for land to win it.
fn two_players(victory: VictoryCondition) -> SimRuntime {
    late(starting(victory, 1))
}

fn late(mut runtime: SimRuntime) -> SimRuntime {
    let mut clock = runtime.world_mut().resource_mut::<TickScheduler>();
    clock.current_tick = EARLIEST;
    runtime
}

fn starting(victory: VictoryCondition, rivals: u8) -> SimRuntime {
    let setup = SkirmishSetup {
        extra_humans: rivals,
        map: MapKind::Open,
        victory,
        ..SkirmishSetup::default()
    };
    let (mut runtime, _) = SimRuntime::start_match(20, 4242, &setup);
    runtime.capture_snapshot();
    runtime
}

fn cities(runtime: &SimRuntime, owner: Option<PlayerId>) -> Vec<(EntityId, f32, f32)> {
    snapshot(runtime)
        .entities
        .iter()
        .filter(|e| e.entity_type == EntityType::Building(BuildingType::TownCenter))
        .filter(|e| owner.is_none() || e.owner == owner)
        .map(|e| (e.id, e.position[0], e.position[2]))
        .collect()
}

/// Give `player` `count` more cities, each clear of everyone's borders.
fn found(runtime: &mut SimRuntime, player: PlayerId, count: usize) {
    let town = runtime
        .building_def(BuildingType::TownCenter)
        .unwrap()
        .clone();
    for _ in 0..count {
        let taken = cities(runtime, None);
        let site = (-4..=4)
            .flat_map(|x| (-4..=4).map(move |z| (x as f32 * 52.0, z as f32 * 52.0)))
            .find(|(x, z)| {
                taken
                    .iter()
                    .all(|(_, tx, tz)| distance(*x, *z, *tx, *tz) > 2.0 * BORDER_RADIUS + 6.0)
            })
            .expect("room for a city");
        spawn_finished(runtime, &town, player, site);
        step(runtime, 1);
    }
}

/// On to the next whole second, when the land is counted.
fn count_the_land(runtime: &mut SimRuntime) {
    // Borders follow a change a tick later.
    step(runtime, 1);
    step(runtime, 20 - (runtime.current_tick() % 20) as u32);
}

fn standing(runtime: &SimRuntime, player: PlayerId) -> PlayerSnapshot {
    let found = snapshot(runtime).players.iter().find(|p| p.id == player);
    found.cloned().expect("a player")
}

/// Player 1 with four cities of five, and the countdown just begun.
pub(super) fn counting_down() -> SimRuntime {
    let mut runtime = two_players(VictoryCondition::Territory);
    found(&mut runtime, ME, 3);
    count_the_land(&mut runtime);
    let me = standing(&runtime, ME);
    assert_eq!(me.wins_at, Some(runtime.current_tick() + HOLD));
    runtime
}

#[test]
fn holding_most_of_the_settled_land_wins_after_three_minutes() {
    let mut runtime = counting_down();
    let (me, rival) = (standing(&runtime, ME), standing(&runtime, RIVAL));
    // Of the settled land, not of the map's.
    assert!((780..=820).contains(&me.settled_share), "{me:?}");
    assert!((999..=1000).contains(&(me.settled_share + rival.settled_share)));
    assert!(me.land_share < 50);
    assert_eq!(rival.wins_at, None);

    step(&mut runtime, HOLD as u32 - 1);
    assert_eq!(status(&runtime, ME), PlayerStatus::Playing);
    assert_eq!(status(&runtime, RIVAL), PlayerStatus::Playing);
    step(&mut runtime, 1);
    assert_eq!(status(&runtime, ME), PlayerStatus::Won);
    assert_eq!(status(&runtime, RIVAL), PlayerStatus::Defeated);
    // What it was won by stays known.
    step(&mut runtime, 60);
    assert_eq!(standing(&runtime, ME).wins_at, me.wins_at);
}

#[test]
fn nobody_wins_by_land_in_the_opening() {
    // The countdown starts at once, for everyone to see, but runs on.
    let mut runtime = starting(VictoryCondition::Territory, 1);
    found(&mut runtime, ME, 3);
    count_the_land(&mut runtime);
    assert_eq!(standing(&runtime, ME).wins_at, Some(EARLIEST));
    // One begun nearer to then takes its three minutes.
    let mut clock = runtime.world_mut().resource_mut::<TickScheduler>();
    clock.current_tick = EARLIEST - HOLD + 20;
    found(&mut runtime, RIVAL, 2);
    count_the_land(&mut runtime);
    assert_eq!(standing(&runtime, ME).wins_at, None);
    found(&mut runtime, ME, 2);
    count_the_land(&mut runtime);
    let ends = runtime.current_tick() + HOLD;
    assert!(ends > EARLIEST);
    assert_eq!(standing(&runtime, ME).wins_at, Some(ends));
}

#[test]
fn too_few_cities_start_no_countdown_however_much_they_hold() {
    let mut runtime = two_players(VictoryCondition::Territory);
    found(&mut runtime, ME, TERRITORY_CITIES as usize - 2);
    count_the_land(&mut runtime);
    let me = standing(&runtime, ME);
    assert!(me.settled_share > TERRITORY_WIN_PERMILLE);
    assert_eq!(me.wins_at, None);
    // One more is enough.
    found(&mut runtime, ME, 1);
    count_the_land(&mut runtime);
    assert!(standing(&runtime, ME).wins_at.is_some());
}

#[test]
fn a_match_with_no_rival_is_not_won_by_land() {
    // All of the settled land is theirs from the start, and stays so.
    let mut runtime = late(starting(VictoryCondition::Territory, 0));
    found(&mut runtime, ME, TERRITORY_CITIES as usize);
    count_the_land(&mut runtime);
    let me = standing(&runtime, ME);
    assert_eq!((me.settled_share, me.wins_at), (1000, None));
    step(&mut runtime, HOLD as u32 + 20);
    assert_eq!(status(&runtime, ME), PlayerStatus::Playing);
}

#[test]
fn land_a_rival_settles_stops_it_and_the_next_starts_from_the_full_time() {
    let mut runtime = two_players(VictoryCondition::Territory);
    // Five cities against three.
    found(&mut runtime, ME, 4);
    found(&mut runtime, RIVAL, 2);
    count_the_land(&mut runtime);
    assert!(standing(&runtime, ME).wins_at.is_some());
    step(&mut runtime, 20 * 60);

    // Against four: still enough cities, but no longer enough of the land.
    found(&mut runtime, RIVAL, 1);
    count_the_land(&mut runtime);
    let me = standing(&runtime, ME);
    assert!(me.settled_share < TERRITORY_WIN_PERMILLE);
    assert_eq!(me.wins_at, None);
    step(&mut runtime, HOLD as u32);
    assert_eq!(status(&runtime, ME), PlayerStatus::Playing);

    found(&mut runtime, ME, 3);
    count_the_land(&mut runtime);
    let ends = runtime.current_tick() + HOLD;
    assert_eq!(standing(&runtime, ME).wins_at, Some(ends));
}

/// Hand `city` to whoever has just struck it down.
fn falls_to(runtime: &mut SimRuntime, city: EntityId, captor: PlayerId) {
    let town = runtime.sim_world_mut().get_bevy_entity(city).unwrap();
    let world = runtime.world_mut();
    world.get_mut::<Health>(town).unwrap().current = 0;
    world.entity_mut(town).insert(LastHit(captor));
    step(runtime, 1);
}

#[test]
fn a_city_taken_back_stops_it_and_one_taken_counts_once_it_settles() {
    let mut runtime = counting_down();
    let mine = cities(&runtime, Some(ME));
    let (lost, ..) = mine[3];
    falls_to(&mut runtime, lost, RIVAL);
    count_the_land(&mut runtime);
    assert_eq!(standing(&runtime, ME).wins_at, None);

    // Taken again, its land is at once player 1's, but not yet the city.
    falls_to(&mut runtime, lost, ME);
    count_the_land(&mut runtime);
    let me = standing(&runtime, ME);
    assert!(me.settled_share >= TERRITORY_WIN_PERMILLE);
    assert_eq!(me.wins_at, None);
    step(&mut runtime, 20 * (ASSIMILATION_SECONDS + 1));
    assert!(standing(&runtime, ME).wins_at.is_some());
}

#[test]
fn a_match_won_or_lost_another_way_is_not_put_down_to_land() {
    // The last rival gives up while the time runs.
    let mut runtime = counting_down();
    order(&mut runtime, RIVAL, GameCommand::Resign);
    assert_eq!(status(&runtime, ME), PlayerStatus::Won);
    assert_eq!(standing(&runtime, ME).wins_at, None);
    step(&mut runtime, 40);
    assert_eq!(standing(&runtime, ME).wins_at, None);

    // Or the one whose time it is does.
    let mut runtime = counting_down();
    order(&mut runtime, ME, GameCommand::Resign);
    count_the_land(&mut runtime);
    assert_eq!(status(&runtime, RIVAL), PlayerStatus::Won);
    for player in [ME, RIVAL] {
        assert_eq!(standing(&runtime, player).wins_at, None);
    }
}

#[test]
fn land_wins_only_a_territory_match_and_means_the_same_in_all_of_them() {
    let mut shares = Vec::new();
    for victory in VictoryCondition::ALL {
        let mut runtime = two_players(victory);
        found(&mut runtime, ME, 4);
        count_the_land(&mut runtime);
        let me = standing(&runtime, ME);
        // Of the map's land: what a match's history draws.
        let map = runtime.map();
        let side = -map.half()..=map.half();
        let land = side
            .clone()
            .flat_map(|x| side.clone().map(move |z| (x as f32, z as f32)))
            .filter(|&(x, z)| map.is_land(x, z));
        let (mut all, mut mine) = (0, 0);
        for (x, z) in land {
            all += 1;
            mine += u32::from(runtime.territory().owner_at(x, z) == Some(ME));
        }
        assert_eq!(me.land_share, mine * 1000 / all);
        shares.push(me.land_share);
        if victory == VictoryCondition::Territory {
            continue;
        }
        assert_eq!((me.settled_share, me.wins_at), (0, None), "{victory:?}");
        step(&mut runtime, HOLD as u32 + 20);
        assert_eq!(status(&runtime, ME), PlayerStatus::Playing, "{victory:?}");
    }
    assert!(shares.windows(2).all(|pair| pair[0] == pair[1]));
}
