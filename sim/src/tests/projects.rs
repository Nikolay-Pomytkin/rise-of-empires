//! The four Library projects in a match between two human players.

use super::air::{afield, air_match, airfield, building, raid};
use super::combat::{entity, hp, order, status, take_the_capital, two_player_match, until, RIVAL};
use super::economy::{me, snapshot, step, ME};
use super::spawn_unit_at;
use crate::*;
use shared::*;

fn levels(tree: &TechTree) -> Vec<String> {
    tree.techs
        .iter()
        .filter(|t| t.library_level())
        .map(|t| t.id.clone())
        .collect()
}

fn learned(runtime: &mut SimRuntime, player: PlayerId, projects: &[&str]) {
    let mut done = levels(runtime.tech_tree());
    done.extend(projects.iter().map(|id| id.to_string()));
    let mut world = runtime.sim_world_mut();
    let state = world.get_player_mut(player).unwrap();
    state.current_age = AgeId::new("information_age");
    state.researched_techs = done;
}

fn research(building: EntityId, id: &str) -> GameCommand {
    GameCommand::ResearchTech {
        building,
        tech_id: TechId::new(id),
    }
}

fn queue(runtime: &SimRuntime, building: EntityId) -> &[QueueItem] {
    &entity(runtime, building)
        .unwrap()
        .production_queue
        .as_ref()
        .unwrap()
        .items
}

#[test]
fn projects_require_every_level_but_no_side_upgrades_or_other_projects() {
    let data = GameData::embedded();
    let tree = &data.tech_tree;
    let done = levels(tree);
    assert_eq!(done.len(), 32);
    let projects: Vec<_> = tree
        .techs
        .iter()
        .filter(|t| t.project().is_some())
        .collect();
    assert_eq!(projects.len(), 4);
    for tech in projects {
        let id = &tech.id;
        assert_eq!(tech.researched_at, BuildingType::Library);
        assert!(tree.can_research(id, "information_age", &done));
        assert!(!tree.can_research(id, "modern_age", &done));
        let mut with_project = done.clone();
        with_project.push(id.clone());
        assert!(!tree.can_research(id, "information_age", &with_project));
        assert!(!Modifiers::from_techs(&with_project, tree).has_project(tech.project().unwrap()));
        let active = |age, list: &[String]| {
            Modifiers::compute(list, age, &[], &[], None, &data)
                .has_project(tech.project().unwrap())
        };
        assert!(active("information_age", &with_project));
        assert!(!active("modern_age", &with_project));
        for skipped in 0..done.len() {
            let mut missing = done.clone();
            missing.remove(skipped);
            missing.extend(["tools".into(), "granary_1".into(), missing[0].clone()]);
            assert!(!tree.can_research(id, "information_age", &missing));
            assert!(tree
                .locked_because(id, "information_age", &missing)
                .is_some());
            missing.push(id.clone());
            assert!(!active("information_age", &missing));
        }
    }
}

#[test]
fn project_orders_wait_for_completion_share_libraries_and_survive_saving() {
    let (mut runtime, bases) = air_match("information_age");
    let (x, z) = bases[0].start;
    let a = building(&mut runtime, BuildingType::Library, ME, (x + 6., z));
    let b = building(&mut runtime, BuildingType::Library, ME, (x - 6., z));
    learned(&mut runtime, ME, &[]);
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .researched_techs
        .retain(|id| id != "science_8");
    order(&mut runtime, ME, research(a, "science_8"));
    order(&mut runtime, ME, research(b, "automation"));
    assert!(queue(&runtime, b).is_empty());
    until(&mut runtime, 800, |r| queue(r, a).is_empty());
    let before = me(&runtime).resources.knowledge;
    order(&mut runtime, ME, research(a, "automation"));
    order(&mut runtime, ME, research(b, "automation"));
    assert!(queue(&runtime, b).is_empty());
    assert_eq!(queue(&runtime, a)[0].total_ticks, 1080);
    assert_eq!(me(&runtime).resources.knowledge, before - 540);
    order(&mut runtime, ME, research(a, "strategic_shield"));
    assert_eq!(
        queue(&runtime, b)[0].kind,
        QueueKind::Research("strategic_shield".into())
    );
    order(
        &mut runtime,
        ME,
        GameCommand::CancelProduction {
            building: a,
            queue_index: 0,
        },
    );
    assert_eq!(me(&runtime).resources.knowledge, before - 540);
    assert!(queue(&runtime, a).is_empty());
    let ticks = queue(&runtime, b)[0].ticks_remaining;
    step(&mut runtime, ticks - 2);
    let saved = runtime.save().unwrap();
    let mut corrupt = saved.clone();
    corrupt.players[0]
        .researched_techs
        .retain(|id| id != "civic_2");
    assert!(matches!(
        SimRuntime::restore(&corrupt),
        Err(RestoreError::Damaged(_))
    ));
    let mut restored =
        SimRuntime::restore(&ron::from_str(&ron::to_string(&saved).unwrap()).unwrap()).unwrap();
    for _ in 0..5 {
        runtime.step();
        restored.step();
        assert_eq!(
            snapshot(&runtime).compute_hash(),
            snapshot(&restored).compute_hash()
        );
    }
    assert!(me(&restored)
        .researched_techs
        .iter()
        .any(|id| id == "strategic_shield"));
    order(&mut restored, ME, research(a, "strategic_shield"));
    assert!(queue(&restored, a).is_empty());
    let mut saved = restored.save().unwrap();
    saved.players[0].current_age = AgeId::new("modern_age");
    assert!(matches!(
        SimRuntime::restore(&saved),
        Err(RestoreError::Damaged(_))
    ));
}

#[test]
fn shield_quarters_bomb_damage_only_for_its_owners_buildings() {
    let raid_damage = |kind, protected| {
        let (mut runtime, bases) = air_match("information_age");
        learned(&mut runtime, protected, &["strategic_shield"]);
        let place = afield(&mut runtime, &bases, 60.);
        let (base, _) = airfield(&mut runtime, ME, bases[0].start, 1);
        let target = match kind {
            Some(kind) => building(&mut runtime, kind, RIVAL, place),
            None => spawn_unit_at(&mut runtime, UnitType::Infantry, RIVAL, place),
        };
        runtime.capture_snapshot();
        let before = hp(&runtime, target).unwrap();
        order(&mut runtime, ME, raid(&[base], place));
        until(&mut runtime, 400, |r| hp(r, target) < Some(before));
        before - hp(&runtime, target).unwrap()
    };
    for kind in [BuildingType::TownCenter, BuildingType::Barracks] {
        let full = raid_damage(Some(kind), ME);
        assert!(full > 4);
        assert_eq!(raid_damage(Some(kind), RIVAL), full.div_ceil(4));
    }
    assert_eq!(raid_damage(None, RIVAL), raid_damage(None, ME));
}

#[test]
fn federation_settles_new_and_old_buildings_but_keeps_victory_timers() {
    for already in [false, true] {
        let (mut runtime, bases) = two_player_match(VictoryCondition::Capital);
        let (x, z) = bases[0].start;
        let capital = bases[0].town_center;
        let barracks = building(&mut runtime, BuildingType::Barracks, ME, (x + 7., z));
        let wonder = building(&mut runtime, BuildingType::Colossus, ME, (x - 7., z));
        if already {
            learned(&mut runtime, RIVAL, &["world_federation"]);
        }
        take_the_capital(&mut runtime, &bases);
        assert_eq!(entity(&runtime, barracks).unwrap().owner, Some(RIVAL));
        assert_eq!(
            entity(&runtime, barracks).unwrap().assimilating.is_none(),
            already
        );
        if !already {
            learned(&mut runtime, RIVAL, &["world_federation"]);
            runtime.step();
        }
        assert!(entity(&runtime, barracks).unwrap().assimilating.is_none());
        for id in [capital, wonder] {
            let taken = entity(&runtime, id).unwrap();
            assert_eq!(taken.owner, Some(RIVAL));
            assert!(taken.assimilating.is_some());
        }
        step(&mut runtime, 20 * 59);
        assert_eq!(status(&runtime, ME), PlayerStatus::Playing);
        step(&mut runtime, 20);
        assert_eq!(status(&runtime, ME), PlayerStatus::Defeated);
        assert_eq!(status(&runtime, RIVAL), PlayerStatus::Won);
    }
}

#[test]
fn prosperity_pays_the_full_extra_quarter_to_a_scholar_without_multiplying_taxes_or_refunds() {
    let (mut runtime, bases) = air_match("information_age");
    let (x, z) = bases[0].start;
    let university = building(&mut runtime, BuildingType::University, ME, (x + 6., z));
    let scholar = spawn_unit_at(&mut runtime, UnitType::Scholar, ME, (x + 6., z));
    let person = runtime.sim_world_mut().get_bevy_entity(scholar).unwrap();
    runtime
        .world_mut()
        .entity_mut(person)
        .insert(Inside(university));
    learned(&mut runtime, ME, &[]);
    runtime.step();
    let tax = me(&runtime).income.gold;
    let before = me(&runtime).resources.knowledge;
    assert_eq!(me(&runtime).income.knowledge, 12);
    learned(&mut runtime, ME, &["global_prosperity"]);
    step(&mut runtime, 1200);
    assert_eq!(me(&runtime).income.knowledge, 15);
    assert_eq!(me(&runtime).resources.knowledge, before + 15);
    assert_eq!(me(&runtime).income.gold, tax);
    let cap = me(&runtime).storage.knowledge;
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .resources
        .knowledge = cap - 1;
    step(&mut runtime, 200);
    assert_eq!(me(&runtime).resources.knowledge, cap);
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .add_resources(&ResourceBundle::splat(100));
    runtime.step();
    assert_eq!(me(&runtime).resources.knowledge, cap + 100);
}

#[test]
fn automation_doubles_combined_training_speed_and_keeps_the_original_order_and_refund() {
    let (mut runtime, bases) = air_match("information_age");
    let city = bases[0].town_center;
    let library = building(&mut runtime, BuildingType::Library, ME, bases[0].start);
    learned(&mut runtime, ME, &[]);
    let train = GameCommand::QueueUnit {
        building: city,
        unit_type: UnitType::Citizen,
    };
    let before = me(&runtime).resources.food;
    let population = me(&runtime).population;
    order(&mut runtime, ME, train.clone());
    let price = before - me(&runtime).resources.food;
    let duration = queue(&runtime, city)[0].total_ticks;
    order(&mut runtime, ME, train);
    assert_eq!(queue(&runtime, city)[0].ticks_remaining, duration - 3);
    learned(&mut runtime, ME, &["automation"]);
    order(
        &mut runtime,
        ME,
        GameCommand::CancelProduction {
            building: city,
            queue_index: 1,
        },
    );
    assert_eq!(me(&runtime).resources.food, before - price);
    assert_eq!(me(&runtime).ordered(UnitType::Citizen), 1);
    assert_eq!(queue(&runtime, city)[0].ticks_remaining, duration - 6);
    order(&mut runtime, ME, research(library, "world_federation"));
    assert_eq!(queue(&runtime, library)[0].ticks_remaining, 1079);
    let ticks = (duration * 100 - 310).div_ceil(310);
    step(&mut runtime, ticks - 3);
    assert_eq!(me(&runtime).population, population);
    runtime.step();
    assert_eq!(me(&runtime).population, population + 1);
    assert!(queue(&runtime, city).is_empty());
}

#[test]
fn a_shield_protects_buildings_at_impact_and_still_spends_the_launch() {
    let (mut game, bases) = air_match("information_age");
    let (x, z) = bases[1].start;
    let town = bases[1].town_center;
    let own = building(&mut game, BuildingType::Castle, ME, (x + 5., z));
    let rival = building(&mut game, BuildingType::Castle, RIVAL, (x - 5., z));
    let guard = spawn_unit_at(&mut game, UnitType::Infantry, RIVAL, (x, z + 6.));
    let silo = building(&mut game, BuildingType::MissileSilo, ME, bases[0].start);
    let impact = game.current_tick() + 4;
    {
        let mut world = game.sim_world_mut();
        world.missiles.fired = 1;
        world.missiles.strikes.push(Strike {
            silo,
            owner: ME,
            target: (x as i32, z as i32),
            impact,
        });
    }
    game.step();
    // Both sides finish the project while the missile is still in flight.
    // Only enemy fire is reduced. The attacker's own castle is exposed.
    for player in [ME, RIVAL] {
        learned(&mut game, player, &["strategic_shield"]);
    }
    game.step();
    let before = [own, rival, town].map(|id| hp(&game, id).unwrap());
    assert!(hp(&game, guard).is_some());
    let mut game = SimRuntime::restore(&game.save().unwrap()).unwrap();
    step(&mut game, 2);
    assert_eq!(hp(&game, rival), Some(before[1] - BLAST_DAMAGE / 4));
    assert_eq!(hp(&game, town), Some(before[2] - BLAST_DAMAGE / 4));
    assert_eq!(hp(&game, own), Some(before[0] - BLAST_DAMAGE));
    assert!(hp(&game, guard).is_none());
    assert_eq!(snapshot(&game).launches_left(), launch_limit(2) - 1);
}
