//! Saving a match and carrying it on.

use bevy_ecs::prelude::*;
use shared::{
    AiDifficulty, BuildingType, EntityId, GameCommand, MapKind, PlayerId, SkirmishSetup,
    StampedCommand, Stance, UnitType,
};

use super::spawn_unit_at;

use crate::save::accounted_for;
use crate::systems::Strategy;
use crate::{RestoreError, SavedMatch, SimRuntime};

const TICK_RATE: u32 = 20;

fn setup(map: MapKind, opponents: u8, difficulty: AiDifficulty) -> SkirmishSetup {
    SkirmishSetup {
        map,
        ai_opponents: opponents,
        difficulty,
        ..SkirmishSetup::default()
    }
}

fn hash(runtime: &SimRuntime) -> u64 {
    runtime.get_snapshot().expect("a snapshot").compute_hash()
}

/// The save as a file holds it, read back.
fn through_a_file(saved: &SavedMatch) -> SavedMatch {
    let text = ron::ser::to_string(saved).expect("a save is written");
    ron::from_str(&text).expect("and read back")
}

/// Run `runtime` to each of `at`, and there save it, restore the save and
/// check the restored match runs on for `after` ticks exactly as the one
/// saved does. The original goes on from where the comparison left it.
pub(super) fn carried_on_from(mut runtime: SimRuntime, at: &[u64], after: u64) -> SimRuntime {
    for &tick in at {
        assert!(runtime.current_tick() <= tick, "tick {tick} has passed");
        while runtime.current_tick() < tick {
            runtime.step();
        }
        let saved = runtime.save().expect("a match that was set up");
        let mut restored = SimRuntime::restore(&through_a_file(&saved)).expect("restores");
        assert_eq!(restored.current_tick(), tick);
        // What the player is shown on carrying on is what they saved.
        assert_eq!(hash(&runtime), hash(&restored), "as saved at tick {tick}");
        for step in 1..=after {
            runtime.step();
            restored.step();
            assert_eq!(
                hash(&runtime),
                hash(&restored),
                "saved at tick {tick}, apart {step} ticks later"
            );
        }
    }
    runtime
}

#[test]
fn a_restored_match_runs_on_as_the_saved_one_would_have() {
    // Opponents at war on open land: citizens at work, building, research,
    // armies on the march and fighting, cities falling.
    let open = setup(MapKind::Open, 3, AiDifficulty::Hard);
    let (runtime, _) = SimRuntime::start_match(TICK_RATE, 77, &open);
    carried_on_from(runtime, &[1, 500, 2_500, 6_000, 12_000], 400);
}

#[test]
fn pre_city_mine_resources_still_match_saved_worlds() {
    // World fingerprints recorded on 0.18.0. The first has fair starts
    // with the previous generator, the second explicitly opts out.
    for (map, rivals, fair_starts, geography, expected) in [
        (
            MapKind::TwinBays,
            3,
            true,
            shared::Geography::Varied,
            12_604_270_223_773_933_133,
        ),
        (
            MapKind::Islands,
            1,
            false,
            shared::Geography::CURRENT,
            10_043_502_392_383_642_635,
        ),
    ] {
        let game = SkirmishSetup {
            geography,
            fair_starts,
            ..setup(map, rivals, AiDifficulty::Hard)
        };
        let (mut runtime, _) = SimRuntime::start_match(TICK_RATE, 7, &game);
        runtime.step();
        assert_eq!(runtime.save().unwrap().world, expected);
    }
}

#[test]
fn riverlands_keeps_the_same_random_opening_on_restore() {
    let mut game = setup(MapKind::Riverlands, 2, AiDifficulty::Easy);
    game.opening = shared::Opening::Random;
    let (runtime, _) = SimRuntime::start_match(TICK_RATE, 7, &game);
    assert_eq!(runtime.map().opening(), game.opening.resolve(7));
    carried_on_from(runtime, &[120], 20);
}

#[test]
fn a_match_across_the_sea_is_restored_too() {
    // Islands: fishing boats, dockyards, units rowing across the sea
    // loading and landing.
    let islands = setup(MapKind::Islands, 2, AiDifficulty::Hard);
    let (runtime, _) = SimRuntime::start_match(TICK_RATE, 4242, &islands);
    carried_on_from(runtime, &[3_000, 9_000, 15_000], 400);
}

#[test]
fn a_countdown_for_the_land_carries_over() {
    // Saved as it runs, and again just before it wins the match.
    let runtime = super::territory::counting_down();
    let ends = runtime.get_snapshot().unwrap().players[0].wins_at;
    let ends = ends.expect("a countdown");
    let runtime = carried_on_from(runtime, &[ends - 3_000, ends - 100], 200);
    let won = &runtime.get_snapshot().unwrap().players[0];
    assert_eq!(won.status, shared::PlayerStatus::Won);
    assert_eq!(won.wins_at, Some(ends));
}

#[test]
fn a_match_saved_before_there_was_a_countdown_is_carried_on() {
    let mut runtime = super::territory::counting_down();
    let saved = ron::ser::to_string(&runtime.save().expect("a match")).unwrap();
    let player = &runtime.get_snapshot().unwrap().players[0];
    let ends = player.wins_at.expect("a countdown");
    let mut older = saved.replace(&format!("wins_at:Some({ends}),"), "");
    older = older.replace("wins_at:None,", "");
    older = older.replace("classic:(land:Idle,wonders:Idle),", "");
    let rules = ron::to_string(&shared::MatchRules::default()).unwrap();
    older = older.replace(&format!("rules:{rules},"), "");
    assert!(!older.contains("classic:") && !older.contains("rules:"));
    for player in &runtime.get_snapshot().unwrap().players {
        older = older.replace(&format!("settled_share:{},", player.settled_share), "");
    }
    assert!(!older.contains("wins_at") && !older.contains("settled_share"));
    let older: SavedMatch = ron::from_str(&older).expect("reads without them");
    let mut restored = SimRuntime::restore(&older).expect("restores");
    // It starts at the next count of the land, from the full time.
    for _ in 0..20 {
        restored.step();
    }
    let player = &restored.get_snapshot().unwrap().players[0];
    assert!(player.wins_at.is_some_and(|tick| tick > ends));
}

#[test]
fn orders_that_wait_carry_over() {
    let open = SkirmishSetup {
        extra_humans: 1,
        ..setup(MapKind::Open, 0, AiDifficulty::Easy)
    };
    let (mut runtime, bases) = SimRuntime::start_match(TICK_RATE, 77, &open);
    runtime.capture_snapshot();
    let me = PlayerId::PLAYER_1;
    let (x, z) = bases[0].start;
    let citizens = &bases[0].citizens;
    let army: Vec<EntityId> = (0..5)
        .map(|i| {
            spawn_unit_at(
                &mut runtime,
                UnitType::Infantry,
                me,
                (x + 5.0, z + i as f32),
            )
        })
        .collect();
    let site = super::economy::find_site(&runtime, &bases[0], BuildingType::Farm, |_, _| true);
    let go = |units: &[EntityId], dx: f32, dz: f32, facing| GameCommand::Move {
        entities: units.to_vec(),
        target_x: x + dx,
        target_z: z + dz,
        facing,
    };
    let orders = [
        go(&army, -8.0, 3.0, None),
        go(&army, 6.0, 9.0, Some([0.0, 1.0])),
        go(&army, 9.0, -7.0, None),
        super::economy::build(citizens, BuildingType::Farm, site),
        go(citizens, -6.0, -6.0, None),
    ];
    let stamped = orders
        .into_iter()
        .enumerate()
        .map(|(sequence, order)| StampedCommand::new(1, me, sequence as u64, order.queued()));
    runtime.enqueue_commands(stamped.collect());
    runtime.step();
    let saved = runtime.save().expect("a match that was set up");
    let waits = |unit: &&crate::save::SavedEntity| unit.orders.is_some();
    let waiting = saved.entities.iter().filter(waits).count();
    assert_eq!(waiting, army.len() + citizens.len());
    // Before the first, on the way, and between one and the next.
    let runtime = carried_on_from(runtime, &[2], 60);
    let runtime = carried_on_from(runtime, &[90], 100);
    carried_on_from(runtime, &[200], 300);
}

#[test]
fn a_bell_carries_over_during_the_walk_and_stay() {
    let (mut runtime, base) =
        SimRuntime::start_skirmish(TICK_RATE, 9, &setup(MapKind::Open, 0, AiDifficulty::Medium));
    let city = base.town_center;
    runtime.capture_snapshot();
    let (_, farm) = super::economy::finish_at_nearest_site(&mut runtime, &base, BuildingType::Farm);
    let me = PlayerId::PLAYER_1;
    runtime.enqueue_commands(vec![
        StampedCommand::new(
            1,
            me,
            1,
            GameCommand::Work {
                entities: base.citizens.clone(),
                building: farm,
            },
        ),
        StampedCommand::new(2, me, 2, GameCommand::TownBell { city }),
        StampedCommand::new(60, me, 3, GameCommand::AllClear { city }),
    ]);
    let id = base.citizens[0];
    let activity = |r: &SimRuntime| {
        super::combat::entity(r, id)
            .unwrap()
            .citizen
            .clone()
            .unwrap()
    };
    runtime.step();
    runtime.step();
    assert_eq!(
        activity(&runtime).activity,
        shared::CitizenActivity::ToShelter
    );
    let runtime = carried_on_from(runtime, &[2], 38);
    assert_eq!(
        activity(&runtime).activity,
        shared::CitizenActivity::Sheltered
    );
    let runtime = carried_on_from(runtime, &[40], 20);
    assert_eq!(activity(&runtime).building, Some(farm));
    carried_on_from(runtime, &[60], 40);
}

#[test]
fn units_waiting_for_their_paths_carry_over() {
    // More searching asked for than a player gets at once: saved with some
    // of the army waiting its turn and the player's searching spent, the
    // match gives each its path on the same tick as the one saved does.
    let (mut runtime, army, _, across) = super::paths::an_army_and_a_place_out_of_reach();
    super::paths::send(&mut runtime, PlayerId::PLAYER_1, &army, across);
    runtime.step();
    let waiting = |saved: &SavedMatch| {
        saved
            .entities
            .iter()
            .filter(|unit| unit.path_due.is_some())
            .count()
    };
    let saved = runtime.save().expect("a match that was set up");
    assert!(waiting(&saved) > 0, "some of the army waits");
    assert!(!saved.path_work.is_empty(), "and the searching is spent");
    let runtime = carried_on_from(runtime, &[1], 5);
    let runtime = carried_on_from(runtime, &[8], 5);
    let mut runtime = carried_on_from(runtime, &[16], 80);
    let saved = runtime.save().expect("a match that was set up");
    assert_eq!(waiting(&saved), 0, "every one has had its turn");
    assert!(saved.path_work.is_empty(), "and the player is caught up");
}

#[test]
fn the_players_own_orders_carry_over() {
    // Orders that keep state of their own between ticks: citizens sent off
    // in formation, a scout exploring, soldiers on patrol and holding
    // ground. And a command still waiting for its tick when the match is
    // saved.
    let (mut runtime, base) = SimRuntime::start_skirmish(
        TICK_RATE,
        9,
        &setup(MapKind::EastWest, 1, AiDifficulty::Medium),
    );
    let me = PlayerId::PLAYER_1;
    let (x, z) = base.start;
    let spot = |runtime: &SimRuntime, dx: f32, dz: f32| {
        runtime
            .map()
            .nearest_land(x + dx, z + dz, 6)
            .expect("land by the town center")
    };
    let at = spot(&runtime, 3.0, 3.0);
    let scout = spawn_unit_at(&mut runtime, UnitType::Scout, me, at);
    let mut soldiers = Vec::new();
    for step in 0..4 {
        let at = spot(&runtime, -3.0 - step as f32, 3.0);
        soldiers.push(spawn_unit_at(&mut runtime, UnitType::Infantry, me, at));
    }
    let at = spot(&runtime, 3.0, -4.0);
    let archer = spawn_unit_at(&mut runtime, UnitType::Archer, me, at);
    let order = |tick, sequence, command| StampedCommand::new(tick, me, sequence, command);
    runtime.enqueue_commands(vec![
        order(
            2,
            0,
            GameCommand::Explore {
                scouts: vec![scout],
            },
        ),
        order(
            2,
            1,
            GameCommand::Move {
                entities: base.citizens.clone(),
                target_x: x + 9.0,
                target_z: z + 6.0,
                facing: Some([1.0, 0.0]),
            },
        ),
        order(
            2,
            2,
            GameCommand::Patrol {
                entities: soldiers,
                target_x: x + 10.0,
                target_z: z - 6.0,
            },
        ),
        order(
            2,
            3,
            GameCommand::SetStance {
                entities: vec![archer],
                stance: Stance::HoldGround,
            },
        ),
        // Waiting when the match is saved at tick 30.
        order(
            45,
            4,
            GameCommand::Move {
                entities: base.citizens[..2].to_vec(),
                target_x: x - 8.0,
                target_z: z - 5.0,
                facing: None,
            },
        ),
    ]);
    let runtime = carried_on_from(runtime, &[30, 400, 1_500], 300);
    let snapshot = runtime.get_snapshot().expect("a snapshot");
    let exploring = snapshot
        .entities
        .iter()
        .any(|entity| entity.id == scout && entity.exploring);
    assert!(exploring, "the scout is still exploring");
}

#[test]
fn a_match_saved_right_after_it_is_restored_is_the_same_save() {
    let (mut runtime, _) =
        SimRuntime::start_match(TICK_RATE, 5, &setup(MapKind::Open, 2, AiDifficulty::Hard));
    for _ in 0..1_200 {
        runtime.step();
    }
    let saved = runtime.save().expect("a match that was set up");
    let first = ron::ser::to_string(&saved).expect("written");
    let mut restored = SimRuntime::restore(&through_a_file(&saved)).expect("restores");
    let again = ron::ser::to_string(&restored.save().expect("set up")).expect("written");
    assert_eq!(first, again);
}

#[test]
fn matches_saved_before_fair_starts_find_their_world() {
    // What the map, the trees, the fish and all came to then, for four.
    let before = [
        ("Islands", 2024, 5184993258859162913),
        ("EastWest", 99, 4098986554549064385),
        ("Riverlands", 12345, 17647946184841146161),
    ];
    for (map, seed, world) in before {
        // The setup as a save from then has it.
        let setup = format!("(map: {map}, ai_opponents: 3, difficulty: Hard)");
        let setup: SkirmishSetup = ron::from_str(&setup).expect("a setup");
        let (mut runtime, _) = SimRuntime::start_match(TICK_RATE, seed, &setup);
        let saved = runtime.save().expect("a match that was set up");
        assert_eq!(saved.world, world, "{map}");
        // And a new match on the same map isn't that one.
        let fair = SkirmishSetup {
            fair_starts: true,
            ..setup
        };
        let (mut runtime, _) = SimRuntime::start_match(TICK_RATE, seed, &fair);
        let now = runtime.save().expect("a match that was set up");
        assert_ne!(now.world, world, "{map}");
        assert!(SimRuntime::restore(&through_a_file(&now)).is_ok(), "{map}");
    }
}

#[test]
fn opponents_keep_whom_they_lead_and_how_they_play() {
    // A match whose opponents lead others than this version would deal
    // them, as one saved by another version may be.
    let game = setup(MapKind::Open, 2, AiDifficulty::Hard);
    let (caesar, sejong) = (
        super::empires::ruler("romans", "julius_caesar"),
        super::empires::ruler("koreans", "sejong"),
    );
    let led = vec![None, Some(caesar), Some(sejong)];
    let empires = crate::load_empire_data();
    let dealt = crate::rulers_of(&game, 5, &empires);
    assert!(dealt[1] != led[1] && dealt[2] != led[2]);

    let (runtime, _) = SimRuntime::begin(TICK_RATE, 5, &game, Some(led.clone()));
    let styles =
        |runtime: &SimRuntime| [2, 3].map(|id| runtime.ai_profile(PlayerId(id)).unwrap().strategy);
    let theirs = [Strategy::Warmonger, Strategy::Isolationist];
    assert_eq!(styles(&runtime), theirs);
    // Carried on, they play on as they would have.
    let mut runtime = carried_on_from(runtime, &[1, 1_500, 4_000], 400);

    let before = runtime.get_snapshot().unwrap().clone();
    let saved = through_a_file(&runtime.save().expect("a match that was set up"));
    let mut restored = SimRuntime::restore(&saved).expect("restores");
    assert_eq!(styles(&restored), theirs);
    let after = restored.get_snapshot().unwrap().clone();
    for ((old, new), led) in before.players.iter().zip(&after.players).zip(&led) {
        assert_eq!(&new.ruler, led, "player {}", new.id.0);
        // Nothing is added to their stock a second time.
        assert_eq!(new.resources, old.resources, "player {}", new.id.0);
    }
    // And their bonuses are those of whom they lead.
    let modifiers = |restored: &mut SimRuntime, id| {
        let world = restored.world_mut();
        let modifiers = world.resource::<crate::PlayerModifiers>();
        modifiers.get(PlayerId(id)).clone()
    };
    let caesars = modifiers(&mut restored, 2);
    assert_eq!(caesars.attack_percent.get(&UnitType::Infantry), Some(&10));
    let sejongs = modifiers(&mut restored, 3);
    assert_eq!(sejongs.attack_percent.get(&UnitType::Infantry), None);
    assert_eq!(sejongs.attrition_bonus, caesars.attrition_bonus + 1);
}

#[test]
fn a_save_of_another_world_is_refused() {
    let (mut runtime, _) =
        SimRuntime::start_match(TICK_RATE, 5, &setup(MapKind::Open, 1, AiDifficulty::Easy));
    runtime.step();
    let saved = runtime.save().expect("a match that was set up");

    // As a version of the game that made another map from the seed would
    // find it.
    let elsewhere = SavedMatch {
        seed: saved.seed + 1,
        ..saved.clone()
    };
    assert_eq!(
        SimRuntime::restore(&elsewhere).err(),
        Some(RestoreError::OtherWorld)
    );

    // And a save whose opponents are not the match's.
    let fewer = SavedMatch {
        opponents: Vec::new(),
        ..saved.clone()
    };
    assert!(matches!(
        SimRuntime::restore(&fewer),
        Err(RestoreError::Damaged(_))
    ));

    // And one with an id no match has given out.
    let mut nobody = saved.clone();
    nobody.entities[0].id = 0;
    let too_many = SavedMatch {
        next_id: 1 << 40,
        ..saved.clone()
    };
    for wrong in [nobody, too_many] {
        assert!(matches!(
            SimRuntime::restore(&wrong),
            Err(RestoreError::Damaged(_))
        ));
    }
    assert!(SimRuntime::restore(&saved).is_ok());
}

#[test]
fn a_world_with_no_setup_has_nothing_to_save() {
    let mut runtime = SimRuntime::init(TICK_RATE, 1);
    runtime.bootstrap_skirmish();
    assert!(runtime.save().is_none());
}

#[test]
fn every_component_in_a_match_is_saved_or_made_again() {
    // A long match between hard opponents has most of what the game has.
    let (mut runtime, _) = SimRuntime::start_match(
        TICK_RATE,
        4242,
        &setup(MapKind::Islands, 2, AiDifficulty::Hard),
    );
    for _ in 0..6_000 {
        runtime.step();
    }
    let known = accounted_for();
    let world = runtime.world_mut();
    let mut with_ids = world.query_filtered::<Entity, With<crate::SimEntity>>();
    let entities: Vec<Entity> = with_ids.iter(world).collect();
    for entity in entities {
        for (_id, info) in world.inspect_entity(entity).expect("it is there") {
            let kind = info.type_id().expect("a Rust type");
            assert!(
                known.contains(&kind),
                "{} is neither saved nor made again: add it to `saved_entity!` in save.rs",
                info.name()
            );
        }
    }
}

#[test]
fn every_kind_of_value_survives_the_file() {
    use crate::components::*;
    use shared::{EntityId, NodeClaim, RallyPoint, ResourceBundle, ResourceType};

    // Values a match between opponents may never hold: each order, task
    // and rally point, and numbers text could get wrong.
    let awkward = [0.1 + 0.2, -0.0, 1.0e-7, f32::MAX, -123_456.79, 1.0 / 3.0];
    let orders = [
        CombatOrder::None,
        CombatOrder::Attack(EntityId::new(7)),
        CombatOrder::AttackMove { x: 0.3, z: -9.25 },
        CombatOrder::Patrol {
            from: (awkward[0], awkward[1]),
            to: (awkward[2], awkward[5]),
            outbound: true,
        },
    ];
    let tasks = [
        Task::Idle,
        Task::Build(EntityId::new(3)),
        Task::Work {
            building: EntityId::new(4),
            slot: 2,
        },
        Task::Repair(EntityId::new(5)),
    ];
    let rallies = [
        RallyPoint::Ground {
            x: 1.5,
            z: awkward[4],
        },
        RallyPoint::Building(EntityId::new(11)),
    ];
    let mut entities = Vec::new();
    for (index, &number) in awkward.iter().enumerate() {
        let mut explorer = Explorer::default();
        explorer.start();
        explorer.goal = Some((3, -4));
        explorer.skipped.insert((-7, 2));
        explorer.skipped.insert((8, 8));
        let mut queue = ProductionQueue::new(5);
        queue.rally = Some(rallies[index % rallies.len()]);
        queue.items.push(ProductionItem::research(
            "bronze_working",
            ResourceBundle::new(1, 2, 3),
            40,
        ));
        let mut workplace = Workplace::new(ResourceType::Wood, 4, 60, TICK_RATE);
        workplace.nodes.push(NodeClaim {
            node: EntityId::new(21),
            x: number,
            z: 2.0,
            stand: (number, -number),
            second: (index % 2 == 0).then_some((0.5, number)),
        });
        entities.push(crate::SavedEntity {
            id: index as u64 + 1,
            position: Some(SimPosition::with_height(number, 0.0, -number)),
            velocity: Some(Velocity::new(number, number)),
            move_target: Some(MoveTarget::new(number, 2.0 * number)),
            path: Some(Path {
                waypoints: vec![(number, 1.0), (2.0, number)],
                escape: (index % 2 == 1).then_some((4, -4)),
            }),
            facing: Some(Facing {
                spot: (number, number),
                toward: (0.0, 1.0),
            }),
            combatant: Some(Combatant {
                order: orders[index % orders.len()],
                stance: Stance::Aggressive,
                target: Some(EntityId::new(9)),
                anchor: Some((number, 3.0)),
                chase: None,
                strikes: 12,
                in_range: true,
                provoked_by: Some(EntityId::new(2)),
                flak: Some(EntityId::new(6)),
                flak_cooldown: 7,
            }),
            task: Some(CitizenTask {
                task: tasks[index % tasks.len()],
                goal: (number, 1.0),
                facing: (1.0, number),
                arrived: index % 2 == 0,
            }),
            rallying: Some(Rallying(rallies[index % rallies.len()])),
            explorer: Some(explorer),
            queue: Some(queue),
            workplace: Some(workplace),
            citizen: Some(Citizen),
            repath: Some(Repath),
            path_due: Some(PathDue {
                since: index as u64,
            }),
            unreached: Some(Unreached),
            new_task: index % 2 == 0,
            new_target: index % 3 == 0,
            ..crate::SavedEntity::default()
        });
    }
    let text = ron::ser::to_string(&entities).expect("written");
    let read: Vec<crate::SavedEntity> = ron::from_str(&text).expect("read back");
    // Debug prints every float exactly enough to tell two apart.
    assert_eq!(format!("{entities:?}"), format!("{read:?}"));
    let bits = |entities: &[crate::SavedEntity]| -> Vec<u32> {
        entities
            .iter()
            .filter_map(|entity| entity.position)
            .flat_map(|position| [position.x.to_bits(), position.z.to_bits()])
            .collect()
    };
    assert_eq!(bits(&entities), bits(&read));
}

#[test]
fn saved_training_queues_use_the_current_capacity_without_losing_progress() {
    let (mut runtime, base) =
        SimRuntime::start_skirmish(TICK_RATE, 5, &setup(MapKind::Open, 1, AiDifficulty::Easy));
    runtime.enqueue_commands(vec![StampedCommand::new(
        1,
        PlayerId::PLAYER_1,
        0,
        GameCommand::QueueUnit {
            building: base.town_center,
            unit_type: UnitType::Citizen,
        },
    )]);
    runtime.step();
    let mut saved = runtime.save().unwrap();
    let city = saved
        .entities
        .iter_mut()
        .find(|e| e.id == base.town_center.0)
        .unwrap();
    let queue = city.queue.as_mut().unwrap();
    assert_eq!(queue.max_size, 10);
    assert_eq!(queue.items.len(), 1);
    queue.max_size = 5;
    city.researcher = None;
    let mut restored = SimRuntime::restore(&through_a_file(&saved)).unwrap();
    assert_eq!(hash(&runtime), hash(&restored));
    let again = restored.save().unwrap();
    let city = again
        .entities
        .iter()
        .find(|e| e.id == base.town_center.0)
        .unwrap();
    assert!(city.researcher.is_some());
}

#[test]
fn a_saved_unit_uses_the_current_speed_of_its_tier() {
    let (mut runtime, _) =
        SimRuntime::start_match(TICK_RATE, 5, &setup(MapKind::Open, 1, AiDifficulty::Easy));
    let mut saved = runtime.save().unwrap();
    let citizen = saved
        .entities
        .iter_mut()
        .filter_map(|e| e.unit.as_mut())
        .find(|u| u.unit_type == UnitType::Citizen)
        .unwrap();
    let speed = citizen.move_speed;
    citizen.move_speed = 3.5;
    let mut restored = SimRuntime::restore(&through_a_file(&saved)).unwrap();
    let again = restored.save().unwrap();
    let citizen = again
        .entities
        .iter()
        .filter_map(|e| e.unit.as_ref())
        .find(|u| u.unit_type == UnitType::Citizen)
        .unwrap();
    assert_eq!(citizen.move_speed, speed);
}

#[test]
fn an_old_city_expands_only_into_free_ground() {
    let (mut runtime, _) =
        SimRuntime::start_match(TICK_RATE, 5, &setup(MapKind::Open, 1, AiDifficulty::Easy));
    let mut saved = runtime.save().unwrap();
    let city = saved
        .entities
        .iter_mut()
        .find(|e| e.town_center.is_some())
        .unwrap();
    let id = city.id;
    city.building.as_mut().unwrap().footprint = 4;
    city.spawn_point = Some(crate::components::SpawnPoint::in_front(4));
    let at = city.position.as_ref().unwrap();
    let (x, z) = (at.x, at.z);
    let mut restored = SimRuntime::restore(&through_a_file(&saved)).unwrap();
    let again = restored.save().unwrap();
    let city = again.entities.iter().find(|e| e.id == id).unwrap();
    assert_eq!(city.building.as_ref().unwrap().footprint, 5);
    assert_eq!(city.spawn_point.as_ref().unwrap().offset_x, -3.1);
    let other = saved
        .entities
        .iter_mut()
        .find(|e| e.town_center.is_some() && e.id != id)
        .unwrap();
    let pos = other.position.as_mut().unwrap();
    pos.x = x + 4.5;
    pos.z = z;
    assert!(matches!(
        SimRuntime::restore(&saved),
        Err(RestoreError::OtherWorld)
    ));
}
