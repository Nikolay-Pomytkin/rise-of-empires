//! Fighting, capture, and winning and losing a match.

use super::economy::{
    command, find_site, finish_at_nearest_site, me, resources, rich_runtime, set_stock, snapshot,
    step, ME,
};
use super::{spawn_finished, spawn_unit_at, with_usual_rivals};
use crate::components::LastHit;
use crate::*;
use shared::*;

pub(super) const RIVAL: PlayerId = PlayerId::PLAYER_2;

pub(super) fn entity(runtime: &SimRuntime, id: EntityId) -> Option<&EntitySnapshot> {
    snapshot(runtime).entities.iter().find(|e| e.id == id)
}

pub(super) fn hp(runtime: &SimRuntime, id: EntityId) -> Option<u32> {
    entity(runtime, id).and_then(|e| e.health).map(|(hp, _)| hp)
}

pub(super) fn at(runtime: &SimRuntime, id: EntityId) -> (f32, f32) {
    let [x, _, z] = entity(runtime, id).expect("still there").position;
    (x, z)
}

pub(super) fn status(runtime: &SimRuntime, player: PlayerId) -> PlayerStatus {
    snapshot(runtime)
        .players
        .iter()
        .find(|p| p.id == player)
        .expect("a player")
        .status
}

pub(super) fn order(runtime: &mut SimRuntime, player: PlayerId, order: GameCommand) {
    let tick = runtime.current_tick();
    let mut stamped = command(tick + 1, tick, order);
    stamped.player_id = player;
    runtime.enqueue_commands(vec![stamped]);
    step(runtime, 1);
}

/// Step until `done` (checked after each tick), at most `limit` ticks.
#[track_caller]
pub(super) fn until(runtime: &mut SimRuntime, limit: u32, done: impl Fn(&SimRuntime) -> bool) {
    for _ in 0..limit {
        step(runtime, 1);
        if done(runtime) {
            return;
        }
    }
    panic!("not done in {limit} ticks");
}

/// Open land well outside player 1's borders, `dx` tiles along a straight
/// run of land that nobody owns.
pub(super) fn no_mans_land(runtime: &SimRuntime, layout: &SkirmishLayout, dx: f32) -> (f32, f32) {
    let (sx, sz) = layout.start;
    let open = |x: f32, z: f32| {
        runtime.map().is_land(x, z) && runtime.territory().owner_at(x, z).is_none()
    };
    for reach in (0..30).map(|step| BORDER_RADIUS + 6.0 + step as f32 * 2.0) {
        for (ux, uz) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let (x, z) = (sx + ux * reach, sz + uz * reach);
            // Thirty tiles of open land along the run, and either side.
            let clear = (0..=30).all(|t| {
                let (px, pz) = (x + uz * t as f32, z + ux * t as f32);
                (-3..=3).all(|side| open(px + ux * side as f32, pz + uz * side as f32))
            });
            if clear {
                return (x + uz * dx, z + ux * dx);
            }
        }
    }
    panic!("no open land near the start");
}

/// A match between two humans, each with a base: player 1 and player 2.
pub(super) fn two_player_match(victory: VictoryCondition) -> (SimRuntime, Vec<SkirmishLayout>) {
    let setup = SkirmishSetup {
        extra_humans: 1,
        victory,
        // The tests know the land this seed gives without.
        fair_starts: false,
        geography: shared::Geography::Original,
        ..SkirmishSetup::default()
    };
    let (mut runtime, bases) = SimRuntime::start_match(20, 4242, &setup);
    runtime.capture_snapshot();
    (runtime, bases)
}

/// `count` of `unit` for `player` in a ring around `centre`.
pub(super) fn squad(
    runtime: &mut SimRuntime,
    unit: UnitType,
    player: PlayerId,
    centre: (f32, f32),
    count: usize,
) -> Vec<EntityId> {
    (0..count)
        .map(|i| {
            let angle = i as f32 / count as f32 * std::f32::consts::TAU;
            let spot = runtime
                .map()
                .nearest_land(
                    centre.0 + 4.0 * angle.cos(),
                    centre.1 + 4.0 * angle.sin(),
                    6,
                )
                .expect("land");
            spawn_unit_at(runtime, unit, player, spot)
        })
        .collect()
}

#[test]
fn two_soldiers_fight_until_one_falls() {
    let (mut runtime, layout) = rich_runtime(31);
    let spot = no_mans_land(&runtime, &layout, 0.0);
    let mine = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, spot);
    let theirs = spawn_unit_at(
        &mut runtime,
        UnitType::Infantry,
        RIVAL,
        (spot.0 + 3.0, spot.1),
    );
    // Equals strike together and fall together: one of them is hurt.
    let hurt = runtime.sim_world_mut().get_bevy_entity(theirs).unwrap();
    runtime.world_mut().get_mut::<Health>(hurt).unwrap().current = 40;
    step(&mut runtime, 1);
    // Idle soldiers take on an enemy they can see.
    let fighting = |runtime: &SimRuntime, id| entity(runtime, id).and_then(|e| e.combat);
    until(&mut runtime, 100, |r| {
        fighting(r, mine).is_some_and(|c| c.in_range) && fighting(r, theirs).is_some()
    });
    until(&mut runtime, 20 * 60, |r| {
        entity(r, mine).is_none() || entity(r, theirs).is_none()
    });
    let survivor = mine;
    let (left, max) = entity(&runtime, survivor)
        .expect("the whole one wins")
        .health
        .unwrap();
    assert!(left < max, "the survivor was hurt");
    // With nothing left to fight it stands down.
    step(&mut runtime, 1);
    assert_eq!(fighting(&runtime, survivor), None);
}

/// Whether `a` beats `b` one on one in open country.
fn beats(a: UnitType, b: UnitType) -> bool {
    let (mut runtime, layout) = rich_runtime(32);
    let spot = no_mans_land(&runtime, &layout, 0.0);
    let one = spawn_unit_at(&mut runtime, a, ME, spot);
    let other = spawn_unit_at(&mut runtime, b, RIVAL, (spot.0 + 3.0, spot.1));
    until(&mut runtime, 20 * 120, |r| {
        entity(r, one).is_none() || entity(r, other).is_none()
    });
    entity(&runtime, one).is_some()
}

#[test]
fn each_unit_has_its_counter() {
    // Spears stop horses; horses ride down archers.
    assert!(beats(UnitType::Infantry, UnitType::Cavalry));
    assert!(!beats(UnitType::Cavalry, UnitType::Infantry));
    assert!(beats(UnitType::Cavalry, UnitType::Archer));
    assert!(!beats(UnitType::Archer, UnitType::Cavalry));
    // A citizen is no match for a soldier.
    assert!(beats(UnitType::Infantry, UnitType::Citizen));
}

#[test]
fn archers_shoot_from_a_distance() {
    let (mut runtime, layout) = rich_runtime(33);
    let spot = no_mans_land(&runtime, &layout, 0.0);
    let archer = spawn_unit_at(&mut runtime, UnitType::Archer, ME, spot);
    // A scout can't fight back, and it stands still.
    let scout = spawn_unit_at(&mut runtime, UnitType::Scout, RIVAL, (spot.0 + 4.5, spot.1));
    order(
        &mut runtime,
        ME,
        GameCommand::Attack {
            entities: vec![archer],
            target: scout,
        },
    );
    let full = hp(&runtime, scout).unwrap();
    until(&mut runtime, 60, |r| hp(r, scout) < Some(full));
    // It didn't have to walk up: it was already within range.
    let (ax, az) = at(&runtime, archer);
    assert!(shared::distance(ax, az, spot.0, spot.1) < 0.01);
    until(&mut runtime, 20 * 60, |r| entity(r, scout).is_none());
}

#[test]
fn a_plain_move_walks_past_enemies_and_an_attack_move_fights() {
    let (mut runtime, layout) = rich_runtime(34);
    let start = no_mans_land(&runtime, &layout, 0.0);
    let goal = no_mans_land(&runtime, &layout, 24.0);
    let mine = spawn_unit_at(&mut runtime, UnitType::Cavalry, ME, start);
    // A scout halfway, out of sight from either end.
    let middle = ((start.0 + goal.0) / 2.0, start.1 + 1.5);
    let scout = spawn_unit_at(&mut runtime, UnitType::Scout, RIVAL, middle);
    order(
        &mut runtime,
        ME,
        GameCommand::Move {
            entities: vec![mine],
            target_x: goal.0,
            target_z: goal.1,
            facing: None,
        },
    );
    until(&mut runtime, 20 * 20, |r| {
        let (x, z) = at(r, mine);
        shared::distance(x, z, goal.0, goal.1) < 0.5
    });
    assert_eq!(
        hp(&runtime, scout),
        entity(&runtime, scout).unwrap().health.map(|h| h.1)
    );

    // Back the other way, this time ready to fight.
    order(
        &mut runtime,
        ME,
        GameCommand::AttackMove {
            entities: vec![mine],
            target_x: start.0,
            target_z: start.1,
        },
    );
    until(&mut runtime, 20 * 30, |r| entity(r, scout).is_none());
    // Then it carries on to where it was sent.
    until(&mut runtime, 20 * 20, |r| {
        let (x, z) = at(r, mine);
        shared::distance(x, z, start.0, start.1) < 1.0
    });
}

#[test]
fn a_citizen_strikes_back_then_goes_back_to_work() {
    let (mut runtime, layout) = rich_runtime(35);
    let (_, farm) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Farm);
    let worker = layout.citizens[0];
    order(
        &mut runtime,
        ME,
        GameCommand::Work {
            entities: vec![worker],
            building: farm,
        },
    );
    let working = |r: &SimRuntime| {
        entity(r, worker)
            .and_then(|e| e.citizen.as_ref())
            .is_some_and(|c| c.activity == CitizenActivity::Working)
    };
    until(&mut runtime, 20 * 30, working);

    // A rival citizen, hurt already, comes for it.
    let (x, z) = at(&runtime, worker);
    let raider = spawn_unit_at(&mut runtime, UnitType::Citizen, RIVAL, (x + 2.0, z));
    let raider_entity = runtime.sim_world_mut().get_bevy_entity(raider).unwrap();
    runtime
        .world_mut()
        .get_mut::<Health>(raider_entity)
        .unwrap()
        .current = 3;
    order(
        &mut runtime,
        RIVAL,
        GameCommand::Attack {
            entities: vec![raider],
            target: worker,
        },
    );
    until(&mut runtime, 20 * 10, |r| {
        entity(r, worker).and_then(|e| e.combat).map(|c| c.target) == Some(raider)
    });
    until(&mut runtime, 20 * 10, |r| entity(r, raider).is_none());
    // The fight over, it goes back to the farm.
    until(&mut runtime, 20 * 20, working);
    let citizen = entity(&runtime, worker).unwrap().citizen.clone().unwrap();
    assert_eq!(citizen.building, Some(farm));
}

#[test]
fn a_destroyed_building_is_gone_and_its_queue_with_it() {
    let (mut runtime, layout) = rich_runtime(36);
    let (_, barracks) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Barracks);
    for _ in 0..2 {
        order(
            &mut runtime,
            ME,
            GameCommand::QueueUnit {
                building: barracks,
                unit_type: UnitType::Infantry,
            },
        );
    }
    let ordered = |r: &SimRuntime| snapshot(r).players[0].ordered(UnitType::Infantry);
    assert_eq!(ordered(&runtime), 2);
    // Nearly down already, so it falls before anything is trained.
    let barracks_entity = runtime.sim_world_mut().get_bevy_entity(barracks).unwrap();
    runtime
        .world_mut()
        .get_mut::<Health>(barracks_entity)
        .unwrap()
        .current = 40;
    let place = at(&runtime, barracks);
    let raiders = squad(&mut runtime, UnitType::Infantry, RIVAL, place, 8);
    order(
        &mut runtime,
        RIVAL,
        GameCommand::Attack {
            entities: raiders,
            target: barracks,
        },
    );
    until(&mut runtime, 20 * 5, |r| entity(r, barracks).is_none());
    // The units in its queue were never made, so their price comes down
    // again.
    assert_eq!(ordered(&runtime), 0);
}

#[test]
fn citizens_repair_a_damaged_building() {
    let (mut runtime, layout) = rich_runtime(37);
    let (_, barracks) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Barracks);
    let entity_of = runtime.sim_world_mut().get_bevy_entity(barracks).unwrap();
    runtime
        .world_mut()
        .get_mut::<Health>(entity_of)
        .unwrap()
        .current = 500;
    order(
        &mut runtime,
        ME,
        GameCommand::Work {
            entities: layout.citizens.clone(),
            building: barracks,
        },
    );
    until(&mut runtime, 20 * 60, |r| {
        entity(r, barracks)
            .and_then(|e| e.health)
            .is_some_and(|(hp, max)| hp == max)
    });
    // Mended, they have nothing more to do there.
    step(&mut runtime, 2);
    for citizen in &layout.citizens {
        let state = entity(&runtime, *citizen).unwrap().citizen.clone().unwrap();
        assert_eq!(state.activity, CitizenActivity::Idle);
    }
}

#[test]
fn mending_a_workplace_pays_no_first_load() {
    let (mut runtime, layout) = rich_runtime(38);
    let (_, camp) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::LumberCamp);
    let entity_of = runtime.sim_world_mut().get_bevy_entity(camp).unwrap();
    runtime
        .world_mut()
        .get_mut::<Health>(entity_of)
        .unwrap()
        .current = 100;
    set_stock(&mut runtime, ResourceType::Wood, 0);
    order(
        &mut runtime,
        ME,
        GameCommand::Work {
            entities: layout.citizens.clone(),
            building: camp,
        },
    );
    let wood = |r: &SimRuntime| {
        snapshot(r)
            .players
            .iter()
            .find(|p| p.id == ME)
            .unwrap()
            .resources
            .get(ResourceType::Wood)
    };
    until(&mut runtime, 20 * 120, |r| {
        entity(r, camp)
            .and_then(|e| e.health)
            .is_some_and(|(hp, max)| hp == max)
    });
    // Nobody was cutting wood while they mended it, and mending it is not
    // finishing it: no load of wood came with it.
    assert_eq!(wood(&runtime), 0);
}

/// Take `city` from whoever holds it with a big enough army of player 2's.
fn take(runtime: &mut SimRuntime, city: EntityId) -> Vec<EntityId> {
    let army = squad(runtime, UnitType::Infantry, RIVAL, at(runtime, city), 20);
    order(
        runtime,
        RIVAL,
        GameCommand::Attack {
            entities: army.clone(),
            target: city,
        },
    );
    until(runtime, 20 * 60, |r| {
        entity(r, city).and_then(|e| e.owner) == Some(RIVAL)
    });
    army
}

/// Take player 1's capital with a big enough army of player 2's.
pub(super) fn take_the_capital(
    runtime: &mut SimRuntime,
    bases: &[SkirmishLayout],
) -> Vec<EntityId> {
    let capital = bases[0].town_center;
    let army = squad(runtime, UnitType::Infantry, RIVAL, bases[0].start, 20);
    order(
        runtime,
        RIVAL,
        GameCommand::Attack {
            entities: army.clone(),
            target: capital,
        },
    );
    until(runtime, 20 * 60, |r| {
        entity(r, capital).and_then(|e| e.owner) == Some(RIVAL)
    });
    army
}

#[test]
fn a_city_taken_changes_hands_with_its_land_and_assimilates() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Capital);
    let capital = bases[0].town_center;
    // A barracks of player 1's in the capital goes with it.
    let (_, barracks) = finish_at_nearest_site(&mut runtime, &bases[0], BuildingType::Barracks);
    take_the_capital(&mut runtime, &bases);

    let town = entity(&runtime, capital).unwrap();
    let (left, max) = town.health.unwrap();
    assert_eq!(left, max / 3);
    assert!(town.assimilating.is_some());
    assert_eq!(entity(&runtime, barracks).unwrap().owner, Some(RIVAL));
    step(&mut runtime, 1);
    let (x, z) = bases[0].start;
    assert_eq!(runtime.territory().owner_at(x, z), Some(RIVAL));

    // While it settles in it trains nothing.
    order(
        &mut runtime,
        RIVAL,
        GameCommand::QueueUnit {
            building: capital,
            unit_type: UnitType::Citizen,
        },
    );
    let queue = entity(&runtime, capital)
        .unwrap()
        .production_queue
        .clone()
        .unwrap();
    assert!(queue.items.is_empty());
    assert_eq!(status(&runtime, ME), PlayerStatus::Playing);

    // A minute on, it has settled: player 1 has lost their capital and the
    // match, and player 2 has won.
    until(&mut runtime, 20 * 61, |r| {
        entity(r, capital).unwrap().assimilating.is_none()
    });
    step(&mut runtime, 1);
    assert_eq!(status(&runtime, ME), PlayerStatus::Defeated);
    assert_eq!(status(&runtime, RIVAL), PlayerStatus::Won);
    assert!(snapshot(&runtime)
        .entities
        .iter()
        .all(|e| e.owner != Some(ME)));
    order(
        &mut runtime,
        RIVAL,
        GameCommand::QueueUnit {
            building: capital,
            unit_type: UnitType::Citizen,
        },
    );
    let queue = entity(&runtime, capital)
        .unwrap()
        .production_queue
        .clone()
        .unwrap();
    assert_eq!(queue.items.len(), 1);
}

#[test]
fn a_capital_taken_back_in_time_saves_its_owner() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Capital);
    let capital = bases[0].town_center;
    let raiders = take_the_capital(&mut runtime, &bases);
    // The raiders are called away, and player 1 comes back in force.
    let (rx, rz) = bases[1].start;
    order(
        &mut runtime,
        RIVAL,
        GameCommand::Move {
            entities: raiders,
            target_x: rx,
            target_z: rz,
            facing: None,
        },
    );
    let army = squad(&mut runtime, UnitType::Infantry, ME, bases[0].start, 20);
    order(
        &mut runtime,
        ME,
        GameCommand::Attack {
            entities: army,
            target: capital,
        },
    );
    until(&mut runtime, 20 * 55, |r| {
        entity(r, capital).and_then(|e| e.owner) == Some(ME)
    });
    step(&mut runtime, 20 * 65);
    assert_eq!(status(&runtime, ME), PlayerStatus::Playing);
    assert_eq!(status(&runtime, RIVAL), PlayerStatus::Playing);
}

#[test]
fn in_a_conquest_one_city_left_keeps_a_player_in() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Conquest);
    // A second city for player 1, far from the first.
    let town = runtime
        .building_def(BuildingType::TownCenter)
        .unwrap()
        .clone();
    let (sx, sz) = bases[0].start;
    let away = runtime
        .map()
        .nearest_land(sx - 2.0 * BORDER_RADIUS, sz, 10)
        .expect("land for a second city");
    spawn_finished(&mut runtime, &town, ME, away);
    step(&mut runtime, 1);
    take_the_capital(&mut runtime, &bases);
    step(&mut runtime, 20 * 62);
    assert_eq!(status(&runtime, ME), PlayerStatus::Playing);
    assert_eq!(status(&runtime, RIVAL), PlayerStatus::Playing);
}

#[test]
fn a_city_settling_doesnt_put_out_a_player_who_can_still_take_one_back() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Conquest);
    let town = runtime
        .building_def(BuildingType::TownCenter)
        .unwrap()
        .clone();
    let (sx, sz) = bases[0].start;
    let away = runtime
        .map()
        .nearest_land(sx - 2.0 * BORDER_RADIUS, sz, 10)
        .expect("land for a second city");
    let second = spawn_finished(&mut runtime, &town, ME, away);
    step(&mut runtime, 1);
    // Player 1 loses the second city, then the capital.
    take(&mut runtime, second);
    let capital = bases[0].town_center;
    take(&mut runtime, capital);
    // When the second has settled, player 1 holds no city, but the capital
    // is still theirs to take back.
    until(&mut runtime, 20 * 61, |r| {
        entity(r, second).unwrap().assimilating.is_none()
    });
    step(&mut runtime, 1);
    assert!(entity(&runtime, capital).unwrap().assimilating.is_some());
    assert_eq!(status(&runtime, ME), PlayerStatus::Playing);
    // Once the capital has settled too, they are out.
    until(&mut runtime, 20 * 61, |r| {
        entity(r, capital).unwrap().assimilating.is_none()
    });
    step(&mut runtime, 1);
    assert_eq!(status(&runtime, ME), PlayerStatus::Defeated);
}

#[test]
fn every_match_keeps_land_shares() {
    // The history's figures read them in any match.
    for victory in VictoryCondition::ALL {
        let (mut runtime, _) = two_player_match(victory);
        step(&mut runtime, 21);
        for player in &snapshot(&runtime).players {
            assert!(player.land_share > 0, "{victory:?}: player {}", player.id.0);
            assert!(player.land_share < TERRITORY_WIN_PERMILLE);
        }
    }
}

fn player_of(runtime: &SimRuntime, player: PlayerId) -> PlayerSnapshot {
    snapshot(runtime)
        .players
        .iter()
        .find(|p| p.id == player)
        .cloned()
        .expect("a player")
}

#[test]
fn a_player_who_resigns_leaves_the_map_and_the_last_one_standing_wins() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Conquest);
    step(&mut runtime, 21);
    let (sx, sz) = bases[0].start;
    assert_eq!(runtime.territory().owner_at(sx, sz), Some(ME));
    let rivals_before = snapshot(&runtime)
        .entities
        .iter()
        .filter(|e| e.owner == Some(RIVAL))
        .count();

    order(&mut runtime, ME, GameCommand::Resign);
    // Out at once, by their own hand, and the rival is the last one left.
    let resigned = player_of(&runtime, ME);
    assert_eq!(resigned.status, PlayerStatus::Defeated);
    assert!(resigned.resigned);
    assert_eq!(resigned.population, 0);
    assert_eq!(status(&runtime, RIVAL), PlayerStatus::Won);
    assert!(!player_of(&runtime, RIVAL).resigned);
    // Nothing of theirs is left, and nobody inherited it.
    let world = snapshot(&runtime);
    assert!(world.entities.iter().all(|e| e.owner != Some(ME)));
    let rivals_after = world
        .entities
        .iter()
        .filter(|e| e.owner == Some(RIVAL))
        .count();
    assert_eq!(rivals_after, rivals_before);
    // Their land is free again.
    step(&mut runtime, 2);
    assert_eq!(runtime.territory().owner_at(sx, sz), None);

    // Their orders count no more: a second resignation changes nothing.
    order(&mut runtime, ME, GameCommand::Resign);
    assert_eq!(player_of(&runtime, ME).status, PlayerStatus::Defeated);
    assert_eq!(status(&runtime, RIVAL), PlayerStatus::Won);
}

#[test]
fn with_three_in_the_match_one_resigning_ends_nothing() {
    let setup = SkirmishSetup {
        extra_humans: 2,
        victory: VictoryCondition::Conquest,
        ..SkirmishSetup::default()
    };
    let (mut runtime, _) = SimRuntime::start_match(20, 4243, &setup);
    runtime.capture_snapshot();
    step(&mut runtime, 5);
    order(&mut runtime, RIVAL, GameCommand::Resign);
    assert_eq!(status(&runtime, RIVAL), PlayerStatus::Defeated);
    assert_eq!(status(&runtime, ME), PlayerStatus::Playing);
    assert_eq!(status(&runtime, PlayerId(3)), PlayerStatus::Playing);
    // A resignation is an order like any other: it replays exactly.
    step(&mut runtime, 40);
    assert!(snapshot(&runtime)
        .entities
        .iter()
        .all(|e| e.owner != Some(RIVAL)));
}

#[test]
fn a_siege_factory_builds_catapults_and_trebuchets() {
    let (mut runtime, layout) = rich_runtime(39);
    let (_, factory) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::SiegeFactory);
    let before = me(&runtime).population;
    for unit_type in [UnitType::Catapult, UnitType::Trebuchet] {
        order(
            &mut runtime,
            ME,
            GameCommand::QueueUnit {
                building: factory,
                unit_type,
            },
        );
    }
    let catapult = runtime.unit_def(UnitType::Catapult).unwrap().clone();
    let trebuchet = runtime.unit_def(UnitType::Trebuchet).unwrap().clone();
    step(
        &mut runtime,
        catapult.train_time_ticks + trebuchet.train_time_ticks + 4,
    );
    let made = |unit_type| {
        snapshot(&runtime)
            .entities
            .iter()
            .filter(|e| e.owner == Some(ME) && e.entity_type == EntityType::Unit(unit_type))
            .count()
    };
    assert_eq!(made(UnitType::Catapult), 1);
    assert_eq!(made(UnitType::Trebuchet), 1);
    assert_eq!(
        me(&runtime).population,
        before + catapult.population + trebuchet.population
    );

    // A barracks builds none.
    let (_, barracks) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Barracks);
    let (ordered, stock) = (
        me(&runtime).ordered(UnitType::Catapult),
        me(&runtime).resources,
    );
    order(
        &mut runtime,
        ME,
        GameCommand::QueueUnit {
            building: barracks,
            unit_type: UnitType::Catapult,
        },
    );
    assert_eq!(me(&runtime).ordered(UnitType::Catapult), ordered);
    assert_eq!(me(&runtime).resources, stock);
}

#[test]
fn a_catapult_batters_buildings_from_afar_and_barely_scratches_people() {
    let (mut runtime, layout) = rich_runtime(38);
    let def = runtime
        .building_def(BuildingType::Barracks)
        .unwrap()
        .clone();
    let site = no_mans_land(&runtime, &layout, 0.0);
    let barracks = spawn_finished(&mut runtime, &def, RIVAL, site);
    // Six tiles off its wall: within reach, so it shoots from where it is.
    let from = no_mans_land(&runtime, &layout, def.footprint as f32 / 2.0 + 6.0);
    let catapult = spawn_unit_at(&mut runtime, UnitType::Catapult, ME, from);
    runtime.capture_snapshot();
    order(
        &mut runtime,
        ME,
        GameCommand::Attack {
            entities: vec![catapult],
            target: barracks,
        },
    );
    let full = hp(&runtime, barracks).unwrap();
    until(&mut runtime, 20 * 10, |r| hp(r, barracks) < Some(full));
    let on_a_wall = full - hp(&runtime, barracks).unwrap();
    let (x, z) = at(&runtime, catapult);
    assert!(shared::distance(x, z, from.0, from.1) < 0.01);
    // A barracks falls to one catapult in a couple of minutes.
    until(&mut runtime, 20 * 150, |r| entity(r, barracks).is_none());

    // The same stones hardly hurt a person.
    let near = no_mans_land(&runtime, &layout, def.footprint as f32 / 2.0 + 1.0);
    let scout = spawn_unit_at(&mut runtime, UnitType::Scout, RIVAL, near);
    runtime.capture_snapshot();
    order(
        &mut runtime,
        ME,
        GameCommand::Attack {
            entities: vec![catapult],
            target: scout,
        },
    );
    let whole = hp(&runtime, scout).unwrap();
    until(&mut runtime, 20 * 10, |r| hp(r, scout) < Some(whole));
    let on_a_scout = whole - hp(&runtime, scout).unwrap();
    assert!(
        on_a_scout * 4 < on_a_wall,
        "{on_a_scout} to a scout, {on_a_wall} to a wall"
    );
}

#[test]
fn fights_replay_exactly() {
    let run = || {
        let (mut runtime, bases) = two_player_match(VictoryCondition::Capital);
        take_the_capital(&mut runtime, &bases);
        step(&mut runtime, 200);
        snapshot(&runtime).compute_hash()
    };
    assert_eq!(run(), run());
}

#[test]
fn computer_opponents_go_to_war_the_same_way_every_time() {
    let run = || {
        let setup = SkirmishSetup {
            map: MapKind::Open,
            ..SkirmishSetup::against_ai(3, AiDifficulty::Hard)
        };
        let (mut runtime, _) = SimRuntime::start_match(20, 7, &with_usual_rivals(setup));
        let mut hashes = Vec::new();
        for _ in 0..20 {
            step(&mut runtime, 1000);
            runtime.capture_snapshot();
            hashes.push(snapshot(&runtime).compute_hash());
        }
        (hashes, snapshot(&runtime).clone())
    };
    let (first, end) = run();
    let (second, _) = run();
    assert_eq!(first, second);
    // Sixteen minutes in, player 1 (who did nothing) has been attacked. The
    // first wave comes between minute 12 and 14 in nearly every match of
    // this kind, and in this one half a minute before minute 16.
    let fought = end
        .entities
        .iter()
        .any(|e| e.combat.is_some() || e.assimilating.is_some())
        || end
            .players
            .iter()
            .any(|p| p.status != PlayerStatus::Playing);
    assert!(fought, "nobody fought");
    let home = end
        .entities
        .iter()
        .find(|e| e.id == end.players[0].capital.unwrap_or(EntityId(0)));
    let hurt =
        home.is_none_or(|tc| tc.owner != Some(ME) || tc.health.is_some_and(|(hp, max)| hp < max));
    assert!(hurt || end.players[0].status == PlayerStatus::Defeated);
}

#[test]
fn wounded_units_heal_slowly_at_home_and_not_outside() {
    let (mut runtime, layout) = rich_runtime(31);
    let (sx, sz) = layout.start;
    let home = runtime
        .map()
        .nearest_land(sx + 5.0, sz, 6)
        .expect("land by the town center");
    let at_home = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, home);
    let outside = no_mans_land(&runtime, &layout, 0.0);
    let away = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, outside);
    let mut max = 0;
    for id in [at_home, away] {
        let e = runtime.sim_world_mut().get_bevy_entity(id).unwrap();
        let mut health = runtime.world_mut().get_mut::<Health>(e).unwrap();
        health.current = health.max / 2;
        max = health.max;
    }
    step(&mut runtime, 1);
    assert_eq!(runtime.territory().owner_at(home.0, home.1), Some(ME));
    let half = max / 2;

    // Ten seconds: at home it mends by the rate, away not at all.
    step(&mut runtime, 200);
    let per_second = systems::heal_per_second(max);
    assert_eq!(hp(&runtime, at_home), Some(half + 10 * per_second));
    assert_eq!(hp(&runtime, away), Some(half));

    // Given long enough it is whole again, and no more.
    step(&mut runtime, 20 * (max / per_second + 2));
    assert_eq!(hp(&runtime, at_home), Some(max));
}

fn looted(runtime: &SimRuntime, player: PlayerId) -> ResourceBundle {
    snapshot(runtime)
        .players
        .iter()
        .find(|p| p.id == player)
        .expect("a player")
        .looted
}

/// Bring `building` down at once, struck last by `by` (or by nobody).
pub(super) fn bring_down(runtime: &mut SimRuntime, building: EntityId, by: Option<PlayerId>) {
    let fallen = runtime.sim_world_mut().get_bevy_entity(building).unwrap();
    runtime
        .world_mut()
        .get_mut::<Health>(fallen)
        .unwrap()
        .current = 0;
    if let Some(by) = by {
        runtime.world_mut().entity_mut(fallen).insert(LastHit(by));
    }
    step(runtime, 1);
    assert!(entity(runtime, building).is_none());
}

#[test]
fn whoever_brings_a_building_down_takes_its_loot() {
    let (mut runtime, layout) = rich_runtime(38);
    for resource in ResourceType::ALL {
        set_stock(&mut runtime, resource, 0);
    }
    let def = runtime
        .building_def(BuildingType::Barracks)
        .unwrap()
        .clone();
    let cost = def.cost;
    // A rival's barracks, on a site by player 1's start.
    let rivals = |runtime: &mut SimRuntime| {
        let site = find_site(runtime, &layout, BuildingType::Barracks, |_, _| true);
        let id = spawn_finished(runtime, &def, RIVAL, (site.0 as f32, site.1 as f32));
        runtime.capture_snapshot();
        id
    };

    // Struck down by player 1's soldiers: a share of its price.
    let finished = rivals(&mut runtime);
    let entity_of = runtime.sim_world_mut().get_bevy_entity(finished).unwrap();
    runtime
        .world_mut()
        .get_mut::<Health>(entity_of)
        .unwrap()
        .current = 40;
    let place = at(&runtime, finished);
    let raiders = squad(&mut runtime, UnitType::Infantry, ME, place, 8);
    order(
        &mut runtime,
        ME,
        GameCommand::Attack {
            entities: raiders.clone(),
            target: finished,
        },
    );
    until(&mut runtime, 20 * 5, |r| entity(r, finished).is_none());
    let whole = shared::loot(&cost, None);
    assert!(whole.wood > 0);
    assert_eq!(looted(&runtime, ME), whole);
    assert_eq!(resources(&runtime), whole);

    // Nobody left who would strike the next ones by themselves.
    let gone = GameCommand::Delete { entities: raiders };
    order(&mut runtime, ME, gone);

    // A foundation half built: that share of what was built.
    let site = rivals(&mut runtime);
    let entity_of = runtime.sim_world_mut().get_bevy_entity(site).unwrap();
    let mut foundation = crate::components::UnderConstruction::new(100);
    foundation.progress = foundation.total / 2;
    let built = (foundation.progress, foundation.total);
    runtime.world_mut().entity_mut(entity_of).insert(foundation);
    bring_down(&mut runtime, site, Some(ME));
    let mut total = whole;
    total.add(&shared::loot(&cost, Some(built)));
    assert!(total.wood > whole.wood);
    assert_eq!(looted(&runtime, ME), total);

    // One nobody struck yields nothing.
    let unstruck = rivals(&mut runtime);
    bring_down(&mut runtime, unstruck, None);
    assert_eq!(looted(&runtime, ME), total);
    assert_eq!(looted(&runtime, RIVAL), ResourceBundle::ZERO);
}
