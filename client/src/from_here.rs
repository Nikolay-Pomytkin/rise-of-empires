//! Writes what this version leaves on a player's machine, with its own
//! code, and prints it: `@@@ <file> <base64>`, a line each.

use std::path::PathBuf;
use std::sync::OnceLock;

use base64::Engine as _;
use bevy::prelude::*;
use shared::{
    AiDifficulty, EmpireId, EntityId, GameCommand, LeaderId, MapKind, Opening, PlayerId,
    PlayerStatus, SkirmishSetup, VictoryCondition,
};

use crate::game_state::GameSetupData;
use crate::history::{MatchRecord, Unsent};
use crate::save_load::{self, SaveFrom, SaveGameEvent};
use crate::session::{MatchRoster, SimSession};
use crate::settings::{
    FogStyle, FrameLimit, HealthBars, HudLayout, LastMatch, MarkerStyle, RenderScale, Settings,
};

/// Everything is written below one folder of its own.
fn folder() -> &'static PathBuf {
    static FOLDER: OnceLock<PathBuf> = OnceLock::new();
    FOLDER.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("from-here-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("RISE_SAVES_DIR", dir.join("saves"));
        std::env::set_var("RISE_ACCOUNT_FILE", dir.join("account.ron"));
        dir
    })
}

fn tell(name: &str, bytes: &[u8]) {
    let packed = base64::engine::general_purpose::STANDARD.encode(bytes);
    println!("\n@@@ {name} {packed}");
}

struct Match {
    name: &'static str,
    map: MapKind,
    opening: Opening,
    victory: VictoryCondition,
    opponents: u8,
    difficulty: AiDifficulty,
    seed: u64,
    empire: (&'static str, &'static str),
    /// When it is saved, in minutes; the last at which player 1 still plays
    /// is the one kept.
    minutes: &'static [u64],
    requirements: bool,
    goals: bool,
}

/// Play a match as the game does, the computer giving player 1's orders,
/// and save it with the game's own system.
fn saved(m: &Match) {
    folder();
    let empires = sim::load_empire_data();
    let mut setup = GameSetupData::default();
    setup.select_empire(EmpireId::new(m.empire.0));
    setup.select_leader(LeaderId::new(m.empire.1));
    setup.ai_opponents = m.opponents;
    setup.difficulty = m.difficulty;
    setup.map = m.map;
    setup.opening = m.opening;
    setup.victory = m.victory;
    setup.color = 4;
    setup.requirements = m.requirements;
    setup.goals = m.goals;
    setup.seed = m.seed;
    let skirmish = setup.skirmish_setup();
    let opponents = crate::session::computer_players(&skirmish);
    let roster = MatchRoster::build(setup.player_setup.as_ref(), &opponents, &empires);
    let mut session = SimSession::default();
    session.start_skirmish(20, setup.match_seed(), &skirmish);
    let me = PlayerId::PLAYER_1;
    let runtime = session.runtime.as_mut().unwrap();
    runtime.play_for(me, AiDifficulty::Hard, m.seed ^ 0x55);
    let mut record = MatchRecord::default();
    record.begin(&session, None, true, 0);

    let mut app = App::new();
    app.add_message::<SaveGameEvent>()
        .init_resource::<Settings>()
        .insert_resource(setup.clone())
        .insert_resource(roster)
        .init_resource::<crate::cities::CityNames>()
        .init_resource::<crate::control_groups::ControlGroups>()
        .init_resource::<crate::input::SelectionState>()
        .init_resource::<crate::ui::Pins>()
        .init_resource::<crate::ui::DevConsole>()
        .insert_resource(record)
        .init_resource::<Unsent>()
        .init_resource::<save_load::SaveReport>()
        .init_resource::<save_load::Autosave>()
        .init_resource::<crate::ui::EventLog>()
        .insert_non_send(session)
        .add_systems(
            Update,
            (crate::history::watch_match, save_load::save_match).chain(),
        );
    app.world_mut().spawn((
        Transform::from_xyz(120.5, -40.25, 0.0),
        crate::camera::MainCamera,
        crate::camera::CameraState::default(),
    ));
    let mut kept = None;
    for &minute in m.minutes {
        let until = minute * 60 * 20;
        loop {
            let mut session = app.world_mut().non_send_mut::<SimSession>();
            let tick = session.runtime.as_ref().unwrap().current_tick();
            if tick >= until {
                break;
            }
            session.advance(0.25, 5);
            app.update();
        }
        let world = app.world_mut();
        let session = world.non_send::<SimSession>();
        let snapshot = session.current.clone().unwrap();
        let status = snapshot.players[0].status;
        let ages: Vec<_> = snapshot
            .players
            .iter()
            .map(|p| {
                let age = p.current_age.0.clone();
                (age, p.population, p.land_share, p.status)
            })
            .collect();
        println!(
            "\n=== {} minute {minute}: {} things, {ages:?}",
            m.name,
            snapshot.entities.len()
        );
        if status != PlayerStatus::Playing {
            break;
        }
        // What only the client knows of the match.
        let mine: Vec<EntityId> = snapshot
            .entities
            .iter()
            .filter(|e| e.owner == Some(me))
            .map(|e| e.id)
            .collect();
        let towns: Vec<(EntityId, PlayerId)> = snapshot
            .entities
            .iter()
            .filter(|e| {
                e.entity_type == shared::EntityType::Building(shared::BuildingType::TownCenter)
            })
            .filter_map(|e| Some((e.id, e.owner?)))
            .collect();
        let roster = world.resource::<MatchRoster>().clone();
        let seed = m.seed;
        world
            .resource_mut::<crate::cities::CityNames>()
            .resume(seed, &roster, &empires, &towns);
        world
            .resource_mut::<crate::control_groups::ControlGroups>()
            .set(3, mine.iter().copied().take(6).collect());
        world
            .resource_mut::<crate::input::SelectionState>()
            .selected = mine.iter().copied().take(3).collect();
        let mut pins = world.resource_mut::<crate::ui::Pins>();
        if pins.all().is_empty() {
            pins.toggle(crate::ui::Pin::Building(shared::BuildingType::HagiaSophia));
            pins.toggle(crate::ui::Pin::Goal("three_cities".to_owned()));
        }
        // An order of the player's own, which waits in the save.
        let walkers: Vec<EntityId> = snapshot
            .entities
            .iter()
            .filter(|e| {
                e.owner == Some(me)
                    && e.entity_type == shared::EntityType::Unit(shared::UnitType::Citizen)
            })
            .map(|e| e.id)
            .take(3)
            .collect();
        let near = snapshot
            .entities
            .iter()
            .find(|e| e.owner == Some(me))
            .unwrap()
            .position;
        let mut session = world.non_send_mut::<SimSession>();
        session.enqueue(GameCommand::Move {
            entities: walkers,
            target_x: near[0] + 6.0,
            target_z: near[2] + 6.0,
            facing: None,
        });
        // The save is the player's: nobody plays for them.
        let runtime = session.runtime.as_mut().unwrap();
        runtime.stop_playing_for(me);
        app.world_mut().write_message(SaveGameEvent {
            name: m.name.to_owned(),
            from: SaveFrom::Screen,
        });
        app.update();
        let report = app.world().resource::<save_load::SaveReport>();
        println!("\n=== {} saved: {:?}", m.name, report.saved);
        let key = save_load::key_of(m.name);
        kept = save_load::store::read(&key);
        let mut session = app.world_mut().non_send_mut::<SimSession>();
        let runtime = session.runtime.as_mut().unwrap();
        runtime.play_for(me, AiDifficulty::Hard, m.seed ^ 0x55 ^ minute);
    }
    let text = kept.expect("a save");
    tell(
        &format!("{}.save", save_load::key_of(m.name)),
        text.as_bytes(),
    );
}

#[test]
fn young() {
    saved(&Match {
        name: "Young",
        map: MapKind::Riverlands,
        opening: Opening::Random,
        victory: VictoryCondition::Capital,
        opponents: 1,
        difficulty: AiDifficulty::Easy,
        seed: 1_234,
        empire: ("french", "napoleon"),
        minutes: &[1],
        requirements: true,
        goals: true,
    });
}

#[test]
fn late() {
    saved(&Match {
        name: "Late",
        map: MapKind::Islands,
        opening: Opening::Waterside,
        victory: VictoryCondition::Capital,
        opponents: 3,
        difficulty: AiDifficulty::Hard,
        seed: 77,
        empire: ("romans", "julius_caesar"),
        minutes: &[20, 30, 40, 50],
        requirements: true,
        goals: true,
    });
}

#[test]
fn conquest() {
    saved(&Match {
        name: "Conquest",
        map: MapKind::EastWest,
        opening: Opening::Inland,
        victory: VictoryCondition::Conquest,
        opponents: 2,
        difficulty: AiDifficulty::Medium,
        seed: 4_321,
        empire: ("koreans", "sejong"),
        minutes: &[12],
        requirements: false,
        goals: false,
    });
}

#[test]
fn territory() {
    saved(&Match {
        name: "Territory",
        map: MapKind::InlandSea,
        opening: Opening::Waterside,
        victory: VictoryCondition::Territory,
        opponents: 1,
        difficulty: AiDifficulty::Easy,
        seed: 99,
        empire: ("spanish", "isabella"),
        minutes: &[25],
        requirements: true,
        goals: true,
    });
}

#[test]
fn wonders() {
    saved(&Match {
        name: "Wonders",
        map: MapKind::TwinBays,
        opening: Opening::Random,
        victory: VictoryCondition::Wonders,
        opponents: 3,
        difficulty: AiDifficulty::Hard,
        seed: 2_026,
        empire: ("greeks", "pericles"),
        minutes: &[18, 30],
        requirements: true,
        goals: true,
    });
}

/// The tutorial: can it be saved?
#[test]
fn tutorial() {
    let mut setup = GameSetupData::default();
    setup.start_tutorial();
    let mut session = SimSession::default();
    session.start_skirmish(20, setup.match_seed(), &setup.skirmish_setup());
    let mut runtime = session.runtime.take().unwrap();
    runtime.step();
    let world = runtime.save().unwrap().world;
    println!("\n=== tutorial world {world}");
}

/// What the map and everything on it came to, for every choice of map.
#[test]
fn worlds() {
    for map in MapKind::CHOICES.into_iter().chain([MapKind::Open]) {
        for opening in Opening::ALL {
            for (opponents, seed) in [(0, 5), (1, 90_210), (3, 2_024), (7, u64::MAX - 3)] {
                let setup = SkirmishSetup {
                    map,
                    opening,
                    ..SkirmishSetup::against_ai(opponents, AiDifficulty::Hard)
                };
                let (mut runtime, _) = sim::SimRuntime::start_match(20, seed, &setup);
                let world = runtime.save().unwrap().world;
                println!("\n### {map:?} {opening:?} {opponents} {seed} {world}");
            }
        }
    }
}

#[test]
fn settings_key_and_history() {
    folder();
    let settings = Settings {
        last_match: Some(LastMatch {
            setup: SkirmishSetup {
                map: MapKind::TwinBays,
                opening: Opening::Inland,
                ai_opponents: 5,
                difficulty: AiDifficulty::Hard,
                extra_humans: 0,
                victory: VictoryCondition::Territory,
                rulers: vec![Some(shared::Ruler {
                    empire: EmpireId::new("russians"),
                    leader: LeaderId::new("peter_the_great"),
                })],
                requirements: false,
                goals: false,
            },
            color: 6,
        }),
        edge_pan: false,
        pan_speed: 1.75,
        health_bars: HealthBars::Always,
        ui_scale: 1.25,
        fullscreen: true,
        show_debug: true,
        hud_layout: HudLayout::Classic,
        command_panel_size: 1.2,
        minimap_size: 0.85,
        selection_panel_size: 1.1,
        player_name: "Ada \"the\" Great é".to_owned(),
        server_url: "ws://192.168.1.20:8080/ws".to_owned(),
        check_for_updates: false,
        show_tips: false,
        next_tip: 17,
        tutorial_offered: true,
        show_hints: false,
        hints_seen: vec!["storage_full".to_owned(), "pop_cap".to_owned()],
        render_scale: RenderScale::Balanced,
        auto_scale: Some(1.25),
        frame_limit: FrameLimit::Thirty,
        scenery: false,
        day_night_cycle: false,
        fog_style: FogStyle::Shroud,
        move_marker: MarkerStyle::Ripple,
        autosave: false,
        share_usage: false,
        install_id: Some("0123456789abcdef0123456789abcdef".to_owned()),
        match_history: false,
        muted: true,
        master_volume: 0.25,
        music_volume: 0.125,
        effects_volume: 1.0,
        ambience_volume: 0.4,
    };
    tell("settings.ron", settings.encode().unwrap().as_bytes());

    let account = crate::account::Account::load_or_make();
    println!("\n=== key {}", account.key().to_hex());
    let path = crate::account::store_path().unwrap();
    tell("account.ron", &std::fs::read(&path).unwrap());

    // Two matches left before the server had them.
    for (seed, opponents, seconds) in [(3, 1, 200), (4, 2, 400)] {
        let mut setup = GameSetupData::default();
        setup.select_empire(EmpireId::new("romans"));
        setup.select_leader(LeaderId::new("augustus"));
        setup.ai_opponents = opponents;
        setup.seed = seed;
        let mut session = SimSession::default();
        session.start_skirmish(20, setup.match_seed(), &setup.skirmish_setup());
        let mut record = MatchRecord::default();
        record.begin(&session, None, true, 0);
        let mut app = App::new();
        app.insert_resource(Settings {
            player_name: "Ada".to_owned(),
            ..Settings::default()
        })
        .insert_resource(setup)
        .init_resource::<crate::ui::DevConsole>()
        .insert_resource(record)
        .insert_resource(Unsent::load())
        .insert_non_send(session)
        .add_systems(Update, crate::history::watch_match);
        for _ in 0..seconds * 4 {
            app.world_mut()
                .non_send_mut::<SimSession>()
                .advance(0.25, 5);
            app.update();
        }
        let mut last = Schedule::default();
        last.add_systems(crate::history::end_match);
        last.run(app.world_mut());
    }
    let path = path.with_file_name("account.unsent.json");
    tell("account.unsent.json", &std::fs::read(&path).unwrap());
}
