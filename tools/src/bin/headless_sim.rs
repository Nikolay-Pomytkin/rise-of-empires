//! Headless simulation runner.
//!
//! Initializes `SimRuntime`, optionally loads stamped commands, and steps.
//!
//! `headless_sim <ticks> <seed> [commands.ron] [--ai <count>] [--difficulty <easy|medium|hard>]
//! [--map <islands|east-west|north-south|riverlands|inland-sea|twin-bays|open>]
//! [--opening <inland|waterside|random>]
//! [--victory <capital|conquest|territory|wonders|classic>]
//! [--start-age <1-8>] [--final-age <1-8>] [--stock <standard|stocked|rich>]
//! [--peace <0|5|10>] [--fast-economy] [--no-requirements] [--no-goals] [--ages]`
//!
//! `--no-requirements` plays without what buildings require (a wonder's
//! farms, cities or army), as the match settings screen's switch does, and
//! `--no-goals` without goals.
//! `--ages` also prints when each player reached each age (to the second),
//! for balancing the pace of the ages.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use shared::{
    AiDifficulty, CitizenActivity, EntityType, MapKind, Opening, SkirmishSetup, VictoryCondition,
    MAX_AI_OPPONENTS,
};
use tools::simulate_skirmish;

/// Extract the match settings, leaving the positional arguments in place.
fn parse_setup(args: &mut Vec<String>) -> Result<SkirmishSetup, String> {
    let mut setup = SkirmishSetup::default();
    let mut take = |flag: &str| -> Result<Option<String>, String> {
        let Some(at) = args.iter().position(|arg| arg == flag) else {
            return Ok(None);
        };
        if at + 1 >= args.len() {
            return Err(format!("{flag} needs a value"));
        }
        let value = args.remove(at + 1);
        args.remove(at);
        Ok(Some(value))
    };
    if let Some(value) = take("--ai")? {
        setup.ai_opponents = value
            .parse()
            .ok()
            .filter(|count| *count <= MAX_AI_OPPONENTS)
            .ok_or(format!("--ai takes 0 to {MAX_AI_OPPONENTS}, got {value}"))?;
    }
    if let Some(value) = take("--difficulty")? {
        setup.difficulty = AiDifficulty::parse(&value).ok_or(format!(
            "--difficulty takes easy, medium or hard, got {value}"
        ))?;
    }
    if let Some(value) = take("--map")? {
        setup.map = MapKind::parse(&value).ok_or(format!(
            "--map takes islands, east-west, north-south, riverlands, inland-sea, twin-bays or open, got {value}"
        ))?;
    }
    if let Some(value) = take("--opening")? {
        setup.opening = Opening::parse(&value).ok_or(format!(
            "--opening takes inland, waterside or random, got {value}"
        ))?;
    }
    if let Some(value) = take("--victory")? {
        setup.victory = VictoryCondition::parse(&value).ok_or(format!(
            "--victory takes capital, conquest, territory, wonders or classic, got {value}"
        ))?;
    }
    for (flag, age) in [
        ("--start-age", &mut setup.rules.start_age),
        ("--final-age", &mut setup.rules.final_age),
    ] {
        if let Some(value) = take(flag)? {
            *age = value
                .parse()
                .map_err(|_| format!("{flag} takes an age from 1 to 8"))?;
        }
    }
    if let Some(value) = take("--stock")? {
        setup.rules.stock = match value.as_str() {
            "standard" => shared::StartingStock::Standard,
            "stocked" => shared::StartingStock::Stocked,
            "rich" => shared::StartingStock::Rich,
            _ => return Err("--stock takes standard, stocked or rich".into()),
        };
    }
    if let Some(value) = take("--peace")? {
        setup.rules.peace = match value.as_str() {
            "0" => shared::Peace::Off,
            "5" => shared::Peace::FiveMinutes,
            "10" => shared::Peace::TenMinutes,
            _ => return Err("--peace takes 0, 5 or 10 minutes".into()),
        };
    }
    if let Some(at) = args.iter().position(|arg| arg == "--fast-economy") {
        args.remove(at);
        setup.rules.fast_economy = true;
    }
    setup.rules.validate(setup.victory)?;
    if let Some(at) = args.iter().position(|arg| arg == "--no-requirements") {
        args.remove(at);
        setup.requirements = false;
    }
    if let Some(at) = args.iter().position(|arg| arg == "--no-goals") {
        args.remove(at);
        setup.goals = false;
    }
    Ok(setup)
}

/// Show time still to hold, separate from the earliest land victory.
fn countdown(clock: shared::HoldClock, now: u64) -> String {
    let Some(left) = clock.ticks_left(now) else {
        return "idle".into();
    };
    let status = if clock.ends().is_some() {
        "running"
    } else {
        "paused"
    };
    format!("{status} ({}s left)", left.div_ceil(20))
}

/// Run the skirmish `ticks` ticks, noting the tick each player was first
/// seen in each age (looked at once a second), and print it.
fn print_ages(setup: &SkirmishSetup, seed: u64, ticks: u64) {
    let (mut runtime, _) = sim::SimRuntime::start_skirmish(20, seed, setup);
    let mut reached: std::collections::BTreeMap<(u8, String), u64> = Default::default();
    let mut tick = 0;
    while tick < ticks {
        for _ in 0..20.min(ticks - tick) {
            runtime.step();
            tick += 1;
        }
        runtime.capture_snapshot();
        if let Some(snapshot) = runtime.get_snapshot() {
            for player in &snapshot.players {
                reached
                    .entry((player.id.0, player.current_age.0.clone()))
                    .or_insert(if tick <= 20 { 0 } else { tick });
            }
        }
    }
    let data = sim::GameData::default();
    let mut ages: Vec<&sim::AgeDef> = data.tech_tree.ages.iter().collect();
    ages.sort_by_key(|age| age.order);
    println!("Ages reached (minutes:seconds):");
    let players: std::collections::BTreeSet<u8> = reached.keys().map(|(p, _)| *p).collect();
    for player in players {
        let line: Vec<String> = ages
            .iter()
            .skip(1)
            .filter_map(|age| {
                let tick = reached.get(&(player, age.id.clone()))?;
                let seconds = tick / 20;
                Some(format!("{} {}:{:02}", age.name, seconds / 60, seconds % 60))
            })
            .collect();
        println!(
            "  Player {player}: {}",
            if line.is_empty() {
                "none".to_owned()
            } else {
                line.join(", ")
            }
        );
    }
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().collect();
    let ages = match args.iter().position(|arg| arg == "--ages") {
        Some(at) => {
            args.remove(at);
            true
        }
        None => false,
    };
    let setup = match parse_setup(&mut args) {
        Ok(setup) => setup,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::from(2);
        }
    };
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
    println!("Map: {}", setup.map.label());
    if setup.map != MapKind::Open {
        let opening = setup.opening.resolve(seed).label();
        if setup.opening == Opening::Random {
            println!("Opening: Random ({opening})");
        } else {
            println!("Opening: {opening}");
        }
    }
    if setup.ai_count() > 0 {
        println!(
            "Computer opponents: {} ({})",
            setup.ai_count(),
            setup.difficulty.label()
        );
    }
    if setup.victory != VictoryCondition::default() {
        println!(
            "Victory: {} ({})",
            setup.victory.label(),
            setup.victory.describe()
        );
    }
    if setup.victory == VictoryCondition::Classic && setup.player_count() == 1 {
        println!("Solo practice. Add --ai 1 or more to play for a Classic victory.");
    }
    if setup.rules != shared::MatchRules::default() {
        println!("Rules: {:?}", setup.rules);
    }
    if !setup.requirements {
        println!("Requirements: off");
    }
    if !setup.goals {
        println!("Goals: off");
    }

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

    if ages {
        print_ages(&setup, seed, ticks);
    }
    let checkpoints = if ticks == 0 { vec![0] } else { vec![ticks] };
    match simulate_skirmish(20, seed, &setup, commands, ticks, &checkpoints) {
        Ok(record) => {
            let snapshot = &record.final_snapshot;
            println!();
            println!("Simulation complete");
            println!("Final tick: {}", snapshot.tick);
            let peace = setup.rules.peace.ticks(20);
            if snapshot.tick < peace {
                println!("Peace: {}s left", (peace - snapshot.tick).div_ceil(20));
            }
            println!("Entities: {}", snapshot.entities.len());
            println!("Players: {}", snapshot.players.len());
            let data = sim::GameData::default();
            for player in &snapshot.players {
                if setup.victory == VictoryCondition::Classic {
                    println!(
                        "  Player {}: {:?}, land {}, wonders {}{}",
                        player.id.0,
                        player.status,
                        countdown(player.classic.land, snapshot.tick),
                        countdown(player.classic.wonders, snapshot.tick),
                        player
                            .classic_win()
                            .map_or_else(String::new, |how| format!(", won by {}", how.label()))
                    );
                }
                let owned = |wanted: fn(&EntityType) -> bool| {
                    snapshot
                        .entities
                        .iter()
                        .filter(|e| e.owner == Some(player.id) && wanted(&e.entity_type))
                        .count()
                };
                let idle = snapshot
                    .entities
                    .iter()
                    .filter(|e| e.owner == Some(player.id))
                    .filter_map(|e| e.citizen.as_ref())
                    .filter(|citizen| citizen.activity == CitizenActivity::Idle)
                    .count();
                let resources = &player.resources;
                // What the player's finished buildings cost, all resources added up.
                let built: u32 = snapshot
                    .entities
                    .iter()
                    .filter(|e| e.owner == Some(player.id) && e.construction.is_none())
                    .filter_map(|e| match e.entity_type {
                        EntityType::Building(kind) => data.building_defs.for_type(kind),
                        _ => None,
                    })
                    .map(|def| def.cost.total())
                    .sum();
                // Wonders, finished or (with how far along) going up.
                let wonders: Vec<String> = snapshot
                    .entities
                    .iter()
                    .filter(|e| e.owner == Some(player.id))
                    .filter_map(|e| match e.entity_type {
                        EntityType::Building(kind)
                            if data
                                .building_defs
                                .for_type(kind)
                                .is_some_and(|d| d.is_wonder()) =>
                        {
                            Some(match e.construction {
                                Some(done) => format!("{kind:?} ({:.0}%)", done * 100.0),
                                None => format!("{kind:?}"),
                            })
                        }
                        _ => None,
                    })
                    .collect();
                println!(
                    "  Player {}{}: {}, {} units ({} soldiers, {} idle citizens), {} buildings (worth {}), pop {}/{}, food {} wood {} stone {} gold {} knowledge {} oil {}, income {} a minute{}{}{}",
                    player.id.0,
                    match player.status {
                        shared::PlayerStatus::Playing => "",
                        shared::PlayerStatus::Defeated => " (defeated)",
                        shared::PlayerStatus::Won => " (won)",
                        shared::PlayerStatus::Draw => " (draw)",
                    },
                    player.current_age.0,
                    owned(|kind| matches!(kind, EntityType::Unit(_))),
                    owned(|kind| matches!(kind, EntityType::Unit(unit) if unit.is_military())),
                    idle,
                    owned(|kind| matches!(kind, EntityType::Building(_))),
                    built,
                    player.population,
                    player.population_cap,
                    resources.food,
                    resources.wood,
                    resources.stone,
                    resources.gold,
                    resources.knowledge,
                    resources.oil,
                    player.income.total(),
                    if wonders.is_empty() {
                        String::new()
                    } else {
                        format!(", wonders: {}", wonders.join(", "))
                    },
                    if player.rares.is_empty() {
                        String::new()
                    } else {
                        let held: Vec<String> =
                            player.rares.iter().map(|rare| format!("{rare:?}")).collect();
                        format!(", rares: {}", held.join(", "))
                    },
                    if player.goals.is_empty() {
                        String::new()
                    } else {
                        format!(", goals: {}", player.goals.join(", "))
                    },
                );
            }
            let prices: Vec<String> = shared::TRADED
                .iter()
                .map(|&r| {
                    let price = snapshot.market.price(r).unwrap_or(0);
                    format!("{} {price}", format!("{r:?}").to_lowercase())
                })
                .collect();
            println!("  Market (gold per {}): {}", shared::LOT, prices.join(", "));
            println!("Snapshot hash: {}", snapshot.compute_hash());
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("Simulation failed: {err}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_keeps_the_map_and_positional_arguments() {
        for (name, map) in [
            ("riverlands", MapKind::Riverlands),
            ("inland-sea", MapKind::InlandSea),
            ("twin-bays", MapKind::TwinBays),
        ] {
            for opening in Opening::ALL {
                let mut args = [
                    "run",
                    "50",
                    "--opening",
                    opening.label(),
                    "17",
                    "--map",
                    name,
                    "orders.ron",
                ]
                .map(String::from)
                .to_vec();
                let setup = parse_setup(&mut args).unwrap();
                assert_eq!((setup.map, setup.opening), (map, opening));
                assert_eq!(args, ["run", "50", "17", "orders.ron"]);
            }
        }
    }

    #[test]
    fn classic_custom_rules() {
        assert_eq!(
            countdown(shared::HoldClock::Running(81), 60),
            "running (2s left)"
        );
        assert_eq!(
            countdown(shared::HoldClock::Paused(20), 90),
            "paused (1s left)"
        );
        let parse = |s: &str| parse_setup(&mut s.split_whitespace().map(str::to_owned).collect());
        let setup = parse(
            "--victory classic --start-age 3 --final-age 4 --fast-economy --peace 5 --stock rich",
        )
        .unwrap();
        assert_eq!(setup.victory, VictoryCondition::Classic);
        assert_eq!(
            setup.rules,
            shared::MatchRules {
                start_age: 3,
                final_age: 4,
                fast_economy: true,
                peace: shared::Peace::FiveMinutes,
                stock: shared::StartingStock::Rich
            }
        );
        for bad in [
            "--start-age 9",
            "--start-age 4 --final-age 2",
            "--victory wonders --final-age 3",
            "--peace 9",
            "--stock thin",
        ] {
            assert!(parse(bad).is_err());
        }
    }

    #[test]
    fn opening_must_have_a_known_value() {
        let mut args = vec![String::from("--opening")];
        assert!(parse_setup(&mut args).is_err());
        args.push(String::from("anywhere"));
        assert!(parse_setup(&mut args).is_err());
    }
}
