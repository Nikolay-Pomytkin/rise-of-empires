//! News of the war for the local player: a strip of notices at the top of
//! the screen (under attack, a city lost or taken, a rival knocked out, a
//! wonder begun, finished, or lost in the race for it), a
//! countdown over every city still settling in after capture, and the end
//! of the match. An "under attack" notice also says where, and so does word
//! of an air raid ([`raids`]): the minimap draws a red ring at each place
//! while the notice is up ([`BattleNews::alarm`]).
//!
//! Everything here is read from snapshots; nothing is sent to the sim.

mod borders;
mod finale;
mod missiles;
mod raids;

pub(crate) use missiles::launch_pad;

use std::collections::{BTreeMap, BTreeSet};

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiTextureHandle};
use shared::{
    BuildingType, EntityId, EntityType, PlayerId, PlayerStatus, VictoryCondition, WONDERS_TO_WIN,
};

use super::land_race;
use super::theme::{self, palette};
use crate::camera::MainCamera;
use crate::fog::FogOfWar;
use crate::game_state::GameState;
use crate::input::{BuildingPlacementState, SelectionState};
use crate::iso::grid_to_screen;
use crate::presentation::VisualMap;
use crate::session::SimSession;
use crate::settings::Settings;
use crate::sound::{Cue, Told};

/// How long a notice stays up, in seconds.
const NOTICE_SECONDS: f32 = 8.0;
/// The strip of notices, in logical pixels.
const NEWS_WIDTH: f32 = 640.0;
/// A notice's text size.
const NEWS_TEXT: f32 = 14.0;
/// The least time between two "under attack" notices, in seconds.
const ALARM_EVERY: f32 = 20.0;
/// Notices shown at once; older ones make way.
const MOST_NOTICES: usize = 4;
/// Fights nearer than this to one another, in tiles, are one place on the
/// minimap. An alarm's ring is a little narrower than this there, so a ring
/// goes round its fights and two rings seldom sit on top of each other.
const SITE_APART: f32 = 64.0;

/// One notice, with the seconds it has left.
struct Notice {
    text: String,
    colour: egui::Color32,
    left: f32,
}

/// A wonder as the news last saw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WonderSeen {
    kind: BuildingType,
    owner: Option<PlayerId>,
    finished: bool,
}

/// What happened to the wonders between two looks: notices for `me`, each
/// with whether it is good news, bad news, or neither. Empires are named by
/// `name`.
fn wonder_news(
    before: &BTreeMap<EntityId, WonderSeen>,
    now: &BTreeMap<EntityId, WonderSeen>,
    me: PlayerId,
    name: impl Fn(PlayerId) -> String,
) -> Vec<(String, Tone)> {
    let mut news = Vec::new();
    let who = |owner: Option<PlayerId>| match owner {
        Some(owner) if owner == me => "You".to_owned(),
        Some(owner) => capitalised(&name(owner)),
        None => "Someone".to_owned(),
    };
    for (id, wonder) in now {
        let what = wonder.kind.noun();
        match before.get(id) {
            None if !wonder.finished => {
                let verb = if wonder.owner == Some(me) {
                    "have"
                } else {
                    "has"
                };
                news.push((
                    format!("{} {verb} begun {what}.", who(wonder.owner)),
                    Tone::Plain,
                ));
            }
            // Finished since: whoever was building it did it, even if its
            // city fell at the same moment.
            Some(seen) if !seen.finished && wonder.finished => {
                let builder = seen.owner;
                let verb = if builder == Some(me) { "have" } else { "has" };
                let tone = if builder == Some(me) {
                    Tone::Good
                } else {
                    Tone::Plain
                };
                news.push((format!("{} {verb} finished {what}!", who(builder)), tone));
            }
            _ => {}
        }
    }
    // The player's foundations gone because someone else finished first.
    for (id, seen) in before {
        if seen.finished || seen.owner != Some(me) || now.contains_key(id) {
            continue;
        }
        let winner = now
            .values()
            .find(|w| w.kind == seen.kind && w.finished)
            .map(|w| w.owner);
        if let Some(winner) = winner {
            news.push((
                format!(
                    "{} finished {} first: your foundation is lost.",
                    who(winner),
                    seen.kind.noun()
                ),
                Tone::Bad,
            ));
        }
    }
    news
}

/// What [`wonder_news`] sounds like: the player's own wonder finished, a
/// rival's, or a foundation laid. Everyone is told of all three, so nothing
/// is given away.
fn wonders_heard(
    before: &BTreeMap<EntityId, WonderSeen>,
    now: &BTreeMap<EntityId, WonderSeen>,
    me: PlayerId,
) -> Option<Cue> {
    let mut heard = None;
    for (id, wonder) in now {
        heard = match before.get(id) {
            Some(was) if !was.finished && wonder.finished => {
                return Some(if was.owner == Some(me) {
                    Cue::Wonder
                } else {
                    Cue::WonderRival
                });
            }
            None if !wonder.finished => Some(Cue::WonderBegun),
            _ => heard,
        };
    }
    heard
}

/// A foundation can be taken back and laid again, for nothing. The world is
/// told the first time an empire begins a wonder (`begun`) and not again, or
/// one player could keep everyone else's notices full: a foundation of one
/// begun before counts as seen `before`.
fn known_as_begun(
    begun: &mut BTreeSet<(BuildingType, Option<PlayerId>)>,
    before: &mut BTreeMap<EntityId, WonderSeen>,
    now: &BTreeMap<EntityId, WonderSeen>,
) {
    for (id, wonder) in now.iter().filter(|(_, wonder)| !wonder.finished) {
        if !begun.insert((wonder.kind, wonder.owner)) {
            before.entry(*id).or_insert(*wonder);
        }
    }
}

/// In a match won by wonders: who has come within one wonder of winning
/// between two looks (the wonders each player holds that count), as notices
/// for `me`. Empires are named by `name`.
fn wonder_race_news(
    before: &BTreeMap<PlayerId, u32>,
    now: &BTreeMap<PlayerId, u32>,
    me: PlayerId,
    name: impl Fn(PlayerId) -> String,
) -> Vec<(String, Tone)> {
    let short = WONDERS_TO_WIN.saturating_sub(1);
    let mut news = Vec::new();
    for (player, held) in now {
        let was = before.get(player).copied().unwrap_or(0);
        if *held != short || was >= short {
            continue;
        }
        news.push(if *player == me {
            (
                format!("You hold {held} of {WONDERS_TO_WIN} wonders: one more wins the match!"),
                Tone::Good,
            )
        } else {
            (
                format!(
                    "{} holds {held} of {WONDERS_TO_WIN} wonders: one more and the match is theirs!",
                    capitalised(&name(*player))
                ),
                Tone::Bad,
            )
        });
    }
    news
}

/// Players reaching a new age between two looks (each player's age id):
/// notices for `me`, louder for a new era. Ages and eras are named by
/// `age` (its name, and its era's name if it is the first of one) and
/// empires by `name`.
fn age_news(
    before: &BTreeMap<PlayerId, String>,
    now: &BTreeMap<PlayerId, String>,
    me: PlayerId,
    age: impl Fn(&str) -> Option<(String, Option<String>)>,
    name: impl Fn(PlayerId) -> String,
) -> Vec<(String, Tone)> {
    let mut news = Vec::new();
    for (player, id) in now {
        if before.get(player).is_none_or(|was| was == id) {
            continue;
        }
        let Some((age, era)) = age(id) else {
            continue;
        };
        let text = match (player == &me, era) {
            (true, Some(era)) => format!("You have reached the {age}, and a new era: {era}!"),
            (true, None) => format!("You have reached the {age}."),
            (false, Some(era)) => format!(
                "{} has reached the {age}, and a new era: {era}.",
                capitalised(&name(*player))
            ),
            (false, None) => format!("{} has reached the {age}.", capitalised(&name(*player))),
        };
        news.push((
            text,
            if player == &me {
                Tone::Good
            } else {
                Tone::Plain
            },
        ));
    }
    news
}

/// Goals reached between two looks (each player's goals reached, by id):
/// a notice for each of `me`'s with its reward, and one for each race a
/// rival has won. A goal's name, whether it is a race and what it pays come
/// from `goal`; empires are named by `name`.
fn goal_news(
    before: &BTreeMap<PlayerId, Vec<String>>,
    now: &BTreeMap<PlayerId, Vec<String>>,
    me: PlayerId,
    goal: impl Fn(&str) -> Option<(String, bool, String)>,
    name: impl Fn(PlayerId) -> String,
) -> Vec<(String, Tone)> {
    let mut news = Vec::new();
    for (player, reached) in now {
        let was = before.get(player);
        for id in reached {
            if was.is_some_and(|was| was.contains(id)) {
                continue;
            }
            let Some((goal, race, reward)) = goal(id) else {
                continue;
            };
            if *player == me {
                let first = if race { " first" } else { "" };
                news.push((
                    format!("Goal reached{first}: {goal}! You receive {reward}."),
                    Tone::Good,
                ));
            } else if race {
                news.push((
                    format!(
                        "{} has won the race for {goal}.",
                        capitalised(&name(*player))
                    ),
                    Tone::Plain,
                ));
            }
        }
    }
    news
}

/// Good news, bad news, or neither: the notice's colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tone {
    Good,
    Bad,
    Plain,
}

impl Tone {
    fn colour(self) -> egui::Color32 {
        match self {
            Tone::Good => palette::BONUS,
            Tone::Bad => palette::DANGER,
            Tone::Plain => palette::GOLD_BRIGHT,
        }
    }
}

pub(super) fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// How the match has ended for the local player, for the screen that says
/// so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ending {
    /// They have won.
    Victory,
    Draw,
    /// The player was already out when the last missile landed.
    FinishedDraw,
    /// They are out of the match, which may go on without them.
    Defeat,
    /// A match they were already out of, and went on watching, is over:
    /// `winner` has won it.
    Finished {
        winner: PlayerId,
    },
}

/// The end-of-match screen that is due now, if any: `was` is every player's
/// status in the last snapshot looked at (nobody's, on the first look at a
/// match) and `now` in this one.
///
/// Each comes up once, when it happens. A player put out by the blow that
/// ends the match is shown their defeat, not who won a match they were
/// watching.
fn ending(
    was: &BTreeMap<PlayerId, PlayerStatus>,
    now: &BTreeMap<PlayerId, PlayerStatus>,
    me: PlayerId,
) -> Option<Ending> {
    let won = |statuses: &BTreeMap<PlayerId, PlayerStatus>| {
        statuses
            .iter()
            .find(|(player, status)| **player != me && **status == PlayerStatus::Won)
            .map(|(player, _)| *player)
    };
    let mine = now.get(&me).copied()?;
    let before = was.get(&me).copied();
    match mine {
        PlayerStatus::Playing => None,
        _ if before == Some(mine) => {
            // Already out, and watching: the match has just been won.
            let winner = won(now).filter(|_| mine == PlayerStatus::Defeated && won(was).is_none());
            winner.map(|winner| Ending::Finished { winner })
        }
        PlayerStatus::Won => Some(Ending::Victory),
        PlayerStatus::Draw => Some(Ending::Draw),
        // A match joined or loaded after it was over.
        PlayerStatus::Defeated if was.is_empty() => Some(match won(now) {
            Some(winner) => Ending::Finished { winner },
            None => Ending::Defeat,
        }),
        PlayerStatus::Defeated => Some(Ending::Defeat),
    }
}

/// Where rivals are fighting something of `me`'s, in grid (x, z): one place
/// for each group of the units and buildings being struck at, a group being
/// those within [`SITE_APART`] tiles of its first (in id order), and its
/// place their middle. Empty while nobody is. Aircraft count on neither
/// side: raiders shot at over a rival's land are where they were sent, and a
/// raid has its own warning.
fn attack_sites(snapshot: &shared::WorldSnapshot, me: PlayerId) -> Vec<Vec2> {
    let mine: BTreeMap<EntityId, Vec2> = snapshot
        .entities
        .iter()
        .filter(|e| e.owner == Some(me) && !e.airborne())
        .map(|e| (e.id, Vec2::new(e.position[0], e.position[2])))
        .collect();
    let struck: BTreeSet<EntityId> = snapshot
        .entities
        .iter()
        .filter(|e| e.owner != Some(me) && e.air.is_none())
        .filter_map(|e| e.combat)
        .filter(|fight| fight.in_range && mine.contains_key(&fight.target))
        .map(|fight| fight.target)
        .collect();
    // Each group: where its first is, and the sum and number of its places.
    let mut groups: Vec<(Vec2, Vec2, f32)> = Vec::new();
    for id in struck {
        let at = mine[&id];
        match groups
            .iter_mut()
            .find(|(first, ..)| first.distance(at) <= SITE_APART)
        {
            Some((_, sum, count)) => {
                *sum += at;
                *count += 1.0;
            }
            None => groups.push((at, at, 1.0)),
        }
    }
    groups
        .into_iter()
        .map(|(_, sum, count)| sum / count)
        .collect()
}

/// The attack the last "under attack" notice told of: where it was, and
/// how long the notice has been up.
struct Alarm {
    sites: Vec<Vec2>,
    age: f32,
    /// Whether it is aircraft on their way.
    raid: bool,
}

/// What the player has been told, and what the last snapshot looked like.
#[derive(Resource, Default)]
pub struct BattleNews {
    notices: Vec<Notice>,
    /// The tick last looked at.
    tick: Option<u64>,
    /// Owner of every finished town center, as last seen.
    cities: BTreeMap<EntityId, Option<PlayerId>>,
    /// Every wonder, finished or going up, as last seen.
    wonders: BTreeMap<EntityId, WonderSeen>,
    /// Who was told of as having begun which wonder.
    begun: BTreeSet<(BuildingType, Option<PlayerId>)>,
    /// In a match won by wonders, the wonders each player held that count
    /// towards the win, as last seen.
    wonders_held: BTreeMap<PlayerId, u32>,
    /// In a territory match, every player's countdown, as last seen.
    countdowns: land_race::Countdowns,
    classic: BTreeMap<PlayerId, shared::ClassicClocks>,
    statuses: BTreeMap<PlayerId, PlayerStatus>,
    /// Every player's age, as last seen.
    ages: BTreeMap<PlayerId, String>,
    /// Every player's goals reached, as last seen.
    goals: BTreeMap<PlayerId, Vec<String>>,
    /// Seconds until another "under attack" notice may show.
    alarm_in: f32,
    /// The attack the player is being told of, while its notice is up.
    alarm: Option<Alarm>,
    /// The air raids they have been told of.
    raids: raids::RaidWatch,
    /// Visual time after the final impact has stopped the simulation.
    blast: missiles::Afterglow,
    /// The end of the match for the local player: won, lost, or (after
    /// losing and watching on) won by someone else.
    ending: Option<finale::Report>,
    /// Whether the player has closed the end-of-match screen to watch on.
    /// A new ending brings it up again.
    dismissed: bool,
    /// The screen waits: the tutorial has steps left ([`Self::hold`]).
    held: bool,
    /// How the borders moved, while the player looks back on it from the
    /// end-of-match screen.
    story: Option<borders::Story>,
    /// The match this is the news of.
    seed: Option<u64>,
}

impl BattleNews {
    /// Whether the end-of-match screen is up.
    pub fn ending_shown(&self) -> bool {
        self.ending.is_some() && !self.dismissed && !self.held
    }

    /// While that screen is up: whether the player has won, or lost. Neither,
    /// if it tells of a match they were already out of.
    pub(crate) fn outcome(&self) -> Option<bool> {
        let report = self.ending.as_ref().filter(|_| self.ending_shown())?;
        match report.outcome {
            Ending::Victory => Some(true),
            Ending::Defeat => Some(false),
            Ending::Finished { .. } | Ending::FinishedDraw | Ending::Draw => None,
        }
    }

    /// Keep the end-of-match screen back, or let it come up. The tutorial's
    /// player may win before its last step, and still has things to learn.
    pub fn hold(&mut self, held: bool) {
        self.held = held;
    }

    /// Say `text` on the victory screen instead of how the match was won:
    /// the tutorial's last words.
    pub fn conclude(&mut self, text: &str) {
        if let Some(report) = &mut self.ending {
            if report.outcome == Ending::Victory {
                report.reason = text.to_owned();
            }
        }
    }

    /// News with the end-of-match screen up, for tests elsewhere.
    #[cfg(test)]
    pub(crate) fn at_the_end() -> Self {
        Self {
            ending: Some(finale::Report::new(
                Ending::Defeat,
                &SimSession::default(),
                &crate::session::MatchRoster::default(),
                PlayerId::PLAYER_1,
                None,
            )),
            ..Self::default()
        }
    }

    /// The end-of-match screen over a match still being played, for a review
    /// picture, and at a `moment` (0..1) of it the map opened from there.
    #[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
    pub(crate) fn stage_end(
        &mut self,
        session: &SimSession,
        roster: &crate::session::MatchRoster,
        cities: &crate::cities::CityNames,
        moment: Option<f64>,
    ) {
        let (won, me) = (Ending::Victory, session.player);
        self.ending = Some(finale::Report::new(won, session, roster, me, None));
        self.dismissed = false;
        let story = look_back(session, roster, cities);
        self.story = moment.and_then(|moment| Some(story?.hold_at(moment)));
    }

    /// Where the player is under attack, for as long as the notice saying
    /// so is up: the places in grid (x, z), the seconds they have been
    /// shown (which wait while the game is paused, like the notice), and
    /// how strongly to show them, 1 to 0 over the notice's last second.
    pub fn alarm(&self) -> Option<(&[Vec2], f32, f32)> {
        let alarm = self.alarm.as_ref()?;
        let fade = (NOTICE_SECONDS - alarm.age).clamp(0.0, 1.0);
        Some((&alarm.sites, alarm.age, fade))
    }

    /// Whether that is of aircraft on their way.
    pub(crate) fn raided(&self) -> bool {
        self.alarm.as_ref().is_some_and(|alarm| alarm.raid)
    }

    /// Raise it, for a test.
    #[cfg(test)]
    pub(crate) fn alarm_at(&mut self, sites: Vec<Vec2>, raid: bool) {
        let age = 0.0;
        self.alarm = Some(Alarm { sites, age, raid });
    }

    pub(crate) fn tell(&mut self, text: impl Into<String>, colour: egui::Color32) {
        self.notices.push(Notice {
            text: text.into(),
            colour,
            left: NOTICE_SECONDS,
        });
        let extra = self.notices.len().saturating_sub(MOST_NOTICES);
        self.notices.drain(..extra);
    }
}

/// Forget the last match's news once it is left, for the main menu or for
/// its lobby: how that match ended must not stand over the next one while
/// its first world is on its way.
pub(super) fn forget_between_matches(app: &mut App) {
    for state in [GameState::MainMenu, GameState::Multiplayer] {
        app.add_systems(OnEnter(state), |mut news: ResMut<BattleNews>| {
            *news = BattleNews::default();
        });
    }
}

/// Compare the newest snapshot with the last and post notices.
pub fn watch_the_war(
    time: Res<Time>,
    state: Res<State<GameState>>,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    roster: Res<crate::session::MatchRoster>,
    mut news: ResMut<BattleNews>,
    mut told: MessageWriter<Told>,
) {
    // Notices wait while the game is paused.
    let dt = if *state.get() == GameState::Paused {
        0.0
    } else {
        time.delta_secs()
    };
    news.alarm_in = (news.alarm_in - dt).max(0.0);
    news.raids.tick(dt);
    for notice in &mut news.notices {
        notice.left -= dt;
    }
    news.notices.retain(|notice| notice.left > 0.0);
    if let Some(alarm) = &mut news.alarm {
        alarm.age += dt;
        if alarm.age >= NOTICE_SECONDS {
            news.alarm = None;
        }
    }

    let Some(snapshot) = session.current.as_ref() else {
        return;
    };
    if news.tick == Some(snapshot.tick) && news.seed == Some(session.seed) {
        news.blast.advance(&session, dt);
        return;
    }
    news.blast = default();
    // A new match (or a loaded one) starts the news over.
    if news.seed != Some(session.seed) || news.tick.is_some_and(|tick| tick > snapshot.tick) {
        *news = BattleNews {
            seed: Some(session.seed),
            held: news.held,
            ..BattleNews::default()
        };
    }
    let first = news.tick.is_none();
    news.tick = Some(snapshot.tick);
    let me = selection.active_player;
    let victory = session
        .info
        .as_ref()
        .map_or(VictoryCondition::default(), |info| info.victory());
    let capital = snapshot
        .players
        .iter()
        .find(|p| p.id == me)
        .and_then(|p| p.capital);

    // Cities changing hands.
    let cities: BTreeMap<EntityId, Option<PlayerId>> = snapshot
        .entities
        .iter()
        .filter(|e| {
            e.entity_type == EntityType::Building(BuildingType::TownCenter)
                && e.construction.is_none()
        })
        .map(|e| (e.id, e.owner))
        .collect();
    if !first {
        for (id, owner) in &cities {
            let Some(before) = news.cities.get(id).copied() else {
                continue;
            };
            if before == *owner {
                continue;
            }
            if before == Some(me) {
                let text = if capital == Some(*id)
                    && matches!(
                        victory,
                        VictoryCondition::Capital | VictoryCondition::Classic
                    ) {
                    "Your capital has fallen! Take it back within a minute or lose the match."
                } else {
                    "A city of yours has fallen! It can be taken back for a minute."
                };
                news.tell(text, palette::DANGER);
                told.write(Told(Cue::Fallen));
            } else if *owner == Some(me) {
                news.tell(
                    "You have taken a city. It settles in for a minute.",
                    palette::BONUS,
                );
                told.write(Told(Cue::Taken));
            }
        }
    }
    news.cities = cities;

    // Wonders begun, finished, and lost in the race for them.
    let wonders: BTreeMap<EntityId, WonderSeen> = snapshot
        .entities
        .iter()
        .filter_map(|e| {
            let EntityType::Building(kind) = e.entity_type else {
                return None;
            };
            let def = session.info.as_ref()?.building_def(kind)?;
            def.is_wonder().then_some((
                e.id,
                WonderSeen {
                    kind,
                    owner: e.owner,
                    finished: e.construction.is_none(),
                },
            ))
        })
        .collect();
    let news = &mut *news;
    known_as_begun(&mut news.begun, &mut news.wonders, &wonders);
    if !first {
        for (text, tone) in wonder_news(&news.wonders, &wonders, me, |p| roster.empire_name(p)) {
            news.tell(text, tone.colour());
        }
        told.write_batch(wonders_heard(&news.wonders, &wonders, me).map(Told));
    }
    news.wonders = wonders;

    // A match won by wonders: who is one short of the win, and whose
    // wonders have won it.
    let mut won_by_wonders = None;
    if victory == VictoryCondition::Wonders {
        if let Some(info) = session.info.as_ref() {
            let held: BTreeMap<PlayerId, u32> = snapshot
                .players
                .iter()
                .filter(|p| p.status != PlayerStatus::Defeated)
                .map(|p| (p.id, info.wonders_held(p.id, snapshot)))
                .collect();
            if !first {
                let names = |p| roster.empire_name(p);
                for (text, tone) in wonder_race_news(&news.wonders_held, &held, me, names) {
                    news.tell(text, tone.colour());
                }
            }
            won_by_wonders = snapshot
                .players
                .iter()
                .find(|p| p.status == PlayerStatus::Won)
                .map(|p| p.id)
                .filter(|winner| held.get(winner).is_some_and(|n| *n >= WONDERS_TO_WIN));
            news.wonders_held = held;
        }
    }

    // A match won by land: countdowns started, stopped and run out.
    if victory == VictoryCondition::Territory {
        let countdowns = land_race::countdowns(snapshot);
        let names = |p| roster.empire_name(p);
        for (text, tone) in land_race::news(&news.countdowns, &countdowns, me, names) {
            news.tell(text, tone.colour());
        }
        told.write_batch(land_race::heard(&news.countdowns, &countdowns, me).map(Told));
        news.countdowns = countdowns;
    }

    if victory == VictoryCondition::Classic {
        use shared::HoldClock::{Idle, Paused, Running};
        for player in snapshot
            .players
            .iter()
            .filter(|p| p.status == PlayerStatus::Playing)
        {
            let old = news
                .classic
                .insert(player.id, player.classic)
                .unwrap_or_default();
            if first {
                continue;
            }
            for (name, before, after) in [
                ("land", old.land, player.classic.land),
                ("wonder", old.wonders, player.classic.wonders),
            ] {
                let change = match (before, after) {
                    (Idle, Running(_)) => "started",
                    (Paused(_), Running(_)) => "resumed",
                    (Running(_), Paused(_)) => "paused",
                    _ => continue,
                };
                let who = if player.id == me {
                    "Your".to_owned()
                } else {
                    format!("{}’s", capitalised(&roster.empire_name(player.id)))
                };
                news.tell(
                    format!("{who} {name} countdown has {change}."),
                    palette::GOLD_BRIGHT,
                );
            }
        }
    }

    // Players going up the ages.
    let ages: BTreeMap<PlayerId, String> = snapshot
        .players
        .iter()
        .map(|p| (p.id, p.current_age.0.clone()))
        .collect();
    if !first {
        if let Some(info) = session.info.as_ref() {
            let tree = info.tech_tree();
            let named = |id: &str| {
                let age = tree.get_age(id)?;
                let new_era = tree
                    .age_before(age)
                    .is_some_and(|before| before.era != age.era);
                let era = new_era
                    .then(|| tree.era(age.era).map(|era| era.name.clone()))
                    .flatten();
                Some((age.name.clone(), era))
            };
            for (text, tone) in age_news(&news.ages, &ages, me, named, |p| roster.empire_name(p)) {
                news.tell(text, tone.colour());
                // The player's own age has a chime already.
                if tone == Tone::Plain {
                    told.write(Told(Cue::News));
                }
            }
        }
    }
    news.ages = ages;

    // Goals reached: the player's own, and races won by rivals.
    let goals: BTreeMap<PlayerId, Vec<String>> = snapshot
        .players
        .iter()
        .map(|p| (p.id, p.goals.clone()))
        .collect();
    if !first {
        if let Some(info) = session.info.as_ref() {
            let goal = |id: &str| {
                let def = info.goal(id)?;
                Some((def.name.clone(), def.race, def.reward.describe()))
            };
            for (text, tone) in goal_news(&news.goals, &goals, me, goal, |p| roster.empire_name(p))
            {
                news.tell(text, tone.colour());
                told.write(Told(match tone {
                    Tone::Good => Cue::Goal,
                    _ => Cue::News,
                }));
            }
        }
    }
    news.goals = goals;

    // Players knocked out, and the end of the match.
    let statuses: BTreeMap<PlayerId, PlayerStatus> =
        snapshot.players.iter().map(|p| (p.id, p.status)).collect();
    if !first {
        for (player, status) in &statuses {
            let fell = *status == PlayerStatus::Defeated
                && news.statuses.get(player) != Some(status)
                && *player != me;
            if fell {
                let name = capitalised(&roster.empire_name(*player));
                news.tell(format!("{name} has been defeated."), palette::GOLD_BRIGHT);
                told.write(Told(Cue::News));
            }
        }
    }
    // A spectator's own status stays Defeated. The terminal snapshot
    // arrives once, even if the last contenders resigned in flight.
    let screen = if snapshot.drawn()
        && statuses.get(&me) == Some(&PlayerStatus::Defeated)
        && news.statuses.get(&me) != Some(&PlayerStatus::Playing)
    {
        Some(Ending::FinishedDraw)
    } else {
        ending(&news.statuses, &statuses, me)
    };
    if let Some(ending) = screen {
        news.ending = Some(finale::Report::new(
            ending,
            &session,
            &roster,
            me,
            won_by_wonders,
        ));
        news.dismissed = false;
    }
    news.statuses = statuses;

    // Under attack: a rival is fighting something of the player's. The
    // minimap shows where.
    if news.alarm_in <= 0.0 {
        let sites = attack_sites(snapshot, me);
        if !sites.is_empty() {
            news.tell("You are under attack!", palette::DANGER);
            news.alarm_in = ALARM_EVERY;
            news.alarm = Some(Alarm {
                sites,
                age: 0.0,
                raid: false,
            });
        }
    }

    // And aircraft on their way, which is the more pressing.
    let named = |kind| session.info.as_ref()?.name_of(kind, Some(me));
    if let Some((text, sites)) = news.raids.look(snapshot, me, named) {
        news.tell(text, palette::DANGER);
        told.write(Told(Cue::Siren));
        news.alarm = Some(Alarm {
            sites,
            age: 0.0,
            raid: true,
        });
    }
}

/// Keep the strip below the portrait and any current placement instructions.
#[allow(clippy::too_many_arguments)]
pub fn ui_battle_news(
    mut contexts: EguiContexts,
    news: Res<BattleNews>,
    placement: Res<BuildingPlacementState>,
    session: NonSend<SimSession>,
    input: Res<crate::input::InputState>,
    camera: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    settings: Res<Settings>,
    fog: Option<Res<FogOfWar>>,
    art: Option<Res<crate::render::ArtAssets>>,
    images: Res<Assets<Image>>,
) {
    let rocket = missiles::Rocket::load(&mut contexts, &session, art.as_deref(), &images);
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let warning = missiles::notice(&session, input.missile);
    if let Ok(view) = camera.single() {
        missiles::draw(
            ctx,
            &session,
            &input,
            view,
            settings.ui_scale,
            fog.as_deref(),
            rocket,
            news.blast,
        );
    }
    if (news.notices.is_empty() && warning.is_none())
        || (news.ending_shown() && !session.watching())
    {
        return;
    }
    let plaque = placement
        .placing
        .filter(|_| !session.watching())
        .and_then(|_| ctx.memory(|m| m.area_rect(egui::Id::new("placement_indicator"))));
    show_notices(ctx, warning.iter().chain(&news.notices), plaque);
}

fn show_notices<'a>(
    ctx: &egui::Context,
    notices: impl IntoIterator<Item = &'a Notice>,
    plaque: Option<egui::Rect>,
) {
    use egui::{vec2, Align2, FontId, Sense, Stroke, StrokeKind};
    let top = super::top_bar::below_center(ctx);
    let top = plaque.map_or(top, |r| top.max(r.bottom() + 6.));
    let width = (ctx.content_rect().width() - 24.).clamp(56., NEWS_WIDTH);
    theme::map_label("battle_news")
        .anchor(Align2::CENTER_TOP, vec2(0., top))
        .constrain(false)
        .default_width(width)
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 4.;
            ui.vertical_centered(|ui| {
                for notice in notices {
                    let mut p = ui.painter().clone();
                    p.multiply_opacity(notice.left.clamp(0., 1.));
                    let mut job = egui::text::LayoutJob::simple(
                        notice.text.clone(),
                        FontId::proportional(NEWS_TEXT),
                        notice.colour,
                        width - 48.,
                    );
                    job.halign = egui::Align::Center;
                    let text = p.layout_job(job);
                    let size = text.size() + vec2(48., 14.);
                    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                    p.rect(
                        r,
                        7.,
                        palette::HUD,
                        Stroke::new(1., notice.colour.gamma_multiply(0.75)),
                        StrokeKind::Inside,
                    );
                    for at in [
                        r.left_center() + vec2(12., 0.),
                        r.right_center() - vec2(12., 0.),
                    ] {
                        theme::paint_diamond(&p, at, 3.5, notice.colour);
                    }
                    p.galley(
                        r.center() - vec2(0., text.size().y * 0.5),
                        text,
                        notice.colour,
                    );
                }
            });
        });
}

/// "Assimilating · 42 s" over every city the player can see that is still
/// settling in after capture.
pub fn ui_assimilating_labels(
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    fog: Option<Res<FogOfWar>>,
    settings: Res<Settings>,
    visuals: Res<VisualMap>,
    camera: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
) {
    let Some(snapshot) = session.current.as_ref() else {
        return;
    };
    let Ok((camera, camera_transform)) = camera.single() else {
        return;
    };
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let me = selection.active_player;
    let rate = session.tick_rate.max(1);
    for entity in &snapshot.entities {
        // Every building in a captured city assimilates; the city's town
        // center speaks for them.
        let Some(left) = entity.assimilating else {
            continue;
        };
        if entity.entity_type != EntityType::Building(BuildingType::TownCenter) {
            continue;
        }
        let (x, z) = (entity.position[0], entity.position[2]);
        if !fog
            .as_deref()
            .is_none_or(|fog| fog.shows(me, entity.owner, x, z))
        {
            continue;
        }
        let Some(bar) = visuals.bar_height(entity.id) else {
            continue;
        };
        let ground = grid_to_screen(x, z);
        let world = Vec3::new(ground.x, ground.y + bar + 10.0, 0.0);
        let Ok(viewport) = camera.world_to_viewport(camera_transform, world) else {
            continue;
        };
        let at = viewport / settings.ui_scale.max(0.1);
        theme::map_label(("assimilating", entity.id.0))
            .order(egui::Order::Background)
            .constrain(false)
            .pivot(egui::Align2::CENTER_BOTTOM)
            .fixed_pos(egui::pos2(at.x, at.y))
            .show(ctx, |ui| {
                // Keep the team colour on the marker so the countdown remains
                // legible even for a player with a dark banner.
                let text = ui.painter().layout_no_wrap(
                    format!("Assimilating · {} s", left.div_ceil(rate)),
                    egui::FontId::proportional(12.5),
                    super::top_bar::IVORY,
                );
                let (r, _) = ui
                    .allocate_exact_size(text.size() + egui::vec2(32., 10.), egui::Sense::hover());
                let p = ui.painter();
                p.rect(
                    r,
                    5.,
                    palette::HUD,
                    egui::Stroke::new(1., palette::GOLD_DIM),
                    egui::StrokeKind::Inside,
                );
                theme::paint_diamond(
                    p,
                    r.left_center() + egui::vec2(11., 0.),
                    5.,
                    theme::team_color(entity.owner),
                );
                p.galley(r.min + egui::vec2(22., 5.), text, super::top_bar::IVORY);
            });
    }
}

/// The title and reason on the end-of-match screen. `by_wonders` names
/// a winner only when their wonders decided the match.
fn ending_words(
    ending: Ending,
    by_wonders: Option<PlayerId>,
    resigned: bool,
    winner: impl Fn(PlayerId) -> String,
) -> (&'static str, String) {
    let their_wonders = |player: PlayerId| {
        format!(
            "{} holds {WONDERS_TO_WIN} wonders and has won the match.",
            capitalised(&winner(player))
        )
    };
    match (ending, by_wonders) {
        (Ending::FinishedDraw, _) => (
            "Game Finished",
            "The last nuclear missile struck. No empire wins.".to_owned(),
        ),
        (Ending::Draw, _) => (
            "Draw",
            "The last nuclear missile struck. No empire wins.".to_owned(),
        ),
        (Ending::Victory, Some(_)) => (
            "Victory",
            format!("Your {WONDERS_TO_WIN} wonders have won you the match."),
        ),
        (Ending::Victory, None) => ("Victory", "Every rival has fallen before you.".to_owned()),
        (Ending::Defeat, _) if resigned => ("Defeat", "You resigned the match.".to_owned()),
        (Ending::Defeat, Some(player)) => ("Defeat", their_wonders(player)),
        (Ending::Defeat, None) => ("Defeat", "Your empire has fallen.".to_owned()),
        (Ending::Finished { winner: player }, Some(_)) => ("Game Finished", their_wonders(player)),
        (Ending::Finished { winner: player }, None) => (
            "Game Finished",
            format!("{} has won the match.", capitalised(&winner(player))),
        ),
    }
}

/// The borders of the match on screen, from its first day to this one.
fn look_back(
    session: &SimSession,
    roster: &crate::session::MatchRoster,
    cities: &crate::cities::CityNames,
) -> Option<borders::Story> {
    let info = session.info.as_ref()?;
    Some(borders::Story::new(
        info.chronicle(),
        session.tick(),
        session.tick_rate,
        session.player,
        |player| roster.empire_name(player),
        |city| cities.of(city).map(str::to_owned),
    ))
}

/// Victory or defeat, once, and once more when a match the player lost and
/// went on watching is won.
#[allow(clippy::too_many_arguments)]
pub fn ui_match_end(
    mut campaign: ResMut<crate::conquest::Conquest>,
    mut contexts: EguiContexts,
    mut news: ResMut<BattleNews>,
    mut next_state: ResMut<NextState<GameState>>,
    session: NonSend<SimSession>,
    record: Res<crate::history::MatchRecord>,
    mut history: ResMut<super::ProfileScreen>,
    settings: Res<Settings>,
    pause: Res<super::PauseMenuState>,
    server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    mut ground: ResMut<super::MapPicture>,
    roster: Res<crate::session::MatchRoster>,
    cities: Res<crate::cities::CityNames>,
    camera: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
) {
    // A replay's end is told by its controls.
    if news.dismissed || news.held || session.watching() {
        return;
    }
    // Keep the outcome final and input blocked. Let an on-screen blast
    // play out once before the report covers the map.
    if news.ending_shown() && news.blast.waiting(&session) {
        if let Ok(ctx) = contexts.ctx_mut() {
            if missiles::watch_blast(ctx, &session, &camera) {
                return;
            }
        }
        news.blast.skip();
    }
    if campaign.in_battle() {
        if news.ending_shown() {
            let sheet = pause.texture(&mut contexts, &images);
            let Ok(ctx) = contexts.ctx_mut() else { return };
            campaign.show_result(ctx, &session, &mut next_state, sheet);
        }
        return;
    }
    let info = session.info.as_ref();
    if let (Some(story), Some(info)) = (news.story.as_mut(), info) {
        let Ok(ctx) = contexts.ctx_mut() else { return };
        let seconds = ctx.input(|input| input.unstable_dt);
        let ground = ground.of(ctx, info.map());
        let land = story.follow(seconds, info.chronicle(), info.map(), &mut images);
        let land = contexts.add_image(EguiTextureHandle::Weak(land.id()));
        let frame = pause.texture(&mut contexts, &images);
        let Ok(ctx) = contexts.ctx_mut() else { return };
        if story.show(ctx, frame, ground, land) {
            news.story = None;
        }
        return;
    }
    let Some(report) = news.ending.as_mut() else {
        return;
    };
    let scene = report.scene();
    let painting = report
        .painting
        .get_or_insert_with(|| server.load(scene.path(1080)));
    let picture = images
        .contains(painting.id())
        .then(|| contexts.add_image(EguiTextureHandle::Weak(painting.id())));
    let frame = pause.texture(&mut contexts, &images);
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let entry = record
        .entry
        .filter(|_| session.remote || settings.match_history);
    match report.show(ctx, frame, picture, &session, entry) {
        None => return,
        Some(finale::Action::Watch) => (),
        Some(finale::Action::Map) => {
            news.story = look_back(&session, &roster, &cities);
            return;
        }
        Some(finale::Action::Leave) => next_state.set(GameState::MainMenu),
        Some(finale::Action::Results(id)) => {
            // The main menu tears down the match before opening its record.
            history.open_after_match(id);
            next_state.set(GameState::MainMenu);
        }
    }
    report.painting = None;
    news.dismissed = true;
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    const ME: PlayerId = PlayerId(1);
    const RIVAL: PlayerId = PlayerId(2);

    const THIRD: PlayerId = PlayerId(3);

    fn statuses(list: &[(PlayerId, PlayerStatus)]) -> BTreeMap<PlayerId, PlayerStatus> {
        list.iter().copied().collect()
    }

    #[test]
    fn goals_reached_are_told_once_and_a_rivals_only_if_a_race() {
        let goal = |id: &str| match id {
            "settlers" => Some(("Settlers".to_owned(), false, "150 food".to_owned())),
            "three_cities" => Some(("Three Cities".to_owned(), true, "200 gold".to_owned())),
            _ => None,
        };
        let name = |_| "the Franks".to_owned();
        let reached = |list: &[(PlayerId, &[&str])]| -> BTreeMap<PlayerId, Vec<String>> {
            list.iter()
                .map(|(p, ids)| (*p, ids.iter().map(|id| id.to_string()).collect()))
                .collect()
        };
        let before = reached(&[(ME, &[]), (RIVAL, &[])]);
        let now = reached(&[(ME, &["settlers"]), (RIVAL, &["settlers", "three_cities"])]);
        let news = goal_news(&before, &now, ME, goal, name);
        assert_eq!(
            news,
            vec![
                (
                    "Goal reached: Settlers! You receive 150 food.".to_owned(),
                    Tone::Good
                ),
                (
                    "The Franks has won the race for Three Cities.".to_owned(),
                    Tone::Plain
                ),
            ]
        );
        assert!(goal_news(&now, &now, ME, goal, name).is_empty());
        let mine = reached(&[(ME, &["three_cities"])]);
        assert_eq!(
            goal_news(&BTreeMap::new(), &mine, ME, goal, name)[0].0,
            "Goal reached first: Three Cities! You receive 200 gold."
        );
    }

    #[test]
    fn a_wonder_is_heard_begun_finished_and_lost_to_a_rival() {
        let wonder = |owner, finished| WonderSeen {
            kind: BuildingType::Colossus,
            owner: Some(owner),
            finished,
        };
        let seen = |list: &[(u64, PlayerId, bool)]| -> BTreeMap<EntityId, WonderSeen> {
            list.iter()
                .map(|&(id, owner, finished)| (EntityId::new(id), wonder(owner, finished)))
                .collect()
        };
        let none = seen(&[]);
        let both = seen(&[(1, ME, false), (2, RIVAL, false)]);
        assert_eq!(wonders_heard(&none, &both, ME), Some(Cue::WonderBegun));
        assert_eq!(wonders_heard(&both, &both, ME), None);
        // The rival's foundation goes as the player's is finished.
        let mine = seen(&[(1, ME, true)]);
        assert_eq!(wonders_heard(&both, &mine, ME), Some(Cue::Wonder));
        assert_eq!(wonders_heard(&both, &mine, RIVAL), Some(Cue::WonderRival));
        // One that was finished before the match was joined is no news.
        assert_eq!(wonders_heard(&none, &mine, ME), None);
    }

    /// The screens that come up over a match's snapshots, one after another.
    fn endings(match_: &[&[(PlayerId, PlayerStatus)]]) -> Vec<Option<Ending>> {
        let mut was = BTreeMap::new();
        match_
            .iter()
            .map(|now| {
                let now = statuses(now);
                let due = ending(&was, &now, ME);
                was = now;
                due
            })
            .collect()
    }

    #[test]
    fn a_match_lost_and_watched_on_says_when_it_is_finished() {
        use PlayerStatus::{Defeated, Playing, Won};
        let playing = [(ME, Playing), (RIVAL, Playing), (THIRD, Playing)];
        let out = [(ME, Defeated), (RIVAL, Playing), (THIRD, Playing)];
        let over = [(ME, Defeated), (RIVAL, Defeated), (THIRD, Won)];
        assert_eq!(
            endings(&[&playing, &playing, &out, &out, &over, &over]),
            vec![
                None,
                None,
                Some(Ending::Defeat),
                None,
                // Once, when it happens, and not again while they watch on.
                Some(Ending::Finished { winner: THIRD }),
                None,
            ]
        );
    }

    #[test]
    fn the_blow_that_ends_the_match_is_a_defeat_and_nothing_more() {
        use PlayerStatus::{Defeated, Playing, Won};
        // The last rival standing takes the player's capital.
        let playing = [(ME, Playing), (RIVAL, Playing)];
        let over = [(ME, Defeated), (RIVAL, Won)];
        assert_eq!(
            endings(&[&playing, &over, &over, &over]),
            vec![None, Some(Ending::Defeat), None, None]
        );
    }

    #[test]
    fn a_win_is_a_victory_once() {
        use PlayerStatus::{Defeated, Playing, Won};
        let playing = [(ME, Playing), (RIVAL, Playing), (THIRD, Defeated)];
        let over = [(ME, Won), (RIVAL, Defeated), (THIRD, Defeated)];
        assert_eq!(
            endings(&[&playing, &over, &over]),
            vec![None, Some(Ending::Victory), None]
        );
    }

    #[test]
    fn a_match_joined_after_it_ended_says_how() {
        use PlayerStatus::{Defeated, Playing, Won};
        let won = [(ME, Won), (RIVAL, Defeated)];
        assert_eq!(endings(&[&won, &won]), vec![Some(Ending::Victory), None]);
        // Out, with the others still at it.
        let out = [(ME, Defeated), (RIVAL, Playing), (THIRD, Playing)];
        assert_eq!(endings(&[&out, &out]), vec![Some(Ending::Defeat), None]);
        // Out, and it is over: who won.
        let over = [(ME, Defeated), (RIVAL, Won), (THIRD, Defeated)];
        assert_eq!(
            endings(&[&over, &over]),
            vec![Some(Ending::Finished { winner: RIVAL }), None]
        );
        // Someone not in the match has no ending.
        assert_eq!(endings(&[&[(RIVAL, Won), (THIRD, Defeated)]]), vec![None]);
    }

    /// A snapshot at `tick` with these players and nothing else.
    pub(in crate::ui) fn world(
        tick: u64,
        players: &[(PlayerId, PlayerStatus)],
    ) -> shared::WorldSnapshot {
        let mut snapshot = shared::WorldSnapshot::new(tick);
        snapshot.players = players
            .iter()
            .map(|&(id, status)| shared::PlayerSnapshot {
                id,
                resources: Default::default(),
                population: 0,
                population_cap: 0,
                current_age: shared::AgeId::new("ancient_age"),
                researched_techs: Vec::new(),
                storage: Default::default(),
                income: Default::default(),
                ordered: Vec::new(),
                status,
                capital: None,
                land_share: 0,
                settled_share: 0,
                wins_at: None,
                classic: Default::default(),
                trade_roads: Vec::new(),
                ruler: None,
                rares: Vec::new(),
                looted: shared::ResourceBundle::ZERO,
                goals: Vec::new(),
                resigned: false,
            })
            .collect();
        snapshot
    }

    #[test]
    fn the_report_keeps_the_deciding_snapshot_and_only_credits_land_when_earned() {
        use PlayerStatus::{Defeated, Won};
        let mut session = SimSession::default();
        let setup = shared::SkirmishSetup {
            victory: VictoryCondition::Territory,
            goals: false,
            ..default()
        };
        session.start_remote(20, 1, &setup, ME);
        let roster = crate::session::MatchRoster::default();
        let mut snapshot = world(20 * 3790, &[(ME, Defeated), (RIVAL, Won)]);
        snapshot.players[0]
            .researched_techs
            .push("irrigation".into());
        snapshot.players[0].looted = shared::ResourceBundle::new(12, 3, 5);
        snapshot.players[1].wins_at = Some(snapshot.tick);
        session.current = Some(snapshot.clone());
        let report = finale::Report::new(Ending::Defeat, &session, &roster, ME, None);
        snapshot.tick += 60;
        snapshot.players[0].resigned = true;
        session.current = Some(snapshot.clone());
        let resigned = finale::Report::new(Ending::Defeat, &session, &roster, ME, None);
        assert_eq!(resigned.reason, "You resigned the match.");
        assert_eq!(report.stats[0].1, "1:03:10");
        assert_eq!(report.stats[1].1, "Ancient Age");
        assert_eq!(report.stats[2].1, "1");
        assert_eq!(report.stats[3], ("Loot taken", "20".into()));
        assert_eq!(
            report.reason,
            "Player 2 held 60% of the settled land for 3 minutes and has won the match."
        );
        snapshot.players[0].resigned = false;
        snapshot.players[1].wins_at = None;
        session.current = Some(snapshot);
        let conquest = finale::Report::new(Ending::Defeat, &session, &roster, ME, None);
        assert_eq!(conquest.reason, "Your empire has fallen.");
    }

    #[test]
    fn classic_reports_the_winning_clock_after_a_takeover() {
        let mut session = SimSession::default();
        let setup = shared::SkirmishSetup {
            victory: VictoryCondition::Classic,
            ..default()
        };
        session.start_remote(20, 1, &setup, ME);
        let roster = crate::session::MatchRoster::default();
        let mut snapshot = world(
            3600,
            &[(ME, PlayerStatus::Defeated), (RIVAL, PlayerStatus::Won)],
        );
        snapshot.players[1].classic.wonders = shared::HoldClock::Running(3600);
        session.current = Some(snapshot);
        let report = finale::Report::new(Ending::Defeat, &session, &roster, ME, None);
        assert_eq!(
            report.reason,
            "Player 2 won with a three-wonder lead for three minutes."
        );
    }

    #[test]
    fn notices_wrap_below_placement_and_leave_the_map_clickable() {
        use egui::{pos2, vec2, Event, Rect};
        let mut news = BattleNews::default();
        news.tell(
            "Your capital has fallen! Take it back within a minute or lose the match.",
            palette::DANGER,
        );
        for width in [420., 1280.] {
            let ctx = egui::Context::default();
            let plaque = Rect::from_min_size(pos2(18., 110.), vec2(360., 100.));
            let point = pos2(width / 2., plaque.bottom() + 21.);
            let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 600.));
            for _ in 0..2 {
                ctx.begin_pass(egui::RawInput {
                    screen_rect: Some(screen),
                    events: vec![Event::PointerMoved(point)],
                    ..default()
                });
                show_notices(&ctx, news.notices.iter(), Some(plaque));
                ctx.end_pass().drop_without_applying_deltas();
            }
            let strip = ctx.memory(|m| m.area_rect(egui::Id::new("battle_news")).unwrap());
            assert!(screen.contains_rect(strip));
            assert!(strip.top() > plaque.bottom() && strip.contains(point));
            assert!(!crate::ui::pointer_over_ui(&ctx));
        }
    }

    #[test]
    fn the_tutorial_keeps_the_victory_back_and_has_the_last_word_on_it() {
        use PlayerStatus::{Playing, Won};
        let outcome = |status| {
            Some(finale::Report::new(
                status,
                &SimSession::default(),
                &crate::session::MatchRoster::default(),
                ME,
                None,
            ))
        };
        assert_eq!(
            endings(&[&[(ME, Playing), (RIVAL, Playing)], &[(ME, Won)]]),
            vec![None, Some(Ending::Victory)]
        );
        let mut news = BattleNews {
            ending: outcome(Ending::Victory),
            ..BattleNews::default()
        };
        news.hold(true);
        assert!(!news.ending_shown());
        news.conclude("Well done.");
        news.hold(false);
        assert!(news.ending_shown());
        assert_eq!(news.ending.as_ref().unwrap().reason, "Well done.");
        // A defeat keeps its own.
        news.ending = outcome(Ending::Defeat);
        news.conclude("Well done.");
        assert_ne!(news.ending.as_ref().unwrap().reason, "Well done.");
    }

    #[test]
    fn how_a_match_ended_is_forgotten_wherever_it_is_left_for() {
        for left_for in [GameState::MainMenu, GameState::Multiplayer] {
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
                .insert_state(GameState::InGame)
                .insert_resource(BattleNews::at_the_end());
            forget_between_matches(&mut app);
            app.update();
            assert!(app.world().resource::<BattleNews>().ending_shown());
            app.world_mut()
                .resource_mut::<NextState<GameState>>()
                .set(left_for.clone());
            app.update();
            let news = app.world().resource::<BattleNews>();
            assert!(!news.ending_shown(), "{left_for:?}");
        }
    }

    #[test]
    fn the_finished_screen_comes_up_over_a_match_being_watched() {
        use PlayerStatus::{Defeated, Playing, Won};
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .init_state::<GameState>()
            .init_resource::<crate::session::MatchRoster>()
            .init_resource::<SelectionState>()
            .init_resource::<BattleNews>()
            .insert_non_send(SimSession::default())
            .add_message::<Told>()
            .add_systems(Update, watch_the_war);
        let see = |app: &mut App, tick: u64, players: &[(PlayerId, PlayerStatus)]| {
            app.world_mut().non_send_mut::<SimSession>().current = Some(world(tick, players));
            app.update();
            let news = app.world().resource::<BattleNews>();
            (news.ending.as_ref().map(|e| e.outcome), news.ending_shown())
        };
        let playing = [(ME, Playing), (RIVAL, Playing), (THIRD, Playing)];
        let out = [(ME, Defeated), (RIVAL, Playing), (THIRD, Playing)];
        let over = [(ME, Defeated), (RIVAL, Won), (THIRD, Defeated)];

        assert_eq!(see(&mut app, 0, &playing), (None, false));
        assert_eq!(see(&mut app, 1, &out), (Some(Ending::Defeat), true));
        // The player closes it and watches on.
        app.world_mut().resource_mut::<BattleNews>().dismissed = true;
        assert_eq!(see(&mut app, 2, &out), (Some(Ending::Defeat), false));
        // The match is won: the screen is up again, saying by whom.
        let finished = Some(Ending::Finished { winner: RIVAL });
        assert_eq!(see(&mut app, 3, &over), (finished, true));
        // Closed again, it stays closed.
        app.world_mut().resource_mut::<BattleNews>().dismissed = true;
        assert_eq!(see(&mut app, 4, &over), (finished, false));

        // Watch the same defeat again, this time through the last strike.
        assert_eq!(see(&mut app, 0, &playing), (None, false));
        assert_eq!(see(&mut app, 1, &out), (Some(Ending::Defeat), true));
        app.world_mut().resource_mut::<BattleNews>().dismissed = true;
        let draw = [
            (ME, Defeated),
            (RIVAL, PlayerStatus::Draw),
            (THIRD, PlayerStatus::Draw),
        ];
        let finished = Some(Ending::FinishedDraw);
        assert_eq!(see(&mut app, 3, &draw), (finished, true));
        let news = app.world().resource::<BattleNews>();
        assert_eq!(news.ending.as_ref().unwrap().title, "Game Finished");
        assert_eq!(news.outcome(), None);
    }

    #[test]
    fn the_screen_names_the_winner_or_explains_a_resignation() {
        let name = |player: PlayerId| match player {
            THIRD => "the Russian Empire".to_owned(),
            _ => format!("Player {}", player.0),
        };
        assert_eq!(
            ending_words(Ending::Finished { winner: THIRD }, None, false, name),
            (
                "Game Finished",
                "The Russian Empire has won the match.".to_owned(),
            )
        );
        assert_eq!(
            ending_words(Ending::Defeat, Some(THIRD), true, name),
            ("Defeat", "You resigned the match.".to_owned())
        );
    }

    #[test]
    fn a_match_won_by_wonders_says_so() {
        let name = |player: PlayerId| match player {
            THIRD => "the Russian Empire".to_owned(),
            _ => format!("Player {}", player.0),
        };
        let theirs =
            format!("The Russian Empire holds {WONDERS_TO_WIN} wonders and has won the match.");
        // Nobody attacked the loser: the screen says what beat them.
        assert_eq!(
            ending_words(Ending::Defeat, Some(THIRD), false, name),
            ("Defeat", theirs.clone())
        );
        assert_eq!(
            ending_words(Ending::Finished { winner: THIRD }, Some(THIRD), false, name),
            ("Game Finished", theirs)
        );
        assert_eq!(
            ending_words(Ending::Victory, Some(ME), false, name),
            (
                "Victory",
                format!("Your {WONDERS_TO_WIN} wonders have won you the match."),
            )
        );
    }

    #[test]
    fn one_wonder_short_of_the_win_is_news() {
        let name = |_| "the Franks".to_owned();
        let held = |mine: u32, theirs: u32| BTreeMap::from([(ME, mine), (RIVAL, theirs)]);
        let short = WONDERS_TO_WIN - 1;
        // Nothing until someone is one short.
        assert!(wonder_race_news(&held(0, 0), &held(1, short - 1), ME, name).is_empty());
        // A rival's last step but one is a warning, told once.
        let news = wonder_race_news(&held(1, short - 1), &held(1, short), ME, name);
        assert_eq!(
            news,
            vec![(
                format!(
                    "The Franks holds {short} of {WONDERS_TO_WIN} wonders: one more and the match is theirs!"
                ),
                Tone::Bad
            )]
        );
        assert!(wonder_race_news(&held(1, short), &held(2, short), ME, name).is_empty());
        // The player's own is good news.
        let news = wonder_race_news(&held(short - 1, 0), &held(short, 0), ME, name);
        assert_eq!(news.len(), 1);
        assert_eq!(news[0].1, Tone::Good);
        assert!(news[0]
            .0
            .starts_with(&format!("You hold {short} of {WONDERS_TO_WIN}")));
        // Losing one and winning it back is told again; reaching the win
        // is the end of the match, not a notice.
        assert_eq!(
            wonder_race_news(&held(0, short - 1), &held(0, short), ME, name).len(),
            1
        );
        assert!(wonder_race_news(&held(0, short), &held(0, short + 1), ME, name).is_empty());
        // Two cities settling at once can skip past it.
        assert!(wonder_race_news(&held(0, short - 1), &held(0, short + 1), ME, name).is_empty());
    }

    #[test]
    fn everyone_hears_of_a_new_age_and_louder_of_a_new_era() {
        let ages = |mine: &str, theirs: &str| {
            BTreeMap::from([(ME, mine.to_owned()), (RIVAL, theirs.to_owned())])
        };
        let named = |id: &str| match id {
            "classical" => Some(("Classical Age".to_owned(), None)),
            "medieval" => Some(("Medieval Age".to_owned(), Some("Middle Ages".to_owned()))),
            _ => None,
        };
        let name = |_| "the Franks".to_owned();
        let news = age_news(
            &ages("ancient", "classical"),
            &ages("classical", "medieval"),
            ME,
            named,
            name,
        );
        assert_eq!(
            news,
            [
                ("You have reached the Classical Age.".to_owned(), Tone::Good),
                (
                    "The Franks has reached the Medieval Age, and a new era: Middle Ages."
                        .to_owned(),
                    Tone::Plain
                ),
            ]
        );
        // Nothing changed, or a player not seen before: nothing to tell.
        let same = ages("classical", "medieval");
        assert!(age_news(&same, &same, ME, named, name).is_empty());
        assert!(age_news(&BTreeMap::new(), &same, ME, named, name).is_empty());
    }

    fn seen(kind: BuildingType, owner: PlayerId, finished: bool) -> WonderSeen {
        WonderSeen {
            kind,
            owner: Some(owner),
            finished,
        }
    }

    fn name(player: PlayerId) -> String {
        format!("the Empire of {}", player.0)
    }

    #[test]
    fn a_wonder_begun_and_finished_is_news_to_everyone() {
        let library = BuildingType::GreatLibrary;
        let before = BTreeMap::new();
        let begun = BTreeMap::from([(EntityId(7), seen(library, RIVAL, false))]);
        assert_eq!(
            wonder_news(&before, &begun, ME, name),
            vec![(
                "The Empire of 2 has begun the Great Library.".to_owned(),
                Tone::Plain
            )]
        );
        let finished = BTreeMap::from([(EntityId(7), seen(library, RIVAL, true))]);
        assert_eq!(
            wonder_news(&begun, &finished, ME, name),
            vec![(
                "The Empire of 2 has finished the Great Library!".to_owned(),
                Tone::Plain
            )]
        );
        // Nothing more while it stands.
        assert!(wonder_news(&finished, &finished, ME, name).is_empty());
    }

    #[test]
    fn a_wonder_taken_back_and_laid_again_is_told_of_once() {
        let library = BuildingType::GreatLibrary;
        let mut begun = BTreeSet::new();
        let mut before = BTreeMap::new();
        let mut told = Vec::new();
        for now in [
            // Laid, taken back, laid again; then another empire's; then the
            // first is finished.
            vec![(7, seen(library, RIVAL, false))],
            vec![],
            vec![(8, seen(library, RIVAL, false))],
            vec![
                (8, seen(library, RIVAL, false)),
                (9, seen(library, PlayerId(3), false)),
            ],
            vec![(8, seen(library, RIVAL, true))],
        ] {
            let now: BTreeMap<_, _> = now
                .into_iter()
                .map(|(id, wonder)| (EntityId(id), wonder))
                .collect();
            known_as_begun(&mut begun, &mut before, &now);
            let news = wonder_news(&before, &now, ME, name);
            told.push(news.into_iter().map(|(text, _)| text).collect::<Vec<_>>());
            before = now;
        }
        let begins = |empire| {
            vec![format!(
                "The Empire of {empire} has begun the Great Library."
            )]
        };
        assert_eq!(told[..4], [begins(2), vec![], vec![], begins(3)]);
        assert_eq!(told[4], ["The Empire of 2 has finished the Great Library!"]);
    }

    #[test]
    fn losing_the_race_costs_the_foundation() {
        let gardens = BuildingType::HangingGardens;
        let before = BTreeMap::from([
            (EntityId(3), seen(gardens, ME, false)),
            (EntityId(4), seen(gardens, RIVAL, false)),
        ]);
        let after = BTreeMap::from([(EntityId(4), seen(gardens, RIVAL, true))]);
        let news = wonder_news(&before, &after, ME, name);
        assert_eq!(
            news,
            vec![
                (
                    "The Empire of 2 has finished the Hanging Gardens!".to_owned(),
                    Tone::Plain
                ),
                (
                    "The Empire of 2 finished the Hanging Gardens first: your foundation is lost."
                        .to_owned(),
                    Tone::Bad
                ),
            ]
        );
        // The winner's own news.
        let mine = BTreeMap::from([(EntityId(3), seen(gardens, ME, true))]);
        let before = BTreeMap::from([(EntityId(3), seen(gardens, ME, false))]);
        assert_eq!(
            wonder_news(&before, &mine, ME, name),
            vec![(
                "You have finished the Hanging Gardens!".to_owned(),
                Tone::Good
            )]
        );
    }

    #[test]
    fn a_raid_on_its_way_is_told_of_by_a_siren() {
        use crate::input::sorties::tests::squadron;
        use PlayerStatus::Playing;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .init_state::<GameState>()
            .init_resource::<crate::session::MatchRoster>()
            .init_resource::<SelectionState>()
            .init_resource::<BattleNews>()
            .insert_non_send(SimSession::default())
            .add_message::<Told>()
            .add_systems(Update, watch_the_war);
        let mut tick = 0;
        // What is heard as these are seen, and whether the alarm on the
        // minimap is of a raid.
        let mut see = |entities: Vec<shared::EntitySnapshot>| {
            tick += 1;
            let mut snapshot = world(tick, &[(ME, Playing), (RIVAL, Playing)]);
            snapshot.entities = entities;
            app.world_mut().non_send_mut::<SimSession>().current = Some(snapshot);
            app.update();
            let mut told = app.world_mut().resource_mut::<Messages<Told>>();
            let heard: Vec<Cue> = told.drain().map(|Told(cue)| cue).collect();
            (heard, app.world().resource::<BattleNews>().raided())
        };
        let mine = || soldier(1, ME, (0.0, 0.0), None);
        let mut raider = squadron(2, 9, shared::AirPhase::Raiding);
        raider.owner = Some(RIVAL);
        raider.position = [40.0, 0.0, 0.0];
        raider.air.as_mut().unwrap().target = Some(EntityId(1));
        assert_eq!(see(vec![mine()]), (vec![], false));
        assert_eq!(see(vec![mine(), raider.clone()]), (vec![Cue::Siren], true));
        // Once.
        raider.position = [20.0, 0.0, 0.0];
        assert_eq!(see(vec![mine(), raider]), (vec![], true));
    }

    /// A soldier of `owner`'s at grid `at`, fighting `fight` if any: its
    /// target, and whether that is within its reach.
    fn soldier(
        id: u64,
        owner: PlayerId,
        at: (f32, f32),
        fight: Option<(u64, bool)>,
    ) -> shared::EntitySnapshot {
        shared::EntitySnapshot {
            id: EntityId::new(id),
            entity_type: EntityType::Unit(shared::UnitType::Infantry),
            position: [at.0, 0.0, at.1],
            owner: Some(owner),
            health: None,
            selected_by: Vec::new(),
            citizen: None,
            production_queue: None,
            construction: None,
            workplace: None,
            fishing: None,
            inside: None,
            exploring: false,
            combat: fight.map(|(target, in_range)| shared::CombatState {
                target: EntityId::new(target),
                strikes: 0,
                in_range,
            }),
            assimilating: None,
            trade: None,
            facing: None,
            vocation: None,
            standing: None,
            merchant: None,
            gate_upgrades: Vec::new(),
            air: None,
            air_base: None,
        }
    }

    fn sites(entities: Vec<shared::EntitySnapshot>) -> Vec<Vec2> {
        let mut snapshot = shared::WorldSnapshot::new(1);
        snapshot.entities = entities;
        attack_sites(&snapshot, ME)
    }

    #[test]
    fn an_attack_is_where_a_rival_strikes_at_something_of_the_players() {
        // Nobody fighting.
        assert!(sites(vec![
            soldier(1, ME, (10.0, 20.0), None),
            soldier(2, RIVAL, (11.0, 20.0), None),
        ])
        .is_empty());
        // A rival within reach of the player's soldier: there.
        assert_eq!(
            sites(vec![
                soldier(1, ME, (10.0, 20.0), None),
                soldier(2, RIVAL, (11.0, 20.0), Some((1, true))),
            ]),
            vec![Vec2::new(10.0, 20.0)]
        );
        // Still on its way: not yet.
        assert!(sites(vec![
            soldier(1, ME, (10.0, 20.0), None),
            soldier(2, RIVAL, (60.0, 20.0), Some((1, false))),
        ])
        .is_empty());
        // The player's own attack, and a fight between two rivals: neither.
        assert!(sites(vec![
            soldier(1, ME, (10.0, 20.0), Some((2, true))),
            soldier(2, RIVAL, (11.0, 20.0), Some((3, true))),
            soldier(3, THIRD, (12.0, 20.0), Some((2, true))),
        ])
        .is_empty());
    }

    #[test]
    fn aircraft_are_no_attack_of_this_kind() {
        use crate::input::sorties::tests::squadron;
        // The player's raiders, shot at over a rival's land.
        let mut raiders = squadron(1, 9, shared::AirPhase::Raiding);
        raiders.position = [40.0, 0.0, 20.0];
        assert!(sites(vec![
            raiders.clone(),
            soldier(2, RIVAL, (41.0, 20.0), Some((1, true))),
        ])
        .is_empty());
        // A rival's, letting go at the player's: that has its own warning.
        raiders.owner = Some(RIVAL);
        raiders.combat = Some(shared::CombatState {
            target: EntityId(2),
            strikes: 1,
            in_range: true,
        });
        assert!(sites(vec![raiders, soldier(2, ME, (40.0, 20.0), None)]).is_empty());
    }

    #[test]
    fn one_fight_is_one_place_and_two_far_apart_are_two() {
        // Three rivals on two of the player's soldiers standing together,
        // and one more on a third at the far end of the map.
        let places = sites(vec![
            soldier(1, ME, (10.0, 20.0), None),
            soldier(2, ME, (14.0, 22.0), None),
            soldier(3, ME, (-120.0, 90.0), None),
            soldier(4, ME, (0.0, 0.0), None),
            soldier(11, RIVAL, (11.0, 20.0), Some((1, true))),
            soldier(12, RIVAL, (11.0, 21.0), Some((1, true))),
            soldier(13, THIRD, (15.0, 22.0), Some((2, true))),
            soldier(14, RIVAL, (-121.0, 90.0), Some((3, true))),
        ]);
        // The middle of the two struck at (each counted once, however many
        // strike at it), and the one far away. Nothing for the soldier
        // nobody is after.
        assert_eq!(places, vec![Vec2::new(12.0, 21.0), Vec2::new(-120.0, 90.0)]);
        // Two fights just too far apart to be one.
        let apart = SITE_APART + 1.0;
        assert_eq!(
            sites(vec![
                soldier(1, ME, (0.0, 0.0), None),
                soldier(2, ME, (apart, 0.0), None),
                soldier(11, RIVAL, (1.0, 0.0), Some((1, true))),
                soldier(12, RIVAL, (apart, 1.0), Some((2, true))),
            ])
            .len(),
            2
        );
    }

    #[test]
    fn the_alarm_says_where_and_goes_with_its_notice() {
        use bevy::time::TimeUpdateStrategy;
        use std::time::Duration;
        use PlayerStatus::Playing;

        // A quarter of a second a frame: the longest Bevy's clock lets one be.
        const FRAMES_A_SECOND: u64 = 4;
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .init_state::<GameState>()
            .init_resource::<crate::session::MatchRoster>()
            .init_resource::<SelectionState>()
            .init_resource::<BattleNews>()
            .insert_non_send(SimSession::default())
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                1000 / FRAMES_A_SECOND,
            )))
            .add_message::<Told>()
            .add_systems(Update, watch_the_war);
        // One frame, with a new snapshot of these units.
        let mut tick = 0;
        let mut see = |app: &mut App, entities: Vec<shared::EntitySnapshot>| {
            tick += 1;
            let mut snapshot = world(tick, &[(ME, Playing), (RIVAL, Playing)]);
            snapshot.entities = entities;
            app.world_mut().non_send_mut::<SimSession>().current = Some(snapshot);
            app.update();
        };
        let alarm = |app: &App| {
            let news = app.world().resource::<BattleNews>();
            let notices = news.notices.len();
            (news.alarm().map(|(sites, ..)| sites.to_vec()), notices)
        };
        let peace = || {
            vec![
                soldier(1, ME, (10.0, 20.0), None),
                soldier(2, RIVAL, (60.0, 20.0), Some((1, false))),
            ]
        };
        let war = |at: (f32, f32)| {
            vec![
                soldier(1, ME, at, None),
                soldier(2, RIVAL, (at.0 + 1.0, at.1), Some((1, true))),
            ]
        };
        let first = (Some(vec![Vec2::new(10.0, 20.0)]), 1);

        see(&mut app, peace());
        assert_eq!(alarm(&app), (None, 0));
        // The rival arrives: the notice, and where.
        see(&mut app, war((10.0, 20.0)));
        assert_eq!(alarm(&app), first);
        // The fight moves on, and the place stays where the notice was
        // about: no second notice so soon.
        see(&mut app, war((30.0, 20.0)));
        assert_eq!(alarm(&app), first);
        // A pause holds both, however long.
        app.world_mut()
            .resource_mut::<NextState<GameState>>()
            .set(GameState::Paused);
        for _ in 0..2 * NOTICE_SECONDS as u64 * FRAMES_A_SECOND {
            see(&mut app, war((30.0, 20.0)));
        }
        assert_eq!(alarm(&app), first);
        app.world_mut()
            .resource_mut::<NextState<GameState>>()
            .set(GameState::InGame);
        // They go together once the notice's time is up.
        for _ in 0..NOTICE_SECONDS as u64 * FRAMES_A_SECOND - 2 {
            see(&mut app, war((30.0, 20.0)));
            assert_eq!(alarm(&app), first);
        }
        see(&mut app, war((30.0, 20.0)));
        see(&mut app, war((30.0, 20.0)));
        assert_eq!(alarm(&app), (None, 0));
        // Still fought when the next notice is due: the place it is at now.
        let mut frames = 0;
        while alarm(&app).0.is_none() {
            frames += 1;
            assert!(
                frames <= ALARM_EVERY as u64 * FRAMES_A_SECOND,
                "no second alarm"
            );
            see(&mut app, war((30.0, 20.0)));
        }
        assert_eq!(alarm(&app), (Some(vec![Vec2::new(30.0, 20.0)]), 1));
    }
}
