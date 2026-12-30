//! Saved matches: writing one, listing them, and carrying one on.
//!
//! A save holds the sim's whole state ([`sim::SavedMatch`]) and the little
//! the client keeps that no snapshot gives back ([`SavedView`]: the camera,
//! the player's colour, the order cities were named in, the control
//! groups). Everything else on screen follows from the first snapshot, as
//! it does when a multiplayer match is joined part-way.
//!
//! A save is two lines of text: one for the list of saves to read
//! ([`SaveHeader`]), then the match, deflated and written in base64 (a
//! browser gives a page only a few megabytes to keep, and a long match is
//! one of them as plain text). On desktop they are files in the game's
//! data folder; in the browser, entries in `localStorage`. Only a match the
//! client runs can be saved: a server's is the server's to keep.

use bevy::ecs::message::Message;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use shared::{AiDifficulty, EntityId, MapKind, PlayerId, PlayerStatus, SkirmishSetup};

use crate::game_state::{GameSetupData, GameState};
use crate::session::{MatchRoster, SimSession};

/// The file's layout. A game that reads another number leaves the save
/// alone and says so.
pub const FORMAT: u32 = 1;
/// Older clients must not silently drop the lesson and play a tutorial as
/// an ordinary skirmish. Ordinary saves still use the original layout.
pub const TUTORIAL_FORMAT: u32 = 2;
/// The [`SaveHeader::format`] of a save whose header this game can't read
/// ([`make_out`]). No layout has it.
pub const UNREADABLE: u32 = 0;

/// How long a save's name may be.
pub const NAME_CHARS: usize = 40;

/// What the list of saves shows of one, kept on the file's first line so
/// the list needn't read the match.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SaveHeader {
    pub format: u32,
    pub name: String,
    /// When it was saved, in seconds since 1970.
    pub saved_at: u64,
    /// The version of the game that wrote it.
    pub version: String,
    pub empire: String,
    pub leader: String,
    /// The player's age then.
    pub age: String,
    pub map: MapKind,
    pub opponents: u8,
    pub difficulty: AiDifficulty,
    /// How long the match had been played, in seconds of its own clock.
    pub played_seconds: u64,
}

impl SaveHeader {
    /// "Romans under Julius Caesar".
    pub fn who(&self) -> String {
        if self.leader.is_empty() {
            self.empire.clone()
        } else {
            format!("{} under {}", self.empire, self.leader)
        }
    }

    /// "Classical Age, 12 min played".
    pub fn progress(&self) -> String {
        let minutes = self.played_seconds / 60;
        if minutes == 0 {
            format!("{}, just begun", self.age)
        } else {
            format!("{}, {minutes} min played", self.age)
        }
    }

    /// "Islands, 3 hard opponents".
    pub fn setting(&self) -> String {
        let level = self.difficulty.label().to_lowercase();
        let rivals = match self.opponents {
            0 => "no opponents".to_owned(),
            1 => format!("1 {level} opponent"),
            n => format!("{n} {level} opponents"),
        };
        format!("{}, {rivals}", self.map.label())
    }
}

/// What the client keeps of a match that no snapshot gives back.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedView {
    /// Only a rescue after graphics loss carries a tutorial lesson.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) tutorial: Option<crate::ui::tutorial::Checkpoint>,
    /// The player's colour, an index into `render::TEAM_RGB`.
    pub color: u8,
    /// Where the camera was (its world position) and how far in.
    pub camera: Option<SavedCamera>,
    /// Every town center named, in the order they were, with its owner
    /// then: naming them again in that order gives each city its name back
    /// (`cities::CityNames`).
    pub cities: Vec<(EntityId, PlayerId)>,
    /// The control groups, by number.
    pub groups: Vec<Vec<EntityId>>,
    /// What was selected.
    pub selected: Vec<EntityId>,
    /// The shared destinations the player clicked, before units spread out.
    #[serde(default)]
    pub(crate) marches: crate::input::orders::Marches,
    /// What was pinned to the tracker (`ui::Pins`).
    #[serde(default)]
    pub pins: Vec<crate::ui::Pin>,
    /// The match's entry in the player's history (`crate::history`): its
    /// id, and how it has gone so far.
    #[serde(default)]
    pub history: crate::history::SavedRecord,
    /// How the borders have moved since the match began.
    #[serde(default)]
    pub borders: crate::chronicle::Chronicle,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedCamera {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
}

/// Everything after the header's line.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SaveBody {
    pub view: SavedView,
    pub sim: sim::SavedMatch,
}

/// The most a save's match may unpack to: far more than any match, and
/// little enough that a damaged file can't ask for all the memory there is.
const MOST_BYTES: usize = 256 << 20;

/// The text of a save: the header on the first line, the match on the
/// second.
pub fn write_text(header: &SaveHeader, body: &SaveBody) -> Result<String, String> {
    use base64::Engine as _;
    let header = ron::ser::to_string(header).map_err(|err| err.to_string())?;
    let body = ron::ser::to_string(body).map_err(|err| err.to_string())?;
    let packed = miniz_oxide::deflate::compress_to_vec(body.as_bytes(), 6);
    let packed = base64::engine::general_purpose::STANDARD.encode(packed);
    Ok(format!("{header}\n{packed}"))
}

/// The header of a save's text, if this game can read it.
pub fn read_header(text: &str) -> Option<SaveHeader> {
    let line = text.split('\n').next()?;
    ron::from_str(line).ok()
}

/// What can be made out of a header this game can't read whole: another
/// version wrote it, with a map or a difficulty of its own, say. The save is
/// the player's, so it is listed all the same, and they can delete it.
fn make_out(key: &str, line: &str) -> SaveHeader {
    let fields = crate::by_field::fields(line).unwrap_or_default();
    let field = |name: &str| fields.iter().find(|(other, _)| *other == name);
    let text = |name: &str| -> String {
        field(name)
            .and_then(|(_, value)| ron::from_str(value).ok())
            .unwrap_or_default()
    };
    let number = |name: &str| -> u64 {
        field(name)
            .and_then(|(_, value)| ron::from_str(value).ok())
            .unwrap_or_default()
    };
    SaveHeader {
        format: UNREADABLE,
        name: Some(clean_name(&text("name")))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| key.to_owned()),
        saved_at: number("saved_at"),
        version: text("version"),
        empire: text("empire"),
        leader: text("leader"),
        age: text("age"),
        map: MapKind::default(),
        opponents: 0,
        difficulty: AiDifficulty::default(),
        played_seconds: number("played_seconds"),
    }
}

/// Why a save can't be carried on, as the player is told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// It is gone, or can't be read.
    Missing,
    /// Another version of the game wrote it, in a way this one can't read
    /// or on a map this one would make differently.
    OtherVersion,
    /// It doesn't hold together.
    Damaged,
}

impl LoadError {
    /// The words for it, of a save that `version` of the game wrote (as its
    /// header says; empty if it doesn't).
    pub fn message(&self, version: &str) -> String {
        match self {
            Self::Missing => "That save could not be read.".to_owned(),
            Self::OtherVersion => other_version(version, cfg!(target_arch = "wasm32")),
            Self::Damaged => "That save is damaged and can't be carried on.".to_owned(),
        }
    }
}

/// Why a match saved in `version` can't be carried on here, and what the
/// player can do about it. A `browser` has only the newest version; one
/// downloaded can be had again.
fn other_version(version: &str, browser: bool) -> String {
    use crate::update::Version;
    let (saved, this) = (Version::parse(version), Version::current());
    match saved.zip(this) {
        Some((saved, this)) if saved > this && browser => format!(
            "This match was saved in version {saved}, which is newer than this one. Reload the \
             page to get it, then load the match."
        ),
        Some((saved, this)) if saved > this => format!(
            "This match was saved in version {saved}, which is newer than this one. It can be \
             carried on in that version."
        ),
        Some((saved, this)) if saved < this => {
            let mut words = format!(
                "This match was saved in version {saved}, and the game has changed too much since \
                 to carry it on."
            );
            words.push_str(if browser {
                " It stays here until you delete it."
            } else {
                " It stays here, and that version can still open it."
            });
            words
        }
        _ => {
            "This match was saved in another version of the game, and this one can't carry it on. \
              It stays here until you delete it."
                .to_owned()
        }
    }
}

/// A save's text as the header and the match.
pub fn read_text(text: &str) -> Result<(SaveHeader, SaveBody), LoadError> {
    let (first, rest) = text.split_once('\n').ok_or(LoadError::Damaged)?;
    // A header this game can't read is another version's.
    let header: SaveHeader = ron::from_str(first).map_err(|_| LoadError::OtherVersion)?;
    if !matches!(header.format, FORMAT | TUTORIAL_FORMAT) {
        return Err(LoadError::OtherVersion);
    }
    use base64::Engine as _;
    let packed = base64::engine::general_purpose::STANDARD
        .decode(rest.trim_end())
        .map_err(|_| LoadError::Damaged)?;
    let body = miniz_oxide::inflate::decompress_to_vec_with_limit(&packed, MOST_BYTES)
        .map_err(|_| LoadError::Damaged)?;
    let body = String::from_utf8(body).map_err(|_| LoadError::Damaged)?;
    // It unpacked whole, so a match that won't read is one whose pieces
    // have changed since: a build that came after the one that saved it.
    let body: SaveBody = ron::from_str(&body).map_err(|err| {
        warn!("A save's match could not be read: {err}");
        LoadError::OtherVersion
    })?;
    if (header.format == TUTORIAL_FORMAT) != body.view.tutorial.is_some() {
        return Err(LoadError::Damaged);
    }
    Ok((header, body))
}

/// A match read from a save and ready to play: the sim restored, and what
/// the client puts back around it. Made when the player picks the save, so
/// a save that can't be carried on never ends the match being played.
pub struct Loaded {
    pub runtime: sim::SimRuntime,
    pub tick_rate: u32,
    pub seed: u64,
    pub setup: SkirmishSetup,
    /// The tick it was saved at.
    pub tick: u64,
    /// The sequence number after every order the save holds.
    pub next_sequence: u64,
    pub view: SavedView,
}

/// Restore the match in a save's text.
pub fn load(text: &str) -> Result<Loaded, LoadError> {
    let (_, body) = read_text(text)?;
    if body.sim.encounter.is_some() {
        return Err(LoadError::Damaged);
    }
    if let Some(checkpoint) = body.view.tutorial {
        let mut setup = GameSetupData::default();
        setup.start_tutorial(checkpoint.began());
        if !checkpoint.valid(body.sim.tick)
            || body.sim.seed != setup.match_seed()
            || body.sim.setup != setup.skirmish_setup()
        {
            return Err(LoadError::Damaged);
        }
    }
    let runtime = sim::SimRuntime::restore(&body.sim).map_err(|err| {
        warn!("A save could not be restored: {err}");
        match err {
            sim::RestoreError::OtherWorld => LoadError::OtherVersion,
            sim::RestoreError::Damaged(_) => LoadError::Damaged,
        }
    })?;
    Ok(Loaded {
        runtime,
        tick_rate: body.sim.tick_rate,
        seed: body.sim.seed,
        setup: body.sim.setup,
        tick: body.sim.tick,
        next_sequence: body.sim.command_sequence,
        view: body.view,
    })
}

/// The match waiting to be entered: set when a save is picked, taken by
/// `session::begin_match`.
#[derive(Default)]
pub struct PendingLoad(pub Option<Loaded>);

/// A name as a save keeps it: no control characters, no space at the ends,
/// no longer than [`NAME_CHARS`].
pub fn clean_name(name: &str) -> String {
    let visible: String = name.chars().filter(|c| !c.is_control()).collect();
    visible.trim().chars().take(NAME_CHARS).collect::<String>()
}

/// The key a save of this name is kept under: the name in lower case, with
/// everything but letters and digits as a dash. Two names that differ only
/// in those are one save.
pub fn key_of(name: &str) -> String {
    let mut key = String::new();
    for ch in clean_name(name).chars() {
        if ch.is_alphanumeric() {
            key.extend(ch.to_lowercase());
        } else if !key.ends_with('-') && !key.is_empty() {
            key.push('-');
        }
    }
    let key = key.trim_end_matches('-');
    if key.is_empty() {
        "save".to_owned()
    } else {
        key.to_owned()
    }
}

/// Seconds since 1970. `SystemTime::now()` panics in the browser, which is
/// asked through JavaScript instead.
pub fn now_seconds() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        (js_sys::Date::now() / 1000.0) as u64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs())
    }
}

/// How long ago `then` was, for the list: "just now", "5 minutes ago",
/// "3 hours ago", "2 days ago".
pub fn ago(then: u64, now: u64) -> String {
    let seconds = now.saturating_sub(then);
    let plural = |n: u64, unit: &str| {
        if n == 1 {
            format!("1 {unit} ago")
        } else {
            format!("{n} {unit}s ago")
        }
    };
    match seconds {
        0..=59 => "just now".to_owned(),
        60..=3_599 => plural(seconds / 60, "minute"),
        3_600..=86_399 => plural(seconds / 3_600, "hour"),
        _ => plural(seconds / 86_400, "day"),
    }
}

/// Where saves are kept: files on desktop, `localStorage` in the browser.
pub mod store {
    use super::{make_out, read_header, SaveHeader};

    /// One save in the list.
    #[derive(Clone, Debug, PartialEq)]
    pub struct Listed {
        pub key: String,
        pub header: SaveHeader,
    }

    #[cfg(not(target_arch = "wasm32"))]
    mod place {
        use std::io::{BufRead, BufReader};
        use std::path::PathBuf;

        const EXTENSION: &str = "save";

        fn dir() -> PathBuf {
            // `RISE_SAVES_DIR` points a test or a second copy of the game
            // somewhere of its own.
            if let Some(dir) = std::env::var_os("RISE_SAVES_DIR") {
                return PathBuf::from(dir);
            }
            dirs::data_local_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("rise-rts")
                .join("saves")
        }

        fn path(key: &str) -> PathBuf {
            dir().join(format!("{key}.{EXTENSION}"))
        }

        pub fn write(key: &str, text: &str) -> Result<(), String> {
            let dir = dir();
            std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
            // Written beside it and moved into place, so a save cut short
            // never replaces a good one.
            let part = dir.join(format!("{key}.{EXTENSION}.part"));
            std::fs::write(&part, text).map_err(|err| err.to_string())?;
            std::fs::rename(&part, path(key)).map_err(|err| err.to_string())
        }

        pub fn read(key: &str) -> Option<String> {
            std::fs::read_to_string(path(key)).ok()
        }

        pub fn delete(key: &str) {
            let _ = std::fs::remove_file(path(key));
        }

        /// Each save's key and first line.
        pub fn first_lines() -> Vec<(String, String)> {
            let Ok(entries) = std::fs::read_dir(dir()) else {
                return Vec::new();
            };
            entries
                .flatten()
                .filter_map(|entry| {
                    let path = entry.path();
                    if path.extension()?.to_str()? != EXTENSION {
                        return None;
                    }
                    let key = path.file_stem()?.to_str()?.to_owned();
                    let mut line = String::new();
                    let mut file = BufReader::new(std::fs::File::open(&path).ok()?);
                    // One that isn't even text is listed too, as unreadable.
                    let _ = file.read_line(&mut line);
                    Some((key, line))
                })
                .collect()
        }
    }

    #[cfg(target_arch = "wasm32")]
    mod place {
        const PREFIX: &str = "rise-rts.save.";

        fn storage() -> Option<web_sys::Storage> {
            web_sys::window()?.local_storage().ok().flatten()
        }

        pub fn write(key: &str, text: &str) -> Result<(), String> {
            let storage = storage().ok_or("this browser keeps nothing for the page")?;
            storage
                .set_item(&format!("{PREFIX}{key}"), text)
                .map_err(|_| "the browser has no room left for it: delete an older save".to_owned())
        }

        pub fn read(key: &str) -> Option<String> {
            storage()?
                .get_item(&format!("{PREFIX}{key}"))
                .ok()
                .flatten()
        }

        pub fn delete(key: &str) {
            if let Some(storage) = storage() {
                let _ = storage.remove_item(&format!("{PREFIX}{key}"));
            }
        }

        pub fn first_lines() -> Vec<(String, String)> {
            let Some(storage) = storage() else {
                return Vec::new();
            };
            let count = storage.length().unwrap_or(0);
            (0..count)
                .filter_map(|index| {
                    let name = storage.key(index).ok().flatten()?;
                    let key = name.strip_prefix(PREFIX)?.to_owned();
                    let text = storage.get_item(&name).ok().flatten()?;
                    let line = text.split('\n').next()?.to_owned();
                    Some((key, line))
                })
                .collect()
        }
    }

    /// Keep `text` as the save `key`, in place of any there.
    pub fn write(key: &str, text: &str) -> Result<(), String> {
        place::write(key, text)
    }

    pub fn read(key: &str) -> Option<String> {
        place::read(key)
    }

    pub fn delete(key: &str) {
        place::delete(key);
    }

    /// Every save there is, newest first: one whose header this game can't
    /// read as well, with what can be made out of it.
    pub fn list() -> Vec<Listed> {
        let mut saves: Vec<Listed> = place::first_lines()
            .into_iter()
            .map(|(key, line)| {
                let header = read_header(&line).unwrap_or_else(|| make_out(&key, &line));
                Listed { key, header }
            })
            .collect();
        saves.sort_by(|a, b| {
            b.header
                .saved_at
                .cmp(&a.header.saved_at)
                .then_with(|| a.key.cmp(&b.key))
        });
        saves
    }
}

/// The one save the pause menu's Quick Save button and the autosave both
/// write: each replaces what was last kept there.
pub const QUICK_SAVE: &str = "Quick Save";
/// Minutes of a match between one writing of the quick save and the
/// autosave's next.
pub const AUTOSAVE_MINUTES: u64 = 5;

/// Who asked for a save, which is who hears how it went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveFrom {
    /// The Save Game screen, under a name the player gave.
    Screen,
    /// The pause menu's Quick Save button.
    Quick,
    /// The match itself, every `AUTOSAVE_MINUTES`.
    Auto,
    /// The game, when its graphics fail (`graphics_loss`).
    Rescue,
}

/// Save the match being played under this name.
#[derive(Message, Clone)]
pub struct SaveGameEvent {
    pub name: String,
    pub from: SaveFrom,
}

impl SaveGameEvent {
    /// Under a name from the Save Game screen.
    pub fn named(name: String) -> Self {
        Self {
            name,
            from: SaveFrom::Screen,
        }
    }

    /// Into the quick save, for the Quick Save button or the autosave.
    pub fn quick(from: SaveFrom) -> Self {
        Self {
            name: QUICK_SAVE.to_owned(),
            from,
        }
    }
}

/// When the quick save was last written in the match being played, by the
/// match's own clock: the autosave writes it again `AUTOSAVE_MINUTES` on.
#[derive(Resource, Default, Debug)]
pub struct Autosave {
    since_tick: u64,
}

impl Autosave {
    /// The match begins, is carried on, or was just saved, at `tick`.
    pub fn begin(&mut self, tick: u64) {
        self.since_tick = tick;
    }

    /// Whether it is time again, at `tick` of a match run at `tick_rate`.
    fn due(&self, tick: u64, tick_rate: u32) -> bool {
        let every = AUTOSAVE_MINUTES * 60 * u64::from(tick_rate.max(1));
        tick >= self.since_tick.saturating_add(every)
    }
}

/// Whether a match is one the autosave keeps: one the client runs, other
/// than the tutorial, that the player is still playing. Once they have won
/// or lost, the quick save stays as it was before that, to go back to.
fn autosaved(remote: bool, tutorial: bool, status: Option<PlayerStatus>) -> bool {
    !remote && !tutorial && status == Some(PlayerStatus::Playing)
}

/// Whether the match being played is one the game may save by itself
/// ([`autosaved`]).
pub(crate) fn can_be_kept(session: &SimSession, setup: &GameSetupData, from: SaveFrom) -> bool {
    let status = session
        .current
        .as_ref()
        .and_then(|snapshot| snapshot.players.iter().find(|p| p.id == session.player))
        .map(|player| player.status);
    session.started
        && autosaved(
            session.remote || session.watching(),
            setup.tutorial && from != SaveFrom::Rescue,
            status,
        )
}

/// Carry on the save kept under this key.
#[derive(Message, Clone)]
pub struct LoadGameEvent {
    pub key: String,
}

/// How the last save or load went, for the menus to say. `changed` rises
/// with every save written or deleted, so a list knows to read again.
#[derive(Resource, Default)]
pub struct SaveReport {
    /// How the Save Game screen's last save went, with its name.
    pub saved: Option<Result<String, String>>,
    /// How the Quick Save button's went, for the pause menu.
    pub quick: Option<Result<(), String>>,
    /// Whether a match whose graphics failed could be saved.
    pub rescued: Option<bool>,
    pub load_failed: Option<LoadError>,
    pub changed: u32,
    /// A save was picked and its match is on the way in.
    pub loading: bool,
}

/// Whether no saved match is on its way in: the main menu draws nothing
/// for the moment one passes through it.
pub fn not_loading(report: Res<SaveReport>) -> bool {
    !report.loading
}

pub struct SaveLoadPlugin;

impl Plugin for SaveLoadPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SaveGameEvent>()
            .add_message::<LoadGameEvent>()
            .init_resource::<SaveReport>()
            .init_resource::<Autosave>()
            .insert_non_send(PendingLoad::default())
            .add_systems(
                Update,
                (
                    autosave.run_if(in_state(GameState::InGame)),
                    save_match,
                    load_match,
                )
                    .chain(),
            )
            // A save picked during a match is entered by way of the main
            // menu, which clears the match being left.
            .add_systems(OnEnter(GameState::MainMenu), enter_loaded_match)
            .add_systems(OnEnter(GameState::InGame), loaded_match_is_in);
    }
}

/// What a save of the match being played holds, `view` being what the
/// client keeps of it.
pub(crate) fn save_of(
    name: &str,
    session: &mut SimSession,
    setup: &GameSetupData,
    roster: &MatchRoster,
    view: SavedView,
) -> Result<(SaveHeader, SaveBody), String> {
    if session.remote {
        return Err("a match on a server is the server's to keep".to_owned());
    }
    if session.watching() {
        return Err("a replay can't be saved".to_owned());
    }
    if setup.tutorial && view.tutorial.is_none() {
        // Without the rescue checkpoint the town would lose its lesson.
        return Err("the tutorial can't be saved".to_owned());
    }
    let player = session.player;
    let age = session
        .current
        .as_ref()
        .and_then(|snapshot| snapshot.players.iter().find(|p| p.id == player))
        .and_then(|state| {
            let info = session.info.as_ref()?;
            Some(info.tech_tree().get_age(&state.current_age.0)?.name.clone())
        })
        .unwrap_or_default();
    let runtime = session.runtime.as_mut().ok_or("no match is being played")?;
    let sim = runtime.save().ok_or("this match can't be saved")?;
    let seat = roster.seat(player);
    let header = SaveHeader {
        format: if view.tutorial.is_some() {
            TUTORIAL_FORMAT
        } else {
            FORMAT
        },
        name: clean_name(name),
        saved_at: now_seconds(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        empire: seat.map(|seat| seat.empire.clone()).unwrap_or_default(),
        leader: seat.map(|seat| seat.leader.clone()).unwrap_or_default(),
        age,
        map: sim.setup.map,
        opponents: sim.setup.ai_count(),
        difficulty: sim.setup.difficulty,
        played_seconds: sim.tick / u64::from(sim.tick_rate.max(1)),
    };
    Ok((header, SaveBody { view, sim }))
}

/// Ask for the quick save to be written again once the match has gone on
/// `AUTOSAVE_MINUTES` since it last was.
fn autosave(
    settings: Res<crate::settings::Settings>,
    setup: Res<GameSetupData>,
    session: NonSend<SimSession>,
    mut clock: ResMut<Autosave>,
    mut saves: MessageWriter<SaveGameEvent>,
) {
    let tick = session.tick();
    if !settings.autosave
        || !can_be_kept(&session, &setup, SaveFrom::Auto)
        || !clock.due(tick, session.tick_rate)
    {
        return;
    }
    // From now, however it goes: a save that fails is tried again in its
    // time, not every frame.
    clock.begin(tick);
    saves.write(SaveGameEvent::quick(SaveFrom::Auto));
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn save_match(
    mut events: MessageReader<SaveGameEvent>,
    campaign: Option<Res<crate::conquest::Conquest>>,
    mut session: NonSendMut<SimSession>,
    setup: Res<GameSetupData>,
    roster: Res<MatchRoster>,
    camera: Query<(&Transform, &crate::camera::CameraState), With<crate::camera::MainCamera>>,
    cities: Res<crate::cities::CityNames>,
    groups: Res<crate::control_groups::ControlGroups>,
    selection: Res<crate::input::SelectionState>,
    pins: Res<crate::ui::Pins>,
    mut report: ResMut<SaveReport>,
    mut clock: ResMut<Autosave>,
    mut log: ResMut<crate::ui::EventLog>,
    record: Res<crate::history::MatchRecord>,
    tutorial: Res<crate::ui::Tutorial>,
) {
    for event in events.read() {
        let camera = camera.single().ok().map(|(transform, state)| SavedCamera {
            x: transform.translation.x,
            y: transform.translation.y,
            zoom: state.zoom,
        });
        let view = SavedView {
            tutorial: if setup.tutorial && event.from == SaveFrom::Rescue {
                tutorial.checkpoint()
            } else {
                None
            },
            color: crate::render::player_color(session.player),
            camera,
            cities: cities.named_in_order().to_vec(),
            groups: groups.all().to_vec(),
            selected: selection.selected.clone(),
            marches: session.feedback.marches.clone(),
            pins: pins.all().to_vec(),
            history: record.saved(),
            borders: session
                .info
                .as_ref()
                .map(|info| info.chronicle().clone())
                .unwrap_or_default(),
        };
        let name = clean_name(&event.name);
        let written =
            save_of(&name, &mut session, &setup, &roster, view).and_then(|(header, body)| {
                if body.sim.encounter.is_some() {
                    let game = campaign.as_deref().ok_or("The campaign is missing.")?;
                    return game.checkpoint(&name, event.from, &body);
                }
                let text = write_text(&header, &body)?;
                store::write(&key_of(&name), &text)
            });
        match &written {
            Ok(()) => info!("Saved the match as '{name}'"),
            Err(err) => warn!("The match could not be saved: {err}"),
        }
        // The quick save is as new as it gets: the autosave counts from
        // here.
        if written.is_ok() && key_of(&name) == key_of(QUICK_SAVE) {
            clock.begin(session.tick());
        }
        match event.from {
            SaveFrom::Screen => report.saved = Some(written.map(|()| name)),
            SaveFrom::Quick => report.quick = Some(written),
            // Nobody asked, so it is said quietly, in the event log.
            SaveFrom::Auto => match written {
                Ok(()) => log.note("Match autosaved", false),
                Err(err) => log.note(format!("The match could not be autosaved: {err}"), true),
            },
            SaveFrom::Rescue => report.rescued = Some(written.is_ok()),
        }
        report.changed = report.changed.wrapping_add(1);
    }
}

/// Read the save picked and restore its match. Only then is the match
/// being played (if any) left, so a save that can't be carried on costs
/// nothing.
fn load_match(
    mut events: MessageReader<LoadGameEvent>,
    mut pending: NonSendMut<PendingLoad>,
    mut setup: ResMut<GameSetupData>,
    mut report: ResMut<SaveReport>,
    state: Res<State<GameState>>,
    mut next_state: ResMut<NextState<GameState>>,
) {
    let Some(event) = events.read().last().cloned() else {
        return;
    };
    let loaded = store::read(&event.key)
        .ok_or(LoadError::Missing)
        .and_then(|text| load(&text));
    match loaded {
        Ok(loaded) => {
            report.load_failed = None;
            report.loading = true;
            if let Some(checkpoint) = loaded.view.tutorial {
                setup.start_tutorial(checkpoint.began());
            } else {
                setup.lead(loaded.setup.rulers.first().and_then(Option::as_ref));
            }
            pending.0 = Some(loaded);
            // From a menu the match is entered at once; from a match, by
            // way of the main menu, which clears the one being left.
            next_state.set(match state.get() {
                GameState::InGame | GameState::Paused => GameState::MainMenu,
                _ => GameState::InGame,
            });
        }
        Err(err) => {
            warn!("Save '{}' could not be loaded: {err:?}", event.key);
            report.load_failed = Some(err);
        }
    }
}

fn enter_loaded_match(pending: NonSend<PendingLoad>, mut next_state: ResMut<NextState<GameState>>) {
    if pending.0.is_some() {
        next_state.set(GameState::InGame);
    }
}

fn loaded_match_is_in(mut report: ResMut<SaveReport>) {
    if report.loading {
        report.loading = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(name: &str, saved_at: u64) -> SaveHeader {
        SaveHeader {
            format: FORMAT,
            name: name.to_owned(),
            saved_at,
            version: "0.0.0".to_owned(),
            empire: "Roman Empire".to_owned(),
            leader: "Julius Caesar".to_owned(),
            age: "Classical Age".to_owned(),
            map: MapKind::Islands,
            opponents: 3,
            difficulty: AiDifficulty::Hard,
            played_seconds: 12 * 60 + 5,
        }
    }

    fn a_match(ticks: u64) -> (sim::SimRuntime, SkirmishSetup) {
        let setup = SkirmishSetup::against_ai(2, AiDifficulty::Hard);
        let (mut runtime, _) = sim::SimRuntime::start_match(20, 31, &setup);
        for _ in 0..ticks {
            runtime.step();
        }
        (runtime, setup)
    }

    #[test]
    fn a_view_saved_before_there_were_pins_has_none() {
        let view: SavedView =
            ron::from_str("(color: 2, camera: None, cities: [], groups: [], selected: [])")
                .expect("reads");
        assert!(view.pins.is_empty());
    }

    #[test]
    fn a_save_reads_back_as_the_match_it_was() {
        let (mut runtime, setup) = a_match(900);
        let view = SavedView {
            tutorial: None,
            color: 3,
            camera: Some(SavedCamera {
                x: 120.5,
                y: -40.25,
                zoom: 1.4,
            }),
            cities: vec![(EntityId::new(1), PlayerId::PLAYER_1)],
            groups: vec![vec![EntityId::new(4), EntityId::new(5)], Vec::new()],
            selected: vec![EntityId::new(4)],
            marches: Default::default(),
            pins: vec![
                crate::ui::Pin::Building(shared::BuildingType::HagiaSophia),
                crate::ui::Pin::Goal("settlers".to_owned()),
            ],
            history: crate::history::SavedRecord {
                id: Some(protocol::history::MatchId(0x1234_5678)),
                console: true,
                timeline: Some(shared::figures::Timeline::default()),
                defeated_at: vec![(2, 640)],
                done: false,
            },
            borders: {
                let mut borders = crate::chronicle::Chronicle::default();
                let capital = shared::Claim::new(1, PlayerId::PLAYER_1, 12.5, -80.0);
                borders.note(0, &[capital]);
                borders
            },
        };
        let body = SaveBody {
            view: view.clone(),
            sim: runtime.save().expect("a match that was set up"),
        };
        let text = write_text(&header("Before the war", 1_000), &body).expect("written");

        // The list reads the first line alone.
        assert_eq!(read_header(&text), Some(header("Before the war", 1_000)));
        assert_eq!(text.lines().count(), 2);

        let mut loaded = load(&text).expect("loads");
        assert_eq!(loaded.view, view);
        assert_eq!(loaded.setup, setup);
        assert_eq!(loaded.seed, 31);
        // And it runs on as the match saved does.
        for _ in 0..200 {
            runtime.step();
            loaded.runtime.step();
        }
        let hash = |runtime: &sim::SimRuntime| runtime.get_snapshot().unwrap().compute_hash();
        assert_eq!(hash(&runtime), hash(&loaded.runtime));
    }

    #[test]
    fn a_match_being_played_is_saved_with_its_view_and_carried_on() {
        use crate::cities::CityNames;
        use crate::control_groups::ControlGroups;
        use shared::{BuildingType, EmpireId, EntityType, LeaderId};

        let empires = sim::load_empire_data();
        let mut setup = GameSetupData::default();
        setup.select_empire(EmpireId::new("romans"));
        setup.select_leader(LeaderId::new("julius_caesar"));
        setup.ai_opponents = 2;
        setup.difficulty = AiDifficulty::Hard;
        setup.map = MapKind::EastWest;
        setup.color = 4;
        let skirmish = setup.skirmish_setup();
        let roster = MatchRoster::build(&skirmish, setup.match_seed(), &empires);

        let mut session = SimSession::default();
        session.start_skirmish(20, setup.match_seed(), &skirmish);
        for _ in 0..120 {
            session.advance(0.05, 5);
        }
        assert!(session.tick() > 100);
        let snapshot = session.current.clone().expect("a snapshot");
        // As the match names its cities, and with a control group set.
        let town_centers: Vec<(EntityId, PlayerId)> = snapshot
            .entities
            .iter()
            .filter(|e| e.entity_type == EntityType::Building(BuildingType::TownCenter))
            .filter_map(|e| Some((e.id, e.owner?)))
            .collect();
        assert_eq!(town_centers.len(), 3);
        let mut cities = CityNames::default();
        cities.resume(session.seed, &roster, &empires, &town_centers);
        let mut groups = ControlGroups::default();
        groups.set(3, vec![town_centers[0].0, EntityId::new(9)]);
        let camera = SavedCamera {
            x: 310.0,
            y: -44.5,
            zoom: 1.7,
        };

        let seen = SavedView {
            tutorial: None,
            color: setup.color,
            camera: Some(camera),
            cities: cities.named_in_order().to_vec(),
            groups: groups.all().to_vec(),
            selected: vec![town_centers[0].0],
            marches: Default::default(),
            pins: vec![crate::ui::Pin::Goal("three_cities".to_owned())],
            history: crate::history::SavedRecord::default(),
            borders: session.info.as_ref().unwrap().chronicle().clone(),
        };
        let (header, body) = save_of(
            "Before the war",
            &mut session,
            &setup,
            &roster,
            seen.clone(),
        )
        .expect("a match being played");
        assert_eq!(header.name, "Before the war");
        assert_eq!(header.who(), "Roman Empire under Julius Caesar");
        assert!(header.age.ends_with("Age"), "{}", header.age);
        assert_eq!(
            (header.map, header.opponents, header.difficulty),
            (MapKind::EastWest, 2, AiDifficulty::Hard)
        );
        assert_eq!(header.played_seconds, session.tick() / 20);
        assert_eq!(header.version, env!("CARGO_PKG_VERSION"));

        let text = write_text(&header, &body).expect("written");
        let loaded = load(&text).expect("loads");
        // The player leads who they led, so the roster, and with it the
        // cultures and the art, come out the same; what was last chosen for
        // a new match stays as it was.
        let mut resumed = GameSetupData::default();
        resumed.start_tutorial(0);
        resumed.ai_opponents = 7;
        let chosen = (resumed.map, resumed.color, resumed.seed);
        resumed.lead(loaded.setup.rulers.first().and_then(Option::as_ref));
        assert!(!resumed.tutorial);
        assert_eq!(
            resumed.player_setup.as_ref().map(|setup| &setup.leader),
            setup.player_setup.as_ref().map(|setup| &setup.leader)
        );
        assert_eq!((resumed.map, resumed.color, resumed.seed), chosen);
        assert_eq!(resumed.ai_opponents, 7);
        let led: Vec<_> = loaded
            .runtime
            .get_snapshot()
            .expect("a snapshot")
            .players
            .iter()
            .map(|player| (player.id, player.ruler.clone()))
            .collect();
        let again = MatchRoster::resume(&loaded.setup, loaded.seed, &empires, &led);
        assert_eq!(again.seats, roster.seats);

        let view = loaded.view.clone();
        assert_eq!(view, seen);
        let mut carried = SimSession::default();
        carried.start_saved(loaded);
        assert!(carried.loaded && carried.started && !carried.remote);
        assert_eq!(carried.seed, session.seed);
        assert_eq!(carried.tick(), session.tick());
        let hash = |session: &SimSession| session.current.as_ref().map(|s| s.compute_hash());
        assert_eq!(hash(&carried), hash(&session));
        // The cities keep their names, and the next one founded gets the
        // name it would have got.
        let mut names = CityNames::default();
        names.resume(carried.seed, &again, &empires, &view.cities);
        let mut both = [cities, names];
        let mut later = view.cities.clone();
        later.push((EntityId::new(5_000), PlayerId::PLAYER_1));
        for names in &mut both {
            names.resume(carried.seed, &again, &empires, &later);
        }
        for (id, _) in &later {
            assert!(both[0].of(*id).is_some());
            assert_eq!(both[0].of(*id), both[1].of(*id));
        }
        let mut regrouped = ControlGroups::default();
        regrouped.resume(&view.groups);
        assert_eq!(regrouped.all(), groups.all());
        // And both go on alike.
        for _ in 0..60 {
            session.advance(0.05, 5);
            carried.advance(0.05, 5);
        }
        assert_eq!(hash(&carried), hash(&session));
        // The one carried on still knows how the borders were at the start.
        let borders = |session: &SimSession| session.info.as_ref().unwrap().chronicle().clone();
        assert_eq!(borders(&carried), borders(&session));
        assert!(borders(&carried).begins().unwrap() < carried.tick());

        // The tutorial, a match on a server and no match at all: nothing
        // to save.
        let nothing = |session: &mut SimSession, setup: &GameSetupData| {
            save_of("x", session, setup, &roster, SavedView::default()).is_err()
        };
        let mut tutorial = setup.clone();
        tutorial.start_tutorial(0);
        assert!(nothing(&mut session, &tutorial));
        assert!(nothing(&mut SimSession::default(), &setup));
        let mut remote = SimSession::default();
        remote.start_remote(20, 1, &skirmish, PlayerId::PLAYER_1);
        assert!(nothing(&mut remote, &setup));
    }

    #[test]
    fn a_save_this_game_cannot_carry_on_says_why() {
        let (mut runtime, _) = a_match(5);
        let body = SaveBody {
            view: SavedView::default(),
            sim: runtime.save().expect("a match that was set up"),
        };
        let good = write_text(&header("Mine", 1), &body).expect("written");
        assert!(load(&good).is_ok());

        // Another layout, or a header this game can't read.
        let mut newer = header("Mine", 1);
        newer.format = TUTORIAL_FORMAT + 1;
        let text = write_text(&newer, &body).expect("written");
        assert_eq!(load(&text).err(), Some(LoadError::OtherVersion));
        assert_eq!(load("(what: 3)\n()").err(), Some(LoadError::OtherVersion));
        // A map this game would make differently from the seed.
        let mut elsewhere = body.clone();
        elsewhere.sim.world ^= 1;
        let text = write_text(&header("Mine", 1), &elsewhere).expect("written");
        assert_eq!(load(&text).err(), Some(LoadError::OtherVersion));
        // No match after the header, one cut short, and one that doesn't
        // hold together.
        assert_eq!(load("no second line").err(), Some(LoadError::Damaged));
        let cut = &good[..good.len() - good.len() / 3];
        assert_eq!(load(cut).err(), Some(LoadError::Damaged));
        let mut broken = body.clone();
        broken.sim.opponents.clear();
        let text = write_text(&header("Mine", 1), &broken).expect("written");
        assert_eq!(load(&text).err(), Some(LoadError::Damaged));
    }

    #[test]
    fn a_save_refused_says_which_version_it_wants() {
        let this = crate::update::Version::current().unwrap().to_string();
        let words = |version: &str| LoadError::OtherVersion.message(version);
        // An older one, which can be had again; a newer one, which the
        // player has to get; and one that can't be told.
        let older = words("0.0.9");
        assert!(older.contains("saved in version 0.0.9") && older.contains("can still open it"));
        let newer = words("99.0.0");
        assert!(newer.contains("version 99.0.0, which is newer"));
        for untold in ["", "nightly", &this] {
            let words = words(untold);
            assert!(words.contains("another version of the game"), "{words}");
            assert!(words.contains("It stays here"), "{words}");
        }
        // In the browser there is only ever the newest.
        assert!(!other_version("0.0.9", true).contains("can still open it"));
        assert!(other_version("99.0.0", true).contains("Reload the page"));
    }

    #[test]
    fn names_are_cleaned_and_keyed() {
        assert_eq!(clean_name("  The\tLong\u{7} War \n"), "TheLong War");
        assert_eq!(clean_name(&"x".repeat(200)).chars().count(), NAME_CHARS);
        assert_eq!(key_of("The Long War!"), "the-long-war");
        assert_eq!(key_of("the   long--war"), "the-long-war");
        assert_eq!(key_of("Über Köln 2"), "über-köln-2");
        assert_eq!(key_of("../../etc/passwd"), "etc-passwd");
        assert_eq!(key_of("  ?!  "), "save");
        // The quick save is a save like any other, under a name of its own.
        assert_eq!(key_of(QUICK_SAVE), "quick-save");
    }

    #[test]
    fn the_autosave_comes_round_every_few_minutes_of_the_match() {
        let every = AUTOSAVE_MINUTES * 60 * 20;
        let mut clock = Autosave::default();
        assert!(!clock.due(0, 20));
        assert!(!clock.due(every - 1, 20));
        assert!(clock.due(every, 20));
        // From whenever the quick save was last written, by anyone.
        clock.begin(every + 40);
        assert!(!clock.due(2 * every, 20));
        assert!(clock.due(2 * every + 40, 20));
        // A match carried on from a save counts from where it was saved.
        clock.begin(90_000);
        assert!(!clock.due(90_000 + every - 1, 20));
        assert!(clock.due(90_000 + every, 20));
        // By the match's clock, whatever its tick rate.
        assert!(Autosave::default().due(AUTOSAVE_MINUTES * 60, 1));
    }

    #[test]
    fn only_a_match_still_being_played_here_is_autosaved() {
        let playing = Some(PlayerStatus::Playing);
        assert!(autosaved(false, false, playing));
        // Not a match on a server, nor the tutorial.
        assert!(!autosaved(true, false, playing));
        assert!(!autosaved(false, true, playing));
        // Nor one the player has lost or won: the quick save stays as it
        // was before that.
        assert!(!autosaved(false, false, Some(PlayerStatus::Defeated)));
        assert!(!autosaved(false, false, Some(PlayerStatus::Won)));
        // Nor before there is anything to see of it.
        assert!(!autosaved(false, false, None));
    }

    #[test]
    fn a_save_is_described_in_a_line_or_two() {
        let save = header("Before the war", 1_000);
        assert_eq!(save.who(), "Roman Empire under Julius Caesar");
        assert_eq!(save.progress(), "Classical Age, 12 min played");
        assert_eq!(save.setting(), "Islands, 3 hard opponents");
        let mut young = save.clone();
        young.played_seconds = 59;
        young.opponents = 1;
        assert_eq!(young.progress(), "Classical Age, just begun");
        assert_eq!(young.setting(), "Islands, 1 hard opponent");

        assert_eq!(ago(1_000, 1_000), "just now");
        assert_eq!(ago(1_000, 1_059), "just now");
        assert_eq!(ago(1_000, 1_060), "1 minute ago");
        assert_eq!(ago(1_000, 1_000 + 3 * 3_600 + 5), "3 hours ago");
        assert_eq!(ago(1_000, 1_000 + 2 * 86_400), "2 days ago");
        // A clock set back since.
        assert_eq!(ago(2_000, 1_000), "just now");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn saves_are_kept_listed_and_deleted_and_the_quick_save_writes_itself() {
        let dir = std::env::temp_dir().join(format!("rise-saves-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // The only test that touches the saves folder.
        std::env::set_var("RISE_SAVES_DIR", &dir);

        assert!(store::list().is_empty());
        let (mut runtime, _) = a_match(3);
        let body = SaveBody {
            view: SavedView::default(),
            sim: runtime.save().expect("a match that was set up"),
        };
        for (name, at) in [("Older", 100), ("Newer", 200)] {
            let text = write_text(&header(name, at), &body).expect("written");
            store::write(&key_of(name), &text).expect("kept");
        }
        // Something else in the folder, and saves from games that wrote
        // their header another way.
        std::fs::write(dir.join("notes.txt"), "nothing").expect("written");
        std::fs::write(dir.join("strange.save"), "(what: 3)\n()").expect("written");
        std::fs::write(dir.join("garbled.save"), [0xff, 0xfe, 0x00]).expect("written");
        let moon = write_text(&header("On the moon", 150), &body).expect("written");
        let moon = moon.replace("map:Islands", "map:Moon");
        assert!(read_header(&moon).is_none(), "a map this game doesn't have");
        store::write("on-the-moon", &moon).expect("kept");

        // They are listed all the same, with what can be made out of them.
        // A save never disappears because another version can't read it.
        let all = store::list();
        let names: Vec<&str> = all.iter().map(|save| save.header.name.as_str()).collect();
        assert_eq!(
            names,
            ["Newer", "On the moon", "Older", "garbled", "strange"]
        );
        let formats: Vec<u32> = all.iter().map(|save| save.header.format).collect();
        assert_eq!(
            formats,
            [FORMAT, UNREADABLE, FORMAT, UNREADABLE, UNREADABLE]
        );
        assert_eq!(all[1].header.who(), "Roman Empire under Julius Caesar");
        assert_eq!(all[1].header.version, "0.0.0");
        let why = load(&store::read(&all[1].key).expect("there")).err();
        assert_eq!(why, Some(LoadError::OtherVersion));
        for save in all.iter().filter(|save| save.header.format == UNREADABLE) {
            store::delete(&save.key);
        }

        // Saving under a name again replaces that save.
        let text = write_text(&header("older", 300), &body).expect("written");
        store::write(&key_of("older"), &text).expect("kept");
        let listed = store::list();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].header.name, "older");
        assert!(load(&store::read(&listed[0].key).expect("there")).is_ok());

        store::delete(&listed[0].key);
        assert_eq!(store::list().len(), 1);
        assert!(store::read("older").is_none());

        // The quick save, written by the match itself and by the button: a
        // match at one tick a second, so five minutes are soon played.
        let mut session = SimSession::default();
        session.start_skirmish(1, 31, &SkirmishSetup::against_ai(1, AiDifficulty::Easy));
        let mut app = App::new();
        app.add_message::<SaveGameEvent>()
            .init_resource::<crate::settings::Settings>()
            .init_resource::<GameSetupData>()
            .init_resource::<MatchRoster>()
            .init_resource::<crate::cities::CityNames>()
            .init_resource::<crate::control_groups::ControlGroups>()
            .init_resource::<crate::input::SelectionState>()
            .init_resource::<crate::ui::Pins>()
            .init_resource::<crate::history::MatchRecord>()
            .init_resource::<crate::ui::Tutorial>()
            .init_resource::<SaveReport>()
            .init_resource::<Autosave>()
            .init_resource::<crate::ui::EventLog>()
            .insert_non_send(session)
            .add_systems(Update, (autosave, save_match).chain());
        let play = |app: &mut App, ticks: u64| {
            let mut session = app.world_mut().non_send_mut::<SimSession>();
            let until = session.tick() + ticks;
            while session.tick() < until {
                session.advance(1.0, 1);
            }
        };
        let quick_saves = || -> Vec<u64> {
            store::list()
                .into_iter()
                .filter(|save| save.key == key_of(QUICK_SAVE))
                .map(|save| save.header.played_seconds)
                .collect()
        };
        let minutes = AUTOSAVE_MINUTES * 60;

        // Not before its time.
        play(&mut app, minutes - 1);
        app.update();
        assert!(quick_saves().is_empty());
        // Then once, said quietly.
        play(&mut app, 1);
        app.update();
        app.update();
        assert_eq!(quick_saves(), [minutes]);
        assert_eq!(app.world().resource::<SaveReport>().changed, 1);
        assert_eq!(
            app.world().resource::<crate::ui::EventLog>().newest(),
            Some(("Match autosaved", false))
        );
        // Nobody's screen is told of it.
        assert!(app.world().resource::<SaveReport>().saved.is_none());
        assert!(app.world().resource::<SaveReport>().quick.is_none());

        // The button writes the same save, and the autosave counts on from
        // there.
        play(&mut app, 100);
        app.world_mut()
            .write_message(SaveGameEvent::quick(SaveFrom::Quick));
        app.update();
        assert_eq!(quick_saves(), [minutes + 100]);
        assert_eq!(app.world().resource::<SaveReport>().quick, Some(Ok(())));
        play(&mut app, minutes - 1);
        app.update();
        assert_eq!(quick_saves(), [minutes + 100]);
        play(&mut app, 1);
        app.update();
        assert_eq!(quick_saves(), [2 * minutes + 100]);
        // It carries on like any other save.
        assert!(load(&store::read(&key_of(QUICK_SAVE)).expect("there")).is_ok());

        // A match whose graphics fail goes into a save of its own, whatever
        // the quick save holds.
        app.world_mut().write_message(SaveGameEvent {
            name: crate::graphics_loss::RESCUED.to_owned(),
            from: SaveFrom::Rescue,
        });
        app.update();
        assert_eq!(app.world().resource::<SaveReport>().rescued, Some(true));
        assert_eq!(quick_saves(), [2 * minutes + 100]);
        let rescued = store::read(&key_of(crate::graphics_loss::RESCUED)).expect("there");
        assert!(load(&rescued).is_ok());

        // Switched off, the match is left alone.
        app.world_mut()
            .resource_mut::<crate::settings::Settings>()
            .autosave = false;
        play(&mut app, minutes);
        app.update();
        assert_eq!(quick_saves(), [2 * minutes + 100]);

        // Exercise the real save and load requests, including the transition
        // from a fresh menu with no tutorial selected.
        let mut setup = GameSetupData::default();
        setup.start_tutorial(0);
        let mut session = SimSession::default();
        session.start_skirmish(20, setup.match_seed(), &setup.skirmish_setup());
        app.insert_resource(setup)
            .insert_non_send(session)
            .init_resource::<crate::ui::Tips>()
            .init_resource::<crate::ui::BattleNews>()
            .add_systems(
                Update,
                crate::ui::tutorial::track_tutorial.before(save_match),
            );
        app.update();
        let checkpoint = app
            .world()
            .resource::<crate::ui::Tutorial>()
            .checkpoint()
            .unwrap();
        let name = crate::graphics_loss::LESSON;
        app.world_mut().write_message(SaveGameEvent {
            name: name.to_owned(),
            from: SaveFrom::Rescue,
        });
        app.update();
        assert_eq!(app.world().resource::<SaveReport>().rescued, Some(true));
        assert_eq!(quick_saves(), [2 * minutes + 100]);
        assert_eq!(
            store::read(&key_of(crate::graphics_loss::RESCUED)).unwrap(),
            rescued
        );
        let mut menu = App::new();
        menu.add_message::<LoadGameEvent>()
            .init_resource::<GameSetupData>()
            .init_resource::<SaveReport>()
            .insert_non_send(PendingLoad(None))
            .insert_resource(State::new(GameState::MainMenu))
            .init_resource::<NextState<GameState>>()
            .add_systems(Update, load_match);
        menu.world_mut()
            .write_message(LoadGameEvent { key: key_of(name) });
        menu.update();
        assert!(menu.world().resource::<GameSetupData>().tutorial);
        let pending = menu.world().non_send::<PendingLoad>();
        assert_eq!(pending.0.as_ref().unwrap().view.tutorial, Some(checkpoint));

        std::env::remove_var("RISE_SAVES_DIR");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
