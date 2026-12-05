//! Wonders: one of a kind in the world, raced for, and their bonuses.

use super::combat::{
    entity, hp, no_mans_land, order, squad, take_the_capital, two_player_match, until, RIVAL,
};
use super::economy::{build, find_site, me, rich_runtime, snapshot, spawn_citizen, step, ME};
use super::{spawn_finished, spawn_site, spawn_unit_at};
use crate::components::{CitizenTask, Owner, Task, UnderConstruction};
use crate::systems::Exploration;
use crate::*;
use shared::*;

const GARDENS: BuildingType = BuildingType::HangingGardens;
const COLOSSUS: BuildingType = BuildingType::Colossus;

fn reach_age(runtime: &mut SimRuntime, player: PlayerId, age: &str) {
    runtime
        .sim_world_mut()
        .get_player_mut(player)
        .expect("a player")
        .current_age = AgeId::new(age);
    runtime.capture_snapshot();
}

fn give(runtime: &mut SimRuntime, player: PlayerId, amount: u32) {
    runtime
        .sim_world_mut()
        .get_player_mut(player)
        .expect("a player")
        .resources = ResourceBundle::splat(amount);
    runtime.capture_snapshot();
}

fn stock(runtime: &SimRuntime, player: PlayerId) -> ResourceBundle {
    snapshot(runtime)
        .players
        .iter()
        .find(|p| p.id == player)
        .expect("a player")
        .resources
}

/// Every building of `kind` there is: (id, owner, finished).
fn all_of(runtime: &SimRuntime, kind: BuildingType) -> Vec<(EntityId, Option<PlayerId>, bool)> {
    snapshot(runtime)
        .entities
        .iter()
        .filter(|e| e.entity_type == EntityType::Building(kind))
        .map(|e| (e.id, e.owner, e.construction.is_none()))
        .collect()
}

fn modifiers(runtime: &mut SimRuntime, player: PlayerId) -> crate::Modifiers {
    runtime
        .world_mut()
        .resource::<crate::data::PlayerModifiers>()
        .get(player)
        .clone()
}

fn progress(runtime: &mut SimRuntime, site: EntityId) -> (u32, u32) {
    let entity = runtime.sim_world_mut().get_bevy_entity(site).unwrap();
    let site = runtime
        .world_mut()
        .get::<UnderConstruction>(entity)
        .expect("a foundation");
    (site.progress, site.total)
}

fn set_progress(runtime: &mut SimRuntime, site: EntityId, progress: u32) {
    let entity = runtime.sim_world_mut().get_bevy_entity(site).unwrap();
    runtime
        .world_mut()
        .get_mut::<UnderConstruction>(entity)
        .expect("a foundation")
        .progress = progress;
}

/// `count` citizens of `player` standing at `site`, building it.
fn crew(runtime: &mut SimRuntime, player: PlayerId, site: EntityId, count: usize) {
    let [x, _, z] = entity(runtime, site).expect("the site").position;
    for _ in 0..count {
        let citizen = spawn_citizen(runtime, player, (x, z));
        let bevy = runtime.sim_world_mut().get_bevy_entity(citizen).unwrap();
        let mut task = runtime.world_mut().get_mut::<CitizenTask>(bevy).unwrap();
        task.task = Task::Build(site);
        task.goal = (x, z);
        task.arrived = true;
    }
}

fn spawn_wonder(
    runtime: &mut SimRuntime,
    kind: BuildingType,
    player: PlayerId,
    at: (f32, f32),
    finished: bool,
) -> EntityId {
    let def = runtime.building_def(kind).unwrap().clone();
    let id = if finished {
        spawn_finished(runtime, &def, player, at)
    } else {
        spawn_site(runtime, &def, player, at)
    };
    runtime.capture_snapshot();
    id
}

/// A city site for `kind` near player 1's start.
fn city_site(runtime: &SimRuntime, layout: &SkirmishLayout, kind: BuildingType) -> (i32, i32) {
    find_site(runtime, layout, kind, |_, _| true)
}

#[test]
fn a_wonder_waits_for_its_age_and_each_player_lays_one() {
    let (mut runtime, layout) = rich_runtime(7);
    let site = city_site(&runtime, &layout, GARDENS);
    let lay = |runtime: &mut SimRuntime, at: (i32, i32)| {
        order(runtime, ME, build(&layout.citizens[..1], GARDENS, at));
    };
    // In the Ancient Age: nothing.
    lay(&mut runtime, site);
    assert!(all_of(&runtime, GARDENS).is_empty());

    reach_age(&mut runtime, ME, "classical_age");
    let before = stock(&runtime, ME);
    // Two in one tick: only the first is laid, and paid for.
    let tick = runtime.current_tick();
    let other = (site.0 + 8, site.1);
    runtime.enqueue_commands(vec![
        StampedCommand::new(
            tick + 1,
            ME,
            tick,
            build(&layout.citizens[..1], GARDENS, site),
        ),
        StampedCommand::new(
            tick + 1,
            ME,
            tick + 1,
            build(&layout.citizens[1..2], GARDENS, other),
        ),
    ]);
    step(&mut runtime, 1);
    assert_eq!(all_of(&runtime, GARDENS).len(), 1);
    let cost = runtime.building_def(GARDENS).unwrap().cost;
    assert_eq!(stock(&runtime, ME).food, before.food - cost.food);
    // And none later, while that one stands.
    lay(&mut runtime, other);
    assert_eq!(all_of(&runtime, GARDENS).len(), 1);
}

#[test]
fn a_city_holds_one_wonder_and_another_city_has_room() {
    let mut runtime = SimRuntime::init_with_map(20, 7, MapKind::Open);
    let layout = runtime.bootstrap_skirmish();
    give(&mut runtime, ME, 50_000);
    reach_age(&mut runtime, ME, "classical_age");
    let gardens = city_site(&runtime, &layout, GARDENS);
    // A spot for the Colossus in the capital too, clear of the gardens.
    let colossus = find_site(&runtime, &layout, COLOSSUS, |x, z| {
        (x - gardens.0).abs() >= 7 || (z - gardens.1).abs() >= 7
    });
    order(
        &mut runtime,
        ME,
        build(&layout.citizens[..1], GARDENS, gardens),
    );
    assert_eq!(all_of(&runtime, GARDENS).len(), 1);
    // A second wonder in that city: refused, foundation or finished.
    order(
        &mut runtime,
        ME,
        build(&layout.citizens[1..2], COLOSSUS, colossus),
    );
    assert!(all_of(&runtime, COLOSSUS).is_empty());

    // Another city has room for it.
    let town = runtime
        .building_def(BuildingType::TownCenter)
        .unwrap()
        .clone();
    let (sx, sz) = layout.start;
    let second = (sx + 40.0, sz);
    spawn_finished(&mut runtime, &town, ME, second);
    step(&mut runtime, 1);
    let there = SkirmishLayout {
        start: second,
        ..layout.clone()
    };
    let site = city_site(&runtime, &there, COLOSSUS);
    order(
        &mut runtime,
        ME,
        build(&layout.citizens[1..2], COLOSSUS, site),
    );
    assert_eq!(all_of(&runtime, COLOSSUS).len(), 1);
}

#[test]
fn the_first_to_finish_keeps_it_and_the_others_lose_their_foundations() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Conquest);
    for player in [ME, RIVAL] {
        reach_age(&mut runtime, player, "classical_age");
        give(&mut runtime, player, 2000);
    }
    let mine = city_site(&runtime, &bases[0], COLOSSUS);
    order(
        &mut runtime,
        ME,
        build(&bases[0].citizens[..1], COLOSSUS, mine),
    );
    let (sx, sz) = bases[1].start;
    let theirs = spawn_wonder(&mut runtime, COLOSSUS, RIVAL, (sx + 8.0, sz), false);
    let rival_stock = stock(&runtime, RIVAL);
    let my_site = all_of(&runtime, COLOSSUS)
        .into_iter()
        .find(|(_, owner, _)| *owner == Some(ME))
        .expect("my foundation")
        .0;
    let (_, total) = progress(&mut runtime, my_site);
    set_progress(&mut runtime, my_site, total - 100);
    crew(&mut runtime, ME, my_site, 1);
    step(&mut runtime, 2);

    // Player 1's is finished; player 2's foundation is gone, with nothing
    // paid back.
    assert_eq!(all_of(&runtime, COLOSSUS), vec![(my_site, Some(ME), true)]);
    assert!(entity(&runtime, theirs).is_none());
    assert_eq!(stock(&runtime, RIVAL).wood, rival_stock.wood);
    // Nobody may lay it again.
    order(
        &mut runtime,
        RIVAL,
        build(
            &bases[1].citizens[..1],
            COLOSSUS,
            (sx as i32 + 8, sz as i32),
        ),
    );
    assert_eq!(all_of(&runtime, COLOSSUS).len(), 1);
    assert_eq!(stock(&runtime, RIVAL).wood, rival_stock.wood);
}

#[test]
fn a_tie_goes_to_the_foundation_laid_first() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Conquest);
    let (ax, az) = bases[0].start;
    let (bx, bz) = bases[1].start;
    let first = spawn_wonder(&mut runtime, COLOSSUS, ME, (ax + 8.0, az), false);
    let second = spawn_wonder(&mut runtime, COLOSSUS, RIVAL, (bx + 8.0, bz), false);
    for (site, player) in [(first, ME), (second, RIVAL)] {
        let (_, total) = progress(&mut runtime, site);
        set_progress(&mut runtime, site, total - 1);
        crew(&mut runtime, player, site, 1);
    }
    step(&mut runtime, 2);
    assert_eq!(all_of(&runtime, COLOSSUS), vec![(first, Some(ME), true)]);
}

#[test]
fn a_wonder_takes_at_most_ten_builders() {
    let (mut runtime, layout) = rich_runtime(8);
    let (x, z) = layout.start;
    let site = spawn_wonder(&mut runtime, GARDENS, ME, (x + 8.0, z), false);
    crew(&mut runtime, ME, site, 12);
    let (before, _) = progress(&mut runtime, site);
    step(&mut runtime, 1);
    let (after, _) = progress(&mut runtime, site);
    assert_eq!(after - before, 10 * 100);
}

#[test]
fn a_finished_wonder_cant_be_attacked_but_its_foundation_can() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Conquest);
    let (x, z) = bases[0].start;
    let wonder = spawn_wonder(&mut runtime, COLOSSUS, ME, (x + 8.0, z), true);
    let army = squad(
        &mut runtime,
        UnitType::Infantry,
        RIVAL,
        (x + 8.0, z + 6.0),
        4,
    );
    order(
        &mut runtime,
        RIVAL,
        GameCommand::Attack {
            entities: army.clone(),
            target: wonder,
        },
    );
    step(&mut runtime, 20 * 5);
    let (full, max) = entity(&runtime, wonder).unwrap().health.unwrap();
    assert_eq!(full, max);
    let aiming_at_it = army.iter().any(|id| {
        entity(&runtime, *id)
            .and_then(|e| e.combat)
            .is_some_and(|c| c.target == wonder)
    });
    assert!(!aiming_at_it);

    // A foundation is fair game.
    let site = spawn_wonder(&mut runtime, GARDENS, ME, (x - 8.0, z), false);
    let army = squad(
        &mut runtime,
        UnitType::Infantry,
        RIVAL,
        (x - 8.0, z + 6.0),
        4,
    );
    let before = hp(&runtime, site).unwrap();
    order(
        &mut runtime,
        RIVAL,
        GameCommand::Attack {
            entities: army,
            target: site,
        },
    );
    until(&mut runtime, 20 * 30, |r| {
        hp(r, site).is_none_or(|left| left < before)
    });
}

#[test]
fn a_wonder_changes_hands_with_its_city_and_its_bonus_waits_for_it_to_settle() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Capital);
    let site = city_site(&runtime, &bases[0], COLOSSUS);
    let wonder = spawn_wonder(
        &mut runtime,
        COLOSSUS,
        ME,
        (site.0 as f32, site.1 as f32),
        true,
    );
    step(&mut runtime, 1);
    assert_eq!(modifiers(&mut runtime, ME).tribute.gold, 40);
    take_the_capital(&mut runtime, &bases);
    let taken = entity(&runtime, wonder).unwrap();
    assert_eq!(taken.owner, Some(RIVAL));
    assert!(taken.assimilating.is_some());
    step(&mut runtime, 1);
    assert_eq!(modifiers(&mut runtime, RIVAL).tribute.gold, 0);
    assert_eq!(modifiers(&mut runtime, ME).tribute.gold, 0);
    until(&mut runtime, 20 * 61, |r| {
        entity(r, wonder).unwrap().assimilating.is_none()
    });
    step(&mut runtime, 1);
    assert_eq!(modifiers(&mut runtime, RIVAL).tribute.gold, 40);
}

#[test]
fn a_captured_second_foundation_of_the_same_wonder_is_razed() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Conquest);
    let (ax, az) = bases[0].start;
    let (bx, bz) = bases[1].start;
    let mine = spawn_wonder(&mut runtime, GARDENS, ME, (ax + 8.0, az), false);
    let theirs = spawn_wonder(&mut runtime, GARDENS, RIVAL, (bx + 8.0, bz), false);
    set_progress(&mut runtime, theirs, 5000);
    // Player 1 comes to hold both (as with a city taken).
    let bevy = runtime.sim_world_mut().get_bevy_entity(theirs).unwrap();
    runtime
        .world_mut()
        .get_mut::<Owner>(bevy)
        .unwrap()
        .player_id = ME;
    step(&mut runtime, 2);
    // The one further along is kept.
    assert_eq!(all_of(&runtime, GARDENS), vec![(theirs, Some(ME), false)]);
    assert!(entity(&runtime, mine).is_none());
}

#[test]
fn a_finished_wonder_outside_any_city_goes_to_the_conqueror() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Capital);
    let spot = no_mans_land(&runtime, &bases[0], 0.0);
    let wonder = spawn_wonder(&mut runtime, GARDENS, ME, spot, true);
    take_the_capital(&mut runtime, &bases);
    until(&mut runtime, 20 * 70, |r| {
        me(r).status == PlayerStatus::Defeated
    });
    step(&mut runtime, 1);
    assert_eq!(entity(&runtime, wonder).unwrap().owner, Some(RIVAL));
}

#[test]
fn everyone_sees_a_finished_wonder() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Conquest);
    let spot = no_mans_land(&runtime, &bases[0], 10.0);
    let explored = |runtime: &mut SimRuntime| {
        runtime
            .world_mut()
            .resource::<Exploration>()
            .has_seen(RIVAL, spot.0 + 4.0, spot.1)
    };
    let site = spawn_wonder(&mut runtime, GARDENS, ME, spot, false);
    step(&mut runtime, 1);
    assert!(!explored(&mut runtime));
    let (_, total) = progress(&mut runtime, site);
    set_progress(&mut runtime, site, total - 1);
    crew(&mut runtime, ME, site, 1);
    step(&mut runtime, 2);
    assert!(explored(&mut runtime));
}

#[test]
fn tribute_pays_exactly_its_rate_up_to_storage() {
    let (mut runtime, layout) = rich_runtime(9);
    let (x, z) = layout.start;
    spawn_wonder(&mut runtime, COLOSSUS, ME, (x + 8.0, z), true);
    super::economy::set_stock(&mut runtime, ResourceType::Gold, 0);
    step(&mut runtime, 20 * 60);
    assert_eq!(me(&runtime).resources.gold, 40);
    assert_eq!(me(&runtime).income.gold, 40);
    let room = me(&runtime).storage.gold;
    super::economy::set_stock(&mut runtime, ResourceType::Gold, room - 5);
    step(&mut runtime, 20 * 60);
    assert_eq!(me(&runtime).resources.gold, room);
}

#[test]
fn the_great_wall_widens_borders_and_wears_down_intruders() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Conquest);
    let (x, z) = bases[0].start;
    let wall = |runtime: &mut SimRuntime| {
        spawn_wonder(runtime, BuildingType::GreatWall, ME, (x + 8.0, z), true)
    };
    // A citizen of player 2's standing in player 1's land.
    let spot = runtime.map().nearest_land(x - 6.0, z - 6.0, 4).unwrap();
    let intruder = spawn_unit_at(&mut runtime, UnitType::Citizen, RIVAL, spot);
    let worn = |runtime: &mut SimRuntime| {
        let before = hp(runtime, intruder).unwrap();
        step(runtime, 20 * 4);
        before - hp(runtime, intruder).unwrap()
    };
    step(&mut runtime, 20);
    let plain = worn(&mut runtime);
    assert!(plain > 0);
    wall(&mut runtime);
    step(&mut runtime, 20);
    let walled = worn(&mut runtime);
    assert_eq!(walled, plain * 3);
    assert_eq!(
        modifiers(&mut runtime, ME).border_radius(),
        BORDER_RADIUS + 5.0
    );
}

#[test]
fn population_wonders_raise_the_cap_while_held() {
    let (mut runtime, layout) = rich_runtime(10);
    let (x, z) = layout.start;
    let cap = me(&runtime).population_cap;
    spawn_wonder(
        &mut runtime,
        BuildingType::GreatPyramid,
        ME,
        (x + 8.0, z),
        true,
    );
    step(&mut runtime, 1);
    assert_eq!(me(&runtime).population_cap, cap + 40);
}

#[test]
fn the_terracotta_army_sends_out_soldiers_while_there_is_room() {
    let (mut runtime, layout) = rich_runtime(11);
    let (x, z) = layout.start;
    spawn_wonder(
        &mut runtime,
        BuildingType::TerracottaArmy,
        ME,
        (x + 8.0, z),
        true,
    );
    let infantry = |runtime: &SimRuntime| {
        snapshot(runtime)
            .entities
            .iter()
            .filter(|e| e.owner == Some(ME))
            .filter(|e| e.entity_type == EntityType::Unit(UnitType::Infantry))
            .count()
    };
    step(&mut runtime, 20 * 30);
    assert_eq!(infantry(&runtime), 1);
    // Room for just one more.
    let room = me(&runtime).population + 1;
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .population_cap = room;
    step(&mut runtime, 20 * 90);
    assert_eq!(infantry(&runtime), 2);
    assert_eq!(me(&runtime).population, room);
}

#[test]
fn the_great_library_and_hagia_sophia_count_among_the_modifiers() {
    let (mut runtime, layout) = rich_runtime(12);
    let (x, z) = layout.start;
    let before = modifiers(&mut runtime, ME);
    spawn_wonder(
        &mut runtime,
        BuildingType::GreatLibrary,
        ME,
        (x + 8.0, z),
        true,
    );
    spawn_wonder(
        &mut runtime,
        BuildingType::HagiaSophia,
        ME,
        (x - 8.0, z),
        true,
    );
    step(&mut runtime, 1);
    let after = modifiers(&mut runtime, ME);
    assert_eq!(after.research_discount(), before.research_discount() + 25);
    assert_eq!(after.tribute.knowledge, 20);
    assert_eq!(after.city_limit(), before.city_limit() + 2);
    assert_eq!(after.build_speed_bonus, before.build_speed_bonus + 30);
}

#[test]
fn wonder_races_replay_exactly() {
    let run = || {
        let (mut runtime, bases) = two_player_match(VictoryCondition::Conquest);
        let (ax, az) = bases[0].start;
        let (bx, bz) = bases[1].start;
        let a = spawn_wonder(
            &mut runtime,
            BuildingType::TerracottaArmy,
            ME,
            (ax + 8.0, az),
            false,
        );
        let b = spawn_wonder(
            &mut runtime,
            BuildingType::TerracottaArmy,
            RIVAL,
            (bx + 8.0, bz),
            false,
        );
        crew(&mut runtime, ME, a, 10);
        crew(&mut runtime, RIVAL, b, 8);
        step(&mut runtime, 20 * 300);
        runtime.capture_snapshot();
        (
            snapshot(&runtime).sim_digest,
            all_of(&runtime, BuildingType::TerracottaArmy),
        )
    };
    let first = run();
    assert_eq!(first, run());
    assert_eq!(first.1.len(), 1);
}
