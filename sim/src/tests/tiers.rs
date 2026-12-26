//! Unit tiers: an upgrade promotes every unit of the line its researcher
//! has, and every one they train after.

use super::economy::{command, finish_at_nearest_site, rich_runtime, snapshot, step, ME};
use super::spawn_unit_at;
use crate::*;
use shared::*;

const RIVAL: PlayerId = PlayerId::PLAYER_2;

fn health(runtime: &SimRuntime, id: EntityId) -> (u32, u32) {
    snapshot(runtime)
        .entities
        .iter()
        .find(|e| e.id == id)
        .and_then(|e| e.health)
        .expect("a unit with health")
}

/// The unit's tier and armour, as the sim holds them.
fn tier_and_armor(runtime: &mut SimRuntime, id: EntityId) -> (u8, u32) {
    let world = runtime.world_mut();
    let mut query = world.query::<(&SimEntity, &Unit, &CombatStats)>();
    query
        .iter(world)
        .find(|(sim, ..)| sim.id == id)
        .map(|(_, unit, stats)| (unit.tier, stats.armor))
        .expect("a fighting unit")
}

fn wound(runtime: &mut SimRuntime, id: EntityId, to: u32) {
    let world = runtime.world_mut();
    let mut query = world.query::<(&SimEntity, &mut Health)>();
    for (sim, mut health) in query.iter_mut(world) {
        if sim.id == id {
            health.current = to;
        }
    }
    runtime.capture_snapshot();
}

#[test]
fn an_upgrade_promotes_every_one_of_the_line_and_those_trained_after() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (sx, sz) = layout.start;
    // Out of anyone's borders, so it doesn't heal while the research runs.
    let outside = super::combat::no_mans_land(&runtime, &layout, 0.0);
    let mine = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, outside);
    let theirs = spawn_unit_at(&mut runtime, UnitType::Infantry, RIVAL, (sx - 40.0, sz));
    let first = runtime.unit_def(UnitType::Infantry).unwrap().clone();
    wound(&mut runtime, mine, first.hp / 2);

    let (_, barracks) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Barracks);
    {
        let mut sim_world = runtime.sim_world_mut();
        let state = sim_world.get_player_mut(ME).unwrap();
        state.current_age = AgeId::new("medieval_age");
        state.resources.knowledge = 500;
    }
    let research = |tick, sequence| {
        command(
            tick,
            sequence,
            GameCommand::ResearchTech {
                building: barracks,
                tech_id: TechId::new("infantry_2"),
            },
        )
    };
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![research(tick + 1, 0)]);
    step(&mut runtime, 2 + 600);

    let data = GameData::embedded();
    let second = data.unit_defs.for_tier(UnitType::Infantry, 2).unwrap();
    assert!(second.hp > first.hp && second.armor > first.armor);
    // Mine: the new most, and the same share of it.
    assert_eq!(health(&runtime, mine), (second.hp / 2, second.hp));
    assert_eq!(tier_and_armor(&mut runtime, mine), (2, second.armor));
    // Theirs: as it was.
    assert_eq!(health(&runtime, theirs), (first.hp, first.hp));
    assert_eq!(tier_and_armor(&mut runtime, theirs), (1, first.armor));

    // And the next one trained comes out at the new tier, at its price.
    let food = runtime
        .sim_world_mut()
        .get_player(ME)
        .unwrap()
        .resources
        .food;
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![command(
        tick + 1,
        1,
        GameCommand::QueueUnit {
            building: barracks,
            unit_type: UnitType::Infantry,
        },
    )]);
    step(&mut runtime, 2);
    let paid = food
        - runtime
            .sim_world_mut()
            .get_player(ME)
            .unwrap()
            .resources
            .food;
    assert_eq!(paid, second.cost.food);
    step(&mut runtime, second.train_time_ticks + 2);
    let trained = snapshot(&runtime)
        .entities
        .iter()
        .find(|e| {
            e.owner == Some(ME)
                && e.entity_type == EntityType::Unit(UnitType::Infantry)
                && e.id != mine
        })
        .map(|e| e.id)
        .expect("a new infantryman");
    assert_eq!(health(&runtime, trained), (second.hp, second.hp));
}

#[test]
fn an_upgrade_needs_its_era_and_the_tier_before() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (site, barracks) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Barracks);
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .resources
        .knowledge = 5000;
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .resources
        .gold = 5000;
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![
        // Still in the Ancient Age.
        command(
            tick + 1,
            0,
            GameCommand::ResearchTech {
                building: barracks,
                tech_id: TechId::new("infantry_2"),
            },
        ),
    ]);
    step(&mut runtime, 2);
    let queued = |runtime: &SimRuntime| {
        snapshot(runtime)
            .entities
            .iter()
            .find(|e| e.id == barracks)
            .and_then(|e| e.production_queue.as_ref())
            .map_or(0, |queue| queue.items.len())
    };
    assert_eq!(queued(&runtime), 0, "at {site:?}");
    // In the Enlightenment Age the third tier still needs the second.
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .current_age = AgeId::new("enlightenment_age");
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![command(
        tick + 1,
        1,
        GameCommand::ResearchTech {
            building: barracks,
            tech_id: TechId::new("infantry_3"),
        },
    )]);
    step(&mut runtime, 2);
    assert_eq!(queued(&runtime), 0);
}

#[test]
fn each_signature_changes_only_its_own_tier_and_has_a_tradeoff() {
    let mut data = GameData::embedded();
    let empires = data.empires.all_empires();
    assert_eq!(empires.len(), 9);
    for empire in empires {
        let [spec] = empire.unique_units.as_slice() else {
            panic!("one per empire")
        };
        let ruler = Ruler {
            empire: empire.id.clone(),
            leader: empire.leaders[0].id.clone(),
        };
        data.unit_defs
            .set_rulers(&data.empires, std::iter::once((ME, &ruler)));
        for base in &data.unit_defs.units {
            let ours = data
                .unit_defs
                .for_player(ME, base.unit_type, base.tier)
                .unwrap();
            let theirs = data
                .unit_defs
                .for_player(RIVAL, base.unit_type, base.tier)
                .unwrap();
            assert!(std::ptr::eq(base, theirs));
            if (base.unit_type, base.tier) != (spec.replaces, spec.tier) {
                assert!(std::ptr::eq(ours, base));
                continue;
            }
            assert_eq!(ours.name, spec.name);
            assert!(ours.signature.as_ref().unwrap().contains(&base.name));
            assert_eq!(ours.bonus_vs, base.bonus_vs);
            assert_eq!(ours.population, base.population);
            assert_eq!(ours.era(), base.era());
            assert_eq!(ours.domain, base.domain);
            let gains = [
                ours.hp.cmp(&base.hp),
                ours.attack.cmp(&base.attack),
                ours.armor.cmp(&base.armor),
                ours.attack_range.total_cmp(&base.attack_range),
                base.attack_cooldown_ticks.cmp(&ours.attack_cooldown_ticks),
                base.cost.food.cmp(&ours.cost.food),
            ];
            assert!(
                gains.iter().any(|o| o.is_gt()) && gains.iter().any(|o| o.is_lt()),
                "{}",
                ours.name
            );
        }
    }
}

#[test]
fn signature_training_costs_replay_and_restore_even_mid_queue() {
    let play = || {
        let setup = SkirmishSetup {
            rulers: vec![Some(super::empires::ruler("romans", "augustus"))],
            goals: false,
            opening: Opening::Inland,
            ..Default::default()
        };
        let (mut game, bases) = SimRuntime::start_match(20, 301, &setup);
        let (x, z) = bases[0].start;
        let barracks = super::air::building(&mut game, BuildingType::Barracks, ME, (x + 7., z));
        game.enqueue_commands(vec![command(
            1,
            0,
            GameCommand::QueueUnit {
                building: barracks,
                unit_type: UnitType::Infantry,
            },
        )]);
        game
    };
    let mut game = play();
    let mut replay = play();
    let food = game.sim_world_mut().get_player(ME).unwrap().resources.food;
    step(&mut game, 1);
    assert_eq!(food - super::economy::resources(&game).food, 65);
    step(&mut replay, 1);
    for _ in 0..2 {
        let text = ron::to_string(&game.save().unwrap()).unwrap();
        let mut restored = SimRuntime::restore(&ron::from_str(&text).unwrap()).unwrap();
        for _ in 0..50 {
            game.step();
            replay.step();
            restored.step();
            let hash = snapshot(&game).compute_hash();
            assert_eq!(hash, snapshot(&replay).compute_hash());
            assert_eq!(hash, snapshot(&restored).compute_hash());
        }
    }
    let soldier = snapshot(&game)
        .entities
        .iter()
        .find(|e| e.entity_type == EntityType::Unit(UnitType::Infantry))
        .unwrap();
    assert_eq!(soldier.health, Some((66, 66)));
    let id = soldier.id;
    // The same save from before signatures had an ordinary, wounded Hoplite.
    let mut old = game.save().unwrap();
    let troop = old.entities.iter_mut().find(|e| e.id == id.0).unwrap();
    troop.health = Some(Health {
        current: 30,
        max: 60,
    });
    let mut restored = SimRuntime::restore(&old).unwrap();
    restored.capture_snapshot();
    assert_eq!(health(&restored, id), (33, 66));
}

#[test]
fn research_moves_wounded_archers_into_and_out_of_the_signature() {
    let setup = SkirmishSetup {
        rulers: vec![Some(super::empires::ruler("british", "elizabeth"))],
        extra_humans: 1,
        goals: false,
        opening: Opening::Random,
        map: MapKind::Open,
        ..Default::default()
    };
    let (mut game, bases) = SimRuntime::start_match(20, 47, &setup);
    let outside = super::combat::no_mans_land(&game, &bases[0], 0.);
    let id = spawn_unit_at(&mut game, UnitType::Archer, ME, outside);
    let old = game.unit_def(UnitType::Archer).unwrap().hp;
    wound(&mut game, id, old / 2);
    // The age alone never advances a military line, even in a late start.
    game.sim_world_mut().get_player_mut(ME).unwrap().current_age = AgeId::new("modern_age");
    game.step();
    assert_eq!(health(&game, id), (old / 2, old));
    super::air::at_tier(&mut game, ME, UnitType::Archer, 2);
    game.step();
    let hurt = (old / 2) * 40 / old;
    assert_eq!(health(&game, id), (hurt, 40));
    let entity = game.sim_world_mut().get_bevy_entity(id).unwrap();
    assert_eq!(
        game.world_mut()
            .get::<CombatStats>(entity)
            .unwrap()
            .attack_range,
        6.
    );
    super::air::at_tier(&mut game, ME, UnitType::Archer, 3);
    game.step();
    assert_eq!(health(&game, id), (hurt * 57 / 40, 57));
    assert_eq!(tier_and_armor(&mut game, id).0, 3);
}

#[test]
fn signatures_on_both_sides_change_the_damage_and_time_between_hits() {
    use super::combat::{no_mans_land, order};
    use super::empires::ruler;
    let setup = SkirmishSetup {
        map: MapKind::Open,
        extra_humans: 1,
        rulers: vec![
            Some(ruler("chinese", "qin_shi_huang")),
            Some(ruler("greeks", "pericles")),
        ],
        ..Default::default()
    };
    let (mut game, bases) = SimRuntime::start_match(20, 47, &setup);
    let [rear, front] = [0., 4.].map(|dx| no_mans_land(&game, &bases[0], dx));
    spawn_unit_at(&mut game, UnitType::Archer, ME, rear);
    super::air::at_tier(&mut game, ME, UnitType::Archer, 2);
    let target = spawn_unit_at(&mut game, UnitType::Infantry, RIVAL, front);
    order(
        &mut game,
        RIVAL,
        GameCommand::SetStance {
            entities: vec![target],
            stance: Stance::HoldGround,
        },
    );
    // Idle troops scan on different ticks. Measure from the first hit.
    for _ in 0..5 {
        if health(&game, target).0 < 52 {
            break;
        }
        game.step();
    }
    // Chu Ko Nu attack 5 × 260% against infantry, less the Greek Hoplite's
    // 2 armour and Pericles' extra point. The next bolt takes 25 ticks.
    assert_eq!(health(&game, target), (42, 52));
    let mut restored = SimRuntime::restore(&game.save().unwrap()).unwrap();
    for _ in 0..24 {
        game.step();
        restored.step();
        assert_eq!(
            snapshot(&game).compute_hash(),
            snapshot(&restored).compute_hash()
        );
    }
    assert_eq!(health(&restored, target), (42, 52));
    restored.step();
    assert_eq!(health(&restored, target), (32, 52));
}

#[test]
fn smoke_every_signature_for_both_leaders() {
    let data = GameData::embedded();
    let mut count = 0;
    for empire in data.empires.all_empires() {
        let def = data.unit_defs.signature(&empire.id).unwrap();
        let unit = def.unit_type;
        let kind = match unit {
            UnitType::Cavalry => BuildingType::Stable,
            UnitType::Warship => BuildingType::Dockyard,
            UnitType::Infantry | UnitType::Archer => BuildingType::Barracks,
            _ => unreachable!(),
        };
        for (i, leader) in empire.leaders.iter().enumerate() {
            let setup = SkirmishSetup {
                rulers: vec![Some(Ruler { empire: empire.id.clone(), leader: leader.id.clone() })],
                goals: false,
                opening: if i == 0 || unit == UnitType::Warship { Opening::Waterside } else { Opening::Inland },
                ..Default::default()
            };
            let (mut game, bases) = SimRuntime::start_match(20, 12345, &setup);
            {
                let mut world = game.sim_world_mut();
                let player = world.get_player_mut(ME).unwrap();
                player.resources = ResourceBundle::splat(5000);
                player.current_age = AgeId::new("modern_age");
            }
            super::air::at_tier(&mut game, ME, unit, def.tier);
            game.step();
            let (_, building) = finish_at_nearest_site(&mut game, &bases[0], kind);
            let tick = game.current_tick();
            game.enqueue_commands(vec![command(tick + 1, 0, GameCommand::QueueUnit { building, unit_type: unit })]);
            step(&mut game, 2);
            assert_eq!(super::economy::me(&game).ordered(unit), 1, "{}", def.name);
            let mut restored = SimRuntime::restore(&game.save().unwrap()).unwrap();
            for _ in 0..=def.train_time_ticks {
                game.step();
                restored.step();
                assert_eq!(snapshot(&game).compute_hash(), snapshot(&restored).compute_hash(), "{}", def.name);
            }
            let id = snapshot(&game).entities.iter().find(|e| e.entity_type == EntityType::Unit(unit) && e.owner == Some(ME)).unwrap().id;
            assert_eq!(health(&game, id), (def.hp, def.hp), "{}", def.name);
            assert_eq!(tier_and_armor(&mut game, id), (def.tier, def.armor), "{}", def.name);
            let entity = game.sim_world_mut().get_bevy_entity(id).unwrap();
            let stats = game.world_mut().get::<CombatStats>(entity).unwrap();
            assert_eq!(stats.attack_damage, def.attack, "{}", def.name);
            assert_eq!(stats.attack_range, def.attack_range, "{}", def.name);
            assert_eq!(stats.attack_cooldown, def.attack_cooldown_ticks, "{}", def.name);
            count += 1;
        }
    }
    assert_eq!(count, 18);
}

