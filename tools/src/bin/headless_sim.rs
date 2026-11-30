//! Headless simulation runner.
//!
//! Initializes `SimRuntime`, optionally loads stamped commands, and steps.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use tools::simulate;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let ticks = args
        .get(1)
        .and_then(|value| value.parse().ok())
        .unwrap_or(100);
    let seed = args
        .get(2)
        .and_then(|value| value.parse().ok())
        .unwrap_or(12345);
    let commands_file = args.get(3).map(PathBuf::from);

    println!("Rise RTS Headless Simulation");
    println!("============================");
    println!("Ticks: {ticks}");
    println!("Seed: {seed}");

    let commands = if let Some(path) = commands_file {
        println!("Loading commands from: {}", path.display());
        match fs::read_to_string(&path) {
            Ok(content) => match ron::from_str(&content) {
                Ok(commands) => commands,
                Err(err) => {
                    eprintln!("Failed to parse commands: {err}");
                    return ExitCode::from(1);
                }
            },
            Err(err) => {
                eprintln!("Failed to read commands file: {err}");
                return ExitCode::from(1);
            }
        }
    } else {
        println!("No commands file provided, running the skirmish with an empty queue");
        Vec::new()
    };
    println!("Loaded {} commands", commands.len());

    let checkpoints = if ticks == 0 { vec![0] } else { vec![ticks] };
    match simulate(20, seed, commands, ticks, &checkpoints) {
        Ok(record) => {
            let snapshot = &record.final_snapshot;
            println!();
            println!("Simulation complete");
            println!("Final tick: {}", snapshot.tick);
            println!("Entities: {}", snapshot.entities.len());
            println!("Players: {}", snapshot.players.len());
            println!("Snapshot hash: {}", snapshot.compute_hash());
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("Simulation failed: {err}");
            ExitCode::from(1)
        }
    }
}
