//! Accounts and match history: what a game and the server exchange over
//! HTTP, as JSON. Like the usage reports ([`crate::telemetry`]) it is apart
//! from the wire protocol, and [`crate::PROTOCOL_VERSION`] does not cover
//! it: a field one end doesn't know is passed over.
//!
//! Every copy of the game has an account, made without asking: the
//! [`DeviceKey`] it makes on its first run, which it sends only to the
//! game's own server, as `Authorization: Bearer <key>`. The server keeps
//! only its hash. Signing in by email ties the key to an address, so the
//! same history follows the player to another copy.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::Digest;
use shared::figures::{Figures, Timeline};
use shared::{AiDifficulty, MapKind, Opening, VictoryCondition};

/// The account: who the key belongs to. `GET`.
pub const ACCOUNT_PATH: &str = "/account";
/// Ask for a sign-in code to an address ([`EmailRequest`]), then hand it
/// in ([`CodeRequest`], answered with the [`AccountInfo`]).
pub const SIGNIN_START_PATH: &str = "/account/signin/start";
pub const SIGNIN_FINISH_PATH: &str = "/account/signin/finish";
/// Change a signed-in account's address ([`EmailRequest`]): a code goes to
/// the new address and another to the current one, and both are handed in
/// ([`ChangeRequest`], answered with the [`AccountInfo`]).
pub const EMAIL_START_PATH: &str = "/account/email/start";
pub const EMAIL_FINISH_PATH: &str = "/account/email/finish";
/// Sign this copy out, or every copy ([`SignOutRequest`]).
pub const SIGNOUT_PATH: &str = "/account/signout";
/// A code to confirm deleting a signed-in account. Then `DELETE`
/// [`ACCOUNT_PATH`] with a [`DeleteRequest`].
pub const DELETE_START_PATH: &str = "/account/delete/start";
/// Everything the server holds about the account, as JSON. `GET`.
pub const EXPORT_PATH: &str = "/account/export";
/// The summary and a page of entries ([`HistoryPage`]). `GET`, with
/// `?kind=multiplayer|single&offset=N`.
pub const HISTORY_PATH: &str = "/history";
/// A single-player match, as the game reports it ([`SingleReport`]).
/// `POST`.
pub const SINGLE_PATH: &str = "/history/single";

/// Entries in one page of a history.
pub const PAGE_ENTRIES: usize = 20;
/// Largest single-player report a server reads, in bytes. One with a long
/// match's timeline is some tens of kilobytes.
pub const MAX_SINGLE_BYTES: usize = 256 * 1024;
/// Largest request about an account (an address, a code), in bytes.
pub const MAX_ACCOUNT_BYTES: usize = 1024;
/// Longest email address taken, in characters.
pub const MAX_EMAIL_CHARS: usize = 254;
/// Digits in a sign-in code.
pub const CODE_DIGITS: usize = 6;
/// The name a deleted player has in the histories of those who played
/// with them.
pub const FORMER_PLAYER: &str = "Former player";

/// The path of one entry: `GET`, answered with a [`MatchDetail`].
pub fn entry_path(id: MatchId) -> String {
    format!("{HISTORY_PATH}/{id}")
}

/// The path of an entry's replay: `GET`, answered with the bytes of a
/// [`crate::replay::Replay`], for an account that was in the match.
pub fn replay_path(id: MatchId) -> String {
    format!("{HISTORY_PATH}/{id}/replay")
}

/// A copy of the game's secret: 256 random bits, made on its first run and
/// kept apart from its settings. Whoever holds it reads the history it
/// leads to, so it is never printed, and travels only to the game's own
/// server.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeviceKey(pub [u8; 32]);

impl fmt::Debug for DeviceKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DeviceKey(..)")
    }
}

impl DeviceKey {
    /// The key as 64 lower-case hexadecimal digits: how it is kept and how
    /// it is sent.
    pub fn to_hex(&self) -> String {
        hex(&self.0)
    }

    /// A key written by [`Self::to_hex`].
    pub fn from_hex(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let mut key = [0u8; 32];
        for (index, byte) in key.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).ok()?;
        }
        Some(Self(key))
    }

    /// The `Authorization` header's value.
    pub fn bearer(&self) -> String {
        format!("Bearer {}", self.to_hex())
    }

    /// The key in an `Authorization` header's value.
    pub fn from_bearer(header: &str) -> Option<Self> {
        Self::from_hex(header.trim().strip_prefix("Bearer ")?)
    }

    /// The SHA-256 of the key: what a server keeps of it.
    pub fn key_hash(&self) -> [u8; 32] {
        sha2::Sha256::digest(self.0).into()
    }

    /// [`Self::key_hash`] as 64 lower-case hexadecimal digits.
    pub fn key_hash_hex(&self) -> String {
        hex(&self.key_hash())
    }
}

/// Lower-case hexadecimal.
pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(DIGITS[usize::from(byte >> 4)] as char);
        text.push(DIGITS[usize::from(byte & 0xf)] as char);
    }
    text
}

/// A match's id in a history: a random UUID. The server makes one for each
/// multiplayer match (sent in `MatchStarted`), the game for each
/// single-player one (kept in its saves).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MatchId(pub u128);

impl MatchId {
    /// An id from 128 random bits, marked as a random UUID (version 4).
    pub fn from_random(bits: u128) -> Self {
        let bits = (bits & !(0xf << 76)) | (0x4 << 76);
        let bits = (bits & !(0x3 << 62)) | (0x2 << 62);
        Self(bits)
    }

    /// An id as [`fmt::Display`] writes it, in either case.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let dashes = [8, 13, 18, 23];
        if text.len() != 36
            || dashes.iter().any(|&at| text.as_bytes()[at] != b'-')
            || text
                .bytes()
                .enumerate()
                .any(|(at, b)| !dashes.contains(&at) && !b.is_ascii_hexdigit())
        {
            return None;
        }
        let digits: String = text.chars().filter(|c| *c != '-').collect();
        u128::from_str_radix(&digits, 16).ok().map(Self)
    }
}

impl fmt::Display for MatchId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let digits = format!("{:032x}", self.0);
        write!(
            f,
            "{}-{}-{}-{}-{}",
            &digits[..8],
            &digits[8..12],
            &digits[12..16],
            &digits[16..20],
            &digits[20..]
        )
    }
}

impl fmt::Debug for MatchId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "MatchId({self})")
    }
}

// As its text everywhere: a UUID in JSON, and a number past 2^53 would not
// survive a browser.
impl Serialize for MatchId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for MatchId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).ok_or_else(|| serde::de::Error::custom("not a match id"))
    }
}

/// What the server says of the account a key belongs to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountInfo {
    /// The address it is signed in with; `None` for a guest.
    #[serde(default)]
    pub email: Option<String>,
    /// When the account was made, in seconds since 1970; `None` while
    /// there is nothing kept for it yet.
    #[serde(default)]
    pub since: Option<i64>,
    /// Whether the server can send sign-in emails now.
    #[serde(default)]
    pub signin: bool,
}

/// An address, for a code to be sent to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmailRequest {
    pub email: String,
}

/// A code handed in, for the address it was sent to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeRequest {
    pub email: String,
    pub code: String,
}

/// A new address for a signed-in account: the code sent to it, and the one
/// sent to the account's current address, so that a copy's key alone (a
/// stolen one) can never move an account to another address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeRequest {
    pub email: String,
    pub code: String,
    pub current_code: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignOutRequest {
    /// Every copy signed in to the account, not this one alone.
    #[serde(default)]
    pub everywhere: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteRequest {
    /// The code sent to a signed-in account's address. A guest needs none.
    #[serde(default)]
    pub code: Option<String>,
}

/// A request refused: a word for the game, and a sentence for the player.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiError {
    pub code: String,
    pub message: String,
}

/// An email address as it is kept: trimmed and in lower case. `None` if it
/// could not be an address.
pub fn clean_email(text: &str) -> Option<String> {
    let email = text.trim().to_lowercase();
    let (local, domain) = email.split_once('@')?;
    let fits = !local.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains('@')
        && email.chars().count() <= MAX_EMAIL_CHARS;
    let plain = email
        .chars()
        .all(|c| !c.is_control() && !c.is_whitespace() && !"\"'<>()[]\\,;:".contains(c));
    (fits && plain).then_some(email)
}

/// A sign-in code as typed: its digits, if there are exactly enough.
pub fn clean_code(text: &str) -> Option<String> {
    let digits: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    (digits.len() == CODE_DIGITS && digits.bytes().all(|b| b.is_ascii_digit())).then_some(digits)
}

/// A multiplayer match, recorded by the server, or a single-player one,
/// reported by the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Multiplayer,
    Single,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Multiplayer => "multiplayer",
            Kind::Single => "single",
        }
    }

    pub fn from_label(label: &str) -> Option<Self> {
        match label {
            "multiplayer" => Some(Kind::Multiplayer),
            "single" => Some(Kind::Single),
            _ => None,
        }
    }
}

/// How a match went for one player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The sim named them the winner.
    Won,
    /// Conquered, or resigned (`resigned` says which).
    Defeated,
    /// Gave up their seat before the match was decided and before being
    /// defeated: left, or did not come back in time.
    Left,
    /// Still playing when the match stopped under them; or a single-player
    /// match not decided yet, which may still be carried on.
    Unfinished,
    /// Still playing when the final missile landed.
    Draw,
}

impl Outcome {
    pub const ALL: [Outcome; 5] = [
        Outcome::Won,
        Outcome::Defeated,
        Outcome::Left,
        Outcome::Unfinished,
        Outcome::Draw,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Outcome::Won => "won",
            Outcome::Draw => "draw",
            Outcome::Defeated => "defeated",
            Outcome::Left => "left",
            Outcome::Unfinished => "unfinished",
        }
    }

    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|outcome| outcome.label() == label)
    }
}

/// How a match came to an end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    /// Still being played.
    Running,
    /// Someone won.
    Decided,
    /// Every human left before anyone won.
    Abandoned,
    /// The server stopped under it.
    ServerShutdown,
    /// The match failed on the server.
    ServerError,
    /// A single-player match left before anyone won, which a save may
    /// still carry on.
    Unfinished,
}

impl Ending {
    pub const ALL: [Ending; 6] = [
        Ending::Running,
        Ending::Decided,
        Ending::Abandoned,
        Ending::ServerShutdown,
        Ending::ServerError,
        Ending::Unfinished,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Ending::Running => "running",
            Ending::Decided => "decided",
            Ending::Abandoned => "abandoned",
            Ending::ServerShutdown => "server_shutdown",
            Ending::ServerError => "server_error",
            Ending::Unfinished => "unfinished",
        }
    }

    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|ending| ending.label() == label)
    }
}

/// A map, as a history names it.
pub fn map_label(map: MapKind) -> &'static str {
    match map {
        MapKind::Islands => "islands",
        MapKind::EastWest => "east_west",
        MapKind::NorthSouth => "north_south",
        MapKind::Open => "open",
        MapKind::Riverlands => "riverlands",
        MapKind::InlandSea => "inland_sea",
        MapKind::TwinBays => "twin_bays",
    }
}

pub fn map_from_label(label: &str) -> Option<MapKind> {
    MapKind::CHOICES
        .into_iter()
        .chain([MapKind::Open])
        .find(|map| map_label(*map) == label)
}

pub fn victory_label(victory: VictoryCondition) -> &'static str {
    match victory {
        VictoryCondition::Capital => "capital",
        VictoryCondition::Conquest => "conquest",
        VictoryCondition::Territory => "territory",
        VictoryCondition::Wonders => "wonders",
        VictoryCondition::Classic => "classic",
    }
}

pub fn victory_from_label(label: &str) -> Option<VictoryCondition> {
    VictoryCondition::ALL
        .into_iter()
        .find(|victory| victory_label(*victory) == label)
}

pub fn difficulty_label(difficulty: AiDifficulty) -> &'static str {
    match difficulty {
        AiDifficulty::Easy => "easy",
        AiDifficulty::Medium => "medium",
        AiDifficulty::Hard => "hard",
        AiDifficulty::Peaceful => "peaceful",
    }
}

pub fn difficulty_from_label(label: &str) -> Option<AiDifficulty> {
    AiDifficulty::ALL
        .into_iter()
        .chain([AiDifficulty::Peaceful])
        .find(|difficulty| difficulty_label(*difficulty) == label)
}

pub fn opening_label(opening: Opening) -> &'static str {
    match opening {
        Opening::Inland => "inland",
        Opening::Waterside => "waterside",
        Opening::Random => "random",
    }
}

pub fn opening_from_label(label: &str) -> Option<Opening> {
    Opening::ALL
        .into_iter()
        .find(|opening| opening_label(*opening) == label)
}

/// One kind of match's totals in a history's summary.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Totals {
    pub matches: u32,
    pub wins: u32,
    /// Seconds played, on the matches' own clocks.
    pub seconds: u64,
    /// The empire played most, by id.
    #[serde(default)]
    pub empire: Option<String>,
}

/// The top of the History screen: multiplayer and single-player apart.
/// Single-player matches in which the developer console changed something
/// are left out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub multiplayer: Totals,
    pub single: Totals,
}

/// Someone else in a match, as a history's list shows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rival {
    pub name: String,
    pub human: bool,
    /// Their empire, by id.
    pub empire: String,
    pub outcome: Outcome,
}

/// One match in a history's list, as the player saw it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: MatchId,
    pub kind: Kind,
    /// When it began, in seconds since 1970.
    pub started_at: i64,
    /// How long it lasted, on its own clock.
    pub seconds: u32,
    /// [`map_label`], [`victory_label`], [`difficulty_label`], [`opening_label`].
    pub map: String,
    pub victory: String,
    pub difficulty: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub opening: String,
    pub outcome: Outcome,
    #[serde(default)]
    pub resigned: bool,
    /// The player's empire and leader, by id.
    pub empire: String,
    pub leader: String,
    pub rivals: Vec<Rival>,
    /// The developer console changed something in it.
    #[serde(default)]
    pub console: bool,
    pub ending: Ending,
}

/// A history: its summary and a page of entries, newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryPage {
    pub summary: Summary,
    pub entries: Vec<Entry>,
    /// Whether older entries follow.
    #[serde(default)]
    pub more: bool,
}

/// One player's line in a match's results.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerResult {
    /// Their id in the match.
    pub player: u8,
    /// As they were named then; [`FORMER_PLAYER`] once their account is
    /// deleted.
    pub name: String,
    pub human: bool,
    /// The player whose history this is.
    #[serde(default)]
    pub you: bool,
    /// Empire and leader, by id.
    pub empire: String,
    pub leader: String,
    /// Index into the player colours (`COLOURS`).
    pub colour: u8,
    pub outcome: Outcome,
    #[serde(default)]
    pub resigned: bool,
    /// When they left, or were defeated, in seconds of match time.
    #[serde(default)]
    pub left_at: Option<u32>,
    #[serde(default)]
    pub defeated_at: Option<u32>,
    /// As of the end of the match (or when they left it).
    pub figures: Figures,
}

/// A match opened in a history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchDetail {
    pub entry: Entry,
    pub requirements: bool,
    pub goals: bool,
    pub game_version: String,
    pub players: Vec<PlayerResult>,
    /// For the graphs, while it is kept.
    #[serde(default)]
    pub timeline: Option<Timeline>,
    /// The size of its replay, where there is one to watch.
    #[serde(default)]
    pub replay_bytes: Option<u32>,
}

/// A single-player match, as the game reports it: when it is won or lost,
/// and when it is left. A report for a match already kept replaces it,
/// except that an undecided one never replaces a decided one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SingleReport {
    pub id: MatchId,
    pub game_version: String,
    /// How long it has lasted, on its own clock.
    pub seconds: u32,
    pub map: String,
    pub victory: String,
    pub difficulty: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub opening: String,
    pub requirements: bool,
    pub goals: bool,
    /// Someone won or the final missile landed.
    pub decided: bool,
    /// The developer console changed something in it.
    pub console: bool,
    /// Everyone in it, the reporter's own line marked `you`.
    pub players: Vec<PlayerResult>,
    pub timeline: Option<Timeline>,
    /// When it was last played, in seconds since 1970 by the player's
    /// clock: a report kept while the server could not be reached is sent
    /// later. A server takes it within reason, and the time it arrived
    /// otherwise.
    #[serde(default)]
    pub ended_at: Option<i64>,
}

impl SingleReport {
    /// Whether this is a report a game could have made: what a server
    /// checks before it keeps one. It is still only the player's word.
    pub fn validate(&self) -> Result<(), String> {
        let short = |text: &str, most: usize| text.chars().count() <= most;
        if !short(&self.game_version, 24) {
            return Err("game_version is too long".to_owned());
        }
        if map_from_label(&self.map).is_none()
            || victory_from_label(&self.victory).is_none()
            || difficulty_from_label(&self.difficulty).is_none()
        {
            return Err("an unknown map, victory or difficulty".to_owned());
        }
        if !self.opening.is_empty() && opening_from_label(&self.opening).is_none() {
            return Err("an unknown opening".to_owned());
        }
        let players = self.players.len();
        if !(2..=usize::from(shared::MAX_PLAYERS)).contains(&players) {
            return Err("a match has two to eight players".to_owned());
        }
        if self.players.iter().filter(|p| p.you).count() != 1
            || self.players.iter().filter(|p| p.human).count() != 1
            || self.players.iter().any(|p| p.you != p.human)
        {
            return Err("a single-player match has one player, its reporter".to_owned());
        }
        let mut ids: Vec<u8> = self.players.iter().map(|p| p.player).collect();
        ids.sort_unstable();
        ids.dedup();
        if ids.len() != players || ids.iter().any(|id| *id == 0 || *id > shared::MAX_PLAYERS) {
            return Err("players are numbered 1 to 8, once each".to_owned());
        }
        for player in &self.players {
            if !short(&player.name, crate::MAX_NAME_CHARS)
                || !short(&player.empire, 64)
                || !short(&player.leader, 64)
                || player.colour >= crate::COLOURS
            {
                return Err("a player's line is too long".to_owned());
            }
        }
        let winners = self
            .players
            .iter()
            .filter(|p| p.outcome == Outcome::Won)
            .count();
        let valid = match (self.decided, winners) {
            // The last missile ends the match for those still in it. Even
            // the last two empires can resign while it is in flight.
            (true, 0) => self.players.iter().all(|p| match p.outcome {
                Outcome::Draw => !p.resigned && p.defeated_at.is_none(),
                Outcome::Defeated => true,
                _ => false,
            }),
            (true, 1) | (false, 0) => self.players.iter().all(|p| p.outcome != Outcome::Draw),
            _ => false,
        };
        if !valid {
            return Err("the results do not match the end of the game".to_owned());
        }
        if self
            .timeline
            .as_ref()
            .is_some_and(|timeline| !timeline.is_sound())
        {
            return Err("the timeline could not have been made".to_owned());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_survives_its_text_and_is_never_printed() {
        let key = DeviceKey([0xab; 32]);
        let text = key.to_hex();
        assert_eq!(text.len(), 64);
        assert_eq!(DeviceKey::from_hex(&text), Some(key));
        assert_eq!(DeviceKey::from_bearer(&key.bearer()), Some(key));
        assert_eq!(DeviceKey::from_hex(&text[1..]), None);
        assert_eq!(DeviceKey::from_hex(&format!("{}zz", &text[2..])), None);
        assert_eq!(DeviceKey::from_bearer(&text), None);
        assert!(!format!("{key:?}").contains("ab"));
        assert_eq!(
            key.key_hash_hex(),
            "9a2db2e23f1504cd056606553ac049c5e718e8f9ce9233876df1a7a1821af885"
        );
        assert_eq!(key.key_hash_hex(), hex(&key.key_hash()));
        assert_eq!(key.key_hash_hex().len(), 64);
        assert_ne!(key.key_hash_hex(), key.to_hex());
    }

    #[test]
    fn a_match_id_is_a_random_uuid_written_as_one() {
        let id = MatchId::from_random(u128::MAX);
        let text = id.to_string();
        assert_eq!(text.len(), 36);
        assert_eq!(&text[14..15], "4", "version 4: {text}");
        assert!("89ab".contains(&text[19..20]), "the variant: {text}");
        assert_eq!(MatchId::parse(&text), Some(id));
        assert_eq!(MatchId::parse(&text.to_uppercase()), Some(id));
        assert_eq!(MatchId::parse(&text[1..]), None);
        assert_eq!(MatchId::parse("not-a-uuid"), None);
        let json = serde_json::to_string(&id).unwrap();
        assert_eq!(json, format!("\"{text}\""));
        assert_eq!(serde_json::from_str::<MatchId>(&json).unwrap(), id);
        // And on the wire, which `MatchStarted` carries it over.
        let back: MatchId = crate::decode(&crate::encode(&id)).unwrap();
        assert_eq!(back, id);
    }

    #[test]
    fn addresses_and_codes_are_read_as_typed() {
        assert_eq!(
            clean_email("  Ada@Example.COM "),
            Some("ada@example.com".to_owned())
        );
        for bad in [
            "",
            "ada",
            "ada@",
            "@example.com",
            "ada@example",
            "ada@.com",
            "a da@example.com",
            "ada@example.com>",
            "\"ada\"@example.com",
            "ada@exa@mple.com",
        ] {
            assert_eq!(clean_email(bad), None, "{bad}");
        }
        assert_eq!(clean_code(" 123 456 "), Some("123456".to_owned()));
        assert_eq!(clean_code("12345"), None);
        assert_eq!(clean_code("12345a"), None);
    }

    #[test]
    fn labels_read_back() {
        for map in MapKind::CHOICES {
            assert_eq!(map_from_label(map_label(map)), Some(map));
        }
        for victory in VictoryCondition::ALL {
            assert_eq!(victory_from_label(victory_label(victory)), Some(victory));
        }
        for difficulty in AiDifficulty::ALL {
            assert_eq!(
                difficulty_from_label(difficulty_label(difficulty)),
                Some(difficulty)
            );
        }
        for outcome in Outcome::ALL {
            assert_eq!(Outcome::from_label(outcome.label()), Some(outcome));
            let json = serde_json::to_string(&outcome).unwrap();
            assert_eq!(json, format!("\"{}\"", outcome.label()));
        }
        for ending in Ending::ALL {
            assert_eq!(Ending::from_label(ending.label()), Some(ending));
            let json = serde_json::to_string(&ending).unwrap();
            assert_eq!(json, format!("\"{}\"", ending.label()));
        }
        for opening in Opening::ALL {
            assert_eq!(opening_from_label(opening_label(opening)), Some(opening));
        }
        assert_eq!(opening_from_label("inland"), Some(Opening::Inland));
        assert_eq!(opening_from_label("waterside"), Some(Opening::Waterside));
        assert_eq!(opening_from_label("random"), Some(Opening::Random));
        assert_eq!(opening_from_label(""), None);
        assert_eq!(opening_from_label("Inland"), None);
        assert_eq!(opening_from_label("atlantis"), None);
    }

    fn line(player: u8, human: bool, outcome: Outcome) -> PlayerResult {
        PlayerResult {
            player,
            name: if human { "Ada" } else { "Computer" }.to_owned(),
            human,
            you: human,
            empire: "british".to_owned(),
            leader: "elizabeth".to_owned(),
            colour: player - 1,
            outcome,
            resigned: false,
            left_at: None,
            defeated_at: None,
            figures: Figures::default(),
        }
    }

    fn report() -> SingleReport {
        SingleReport {
            id: MatchId::from_random(7),
            game_version: "0.8.0".to_owned(),
            seconds: 600,
            map: "islands".to_owned(),
            victory: "conquest".to_owned(),
            difficulty: "hard".to_owned(),
            opening: String::new(),
            requirements: true,
            goals: true,
            decided: true,
            console: false,
            players: vec![
                line(1, true, Outcome::Won),
                line(2, false, Outcome::Defeated),
            ],
            timeline: None,
            ended_at: Some(1_765_000_000),
        }
    }

    #[test]
    fn a_final_missile_can_leave_defeats_but_no_winner_or_unfinished_seat() {
        let mut report = report();
        report.players[1].outcome = Outcome::Draw;
        assert!(report.validate().is_err());
        report.players[0].outcome = Outcome::Draw;
        assert!(report.validate().is_ok());
        report.decided = false;
        assert!(report.validate().is_err());
        report.decided = true;
        report.players[0].outcome = Outcome::Unfinished;
        assert!(report.validate().is_err());
        report.players[0].outcome = Outcome::Defeated;
        assert!(report.validate().is_ok());
        report.players[0].resigned = true;
        assert!(report.validate().is_ok());
        report.players[1].defeated_at = Some(540);
        assert!(report.validate().is_err());
        report.players[1].outcome = Outcome::Defeated;
        assert!(report.validate().is_ok());
    }

    #[test]
    fn a_report_the_game_could_have_made_is_taken() {
        let report = report();
        assert_eq!(report.validate(), Ok(()));
        let json = serde_json::to_string(&report).unwrap();
        assert!(json.len() < MAX_SINGLE_BYTES);
        assert!(!json.contains("opening"));
        let back: SingleReport = serde_json::from_str(&json).unwrap();
        assert_eq!(back, report);

        let mut undecided = report.clone();
        undecided.decided = false;
        undecided.players[0].outcome = Outcome::Unfinished;
        undecided.players[1].outcome = Outcome::Unfinished;
        assert_eq!(undecided.validate(), Ok(()));
    }

    #[test]
    fn a_report_no_game_makes_is_turned_away() {
        let mut two_winners = report();
        two_winners.players[1].outcome = Outcome::Won;
        assert!(two_winners.validate().is_err());

        let mut two_humans = report();
        two_humans.players[1].human = true;
        assert!(two_humans.validate().is_err());

        let mut alone = report();
        alone.players.truncate(1);
        assert!(alone.validate().is_err());

        let mut twice = report();
        twice.players[1].player = 1;
        assert!(twice.validate().is_err());

        let mut unknown_map = report();
        unknown_map.map = "atlantis".to_owned();
        assert!(unknown_map.validate().is_err());

        let mut unknown_opening = report();
        unknown_opening.opening = "atlantis".to_owned();
        assert_eq!(
            unknown_opening.validate(),
            Err("an unknown opening".to_owned())
        );

        let mut long_name = report();
        long_name.players[0].name = "x".repeat(100);
        assert!(long_name.validate().is_err());
    }

    #[test]
    fn an_opening_is_kept_when_a_game_sends_one() {
        let mut with_opening = report();
        with_opening.opening = opening_label(Opening::Inland).to_owned();
        assert_eq!(with_opening.validate(), Ok(()));
        let json = serde_json::to_string(&with_opening).unwrap();
        assert!(json.contains("\"opening\":\"inland\""));
        let back: SingleReport = serde_json::from_str(&json).unwrap();
        assert_eq!(back, with_opening);
    }

    #[test]
    fn an_entry_or_report_without_an_opening_is_read() {
        let json = serde_json::to_string(&report()).unwrap();
        assert!(!json.contains("opening"));
        let back: SingleReport = serde_json::from_str(&json).unwrap();
        assert_eq!(back.opening, "");

        let json = r#"{
            "id": "00000000-0000-4000-8000-000000000001",
            "kind": "single",
            "started_at": 0,
            "seconds": 1,
            "map": "islands",
            "victory": "conquest",
            "difficulty": "hard",
            "outcome": "won",
            "empire": "british",
            "leader": "elizabeth",
            "rivals": [],
            "ending": "decided"
        }"#;
        let entry: Entry = serde_json::from_str(json).unwrap();
        assert_eq!(entry.opening, "");
        assert!(!serde_json::to_string(&entry).unwrap().contains("opening"));
    }
}
