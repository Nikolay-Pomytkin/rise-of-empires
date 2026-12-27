//! Exercise setup through the same entry points as a server and a replay.
use super::combat::{at, entity, hp, no_mans_land, order, RIVAL};
use super::economy::{build, command, find_site, me, snapshot, step, ME};
use super::{spawn_finished, spawn_unit_at};
use crate::*;
use shared::*;

#[test]
fn every_age_enters_with_earlier_discoveries_and_a_playable_library() {
    for (i, name) in AGE_NAMES.into_iter().enumerate() {
        let n = i as u8 + 1;
        let setup = SkirmishSetup {
            rules: MatchRules {
                start_age: n,
                final_age: n,
                stock: StartingStock::Stocked,
                ..Default::default()
            },
            ..SkirmishSetup::against_ai(1, AiDifficulty::Hard)
        };
        let (mut game, _) = SimRuntime::start_match(20, 42, &setup);
        game.capture_snapshot();
        let tree = game.tech_tree();
        assert_eq!(game.ai_profile(RIVAL).unwrap().last_age, u32::from(n));
        for player in &snapshot(&game).players {
            let age = tree.get_age(&player.current_age.0).unwrap();
            assert_eq!(age.name, format!("{name} Age"));
            assert!(player.population_cap >= age.population_cap);
            assert!(player.resources.wood >= 550 && player.resources.food >= 450);
            for tech in &tree.techs {
                let earlier = tree.age_of_tech(tech).order < age.order;
                assert_eq!(player.researched_techs.contains(&tech.id), earlier);
            }
            assert!(tree
                .techs
                .iter()
                .any(|t| t.researched_at == BuildingType::Library
                    && tree.can_research(&t.id, &age.id, &player.researched_techs)));
        }
    }
}

#[test]
fn ceiling_blocks_payment_queued_completion_and_age_cheat() {
    let setup = SkirmishSetup {
        rules: MatchRules {
            final_age: 1,
            stock: StartingStock::Rich,
            ..Default::default()
        },
        goals: false,
        ..Default::default()
    };
    let (mut game, base) = SimRuntime::start_skirmish(20, 12, &setup);
    let def = game.building_def(BuildingType::Library).unwrap().clone();
    let library = spawn_finished(&mut game, &def, ME, base.start);
    order(
        &mut game,
        ME,
        GameCommand::ReachAge {
            age: AgeId::new("ancient_age"),
        },
    );
    let before = me(&game).clone();
    assert!(game
        .tech_tree()
        .advance_needs(
            "ancient_age",
            game.tech_tree().get_age("classical_age").unwrap(),
            &before.researched_techs
        )
        .is_none());
    order(
        &mut game,
        ME,
        GameCommand::ResearchTech {
            building: library,
            tech_id: TechId::new("classical_age"),
        },
    );
    assert!(entity(&game, library)
        .unwrap()
        .production_queue
        .as_ref()
        .unwrap()
        .items
        .is_empty());
    assert_eq!(me(&game).resources, before.resources);
    order(
        &mut game,
        ME,
        GameCommand::ReachAge {
            age: AgeId::new("classical_age"),
        },
    );
    assert_eq!(me(&game).current_age, before.current_age);
    let id = game.sim_world_mut().get_bevy_entity(library).unwrap();
    game.world_mut()
        .get_mut::<ProductionQueue>(id)
        .unwrap()
        .items
        .push(ProductionItem::research(
            "classical_age",
            ResourceBundle::ZERO,
            1,
        ));
    step(&mut game, 1);
    assert_eq!(me(&game).current_age, before.current_age);
}

#[test]
fn only_income_and_research_speed_up() {
    let play = |fast_economy| {
        let setup = SkirmishSetup {
            rules: MatchRules {
                fast_economy,
                ..Default::default()
            },
            goals: false,
            ..Default::default()
        };
        let (mut game, base) = SimRuntime::start_skirmish(20, 12345, &setup);
        game.capture_snapshot();
        let site = find_site(&game, &base, BuildingType::Farm, |_, _| true);
        let def = game.building_def(BuildingType::Library).unwrap().clone();
        let library = spawn_finished(&mut game, &def, ME, (base.start.0 + 10., base.start.1));
        game.sim_world_mut().get_player_mut(ME).unwrap().resources = ResourceBundle::splat(400);
        game.enqueue_commands(vec![
            command(1, 0, build(&base.citizens[..2], BuildingType::Farm, site)),
            command(
                1,
                1,
                GameCommand::ResearchTech {
                    building: library,
                    tech_id: TechId::new("civic_1"),
                },
            ),
        ]);
        step(&mut game, 10);
        let pos = at(&game, base.citizens[0]);
        let ticks = entity(&game, library)
            .unwrap()
            .production_queue
            .as_ref()
            .unwrap()
            .items[0]
            .total_ticks;
        step(&mut game, 450);
        assert_eq!(game.current_tick(), 460);
        (pos, ticks, me(&game).income.food)
    };
    let (at, ticks, food) = play(false);
    assert!(food > 0);
    assert_eq!(play(true), (at, ticks.div_ceil(2), food * 2));
}

#[test]
fn peace_stops_queued_and_automatic_attacks_through_the_last_tick() {
    let setup = SkirmishSetup {
        extra_humans: 1,
        rules: MatchRules {
            peace: Peace::FiveMinutes,
            ..Default::default()
        },
        ..Default::default()
    };
    let (mut game, bases) = SimRuntime::start_match(20, 4242, &setup);
    let spot = no_mans_land(&game, &bases[0], 0.);
    let a = spawn_unit_at(&mut game, UnitType::Archer, ME, spot);
    let b = spawn_unit_at(&mut game, UnitType::Archer, RIVAL, (spot.0 + 2., spot.1));
    game.capture_snapshot();
    let before = (hp(&game, a), hp(&game, b));
    order(
        &mut game,
        ME,
        GameCommand::Attack {
            entities: vec![a],
            target: b,
        },
    );
    order(
        &mut game,
        ME,
        GameCommand::Queue {
            units: vec![a],
            order: UnitOrder::Attack(b),
        },
    );
    assert!(snapshot(&game).waiting.is_empty());
    assert_eq!((hp(&game, a), hp(&game, b)), before);
    game.world_mut()
        .resource_mut::<TickScheduler>()
        .current_tick = 5 * 60 * 20 - 5;
    // Each idle soldier scans once in five ticks, on a tick set by
    // its id. The map changes those ids. Cover a whole scan either side.
    step(&mut game, 5);
    assert_eq!((hp(&game, a), hp(&game, b)), before);
    order(
        &mut game,
        ME,
        GameCommand::Attack {
            entities: vec![a],
            target: b,
        },
    );
    assert!(hp(&game, b) < before.1);
    step(&mut game, 4);
    assert!(hp(&game, a) < before.0);
}

#[test]
fn clocks_rates_and_limits_survive_save_and_replay_and_affect_the_hash() {
    let setup = SkirmishSetup {
        rules: MatchRules {
            start_age: 4,
            final_age: 6,
            fast_economy: true,
            peace: Peace::TenMinutes,
            stock: StartingStock::Rich,
        },
        victory: VictoryCondition::Classic,
        ..SkirmishSetup::against_ai(1, AiDifficulty::Hard)
    };
    let (mut game, _) = SimRuntime::start_match(20, 66, &setup);
    game.capture_snapshot();
    let hash = snapshot(&game).compute_hash();
    let (mut replay, matches) = SimRuntime::start_replay(20, 66, &setup, Some(hash));
    assert!(matches);
    let mut other = setup.clone();
    other.rules.peace = Peace::FiveMinutes;
    assert!(!SimRuntime::start_replay(20, 66, &other, Some(hash)).1);
    step(&mut game, 10);
    step(&mut replay, 10);
    let save = ron::to_string(&game.save().unwrap()).unwrap();
    let mut restored = SimRuntime::restore(&ron::from_str(&save).unwrap()).unwrap();
    for _ in 0..30 {
        game.step();
        restored.step();
        replay.step();
        let hash = snapshot(&game).compute_hash();
        assert_eq!(hash, snapshot(&restored).compute_hash());
        assert_eq!(hash, snapshot(&replay).compute_hash());
    }
}

#[test]
fn peace_blocks_air_orders_and_capture_until_combat_opens() {
    use super::air::{afield, airfield, building, raid};
    let setup = SkirmishSetup {
        extra_humans: 1,
        map: MapKind::Open,
        goals: false,
        rules: MatchRules {
            start_age: 6,
            stock: StartingStock::Rich,
            peace: Peace::FiveMinutes,
            ..Default::default()
        },
        ..Default::default()
    };
    let (mut game, bases) = SimRuntime::start_match(20, 4242, &setup);
    let place = afield(&mut game, &bases, 80.);
    let (base, _) = airfield(&mut game, ME, bases[0].start, 1);
    building(&mut game, BuildingType::OilWell, RIVAL, place);
    let oil = me(&game).resources.oil;
    let town = bases[1].town_center;
    let city = game.sim_world_mut().get_bevy_entity(town).unwrap();
    game.world_mut().get_mut::<Health>(city).unwrap().current = 1;
    let unit = spawn_unit_at(
        &mut game,
        UnitType::Infantry,
        ME,
        (bases[1].start.0 + 3., bases[1].start.1),
    );
    order(&mut game, ME, raid(&[base], place));
    order(
        &mut game,
        ME,
        GameCommand::Attack {
            entities: vec![unit],
            target: town,
        },
    );
    assert_eq!(me(&game).resources.oil, oil);
    assert_eq!(entity(&game, town).unwrap().owner, Some(RIVAL));
    assert_eq!(hp(&game, town), Some(1));
    game.world_mut()
        .resource_mut::<TickScheduler>()
        .current_tick = 5 * 60 * 20;
    order(&mut game, ME, raid(&[base], place));
    assert!(me(&game).resources.oil < oil);
    order(
        &mut game,
        ME,
        GameCommand::Attack {
            entities: vec![unit],
            target: town,
        },
    );
    super::combat::until(&mut game, 100, |game| {
        entity(game, town).unwrap().owner == Some(ME)
    });
}
