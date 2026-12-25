//! Replay runner.
//!
//! Steps `SimRuntime` through a recorded command stream and compares checkpoint hashes.
//! A file with no checkpoints fails instead of reporting a skipped success.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use tools::{validate_replay, ReplayFile};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    println!("Rise RTS Replay Runner");
    println!("======================");

    let Some(path) = args.get(1).map(PathBuf::from) else {
        println!("Usage: replay_runner <replay_file.ron>");
        return ExitCode::from(2);
    };

    let content = match fs::read_to_string(&path) {
        Ok(content) => content,
        Err(err) => {
            eprintln!("Failed to read {}: {err}", path.display());
            return ExitCode::from(1);
        }
    };
    let replay: ReplayFile = match ron::from_str(&content) {
        Ok(replay) => replay,
        Err(err) => {
            eprintln!("Failed to parse replay: {err}");
            return ExitCode::from(1);
        }
    };

    println!("Seed: {}", replay.seed);
    println!("Tick rate: {} Hz", replay.tick_rate);
    println!("Commands: {}", replay.commands.len());
    println!("Checkpoints: {}", replay.checkpoints.len());

    match validate_replay(&replay) {
        Ok(()) => {
            println!(
                "Replay validation: PASSED ({} checkpoints)",
                replay.checkpoints.len()
            );
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("Replay validation: FAILED");
            eprintln!("{err}");
            ExitCode::from(1)
        }
    }
}
