//! Town bells, from stamped orders through to snapshots.

use super::combat::{entity, hp, order, two_player_match, until, RIVAL};
use super::economy::{
    command, finish_at_nearest_site, rich_runtime, set_stock, snapshot, spawn_citizen, step, ME,
};
use super::{spawn_finished, spawn_site, spawn_unit_at};
use crate::{Health, LastHit, MoveTarget, SimRuntime};
use shared::*;

fn activity(runtime: &SimRuntime, citizen: EntityId) -> CitizenActivity {
    entity(runtime, citizen)
        .unwrap()
        .citizen
        .as_ref()
        .unwrap()
        .activity
}

fn sheltered(runtime: &SimRuntime, city: EntityId) -> Vec<EntityId> {
    snapshot(runtime)
        .entities
        .iter()
        .filter_map(|e| (e.inside == Some(city)).then_some(e.id))
        .collect()
}

fn ring(runtime: &mut SimRuntime, city: EntityId) {
    order(runtime, ME, GameCommand::TownBell { city });
}

#[test]
fn a_call_reserves_places_only_in_its_own_city_and_new_orders_cancel_it() {
    let (mut r, base) = rich_runtime(31);
    let city = base.town_center;
    let (x, z) = base.start;
    let def = r.building_def(BuildingType::TownCenter).unwrap().clone();
    let second = spawn_finished(&mut r, &def, ME, (x - 16.0, z));
    let remote = spawn_citizen(&mut r, ME, (x - 10.0, z));
    let a = spawn_citizen(&mut r, ME, (x - 5.0, z));
    let b = spawn_citizen(&mut r, ME, (x - 6.0, z));
    let enemy = spawn_citizen(&mut r, RIVAL, (x - 4.0, z));
    order(&mut r, RIVAL, GameCommand::TownBell { city });
    assert!(base
        .citizens
        .iter()
        .all(|&id| activity(&r, id) == CitizenActivity::Idle));
    ring(&mut r, city);
    assert!(sheltered(&r, city).is_empty(), "must walk first");
    assert_eq!(activity(&r, a), CitizenActivity::ToShelter);
    for id in [remote, b, enemy] {
        assert_eq!(activity(&r, id), CitizenActivity::Idle);
    }
    ring(&mut r, city);
    assert_eq!(
        activity(&r, b),
        CitizenActivity::Idle,
        "all places reserved"
    );
    order(
        &mut r,
        ME,
        GameCommand::Move {
            entities: vec![a],
            target_x: x - 8.0,
            target_z: z,
            facing: None,
        },
    );
    assert_eq!(activity(&r, a), CitizenActivity::Idle);
    order(&mut r, ME, GameCommand::AllClear { city: second });
    until(&mut r, 150, |r| sheltered(r, city).len() == 3);
    ring(&mut r, city);
    until(&mut r, 150, |r| sheltered(r, city).len() == 4);
    let admitted = sheltered(&r, city);
    assert!(admitted.contains(&a) ^ admitted.contains(&b));
    assert!(!admitted.contains(&remote));
    order(&mut r, RIVAL, GameCommand::AllClear { city });
    assert_eq!(sheltered(&r, city).len(), 4);
    order(&mut r, ME, GameCommand::AllClear { city });
    for id in admitted {
        let e = entity(&r, id).unwrap();
        assert_eq!(e.inside, None);
        let [cx, _, cz] = e.position;
        assert!(r.map().is_land(cx, cz));
        assert!(r
            .world_mut()
            .resource::<crate::systems::Obstacles>()
            .building_at(crate::systems::cell_of(cx, cz))
            .is_none());
    }
}

#[test]
fn interrupted_walks_and_all_clear_drop_the_call_without_teleporting() {
    let (mut r, base) = rich_runtime(31);
    let city = base.town_center;
    ring(&mut r, city);
    let id = base.citizens[0];
    let unit = r.sim_world_mut().get_bevy_entity(id).unwrap();
    r.world_mut().entity_mut(unit).remove::<MoveTarget>();
    step(&mut r, 1);
    assert_eq!(activity(&r, id), CitizenActivity::Idle);
    assert_eq!(activity(&r, base.citizens[1]), CitizenActivity::ToShelter);
    order(&mut r, ME, GameCommand::AllClear { city });
    step(&mut r, 60);
    for id in base.citizens {
        assert_eq!(activity(&r, id), CitizenActivity::Idle);
        assert_eq!(entity(&r, id).unwrap().inside, None);
    }
}

#[test]
fn builders_and_repairers_keep_their_assignments() {
    let (mut r, base) = rich_runtime(31);
    let (x, z) = base.start;
    let city = base.town_center;
    let def = r.building_def(BuildingType::Library).unwrap().clone();
    let library = spawn_site(&mut r, &def, ME, (x - 6.0, z));
    let capital = r.sim_world_mut().get_bevy_entity(city).unwrap();
    r.world_mut().get_mut::<Health>(capital).unwrap().current -= 100;
    let crew = &base.citizens[..2];
    for (&id, building) in crew.iter().zip([library, city]) {
        order(
            &mut r,
            ME,
            GameCommand::Work {
                entities: vec![id],
                building,
            },
        );
    }
    ring(&mut r, city);
    for &id in crew {
        assert!(matches!(
            activity(&r, id),
            CitizenActivity::ToSite | CitizenActivity::Building
        ));
    }
    assert_eq!(activity(&r, base.citizens[2]), CitizenActivity::ToShelter);
}

#[test]
fn shelter_stops_income_and_all_clear_only_reclaims_free_jobs() {
    let (mut r, base) = rich_runtime(31);
    let city = base.town_center;
    let (_, farm) = finish_at_nearest_site(&mut r, &base, BuildingType::Farm);
    set_stock(&mut r, ResourceType::Food, 0);
    let farmers = &base.citizens[..2];
    order(
        &mut r,
        ME,
        GameCommand::Work {
            entities: farmers.to_vec(),
            building: farm,
        },
    );
    until(&mut r, 200, |r| {
        farmers
            .iter()
            .all(|&id| activity(r, id) == CitizenActivity::Working)
    });
    assert!(snapshot(&r).players[0].income.food > 0);
    ring(&mut r, city);
    until(&mut r, 200, |r| sheltered(r, city).len() == 3);
    let stock = snapshot(&r).players[0].resources.food;
    step(&mut r, 320);
    assert_eq!(snapshot(&r).players[0].resources.food, stock);
    assert_eq!(snapshot(&r).players[0].income.food, 0);
    let replacement = spawn_citizen(&mut r, ME, (base.start.0, base.start.1 + 4.0));
    let tick = r.current_tick() + 1;
    r.enqueue_commands(vec![
        command(tick, 1, GameCommand::AllClear { city }),
        command(
            tick,
            2,
            GameCommand::Work {
                entities: vec![replacement],
                building: farm,
            },
        ),
    ]);
    step(&mut r, 1);
    assert_eq!(activity(&r, farmers[0]), CitizenActivity::ToWork);
    assert_eq!(activity(&r, farmers[1]), CitizenActivity::Idle);
    assert_eq!(
        entity(&r, farm)
            .unwrap()
            .workplace
            .as_ref()
            .unwrap()
            .workers,
        2
    );
    until(&mut r, 200, |r| {
        activity(r, farmers[0]) == CitizenActivity::Working
    });
}

#[test]
fn capture_releases_sheltered_citizens_and_cancels_pending_calls() {
    let (mut r, bases) = two_player_match(VictoryCondition::Conquest);
    let base = &bases[0];
    let city = base.town_center;
    ring(&mut r, city);
    until(&mut r, 60, |r| sheltered(r, city).len() == 3);
    let late = spawn_citizen(&mut r, ME, (base.start.0, base.start.1 + 5.0));
    ring(&mut r, city);
    assert_eq!(activity(&r, late), CitizenActivity::ToShelter);
    let capital = r.sim_world_mut().get_bevy_entity(city).unwrap();
    r.world_mut().get_mut::<Health>(capital).unwrap().current = 0;
    r.world_mut().entity_mut(capital).insert(LastHit(RIVAL));
    step(&mut r, 1);
    assert_eq!(entity(&r, city).unwrap().owner, Some(RIVAL));
    for id in base.citizens.iter().copied().chain([late]) {
        let e = entity(&r, id).unwrap();
        assert_eq!(e.owner, Some(ME));
        assert_eq!(e.inside, None);
        assert_eq!(activity(&r, id), CitizenActivity::Idle);
    }
    order(&mut r, RIVAL, GameCommand::TownBell { city });
    assert!(sheltered(&r, city).is_empty());
}

#[test]
fn shelter_adds_one_point_of_armour_regardless_of_occupancy() {
    let damage = |filled| {
        let (mut r, base) = rich_runtime(31);
        let city = base.town_center;
        if filled {
            ring(&mut r, city);
            until(&mut r, 100, |r| sheltered(r, city).len() == 3);
        }
        let enemy = spawn_unit_at(
            &mut r,
            UnitType::Infantry,
            RIVAL,
            (base.start.0 - 3.0, base.start.1),
        );
        let before = hp(&r, city).unwrap();
        order(
            &mut r,
            RIVAL,
            GameCommand::Attack {
                entities: vec![enemy],
                target: city,
            },
        );
        until(&mut r, 60, |r| hp(r, city).unwrap() < before);
        before - hp(&r, city).unwrap()
    };
    assert_eq!(damage(false), damage(true) + 1);
}

#[test]
fn growth_adds_places_and_a_shrinking_city_releases_the_excess() {
    let (mut r, base) = rich_runtime(31);
    let (x, z) = base.start;
    let city = base.town_center;
    for dx in -2..=2 {
        spawn_citizen(&mut r, ME, (x + dx as f32, z + 5.0));
    }
    ring(&mut r, city);
    until(&mut r, 150, |r| sheltered(r, city).len() == 4);
    use BuildingType::*;
    let mut places = Vec::new();
    for (i, kind) in [
        Farm, Library, Barracks, Granary, LumberMill, Smelter, University, Market, Stable,
    ]
    .into_iter()
    .enumerate()
    {
        let def = r.building_def(kind).unwrap().clone();
        let spot = (
            x - 8.0 + (i % 5) as f32 * 4.0,
            z - 9.0 + (i / 5) as f32 * 4.0,
        );
        places.push(spawn_finished(&mut r, &def, ME, spot));
    }
    ring(&mut r, city);
    step(&mut r, 60);
    assert_eq!(sheltered(&r, city).len(), 4, "also needs the age");
    r.sim_world_mut().get_player_mut(ME).unwrap().current_age = AgeId::new(LARGE_CITY_AGE);
    ring(&mut r, city);
    until(&mut r, 100, |r| sheltered(r, city).len() == 6);
    r.sim_world_mut().get_player_mut(ME).unwrap().current_age = AgeId::new(MAJOR_CITY_AGE);
    ring(&mut r, city);
    until(&mut r, 100, |r| sheltered(r, city).len() == 8);
    let ninth = r.sim_world_mut().get_bevy_entity(places[8]).unwrap();
    r.world_mut().get_mut::<Health>(ninth).unwrap().current = 0;
    step(&mut r, 1);
    assert_eq!(sheltered(&r, city).len(), 6);
    // Keep the player in the match when the first city goes.
    let def = r.building_def(TownCenter).unwrap().clone();
    spawn_finished(&mut r, &def, ME, (x - 16.0, z));
    let capital = r.sim_world_mut().get_bevy_entity(city).unwrap();
    r.sim_world_mut().unregister_entity(city);
    r.world_mut().despawn(capital);
    step(&mut r, 1);
    assert!(sheltered(&r, city).is_empty());
    assert_eq!(
        snapshot(&r)
            .entities
            .iter()
            .filter(|e| e.citizen.is_some())
            .count(),
        8
    );
}

#[test]
fn last_order_wins_and_an_earlier_queue_cannot_send_a_runner_back() {
    let (mut r, base) = rich_runtime(31);
    let [first, second, third] = base.citizens[..] else {
        panic!("three citizens")
    };
    let away = |unit| GameCommand::Move {
        entities: vec![unit],
        target_x: base.start.0 - 8.0,
        target_z: base.start.1,
        facing: None,
    };
    let city = base.town_center;
    r.enqueue_commands(vec![
        command(1, 1, away(first)),
        command(1, 2, away(first).queued()),
        command(
            1,
            3,
            GameCommand::Delete {
                entities: vec![third],
            },
        ),
        command(1, 4, GameCommand::TownBell { city }),
        command(1, 5, away(second)),
    ]);
    step(&mut r, 1);
    assert!(snapshot(&r).waiting.is_empty());
    assert_eq!(activity(&r, first), CitizenActivity::ToShelter);
    assert_eq!(activity(&r, second), CitizenActivity::Idle);
    until(&mut r, 100, |r| sheltered(r, city) == [first]);
    order(&mut r, ME, away(first));
    assert_eq!(sheltered(&r, city), [first], "no orders while inside");
}

#[test]
fn a_scholar_can_leave_a_bell_call_for_a_university() {
    let (mut r, base) = rich_runtime(31);
    let (_, university) = finish_at_nearest_site(&mut r, &base, BuildingType::University);
    let id = base.citizens[0];
    let citizen = r.sim_world_mut().get_bevy_entity(id).unwrap();
    r.world_mut()
        .entity_mut(citizen)
        .insert(crate::Vocation(UnitType::Scholar));
    ring(&mut r, base.town_center);
    assert_eq!(activity(&r, id), CitizenActivity::ToShelter);
    order(
        &mut r,
        ME,
        GameCommand::Garrison {
            entities: vec![id],
            building: university,
        },
    );
    until(&mut r, 250, |r| {
        entity(r, id).unwrap().inside == Some(university)
    });
    order(
        &mut r,
        ME,
        GameCommand::AllClear {
            city: base.town_center,
        },
    );
    assert_eq!(entity(&r, id).unwrap().inside, Some(university));
    assert_eq!(
        entity(&r, id).unwrap().entity_type,
        EntityType::Unit(UnitType::Scholar)
    );
}

#[test]
fn a_city_walled_off_from_its_citizens_cannot_shelter_them_or_hold_them_forever() {
    let (mut r, base) = rich_runtime(31);
    let wall = r.building_def(BuildingType::Wall).unwrap().clone();
    let (x, z) = base.start;
    for dx in -3i32..=3 {
        for dz in -3i32..=3 {
            if dx.abs().max(dz.abs()) == 3 {
                spawn_finished(&mut r, &wall, ME, (x + dx as f32, z + dz as f32));
            }
        }
    }
    ring(&mut r, base.town_center);
    step(&mut r, 420);
    for id in base.citizens {
        let e = entity(&r, id).unwrap();
        assert_eq!(e.inside, None);
        assert_eq!(activity(&r, id), CitizenActivity::Idle);
        assert!((e.position[2] - z).abs() > 3.0);
    }
}

#[test]
fn spare_places_do_not_pull_workers_from_a_neighbouring_city() {
    let (mut r, base) = rich_runtime(31);
    let (x, z) = base.start;
    let town = r.building_def(BuildingType::TownCenter).unwrap().clone();
    spawn_finished(&mut r, &town, ME, (x - 16.0, z));
    let farm = r.building_def(BuildingType::Farm).unwrap().clone();
    let job = spawn_finished(&mut r, &farm, ME, (x - 12.0, z));
    let neighbour = spawn_citizen(&mut r, ME, (x - 10.0, z));
    let worker = base.citizens[0];
    order(
        &mut r,
        ME,
        GameCommand::Work {
            entities: vec![worker],
            building: job,
        },
    );
    ring(&mut r, base.town_center);
    assert_eq!(activity(&r, worker), CitizenActivity::ToWork);
    assert_eq!(activity(&r, neighbour), CitizenActivity::Idle);
    assert_eq!(activity(&r, base.citizens[1]), CitizenActivity::ToShelter);
}
