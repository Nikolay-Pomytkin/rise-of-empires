//! Headless runs of `SimRuntime` for the CLI tools and their tests.

use shared::{SkirmishSetup, StampedCommand, WorldSnapshot};
use sim::SimRuntime;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ReplayCheckpoint {
    pub tick: u64,
    pub hash: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ReplayFile {
    pub seed: u64,
    pub tick_rate: u32,
    /// Map and computer opponents. Replays recorded before opponents existed
    /// leave it out and get the original skirmish.
    #[serde(default = "original_setup")]
    pub setup: SkirmishSetup,
    pub commands: Vec<StampedCommand>,
    pub checkpoints: Vec<ReplayCheckpoint>,
}

fn original_setup() -> SkirmishSetup {
    SkirmishSetup {
        geography: shared::Geography::Original,
        ..Default::default()
    }
}

pub struct SimulationRecord {
    pub final_snapshot: WorldSnapshot,
    pub checkpoints: Vec<ReplayCheckpoint>,
}

/// [`simulate_skirmish`] for the original skirmish, with no computer opponents.
pub fn simulate(
    tick_rate: u32,
    seed: u64,
    commands: Vec<StampedCommand>,
    final_tick: u64,
    checkpoint_ticks: &[u64],
) -> Result<SimulationRecord, String> {
    simulate_skirmish(
        tick_rate,
        seed,
        &SkirmishSetup::default(),
        commands,
        final_tick,
        checkpoint_ticks,
    )
}

/// Start a skirmish from `setup`, enqueue every command, and step through
/// `final_tick`. Computer opponents play as the run goes.
///
/// `checkpoint_ticks` are recorded after the step that lands on that tick.
/// A tick of 0 captures the world before any step.
pub fn simulate_skirmish(
    tick_rate: u32,
    seed: u64,
    setup: &SkirmishSetup,
    commands: Vec<StampedCommand>,
    final_tick: u64,
    checkpoint_ticks: &[u64],
) -> Result<SimulationRecord, String> {
    setup.rules.validate(setup.victory)?;
    let (mut runtime, _) = SimRuntime::start_skirmish(tick_rate, seed, setup);
    runtime.enqueue_commands(commands);

    let mut checkpoints = Vec::new();
    if checkpoint_ticks.contains(&0) {
        runtime.capture_snapshot();
        let snapshot = runtime
            .get_snapshot()
            .ok_or_else(|| "capture_snapshot produced no snapshot".to_string())?;
        checkpoints.push(ReplayCheckpoint {
            tick: 0,
            hash: snapshot.compute_hash(),
        });
    }

    for _ in 0..final_tick {
        runtime.step();
        let tick = runtime.current_tick();
        if checkpoint_ticks.contains(&tick) {
            let snapshot = runtime
                .get_snapshot()
                .ok_or_else(|| format!("step {tick} produced no snapshot"))?;
            checkpoints.push(ReplayCheckpoint {
                tick,
                hash: snapshot.compute_hash(),
            });
        }
    }

    for tick in checkpoint_ticks {
        if !checkpoints
            .iter()
            .any(|checkpoint| checkpoint.tick == *tick)
        {
            return Err(format!("checkpoint tick {tick} was not reached"));
        }
    }

    let final_snapshot = runtime
        .get_snapshot()
        .cloned()
        .ok_or_else(|| "simulation finished without a snapshot".to_string())?;

    Ok(SimulationRecord {
        final_snapshot,
        checkpoints,
    })
}

/// Run a replay and compare every checkpoint. Missing checkpoints are errors.
pub fn validate_replay(replay: &ReplayFile) -> Result<(), String> {
    if replay.checkpoints.is_empty() {
        return Err("replay has no checkpoints; refusing to skip validation".to_string());
    }
    let final_tick = replay
        .checkpoints
        .iter()
        .map(|checkpoint| checkpoint.tick)
        .max()
        .unwrap_or(0);
    let ticks: Vec<u64> = replay
        .checkpoints
        .iter()
        .map(|checkpoint| checkpoint.tick)
        .collect();
    let record = simulate_skirmish(
        replay.tick_rate,
        replay.seed,
        &replay.setup,
        replay.commands.clone(),
        final_tick,
        &ticks,
    )?;

    let mut errors = Vec::new();
    for expected in &replay.checkpoints {
        match record
            .checkpoints
            .iter()
            .find(|checkpoint| checkpoint.tick == expected.tick)
        {
            Some(actual) if actual.hash == expected.hash => {}
            Some(actual) => errors.push(format!(
                "tick {}: expected hash {}, got {}",
                expected.tick, expected.hash, actual.hash
            )),
            None => errors.push(format!(
                "tick {}: checkpoint was not produced",
                expected.tick
            )),
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{AiDifficulty, EntityId, GameCommand, PlayerId, StampedCommand};

    fn sample_commands() -> Vec<StampedCommand> {
        vec![StampedCommand::new(
            2,
            PlayerId::PLAYER_1,
            0,
            GameCommand::Move {
                entities: vec![EntityId::new(2)],
                target_x: 4.0,
                target_z: 4.0,
                facing: None,
            },
        )]
    }

    #[test]
    fn identical_runs_match_and_bad_hash_fails() {
        let commands = sample_commands();
        let first = simulate(20, 12345, commands.clone(), 30, &[10, 30]).unwrap();
        let second = simulate(20, 12345, commands.clone(), 30, &[10, 30]).unwrap();
        assert_eq!(first.checkpoints, second.checkpoints);
        assert_eq!(
            first.final_snapshot.compute_hash(),
            second.final_snapshot.compute_hash()
        );

        let replay = ReplayFile {
            seed: 12345,
            tick_rate: 20,
            setup: SkirmishSetup::default(),
            commands,
            checkpoints: first.checkpoints.clone(),
        };
        validate_replay(&replay).unwrap();

        let mut broken = replay.clone();
        broken.checkpoints[0].hash ^= 1;
        let err = validate_replay(&broken).unwrap_err();
        assert!(err.contains("expected hash"), "{err}");
    }

    #[test]
    fn empty_checkpoints_are_rejected() {
        let replay = ReplayFile {
            seed: 1,
            tick_rate: 20,
            setup: SkirmishSetup::default(),
            commands: Vec::new(),
            checkpoints: Vec::new(),
        };
        assert!(validate_replay(&replay).is_err());
    }

    #[test]
    fn replay_ron_roundtrip() {
        let commands = sample_commands();
        let record = simulate(20, 99, commands.clone(), 5, &[5]).unwrap();
        let replay = ReplayFile {
            seed: 99,
            tick_rate: 20,
            setup: SkirmishSetup::default(),
            commands,
            checkpoints: record.checkpoints,
        };
        let text = ron::ser::to_string_pretty(&replay, ron::ser::PrettyConfig::default()).unwrap();
        let parsed: ReplayFile = ron::from_str(&text).unwrap();
        validate_replay(&parsed).unwrap();
    }

    #[test]
    fn replay_against_computer_opponents_roundtrips() {
        let setup = SkirmishSetup::against_ai(3, AiDifficulty::Hard);
        let commands = sample_commands();
        let record = simulate_skirmish(20, 99, &setup, commands.clone(), 400, &[200, 400]).unwrap();
        let replay = ReplayFile {
            seed: 99,
            tick_rate: 20,
            setup: setup.clone(),
            commands,
            checkpoints: record.checkpoints,
        };
        let text = ron::ser::to_string_pretty(&replay, ron::ser::PrettyConfig::default()).unwrap();
        let parsed: ReplayFile = ron::from_str(&text).unwrap();
        assert_eq!(parsed.setup, setup);
        validate_replay(&parsed).unwrap();

        // The opponents are part of the match: without them the hashes differ.
        let mut alone = parsed.clone();
        alone.setup = SkirmishSetup::default();
        assert!(validate_replay(&alone).is_err());
    }

    #[test]
    fn committed_replay_file_matches() {
        let replay: ReplayFile =
            ron::from_str(include_str!("../../assets/replays/move_citizen.ron")).unwrap();
        validate_replay(&replay).unwrap();
    }
}
