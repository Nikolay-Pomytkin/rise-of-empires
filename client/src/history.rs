//! The player's matches in their history on the game's server
//! (`docs/accounts-plan.md`). Presentation only: nothing here reaches the
//! sim.
//!
//! The server records a multiplayer match itself; here one is known only by
//! the id the server sent with it (`MatchStarted`), for the end-of-match
//! screen's Results. A single-player match the game reports itself: it is
//! watched as it is played, its figures and timeline reckoned by the
//! functions the server uses (`shared::figures`), and handed in when it is
//! won or lost and when it is left. Never the tutorial, never while "Match
//! history" is off (`Settings::match_history`), and never a match that
//! stopped undecided in its first [`KEEP_AFTER_SECONDS`]. Its id is kept in
//! its saves ([`SavedRecord`]), so a saved match carried on updates its own
//! entry instead of making a second.
//!
//! A report that can't be sent is kept, up to [`MOST_UNSENT`], and sent the
//! next time the game starts. So is the match being played when the game
//! is closed: a copy of its report is kept every [`KEEP_EVERY_SECONDS`] of
//! match time.

use std::collections::BTreeMap;

use bevy::ecs::message::MessageReader;
use bevy::prelude::*;
use protocol::history::{
    difficulty_label, map_label, opening_label, victory_label, MatchId, Outcome, PlayerResult,
    SingleReport, SINGLE_PATH,
};
use serde::{Deserialize, Serialize};
use shared::figures::{figures, Timeline, TimelineBuilder};
use shared::{AgeId, PlayerId, PlayerStatus, SkirmishSetup, WorldSnapshot};

use crate::account::Account;
use crate::game_state::{GameSetupData, GameState};
use crate::http::{Method, Pending};
use crate::session::SimSession;
use crate::settings::Settings;

/// A match that stops undecided sooner than this, in seconds of its own
/// clock, is not kept.
pub const KEEP_AFTER_SECONDS: u32 = 120;
/// Reports kept to send later, at most; the oldest go first.
pub const MOST_UNSENT: usize = 20;
/// Seconds of match time between copies of the report of the match being
/// played, kept in case the game is closed.
pub const KEEP_EVERY_SECONDS: u32 = 60;
/// Seconds to wait before trying a report again, at first; it doubles up to
/// [`MOST_WAIT_SECONDS`].
const FIRST_WAIT_SECONDS: f32 = 30.0;
const MOST_WAIT_SECONDS: f32 = 600.0;
/// The name a report gives the player when they have given none.
const NO_NAME: &str = "Player";

/// What a save keeps of its match's record (`save_load::SavedView`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedRecord {
    /// The match's entry in the history; `None` when it is not reported.
    pub id: Option<MatchId>,
    /// The developer console changed something in it.
    pub console: bool,
    /// How it has gone so far.
    pub timeline: Option<Timeline>,
    /// When each player was defeated, in seconds of match time.
    pub defeated_at: Vec<(u8, u32)>,
    /// It was decided, and handed in as it ended: nothing more to report.
    pub done: bool,
}

/// The match on screen, as the history knows it.
#[derive(Resource, Default)]
pub struct MatchRecord {
    live: Option<Live>,
    /// The match's entry in the player's history: the single-player match
    /// being reported, or the multiplayer match the server records to this
    /// account. For the end-of-match screen's Results.
    pub entry: Option<MatchId>,
}

/// A single-player match being watched, to report.
struct Live {
    id: MatchId,
    builder: TimelineBuilder,
    console: bool,
    /// [`crate::ui::DevConsole::changes`] when the match began here.
    console_seen: u32,
    defeated_at: BTreeMap<u8, u32>,
    /// The last tick taken in.
    seen: Option<u64>,
    /// The human's outcome when last handed in, and whether decided.
    handed_in: Option<(Outcome, bool)>,
    /// Decided and handed in: nothing more to report.
    done: bool,
    /// The second of match time the kept copy was last made at.
    kept_at: u32,
}

impl MatchRecord {
    /// A new match: a single-player one is watched (or one carried on from
    /// `saved`), if it is one to report; a multiplayer one waits for its id
    /// from the server ([`Self::multiplayer`]).
    pub fn begin(
        &mut self,
        session: &SimSession,
        saved: Option<&SavedRecord>,
        reported: bool,
        console_changes: u32,
    ) {
        self.live = None;
        self.entry = None;
        if session.remote || !reported {
            return;
        }
        let saved = saved.cloned().unwrap_or_default();
        let id = saved
            .id
            .unwrap_or_else(|| MatchId::from_random(random_u128()));
        let builder = match saved.timeline {
            Some(timeline) => TimelineBuilder::resume(session.tick_rate, timeline),
            None => TimelineBuilder::new(session.tick_rate),
        };
        self.entry = Some(id);
        self.live = Some(Live {
            id,
            builder,
            console: saved.console,
            console_seen: console_changes,
            defeated_at: saved.defeated_at.into_iter().collect(),
            seen: None,
            handed_in: None,
            done: saved.done,
            kept_at: 0,
        });
    }

    /// A multiplayer match the server records: to this account only if
    /// this copy sent it its key.
    pub fn multiplayer(&mut self, id: MatchId, keyed: bool) {
        self.live = None;
        self.entry = keyed.then_some(id);
    }

    /// Whether the developer console changed something in this match.
    pub fn console_used(&self) -> bool {
        self.live.as_ref().is_some_and(|live| live.console)
    }

    /// What a save of the match keeps.
    pub fn saved(&self) -> SavedRecord {
        let Some(live) = &self.live else {
            return SavedRecord::default();
        };
        SavedRecord {
            id: Some(live.id),
            console: live.console,
            timeline: Some(live.builder.timeline().clone()),
            defeated_at: live.defeated_at.iter().map(|(p, at)| (*p, *at)).collect(),
            done: live.done,
        }
    }
}

/// 128 random bits.
fn random_u128() -> u128 {
    let random = crate::game_state::random_u64;
    (u128::from(random()) << 64) | u128::from(random())
}

/// An age's place among the ages, from 1.
fn age_order(session: &SimSession) -> impl Fn(&AgeId) -> u8 + '_ {
    move |age: &AgeId| {
        session
            .info
            .as_ref()
            .and_then(|info| info.tech_tree().get_age(&age.0))
            .map_or(0, |age| age.order.min(u32::from(u8::MAX)) as u8)
    }
}

/// How the match has gone for `player`, as a report says it.
pub fn outcome_of(status: PlayerStatus) -> Outcome {
    match status {
        PlayerStatus::Won => Outcome::Won,
        PlayerStatus::Draw => Outcome::Draw,
        PlayerStatus::Defeated => Outcome::Defeated,
        PlayerStatus::Playing => Outcome::Unfinished,
    }
}

/// A win or the last missile has decided the match.
pub fn decided(snapshot: &WorldSnapshot) -> bool {
    snapshot.drawn()
        || snapshot
            .players
            .iter()
            .filter(|player| player.status == PlayerStatus::Won)
            .count()
            == 1
}

/// What a single-player match is reported as, as of `snapshot`.
#[allow(clippy::too_many_arguments)]
pub fn report_of(
    id: MatchId,
    setup: &SkirmishSetup,
    snapshot: &WorldSnapshot,
    you: PlayerId,
    name: &str,
    tick_rate: u32,
    colour: impl Fn(PlayerId) -> u8,
    age_order: impl Fn(&AgeId) -> u8,
    console: bool,
    defeated_at: &BTreeMap<u8, u32>,
    timeline: Option<Timeline>,
    ended_at: i64,
) -> SingleReport {
    let name: String = match name.trim() {
        "" => NO_NAME.to_owned(),
        name => name.chars().take(protocol::MAX_NAME_CHARS).collect(),
    };
    let players = snapshot
        .players
        .iter()
        .map(|player| {
            let human = player.id == you;
            let outcome = outcome_of(player.status);
            let ruler = player.ruler.as_ref();
            PlayerResult {
                player: player.id.0,
                name: if human { name.clone() } else { String::new() },
                human,
                you: human,
                empire: ruler
                    .map(|ruler| ruler.empire.0.clone())
                    .unwrap_or_default(),
                leader: ruler
                    .map(|ruler| ruler.leader.0.clone())
                    .unwrap_or_default(),
                colour: colour(player.id).min(protocol::COLOURS - 1),
                outcome,
                resigned: player.resigned && outcome == Outcome::Defeated,
                left_at: None,
                defeated_at: (outcome == Outcome::Defeated)
                    .then(|| defeated_at.get(&player.id.0).copied())
                    .flatten(),
                figures: figures(snapshot, player.id, &age_order),
            }
        })
        .collect();
    SingleReport {
        id,
        game_version: protocol::GAME_VERSION.to_owned(),
        seconds: seconds_of(snapshot.tick, tick_rate),
        map: map_label(setup.map).to_owned(),
        victory: victory_label(setup.victory).to_owned(),
        difficulty: difficulty_label(setup.difficulty).to_owned(),
        opening: opening_label(setup.opening).to_owned(),
        requirements: setup.requirements,
        goals: setup.goals,
        decided: decided(snapshot),
        console,
        players,
        timeline,
        ended_at: Some(ended_at),
    }
}

fn seconds_of(tick: u64, tick_rate: u32) -> u32 {
    (tick / u64::from(tick_rate.max(1))).min(u64::from(u32::MAX)) as u32
}

/// Whether a report is one to keep: decided, or played long enough.
pub fn worth_keeping(report: &SingleReport) -> bool {
    report.decided || report.seconds >= KEEP_AFTER_SECONDS
}

/// Reports to send: kept across runs, until the server has them.
#[derive(Resource, Default)]
pub struct Unsent {
    reports: Vec<SingleReport>,
    /// The match being played here: its copy waits until it is handed in
    /// or the game is closed.
    live: Option<MatchId>,
    sending: Option<(MatchId, u32, Pending)>,
    /// Bumped with every change to a report, so an answer about an older
    /// one doesn't take a newer one away.
    versions: BTreeMap<MatchId, u32>,
    /// Seconds until sending is tried again, after a failure.
    wait: f32,
    backoff: f32,
}

impl Unsent {
    fn load() -> Self {
        Self {
            reports: store::read(),
            ..Self::default()
        }
    }

    /// Keep `report`, in place of any older one of its match.
    fn put(&mut self, report: SingleReport, live: bool) {
        let id = report.id;
        self.reports.retain(|kept| kept.id != id);
        self.reports.push(report);
        let extra = self.reports.len().saturating_sub(MOST_UNSENT);
        self.reports.drain(..extra);
        *self.versions.entry(id).or_insert(0) += 1;
        self.live = if live {
            Some(id)
        } else {
            self.live.filter(|live| *live != id)
        };
        store::write(&self.reports);
    }

    /// Drop a match's report: it was not one to keep after all.
    fn drop_match(&mut self, id: MatchId) {
        self.reports.retain(|kept| kept.id != id);
        *self.versions.entry(id).or_insert(0) += 1;
        if self.live == Some(id) {
            self.live = None;
        }
        store::write(&self.reports);
    }

    /// Forget every report: "Match history" was switched off.
    fn clear(&mut self) {
        if !self.reports.is_empty() {
            self.reports.clear();
            store::write(&self.reports);
        }
        self.live = None;
        self.sending = None;
    }

    #[cfg(test)]
    fn ids(&self) -> Vec<MatchId> {
        self.reports.iter().map(|report| report.id).collect()
    }
}

/// Where unsent reports are kept: beside the account's key on desktop, in
/// the browser's storage on the web.
pub(crate) mod store {
    use protocol::history::SingleReport;

    /// The reports in a kept text. One this version can't read, as another
    /// may have written it, doesn't take the others with it.
    pub fn parse(text: &str) -> Vec<SingleReport> {
        let kept: Vec<serde_json::Value> = serde_json::from_str(text).unwrap_or_default();
        kept.into_iter()
            .filter_map(|report| serde_json::from_value(report).ok())
            .collect()
    }

    #[cfg(target_arch = "wasm32")]
    const STORAGE: &str = "rise-rts.unsent-history";

    #[cfg(test)]
    pub fn read() -> Vec<SingleReport> {
        Vec::new()
    }

    #[cfg(test)]
    pub fn write(_reports: &[SingleReport]) {}

    #[cfg(all(not(target_arch = "wasm32"), not(test)))]
    fn path() -> Option<std::path::PathBuf> {
        let account = crate::account::store_path()?;
        let stem = account.file_stem()?.to_string_lossy().into_owned();
        Some(account.with_file_name(format!("{stem}.unsent.json")))
    }

    #[cfg(all(not(target_arch = "wasm32"), not(test)))]
    pub fn read() -> Vec<SingleReport> {
        path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .map(|text| parse(&text))
            .unwrap_or_default()
    }

    #[cfg(all(not(target_arch = "wasm32"), not(test)))]
    pub fn write(reports: &[SingleReport]) {
        let Some(path) = path() else {
            return;
        };
        if reports.is_empty() {
            let _ = std::fs::remove_file(path);
            return;
        }
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string(reports) {
            if let Err(err) = std::fs::write(&path, text) {
                bevy::log::warn!("Could not keep the match history's unsent reports: {err}");
            }
        }
    }

    #[cfg(all(target_arch = "wasm32", not(test)))]
    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }

    #[cfg(all(target_arch = "wasm32", not(test)))]
    pub fn read() -> Vec<SingleReport> {
        storage()
            .and_then(|storage| storage.get_item(STORAGE).ok().flatten())
            .map(|text| parse(&text))
            .unwrap_or_default()
    }

    /// The browser gives a page only a few megabytes, which saves share:
    /// if the reports don't fit, their graphs go, then the oldest.
    #[cfg(all(target_arch = "wasm32", not(test)))]
    pub fn write(reports: &[SingleReport]) {
        let Some(storage) = storage() else {
            return;
        };
        if reports.is_empty() {
            let _ = storage.remove_item(STORAGE);
            return;
        }
        let fits = |reports: &[SingleReport]| {
            serde_json::to_string(reports)
                .ok()
                .is_some_and(|text| storage.set_item(STORAGE, &text).is_ok())
        };
        if fits(reports) {
            return;
        }
        let mut bare: Vec<SingleReport> = reports.to_vec();
        for report in &mut bare {
            report.timeline = None;
        }
        while !bare.is_empty() && !fits(&bare) {
            bare.remove(0);
        }
    }
}

pub struct HistoryPlugin;

impl Plugin for HistoryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MatchRecord>()
            .insert_resource(Unsent::load())
            .add_systems(
                Update,
                watch_match
                    .after(crate::session::drive_sim)
                    .run_if(in_state(GameState::InGame).or_else(in_state(GameState::Paused))),
            )
            .add_systems(Update, send_reports)
            // Every way out of a single-player match goes through the main
            // menu, a saved match loaded over it too.
            // Before the match is torn down: the report is read from it.
            .add_systems(
                OnEnter(GameState::MainMenu),
                end_match.before(crate::presentation::teardown_match),
            )
            .add_systems(Last, keep_on_exit);
    }
}

/// The report of the match being watched, as of now.
fn current_report(live: &Live, session: &SimSession, settings: &Settings) -> Option<SingleReport> {
    let snapshot = session.current.as_ref()?;
    let info = session.info.as_ref()?;
    Some(report_of(
        live.id,
        info.setup(),
        snapshot,
        session.player,
        &settings.player_name,
        session.tick_rate,
        crate::render::player_color,
        age_order(session),
        live.console,
        &live.defeated_at,
        Some(live.builder.timeline().clone()),
        crate::save_load::now_seconds() as i64,
    ))
}

/// Take in each tick of the match being reported, and hand it in when the
/// player has won or lost.
fn watch_match(
    mut record: ResMut<MatchRecord>,
    mut unsent: ResMut<Unsent>,
    session: NonSend<SimSession>,
    settings: Res<Settings>,
    setup: Res<GameSetupData>,
    console: Res<crate::ui::DevConsole>,
) {
    if record.live.is_none() {
        return;
    }
    if !settings.match_history || setup.tutorial || session.remote {
        record.live = None;
        record.entry = None;
        return;
    }
    let Some(snapshot) = session.current.as_ref() else {
        return;
    };
    let Some(live) = record.live.as_mut() else {
        return;
    };
    if live.seen.is_some_and(|seen| snapshot.tick <= seen) {
        return;
    }
    live.seen = Some(snapshot.tick);
    if console.changes != live.console_seen {
        live.console = true;
    }
    if live.done {
        return;
    }
    live.builder.observe(snapshot, age_order(&session));
    let at = seconds_of(snapshot.tick, session.tick_rate);
    for player in &snapshot.players {
        if player.status == PlayerStatus::Defeated {
            live.defeated_at.entry(player.id.0).or_insert(at);
        }
    }

    let me = snapshot.players.iter().find(|p| p.id == session.player);
    let mine = me.map_or(Outcome::Unfinished, |me| outcome_of(me.status));
    let settled = decided(snapshot);
    // Won or lost: hand it in now (and again once a match lost here is
    // decided between the others).
    let news = mine != Outcome::Unfinished && live.handed_in != Some((mine, settled));
    if news {
        if let Some(report) = current_report(live, &session, &settings) {
            live.handed_in = Some((mine, settled));
            live.done = settled;
            unsent.put(report, false);
        }
        return;
    }
    // Otherwise a copy now and then, against the game being closed.
    if at >= KEEP_AFTER_SECONDS && at >= live.kept_at + KEEP_EVERY_SECONDS {
        if let Some(report) = current_report(live, &session, &settings) {
            live.kept_at = at;
            unsent.put(report, true);
        }
    }
}

/// The match is left: hand in where it stands, if it is one to keep.
fn end_match(
    mut record: ResMut<MatchRecord>,
    mut unsent: ResMut<Unsent>,
    session: NonSend<SimSession>,
    settings: Res<Settings>,
) {
    let Some(live) = record.live.take() else {
        return;
    };
    if live.done || !settings.match_history {
        return;
    }
    match current_report(&live, &session, &settings) {
        Some(report) if worth_keeping(&report) => unsent.put(report, false),
        _ => unsent.drop_match(live.id),
    }
}

/// The game is closing: keep where the match stands, to send next time.
fn keep_on_exit(
    mut exits: MessageReader<AppExit>,
    record: Res<MatchRecord>,
    mut unsent: ResMut<Unsent>,
    session: NonSend<SimSession>,
    settings: Res<Settings>,
) {
    if exits.read().count() == 0 {
        return;
    }
    let Some(live) = record.live.as_ref().filter(|live| !live.done) else {
        return;
    };
    if let Some(report) = current_report(live, &session, &settings) {
        if worth_keeping(&report) && settings.match_history {
            unsent.put(report, false);
        }
    }
}

/// Send the reports waiting, one at a time, to the game's server.
fn send_reports(
    time: Res<Time>,
    mut unsent: ResMut<Unsent>,
    account: Res<Account>,
    settings: Res<Settings>,
) {
    if !settings.match_history {
        unsent.clear();
        return;
    }
    if let Some((id, version, pending)) = unsent.sending.take() {
        let Some(outcome) = pending.take() else {
            unsent.sending = Some((id, version, pending));
            return;
        };
        let current = unsent.versions.get(&id).copied().unwrap_or(0) == version;
        match outcome {
            // Kept; or refused for good (not this player's, or not a report
            // a game makes): either way, done with.
            Ok(answer) if answer.ok() || is_final(answer.status) => {
                if !answer.ok() {
                    warn!(
                        "The server would not keep a match's report: {}",
                        answer.refusal().message
                    );
                }
                if current {
                    unsent.reports.retain(|report| report.id != id);
                    store::write(&unsent.reports);
                }
                unsent.backoff = 0.0;
            }
            _ => {
                unsent.backoff =
                    (unsent.backoff * 2.0).clamp(FIRST_WAIT_SECONDS, MOST_WAIT_SECONDS);
                unsent.wait = unsent.backoff;
            }
        }
        return;
    }
    if unsent.wait > 0.0 {
        unsent.wait -= time.delta_secs();
        return;
    }
    let live = unsent.live;
    let Some(report) = unsent
        .reports
        .iter()
        .find(|report| Some(report.id) != live)
        .cloned()
    else {
        return;
    };
    let Ok(json) = serde_json::to_string(&report) else {
        unsent.drop_match(report.id);
        return;
    };
    let version = unsent.versions.get(&report.id).copied().unwrap_or(0);
    let pending = account.request(Method::Post, SINGLE_PATH, Some(json));
    unsent.sending = Some((report.id, version, pending));
}

/// A refusal that sending again would not change: the report is malformed,
/// or the match is not this player's.
fn is_final(status: u16) -> bool {
    (400..500).contains(&status) && status != 401 && status != 408 && status != 429
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{EmpireId, LeaderId, PlayerSnapshot, ResourceBundle, Ruler};

    fn player(id: u8, status: PlayerStatus) -> PlayerSnapshot {
        PlayerSnapshot {
            id: PlayerId(id),
            resources: ResourceBundle::ZERO,
            population: 10 * u32::from(id),
            population_cap: 50,
            current_age: AgeId::new("ancient_age"),
            researched_techs: Vec::new(),
            storage: ResourceBundle::ZERO,
            income: ResourceBundle::ZERO,
            ordered: Vec::new(),
            status,
            capital: None,
            land_share: 0,
            settled_share: 0,
            wins_at: None,
            classic: Default::default(),
            trade_roads: Vec::new(),
            ruler: Some(Ruler {
                empire: EmpireId::new(if id == 1 { "britons" } else { "franks" }),
                leader: LeaderId::new(if id == 1 { "elizabeth" } else { "charlemagne" }),
            }),
            rares: Vec::new(),
            looted: ResourceBundle::ZERO,
            goals: Vec::new(),
            resigned: false,
        }
    }

    fn world(tick: u64, statuses: &[PlayerStatus]) -> WorldSnapshot {
        let mut world = WorldSnapshot::new(tick);
        world.players = statuses
            .iter()
            .enumerate()
            .map(|(index, status)| player(index as u8 + 1, *status))
            .collect();
        world
    }

    fn report(snapshot: &WorldSnapshot, name: &str) -> SingleReport {
        let defeated = BTreeMap::from([(2, 300)]);
        report_of(
            MatchId(7),
            &SkirmishSetup::default(),
            snapshot,
            PlayerId(1),
            name,
            20,
            |player| player.0 - 1,
            |_| 1,
            false,
            &defeated,
            None,
            1_765_000_000,
        )
    }

    #[test]
    fn a_missile_draw_preserves_the_spectators_result() {
        use PlayerStatus::{Defeated, Draw};
        let mut end = world(20 * 600, &[Defeated, Defeated, Draw, Draw]);
        end.players[0].resigned = true;
        let report = report(&end, "Ada");
        assert!(report.decided);
        assert_eq!(report.validate(), Ok(()));
        assert!(report.players[0].resigned);
        assert_eq!(report.players[0].outcome, Outcome::Defeated);
        assert_eq!(report.players[1].defeated_at, Some(300));
        assert_eq!(report.players[2].outcome, Outcome::Draw);
    }

    #[test]
    fn a_won_match_is_a_report_the_server_takes() {
        let won = world(20 * 600, &[PlayerStatus::Won, PlayerStatus::Defeated]);
        let report = report(&won, "  Ada  ");
        assert_eq!(report.validate(), Ok(()));
        assert!(report.decided);
        assert_eq!(report.seconds, 600);
        assert_eq!(
            report.opening,
            opening_label(SkirmishSetup::default().opening)
        );
        let (me, rival) = (&report.players[0], &report.players[1]);
        assert!(me.you && me.human);
        assert_eq!(me.name, "Ada");
        assert_eq!(
            (me.empire.as_str(), me.leader.as_str()),
            ("britons", "elizabeth")
        );
        assert_eq!(me.outcome, Outcome::Won);
        assert_eq!(me.figures.population, 10);
        assert_eq!(rival.name, "", "a computer has no name of its own");
        assert_eq!(
            (rival.outcome, rival.defeated_at),
            (Outcome::Defeated, Some(300))
        );
        assert_eq!(rival.colour, 1);
        assert!(worth_keeping(&report));
    }

    #[test]
    fn a_match_left_early_and_undecided_is_not_kept() {
        let early = world(20 * 90, &[PlayerStatus::Playing, PlayerStatus::Playing]);
        let report = report(&early, "");
        assert_eq!(report.validate(), Ok(()));
        assert!(!report.decided);
        assert_eq!(report.players[0].outcome, Outcome::Unfinished);
        assert_eq!(
            report.players[0].name, NO_NAME,
            "never blank: that reads as a deleted player"
        );
        assert!(!worth_keeping(&report));
        let later = world(20 * KEEP_AFTER_SECONDS as u64, &[PlayerStatus::Playing; 2]);
        assert!(worth_keeping(&super::tests::report(&later, "")));
    }

    #[test]
    fn a_resignation_is_a_defeat_that_says_so() {
        let mut lost = world(20 * 400, &[PlayerStatus::Defeated, PlayerStatus::Won]);
        lost.players[0].resigned = true;
        let report = report(&lost, "Ada");
        assert_eq!(report.validate(), Ok(()));
        assert!(report.players[0].resigned);
        assert_eq!(report.players[0].outcome, Outcome::Defeated);
        assert_eq!(
            report.players[0].defeated_at, None,
            "not seen defeated here"
        );
    }

    #[test]
    fn unsent_reports_keep_the_newest_of_each_match_and_twenty_in_all() {
        let mut unsent = Unsent::default();
        let base = report(
            &world(20 * 600, &[PlayerStatus::Won, PlayerStatus::Defeated]),
            "Ada",
        );
        for id in 0..25u128 {
            unsent.put(
                SingleReport {
                    id: MatchId(id),
                    ..base.clone()
                },
                false,
            );
        }
        assert_eq!(unsent.ids().len(), MOST_UNSENT);
        assert_eq!(unsent.ids()[0], MatchId(5), "the oldest went");
        let newer = SingleReport {
            id: MatchId(10),
            seconds: 900,
            ..base.clone()
        };
        unsent.put(newer, true);
        assert_eq!(unsent.ids().len(), MOST_UNSENT);
        assert_eq!(unsent.ids().last(), Some(&MatchId(10)));
        assert_eq!(unsent.live, Some(MatchId(10)));
        unsent.put(
            SingleReport {
                id: MatchId(10),
                ..base
            },
            false,
        );
        assert_eq!(unsent.live, None, "handed in, so it may go");
        unsent.drop_match(MatchId(10));
        assert!(!unsent.ids().contains(&MatchId(10)));
        unsent.clear();
        assert!(unsent.ids().is_empty());
    }

    #[test]
    fn only_a_refusal_that_would_come_again_ends_a_report() {
        assert!(is_final(400));
        assert!(is_final(409));
        assert!(!is_final(401));
        assert!(!is_final(429));
        assert!(!is_final(503));
    }
}
