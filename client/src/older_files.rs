//! What earlier versions of the game left on their players' machines, read by
//! this one.
//!
//! `client/older/<version>/` holds files which that version wrote with its
//! own code: settings with nothing left as it comes, matches saved young,
//! late and under every way to win, a replay, an account's key and match
//! reports that had not been sent yet. Players have files like these. So
//! when a test here fails, the reading has to change, never the file.

use shared::{AiDifficulty, MapKind, PlayerStatus, VictoryCondition};

use crate::save_load::{self, Loaded, FORMAT};
use crate::settings::{
    FogStyle, FrameLimit, HealthBars, HudLayout, LastMatch, MarkerStyle, RenderScale, Settings,
};

/// A match saved by an earlier version, and what that version said of it.
struct Kept {
    text: &'static str,
    map: MapKind,
    victory: VictoryCondition,
    difficulty: AiDifficulty,
    minutes: u64,
    /// Everything in the match with an id, as its snapshot had it.
    things: usize,
    /// Each player's age, people and share of the land in thousandths.
    players: &'static [(&'static str, u32, u32)],
}

/// Carry `kept` on as the game does, and see that it is the match it was.
fn carried_on(kept: &Kept) -> Loaded {
    let header = save_load::read_header(kept.text).expect("a header");
    assert_eq!(header.format, FORMAT, "{}", header.name);
    assert_eq!(header.version, "0.14.0", "{}", header.name);
    assert_eq!(header.map, kept.map, "{}", header.name);
    assert_eq!(header.difficulty, kept.difficulty, "{}", header.name);
    assert_eq!(header.played_seconds / 60, kept.minutes, "{}", header.name);

    let mut loaded = save_load::load(kept.text)
        .unwrap_or_else(|why| panic!("{} is refused: {why:?}", header.name));
    assert_eq!(loaded.setup.victory, kept.victory, "{}", header.name);
    loaded.runtime.capture_snapshot();
    let world = loaded.runtime.get_snapshot().expect("a world");
    assert_eq!(world.entities.len(), kept.things, "{}", header.name);
    let players: Vec<(&str, u32, u32)> = world
        .players
        .iter()
        .map(|p| (p.current_age.0.as_str(), p.population, p.land_share))
        .collect();
    assert_eq!(players, kept.players, "{}", header.name);
    // The player is still in it, and whoever leads the others is known.
    assert_eq!(world.players[0].status, PlayerStatus::Playing);
    assert!(world.players.iter().all(|player| player.ruler.is_some()));
    // What only the client knew of it.
    let view = &loaded.view;
    assert_eq!(view.camera.map(|camera| camera.x), Some(120.5));
    assert!(!view.cities.is_empty() && !view.groups[3].is_empty());
    assert_eq!((view.selected.len(), view.pins.len()), (3, 2));
    assert!(view.history.id.is_some() && view.history.timeline.is_some());
    loaded
}

/// The match goes on for `ticks`, and saved again by this version it is the
/// same match.
fn goes_on(mut loaded: Loaded, ticks: u64) {
    let hash = |runtime: &sim::SimRuntime| runtime.get_snapshot().unwrap().compute_hash();
    for _ in 0..ticks {
        loaded.runtime.step();
    }
    let saved = loaded.runtime.save().expect("a match that was set up");
    let saved = ron::ser::to_string(&saved).expect("written");
    let saved: sim::SavedMatch = ron::from_str(&saved).expect("read");
    let mut again = sim::SimRuntime::restore(&saved).expect("restored");
    for _ in 0..40 {
        loaded.runtime.step();
        again.step();
    }
    assert_eq!(hash(&loaded.runtime), hash(&again));
}

mod from_0_14_0 {
    use super::*;

    const KEY: &str = "2ecc189a4eca5a63f0c007c753a6879b2044f640b537ecdc344a55ea8bf77cfb";

    #[test]
    fn a_match_a_minute_old_goes_on() {
        let young = Kept {
            text: include_str!("../older/0.14.0/young.save"),
            map: MapKind::Riverlands,
            victory: VictoryCondition::Capital,
            difficulty: AiDifficulty::Easy,
            minutes: 1,
            things: 20,
            players: &[("ancient_age", 8, 8), ("ancient_age", 4, 8)],
        };
        goes_on(carried_on(&young), 600);
    }

    #[test]
    fn a_match_of_conquest_goes_on() {
        let conquest = Kept {
            text: include_str!("../older/0.14.0/conquest.save"),
            map: MapKind::EastWest,
            victory: VictoryCondition::Conquest,
            difficulty: AiDifficulty::Medium,
            minutes: 12,
            things: 71,
            players: &[
                ("classical_age", 19, 8),
                ("classical_age", 14, 10),
                ("classical_age", 11, 8),
            ],
        };
        goes_on(carried_on(&conquest), 200);
    }

    #[test]
    fn a_late_match_goes_on() {
        let late = Kept {
            text: include_str!("../older/0.14.0/late.save"),
            map: MapKind::Islands,
            victory: VictoryCondition::Capital,
            difficulty: AiDifficulty::Hard,
            minutes: 30,
            things: 173,
            players: &[
                ("classical_age", 9, 13),
                ("medieval_age", 36, 34),
                ("gunpowder_age", 43, 23),
                ("classical_age", 25, 24),
            ],
        };
        goes_on(carried_on(&late), 200);
    }

    #[test]
    fn a_match_for_land_goes_on() {
        let territory = Kept {
            text: include_str!("../older/0.14.0/territory.save"),
            map: MapKind::InlandSea,
            victory: VictoryCondition::Territory,
            difficulty: AiDifficulty::Easy,
            minutes: 25,
            things: 73,
            players: &[("classical_age", 28, 16), ("medieval_age", 21, 6)],
        };
        goes_on(carried_on(&territory), 200);
    }

    #[test]
    fn a_match_for_wonders_goes_on() {
        let wonders = Kept {
            text: include_str!("../older/0.14.0/wonders.save"),
            map: MapKind::TwinBays,
            victory: VictoryCondition::Wonders,
            difficulty: AiDifficulty::Hard,
            minutes: 30,
            things: 148,
            players: &[
                ("classical_age", 26, 20),
                ("classical_age", 26, 13),
                ("classical_age", 21, 15),
                ("classical_age", 23, 13),
            ],
        };
        goes_on(carried_on(&wonders), 200);
    }

    #[test]
    fn every_setting_survives() {
        let text = include_str!("../older/0.14.0/settings.ron");
        let settings = Settings::parse(text).expect("read");
        let ruler = shared::Ruler {
            empire: shared::EmpireId::new("russians"),
            leader: shared::LeaderId::new("peter_the_great"),
        };
        let expected = Settings {
            last_match: Some(LastMatch {
                setup: shared::SkirmishSetup {
                    map: MapKind::TwinBays,
                    opening: shared::Opening::Inland,
                    ai_opponents: 5,
                    difficulty: AiDifficulty::Hard,
                    extra_humans: 0,
                    victory: VictoryCondition::Territory,
                    rulers: vec![Some(ruler)],
                    requirements: false,
                    goals: false,
                    fair_starts: false,
                    rules: Default::default(),
                    geography: shared::Geography::Original,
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
            // What it didn't have yet comes as it comes to anybody.
            ..Settings::default()
        };
        assert_eq!(settings, expected);
        // And written by this version, everything that was in it still is.
        let now = settings.encode().expect("written");
        let now = crate::by_field::fields(&now).expect("fields");
        for (name, value) in crate::by_field::fields(text).expect("fields") {
            let kept = now.iter().find(|(other, _)| *other == name);
            let kept = kept.unwrap_or_else(|| panic!("{name} is gone")).1;
            if name != "last_match" {
                assert_eq!(kept, value, "{name}");
            }
        }
    }

    #[test]
    fn a_replay_is_told_apart_and_refused_in_words() {
        let bytes = include_bytes!("../older/0.14.0/match.replay");
        assert_eq!(protocol::replay::Replay::version_of(bytes), Some(40));
        let why = crate::ui::read_replay(bytes).unwrap_err();
        assert!(why.contains("another version"), "{why}");
    }

    #[test]
    fn the_key_and_the_reports_not_yet_sent_are_read() {
        let key = crate::account::store::parse(include_str!("../older/0.14.0/account.ron"));
        assert_eq!(key.expect("a key").to_hex(), KEY);
        let kept = include_str!("../older/0.14.0/account.unsent.json");
        let reports = crate::history::store::parse(kept);
        assert_eq!(reports.len(), 2);
        for report in &reports {
            assert_eq!(report.game_version, "0.14.0");
            // The server takes them.
            assert_eq!(report.validate(), Ok(()));
        }
        // One this version can't read doesn't take the others along.
        let odd = kept.replacen('[', "[{\"id\": \"from the future\"},", 1);
        assert_eq!(crate::history::store::parse(&odd).len(), 2);
        assert!(crate::history::store::parse("cut sho").is_empty());
    }
}
