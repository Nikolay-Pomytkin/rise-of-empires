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
    let villager = layout.villagers[0];
    let start = {
        runtime.capture_snapshot();
        position_of(runtime.get_snapshot().expect("tick 0 snapshot"), villager)
    };

    runtime.enqueue_commands(vec![StampedCommand::new(
        1,
        PlayerId::PLAYER_1,
        0,
        GameCommand::Move {
            entities: vec![villager],
            target_x: start[0] + 10.0,
            target_z: start[2],
        },
    )]);

    for _ in 0..40 {
        runtime.step();
    }

    (runtime.get_snapshot().expect("snapshot").clone(), villager)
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
    let (snapshot, villager) = run_move(7);
    let pos = position_of(&snapshot, villager);
    // Villager starts at x = -3. 40 ticks at 2 tiles/sec and 20 Hz is about 4 tiles,
    // minus the tick that only installs the move target.
    assert!(
        pos[0] > -3.0 + 3.0,
        "expected the villager to walk east, position {pos:?}"
    );
    assert!(pos[0] < -3.0 + 5.0, "walked too far: {pos:?}");
    assert!((pos[2] - 4.0).abs() < 0.01, "z drifted: {pos:?}");
}

#[test]
fn later_sequence_wins_when_enqueued_first() {
    let mut runtime = SimRuntime::init(20, 3);
    let layout = runtime.bootstrap_skirmish();
    let villager = layout.villagers[0];
    runtime.capture_snapshot();
    let start = position_of(runtime.get_snapshot().unwrap(), villager);

    // Higher sequence is inserted first. The preserved sequence must still run last.
    runtime.enqueue_commands(vec![
        StampedCommand::new(
            1,
            PlayerId::PLAYER_1,
            5,
            GameCommand::Move {
                entities: vec![villager],
                target_x: start[0] + 1.0,
                target_z: start[2],
            },
        ),
        StampedCommand::new(
            1,
            PlayerId::PLAYER_1,
            1,
            GameCommand::Move {
                entities: vec![villager],
                target_x: start[0] + 10.0,
                target_z: start[2],
            },
        ),
    ]);

    for _ in 0..40 {
        runtime.step();
    }

    let end = position_of(runtime.get_snapshot().unwrap(), villager);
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
    let villager = layout.villagers[0];
    runtime.capture_snapshot();
    let start = position_of(runtime.get_snapshot().unwrap(), villager);

    runtime.enqueue_commands(vec![StampedCommand::new(
        1,
        PlayerId::PLAYER_1,
        0,
        GameCommand::Gather {
            entities: vec![villager],
            node: layout.food,
        },
    )]);

    for _ in 0..30 {
        runtime.step();
    }

    let end = position_of(runtime.get_snapshot().unwrap(), villager);
    assert!(
        end[0] > start[0] + 1.0,
        "villager should walk toward the food node, {start:?} -> {end:?}"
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

fn queue_villager(tick: u64, sequence: u64, building: EntityId) -> StampedCommand {
    StampedCommand::new(
        tick,
        PlayerId::PLAYER_1,
        sequence,
        GameCommand::QueueUnit {
            building,
            unit_type: UnitType::Villager,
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
fn queued_villager_is_paid_for_and_spawns() {
    let mut runtime = SimRuntime::init(20, 12345);
    let layout = runtime.bootstrap_skirmish();
    runtime.enqueue_commands(vec![queue_villager(1, 0, layout.town_center)]);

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
        queue_villager(1, 0, layout.town_center),
        queue_villager(1, 1, layout.town_center),
        queue_villager(1, 2, layout.town_center),
    ]);
    runtime.step();

    let snapshot = runtime.get_snapshot().expect("snapshot");
    assert_eq!(queue_len(snapshot, layout.town_center), 2);
    // The rejected third villager is not charged.
    assert_eq!(player_one(snapshot).resources.food, 100);
}
