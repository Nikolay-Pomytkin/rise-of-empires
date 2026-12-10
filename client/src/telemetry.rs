//! Usage reports: the game tells its server that it started, what kind of
//! match was begun and how it went, so the game can be made better for the
//! people who play it (`protocol::telemetry` has what a report holds).
//!
//! Presentation only: everything here is read from the game's state and
//! the snapshots, and nothing reaches the sim. A report says nothing of who
//! is playing: no name, no address, nothing typed. What ties two runs of
//! one copy together is `Settings::install_id`, a random number kept with
//! the settings. `Settings::share_usage` switches the reports off: then no
//! request is made and the number is thrown away.
//!
//! Reports go to the game's own server ([`DEFAULT_SERVER_URL`]), never to
//! one a player has typed in for multiplayer, and are sent in the
//! background: a report that can't be delivered is dropped, and nothing in
//! the game waits for one or learns how it went. Tests send nothing.

use bevy::prelude::*;
use protocol::telemetry::{label, Event, Report, EVENTS_PATH, INSTALL_LEN, SESSION_LEN};
use shared::{AiDifficulty, MapKind, PlayerStatus, VictoryCondition, WorldSnapshot};

use crate::game_state::{random_u64, GameSetupData, GameState};
use crate::net::DEFAULT_SERVER_URL;
use crate::session::SimSession;
use crate::settings::Settings;
use crate::ui::Tutorial;

/// How long into a match (in seconds played) the first progress reports
/// are sent: most players who leave early leave in the first minutes, so
/// those are told apart. After the last, one every [`MARK_EVERY`].
const EARLY_MARKS: [u32; 4] = [60, 180, 300, 600];
const MARK_EVERY: u32 = 300;

/// A frame longer than this is a stall (the window was hidden, art was
/// loading), not the pace the match is drawn at: it counts as this much
/// time played and is left out of the frames a second.
const LONGEST_FRAME: f32 = 1.0;

/// The fewest seconds of frames a frames-a-second figure is worked out
/// from.
const FPS_NEEDS_SECONDS: f32 = 5.0;

pub struct TelemetryPlugin;

impl Plugin for TelemetryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Telemetry>()
            .add_systems(Update, (keep_install_id, report).chain());
    }
}

/// What has been reported in this run of the game.
#[derive(Resource)]
pub struct Telemetry {
    /// This run's id.
    session: String,
    launched: bool,
    /// Matches begun in this run: the newest one's number.
    matches: u32,
    /// The match being played.
    open: Option<OpenMatch>,
    /// Reports are switched off.
    quiet: bool,
    outbox: Outbox,
}

impl Default for Telemetry {
    fn default() -> Self {
        Self {
            session: random_hex(SESSION_LEN / 8),
            launched: false,
            matches: 0,
            open: None,
            quiet: false,
            outbox: Outbox::default(),
        }
    }
}

/// A match being played, as far as it has been reported.
#[derive(Debug, Clone, PartialEq)]
struct OpenMatch {
    number: u32,
    /// The match's seed: another one is another match.
    seed: u64,
    /// Won or lost, and said so: nothing more is reported of it.
    ended: bool,
    /// Seconds played, and when the next progress report is due.
    played: f32,
    next_mark: u32,
    /// Frames and their seconds since the last report.
    frames: u32,
    frame_seconds: f32,
    /// The tutorial's steps reported done.
    steps: usize,
}

impl OpenMatch {
    /// Take in a frame of the match, `seconds` after the last.
    fn frame(&mut self, seconds: f32) {
        if !seconds.is_finite() || seconds <= 0.0 {
            return;
        }
        self.played += seconds.min(LONGEST_FRAME);
        if seconds <= LONGEST_FRAME {
            self.frames += 1;
            self.frame_seconds += seconds;
        }
    }

    /// Frames a second since the last report, which this starts anew.
    fn take_fps(&mut self) -> u16 {
        let (frames, seconds) = (self.frames, self.frame_seconds);
        self.frames = 0;
        self.frame_seconds = 0.0;
        if seconds < FPS_NEEDS_SECONDS {
            return 0;
        }
        (frames as f32 / seconds).round().clamp(0.0, 2000.0) as u16
    }
}

/// When the next progress report is due, in seconds played, after one at
/// `played`.
fn next_mark(played: u32) -> u32 {
    EARLY_MARKS
        .iter()
        .copied()
        .find(|mark| *mark > played)
        .unwrap_or((played / MARK_EVERY + 1) * MARK_EVERY)
}

/// What a frame's report needs of the match being played.
struct Scene<'a> {
    seed: u64,
    /// `skirmish`, `tutorial`, `loaded` or `multiplayer`.
    mode: &'static str,
    setup: &'a shared::SkirmishSetup,
    snapshot: &'a WorldSnapshot,
    me: shared::PlayerId,
    tick_rate: u32,
    /// The local player's age, counted from 1.
    age: u8,
    /// Whether the match is going on this frame (not under a pause).
    runs: bool,
    /// The tutorial's steps done and how many there are, in the tutorial.
    tutorial: Option<(usize, usize)>,
}

impl Scene<'_> {
    fn status(&self) -> PlayerStatus {
        self.snapshot
            .players
            .iter()
            .find(|player| player.id == self.me)
            .map_or(PlayerStatus::Playing, |player| player.status)
    }

    fn clock(&self) -> u32 {
        (self.snapshot.tick / u64::from(self.tick_rate.max(1))).min(u64::from(u32::MAX)) as u32
    }

    fn start(&self, number: u32) -> Event {
        let ruler = self
            .snapshot
            .players
            .iter()
            .find(|player| player.id == self.me)
            .and_then(|player| player.ruler.as_ref());
        Event::MatchStart {
            number,
            mode: self.mode.to_owned(),
            map: map_label(self.setup.map).to_owned(),
            opponents: self.setup.ai_opponents,
            humans: self.setup.extra_humans.saturating_add(1),
            difficulty: difficulty_label(self.setup.difficulty).to_owned(),
            victory: victory_label(self.setup.victory).to_owned(),
            empire: ruler.map_or_else(String::new, |ruler| label(&ruler.empire.0)),
            leader: ruler.map_or_else(String::new, |ruler| label(&ruler.leader.0)),
            requirements: self.setup.requirements,
            goals: self.setup.goals,
        }
    }
}

impl Telemetry {
    /// What to report this frame, `seconds` after the last: `scene` is the
    /// match on screen, if there is one. A pure function of what it is
    /// given and what was reported before.
    fn observe(&mut self, scene: Option<&Scene>, seconds: f32) -> Vec<Event> {
        let mut events = Vec::new();
        if !std::mem::replace(&mut self.launched, true) {
            events.push(Event::Launch);
        }

        // A match that is no longer the one on screen was left.
        let gone = match (&self.open, scene) {
            (Some(open), Some(scene)) => open.seed != scene.seed,
            (Some(_), None) => true,
            (None, _) => false,
        };
        if gone {
            if let Some(mut open) = self.open.take() {
                if !open.ended {
                    events.push(Event::MatchEnd {
                        number: open.number,
                        result: "left".to_owned(),
                        played: open.played as u32,
                        // The match is gone, and its clock with it.
                        clock: 0,
                        age: 0,
                        fps: open.take_fps(),
                    });
                }
            }
        }
        let Some(scene) = scene else {
            return events;
        };

        if self.open.is_none() {
            self.matches += 1;
            events.push(scene.start(self.matches));
            self.open = Some(OpenMatch {
                number: self.matches,
                seed: scene.seed,
                // A saved match carried on after its end has no end to tell.
                ended: scene.status() != PlayerStatus::Playing,
                played: 0.0,
                next_mark: next_mark(0),
                frames: 0,
                frame_seconds: 0.0,
                steps: 0,
            });
        }
        let Some(open) = self.open.as_mut() else {
            return events;
        };

        if let Some((done, of)) = scene.tutorial {
            if done > open.steps {
                open.steps = done;
                events.push(Event::TutorialStep {
                    step: done.min(usize::from(u8::MAX)) as u8,
                    of: of.min(usize::from(u8::MAX)) as u8,
                });
            }
        }
        if open.ended {
            return events;
        }
        if scene.runs {
            open.frame(seconds);
        }

        let result = match scene.status() {
            PlayerStatus::Playing => None,
            PlayerStatus::Won => Some("won"),
            PlayerStatus::Defeated => Some("lost"),
        };
        if let Some(result) = result {
            open.ended = true;
            events.push(Event::MatchEnd {
                number: open.number,
                result: result.to_owned(),
                played: open.played as u32,
                clock: scene.clock(),
                age: scene.age,
                fps: open.take_fps(),
            });
        } else if open.played as u32 >= open.next_mark {
            open.next_mark = next_mark(open.played as u32);
            events.push(Event::MatchProgress {
                number: open.number,
                played: open.played as u32,
                clock: scene.clock(),
                age: scene.age,
                fps: open.take_fps(),
            });
        }
        events
    }

    /// Reports were switched off: forget the match and say nothing of it.
    /// And take a new id for the run, so that if they are switched on
    /// again, nothing ties what is sent then to what was sent before.
    fn hush(&mut self) {
        if !std::mem::replace(&mut self.quiet, true) {
            self.open = None;
            self.session = random_hex(SESSION_LEN / 8);
        }
    }
}

fn map_label(map: MapKind) -> &'static str {
    match map {
        MapKind::Islands => "islands",
        MapKind::EastWest => "east_west",
        MapKind::NorthSouth => "north_south",
        MapKind::Open => "open",
    }
}

fn difficulty_label(difficulty: AiDifficulty) -> &'static str {
    match difficulty {
        AiDifficulty::Easy => "easy",
        AiDifficulty::Medium => "medium",
        AiDifficulty::Hard => "hard",
        AiDifficulty::Peaceful => "peaceful",
    }
}

fn victory_label(victory: VictoryCondition) -> &'static str {
    match victory {
        VictoryCondition::Capital => "capital",
        VictoryCondition::Conquest => "conquest",
        VictoryCondition::Territory => "territory",
        VictoryCondition::Wonders => "wonders",
    }
}

/// What this build of the game runs on.
fn platform() -> &'static str {
    if cfg!(target_arch = "wasm32") {
        "web"
    } else {
        std::env::consts::OS
    }
}

/// Whether `id` is an install id: what [`new_install_id`] makes.
pub fn is_install_id(id: &str) -> bool {
    id.len() == INSTALL_LEN
        && id
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

fn new_install_id() -> String {
    random_hex(INSTALL_LEN / 8)
}

/// `words` random 32-bit numbers as hexadecimal, eight digits each. A
/// number at a time, since a browser's random numbers fill only the low 53
/// bits of a `u64`.
fn random_hex(words: usize) -> String {
    (0..words)
        .map(|_| format!("{:08x}", random_u64() as u32))
        .collect()
}

/// Keep `Settings::install_id` as the switch says: a number while reports
/// are on, none while they are off. The settings save themselves when it
/// changes, but not in the frame they were loaded in, which they take for
/// the loading itself: so a new number is made a frame later, or it would
/// never be written down and every run would make another.
fn keep_install_id(mut settings: ResMut<Settings>) {
    if settings.is_added() {
        return;
    }
    let has = settings.install_id.as_deref().is_some_and(is_install_id);
    if settings.share_usage && !has {
        settings.install_id = Some(new_install_id());
    } else if !settings.share_usage && settings.install_id.is_some() {
        settings.install_id = None;
    }
}

/// Watch the game and send what [`Telemetry::observe`] finds to report.
fn report(
    settings: Res<Settings>,
    state: Res<State<GameState>>,
    session: NonSend<SimSession>,
    setup: Res<GameSetupData>,
    tutorial: Res<Tutorial>,
    time: Res<Time<Real>>,
    mut telemetry: ResMut<Telemetry>,
) {
    let install = match settings.install_id.as_deref() {
        Some(install) if settings.share_usage => install,
        _ => {
            if !telemetry.quiet {
                telemetry.hush();
            }
            return;
        }
    };

    // A replay watched is no match played.
    let in_match = matches!(state.get(), GameState::InGame | GameState::Paused)
        && session.started
        && !session.watching();
    let scene = match (in_match, session.info.as_ref(), session.current.as_ref()) {
        (true, Some(info), Some(snapshot)) => {
            let age = snapshot
                .players
                .iter()
                .find(|player| player.id == session.player)
                .and_then(|player| info.tech_tree().get_age(&player.current_age.0))
                .map_or(0, |age| age.order.min(u32::from(u8::MAX)) as u8);
            Some(Scene {
                seed: session.seed,
                mode: if session.remote {
                    "multiplayer"
                } else if session.loaded {
                    "loaded"
                } else if setup.tutorial {
                    "tutorial"
                } else {
                    "skirmish"
                },
                setup: info.setup(),
                snapshot,
                me: session.player,
                tick_rate: session.tick_rate,
                age,
                runs: crate::pacing::match_runs(state.get(), session.remote),
                tutorial: tutorial.progress(),
            })
        }
        _ => None,
    };

    // Most frames have nothing to report: leave the resource unchanged then.
    let telemetry = telemetry.bypass_change_detection();
    telemetry.quiet = false;
    for event in telemetry.observe(scene.as_ref(), time.delta_secs()) {
        let report = Report {
            install: install.to_owned(),
            session: telemetry.session.clone(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            platform: platform().to_owned(),
            event,
        };
        if let Err(err) = report.validate() {
            // A server would turn it away; say so where a developer sees.
            warn!("A usage report was left unsent: {err}");
            continue;
        }
        telemetry.outbox.post(&report);
    }
}

/// Where the game's server takes reports: beside `server`, the address its
/// multiplayer is at (`ws://host/ws` gives `http://host/events`).
fn events_url(server: &str) -> Option<String> {
    let (scheme, rest) = if let Some(rest) = server.strip_prefix("wss://") {
        ("https://", rest)
    } else if let Some(rest) = server.strip_prefix("ws://") {
        ("http://", rest)
    } else {
        return None;
    };
    let host = rest.trim_end_matches('/');
    let host = host.strip_suffix("/ws").unwrap_or(host);
    (!host.is_empty()).then(|| format!("{scheme}{host}{EVENTS_PATH}"))
}

/// The way out: a thread of its own on desktop, the browser's own
/// background sending on the web, and a list to look at in tests.
#[derive(Default)]
struct Outbox {
    #[cfg(all(not(target_arch = "wasm32"), not(test)))]
    worker: Option<std::sync::mpsc::Sender<String>>,
    #[cfg(test)]
    sent: Vec<Report>,
}

impl Outbox {
    #[cfg(test)]
    fn post(&mut self, report: &Report) {
        self.sent.push(report.clone());
    }

    /// Hand the report to the sending thread, starting it the first time.
    #[cfg(all(not(target_arch = "wasm32"), not(test)))]
    fn post(&mut self, report: &Report) {
        if self.worker.is_none() {
            let Some(url) = events_url(DEFAULT_SERVER_URL) else {
                return;
            };
            let (sender, receiver) = std::sync::mpsc::channel::<String>();
            let started = std::thread::Builder::new()
                .name("usage reports".to_owned())
                .spawn(move || deliver(&url, receiver));
            match started {
                Ok(_) => self.worker = Some(sender),
                Err(err) => {
                    debug!("Could not start sending usage reports: {err}");
                    return;
                }
            }
        }
        if let Some(worker) = &self.worker {
            // The thread only ends with the game.
            let _ = worker.send(report.to_json());
        }
    }

    /// The browser queues it and sends it by itself, even as the page
    /// closes; nothing is read back.
    #[cfg(all(target_arch = "wasm32", not(test)))]
    fn post(&mut self, report: &Report) {
        let Some(url) = events_url(DEFAULT_SERVER_URL) else {
            return;
        };
        if let Some(window) = web_sys::window() {
            let _ = window
                .navigator()
                .send_beacon_with_opt_str(&url, Some(&report.to_json()));
        }
    }
}

/// Send each report as it comes, until the game ends. After a few failures
/// in a row (no network, no server) the rest are let go unsent.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
fn deliver(url: &str, reports: std::sync::mpsc::Receiver<String>) {
    const GIVE_UP_AFTER: u32 = 3;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(5)))
        .http_status_as_error(false)
        .user_agent(concat!("RiseOfEmpires/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let mut failures = 0;
    for report in reports {
        if failures >= GIVE_UP_AFTER {
            continue;
        }
        let sent = agent
            .post(url)
            .header("content-type", "application/json")
            .send(report.as_str());
        match sent {
            Ok(_) => failures = 0,
            Err(err) => {
                failures += 1;
                debug!("A usage report was not delivered: {err}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{PlayerId, SkirmishSetup};

    fn snapshot(tick: u64, status: PlayerStatus) -> WorldSnapshot {
        let (mut runtime, _) = sim::SimRuntime::start_skirmish(
            20,
            7,
            &SkirmishSetup {
                map: MapKind::Open,
                ai_opponents: 1,
                ..SkirmishSetup::default()
            },
        );
        runtime.capture_snapshot();
        let mut snapshot = runtime.get_snapshot().cloned().expect("a first snapshot");
        snapshot.tick = tick;
        for player in &mut snapshot.players {
            if player.id == PlayerId::PLAYER_1 {
                player.status = status;
            }
        }
        snapshot
    }

    fn scene<'a>(
        seed: u64,
        setup: &'a SkirmishSetup,
        snapshot: &'a WorldSnapshot,
        mode: &'static str,
    ) -> Scene<'a> {
        Scene {
            seed,
            mode,
            setup,
            snapshot,
            me: PlayerId::PLAYER_1,
            tick_rate: 20,
            age: 2,
            runs: true,
            tutorial: None,
        }
    }

    fn kinds(events: &[Event]) -> Vec<&'static str> {
        events.iter().map(Event::kind).collect()
    }

    #[test]
    fn a_match_is_reported_from_its_start_to_its_end() {
        let setup = SkirmishSetup {
            map: MapKind::EastWest,
            ai_opponents: 3,
            difficulty: AiDifficulty::Hard,
            victory: VictoryCondition::Wonders,
            ..SkirmishSetup::default()
        };
        let playing = snapshot(40, PlayerStatus::Playing);
        let mut telemetry = Telemetry::default();

        // The menu: the game started, and that is all there is to say.
        assert_eq!(kinds(&telemetry.observe(None, 0.1)), ["launch"]);
        assert!(telemetry.observe(None, 0.1).is_empty());

        let events = telemetry.observe(Some(&scene(7, &setup, &playing, "skirmish")), 0.02);
        let [Event::MatchStart {
            number,
            mode,
            map,
            opponents,
            humans,
            difficulty,
            victory,
            requirements,
            goals,
            ..
        }] = &events[..]
        else {
            panic!("{events:?}");
        };
        assert_eq!(
            (*number, mode.as_str(), map.as_str()),
            (1, "skirmish", "east_west")
        );
        assert_eq!((*opponents, *humans), (3, 1));
        assert_eq!((difficulty.as_str(), victory.as_str()), ("hard", "wonders"));
        assert!(*requirements && *goals);

        // A minute of frames, 50 a second: the first progress report.
        let mut reported = Vec::new();
        for _ in 0..(61 * 50) {
            reported.extend(telemetry.observe(Some(&scene(7, &setup, &playing, "skirmish")), 0.02));
        }
        let [Event::MatchProgress {
            number: 1,
            played,
            clock: 2,
            age: 2,
            fps,
        }] = &reported[..]
        else {
            panic!("{reported:?}");
        };
        assert_eq!(*played, 60);
        assert_eq!(*fps, 50);

        // Won: said once, and nothing after, whatever the player goes on to do.
        let won = snapshot(4000, PlayerStatus::Won);
        let events = telemetry.observe(Some(&scene(7, &setup, &won, "skirmish")), 0.02);
        let [Event::MatchEnd {
            number: 1,
            result,
            clock: 200,
            ..
        }] = &events[..]
        else {
            panic!("{events:?}");
        };
        assert_eq!(result, "won");
        for _ in 0..(400 * 50) {
            assert!(telemetry
                .observe(Some(&scene(7, &setup, &won, "skirmish")), 0.02)
                .is_empty());
        }
        assert!(telemetry.observe(None, 0.02).is_empty());
    }

    #[test]
    fn a_match_left_is_reported_as_left_and_the_next_has_the_next_number() {
        let setup = SkirmishSetup::default();
        let playing = snapshot(40, PlayerStatus::Playing);
        let mut telemetry = Telemetry::default();
        telemetry.observe(Some(&scene(7, &setup, &playing, "skirmish")), 0.02);
        let events = telemetry.observe(None, 0.02);
        let [Event::MatchEnd {
            number: 1, result, ..
        }] = &events[..]
        else {
            panic!("{events:?}");
        };
        assert_eq!(result, "left");

        // Another match on screen without a menu between (a load): the one
        // before it was left, and this one is the run's third.
        telemetry.observe(Some(&scene(8, &setup, &playing, "skirmish")), 0.02);
        let events = telemetry.observe(Some(&scene(9, &setup, &playing, "loaded")), 0.02);
        assert_eq!(kinds(&events), ["match_end", "match_start"]);
        let Event::MatchStart { number, mode, .. } = &events[1] else {
            panic!("{events:?}");
        };
        assert_eq!((*number, mode.as_str()), (3, "loaded"));

        // A lost match is told once, and leaving it afterwards adds nothing.
        let lost = snapshot(900, PlayerStatus::Defeated);
        let events = telemetry.observe(Some(&scene(9, &setup, &lost, "loaded")), 0.02);
        assert_eq!(kinds(&events), ["match_end"]);
        assert!(telemetry.observe(None, 0.02).is_empty());
    }

    #[test]
    fn a_pause_and_a_stall_are_not_time_played_at_a_pace() {
        let setup = SkirmishSetup::default();
        let playing = snapshot(40, PlayerStatus::Playing);
        let mut telemetry = Telemetry::default();
        let mut paused = scene(7, &setup, &playing, "skirmish");
        paused.runs = false;
        for _ in 0..1000 {
            assert!(!kinds(&telemetry.observe(Some(&paused), 1.0)).contains(&"match_progress"));
        }
        assert_eq!(telemetry.open.as_ref().map(|open| open.played), Some(0.0));

        // The window comes back after an hour: a second played, and no
        // frame to count.
        let running = scene(7, &setup, &playing, "skirmish");
        telemetry.observe(Some(&running), 3600.0);
        let open = telemetry.open.clone().expect("the match is open");
        assert_eq!((open.played, open.frames), (1.0, 0));
        // Too few frames to speak of a pace.
        assert_eq!(telemetry.open.as_mut().map(OpenMatch::take_fps), Some(0));
    }

    #[test]
    fn the_tutorial_reports_each_step_once() {
        let setup = SkirmishSetup::default();
        let playing = snapshot(40, PlayerStatus::Playing);
        let mut telemetry = Telemetry::default();
        let mut at = |done: usize| {
            let mut scene = scene(7, &setup, &playing, "tutorial");
            scene.tutorial = Some((done, 9));
            telemetry.observe(Some(&scene), 0.02)
        };
        assert_eq!(kinds(&at(0)), ["launch", "match_start"]);
        assert!(at(0).is_empty());
        assert_eq!(at(1), [Event::TutorialStep { step: 1, of: 9 }]);
        assert!(at(1).is_empty());
        // Two steps met at once: the furthest is what counts.
        assert_eq!(at(3), [Event::TutorialStep { step: 3, of: 9 }]);
    }

    #[test]
    fn a_saved_match_already_over_has_no_end_to_tell() {
        let setup = SkirmishSetup::default();
        let won = snapshot(9000, PlayerStatus::Won);
        let mut telemetry = Telemetry::default();
        let events = telemetry.observe(Some(&scene(7, &setup, &won, "loaded")), 0.02);
        assert_eq!(kinds(&events), ["launch", "match_start"]);
        assert!(telemetry.observe(None, 0.02).is_empty());
    }

    #[test]
    fn switched_off_and_on_again_nothing_ties_the_two_together() {
        let setup = SkirmishSetup::default();
        let playing = snapshot(40, PlayerStatus::Playing);
        let mut telemetry = Telemetry::default();
        telemetry.observe(Some(&scene(7, &setup, &playing, "skirmish")), 0.02);
        let before = telemetry.session.clone();

        telemetry.hush();
        assert_eq!(telemetry.open, None);
        let after = telemetry.session.clone();
        assert_ne!(after, before);
        // Once, not anew every frame they stay off.
        telemetry.hush();
        assert_eq!(telemetry.session, after);

        // On again in the same match: it is a match begun, not one left.
        let events = telemetry.observe(Some(&scene(7, &setup, &playing, "skirmish")), 0.02);
        assert_eq!(kinds(&events), ["match_start"]);
    }

    #[test]
    fn progress_is_reported_often_early_and_then_every_five_minutes() {
        let marks: Vec<u32> = std::iter::successors(Some(next_mark(0)), |at| Some(next_mark(*at)))
            .take(7)
            .collect();
        assert_eq!(marks, [60, 180, 300, 600, 900, 1200, 1500]);
        // Late to a mark, the next is still ahead.
        assert_eq!(next_mark(950), 1200);
    }

    #[test]
    fn every_report_the_game_makes_is_one_a_server_takes() {
        let setup = SkirmishSetup::default();
        let playing = snapshot(40, PlayerStatus::Playing);
        let mut telemetry = Telemetry::default();
        let install = new_install_id();
        assert!(is_install_id(&install));
        let mut events = telemetry.observe(Some(&scene(7, &setup, &playing, "skirmish")), 0.02);
        events.extend(telemetry.observe(None, 0.02));
        assert_eq!(kinds(&events), ["launch", "match_start", "match_end"]);
        for event in events {
            let report = Report {
                install: install.clone(),
                session: telemetry.session.clone(),
                version: env!("CARGO_PKG_VERSION").to_owned(),
                platform: platform().to_owned(),
                event,
            };
            assert_eq!(report.validate(), Ok(()), "{report:?}");
            telemetry.outbox.post(&report);
        }
        assert_eq!(telemetry.outbox.sent.len(), 3);
    }

    #[test]
    fn reports_go_beside_the_multiplayer_address() {
        assert_eq!(
            events_url("wss://example.test/ws").as_deref(),
            Some("https://example.test/events")
        );
        assert_eq!(
            events_url("ws://127.0.0.1:8080/ws").as_deref(),
            Some("http://127.0.0.1:8080/events")
        );
        assert_eq!(
            events_url("ws://127.0.0.1:8080/").as_deref(),
            Some("http://127.0.0.1:8080/events")
        );
        assert_eq!(events_url("https://example.test"), None);
        assert_eq!(events_url("ws://"), None);
        // This build's own server has one.
        assert!(events_url(DEFAULT_SERVER_URL).is_some());
    }

    #[test]
    fn the_switch_decides_whether_there_is_an_install_id() {
        let mut app = App::new();
        app.insert_resource(Settings::default())
            .add_systems(Update, keep_install_id);
        // Not in the frame the settings were loaded in: they would not be
        // saved for it.
        app.update();
        assert_eq!(app.world().resource::<Settings>().install_id, None);
        app.update();
        let first = app.world().resource::<Settings>().install_id.clone();
        assert!(first.as_deref().is_some_and(is_install_id));
        // Kept from one frame to the next.
        app.update();
        assert_eq!(app.world().resource::<Settings>().install_id, first);

        app.world_mut().resource_mut::<Settings>().share_usage = false;
        app.update();
        assert_eq!(app.world().resource::<Settings>().install_id, None);

        // Switched on again: a new number, not the old one.
        app.world_mut().resource_mut::<Settings>().share_usage = true;
        app.update();
        let second = app.world().resource::<Settings>().install_id.clone();
        assert!(second.as_deref().is_some_and(is_install_id));
        assert_ne!(second, first);
    }
}
