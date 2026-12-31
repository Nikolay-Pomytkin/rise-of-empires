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

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use protocol::history::{map_label, opening_label};
use protocol::telemetry::{
    clean_text, label, Event, Interactions, MatchExit, PlacementOutcome, PresenceMode, Report,
    EVENTS_PATH, INSTALL_LEN, MAX_ERROR_MESSAGE, MAX_TEXT, SESSION_LEN,
};
use shared::{AiDifficulty, PlayerStatus, VictoryCondition, WorldSnapshot};

use crate::account::Account;
use crate::game_state::{random_u64, GameSetupData, GameState};
use crate::history::MatchRecord;
use crate::net::DEFAULT_SERVER_URL;
use crate::render::{active_scale_x100, AutoScale};
use crate::session::SimSession;
use crate::settings::Settings;
use crate::ui::{tutorial::Progress as TutorialProgress, DevConsole, Tutorial};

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

/// Client errors sent in one run, at most: a per-frame failure must not
/// fill `/events`.
const MOST_ERRORS: u8 = 10;

/// Seconds between writes of the web pagehide snapshot of a match.
#[cfg_attr(not(all(target_arch = "wasm32", not(test))), expect(dead_code))]
const UNLOAD_EVERY: f32 = 5.0;

/// Frames a launch may wait for a real window (and GPU) before it is sent
/// as it stands. [`Telemetry::observe`] still emits it on the first call.
const LAUNCH_WAIT_FRAMES: u8 = 2;

pub struct TelemetryPlugin;

impl Plugin for TelemetryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Telemetry>()
            .add_systems(Update, keep_install_id)
            // Observe after pointer input, the menu actions and the privacy
            // switch, including the last frame before Exit to desktop.
            .add_systems(Last, report);
        // Give the sender a chance to close the run on normal exit. A
        // killed process or slow network is covered by the server timeout.
        #[cfg(all(not(target_arch = "wasm32"), not(test)))]
        app.add_systems(Last, close_presence.after(report));
    }
}

#[cfg(all(not(target_arch = "wasm32"), not(test)))]
fn close_presence(exits: MessageReader<AppExit>, mut telemetry: ResMut<Telemetry>) {
    if !exits.is_empty() {
        telemetry.outbox.worker.take();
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
    /// Lobby and error events pushed from the rest of the client, sent
    /// the next time [`report`] runs with reports on.
    queued: Vec<Event>,
    errors_sent: u8,
    last_error: Option<(String, String)>,
    /// A launch held until the window has a size.
    held_launch: Option<Event>,
    launch_wait: u8,
    #[cfg_attr(not(all(target_arch = "wasm32", not(test))), expect(dead_code))]
    last_unload_at: f32,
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
            queued: Vec::new(),
            errors_sent: 0,
            last_error: None,
            held_launch: None,
            launch_wait: 0,
            last_unload_at: f32::NEG_INFINITY,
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
    /// Last seen match clock, age and render scale: a leave has no scene.
    last_clock: u32,
    /// Union of observations so short-lived features survive until the
    /// next scheduled report. Never inspect the entity list every frame.
    observed: u32,
    interactions: Interactions,
    /// Flush the first refusal in each group and Skip without waiting
    /// for the first minute. Later attempts ride on normal samples.
    changed: bool,
    exit: Option<MatchExit>,
    sampled_at: Option<u32>,
    last_age: u8,
    last_render_scale_x100: u16,
    match_id: String,
    console: bool,
    /// [`DevConsole::changes`] when this match was first seen.
    console_seen: u32,
    resigned: bool,
}

impl OpenMatch {
    /// Take in a frame of the match, `seconds` after the last. One that is
    /// not `drawn`, because nobody can see the window, says nothing of how
    /// fast this machine draws.
    fn frame(&mut self, seconds: f32, drawn: bool) {
        if !seconds.is_finite() || seconds <= 0.0 {
            return;
        }
        self.played += seconds.min(LONGEST_FRAME);
        if drawn && seconds <= LONGEST_FRAME {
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

    fn remember(&mut self, scene: &Scene, status: PlayerStatus) {
        self.last_clock = scene.clock();
        if !self.ended
            && (self.sampled_at != Some(self.last_clock) || status != PlayerStatus::Playing)
        {
            self.sampled_at = Some(self.last_clock);
            self.observed |= scene.features();
        }
        self.last_age = scene.age;
        self.last_render_scale_x100 = scene.render_scale_x100;
        self.console |= scene.console || scene.console_changes != self.console_seen;
        self.resigned |= scene.resigned;
        if !scene.match_id.is_empty() {
            self.match_id.clone_from(&scene.match_id);
        }
    }

    fn progress(&self, fps: u16) -> Event {
        Event::MatchProgress {
            number: self.number,
            played: self.played as u32,
            clock: self.last_clock,
            age: self.last_age,
            fps,
            render_scale_x100: self.last_render_scale_x100,
            observed: Some(self.observed),
            interactions: Some(self.interactions.clone()),
        }
    }

    fn end_left(&mut self) -> Event {
        Event::MatchEnd {
            number: self.number,
            result: "left".to_owned(),
            exit: self.exit.filter(|_| !self.resigned),
            interactions: Some(self.interactions.clone()),
            observed: Some(self.observed),
            classic_win: String::new(),
            played: self.played as u32,
            clock: self.last_clock,
            age: self.last_age,
            fps: self.take_fps(),
            console: self.console,
            resigned: self.resigned,
            render_scale_x100: self.last_render_scale_x100,
            match_id: self.match_id.clone(),
        }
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
    /// `skirmish`, `tutorial`, `loaded`, `campaign` or `multiplayer`.
    mode: &'static str,
    setup: &'a shared::SkirmishSetup,
    snapshot: &'a WorldSnapshot,
    looks: Option<&'a crate::session::MatchInfo>,
    me: shared::PlayerId,
    tick_rate: u32,
    /// The local player's age, counted from 1.
    age: u8,
    /// Whether the match is going on this frame (not under a pause).
    runs: bool,
    /// Whether this frame is drawn (`pacing::Seen`).
    drawn: bool,
    /// How far the player is, in the tutorial.
    tutorial: Option<TutorialProgress>,
    match_id: String,
    quick_battle: bool,
    render_scale_x100: u16,
    console: bool,
    console_changes: u32,
    resigned: bool,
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

    fn classic_win(&self) -> String {
        if self.setup.victory != VictoryCondition::Classic {
            return String::new();
        }
        self.snapshot
            .players
            .iter()
            .find_map(|player| player.classic_win())
            .map_or_else(String::new, |win| victory_label(win).to_owned())
    }

    /// Only this player's state. Even a public strike by another player
    /// does not count as using a missile. The final draw is match-wide.
    fn features(&self) -> u32 {
        use crate::session::UnitLook;
        use protocol::telemetry::observed::*;
        use shared::{BuildingType, EntityType, UnitType};
        let mut bits = 0;
        let snap = self.snapshot;
        if snap
            .ruins
            .iter()
            .any(|r| r.pickup.is_some_and(|p| p.player == self.me))
        {
            bits |= RUINS;
        }
        if snap.missiles.strikes.iter().any(|s| s.owner == self.me) {
            bits |= LAUNCH;
        }
        if snap
            .missiles
            .final_impact(snap.players.len())
            .is_some_and(|at| at <= snap.tick)
        {
            bits |= NUCLEAR_DRAW;
        }
        if let Some(player) = snap.players.iter().find(|p| p.id == self.me) {
            if !player.rares.is_empty() {
                bits |= MERCHANT;
            }
            if let Some(info) = self.looks {
                for tech in &info.tech_tree().techs {
                    if let Some(project) = tech.project() {
                        if player.researched_techs.contains(&tech.id) {
                            bits |= match project {
                                shared::LibraryProject::StrategicShield => SHIELD,
                                shared::LibraryProject::WorldFederation => FEDERATION,
                                shared::LibraryProject::GlobalProsperity => PROSPERITY,
                                shared::LibraryProject::Automation => AUTOMATION,
                            };
                        }
                    }
                }
            }
        }
        for e in snap.entities.iter().filter(|e| e.owner == Some(self.me)) {
            match e.entity_type {
                EntityType::Building(BuildingType::MissileSilo)
                    if e.construction.is_none() && e.assimilating.is_none() =>
                {
                    bits |= SILO
                }
                EntityType::Unit(UnitType::Citizen)
                    if e.inside.is_some() && bits & SHELTER == 0 =>
                {
                    if snap.entities.iter().any(|city| {
                        Some(city.id) == e.inside
                            && city.entity_type == EntityType::Building(BuildingType::TownCenter)
                    }) {
                        bits |= SHELTER;
                    }
                }
                EntityType::Unit(UnitType::Caravan) if e.trade.is_some() => bits |= CARAVAN,
                EntityType::Unit(UnitType::Squadron) => bits |= AIRCRAFT,
                EntityType::Unit(kind) => {
                    if let Some(info) = self.looks {
                        if matches!(info.unit_look(e.owner, kind), UnitLook::Signature(_)) {
                            bits |= if info.look_era(e.owner, kind) >= 4 {
                                MODERN_SIGNATURE
                            } else {
                                SIGNATURE
                            };
                        }
                    }
                }
                _ => {}
            }
        }
        bits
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
            opening: opening_label(self.setup.opening).to_owned(),
            match_id: self.match_id.clone(),
            quick_battle: self.quick_battle,
            rules: Some(self.setup.rules),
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
            events.push(Event::launch_plain());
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
                    events.push(open.end_left());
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
                last_clock: scene.clock(),
                observed: 0,
                interactions: Interactions::default(),
                changed: false,
                exit: None,
                sampled_at: None,
                last_age: scene.age,
                last_render_scale_x100: scene.render_scale_x100,
                match_id: scene.match_id.clone(),
                console: scene.console,
                console_seen: scene.console_changes,
                resigned: scene.resigned,
            });
        }
        let Some(open) = self.open.as_mut() else {
            return events;
        };
        let status = scene.status();
        open.remember(scene, status);

        if let Some(tutorial) = scene.tutorial {
            // Starting a later part or resuming a rescued tutorial puts
            // some steps behind us before this attempt even begins.
            if tutorial.done > open.steps.max(tutorial.skipped) {
                open.steps = tutorial.done;
                let count = |steps: usize| steps.min(usize::from(u8::MAX)) as u8;
                events.push(Event::TutorialStep {
                    number: Some(open.number),
                    step: count(tutorial.done),
                    of: count(tutorial.of),
                    skipped: count(tutorial.skipped),
                });
            }
        }
        if open.ended {
            return events;
        }
        if scene.runs {
            open.frame(seconds, scene.drawn);
        }

        let result = match status {
            PlayerStatus::Playing => None,
            PlayerStatus::Won => Some("won"),
            PlayerStatus::Draw => Some("draw"),
            PlayerStatus::Defeated => Some("lost"),
        };
        if let Some(result) = result {
            open.ended = true;
            events.push(Event::MatchEnd {
                number: open.number,
                result: result.to_owned(),
                exit: None,
                interactions: Some(open.interactions.clone()),
                classic_win: scene.classic_win(),
                played: open.played as u32,
                clock: scene.clock(),
                age: scene.age,
                fps: open.take_fps(),
                console: open.console,
                resigned: open.resigned,
                render_scale_x100: scene.render_scale_x100,
                observed: Some(open.observed),
                match_id: open.match_id.clone(),
            });
        } else if open.exit.is_some() {
            open.ended = true;
            events.push(open.end_left());
        } else if open.played as u32 >= open.next_mark {
            open.next_mark = next_mark(open.played as u32);
            let fps = open.take_fps();
            events.push(open.progress(fps));
        } else if open.changed {
            // Leave the FPS measurement and its reporting schedule alone.
            events.push(open.progress(0));
        }
        open.changed = false;
        events
    }

    fn active_number(&self) -> Option<u32> {
        self.open.as_ref().filter(|m| !m.ended).map(|m| m.number)
    }

    pub fn leave(&mut self, exit: MatchExit) {
        if let Some(open) = self.open.as_mut().filter(|m| !m.ended) {
            open.exit.get_or_insert(exit);
        }
    }

    pub fn skip_tutorial(&mut self) {
        if let Some(open) = self.open.as_mut().filter(|m| !m.ended) {
            open.changed |= !open.interactions.skipped_tutorial;
            open.interactions.skipped_tutorial = true;
        }
    }

    pub fn placement(&mut self, building: shared::BuildingType, outcome: PlacementOutcome) {
        let Some(open) = self.open.as_mut().filter(|m| !m.ended) else {
            return;
        };
        let attempts = match building {
            shared::BuildingType::LumberCamp => &mut open.interactions.lumber_camp,
            shared::BuildingType::Mine => &mut open.interactions.mine,
            _ => &mut open.interactions.other,
        };
        open.changed |= outcome != PlacementOutcome::Issued
            && attempts.keys().all(|&key| key == PlacementOutcome::Issued);
        let count = attempts.entry(outcome).or_default();
        *count = count.saturating_add(1);
        // A quick retry and then closing the tab can fit entirely between
        // timer ticks. Refresh the local snapshot without sending a beacon.
        #[cfg(all(target_arch = "wasm32", not(test)))]
        {
            self.last_unload_at = f32::NEG_INFINITY;
        }
    }

    /// Queue an event from the rest of the client. Sent when reports are
    /// on; a per-frame error is counted and dropped after [`MOST_ERRORS`].
    pub fn queue_event(&mut self, event: Event) {
        if self.quiet {
            return;
        }
        match event {
            Event::ClientError {
                source,
                message,
                number,
                site,
            } => {
                if self.errors_sent >= MOST_ERRORS {
                    return;
                }
                let source = label(&source);
                let message = clean_text(&message, MAX_ERROR_MESSAGE);
                if source.is_empty() || message.is_empty() {
                    return;
                }
                if self
                    .last_error
                    .as_ref()
                    .is_some_and(|(last_source, last_message)| {
                        last_source == &source && last_message == &message
                    })
                {
                    return;
                }
                self.last_error = Some((source.clone(), message.clone()));
                self.errors_sent += 1;
                self.queued.push(Event::ClientError {
                    source,
                    message,
                    number,
                    site,
                });
            }
            Event::Lobby {
                action,
                public_lobbies,
                detail,
            } => {
                if action.is_empty() {
                    return;
                }
                self.queued.push(Event::Lobby {
                    action: label(&action),
                    public_lobbies,
                    detail: if detail.is_empty() {
                        String::new()
                    } else {
                        label(&detail)
                    },
                });
            }
            other => self.queued.push(other),
        }
    }

    pub fn push_lobby(&mut self, action: &str, public_lobbies: usize, detail: &str) {
        self.queue_event(Event::Lobby {
            action: action.to_owned(),
            public_lobbies: public_lobbies.min(usize::from(u16::MAX)) as u16,
            detail: detail.to_owned(),
        });
    }

    pub fn push_error(&mut self, source: &str, message: &str) {
        self.queue_event(Event::ClientError {
            site: None,
            source: source.to_owned(),
            message: message.to_owned(),
            number: if source == "graphics" {
                self.active_number()
            } else {
                None
            },
        });
    }

    fn take_queued(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.queued)
    }

    /// Reports were switched off: forget the match and say nothing of it.
    /// And take a new id for the run, so that if they are switched on
    /// again, nothing ties what is sent then to what was sent before.
    pub fn hush(&mut self) {
        if !std::mem::replace(&mut self.quiet, true) {
            self.open = None;
            self.session = random_hex(SESSION_LEN / 8);
            self.queued.clear();
            #[cfg(all(not(target_arch = "wasm32"), not(test)))]
            if let Some((_, cancelled)) = &self.outbox.worker {
                // Cancel before disconnect so even a close is suppressed.
                cancelled.store(true, Ordering::Release);
                self.outbox.worker.take();
            }
            #[cfg(all(target_arch = "wasm32", not(test)))]
            if self.outbox.mode.take().is_some() {
                page_callback("__riseSetPresence", |callback, window| {
                    let _ = callback.call1(window, &wasm_bindgen::JsValue::NULL);
                });
            }
            self.errors_sent = 0;
            self.last_error = None;
            self.held_launch = None;
            self.launch_wait = 0;
            clear_panic_context();
            clear_unload_snapshot();
            #[cfg(all(target_arch = "wasm32", not(test)))]
            if let Some(window) = web_sys::window() {
                // Stored settings can lag behind this frame or fail to save.
                let _ = js_sys::Reflect::set(
                    &window,
                    &"__riseTelemetryUrl".into(),
                    &wasm_bindgen::JsValue::NULL,
                );
            }
        }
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
        VictoryCondition::Classic => "classic",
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

fn match_mode(session: &SimSession, campaign: bool, tutorial: bool) -> &'static str {
    // Every Conquest encounter enters through start_saved, even a fresh attack.
    if session.remote {
        "multiplayer"
    } else if campaign {
        "campaign"
    } else if tutorial {
        "tutorial"
    } else if session.loaded {
        "loaded"
    } else {
        "skirmish"
    }
}

/// A check-in describes the screen even before a match starts. A pause
/// retains the activity, while a replay never becomes a match report.
fn presence_mode(state: &GameState, watching: bool, mode: &str) -> PresenceMode {
    match state {
        GameState::MainMenu | GameState::Profile | GameState::GameSetup => PresenceMode::Menu,
        GameState::Preparing => PresenceMode::Tutorial,
        GameState::Conquest => PresenceMode::Campaign,
        GameState::Multiplayer => PresenceMode::Multiplayer,
        GameState::InGame | GameState::Paused if watching => PresenceMode::Replay,
        GameState::InGame | GameState::Paused => match mode {
            "tutorial" => PresenceMode::Tutorial,
            "campaign" => PresenceMode::Campaign,
            "multiplayer" => PresenceMode::Multiplayer,
            // A quick battle, a custom skirmish or a local save.
            _ => PresenceMode::SinglePlayer,
        },
    }
}

/// Watch the game and send what [`Telemetry::observe`] finds to report.
#[allow(clippy::too_many_arguments)]
fn report(
    settings: Res<Settings>,
    state: Res<State<GameState>>,
    session: NonSend<SimSession>,
    pending: NonSend<crate::save_load::PendingLoad>,
    setup: Res<GameSetupData>,
    tutorial: Res<Tutorial>,
    mut campaign: ResMut<crate::conquest::Conquest>,
    time: Res<Time<Real>>,
    mut telemetry: ResMut<Telemetry>,
    account: Res<Account>,
    record: Res<MatchRecord>,
    console: Res<DevConsole>,
    (auto, seen): (Res<AutoScale>, Res<crate::pacing::Seen>),
    windows: Query<&Window, With<PrimaryWindow>>,
    adapter: Option<Res<bevy::render::renderer::RenderAdapterInfo>>,
) {
    // Discard actions during opt-out too, so they cannot follow a new ID.
    let install = settings
        .install_id
        .as_deref()
        .filter(|_| settings.share_usage);
    let actions = campaign
        .bypass_change_detection()
        .take_usage(install.is_some(), seen.0);
    let Some(install) = install else {
        if !telemetry.quiet {
            telemetry.hush();
        }
        return;
    };

    let window = windows.single().ok();
    let display = window.map(|window| window.scale_factor()).unwrap_or(0.0);
    let render_scale_x100 = active_scale_x100(&settings, &auto, display);
    let match_id = record.entry.map(|id| id.to_string()).unwrap_or_default();
    let resigned = session.current.as_ref().is_some_and(|snapshot| {
        snapshot
            .players
            .iter()
            .any(|player| player.id == session.player && player.resigned)
    });

    // A replay watched is no match played.
    let watching = session.watching();
    let mode = match_mode(&session, campaign.in_battle(), setup.tutorial);
    let in_match = matches!(state.get(), GameState::InGame | GameState::Paused)
        && session.started
        && !watching;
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
                mode,
                setup: info.setup(),
                looks: Some(info),
                snapshot,
                me: session.player,
                tick_rate: session.tick_rate,
                age,
                runs: crate::pacing::match_runs(state.get(), session.remote),
                drawn: seen.0,
                tutorial: tutorial.progress(),
                match_id,
                quick_battle: setup.quick_battle && !session.remote && !session.loaded,
                render_scale_x100,
                console: record.console_used(),
                console_changes: console.changes,
                resigned,
            })
        }
        _ => None,
    };

    // Most frames have nothing to report: leave the resource unchanged then.
    let telemetry = telemetry.bypass_change_detection();
    telemetry.quiet = false;
    // Independent of launch and match events, including after re-enabling.
    #[cfg(not(test))]
    telemetry.outbox.update_presence(
        install,
        &telemetry.session,
        presence_mode(state.get(), watching, mode),
    );
    for (action, turn) in actions {
        telemetry.queue_event(Event::Campaign {
            action,
            turn,
            campaign_discovery: true,
        });
    }
    let device_hash = Some(account.key_hash_hex());
    // A successful load from Pause (including a Conquest checkpoint)
    // replaces this match. A failed load leaves no pending session.
    if in_match && pending.0.is_some() {
        telemetry.leave(MatchExit::Load);
    }
    let mut events = telemetry.observe(scene.as_ref(), time.delta_secs());
    record_panic_context(
        events_url(DEFAULT_SERVER_URL).as_deref().unwrap_or(""),
        install,
        &telemetry.session,
        env!("CARGO_PKG_VERSION"),
        platform(),
        device_hash.as_deref(),
        telemetry.active_number(),
    );

    let gpu = gpu_name(adapter.as_deref());
    let cores = cpu_cores();
    let render_scale = settings.render_scale.label().to_ascii_lowercase();
    let attribution = launch_attribution();
    events.extend(telemetry.take_queued());

    let mut send = Vec::new();
    for event in events {
        if matches!(event, Event::Launch { .. }) {
            let enriched = enrich_launch(event, &gpu, window, cores, &render_scale, &attribution);
            if should_hold_launch(window, telemetry.launch_wait) {
                telemetry.held_launch = Some(enriched);
                telemetry.launch_wait = telemetry.launch_wait.saturating_add(1);
                continue;
            }
            send.push(enriched);
        } else {
            send.push(event);
        }
    }
    if let Some(held) = telemetry.held_launch.take() {
        let enriched = enrich_launch(held, &gpu, window, cores, &render_scale, &attribution);
        if should_hold_launch(window, telemetry.launch_wait) {
            telemetry.held_launch = Some(enriched);
            telemetry.launch_wait = telemetry.launch_wait.saturating_add(1);
        } else {
            send.push(enriched);
        }
    }

    let mut refresh = false;
    for event in send {
        refresh |= matches!(
            event,
            Event::MatchStart { .. } | Event::MatchProgress { .. }
        );
        let report = Report {
            install: install.to_owned(),
            session: telemetry.session.clone(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            platform: platform().to_owned(),
            device_hash: device_hash.clone(),
            event,
        };
        if let Err(err) = report.validate() {
            // A server would turn it away; say so where a developer sees.
            warn!("A usage report was left unsent: {err}");
            continue;
        }
        telemetry.outbox.post(&report);
    }

    refresh_unload_snapshot(
        telemetry,
        install,
        device_hash.as_deref(),
        time.elapsed_secs(),
        refresh,
    );
}

fn should_hold_launch(window: Option<&Window>, waited: u8) -> bool {
    let ready =
        window.is_some_and(|window| window.physical_width() > 0 && window.physical_height() > 0);
    !ready && waited < LAUNCH_WAIT_FRAMES
}

fn enrich_launch(
    _event: Event,
    gpu: &str,
    window: Option<&Window>,
    cores: u8,
    render_scale: &str,
    attribution: &(String, String, String),
) -> Event {
    let (viewport_w, viewport_h, dpr_x100) = window.map_or((0, 0, 0), |window| {
        (
            window.width().round().clamp(0.0, 16384.0) as u16,
            window.height().round().clamp(0.0, 16384.0) as u16,
            (window.scale_factor() * 100.0).round().clamp(0.0, 1000.0) as u16,
        )
    });
    Event::Launch {
        campaign_discovery: true,
        referrer: attribution.0.clone(),
        utm_source: attribution.1.clone(),
        utm_campaign: attribution.2.clone(),
        gpu: clean_text(gpu, MAX_TEXT),
        viewport_w,
        viewport_h,
        dpr_x100,
        cores,
        render_scale: label(render_scale),
    }
}

fn gpu_name(adapter: Option<&bevy::render::renderer::RenderAdapterInfo>) -> String {
    adapter
        .map(|info| info.name.clone())
        .filter(|name| !name.is_empty())
        .unwrap_or_default()
}

fn cpu_cores() -> u8 {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .map(|window| window.navigator().hardware_concurrency())
            .map(|cores| cores.round().clamp(0.0, 255.0) as u8)
            .unwrap_or(0)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::thread::available_parallelism()
            .map(|n| n.get().min(255) as u8)
            .unwrap_or(0)
    }
}

fn launch_attribution() -> (String, String, String) {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(stored) = stored_attribution() {
            return stored;
        }
        document_attribution()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        (String::new(), String::new(), String::new())
    }
}

#[cfg(target_arch = "wasm32")]
fn stored_attribution() -> Option<(String, String, String)> {
    let text = web_sys::window()?
        .local_storage()
        .ok()
        .flatten()?
        .get_item("rise-rts.ref")
        .ok()
        .flatten()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let text_of = |key: &str, max: usize| {
        value
            .get(key)
            .and_then(|v| v.as_str())
            .map(|v| clean_text(v, max))
            .unwrap_or_default()
    };
    Some((
        text_of("referrer", MAX_TEXT),
        text_of("utm_source", 48),
        text_of("utm_campaign", 48),
    ))
}

#[cfg(target_arch = "wasm32")]
fn document_attribution() -> (String, String, String) {
    let Some(window) = web_sys::window() else {
        return (String::new(), String::new(), String::new());
    };
    let referrer = window
        .document()
        .map(|document| document.referrer())
        .unwrap_or_default();
    let page_host = js_string(&window, "location", "hostname");
    let referrer = match web_sys::Url::new(&referrer) {
        Ok(url) if !url.hostname().is_empty() && url.hostname() != page_host => {
            clean_text(&url.hostname().to_ascii_lowercase(), MAX_TEXT)
        }
        _ => String::new(),
    };
    let search = js_string(&window, "location", "search");
    let utm_source = query_param(&search, "utm_source")
        .or_else(|| query_param(&search, "ref"))
        .map(|v| clean_text(&v, 48))
        .unwrap_or_default();
    let utm_campaign = query_param(&search, "utm_campaign")
        .map(|v| clean_text(&v, 48))
        .unwrap_or_default();
    (referrer, utm_source, utm_campaign)
}

#[cfg(target_arch = "wasm32")]
fn js_string(window: &web_sys::Window, object: &str, field: &str) -> String {
    js_sys::Reflect::get(window, &object.into())
        .ok()
        .and_then(|value| js_sys::Reflect::get(&value, &field.into()).ok())
        .and_then(|value| value.as_string())
        .unwrap_or_default()
}

#[cfg(target_arch = "wasm32")]
fn query_param(search: &str, key: &str) -> Option<String> {
    let search = search.trim().trim_start_matches('?');
    for pair in search.split('&') {
        let mut parts = pair.splitn(2, '=');
        if parts.next() != Some(key) {
            continue;
        }
        let raw = parts.next().unwrap_or("");
        return Some(raw.replace('+', " "));
    }
    None
}

fn refresh_unload_snapshot(
    telemetry: &mut Telemetry,
    install: &str,
    device_hash: Option<&str>,
    elapsed: f32,
    refresh: bool,
) {
    #[cfg(not(all(target_arch = "wasm32", not(test))))]
    {
        let _ = (telemetry, install, device_hash, elapsed, refresh);
    }
    #[cfg(all(target_arch = "wasm32", not(test)))]
    {
        publish_events_url();
        if telemetry.active_number().is_none() {
            clear_unload_snapshot();
            return;
        }
        let Some(open) = telemetry.open.as_ref() else {
            return;
        };
        let due = refresh || elapsed - telemetry.last_unload_at >= UNLOAD_EVERY;
        if !due {
            return;
        }
        let Some(url) = events_url(DEFAULT_SERVER_URL) else {
            return;
        };
        let report = Report {
            install: install.to_owned(),
            session: telemetry.session.clone(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            platform: platform().to_owned(),
            device_hash: device_hash.map(str::to_owned),
            // Pagehide can be followed by pageshow. It proves no outcome.
            event: open.progress(0),
        };
        if report.validate().is_err() {
            return;
        }
        write_unload_snapshot(&url, &report.to_json());
        telemetry.last_unload_at = elapsed;
    }
}

#[cfg(all(target_arch = "wasm32", not(test)))]
fn write_unload_snapshot(url: &str, body: &str) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let snap = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&snap, &"url".into(), &wasm_bindgen::JsValue::from_str(url));
    let _ = js_sys::Reflect::set(
        &snap,
        &"body".into(),
        &wasm_bindgen::JsValue::from_str(body),
    );
    let _ = js_sys::Reflect::set(&window, &"__riseTelemetryUnload".into(), &snap);
}

fn clear_unload_snapshot() {
    #[cfg(all(target_arch = "wasm32", not(test)))]
    if let Some(window) = web_sys::window() {
        let _ = js_sys::Reflect::set(
            &window,
            &"__riseTelemetryUnload".into(),
            &wasm_bindgen::JsValue::NULL,
        );
    }
}

#[cfg(all(target_arch = "wasm32", not(test)))]
fn publish_events_url() {
    let Some(url) = events_url(DEFAULT_SERVER_URL) else {
        return;
    };
    if let Some(window) = web_sys::window() {
        let _ = js_sys::Reflect::set(
            &window,
            &"__riseTelemetryUrl".into(),
            &wasm_bindgen::JsValue::from_str(&url),
        );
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

#[derive(Clone)]
struct PanicContext {
    url: String,
    install: String,
    session: String,
    version: String,
    platform: String,
    device_hash: Option<String>,
    number: Option<u32>,
}

static PANIC_CONTEXT: Mutex<Option<PanicContext>> = Mutex::new(None);

/// Remember enough of this run to send one [`Event::ClientError`] from the
/// panic hook. Cleared when reports are off.
fn record_panic_context(
    url: &str,
    install: &str,
    session: &str,
    version: &str,
    platform: &str,
    device_hash: Option<&str>,
    number: Option<u32>,
) {
    let Ok(mut slot) = PANIC_CONTEXT.lock() else {
        return;
    };
    *slot = Some(PanicContext {
        url: url.to_owned(),
        install: install.to_owned(),
        session: session.to_owned(),
        version: version.to_owned(),
        platform: platform.to_owned(),
        device_hash: device_hash.map(str::to_owned),
        number,
    });
}

fn clear_panic_context() {
    if let Ok(mut slot) = PANIC_CONTEXT.lock() {
        *slot = None;
    }
}

/// Report the first panic before the hook that was there writes it down. In
/// the browser the page is left its words as well: all it hears of a crash
/// otherwise is "unreachable". There the program can be called again after
/// it, and what panics then does so because of the first. On the desktop a
/// message box tells the player ([`crate::trouble`]), and the program ends
/// when they have closed it.
pub fn hook_panics() {
    static PANICKED: AtomicBool = AtomicBool::new(false);
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let first = !PANICKED.swap(true, Ordering::Relaxed);
        if first {
            let message = clean_text(&info.to_string(), MAX_ERROR_MESSAGE);
            let reported = send_panic_report(info.location());
            tell_page_of_panic(&message, reported);
        }
        previous(info);
        #[cfg(not(target_arch = "wasm32"))]
        if first {
            crate::trouble::tell_of_panic(&info.to_string());
        }
    }));
}

// A repeatable identifier, independent of the build machine. Never transmit
// the path (which can include a username) or any text from the exception.
fn panic_site(path: &str, line: u32, column: u32) -> Option<String> {
    if line == 0 || column == 0 {
        return None;
    }
    let path = path.replace('\\', "/");
    let file = if path.ends_with("/platform_impl/web/event_loop/runner.rs") {
        "winit-web".to_string()
    } else {
        // FNV-1a on the source path under src/ only, or just the basename.
        let relative = path.rsplit_once("src/").map_or_else(
            || path.rsplit('/').next().unwrap_or_default(),
            |(_, suffix)| suffix,
        );
        let id = relative.bytes().fold(0x811c9dc5u32, |id, byte| {
            (id ^ u32::from(byte)).wrapping_mul(0x01000193)
        });
        format!("{id:08x}")
    };
    Some(format!("{file}:{line}:{column}"))
}

fn panic_event(number: Option<u32>, site: Option<String>, unloading: bool) -> Event {
    Event::ClientError {
        source: if unloading { "teardown" } else { "panic" }.into(),
        message: "Rust panic".into(),
        number: if unloading { None } else { number },
        site,
    }
}

/// Only suppress the browser fallback when the beacon was actually queued.
fn send_panic_report(location: Option<&std::panic::Location<'_>>) -> bool {
    let ctx = match PANIC_CONTEXT.try_lock() {
        Ok(slot) => slot.clone(),
        Err(_) => None,
    };
    let Some(ctx) = ctx else {
        return false;
    };
    if ctx.url.is_empty() || !is_install_id(&ctx.install) {
        return false;
    }
    #[cfg(all(target_arch = "wasm32", not(test)))]
    let unloading = web_sys::window()
        .and_then(|window| js_sys::Reflect::get(&window, &"__riseUnloading".into()).ok())
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    #[cfg(not(all(target_arch = "wasm32", not(test))))]
    let unloading = false;
    let site = location.and_then(|at| panic_site(at.file(), at.line(), at.column()));
    let report = Report {
        install: ctx.install,
        session: ctx.session,
        version: ctx.version,
        platform: ctx.platform,
        device_hash: ctx.device_hash,
        event: panic_event(ctx.number, site, unloading),
    };
    if report.validate().is_err() {
        return false;
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        post_panic(&ctx.url, &report.to_json())
    }))
    .unwrap_or(false)
}

/// Leave a panic's words where the page finds them when the browser tells
/// it the program has stopped (`client/index.html`), and whether they have
/// gone out in a report already.
#[cfg(all(target_arch = "wasm32", not(test)))]
fn tell_page_of_panic(message: &str, reported: bool) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let panic = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&panic, &"message".into(), &message.into());
    let _ = js_sys::Reflect::set(&panic, &"reported".into(), &reported.into());
    let _ = js_sys::Reflect::set(&window, &"__risePanic".into(), &panic);
}

#[cfg(not(all(target_arch = "wasm32", not(test))))]
fn tell_page_of_panic(_message: &str, _reported: bool) {}

#[cfg(all(not(target_arch = "wasm32"), not(test)))]
fn post_panic(url: &str, body: &str) -> bool {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_millis(1500)))
        .http_status_as_error(false)
        .user_agent(concat!("RiseOfEmpires/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    agent
        .post(url)
        .header("content-type", "application/json")
        .send(body)
        .is_ok()
}

#[cfg(all(target_arch = "wasm32", not(test)))]
fn post_panic(url: &str, body: &str) -> bool {
    web_sys::window().is_some_and(|window| {
        window
            .navigator()
            .send_beacon_with_opt_str(url, Some(body))
            .unwrap_or(false)
    })
}

#[cfg(test)]
fn post_panic(_url: &str, _body: &str) -> bool {
    false
}

#[cfg(not(target_arch = "wasm32"))]
enum Outgoing {
    Report(String),
    Mode(PresenceMode),
}

/// The way out: a thread of its own on desktop, the browser's own
/// background sending on the web, and a list to look at in tests.
#[derive(Default)]
struct Outbox {
    #[cfg(not(test))]
    mode: Option<PresenceMode>,
    #[cfg(all(not(target_arch = "wasm32"), not(test)))]
    worker: Option<(
        std::sync::mpsc::Sender<Outgoing>,
        std::sync::Arc<AtomicBool>,
    )>,
    #[cfg(test)]
    sent: Vec<Report>,
}

impl Outbox {
    #[cfg(test)]
    fn post(&mut self, report: &Report) {
        self.sent.push(report.clone());
    }

    #[cfg(all(target_arch = "wasm32", not(test)))]
    fn update_presence(&mut self, install: &str, session: &str, mode: PresenceMode) {
        if self.mode == Some(mode) {
            return;
        }
        if self.mode.is_some() {
            // Only a fresh session may start a timer. Another tab could
            // have disabled reporting since we last updated the page.
            page_callback("__riseSetPresenceMode", |callback, window| {
                let _ = callback.call1(window, &mode.key().into());
            });
        } else if let Some(url) = crate::account::api_url(protocol::telemetry::PRESENCE_PATH) {
            page_callback("__riseSetPresence", |callback, window| {
                let _ = callback.call4(
                    window,
                    &url.into(),
                    &install.into(),
                    &session.into(),
                    &mode.key().into(),
                );
            });
        }
        self.mode = Some(mode);
    }

    #[cfg(all(not(target_arch = "wasm32"), not(test)))]
    fn update_presence(&mut self, install: &str, session: &str, mode: PresenceMode) {
        if let Some((worker, _)) = &self.worker {
            if self.mode != Some(mode) {
                let _ = worker.send(Outgoing::Mode(mode));
                self.mode = Some(mode);
            }
            return;
        }
        let Some(url) = events_url(DEFAULT_SERVER_URL) else {
            return;
        };
        let Some(presence_url) = crate::account::api_url(protocol::telemetry::PRESENCE_PATH) else {
            return;
        };
        let ping = protocol::telemetry::Presence {
            install: install.to_owned(),
            session: session.to_owned(),
            platform: "native".into(),
            mode: Some(mode),
            seq: 1,
            open: true,
        };
        let (sender, receiver) = std::sync::mpsc::channel();
        let cancelled = std::sync::Arc::new(AtomicBool::new(false));
        let stop = cancelled.clone();
        let started = std::thread::Builder::new()
            .name("usage reports".to_owned())
            .spawn(move || deliver(&url, &presence_url, receiver, &stop, ping));
        match started {
            Ok(_) => {
                self.worker = Some((sender, cancelled));
                self.mode = Some(mode);
            }
            Err(err) => debug!("Could not start sending usage reports: {err}"),
        }
    }

    #[cfg(all(not(target_arch = "wasm32"), not(test)))]
    fn post(&mut self, report: &Report) {
        if let Some((worker, _)) = &self.worker {
            let _ = worker.send(Outgoing::Report(report.to_json()));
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

/// The page owns the timer so background tabs do not depend on rendering.
#[cfg(all(target_arch = "wasm32", not(test)))]
fn page_callback(name: &str, call: impl FnOnce(js_sys::Function, &web_sys::Window)) {
    use wasm_bindgen::JsCast;
    let Some(window) = web_sys::window() else {
        return;
    };
    if let Some(callback) = js_sys::Reflect::get(&window, &name.into())
        .ok()
        .and_then(|value| value.dyn_into::<js_sys::Function>().ok())
    {
        call(callback, &window);
    }
}

/// Limit rapid changes to one check-in a second. Returning to the last
/// reported screen cancels the early check-in, as on the browser page.
#[cfg(not(target_arch = "wasm32"))]
fn pulse_delay(
    previous: Option<PresenceMode>,
    current: Option<PresenceMode>,
    interval: std::time::Duration,
) -> std::time::Duration {
    if previous == current {
        interval
    } else {
        interval.min(std::time::Duration::from_secs(1))
    }
}

/// Use wall time even when the window is minimized. Both an idle menu and
/// a busy queue must keep the run alive. Never wait for this thread on exit.
#[cfg(not(target_arch = "wasm32"))]
fn drive_reports(
    reports: std::sync::mpsc::Receiver<Outgoing>,
    cancelled: &AtomicBool,
    mut ping: protocol::telemetry::Presence,
    interval: std::time::Duration,
    mut report: impl FnMut(String),
    mut pulse: impl FnMut(&protocol::telemetry::Presence),
) {
    use std::sync::mpsc::RecvTimeoutError;
    use std::time::{Duration, Instant};
    let mut sent: Option<(Instant, Option<PresenceMode>)> = None;
    while !cancelled.load(Ordering::Acquire) {
        let wait = sent.map_or(Duration::ZERO, |(at, mode)| {
            pulse_delay(mode, ping.mode, interval).saturating_sub(at.elapsed())
        });
        if wait.is_zero() {
            pulse(&ping);
            ping.seq += 1;
            sent = Some((Instant::now(), ping.mode));
            continue;
        }
        let next = reports.recv_timeout(wait);
        if cancelled.load(Ordering::Acquire) {
            return;
        }
        match next {
            Ok(Outgoing::Report(message)) => report(message),
            Ok(Outgoing::Mode(mode)) => ping.mode = Some(mode),
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => {
                ping.open = false;
                pulse(&ping);
                return;
            }
        }
    }
}

#[cfg(all(not(target_arch = "wasm32"), not(test)))]
fn deliver(
    url: &str,
    presence_url: &str,
    reports: std::sync::mpsc::Receiver<Outgoing>,
    cancelled: &AtomicBool,
    ping: protocol::telemetry::Presence,
) {
    const GIVE_UP_AFTER: u32 = 3;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(5)))
        .http_status_as_error(false)
        .user_agent(concat!("RiseOfEmpires/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let mut failures = 0;
    drive_reports(
        reports,
        cancelled,
        ping,
        std::time::Duration::from_secs(30),
        |report| {
            if failures >= GIVE_UP_AFTER {
                return;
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
        },
        |ping| {
            // A dropped heartbeat must never consume the match report retry budget.
            let _ = agent
                .post(presence_url)
                .header("content-type", "application/json")
                .send(ping.to_json().as_str());
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{MapKind, PlayerId, SkirmishSetup};

    #[test]
    fn open_screen_distinguishes_paused_play_replays_and_stale_match_state() {
        use GameState::*;
        for screen in [MainMenu, GameSetup, Profile] {
            assert_eq!(presence_mode(&screen, true, "campaign"), PresenceMode::Menu);
        }
        for (screen, expected) in [
            (Multiplayer, PresenceMode::Multiplayer),
            (Preparing, PresenceMode::Tutorial),
            (Conquest, PresenceMode::Campaign),
        ] {
            assert_eq!(presence_mode(&screen, false, "skirmish"), expected);
        }
        for screen in [InGame, Paused] {
            for (mode, expected) in [
                ("skirmish", PresenceMode::SinglePlayer),
                ("loaded", PresenceMode::SinglePlayer),
                ("tutorial", PresenceMode::Tutorial),
                ("campaign", PresenceMode::Campaign),
                ("multiplayer", PresenceMode::Multiplayer),
            ] {
                assert_eq!(presence_mode(&screen, false, mode), expected);
                assert_eq!(presence_mode(&screen, true, mode), PresenceMode::Replay);
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn desktop_mode_changes_use_the_same_run_and_close_with_the_latest_mode() {
        use std::time::Duration;
        let interval = Duration::from_secs(30);
        let menu = Some(PresenceMode::Menu);
        let campaign = Some(PresenceMode::Campaign);
        assert_eq!(
            pulse_delay(menu, campaign, interval),
            Duration::from_secs(1)
        );
        assert_eq!(pulse_delay(menu, menu, interval), interval);
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(Outgoing::Mode(PresenceMode::Tutorial)).unwrap();
        tx.send(Outgoing::Mode(PresenceMode::Campaign)).unwrap();
        drop(tx);
        let mut pulses = Vec::new();
        let ping = protocol::telemetry::Presence {
            install: "a".repeat(INSTALL_LEN),
            session: "b".repeat(SESSION_LEN),
            platform: "native".into(),
            mode: menu,
            seq: 1,
            open: true,
        };
        drive_reports(
            rx,
            &AtomicBool::new(false),
            ping,
            interval,
            |_| panic!("a mode change must not create a stored event"),
            |ping| pulses.push((ping.seq, ping.open, ping.mode)),
        );
        assert_eq!(pulses, [(1, true, menu), (2, false, campaign)]);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn desktop_reports_presence_while_idle_and_stops_silently_on_opt_out() {
        use std::time::Duration;
        for opt_out in [false, true] {
            let (tx, rx) = std::sync::mpsc::channel();
            tx.send(Outgoing::Report("launch".to_owned())).unwrap();
            let mut tx = Some(tx);
            let cancelled = AtomicBool::new(false);
            let mut pulses = Vec::new();
            let mut events = Vec::new();
            let ping = protocol::telemetry::Presence {
                install: "a".repeat(INSTALL_LEN),
                session: "b".repeat(SESSION_LEN),
                platform: "native".into(),
                mode: Some(PresenceMode::Menu),
                seq: 1,
                open: true,
            };
            drive_reports(
                rx,
                &cancelled,
                ping,
                Duration::from_millis(2),
                |message| events.push(message),
                |ping| {
                    pulses.push((ping.seq, ping.open));
                    if opt_out || ping.seq == 2 {
                        cancelled.store(opt_out, Ordering::Release);
                        tx.take();
                    }
                },
            );
            if opt_out {
                assert_eq!(pulses, [(1, true)]);
                assert!(events.is_empty());
            } else {
                assert_eq!(pulses, [(1, true), (2, true), (3, false)]);
                assert_eq!(events, ["launch"]);
            }
        }
    }

    #[test]
    fn panic_reports_identify_code_without_exposing_build_paths_or_blaming_exit_on_play() {
        let site = panic_site("/Users/private/client/src/ui/popup.rs", 41, 2);
        assert_eq!(site, panic_site(r"C:\work\client\src\ui\popup.rs", 41, 2));
        assert_eq!(
            panic_site("client/src/telemetry.rs", 41, 2).as_deref(),
            Some("2882d7e1:41:2")
        );
        assert_ne!(site, panic_site("client/src/world/popup.rs", 41, 2));
        assert!(panic_site("unknown", 0, 0).is_none());
        let runner = panic_site(
            "winit-0.30.13/src/platform_impl/web/event_loop/runner.rs",
            683,
            69,
        );
        assert_eq!(runner.as_deref(), Some("winit-web:683:69"));
        let active = panic_event(Some(2), runner.clone(), false);
        assert!(
            matches!(active, Event::ClientError {number: Some(2), ref source, ..} if source == "panic")
        );
        let leaving = panic_event(Some(2), runner, true);
        assert!(
            matches!(leaving, Event::ClientError {number: None, ref source, ..} if source == "teardown")
        );
    }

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
            looks: None,
            me: PlayerId::PLAYER_1,
            tick_rate: 20,
            age: 2,
            runs: true,
            drawn: true,
            tutorial: None,
            match_id: String::new(),
            quick_battle: false,
            render_scale_x100: 0,
            console: false,
            console_changes: 0,
            resigned: false,
        }
    }

    impl Telemetry {
        pub(crate) fn test_match() -> Self {
            let mut reports = Self::default();
            let playing = snapshot(40, PlayerStatus::Playing);
            reports.observe(Some(&scene(7, &default(), &playing, "skirmish")), 0.);
            reports
        }

        pub(crate) fn test_interactions(&self) -> &Interactions {
            &self.open.as_ref().unwrap().interactions
        }

        pub(crate) fn test_reports(&self) -> &[Report] {
            &self.outbox.sent
        }
    }

    #[test]
    fn only_a_chosen_exit_is_intentional_and_a_result_takes_priority() {
        let setup = SkirmishSetup::default();
        let playing = snapshot(40, PlayerStatus::Playing);
        let at = scene(7, &setup, &playing, "tutorial");
        let mut reports = Telemetry::default();
        reports.observe(Some(&at), 0.);
        // Pagehide can resume. Losing the scene or socket proves no intent.
        assert!(matches!(
            reports.open.as_ref().unwrap().progress(0),
            Event::MatchProgress { .. }
        ));
        reports.push_error("ws_error", "Lost connection");
        assert!(matches!(
            reports.take_queued()[..],
            [Event::ClientError { number: None, .. }]
        ));
        assert!(matches!(
            reports.observe(None, 0.)[..],
            [Event::MatchEnd { exit: None, .. }]
        ));
        for exit in [
            MatchExit::Menu,
            MatchExit::Desktop,
            MatchExit::Load,
            MatchExit::PartComplete,
        ] {
            reports.observe(Some(&at), 0.);
            reports.leave(exit);
            let events = reports.observe(Some(&at), 0.);
            assert!(matches!(events.as_slice(), [Event::MatchEnd {
                exit: Some(action), interactions: Some(sample), ..
            }] if *action == exit && !sample.skipped_tutorial));
            assert_eq!(reports.active_number(), None);
            assert!(reports.observe(None, 0.).is_empty());
        }
        reports.observe(Some(&at), 0.);
        reports.leave(MatchExit::Menu);
        let won = snapshot(40, PlayerStatus::Won);
        let events = reports.observe(Some(&scene(7, &setup, &won, "tutorial")), 0.);
        assert!(
            matches!(events.as_slice(), [Event::MatchEnd { exit: None, result, .. }] if result == "won")
        );
    }

    #[test]
    fn skip_and_first_refusals_are_prompt_bounded_and_forgotten_on_opt_out() {
        use shared::BuildingType::{LumberCamp, Mine};
        use PlacementOutcome::{NeedsResource, Occupied};
        let setup = SkirmishSetup::default();
        let playing = snapshot(40, PlayerStatus::Playing);
        let at = scene(7, &setup, &playing, "tutorial");
        let mut reports = Telemetry::default();
        reports.observe(Some(&at), 0.);
        reports.skip_tutorial();
        let events = reports.observe(Some(&at), 0.);
        assert!(matches!(events.as_slice(), [Event::MatchProgress {
            number: 1, interactions: Some(sample), ..
        }] if sample.skipped_tutorial));
        reports.skip_tutorial();
        assert!(reports.observe(Some(&at), 0.).is_empty());
        for building in [LumberCamp, Mine] {
            reports.placement(building, NeedsResource);
            assert_eq!(kinds(&reports.observe(Some(&at), 0.)), ["match_progress"]);
            for _ in 0..300 {
                reports.placement(building, Occupied);
                assert!(reports.observe(Some(&at), 0.).is_empty());
            }
        }
        assert_eq!(reports.test_interactions().mine[&Occupied], 255);
        reports.push_error("graphics", "The graphics failed");
        assert!(matches!(
            reports.take_queued()[..],
            [Event::ClientError {
                site: None,
                number: Some(1),
                ..
            }]
        ));
        reports.leave(MatchExit::Menu);
        reports.hush();
        reports.skip_tutorial();
        reports.placement(Mine, Occupied);
        reports.leave(MatchExit::Desktop);
        assert!(reports.open.is_none() && reports.active_number().is_none());
        reports.quiet = false;
        assert_eq!(kinds(&reports.observe(Some(&at), 0.)), ["match_start"]);
        assert_eq!(reports.test_interactions(), &Interactions::default());
    }

    #[test]
    fn conquest_is_a_mode_even_though_its_battles_are_loaded() {
        let mut session = SimSession::default();
        session.loaded = true;
        assert_eq!(match_mode(&session, true, false), "campaign");
        assert_eq!(match_mode(&session, false, false), "loaded");
        assert_eq!(match_mode(&session, false, true), "tutorial");
    }

    #[test]
    fn samples_are_local_cumulative_and_cleared_between_matches() {
        use protocol::telemetry::observed::*;
        use shared::{BuildingType, EntityType, UnitType};
        let setup = SkirmishSetup {
            victory: VictoryCondition::Classic,
            ..default()
        };
        let mut world = snapshot(40, PlayerStatus::Playing);
        let me = PlayerId::PLAYER_1;
        let player = world.players.iter_mut().find(|p| p.id == me).unwrap();
        player.rares.push(shared::Rare::Horses);
        player.ruler = Some(shared::Ruler {
            empire: shared::EmpireId::new("romans"),
            leader: shared::LeaderId::new("julius_caesar"),
        });
        player.researched_techs.push("global_prosperity".into());
        let mut info = crate::session::MatchInfo::new(7, &setup, default());
        info.observe(&world);
        let mut unit = world.entities[0].clone();
        unit.owner = Some(me);
        unit.entity_type = EntityType::Unit(UnitType::Infantry);
        world.entities.push(unit.clone());
        unit.owner = Some(PlayerId(2));
        unit.entity_type = EntityType::Building(BuildingType::MissileSilo);
        world.entities.push(unit);
        let mut telemetry = Telemetry::default();
        let first = Scene {
            looks: Some(&info),
            ..scene(7, &setup, &world, "skirmish")
        };
        assert_eq!(first.features(), MERCHANT | SIGNATURE | PROSPERITY);
        telemetry.observe(Some(&first), 0.02);
        let p = world.players.iter_mut().find(|p| p.id == me).unwrap();
        p.rares.clear();
        p.researched_techs.push("infantry_4".into());
        world.tick += 20;
        info.observe(&world);
        let later = Scene {
            looks: Some(&info),
            ..scene(7, &setup, &world, "skirmish")
        };
        assert_eq!(later.features(), MODERN_SIGNATURE | PROSPERITY);
        telemetry.observe(Some(&later), 0.02);
        // The last frame can be in the same second as the previous sample.
        let p = world.players.iter_mut().find(|p| p.id == me).unwrap();
        p.status = PlayerStatus::Won;
        p.classic.wonders = shared::HoldClock::Running(world.tick);
        world.entities.last_mut().unwrap().owner = Some(me);
        let last = Scene {
            looks: Some(&info),
            ..scene(7, &setup, &world, "skirmish")
        };
        let events = telemetry.observe(Some(&last), 0.02);
        let [Event::MatchEnd {
            classic_win,
            observed: Some(bits),
            ..
        }] = events.as_slice()
        else {
            panic!("{events:?}")
        };
        assert_eq!(classic_win, "wonders");
        assert_eq!(
            *bits,
            MERCHANT | SIGNATURE | MODERN_SIGNATURE | PROSPERITY | SILO
        );
        let fresh = snapshot(0, PlayerStatus::Playing);
        telemetry.observe(Some(&scene(9, &setup, &fresh, "skirmish")), 0.02);
        assert!(matches!(
            telemetry.observe(None, 0.).as_slice(),
            [Event::MatchEnd {
                observed: Some(0),
                ..
            }]
        ));
    }

    #[test]
    fn shelters_ruins_and_missiles_only_count_the_local_player_until_a_shared_draw() {
        use protocol::telemetry::observed::*;
        use shared::{BuildingType, EntityType, UnitType};
        let setup = SkirmishSetup::default();
        let mut world = snapshot(40, PlayerStatus::Playing);
        let me = PlayerId::PLAYER_1;
        let city = world
            .entities
            .iter()
            .find(|e| {
                e.owner == Some(me)
                    && e.entity_type == EntityType::Building(BuildingType::TownCenter)
            })
            .unwrap()
            .id;
        let citizen = world
            .entities
            .iter_mut()
            .find(|e| e.owner == Some(me) && e.entity_type == EntityType::Unit(UnitType::Citizen))
            .unwrap();
        citizen.inside = Some(city);
        world.ruins = vec![shared::Ruin {
            tile: (0, 0),
            pickup: Some(shared::Pickup {
                player: me,
                tick: 2,
                food: 10,
                wood: 20,
                witnesses: 1,
            }),
        }];
        world.missiles.strikes.push(shared::Strike {
            silo: city,
            owner: PlayerId(2),
            target: (0, 0),
            impact: 41,
        });
        world.missiles.fired = shared::launch_limit(world.players.len()) as u8;
        let seen = |w: &WorldSnapshot| scene(7, &setup, w, "multiplayer").features();
        assert_eq!(seen(&world), SHELTER | RUINS);
        world.missiles.strikes[0].owner = me;
        world.tick = 41;
        assert_eq!(seen(&world), SHELTER | RUINS | LAUNCH | NUCLEAR_DRAW);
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

        let mut at = scene(7, &setup, &playing, "skirmish");
        at.quick_battle = true;
        at.match_id = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee".to_owned();
        at.render_scale_x100 = 150;
        let events = telemetry.observe(Some(&at), 0.02);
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
            opening,
            match_id,
            quick_battle,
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
        assert_eq!(opening, opening_label(setup.opening));
        assert_eq!(match_id, "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee");
        assert!(*quick_battle);

        // A minute of frames, 50 a second: the first progress report.
        let mut reported = Vec::new();
        for _ in 0..(61 * 50) {
            reported.extend(telemetry.observe(Some(&at), 0.02));
        }
        let [Event::MatchProgress {
            number: 1,
            played,
            clock: 2,
            age: 2,
            fps,
            render_scale_x100: 150,
            ..
        }] = &reported[..]
        else {
            panic!("{reported:?}");
        };
        assert_eq!(*played, 60);
        assert_eq!(*fps, 50);

        // Won: said once, and nothing after, whatever the player goes on to do.
        let won = snapshot(4000, PlayerStatus::Won);
        let mut ended = scene(7, &setup, &won, "skirmish");
        ended.render_scale_x100 = 150;
        ended.match_id = at.match_id.clone();
        ended.console = true;
        ended.resigned = false;
        let events = telemetry.observe(Some(&ended), 0.02);
        let [Event::MatchEnd {
            number: 1,
            result,
            clock: 200,
            console,
            resigned,
            render_scale_x100,
            match_id,
            ..
        }] = &events[..]
        else {
            panic!("{events:?}");
        };
        assert_eq!(result, "won");
        assert!(*console);
        assert!(!*resigned);
        assert_eq!(*render_scale_x100, 150);
        assert_eq!(match_id, "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee");
        for _ in 0..(400 * 50) {
            assert!(telemetry.observe(Some(&ended), 0.02).is_empty());
        }
        assert!(telemetry.observe(None, 0.02).is_empty());
    }

    #[test]
    fn a_match_left_is_reported_as_left_and_the_next_has_the_next_number() {
        let setup = SkirmishSetup::default();
        let playing = snapshot(40, PlayerStatus::Playing);
        let mut telemetry = Telemetry::default();
        let mut at = scene(7, &setup, &playing, "skirmish");
        at.render_scale_x100 = 100;
        at.resigned = true;
        telemetry.observe(Some(&at), 0.02);
        let events = telemetry.observe(None, 0.02);
        let [Event::MatchEnd {
            number: 1,
            result,
            clock,
            age,
            render_scale_x100,
            resigned,
            ..
        }] = &events[..]
        else {
            panic!("{events:?}");
        };
        assert_eq!(result, "left");
        assert_eq!((*clock, *age, *render_scale_x100), (2, 2, 100));
        assert!(*resigned);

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
    fn a_match_nobody_sees_is_played_but_not_drawn_slowly() {
        let setup = SkirmishSetup::default();
        let playing = snapshot(40, PlayerStatus::Playing);
        let mut telemetry = Telemetry::default();
        let seen = scene(7, &setup, &playing, "multiplayer");
        let hidden = Scene {
            drawn: false,
            ..scene(7, &setup, &playing, "multiplayer")
        };
        // Twelve seconds in sight and nearly half a minute out of it: less
        // than the minute after which the first report begins a new count.
        for _ in 0..12 * 60 {
            telemetry.observe(Some(&seen), 1.0 / 60.0);
            telemetry.observe(Some(&hidden), 1.0 / 25.0);
        }
        let open = telemetry.open.as_mut().expect("the match is open");
        assert!((open.played - (12.0 + 28.8)).abs() < 0.1);
        assert_eq!(open.take_fps(), 60);
    }

    #[test]
    fn the_tutorial_reports_each_step_once() {
        let setup = SkirmishSetup::default();
        let playing = snapshot(40, PlayerStatus::Playing);
        let mut telemetry = Telemetry::default();
        let mut at = |done: usize| {
            let mut scene = scene(7, &setup, &playing, "tutorial");
            scene.tutorial = Some(TutorialProgress {
                done,
                skipped: 0,
                of: 9,
            });
            telemetry.observe(Some(&scene), 0.02)
        };
        let step = |step| Event::TutorialStep {
            number: Some(1),
            step,
            of: 9,
            skipped: 0,
        };
        assert_eq!(kinds(&at(0)), ["launch", "match_start"]);
        assert!(at(0).is_empty());
        assert_eq!(at(1), [step(1)]);
        assert!(at(1).is_empty());
        // Two steps met at once: the furthest is what counts.
        assert_eq!(at(3), [step(3)]);
    }

    #[test]
    fn tutorial_retries_report_steps_under_their_own_match_number() {
        let setup = SkirmishSetup::default();
        let playing = snapshot(40, PlayerStatus::Playing);
        let mut telemetry = Telemetry::default();
        let mut attempt = scene(7, &setup, &playing, "tutorial");
        attempt.tutorial = Some(TutorialProgress {
            done: 1,
            skipped: 0,
            of: 26,
        });
        for expected in [1, 2] {
            let events = telemetry.observe(Some(&attempt), 0.02);
            assert!(matches!(
                events.as_slice(),
                [.., Event::MatchStart { number, .. }, Event::TutorialStep { number: Some(step_number), .. }]
                    if *number == expected && step_number == number
            ));
            telemetry.observe(None, 0.02);
        }
    }

    #[test]
    fn starting_a_later_part_reports_none_of_the_steps_before_it() {
        let setup = SkirmishSetup::default();
        let playing = snapshot(40, PlayerStatus::Playing);
        let mut telemetry = Telemetry::default();
        let mut at = |done: usize| {
            let mut scene = scene(7, &setup, &playing, "tutorial");
            scene.tutorial = Some(TutorialProgress {
                done,
                skipped: 8,
                of: 21,
            });
            telemetry.observe(Some(&scene), 0.02)
        };
        // The eight before the part are behind it, and nobody did them.
        assert_eq!(kinds(&at(8)), ["launch", "match_start"]);
        assert!(at(8).is_empty());
        let step = Event::TutorialStep {
            number: Some(1),
            step: 9,
            of: 21,
            skipped: 8,
        };
        assert_eq!(at(9), [step]);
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
        let action = Event::Campaign {
            action: protocol::telemetry::CampaignAction::EndTurn,
            turn: 3,
            campaign_discovery: true,
        };
        telemetry.queue_event(action.clone());
        telemetry.hush();
        telemetry.queue_event(action);
        assert!(telemetry.take_queued().is_empty());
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
        let hash = Account::load_or_make().key_hash_hex();
        for event in events {
            let report = Report {
                install: install.clone(),
                session: telemetry.session.clone(),
                version: env!("CARGO_PKG_VERSION").to_owned(),
                platform: platform().to_owned(),
                device_hash: Some(hash.clone()),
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

    #[test]
    fn lobby_and_error_events_are_queued_and_errors_are_capped() {
        let mut telemetry = Telemetry::default();
        telemetry.queue_event(Event::Lobby {
            action: "open_screen".to_owned(),
            public_lobbies: 3,
            detail: String::new(),
        });
        telemetry.push_lobby("join", 3, "code");
        telemetry.push_error("ws_error", "The connection to the server was lost.");
        telemetry.push_error("ws_error", "The connection to the server was lost.");
        for i in 0..20 {
            telemetry.push_error("wasm", &format!("error {i}"));
        }
        let queued = telemetry.take_queued();
        assert_eq!(queued[0].kind(), "lobby");
        assert_eq!(queued[1].kind(), "lobby");
        let errors = queued
            .iter()
            .filter(|event| event.kind() == "client_error")
            .count();
        assert_eq!(errors, MOST_ERRORS as usize);
        assert!(queued.len() <= 2 + usize::from(MOST_ERRORS));
    }
}
