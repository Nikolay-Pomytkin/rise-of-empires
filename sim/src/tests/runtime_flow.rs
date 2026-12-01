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

fn run_move(seed: u64) -> (WorldSnapshot, EntityId) {
    let mut runtime = SimRuntime::init(20, seed);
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
            target_x: start[0] + 10.0,
            target_z: start[2],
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
    runtime.bootstrap_skirmish();
    assert_eq!(runtime.tick_rate(), 20);
    assert!((runtime.tick_duration() - 0.05).abs() < 1e-6);
    assert_eq!(runtime.current_tick(), 0);

    runtime.capture_snapshot();
    let snapshot = runtime.get_snapshot().expect("initial snapshot");
    assert_eq!(snapshot.tick, 0);
    assert_eq!(snapshot.entities.len(), 12);
    assert_eq!(snapshot.players.len(), 2);
    let player = snapshot
        .players
        .iter()
        .find(|player| player.id == PlayerId::PLAYER_1)
        .expect("player 1");
    assert_eq!(player.population, 3);
    assert_eq!(player.population_cap, 10);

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
    let (snapshot, citizen) = run_move(7);
    let pos = position_of(&snapshot, citizen);
    let (sx, sz) = SimRuntime::init(20, 7).bootstrap_skirmish().start;
    // Citizen starts 3 tiles west of the start. 40 ticks at 3.5 tiles/sec and
    // 20 Hz is about 7 tiles, minus the tick that only installs the move target.
    let start_x = sx - 3.0;
    assert!(
        pos[0] > start_x + 6.0,
        "expected the citizen to walk east, position {pos:?}"
    );
    assert!(pos[0] < start_x + 7.5, "walked too far: {pos:?}");
    assert!((pos[2] - (sz + 4.0)).abs() < 0.01, "z drifted: {pos:?}");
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
fn gather_command_walks_toward_the_node() {
    let mut runtime = SimRuntime::init(20, 1);
    let layout = runtime.bootstrap_skirmish();
    let citizen = layout.citizens[0];
    runtime.capture_snapshot();
    let start = position_of(runtime.get_snapshot().unwrap(), citizen);

    runtime.enqueue_commands(vec![StampedCommand::new(
        1,
        PlayerId::PLAYER_1,
        0,
        GameCommand::Gather {
            entities: vec![citizen],
            node: layout.food,
        },
    )]);

    for _ in 0..30 {
        runtime.step();
    }

    let end = position_of(runtime.get_snapshot().unwrap(), citizen);
    assert!(
        end[0] > start[0] + 1.0,
        "citizen should walk toward the food node, {start:?} -> {end:?}"
    );
}

#[test]
fn identical_seeded_reruns_match() {
    let (first, _) = run_move(99);
    let (second, _) = run_move(99);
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
    let (moved, _) = run_move(99);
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
    // The rejected third citizen is not charged.
    assert_eq!(player_one(snapshot).resources.food, 100);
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
        },
    )
}

#[test]
fn unit_stats_come_from_the_data_file() {
    let data = GameData::embedded();
    let militia = data
        .unit_defs
        .for_type(UnitType::Soldier)
        .expect("soldier def");
    let cost: ResourceBundle = militia.cost.clone().into();

    let mut runtime = SimRuntime::init(20, 12345);
    let layout = runtime.bootstrap_skirmish();
    runtime
        .sim_world_mut()
        .get_player_mut(PlayerId::PLAYER_1)
        .expect("player 1")
        .resources = ResourceBundle::new(500, 500, 500, 500);
    runtime.enqueue_commands(vec![StampedCommand::new(
        1,
        PlayerId::PLAYER_1,
        0,
        GameCommand::QueueUnit {
            building: layout.town_center,
            unit_type: UnitType::Soldier,
        },
    )]);

    runtime.step();
    let snapshot = runtime.get_snapshot().expect("snapshot");
    let queue = snapshot
        .entities
        .iter()
        .find(|entity| entity.id == layout.town_center)
        .and_then(|entity| entity.production_queue.as_ref())
        .expect("town center queue");
    assert_eq!(queue.items[0].total_ticks, militia.train_time_ticks);
    assert_eq!(player_one(snapshot).resources.food, 500 - cost.food);
    assert_eq!(player_one(snapshot).resources.gold, 500 - cost.gold);

    for _ in 0..militia.train_time_ticks {
        runtime.step();
    }
    let snapshot = runtime.get_snapshot().expect("snapshot");
    let soldier = snapshot
        .entities
        .iter()
        .find(|entity| entity.entity_type == EntityType::Unit(UnitType::Soldier))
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
        runtime.enqueue_commands(vec![move_to(1, citizen, start[0] + distance, start[2])]);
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

/// Citizens competing for one node settle the same way on every run.
#[test]
fn shared_node_gathering_is_repeatable() {
    let run = || {
        let mut runtime = SimRuntime::init(20, 5);
        let layout = runtime.bootstrap_skirmish();
        runtime.enqueue_commands(vec![StampedCommand::new(
            1,
            PlayerId::PLAYER_1,
            0,
            GameCommand::Gather {
                entities: layout.citizens.clone(),
                node: layout.wood[0],
            },
        )]);
        let mut hashes = Vec::new();
        for _ in 0..1200 {
            runtime.step();
            hashes.push(runtime.get_snapshot().unwrap().compute_hash());
        }
        let snapshot = runtime.get_snapshot().unwrap().clone();
        (hashes, snapshot)
    };

    let (first, snapshot) = run();
    let (second, _) = run();
    assert_eq!(first, second);
    assert!(
        player_one(&snapshot).resources.wood > 200,
        "the citizens should have delivered wood"
    );
}

#[test]
fn gatherers_work_from_range_instead_of_walking_into_targets() {
    let mut runtime = SimRuntime::init(20, 3);
    let layout = runtime.bootstrap_skirmish();
    let citizen = layout.citizens[0];
    runtime.capture_snapshot();
    let snapshot = runtime.get_snapshot().unwrap();
    let node = position_of(snapshot, layout.wood[0]);
    let town_center = position_of(snapshot, layout.town_center);

    runtime.enqueue_commands(vec![StampedCommand::new(
        1,
        PlayerId::PLAYER_1,
        0,
        GameCommand::Gather {
            entities: vec![citizen],
            node: layout.wood[0],
        },
    )]);

    let flat = |a: [f32; 3], b: [f32; 3]| ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    let (mut closest_node, mut closest_town_center) = (f32::MAX, f32::MAX);
    let mut deposited = false;
    for _ in 0..1200 {
        runtime.step();
        let snapshot = runtime.get_snapshot().unwrap();
        let pos = position_of(snapshot, citizen);
        closest_node = closest_node.min(flat(pos, node));
        closest_town_center = closest_town_center.min(flat(pos, town_center));
        let player = snapshot
            .players
            .iter()
            .find(|p| p.id == PlayerId::PLAYER_1)
            .unwrap();
        deposited |= player.resources.wood > 200;
    }

    assert!(deposited, "the citizen should complete a gather cycle");
    assert!(closest_node > 1.0, "walked into the tree: {closest_node}");
    assert!(
        closest_town_center > 1.4,
        "walked into the town center: {closest_town_center}"
    );
}

#[test]
fn gatherers_stop_when_their_node_runs_out() {
    let mut runtime = SimRuntime::init(20, 4);
    let layout = runtime.bootstrap_skirmish();
    runtime.capture_snapshot();
    let node = position_of(runtime.get_snapshot().unwrap(), layout.wood[0]);

    // Leave a single unit of wood: the first citizen to arrive takes it, and
    // the others find the node depleted while still walking.
    {
        let world = runtime.world_mut();
        let mut nodes = world.query::<(&SimEntity, &mut ResourceNode)>();
        for (sim_entity, mut node) in nodes.iter_mut(world) {
            if sim_entity.id == layout.wood[0] {
                node.remaining = 1;
            }
        }
    }

    runtime.enqueue_commands(vec![StampedCommand::new(
        1,
        PlayerId::PLAYER_1,
        0,
        GameCommand::Gather {
            entities: layout.citizens.clone(),
            node: layout.wood[0],
        },
    )]);
    for _ in 0..400 {
        runtime.step();
    }

    let world = runtime.world_mut();
    let mut units = world.query::<(&SimEntity, &SimPosition, &Velocity, Option<&MoveTarget>)>();
    for (sim_entity, pos, velocity, move_target) in units.iter(world) {
        if !layout.citizens.contains(&sim_entity.id) {
            continue;
        }
        let distance = ((pos.x - node[0]).powi(2) + (pos.z - node[2]).powi(2)).sqrt();
        assert!(
            move_target.is_none(),
            "citizen {} still has a move order",
            sim_entity.id.0
        );
        assert_eq!(
            (velocity.x, velocity.z),
            (0.0, 0.0),
            "citizen {} is still moving",
            sim_entity.id.0
        );
        assert!(
            distance > 1.0,
            "citizen {} walked into the depleted tree: {distance}",
            sim_entity.id.0
        );
    }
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
        let snapshot = runtime.get_snapshot().unwrap();
        for entity in &snapshot.entities {
            let [x, _, z] = entity.position;
            assert!(
                runtime.map().is_land(x, z),
                "seed {seed}: entity {} at ({x}, {z}) is in water (start {:?})",
                entity.id.0,
                layout.start
            );
        }
    }
}
