//! Wonders: one of a kind in the world, raced for, and their bonuses.

use super::combat::{
    entity, hp, no_mans_land, order, squad, status, take_the_capital, two_player_match, until,
    RIVAL,
};
use super::economy::{
    build, find_site, me, rich_runtime, set_stock, snapshot, spawn_citizen, step, ME,
};
use super::{spawn_finished, spawn_site, spawn_unit_at};
use crate::components::{Assimilating, CitizenTask, Health, Owner, Task, UnderConstruction};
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

/// Play this match without requirements: for tests of everything else
/// about a wonder.
fn ask_nothing(runtime: &mut SimRuntime) {
    runtime.world_mut().insert_resource(Requirements(false));
}

/// A finished building of `kind` for `player`, put straight on the map.
fn stands(
    runtime: &mut SimRuntime,
    kind: BuildingType,
    player: PlayerId,
    at: (f32, f32),
) -> EntityId {
    let def = runtime.building_def(kind).unwrap().clone();
    let id = spawn_finished(runtime, &def, player, at);
    runtime.capture_snapshot();
    id
}

/// Order `kind` laid on a free site in player 1's capital, and count the
/// foundations of it there are after.
fn lay_in_the_capital(
    runtime: &mut SimRuntime,
    layout: &SkirmishLayout,
    kind: BuildingType,
) -> usize {
    let site = city_site(runtime, layout, kind);
    order(runtime, ME, build(&layout.citizens[..1], kind, site));
    all_of(runtime, kind).len()
}

/// A city site for `kind` near player 1's start.
fn city_site(runtime: &SimRuntime, layout: &SkirmishLayout, kind: BuildingType) -> (i32, i32) {
    find_site(runtime, layout, kind, |_, _| true)
}

#[test]
fn a_wonder_waits_for_its_age_and_each_player_lays_one() {
    let (mut runtime, layout) = rich_runtime(7);
    ask_nothing(&mut runtime);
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
    ask_nothing(&mut runtime);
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
    // Half built, and struck by player 1 (whose stores have room): razed,
    // it is still no loot.
    for resource in ResourceType::ALL {
        set_stock(&mut runtime, resource, 0);
    }
    let (_, their_total) = progress(&mut runtime, theirs);
    set_progress(&mut runtime, theirs, their_total / 2);
    let their_entity = runtime.sim_world_mut().get_bevy_entity(theirs).unwrap();
    runtime
        .world_mut()
        .entity_mut(their_entity)
        .insert(crate::components::LastHit(ME));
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
    assert_eq!(me(&runtime).looted, ResourceBundle::ZERO);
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
    assert_eq!(modifiers(&mut runtime, ME).tribute.gold, 80);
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
    assert_eq!(modifiers(&mut runtime, RIVAL).tribute.gold, 80);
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
fn a_finished_wonder_of_one_who_resigns_goes_to_the_nearest_rival_town() {
    let setup = SkirmishSetup {
        extra_humans: 2,
        victory: VictoryCondition::Conquest,
        ..SkirmishSetup::default()
    };
    let (mut runtime, bases) = SimRuntime::start_match(20, 4244, &setup);
    runtime.capture_snapshot();
    step(&mut runtime, 2);
    // Player 1's finished wonder stands nearer player 3's town center than
    // player 2's; their foundation of another is nearer nobody's.
    let third = PlayerId(3);
    let (tx, tz) = at_of(&runtime, bases[2].town_center);
    let near = runtime.map().nearest_land(tx + 9.0, tz, 8).expect("land");
    let wonder = spawn_wonder(&mut runtime, GARDENS, ME, near, true);
    let (mx, mz) = bases[0].start;
    let away = runtime.map().nearest_land(mx + 9.0, mz, 8).expect("land");
    let foundation = spawn_wonder(&mut runtime, COLOSSUS, ME, away, false);
    let cap_before = snapshot(&runtime)
        .players
        .iter()
        .find(|p| p.id == third)
        .unwrap()
        .population_cap;

    order(&mut runtime, ME, GameCommand::Resign);
    assert_eq!(status(&runtime, ME), PlayerStatus::Defeated);
    let kept = entity(&runtime, wonder).expect("a finished wonder is never lost");
    assert_eq!(kept.owner, Some(third));
    assert!(kept.assimilating.is_some(), "it settles in under its heir");
    assert!(entity(&runtime, foundation).is_none());
    let cap_after = snapshot(&runtime)
        .players
        .iter()
        .find(|p| p.id == third)
        .unwrap()
        .population_cap;
    let gardens = runtime.building_def(GARDENS).unwrap().population;
    assert_eq!(cap_after, cap_before + gardens);
}

fn at_of(runtime: &SimRuntime, id: EntityId) -> (f32, f32) {
    let [x, _, z] = entity(runtime, id).expect("still there").position;
    (x, z)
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
    super::without_goals(&mut runtime);
    let (x, z) = layout.start;
    spawn_wonder(&mut runtime, COLOSSUS, ME, (x + 8.0, z), true);
    super::economy::set_stock(&mut runtime, ResourceType::Gold, 0);
    step(&mut runtime, 20 * 60);
    assert_eq!(me(&runtime).resources.gold, 80);
    assert_eq!(me(&runtime).income.gold, 80);
    let room = me(&runtime).storage.gold;
    super::economy::set_stock(&mut runtime, ResourceType::Gold, room - 5);
    step(&mut runtime, 20 * 60);
    assert_eq!(me(&runtime).resources.gold, room);
}

#[test]
fn a_wonder_that_brings_in_gold_pays_its_price_back_within_a_match() {
    // Goods for goods, once it stands. A match is over within the hour, and
    // the Taj Mahal can't be begun before the Gunpowder Age.
    let defs = GameData::embedded().building_defs;
    for (wonder, minutes) in [(COLOSSUS, 20), (BuildingType::TajMahal, 30)] {
        let def = defs.for_type(wonder).expect("a definition");
        let gold = def.effects.iter().find_map(|effect| match effect {
            Effect::Tribute {
                resource: ResourceType::Gold,
                per_minute,
            } => Some(*per_minute),
            _ => None,
        });
        let gold = gold.expect("it brings in gold");
        let price = def.cost.total();
        assert!(price <= gold * minutes, "{}: {price} for {gold}", def.name);
    }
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

/// Set unit `id`'s hit points to half its maximum, and return the maximum.
fn wound(runtime: &mut SimRuntime, id: EntityId) -> u32 {
    let e = runtime.sim_world_mut().get_bevy_entity(id).unwrap();
    let mut health = runtime.world_mut().get_mut::<Health>(e).unwrap();
    health.current = health.max / 2;
    health.max
}

/// Hand building `id` to `player` outright, as if it had always been
/// theirs (no assimilating).
fn hand_over(runtime: &mut SimRuntime, id: EntityId, player: PlayerId) {
    let bevy = runtime.sim_world_mut().get_bevy_entity(id).unwrap();
    runtime
        .world_mut()
        .get_mut::<Owner>(bevy)
        .unwrap()
        .player_id = player;
}

#[test]
fn versailles_heals_wounded_units_at_home_faster_and_only_while_held() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Capital);
    let (sx, sz) = bases[0].start;
    let home = runtime.map().nearest_land(sx + 5.0, sz, 6).unwrap();
    let soldier = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, home);
    let outside = no_mans_land(&runtime, &bases[0], 0.0);
    let away = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, outside);
    let site = city_site(&runtime, &bases[0], BuildingType::Versailles);
    let palace = spawn_wonder(
        &mut runtime,
        BuildingType::Versailles,
        ME,
        (site.0 as f32, site.1 as f32),
        true,
    );
    let max = wound(&mut runtime, soldier);
    wound(&mut runtime, away);
    step(&mut runtime, 1);
    assert_eq!(modifiers(&mut runtime, ME).healing, 2);
    let start = hp(&runtime, soldier).unwrap();
    step(&mut runtime, 20 * 5);
    let per_second = systems::heal_per_second(max) + 2;
    assert_eq!(hp(&runtime, soldier), Some(start + 5 * per_second));
    // Outside its borders nothing heals, Versailles or not.
    assert_eq!(hp(&runtime, away), Some(max / 2));
    // Never past the maximum.
    step(&mut runtime, 20 * (max / per_second + 2));
    assert_eq!(hp(&runtime, soldier), Some(max));
    // Taken, it heals nobody while it settles in.
    take_the_capital(&mut runtime, &bases);
    assert!(entity(&runtime, palace).unwrap().assimilating.is_some());
    step(&mut runtime, 1);
    assert_eq!(modifiers(&mut runtime, ME).healing, 0);
    assert_eq!(modifiers(&mut runtime, RIVAL).healing, 0);
}

#[test]
fn the_statue_of_liberty_spares_its_holders_units_attrition_abroad() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Conquest);
    let (x, z) = bases[0].start;
    // Player 1 holds the Great Wall, which makes attrition worse on its land.
    spawn_wonder(
        &mut runtime,
        BuildingType::GreatWall,
        ME,
        (x + 8.0, z),
        true,
    );
    let spot = runtime.map().nearest_land(x - 6.0, z - 6.0, 4).unwrap();
    let intruder = spawn_unit_at(&mut runtime, UnitType::Citizen, RIVAL, spot);
    let worn = |runtime: &mut SimRuntime, id: EntityId| {
        let before = hp(runtime, id).unwrap();
        step(runtime, 20 * 4);
        before - hp(runtime, id).unwrap()
    };
    step(&mut runtime, 20);
    assert!(worn(&mut runtime, intruder) > 0);
    // Player 2 raises the Statue: their citizen takes none, even there.
    let (bx, bz) = bases[1].start;
    spawn_wonder(
        &mut runtime,
        BuildingType::StatueOfLiberty,
        RIVAL,
        (bx + 8.0, bz),
        true,
    );
    step(&mut runtime, 20);
    assert!(modifiers(&mut runtime, RIVAL).no_attrition);
    assert_eq!(worn(&mut runtime, intruder), 0);
    // Everyone else still does: a citizen of player 1's on player 2's land.
    let theirs = runtime.map().nearest_land(bx - 6.0, bz - 6.0, 4).unwrap();
    let mine = spawn_unit_at(&mut runtime, UnitType::Citizen, ME, theirs);
    step(&mut runtime, 20);
    assert_eq!(
        runtime.territory().owner_at(theirs.0, theirs.1),
        Some(RIVAL)
    );
    assert!(worn(&mut runtime, mine) > 0);
}

#[test]
fn the_cosmodrome_shows_its_holder_the_map_for_good() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Conquest);
    let seen = |runtime: &mut SimRuntime, player: PlayerId| {
        let exploration = runtime.world_mut().resource::<Exploration>();
        let total = exploration.of(player).map_or(0, |s| s.total());
        (exploration.seen_tiles(player), total)
    };
    let fingerprint =
        |runtime: &mut SimRuntime| runtime.world_mut().resource::<Exploration>().fingerprint();
    step(&mut runtime, 1);
    let (before, total) = seen(&mut runtime, ME);
    assert!(before < total);
    let rival_before = seen(&mut runtime, RIVAL).0;
    let (x, z) = bases[0].start;
    let site = spawn_wonder(
        &mut runtime,
        BuildingType::Cosmodrome,
        ME,
        (x + 8.0, z),
        true,
    );
    step(&mut runtime, 1);
    assert!(modifiers(&mut runtime, ME).reveals_map);
    assert_eq!(seen(&mut runtime, ME), (total, total));
    // Nobody else's record changes (beyond seeing the wonder itself).
    let rival_now = seen(&mut runtime, RIVAL).0;
    assert!(rival_now < total && rival_now >= rival_before);
    // From then on, the record stands still.
    let once = fingerprint(&mut runtime);
    step(&mut runtime, 20);
    let mine = |f: &[[u64; 3]]| f.iter().find(|e| e[0] == 1).copied();
    assert_eq!(mine(&once), mine(&fingerprint(&mut runtime)));
    // Lost, what was seen stays seen.
    hand_over(&mut runtime, site, RIVAL);
    step(&mut runtime, 2);
    assert!(!modifiers(&mut runtime, ME).reveals_map);
    assert_eq!(seen(&mut runtime, ME), (total, total));
    assert_eq!(seen(&mut runtime, RIVAL), (total, total));
}

/// `count` finished wonders for `player` in a row on nobody's land near
/// `layout`'s start: the wonders from `first` on in [`BuildingType::WONDERS`].
fn hold_wonders(
    runtime: &mut SimRuntime,
    layout: &SkirmishLayout,
    player: PlayerId,
    first: usize,
    count: usize,
) -> Vec<EntityId> {
    (0..count)
        .map(|i| {
            let spot = no_mans_land(runtime, layout, i as f32 * 5.0);
            spawn_wonder(
                runtime,
                BuildingType::WONDERS[first + i],
                player,
                spot,
                true,
            )
        })
        .collect()
}

#[test]
fn the_sixth_wonder_wins_a_wonders_match() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Wonders);
    let short = WONDERS_TO_WIN as usize - 1;
    hold_wonders(&mut runtime, &bases[0], ME, 0, short);
    step(&mut runtime, 40);
    assert_eq!(status(&runtime, ME), PlayerStatus::Playing);
    assert_eq!(status(&runtime, RIVAL), PlayerStatus::Playing);

    // The last one, a step from finished: it wins as it is finished.
    let spot = no_mans_land(&runtime, &bases[0], short as f32 * 5.0);
    let site = spawn_wonder(&mut runtime, BuildingType::WONDERS[short], ME, spot, false);
    let (_, total) = progress(&mut runtime, site);
    set_progress(&mut runtime, site, total - 1);
    step(&mut runtime, 1);
    assert_eq!(status(&runtime, ME), PlayerStatus::Playing);
    crew(&mut runtime, ME, site, 1);
    until(&mut runtime, 20, |r| {
        entity(r, site).is_some_and(|e| e.construction.is_none())
    });
    assert_eq!(status(&runtime, ME), PlayerStatus::Won);
    assert_eq!(status(&runtime, RIVAL), PlayerStatus::Defeated);
    // What the loser had is the winner's, as when a match is won any other
    // way.
    let rival_capital = snapshot(&runtime)
        .entities
        .iter()
        .find(|e| {
            e.entity_type == EntityType::Building(BuildingType::TownCenter) && e.owner != Some(ME)
        })
        .map(|e| e.id);
    assert_eq!(rival_capital, None);
}

#[test]
fn wonders_win_immediately_only_in_a_wonders_match() {
    for victory in VictoryCondition::ALL {
        if victory == VictoryCondition::Wonders {
            continue;
        }
        let (mut runtime, bases) = two_player_match(victory);
        hold_wonders(&mut runtime, &bases[0], ME, 0, WONDERS_TO_WIN as usize + 1);
        step(&mut runtime, 40);
        assert_eq!(status(&runtime, ME), PlayerStatus::Playing, "{victory:?}");
        assert_eq!(
            status(&runtime, RIVAL),
            PlayerStatus::Playing,
            "{victory:?}"
        );
    }
}

#[test]
fn a_wonder_taken_counts_towards_the_win_once_it_has_settled() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Wonders);
    let held = hold_wonders(&mut runtime, &bases[1], RIVAL, 0, WONDERS_TO_WIN as usize);
    // The last of them was player 1's until a moment ago.
    let taken = runtime
        .sim_world_mut()
        .get_bevy_entity(held[held.len() - 1])
        .unwrap();
    runtime.world_mut().entity_mut(taken).insert(Assimilating {
        ticks_left: 30,
        from: ME,
    });
    step(&mut runtime, 29);
    assert_eq!(status(&runtime, RIVAL), PlayerStatus::Playing);
    assert_eq!(status(&runtime, ME), PlayerStatus::Playing);
    step(&mut runtime, 1);
    assert_eq!(status(&runtime, RIVAL), PlayerStatus::Won);
    assert_eq!(status(&runtime, ME), PlayerStatus::Defeated);
}

#[test]
fn two_reaching_the_wonders_together_the_one_with_more_wins() {
    let enough = WONDERS_TO_WIN as usize;
    // Both with enough in the same tick: player 2 has one more.
    let (mut runtime, bases) = two_player_match(VictoryCondition::Wonders);
    hold_wonders(&mut runtime, &bases[0], ME, 0, enough);
    hold_wonders(&mut runtime, &bases[1], RIVAL, enough, enough + 1);
    step(&mut runtime, 1);
    assert_eq!(status(&runtime, RIVAL), PlayerStatus::Won);
    assert_eq!(status(&runtime, ME), PlayerStatus::Defeated);

    // As many each: the lower player id.
    let (mut runtime, bases) = two_player_match(VictoryCondition::Wonders);
    hold_wonders(&mut runtime, &bases[0], ME, 0, enough);
    hold_wonders(&mut runtime, &bases[1], RIVAL, enough, enough);
    step(&mut runtime, 1);
    assert_eq!(status(&runtime, ME), PlayerStatus::Won);
    assert_eq!(status(&runtime, RIVAL), PlayerStatus::Defeated);
}

#[test]
fn a_wonders_match_is_still_lost_with_the_last_city() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Wonders);
    // Player 1 is well ahead on wonders, and loses its only city.
    hold_wonders(&mut runtime, &bases[0], ME, 0, WONDERS_TO_WIN as usize - 1);
    take_the_capital(&mut runtime, &bases);
    assert_eq!(status(&runtime, ME), PlayerStatus::Playing);
    until(&mut runtime, 20 * 70, |r| {
        me(r).status == PlayerStatus::Defeated
    });
    assert_eq!(status(&runtime, RIVAL), PlayerStatus::Won);
}

#[test]
fn a_wonder_waits_for_what_it_requires() {
    let (mut runtime, layout) = rich_runtime(7);
    reach_age(&mut runtime, ME, "classical_age");
    let (sx, sz) = layout.start;
    // The Hanging Gardens ask for a granary and six farms. With neither:
    // no foundation, and nothing paid.
    let before = stock(&runtime, ME);
    assert_eq!(lay_in_the_capital(&mut runtime, &layout, GARDENS), 0);
    assert_eq!(stock(&runtime, ME), before);

    let granary = stands(
        &mut runtime,
        BuildingType::Granary,
        ME,
        (sx + 8.0, sz + 8.0),
    );
    for i in 0..5 {
        let at = (sx - 8.0 + 3.0 * i as f32, sz - 9.0);
        stands(&mut runtime, BuildingType::Farm, ME, at);
    }
    assert_eq!(lay_in_the_capital(&mut runtime, &layout, GARDENS), 0);
    // A sixth farm still going up is not a farm yet, and a rival's is not
    // the player's.
    let farm = runtime.building_def(BuildingType::Farm).unwrap().clone();
    spawn_site(&mut runtime, &farm, ME, (sx - 9.0, sz + 6.0));
    stands(
        &mut runtime,
        BuildingType::Farm,
        RIVAL,
        (sx - 9.0, sz + 9.0),
    );
    assert_eq!(lay_in_the_capital(&mut runtime, &layout, GARDENS), 0);
    stands(&mut runtime, BuildingType::Farm, ME, (sx - 9.0, sz + 2.0));
    assert_eq!(lay_in_the_capital(&mut runtime, &layout, GARDENS), 1);
    let cost = runtime.building_def(GARDENS).unwrap().cost;
    assert_eq!(stock(&runtime, ME).food, before.food - cost.food);

    // It was asked once, when the foundation was laid: the granary gone,
    // the foundation stays and can be built.
    let (site, ..) = all_of(&runtime, GARDENS)[0];
    let fallen = runtime.sim_world_mut().get_bevy_entity(granary).unwrap();
    runtime
        .world_mut()
        .get_mut::<Health>(fallen)
        .unwrap()
        .current = 0;
    step(&mut runtime, 2);
    assert!(entity(&runtime, granary).is_none());
    crew(&mut runtime, ME, site, 2);
    let (start, _) = progress(&mut runtime, site);
    step(&mut runtime, 5);
    assert!(progress(&mut runtime, site).0 > start);
}

#[test]
fn a_building_in_two_cities_is_asked_of_two_cities() {
    const LIBRARY: BuildingType = BuildingType::Library;
    const GREAT_LIBRARY: BuildingType = BuildingType::GreatLibrary;
    let mut runtime = SimRuntime::init_with_map(20, 7, MapKind::Open);
    let layout = runtime.bootstrap_skirmish();
    give(&mut runtime, ME, 50_000);
    reach_age(&mut runtime, ME, "classical_age");
    let (sx, sz) = layout.start;
    // Two libraries in the capital are one city with a library.
    stands(&mut runtime, LIBRARY, ME, (sx + 8.0, sz + 8.0));
    stands(&mut runtime, LIBRARY, ME, (sx - 8.0, sz + 8.0));
    assert_eq!(lay_in_the_capital(&mut runtime, &layout, GREAT_LIBRARY), 0);

    // A second city, and a library there that was just taken with it and
    // has not settled: not yet.
    let second = (sx + 40.0, sz);
    stands(&mut runtime, BuildingType::TownCenter, ME, second);
    step(&mut runtime, 1);
    let taken = stands(&mut runtime, LIBRARY, ME, (second.0 + 8.0, second.1 + 8.0));
    let settling = runtime.sim_world_mut().get_bevy_entity(taken).unwrap();
    runtime
        .world_mut()
        .entity_mut(settling)
        .insert(Assimilating {
            ticks_left: 600,
            from: RIVAL,
        });
    assert_eq!(lay_in_the_capital(&mut runtime, &layout, GREAT_LIBRARY), 0);
    runtime
        .world_mut()
        .entity_mut(settling)
        .remove::<Assimilating>();
    assert_eq!(lay_in_the_capital(&mut runtime, &layout, GREAT_LIBRARY), 1);
}

#[test]
fn the_terracotta_army_asks_for_an_army() {
    const ARMY: BuildingType = BuildingType::TerracottaArmy;
    let (mut runtime, layout) = rich_runtime(7);
    give(&mut runtime, ME, 50_000);
    reach_age(&mut runtime, ME, "medieval_age");
    let muster = (layout.start.0 - 10.0, layout.start.1 - 10.0);
    // Nineteen soldiers, and citizens and a scout who are none.
    squad(&mut runtime, UnitType::Infantry, ME, muster, 12);
    squad(&mut runtime, UnitType::Archer, ME, muster, 7);
    squad(&mut runtime, UnitType::Scout, ME, muster, 1);
    let abroad = no_mans_land(&runtime, &layout, 0.0);
    squad(&mut runtime, UnitType::Infantry, RIVAL, abroad, 5);
    runtime.capture_snapshot();
    assert_eq!(lay_in_the_capital(&mut runtime, &layout, ARMY), 0);
    squad(&mut runtime, UnitType::Cavalry, ME, muster, 1);
    runtime.capture_snapshot();
    assert_eq!(lay_in_the_capital(&mut runtime, &layout, ARMY), 1);
}

#[test]
fn a_match_set_up_without_requirements_asks_for_nothing() {
    let start = |requirements| {
        let setup = SkirmishSetup {
            requirements,
            ..SkirmishSetup::default()
        };
        let (mut runtime, bases) = SimRuntime::start_match(20, 7, &setup);
        give(&mut runtime, ME, 50_000);
        reach_age(&mut runtime, ME, "classical_age");
        let layout = bases.into_iter().next().expect("player 1's base");
        lay_in_the_capital(&mut runtime, &layout, GARDENS)
    };
    assert_eq!(start(true), 0);
    assert_eq!(start(false), 1);
}
