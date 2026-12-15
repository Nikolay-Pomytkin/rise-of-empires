//! Runtime flow: fixed ticks, stamped commands, movement, and replay equality.

use crate::*;
use shared::*;

fn position_of(snapshot: &WorldSnapshot, id: EntityId) -> [f32; 3] {
    snapshot
        .entities
        .iter()
        .find(|entity| entity.id == id)
        .map(|entity| entity.position)
        .unwrap_or_else(|| panic!("missing entity {}", id.0))
}

fn run_move(seed: u64, map: MapKind) -> (WorldSnapshot, EntityId) {
    let mut runtime = SimRuntime::init_with_map(20, seed, map);
    let layout = runtime.bootstrap_skirmish();
    let citizen = layout.citizens[0];
    let start = {
        runtime.capture_snapshot();
        position_of(runtime.get_snapshot().expect("tick 0 snapshot"), citizen)
    };

    runtime.enqueue_commands(vec![StampedCommand::new(
        1,
        PlayerId::PLAYER_1,
        0,
        GameCommand::Move {
            entities: vec![citizen],
            target_x: start[0] - 10.0,
            target_z: start[2],
            facing: None,
        },
    )]);

    for _ in 0..40 {
        runtime.step();
    }

    (runtime.get_snapshot().expect("snapshot").clone(), citizen)
}

#[test]
fn init_steps_advance_one_tick_at_a_time() {
    let mut runtime = SimRuntime::init(20, 12345);
    let layout = runtime.bootstrap_skirmish();
    assert_eq!(runtime.tick_rate(), 20);
    assert!((runtime.tick_duration() - 0.05).abs() < 1e-6);
    assert_eq!(runtime.current_tick(), 0);

    runtime.capture_snapshot();
    let snapshot = runtime.get_snapshot().expect("initial snapshot");
    assert_eq!(snapshot.tick, 0);
    // Town center, three citizens, the home forest and two stone deposits,
    // plus the forests and deposits scattered over the map.
    // Only the first four are in the snapshot: trees and peaks never
    // change, so they are read once, from the runtime.
    assert_eq!(snapshot.entities.len(), 1 + 3);
    let home = layout.forest.len() + layout.stone.len();
    assert!(runtime.nodes().len() > home, "{}", runtime.nodes().len());
    assert_eq!(snapshot.players.len(), 2);
    let player = snapshot
        .players
        .iter()
        .find(|player| player.id == PlayerId::PLAYER_1)
        .expect("player 1");
    assert_eq!(player.population, 3);
    assert_eq!(player.population_cap, 30);

    runtime.step();
    assert_eq!(runtime.current_tick(), 1);
    assert_eq!(runtime.get_snapshot().unwrap().tick, 1);

    for _ in 0..19 {
        runtime.step();
    }
    assert_eq!(runtime.current_tick(), 20);
    assert_eq!(runtime.get_snapshot().unwrap().tick, 20);
}

#[test]
fn move_command_changes_position() {
    // A fixed, clear westward lane, independent of the starting grove.
    let (snapshot, citizen) = run_move(7, MapKind::Open);
    let pos = position_of(&snapshot, citizen);
    let (sx, sz) = SimRuntime::init_with_map(20, 7, MapKind::Open)
        .bootstrap_skirmish()
        .start;
    // Forty ticks at 20 Hz, on open ground without road bonuses.
    let expected_x = sx - 3.0 - 40.0 * 2.625 / 20.0;
    assert!((pos[0] - expected_x).abs() < 0.01, "position {pos:?}");
    assert!((pos[2] - (sz + 4.0)).abs() < 0.25, "z drifted: {pos:?}");
}

#[test]
fn later_sequence_wins_when_enqueued_first() {
    let mut runtime = SimRuntime::init(20, 3);
    let layout = runtime.bootstrap_skirmish();
    let citizen = layout.citizens[0];
    runtime.capture_snapshot();
    let start = position_of(runtime.get_snapshot().unwrap(), citizen);

    // Higher sequence is inserted first. The preserved sequence must still run last.
    runtime.enqueue_commands(vec![
        StampedCommand::new(
            1,
            PlayerId::PLAYER_1,
            5,
            GameCommand::Move {
                entities: vec![citizen],
                target_x: start[0] + 1.0,
                target_z: start[2],
                facing: None,
            },
        ),
        StampedCommand::new(
            1,
            PlayerId::PLAYER_1,
            1,
            GameCommand::Move {
                entities: vec![citizen],
                target_x: start[0] + 10.0,
                target_z: start[2],
                facing: None,
            },
        ),
    ]);

    for _ in 0..40 {
        runtime.step();
    }

    let end = position_of(runtime.get_snapshot().unwrap(), citizen);
    assert!(
        end[0] > start[0] + 0.5,
        "unit should move toward the winning target, {start:?} -> {end:?}"
    );
    assert!(
        end[0] < start[0] + 1.3,
        "lower sequence target should not win, {start:?} -> {end:?}"
    );
}

#[test]
fn identical_seeded_reruns_match() {
    let (first, _) = run_move(99, MapKind::default());
    let (second, _) = run_move(99, MapKind::default());
    assert_eq!(first.compute_hash(), second.compute_hash());
    assert_eq!(
        ron::ser::to_string(&first).unwrap(),
        ron::ser::to_string(&second).unwrap()
    );
}

#[test]
fn different_seeds_still_share_move_math() {
    // Movement does not consume RNG, so two seeds with the same commands match.
    // The rerun test above is the determinism lock. This checks the hash changes
    // only when state changes: a stopped sim differs from a moved sim.
    let mut idle = SimRuntime::init(20, 99);
    idle.bootstrap_skirmish();
    for _ in 0..40 {
        idle.step();
    }
    let (moved, _) = run_move(99, MapKind::default());
    assert_ne!(
        idle.get_snapshot().unwrap().compute_hash(),
        moved.compute_hash()
    );
}

#[test]
fn replay_of_recorded_commands_repeats_checkpoint_hashes() {
    let commands = vec![StampedCommand::new(
        2,
        PlayerId::PLAYER_1,
        0,
        GameCommand::Move {
            entities: vec![EntityId::new(2)],
            target_x: 4.0,
            target_z: 4.0,
            facing: None,
        },
    )];

    let hashes = |seed| {
        let mut runtime = SimRuntime::init(20, seed);
        runtime.bootstrap_skirmish();
        runtime.enqueue_commands(commands.clone());
        let mut out = Vec::new();
        for tick in 1..=30 {
            runtime.step();
            if tick == 10 || tick == 30 {
                out.push((tick, runtime.get_snapshot().unwrap().compute_hash()));
            }
        }
        out
    };

    assert_eq!(hashes(12345), hashes(12345));
}

fn queue_citizen(tick: u64, sequence: u64, building: EntityId) -> StampedCommand {
    StampedCommand::new(
        tick,
        PlayerId::PLAYER_1,
        sequence,
        GameCommand::QueueUnit {
            building,
            unit_type: UnitType::Citizen,
        },
    )
}

fn queue_len(snapshot: &WorldSnapshot, building: EntityId) -> usize {
    snapshot
        .entities
        .iter()
        .find(|entity| entity.id == building)
        .and_then(|entity| entity.production_queue.as_ref())
        .map_or(0, |queue| queue.items.len())
}

fn player_one(snapshot: &WorldSnapshot) -> &PlayerSnapshot {
    snapshot
        .players
        .iter()
        .find(|player| player.id == PlayerId::PLAYER_1)
        .expect("player 1")
}

#[test]
fn queued_citizen_is_paid_for_and_spawns() {
    let mut runtime = SimRuntime::init(20, 12345);
    let layout = runtime.bootstrap_skirmish();
    runtime.enqueue_commands(vec![queue_citizen(1, 0, layout.town_center)]);

    runtime.step();
    let snapshot = runtime.get_snapshot().expect("snapshot");
    assert_eq!(queue_len(snapshot, layout.town_center), 1);
    assert_eq!(player_one(snapshot).resources.food, 150);
    assert_eq!(player_one(snapshot).population, 3);

    for _ in 0..60 {
        runtime.step();
    }
    let snapshot = runtime.get_snapshot().expect("snapshot");
    assert_eq!(queue_len(snapshot, layout.town_center), 0);
    assert_eq!(player_one(snapshot).population, 4);
}

#[test]
fn only_replays_with_the_old_opening_hash_keep_five_slot_training_queues() {
    use crate::components::ProductionQueue;

    let setup = SkirmishSetup::default();
    let (mut original, _) = SimRuntime::start_match(20, 7, &setup);
    original.capture_snapshot();
    let current = original.get_snapshot().unwrap().compute_hash();
    let world = original.world_mut();
    for mut queue in world.query::<&mut ProductionQueue>().iter_mut(world) {
        queue.max_size = 5;
    }
    original.capture_snapshot();
    let old = original.get_snapshot().unwrap().compute_hash();
    assert_ne!(old, current);

    for (hash, slots) in [(old, 5), (current, 10)] {
        let (mut replay, matches) = SimRuntime::start_replay(20, 7, &setup, Some(hash));
        assert!(matches);
        assert_eq!(replay.get_snapshot().unwrap().compute_hash(), hash);
        // Check later additions too, including trainers with upgrades.
        for kind in BuildingType::ALL {
            let def = replay.building_def(kind).unwrap().clone();
            if def.trains.is_empty() && !def.researches {
                continue;
            }
            let id = super::spawn_finished(&mut replay, &def, PlayerId::PLAYER_1, (0., 0.));
            let entity = replay.sim_world_mut().get_bevy_entity(id).unwrap();
            let queue = replay.world_mut().get::<ProductionQueue>(entity).unwrap();
            let expected = if def.trains.is_empty() { 5 } else { slots };
            assert_eq!(queue.max_size, expected, "{kind:?}");
        }
    }
}

#[test]
fn a_city_queues_ten_units_and_does_not_charge_for_an_eleventh() {
    let (mut runtime, layout) = super::economy::rich_runtime(12345);
    let city = layout.town_center;
    let food = player_one(runtime.get_snapshot().unwrap()).resources.food;
    runtime.enqueue_commands((0..11).map(|i| queue_citizen(1, i, city)).collect());
    runtime.step();
    let snapshot = runtime.get_snapshot().unwrap();
    assert_eq!(queue_len(snapshot, city), 10);
    // The first citizen is 50 food and each subsequent citizen costs one more.
    assert_eq!(
        food - player_one(snapshot).resources.food,
        (50..60).sum::<u32>()
    );
}

#[test]
fn queue_unit_respects_population_cap() {
    let mut runtime = SimRuntime::init(20, 12345);
    let layout = runtime.bootstrap_skirmish();
    // Population is 3; leave room for exactly two more units.
    runtime
        .sim_world_mut()
        .get_player_mut(PlayerId::PLAYER_1)
        .expect("player 1")
        .population_cap = 5;

    runtime.enqueue_commands(vec![
        queue_citizen(1, 0, layout.town_center),
        queue_citizen(1, 1, layout.town_center),
        queue_citizen(1, 2, layout.town_center),
    ]);
    runtime.step();

    let snapshot = runtime.get_snapshot().expect("snapshot");
    assert_eq!(queue_len(snapshot, layout.town_center), 2);
    // 50 and 51 food (each citizen makes the next one dearer); the rejected
    // third is not charged.
    assert_eq!(player_one(snapshot).resources.food, 200 - 50 - 51);
}

fn move_to(tick: u64, unit: EntityId, target_x: f32, target_z: f32) -> StampedCommand {
    StampedCommand::new(
        tick,
        PlayerId::PLAYER_1,
        0,
        GameCommand::Move {
            entities: vec![unit],
            target_x,
            target_z,
            facing: None,
        },
    )
}

#[test]
fn unit_stats_come_from_the_data_file() {
    let data = GameData::embedded();
    let militia = data
        .unit_defs
        .for_type(UnitType::Infantry)
        .expect("soldier def");
    let cost: ResourceBundle = militia.cost.clone().into();

    let mut runtime = SimRuntime::init(20, 12345);
    let layout = runtime.bootstrap_skirmish();
    runtime
        .sim_world_mut()
        .get_player_mut(PlayerId::PLAYER_1)
        .expect("player 1")
        .resources = ResourceBundle::new(500, 500, 500);
    // Soldiers train at a barracks.
    let barracks_def = runtime
        .building_def(BuildingType::Barracks)
        .expect("barracks def")
        .clone();
    let barracks = super::spawn_finished(
        &mut runtime,
        &barracks_def,
        PlayerId::PLAYER_1,
        (layout.start.0 + 8.0, layout.start.1 - 2.0),
    );
    runtime.enqueue_commands(vec![StampedCommand::new(
        1,
        PlayerId::PLAYER_1,
        0,
        GameCommand::QueueUnit {
            building: barracks,
            unit_type: UnitType::Infantry,
        },
    )]);

    runtime.step();
    let snapshot = runtime.get_snapshot().expect("snapshot");
    let queue = snapshot
        .entities
        .iter()
        .find(|entity| entity.id == barracks)
        .and_then(|entity| entity.production_queue.as_ref())
        .expect("barracks queue");
    assert_eq!(queue.items[0].total_ticks, militia.train_time_ticks);
    assert_eq!(player_one(snapshot).resources.food, 500 - cost.food);
    assert_eq!(player_one(snapshot).resources.wood, 500 - cost.wood);

    for _ in 0..militia.train_time_ticks {
        runtime.step();
    }
    let snapshot = runtime.get_snapshot().expect("snapshot");
    let soldier = snapshot
        .entities
        .iter()
        .find(|entity| entity.entity_type == EntityType::Unit(UnitType::Infantry))
        .expect("the soldier spawned when its train time elapsed");
    assert_eq!(soldier.health, Some((militia.hp, militia.hp)));
    assert_eq!(player_one(snapshot).population, 3 + militia.population);
}

#[test]
fn non_finite_move_target_is_ignored() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut runtime = SimRuntime::init(20, 1);
        let layout = runtime.bootstrap_skirmish();
        let citizen = layout.citizens[0];
        runtime.capture_snapshot();
        let start = position_of(runtime.get_snapshot().unwrap(), citizen);

        runtime.enqueue_commands(vec![move_to(1, citizen, bad, 0.0)]);
        for _ in 0..10 {
            runtime.step();
        }

        let end = position_of(runtime.get_snapshot().unwrap(), citizen);
        assert_eq!(start, end, "target {bad} moved the unit");
    }
}

#[test]
fn move_target_is_clamped_to_the_world() {
    // An all-land map, so nothing but the world edge stops the walk.
    let mut runtime = SimRuntime::init_with_map(20, 1, MapKind::Open);
    let layout = runtime.bootstrap_skirmish();
    let citizen = layout.citizens[0];

    runtime.enqueue_commands(vec![move_to(1, citizen, 1.0e9, -1.0e9)]);
    // Long enough to cross the whole map diagonally at citizen speed.
    for _ in 0..(WORLD_HALF_EXTENT as usize * 12) {
        runtime.step();
    }

    let end = position_of(runtime.get_snapshot().unwrap(), citizen);
    // Movement stops within its arrival threshold of the clamped corner.
    assert!(
        end[0] <= WORLD_HALF_EXTENT && end[0] > WORLD_HALF_EXTENT - 0.2,
        "{end:?}"
    );
    assert!(
        end[2] >= -WORLD_HALF_EXTENT && end[2] < -WORLD_HALF_EXTENT + 0.2,
        "{end:?}"
    );
}

#[test]
fn command_for_a_past_tick_does_not_run() {
    let mut runtime = SimRuntime::init(20, 1);
    let layout = runtime.bootstrap_skirmish();
    let citizen = layout.citizens[0];
    for _ in 0..5 {
        runtime.step();
    }
    let start = position_of(runtime.get_snapshot().unwrap(), citizen);

    runtime.enqueue_commands(vec![move_to(2, citizen, start[0] + 5.0, start[2])]);
    for _ in 0..10 {
        runtime.step();
    }

    let end = position_of(runtime.get_snapshot().unwrap(), citizen);
    assert_eq!(start, end);
}

/// Two runs whose rendered state is still identical, but whose units are
/// headed to different places, must already hash differently.
#[test]
fn hash_sees_state_the_snapshot_does_not_render() {
    let run = |distance: f32| {
        let mut runtime = SimRuntime::init(20, 1);
        let layout = runtime.bootstrap_skirmish();
        let citizen = layout.citizens[0];
        runtime.capture_snapshot();
        let start = position_of(runtime.get_snapshot().unwrap(), citizen);
        // West, over open ground (the start's mountain is to the east).
        runtime.enqueue_commands(vec![move_to(1, citizen, start[0] - distance, start[2])]);
        for _ in 0..5 {
            runtime.step();
        }
        runtime.get_snapshot().unwrap().clone()
    };

    let near = run(5.0);
    let far = run(10.0);
    assert_eq!(
        ron::ser::to_string(&near.entities).unwrap(),
        ron::ser::to_string(&far.entities).unwrap(),
        "both units have walked the same distance so far"
    );
    assert_ne!(near.sim_digest, far.sim_digest);
    assert_ne!(near.compute_hash(), far.compute_hash());
}

#[test]
fn units_stop_at_the_shore() {
    let mut runtime = SimRuntime::init(20, 12345);
    let layout = runtime.bootstrap_skirmish();
    let citizen = layout.citizens[0];
    // The other start is on another continent, across water.
    let (tx, tz) = runtime.map().starts()[1];

    runtime.enqueue_commands(vec![move_to(1, citizen, tx, tz)]);
    for _ in 0..(WORLD_HALF_EXTENT as usize * 12) {
        runtime.step();
    }

    let end = position_of(runtime.get_snapshot().unwrap(), citizen);
    assert!(
        runtime.map().is_land(end[0], end[2]),
        "walked into water: {end:?}"
    );
    let (dx, dz) = (tx - end[0], tz - end[2]);
    assert!(
        (dx * dx + dz * dz).sqrt() > 20.0,
        "crossed the sea to {end:?}"
    );
    let (sx, sz) = (end[0] - layout.start.0, end[2] - layout.start.1);
    assert!(
        (sx * sx + sz * sz).sqrt() > 10.0,
        "never left home: {end:?}"
    );
}

#[test]
fn every_seed_starts_on_land() {
    for seed in [1, 7, 99, 12345, 4242] {
        let mut runtime = SimRuntime::init(20, seed);
        let layout = runtime.bootstrap_skirmish();
        runtime.capture_snapshot();
        // Everything but the fish sites, which are out on the water.
        let fish = EntityType::ResourceNode(ResourceType::Food);
        let mut fishing = 0;
        for entity in &super::everything(&runtime) {
            if entity.entity_type == fish {
                let [x, _, z] = entity.position;
                assert!(
                    !runtime.map().is_land(x, z),
                    "seed {seed}: a fish site on land"
                );
                fishing += 1;
                continue;
            }
            let [x, _, z] = entity.position;
            assert!(
                runtime.map().is_land(x, z),
                "seed {seed}: entity {} at ({x}, {z}) is in water (start {:?})",
                entity.id.0,
                layout.start
            );
        }
        assert!(fishing >= 4, "seed {seed}: {fishing} fish sites");
    }
}

#[test]
fn a_unit_walks_on_past_a_worker_standing_on_a_turn_of_its_path() {
    use crate::components::{CitizenTask, MoveTarget, Path};
    let mut runtime = SimRuntime::init(20, 7);
    let layout = runtime.bootstrap_skirmish();
    let me = PlayerId::PLAYER_1;
    let (sx, sz) = layout.start;
    // A farmer at work on a farm west of the town, over open ground.
    let farm_def = runtime.building_def(BuildingType::Farm).unwrap().clone();
    let farm = super::spawn_finished(&mut runtime, &farm_def, me, (sx - 8.0, sz));
    let farmer = layout.citizens[0];
    runtime.enqueue_commands(vec![StampedCommand::new(
        1,
        me,
        0,
        GameCommand::Work {
            entities: vec![farmer],
            building: farm,
        },
    )]);
    for _ in 0..400 {
        runtime.step();
    }
    let at_work = runtime.sim_world_mut().get_bevy_entity(farmer).unwrap();
    assert!(
        runtime
            .world_mut()
            .get::<CitizenTask>(at_work)
            .unwrap()
            .arrived
    );
    let [wx, _, wz] = position_of(runtime.get_snapshot().unwrap(), farmer);

    // A soldier sent past, whose path turns right where the farmer stands
    // (as one planned round a building or a tree may).
    let soldier = super::spawn_unit_at(&mut runtime, UnitType::Infantry, me, (wx - 3.0, wz));
    let walking = runtime.sim_world_mut().get_bevy_entity(soldier).unwrap();
    let target = (wx + 3.0, wz);
    runtime
        .world_mut()
        .entity_mut(walking)
        .insert(MoveTarget::new(target.0, target.1));
    runtime.step();
    runtime
        .world_mut()
        .get_mut::<Path>(walking)
        .expect("a planned path")
        .waypoints = vec![(wx, wz)];

    // The farmer keeps its spot, so the soldier never stands on that turn;
    // it goes round and on to where it was sent.
    for _ in 0..400 {
        runtime.step();
    }
    let snapshot = runtime.get_snapshot().unwrap();
    let [x, _, z] = position_of(snapshot, soldier);
    assert!(
        shared::distance(x, z, target.0, target.1) < 0.2,
        "the soldier stopped at ({x}, {z}), short of {target:?}"
    );
    let [fx, _, fz] = position_of(snapshot, farmer);
    assert_eq!((fx, fz), (wx, wz), "the farmer was pushed off its spot");
}

#[test]
fn units_sent_to_one_spot_stand_apart() {
    let mut runtime = SimRuntime::init(20, 7);
    let layout = runtime.bootstrap_skirmish();
    let (sx, sz) = layout.start;
    // Send all three citizens to the same spot, then to another, one by one.
    let mut commands = vec![StampedCommand::new(
        1,
        PlayerId::PLAYER_1,
        0,
        GameCommand::Move {
            entities: layout.citizens.clone(),
            target_x: sx + 5.0,
            target_z: sz + 6.0,
            facing: None,
        },
    )];
    for (i, citizen) in layout.citizens.iter().enumerate() {
        commands.push(StampedCommand::new(
            100,
            PlayerId::PLAYER_1,
            1 + i as u64,
            GameCommand::Move {
                entities: vec![*citizen],
                target_x: sx - 5.0,
                target_z: sz + 6.0,
                facing: None,
            },
        ));
    }
    runtime.enqueue_commands(commands);

    let spread = |runtime: &SimRuntime| {
        let snapshot = runtime.get_snapshot().expect("snapshot");
        let spots: Vec<[f32; 3]> = layout
            .citizens
            .iter()
            .map(|id| position_of(snapshot, *id))
            .collect();
        let mut closest = f32::MAX;
        for (i, a) in spots.iter().enumerate() {
            for b in &spots[..i] {
                closest = closest.min(shared::distance(a[0], a[2], b[0], b[2]));
            }
        }
        closest
    };
    for _ in 0..99 {
        runtime.step();
    }
    // As a group: a formation.
    assert!(
        // Never closer than the spacing (less float rounding).
        spread(&runtime) >= 0.6 - 1e-3,
        "group spacing {}",
        spread(&runtime)
    );
    for _ in 0..150 {
        runtime.step();
    }
    // One at a time to the same point: they push each other apart.
    assert!(
        spread(&runtime) >= 0.55,
        "crowd spacing {}",
        spread(&runtime)
    );
}

#[test]
fn a_match_seats_humans_before_computer_opponents() {
    let setup = SkirmishSetup {
        extra_humans: 1,
        ..SkirmishSetup::against_ai(1, AiDifficulty::Easy)
    };
    let (mut runtime, bases) = SimRuntime::start_match(20, 4242, &setup);

    let players: Vec<PlayerId> = bases.iter().map(|base| base.player).collect();
    assert_eq!(players, vec![PlayerId(1), PlayerId(2), PlayerId(3)]);
    assert_eq!(
        runtime.ai_players(),
        vec![(PlayerId(3), AiDifficulty::Easy)]
    );

    // Player 2 is a human: their citizens stand still until ordered, and
    // obey player 2 but not player 1.
    let citizen = bases[1].citizens[0];
    runtime.capture_snapshot();
    let start = position_of(runtime.get_snapshot().expect("tick 0"), citizen);
    let order = |tick, player| {
        StampedCommand::new(
            tick,
            player,
            0,
            GameCommand::Move {
                entities: vec![citizen],
                target_x: start[0] - 8.0,
                target_z: start[2],
                facing: None,
            },
        )
    };

    runtime.enqueue_commands(vec![order(1, PlayerId::PLAYER_1)]);
    for _ in 0..40 {
        runtime.step();
    }
    let ignored = position_of(runtime.get_snapshot().expect("snapshot"), citizen);
    assert_eq!(ignored, start, "player 1 moved player 2's citizen");

    runtime.enqueue_commands(vec![order(41, PlayerId(2))]);
    for _ in 0..40 {
        runtime.step();
    }
    let moved = position_of(runtime.get_snapshot().expect("snapshot"), citizen);
    assert!(moved[0] < start[0] - 1.0, "{start:?} -> {moved:?}");
}

#[test]
fn start_skirmish_is_start_match_for_one_human() {
    let setup = SkirmishSetup::against_ai(2, AiDifficulty::Medium);
    let (mut skirmish, base) = SimRuntime::start_skirmish(20, 99, &setup);
    let (mut full, bases) = SimRuntime::start_match(20, 99, &setup);
    assert_eq!(base.town_center, bases[0].town_center);
    assert_eq!(bases.len(), 3);

    for _ in 0..100 {
        skirmish.step();
        full.step();
    }
    assert_eq!(
        skirmish.get_snapshot().expect("snapshot").compute_hash(),
        full.get_snapshot().expect("snapshot").compute_hash()
    );
}
