//! Usage reports: what a copy of the game tells the server about how it is
//! played, so the game can be made better for the people playing it.
//!
//! These are not part of the wire protocol and [`crate::PROTOCOL_VERSION`]
//! does not cover them. A report is one small JSON object, which a game
//! POSTs to the server's [`EVENTS_PATH`] apart from any match. JSON, and
//! labels as plain text, so that a server reads what older and newer games
//! send alike: a field it doesn't know is passed over, and a label it
//! doesn't know is only a new row in a table.
//!
//! A report says nothing of who is playing. `install` is a random number a
//! copy of the game makes for itself and keeps with its settings, so that
//! two runs of one copy can be told to be one player's; switching reports
//! off in the settings throws it away.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Where a server takes reports, beside its other addresses.
pub const EVENTS_PATH: &str = "/events";

/// Short-lived check-ins go to a separate route so they never become
/// history, count as launches or affect the match protocol.
pub const PRESENCE_PATH: &str = "/presence";

/// The part of the game currently open, independent of match reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PresenceMode {
    Menu,
    Tutorial,
    Campaign,
    SinglePlayer,
    Multiplayer,
    Replay,
}

impl PresenceMode {
    pub fn key(self) -> &'static str {
        match self {
            Self::Menu => "menu",
            Self::Tutorial => "tutorial",
            Self::Campaign => "campaign",
            Self::SinglePlayer => "single_player",
            Self::Multiplayer => "multiplayer",
            Self::Replay => "replay",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Presence {
    /// The same random install and run IDs as usage reports. Each tab gets
    /// a separate run so closing one does not close the rest.
    pub install: String,
    pub session: String,
    pub platform: String,
    /// Earlier clients reported only whether the game was open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<PresenceMode>,
    /// Increases within the run, including when the browser restores a page.
    pub seq: u32,
    pub open: bool,
}

impl Presence {
    pub fn validate(&self) -> Result<(), Invalid> {
        if !is_hex(&self.install, INSTALL_LEN) {
            return Err(Invalid("install"));
        }
        if !is_hex(&self.session, SESSION_LEN) {
            return Err(Invalid("session"));
        }
        if !matches!(self.platform.as_str(), "web" | "native") {
            return Err(Invalid("platform"));
        }
        if self.seq == 0 {
            return Err(Invalid("seq"));
        }
        Ok(())
    }

    pub fn to_json(&self) -> String {
        let mut json = Json::default();
        json.text("install", &self.install);
        json.text("session", &self.session);
        json.text("platform", &self.platform);
        if let Some(mode) = self.mode {
            json.text("mode", mode.key());
        }
        json.number("seq", self.seq);
        json.flag("open", self.open);
        json.finish()
    }
}

/// Largest report a server reads, in bytes. A real one is a few hundred.
pub const MAX_REPORT_BYTES: usize = 2048;

/// Letters in an [`Report::install`] and a [`Report::session`], which are
/// lower-case hexadecimal.
pub const INSTALL_LEN: usize = 32;
pub const SESSION_LEN: usize = 16;

/// Letters in a [`Report::device_hash`]: SHA-256 as lower-case hexadecimal.
pub const DEVICE_HASH_LEN: usize = 64;

/// Most letters in a label, such as a map's or an empire's.
pub const MAX_LABEL: usize = 32;
/// Most letters in free text on a launch (a referrer, a GPU name).
pub const MAX_TEXT: usize = 96;
/// Most letters in a [`Event::ClientError`] message.
pub const MAX_ERROR_MESSAGE: usize = 200;
const MAX_VERSION: usize = 24;

/// One thing that happened in one copy of the game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    /// The copy of the game: [`INSTALL_LEN`] random hexadecimal digits.
    pub install: String,
    /// The run of the game: [`SESSION_LEN`] random hexadecimal digits, new
    /// every time it starts.
    pub session: String,
    /// The game's version, as in its `Cargo.toml`.
    pub version: String,
    /// What it runs on: `web`, `windows`, `macos`, `linux`.
    pub platform: String,
    /// SHA-256 of the copy's device key, as [`DEVICE_HASH_LEN`] hexadecimal
    /// digits. Older games send none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_hash: Option<String>,
    #[serde(flatten)]
    pub event: Event,
}

/// Stable bits in cumulative match samples. Never reuse a bit. A missing
/// sample is an older client, whereas zero means nothing was observed yet.
pub mod observed {
    pub const RUINS: u32 = 1 << 0;
    pub const SHELTER: u32 = 1 << 1;
    pub const CARAVAN: u32 = 1 << 2;
    pub const MERCHANT: u32 = 1 << 3;
    pub const SIGNATURE: u32 = 1 << 4;
    pub const MODERN_SIGNATURE: u32 = 1 << 5;
    pub const AIRCRAFT: u32 = 1 << 6;
    pub const SILO: u32 = 1 << 7;
    pub const LAUNCH: u32 = 1 << 8;
    pub const NUCLEAR_DRAW: u32 = 1 << 9;
    pub const SHIELD: u32 = 1 << 10;
    pub const FEDERATION: u32 = 1 << 11;
    pub const PROSPERITY: u32 = 1 << 12;
    pub const AUTOMATION: u32 = 1 << 13;
}

/// A milestone on the strategic map. No campaign identifier,
/// province, seed, save name or free text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CampaignAction {
    Setup,
    Historical,
    Shuffled,
    Resumed,
    FirstOrder,
    FirstOrderAfterResume,
    EndTurn,
    Recruit,
    Fortify,
    Improve,
    AutoDefense,
    Attack,
    Defense,
    Capture,
    CardEarned,
    CardBought,
    CardPlayed,
    WonderGained,
    Won,
    Lost,
}

impl CampaignAction {
    pub fn key(self) -> &'static str {
        match self {
            Self::Setup => "setup",
            Self::Historical => "historical",
            Self::Shuffled => "shuffled",
            Self::Resumed => "resumed",
            Self::FirstOrder => "first_order",
            Self::FirstOrderAfterResume => "first_order_after_resume",
            Self::EndTurn => "end_turn",
            Self::Recruit => "recruit",
            Self::Fortify => "fortify",
            Self::Improve => "improve",
            Self::AutoDefense => "auto_defense",
            Self::Attack => "attack",
            Self::Defense => "defense",
            Self::Capture => "capture",
            Self::CardEarned => "card_earned",
            Self::CardBought => "card_bought",
            Self::CardPlayed => "card_played",
            Self::WonderGained => "wonder_gained",
            Self::Won => "won",
            Self::Lost => "lost",
        }
    }
}

/// Only a committed player action can explain a "left" report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchExit {
    Menu,
    Desktop,
    Load,
    PartComplete,
}

impl MatchExit {
    fn key(self) -> &'static str {
        match self {
            Self::Menu => "menu",
            Self::Desktop => "desktop",
            Self::Load => "load",
            Self::PartComplete => "part_complete",
        }
    }
}

/// Outcome of a placement click at the client. Issued orders can still
/// fail in the simulation. Neither cursor movements nor positions travel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlacementOutcome {
    Issued,
    Occupied,
    NeedsResource,
    OutsideCity,
    OutsideBorders,
    Terrain,
    Requirements,
    Cost,
    QueueFull,
    Wall,
}

impl PlacementOutcome {
    pub fn key(self) -> &'static str {
        match self {
            Self::Issued => "issued",
            Self::Occupied => "occupied",
            Self::NeedsResource => "needs_resource",
            Self::OutsideCity => "outside_city",
            Self::OutsideBorders => "outside_borders",
            Self::Terrain => "terrain",
            Self::Requirements => "requirements",
            Self::Cost => "cost",
            Self::QueueFull => "queue_full",
            Self::Wall => "wall",
        }
    }
}

/// Cumulative since this player's match start. Only populated counters
/// are sent, saturating at 255 per outcome and building group.
pub type Attempts = BTreeMap<PlacementOutcome, u8>;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interactions {
    pub skipped_tutorial: bool,
    pub lumber_camp: Attempts,
    pub mine: Attempts,
    pub other: Attempts,
}

impl Interactions {
    pub fn groups(&self) -> [(&'static str, &Attempts); 3] {
        [
            ("lumber_camp", &self.lumber_camp),
            ("mine", &self.mine),
            ("other", &self.other),
        ]
    }
}

/// What happened. A match's reports share its `number`, which counts the
/// matches of the run from 1, so a server can put them together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event {
    /// The game started.
    Launch {
        /// Positive evidence of support, even if this installation never
        /// opens the map. Builds can share a version during rollout.
        #[serde(default, skip_serializing_if = "is_false")]
        campaign_discovery: bool,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        referrer: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        utm_source: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        utm_campaign: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        gpu: String,
        #[serde(default, skip_serializing_if = "is_zero_u16")]
        viewport_w: u16,
        #[serde(default, skip_serializing_if = "is_zero_u16")]
        viewport_h: u16,
        #[serde(default, skip_serializing_if = "is_zero_u16")]
        dpr_x100: u16,
        #[serde(default, skip_serializing_if = "is_zero_u8")]
        cores: u8,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        render_scale: String,
    },
    /// A match began, or a saved one was carried on.
    MatchStart {
        number: u32,
        /// `skirmish`, `tutorial`, `loaded` (a saved match) or
        /// `campaign` (a Conquest battle) or `multiplayer`.
        mode: String,
        map: String,
        /// Computer opponents.
        opponents: u8,
        /// Human players, this one included.
        humans: u8,
        difficulty: String,
        /// How the match is won.
        victory: String,
        /// The player's own empire and leader; empty with none.
        empire: String,
        leader: String,
        /// Whether buildings have requirements, and the match goals.
        requirements: bool,
        goals: bool,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        opening: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        match_id: String,
        #[serde(default, skip_serializing_if = "is_false")]
        quick_battle: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rules: Option<shared::MatchRules>,
    },
    /// A match is still being played.
    MatchProgress {
        number: u32,
        /// Seconds this player has spent in the match in this run, pauses
        /// left out.
        played: u32,
        /// Seconds on the match's own clock.
        clock: u32,
        /// The player's age, counted from 1.
        age: u8,
        /// Frames a second since the last report, to the nearest; 0 when
        /// there is nothing to go by.
        fps: u16,
        #[serde(default, skip_serializing_if = "is_zero_u16")]
        render_scale_x100: u16,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        observed: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        interactions: Option<Interactions>,
    },
    /// A match ended or the player left it.
    MatchEnd {
        number: u32,
        /// `won`, `lost`, `draw` or `left`.
        result: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exit: Option<MatchExit>,
        played: u32,
        clock: u32,
        age: u8,
        fps: u16,
        #[serde(default, skip_serializing_if = "is_false")]
        console: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        resigned: bool,
        #[serde(default, skip_serializing_if = "is_zero_u16")]
        render_scale_x100: u16,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        observed: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        interactions: Option<Interactions>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        match_id: String,
        /// The actual winning condition in a decided Classic match.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        classic_win: String,
    },
    /// A strategic milestone, including turns with no real-time battle.
    Campaign {
        action: CampaignAction,
        /// Setup has no turn. All strategic actions are one-based.
        #[serde(default, skip_serializing_if = "is_zero_u32")]
        turn: u32,
        /// A campaign may span the start of the reporting window or
        /// arrive without its launch.
        #[serde(default, skip_serializing_if = "is_false")]
        campaign_discovery: bool,
    },
    /// The tutorial's player got past a step: `step` of `of` are done,
    /// except the first `skipped`, for a match started from a later part.
    TutorialStep {
        /// The same one-based match number as MatchStart in this session.
        /// Earlier clients reported steps without a match number.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        number: Option<u32>,
        step: u8,
        of: u8,
        #[serde(default, skip_serializing_if = "is_zero_u8")]
        skipped: u8,
    },
    /// The lobby was listed, joined, left, or otherwise used.
    Lobby {
        action: String,
        #[serde(default, skip_serializing_if = "is_zero_u16")]
        public_lobbies: u16,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        detail: String,
    },
    /// Something went wrong in this copy of the game.
    ClientError {
        source: String,
        message: String,
        /// A build-local code and source coordinates. Never the panic payload or path.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        site: Option<String>,
        /// Only a fatal error while this run had an active match.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        number: Option<u32>,
    },
}

/// Why a server turns a report away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Invalid(pub &'static str);

impl std::fmt::Display for Invalid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "not a report: {}", self.0)
    }
}

impl std::error::Error for Invalid {}

/// The longest match a report may tell of, in seconds: a month. Past it
/// the number is somebody's invention.
const MAX_SECONDS: u32 = 31 * 24 * 60 * 60;

fn is_zero_u32(value: &u32) -> bool {
    *value == 0
}

fn is_zero_u16(value: &u16) -> bool {
    *value == 0
}

fn is_zero_u8(value: &u8) -> bool {
    *value == 0
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl Report {
    /// Whether this is something a game would send: ids of the right
    /// shape, labels of a few plain letters, numbers within reason. What a
    /// label says is not checked, so a newer game's new map is let in.
    pub fn validate(&self) -> Result<(), Invalid> {
        if !is_hex(&self.install, INSTALL_LEN) {
            return Err(Invalid("install"));
        }
        if !is_hex(&self.session, SESSION_LEN) {
            return Err(Invalid("session"));
        }
        let version_letter = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+');
        if self.version.is_empty()
            || self.version.len() > MAX_VERSION
            || !self.version.chars().all(version_letter)
        {
            return Err(Invalid("version"));
        }
        if !is_label(&self.platform) || self.platform.is_empty() {
            return Err(Invalid("platform"));
        }
        if let Some(hash) = &self.device_hash {
            if !is_hex(hash, DEVICE_HASH_LEN) {
                return Err(Invalid("device_hash"));
            }
        }
        self.event.validate()
    }

    /// The report as JSON, as [`Report`]'s `Deserialize` reads it. Written
    /// by hand so that a game needs no JSON library to send one.
    pub fn to_json(&self) -> String {
        let mut json = Json::default();
        json.text("install", &self.install);
        json.text("session", &self.session);
        json.text("version", &self.version);
        json.text("platform", &self.platform);
        if let Some(hash) = &self.device_hash {
            json.text("device_hash", hash);
        }
        json.text("kind", self.event.kind());
        match &self.event {
            Event::Launch {
                campaign_discovery,
                referrer,
                utm_source,
                utm_campaign,
                gpu,
                viewport_w,
                viewport_h,
                dpr_x100,
                cores,
                render_scale,
            } => {
                json.flag_true("campaign_discovery", *campaign_discovery);
                json.text_nonempty("referrer", referrer);
                json.text_nonempty("utm_source", utm_source);
                json.text_nonempty("utm_campaign", utm_campaign);
                json.text_nonempty("gpu", gpu);
                json.number_nonzero("viewport_w", u32::from(*viewport_w));
                json.number_nonzero("viewport_h", u32::from(*viewport_h));
                json.number_nonzero("dpr_x100", u32::from(*dpr_x100));
                json.number_nonzero("cores", u32::from(*cores));
                json.text_nonempty("render_scale", render_scale);
            }
            Event::MatchStart {
                number,
                mode,
                map,
                opponents,
                humans,
                difficulty,
                victory,
                empire,
                leader,
                requirements,
                goals,
                opening,
                match_id,
                quick_battle,
                rules,
            } => {
                json.number("number", *number);
                json.text("mode", mode);
                json.text("map", map);
                json.number("opponents", u32::from(*opponents));
                json.number("humans", u32::from(*humans));
                json.text("difficulty", difficulty);
                json.text("victory", victory);
                json.text("empire", empire);
                json.text("leader", leader);
                json.flag("requirements", *requirements);
                json.flag("goals", *goals);
                json.text_nonempty("opening", opening);
                json.text_nonempty("match_id", match_id);
                json.flag_true("quick_battle", *quick_battle);
                if let Some(rules) = rules {
                    let mut nested = Json::default();
                    nested.number("start_age", u32::from(rules.start_age));
                    nested.number("final_age", u32::from(rules.final_age));
                    nested.text(
                        "stock",
                        match rules.stock {
                            shared::StartingStock::Standard => "Standard",
                            shared::StartingStock::Stocked => "Stocked",
                            shared::StartingStock::Rich => "Rich",
                        },
                    );
                    nested.text(
                        "peace",
                        match rules.peace {
                            shared::Peace::Off => "Off",
                            shared::Peace::FiveMinutes => "FiveMinutes",
                            shared::Peace::TenMinutes => "TenMinutes",
                        },
                    );
                    nested.flag("fast_economy", rules.fast_economy);
                    json.key("rules");
                    json.0.push_str(&nested.finish());
                }
            }
            Event::MatchProgress {
                number,
                played,
                clock,
                age,
                fps,
                observed,
                interactions,
                render_scale_x100,
            } => {
                json.number("number", *number);
                json.number("played", *played);
                json.number("clock", *clock);
                json.number("age", u32::from(*age));
                json.number("fps", u32::from(*fps));
                json.number_nonzero("render_scale_x100", u32::from(*render_scale_x100));
                json.interactions(interactions);
                if let Some(bits) = observed {
                    json.number("observed", *bits);
                }
            }
            Event::MatchEnd {
                number,
                result,
                exit,
                played,
                clock,
                age,
                fps,
                console,
                resigned,
                observed,
                interactions,
                render_scale_x100,
                match_id,
                classic_win,
            } => {
                json.text_nonempty("classic_win", classic_win);
                json.number("number", *number);
                json.text("result", result);
                if let Some(exit) = exit {
                    json.text("exit", exit.key());
                }
                json.number("played", *played);
                json.number("clock", *clock);
                json.number("age", u32::from(*age));
                json.number("fps", u32::from(*fps));
                json.flag_true("console", *console);
                json.flag_true("resigned", *resigned);
                json.number_nonzero("render_scale_x100", u32::from(*render_scale_x100));
                json.interactions(interactions);
                if let Some(bits) = observed {
                    json.number("observed", *bits);
                }
                json.text_nonempty("match_id", match_id);
            }
            Event::Campaign {
                action,
                turn,
                campaign_discovery,
            } => {
                json.text("action", action.key());
                json.number_nonzero("turn", *turn);
                json.flag_true("campaign_discovery", *campaign_discovery);
            }
            Event::TutorialStep {
                number,
                step,
                of,
                skipped,
            } => {
                if let Some(number) = number {
                    json.number("number", *number);
                }
                json.number("step", u32::from(*step));
                json.number("of", u32::from(*of));
                json.number_nonzero("skipped", u32::from(*skipped));
            }
            Event::Lobby {
                action,
                public_lobbies,
                detail,
            } => {
                json.text("action", action);
                json.number_nonzero("public_lobbies", u32::from(*public_lobbies));
                json.text_nonempty("detail", detail);
            }
            Event::ClientError {
                source,
                message,
                number,
                site,
            } => {
                if let Some(number) = number {
                    json.number("number", *number);
                }
                json.text("source", source);
                json.text("message", message);
                if let Some(site) = site {
                    json.text("site", site);
                }
            }
        }
        json.finish()
    }
}

impl Event {
    /// A launch with nothing extra said of it: what older games send.
    pub fn launch_plain() -> Self {
        Event::Launch {
            campaign_discovery: false,
            referrer: String::new(),
            utm_source: String::new(),
            utm_campaign: String::new(),
            gpu: String::new(),
            viewport_w: 0,
            viewport_h: 0,
            dpr_x100: 0,
            cores: 0,
            render_scale: String::new(),
        }
    }

    /// The event's name in a report's `kind`.
    pub fn kind(&self) -> &'static str {
        match self {
            Event::Launch { .. } => "launch",
            Event::MatchStart { .. } => "match_start",
            Event::MatchProgress { .. } => "match_progress",
            Event::MatchEnd { .. } => "match_end",
            Event::Campaign { .. } => "campaign",
            Event::TutorialStep { .. } => "tutorial_step",
            Event::Lobby { .. } => "lobby",
            Event::ClientError { .. } => "client_error",
        }
    }

    fn validate(&self) -> Result<(), Invalid> {
        match self {
            Event::MatchProgress {
                number,
                interactions: Some(sample),
                ..
            }
            | Event::MatchEnd {
                number,
                interactions: Some(sample),
                ..
            } => {
                if *number == 0
                    || sample.lumber_camp.contains_key(&PlacementOutcome::Wall)
                    || sample.mine.contains_key(&PlacementOutcome::Wall)
                    || sample
                        .groups()
                        .iter()
                        .any(|(_, group)| group.values().any(|&count| count == 0))
                {
                    return Err(Invalid("interactions"));
                }
            }
            _ => {}
        }
        let labels: &[(&'static str, &String)] = match self {
            Event::Launch { render_scale, .. } => &[("render_scale", render_scale)],
            Event::MatchProgress { .. } | Event::Campaign { .. } | Event::TutorialStep { .. } => {
                &[]
            }
            Event::MatchStart {
                mode,
                map,
                difficulty,
                victory,
                empire,
                leader,
                opening,
                ..
            } => &[
                ("mode", mode),
                ("map", map),
                ("difficulty", difficulty),
                ("victory", victory),
                ("empire", empire),
                ("leader", leader),
                ("opening", opening),
            ],
            Event::MatchEnd { result, .. } => &[("result", result)],
            Event::Lobby { action, detail, .. } => &[("action", action), ("detail", detail)],
            Event::ClientError { source, .. } => &[("source", source)],
        };
        if let Some((name, _)) = labels.iter().find(|(_, label)| !is_label(label)) {
            return Err(Invalid(name));
        }
        match self {
            Event::Launch {
                referrer,
                utm_source,
                utm_campaign,
                gpu,
                viewport_w,
                viewport_h,
                dpr_x100,
                ..
            } => {
                if !is_clean_text(referrer, MAX_TEXT) {
                    return Err(Invalid("referrer"));
                }
                if !is_clean_text(utm_source, 48) {
                    return Err(Invalid("utm_source"));
                }
                if !is_clean_text(utm_campaign, 48) {
                    return Err(Invalid("utm_campaign"));
                }
                if !is_clean_text(gpu, MAX_TEXT) {
                    return Err(Invalid("gpu"));
                }
                if *viewport_w > 16384 || *viewport_h > 16384 {
                    return Err(Invalid("viewport"));
                }
                if *dpr_x100 > 1000 {
                    return Err(Invalid("dpr_x100"));
                }
                Ok(())
            }
            Event::MatchStart {
                opponents,
                humans,
                rules,
                match_id,
                ..
            } => {
                if rules.is_some_and(|r| r.validate(shared::VictoryCondition::Capital).is_err()) {
                    return Err(Invalid("rules"));
                }
                if *opponents > 64 || *humans > 64 {
                    return Err(Invalid("players"));
                }
                check_match_id(match_id)
            }
            Event::MatchProgress {
                played,
                clock,
                age,
                fps,
                render_scale_x100,
                ..
            } => {
                check_match_clock(*played, *clock, *age, *fps)?;
                check_render_scale_x100(*render_scale_x100)
            }
            Event::MatchEnd {
                played,
                clock,
                age,
                fps,
                render_scale_x100,
                match_id,
                classic_win,
                exit,
                interactions,
                number,
                result,
                resigned,
                ..
            } => {
                if exit.is_some() && (result != "left" || *number == 0 || *resigned) {
                    return Err(Invalid("exit"));
                }
                if *exit == Some(MatchExit::PartComplete)
                    && interactions.as_ref().is_some_and(|s| s.skipped_tutorial)
                {
                    return Err(Invalid("exit"));
                }
                if !matches!(
                    classic_win.as_str(),
                    "" | "capital" | "territory" | "wonders"
                ) {
                    return Err(Invalid("classic_win"));
                }
                check_match_clock(*played, *clock, *age, *fps)?;
                check_render_scale_x100(*render_scale_x100)?;
                check_match_id(match_id)
            }
            Event::Campaign {
                action,
                turn,
                campaign_discovery,
            } => {
                use CampaignAction::*;
                if (*turn == 0) != (*action == Setup) {
                    return Err(Invalid("turn"));
                }
                if matches!(action, Setup | FirstOrder | FirstOrderAfterResume)
                    && !campaign_discovery
                {
                    return Err(Invalid("campaign_discovery"));
                }
                Ok(())
            }
            Event::TutorialStep {
                number,
                step,
                of,
                skipped,
            } => {
                if *number == Some(0) {
                    return Err(Invalid("number"));
                }
                // One that got past nothing has nothing to report.
                if *step > *of || *of > 64 || (*skipped > 0 && *skipped >= *step) {
                    return Err(Invalid("step"));
                }
                Ok(())
            }
            Event::Lobby { action, .. } => {
                if action.is_empty() {
                    return Err(Invalid("action"));
                }
                Ok(())
            }
            Event::ClientError {
                source,
                message,
                number,
                site,
            } => {
                if let Some(n) = number {
                    // Linked fatal reports carry no runtime/exception text.
                    if *n == 0
                        || !matches!(
                            (source.as_str(), message.as_str()),
                            ("panic", "Rust panic")
                                | ("fatal", "The game stopped")
                                | ("graphics", "The graphics failed")
                        )
                    {
                        return Err(Invalid("number"));
                    }
                }
                if let Some(site) = site {
                    if !matches!(source.as_str(), "panic" | "teardown")
                        || message != "Rust panic"
                        || !valid_panic_site(site)
                    {
                        return Err(Invalid("site"));
                    }
                }
                if source.is_empty() {
                    return Err(Invalid("source"));
                }
                if message.is_empty() || !is_clean_text(message, MAX_ERROR_MESSAGE) {
                    return Err(Invalid("message"));
                }
                Ok(())
            }
        }
    }
}

fn check_match_id(match_id: &str) -> Result<(), Invalid> {
    if match_id.is_empty() || crate::history::MatchId::parse(match_id).is_some() {
        Ok(())
    } else {
        Err(Invalid("match_id"))
    }
}

fn check_match_clock(played: u32, clock: u32, age: u8, fps: u16) -> Result<(), Invalid> {
    if played > MAX_SECONDS || clock > MAX_SECONDS {
        return Err(Invalid("seconds"));
    }
    if age > 64 {
        return Err(Invalid("age"));
    }
    if fps > 2000 {
        return Err(Invalid("fps"));
    }
    Ok(())
}

fn check_render_scale_x100(value: u16) -> Result<(), Invalid> {
    if value > 1000 {
        Err(Invalid("render_scale_x100"))
    } else {
        Ok(())
    }
}

/// `text` as a label a report can carry: lower case, anything that isn't a
/// letter, a digit or a dash as an underscore, and no longer than
/// [`MAX_LABEL`]. So an id from the game's data goes in whatever it holds.
pub fn label(text: &str) -> String {
    text.chars()
        .take(MAX_LABEL)
        .map(|c| match c.to_ascii_lowercase() {
            c if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' => c,
            _ => '_',
        })
        .collect()
}

/// Whether `text` is what [`label`] makes: it may be empty.
fn is_label(text: &str) -> bool {
    text.len() <= MAX_LABEL
        && text
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_'))
}

// Only these fixed labels or a numeric file code followed by a line and column.
// This also bounds the length of the extra text in the dashboard.
fn valid_panic_site(site: &str) -> bool {
    let Some((file, coordinates)) = site.split_once(':') else {
        return false;
    };
    let Some((line, column)) = coordinates.split_once(':') else {
        return false;
    };
    let positive = |n: &str| {
        n.len() <= 10
            && n.bytes().all(|b| b.is_ascii_digit())
            && n.parse::<u32>().is_ok_and(|v| v > 0)
    };
    (file == "winit-web" || is_hex(file, 8)) && positive(line) && positive(column)
}

fn is_hex(text: &str, len: usize) -> bool {
    text.len() == len
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

/// Trim, replace control characters with spaces, collapse whitespace, and
/// keep at most `max_chars`.
pub fn clean_text(text: &str, max_chars: usize) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out: String = collapsed.chars().take(max_chars).collect();
    while out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Whether `text` is free of control characters and no longer than
/// `max_chars`. It may be empty.
pub fn is_clean_text(text: &str, max_chars: usize) -> bool {
    text.chars().count() <= max_chars && text.chars().all(|c| !c.is_control())
}

/// A flat JSON object being written.
#[derive(Default)]
struct Json(String);

impl Json {
    fn key(&mut self, key: &str) {
        self.0.push(if self.0.is_empty() { '{' } else { ',' });
        self.0.push('"');
        self.0.push_str(key);
        self.0.push_str("\":");
    }

    fn text(&mut self, key: &str, value: &str) {
        self.key(key);
        self.0.push('"');
        for c in value.chars() {
            match c {
                '"' => self.0.push_str("\\\""),
                '\\' => self.0.push_str("\\\\"),
                c if u32::from(c) < 0x20 => {
                    self.0.push_str(&format!("\\u{:04x}", u32::from(c)));
                }
                c => self.0.push(c),
            }
        }
        self.0.push('"');
    }

    fn text_nonempty(&mut self, key: &str, value: &str) {
        if !value.is_empty() {
            self.text(key, value);
        }
    }

    fn number(&mut self, key: &str, value: u32) {
        self.key(key);
        self.0.push_str(&value.to_string());
    }

    fn number_nonzero(&mut self, key: &str, value: u32) {
        if value != 0 {
            self.number(key, value);
        }
    }

    fn flag(&mut self, key: &str, value: bool) {
        self.key(key);
        self.0.push_str(if value { "true" } else { "false" });
    }

    fn flag_true(&mut self, key: &str, value: bool) {
        if value {
            self.flag(key, value);
        }
    }

    fn interactions(&mut self, sample: &Option<Interactions>) {
        let Some(sample) = sample else { return };
        let mut nested = Json::default();
        nested.flag("skipped_tutorial", sample.skipped_tutorial);
        for (name, counts) in sample.groups() {
            let mut group = Json::default();
            for (outcome, count) in counts {
                group.number(outcome.key(), u32::from(*count));
            }
            nested.key(name);
            nested.0.push_str(&group.finish());
        }
        self.key("interactions");
        self.0.push_str(&nested.finish());
    }

    fn finish(mut self) -> String {
        if self.0.is_empty() {
            self.0.push('{');
        }
        self.0.push('}');
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presence_is_minimal_and_distinct_from_a_stored_event() {
        let mut ping = Presence {
            install: "a".repeat(INSTALL_LEN),
            session: "b".repeat(SESSION_LEN),
            platform: "native".into(),
            mode: None,
            seq: 1,
            open: true,
        };
        for platform in ["native", "web"] {
            ping.platform = platform.into();
            for open in [true, false] {
                ping.open = open;
                let json = ping.to_json();
                assert_eq!(ping.validate(), Ok(()));
                assert_eq!(serde_json::from_str::<Presence>(&json).unwrap(), ping);
                assert!(serde_json::from_str::<Report>(&json).is_err());
                let mut extra = serde_json::to_value(&ping).unwrap();
                extra["device_hash"] = DEVICE_HASH.into();
                assert!(serde_json::from_value::<Presence>(extra).is_err());
            }
        }
        ping.seq = 0;
        assert_eq!(ping.validate(), Err(Invalid("seq")));
        ping.platform = "desktop".into();
        assert_eq!(ping.validate(), Err(Invalid("platform")));
        ping.session.clear();
        assert_eq!(ping.validate(), Err(Invalid("session")));
        ping.install.replace_range(..1, "Z");
        assert_eq!(ping.validate(), Err(Invalid("install")));
    }

    #[test]
    fn presence_accepts_legacy_check_ins_and_only_known_mode_names() {
        let legacy = r#"{"install":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","session":"bbbbbbbbbbbbbbbb","platform":"web","seq":1,"open":true}"#;
        let mut ping: Presence = serde_json::from_str(legacy).unwrap();
        assert_eq!(ping.mode, None);
        assert_eq!(ping.validate(), Ok(()));
        assert_eq!(ping.to_json(), legacy);
        for mode in [
            PresenceMode::Menu,
            PresenceMode::Tutorial,
            PresenceMode::Campaign,
            PresenceMode::SinglePlayer,
            PresenceMode::Multiplayer,
            PresenceMode::Replay,
        ] {
            ping.mode = Some(mode);
            let json = ping.to_json();
            assert_eq!(serde_json::from_str::<Presence>(&json).unwrap(), ping);
            assert_eq!(serde_json::to_value(&ping).unwrap()["mode"], mode.key());
        }
        assert!(serde_json::from_str::<Presence>(
            &ping.to_json().replace("replay", "arbitrary_value")
        )
        .is_err());
    }

    const MATCH_ID: &str = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";
    const DEVICE_HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn report(event: Event) -> Report {
        Report {
            install: "0123456789abcdef0123456789abcdef".to_owned(),
            session: "fedcba9876543210".to_owned(),
            version: "0.6.0".to_owned(),
            platform: "web".to_owned(),
            device_hash: None,
            event,
        }
    }

    fn match_start(opening: &str, match_id: &str, quick_battle: bool) -> Event {
        Event::MatchStart {
            number: 2,
            mode: "skirmish".to_owned(),
            map: "east_west".to_owned(),
            opponents: 3,
            humans: 1,
            difficulty: "medium".to_owned(),
            victory: "capital".to_owned(),
            empire: "british".to_owned(),
            leader: "elizabeth".to_owned(),
            requirements: true,
            goals: false,
            opening: opening.to_owned(),
            match_id: match_id.to_owned(),
            quick_battle,
            rules: None,
        }
    }

    fn match_progress(render_scale_x100: u16) -> Event {
        Event::MatchProgress {
            number: 2,
            played: 300,
            clock: 1500,
            age: 3,
            fps: 58,
            observed: None,
            interactions: None,
            render_scale_x100,
        }
    }

    fn match_end(console: bool, resigned: bool, render_scale_x100: u16, match_id: &str) -> Event {
        Event::MatchEnd {
            number: 2,
            result: "won".to_owned(),
            exit: None,
            played: 2400,
            clock: 3600,
            age: 6,
            fps: 0,
            observed: None,
            interactions: None,
            classic_win: String::new(),
            console,
            resigned,
            render_scale_x100,
            match_id: match_id.to_owned(),
        }
    }

    fn every_event() -> Vec<Event> {
        vec![
            Event::launch_plain(),
            match_start("", "", false),
            match_progress(0),
            match_end(false, false, 0, ""),
            Event::TutorialStep {
                number: None,
                step: 4,
                of: 9,
                skipped: 0,
            },
            Event::TutorialStep {
                number: Some(2),
                step: 6,
                of: 9,
                skipped: 5,
            },
            Event::Launch {
                campaign_discovery: true,
                referrer: "https://example.com/play".to_owned(),
                utm_source: "newsletter".to_owned(),
                utm_campaign: "winter".to_owned(),
                gpu: "Apple M3".to_owned(),
                viewport_w: 1440,
                viewport_h: 900,
                dpr_x100: 200,
                cores: 8,
                render_scale: "high".to_owned(),
            },
            match_start("inland", MATCH_ID, true),
            match_progress(50),
            match_end(true, true, 75, MATCH_ID),
            Event::Lobby {
                action: "listed".to_owned(),
                public_lobbies: 3,
                detail: "open".to_owned(),
            },
            Event::Lobby {
                action: "joined".to_owned(),
                public_lobbies: 0,
                detail: String::new(),
            },
            Event::Campaign {
                action: CampaignAction::AutoDefense,
                turn: 12,
                campaign_discovery: false,
            },
            Event::ClientError {
                site: None,
                number: None,
                source: "wasm".to_owned(),
                message: "out of memory".to_owned(),
            },
        ]
    }

    #[test]
    fn gameplay_samples_round_trip_even_when_no_feature_was_seen() {
        let mut start = match_start("random", MATCH_ID, false);
        let mut progress = match_progress(100);
        let mut end = match_end(false, false, 100, MATCH_ID);
        if let Event::MatchStart { rules, victory, .. } = &mut start {
            *rules = Some(shared::MatchRules {
                start_age: 3,
                final_age: 6,
                stock: shared::StartingStock::Stocked,
                fast_economy: true,
                peace: shared::Peace::TenMinutes,
            });
            *victory = "classic".into();
        }
        if let Event::MatchProgress { observed, .. } = &mut progress {
            *observed = Some(0);
        }
        if let Event::MatchEnd {
            observed,
            classic_win,
            ..
        } = &mut end
        {
            *observed = Some(observed::LAUNCH | observed::SHIELD);
            *classic_win = "territory".into();
        }
        for event in [&start, &progress, &end] {
            round_trip(&report(event.clone()));
        }
        if let Event::MatchStart { rules: Some(r), .. } = &mut start {
            r.start_age = 7;
        }
        assert_eq!(start.validate(), Err(Invalid("rules")));
        if let Event::MatchEnd { classic_win, .. } = &mut end {
            *classic_win = "other".into();
        }
        assert_eq!(end.validate(), Err(Invalid("classic_win")));
        let campaign = Event::Campaign {
            action: CampaignAction::Historical,
            turn: 0,
            campaign_discovery: false,
        };
        assert_eq!(campaign.validate(), Err(Invalid("turn")));
        let bad = report(campaign)
            .to_json()
            .replace("historical", "typed text");
        assert!(serde_json::from_str::<Report>(&bad).is_err());
    }

    #[test]
    fn discovery_distinguishes_setup_from_turns_and_legacy_reports() {
        use CampaignAction::*;
        let campaign = |action, turn, campaign_discovery| Event::Campaign {
            action,
            turn,
            campaign_discovery,
        };
        for (action, turn) in [(Setup, 0), (FirstOrder, 1), (FirstOrderAfterResume, 7)] {
            let new = report(campaign(action, turn, true));
            round_trip(&new);
            assert_eq!(new.to_json().contains("\"turn\""), action != Setup);
            assert_eq!(
                campaign(action, turn, false).validate(),
                Err(Invalid("campaign_discovery"))
            );
        }
        assert_eq!(campaign(Setup, 1, true).validate(), Err(Invalid("turn")));
        assert_eq!(
            campaign(FirstOrder, 0, true).validate(),
            Err(Invalid("turn"))
        );
        for action in [Historical, Shuffled, Resumed, Attack] {
            let legacy = report(campaign(action, 1, false));
            assert!(!legacy.to_json().contains("campaign_discovery"));
            round_trip(&legacy);
            round_trip(&report(campaign(action, 1, true)));
        }
    }

    fn round_trip(report: &Report) {
        let json = report.to_json();
        assert!(json.len() <= MAX_REPORT_BYTES, "{json}");
        let read: Report = serde_json::from_str(&json).expect(&json);
        assert_eq!(read, *report);
        let by_hand: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(by_hand, serde_json::to_value(report).unwrap(), "{json}");
        assert_eq!(by_hand["kind"], report.event.kind());
        assert_eq!(report.validate(), Ok(()));
    }

    #[test]
    fn the_json_written_by_hand_is_what_serde_reads_and_writes() {
        for event in every_event() {
            round_trip(&report(event));
        }
        let mut with_hash = report(Event::launch_plain());
        with_hash.device_hash = Some(DEVICE_HASH.to_owned());
        round_trip(&with_hash);
        let mut full = report(match_start("waterside", MATCH_ID, true));
        full.device_hash = Some(DEVICE_HASH.to_owned());
        round_trip(&full);
    }

    #[test]
    fn interactions_and_exits_are_bounded_and_optional() {
        use PlacementOutcome::*;
        let counts: Attempts = [
            Issued,
            Occupied,
            NeedsResource,
            OutsideCity,
            OutsideBorders,
            Terrain,
            Requirements,
            Cost,
            QueueFull,
        ]
        .into_iter()
        .map(|key| (key, u8::MAX))
        .collect();
        let mut sample = Interactions {
            skipped_tutorial: false,
            lumber_camp: counts.clone(),
            mine: counts.clone(),
            other: counts,
        };
        sample.other.insert(Wall, u8::MAX);
        let mut end = report(match_end(true, false, 100, MATCH_ID));
        end.device_hash = Some(DEVICE_HASH.to_owned());
        for why in [
            MatchExit::Menu,
            MatchExit::Desktop,
            MatchExit::Load,
            MatchExit::PartComplete,
        ] {
            if let Event::MatchEnd {
                exit,
                result,
                interactions,
                ..
            } = &mut end.event
            {
                *exit = Some(why);
                *result = "left".into();
                *interactions = Some(sample.clone());
            }
            round_trip(&end);
        }
        for (key, unknown) in [
            ("part_complete", "other"),
            ("lumber_camp", "player_text"),
            ("needs_resource", "other_reason"),
            ("255", "256"),
        ] {
            assert!(serde_json::from_str::<Report>(&end.to_json().replace(key, unknown)).is_err());
        }
        if let Event::MatchEnd { result, .. } = &mut end.event {
            *result = "draw".into();
        }
        assert_eq!(end.validate(), Err(Invalid("exit")));
        sample.skipped_tutorial = true;
        let mut progress = report(match_progress(100));
        if let Event::MatchProgress { interactions, .. } = &mut progress.event {
            *interactions = Some(sample);
        }
        round_trip(&progress);
        let invalid: Report =
            serde_json::from_str(&progress.to_json().replace(":255", ":0")).unwrap();
        assert_eq!(invalid.validate(), Err(Invalid("interactions")));
        let mut panic = report(Event::ClientError {
            site: None,
            number: Some(2),
            source: "panic".into(),
            message: "Rust panic".into(),
        });
        round_trip(&panic);
        let bad: Report =
            serde_json::from_str(&panic.to_json().replace("Rust panic", "typed text")).unwrap();
        assert_eq!(bad.validate(), Err(Invalid("number")));
        if let Event::ClientError { source, .. } = &mut panic.event {
            *source = "ws_error".into();
        }
        assert_eq!(panic.validate(), Err(Invalid("number")));
    }

    #[test]
    fn panic_sites_are_bounded_and_never_expose_an_exception_or_a_path() {
        let with_site = |site: &str, source: &str, number| {
            report(Event::ClientError {
                source: source.into(),
                number,
                site: Some(site.into()),
                message: "Rust panic".into(),
            })
        };
        round_trip(&with_site("winit-web:683:69", "panic", Some(1)));
        round_trip(&with_site("1abcde00:5:13", "teardown", None));
        for bad in [
            "",
            "src/file.rs:42:4",
            "12345678:1:3:foo",
            "12345678:0:4",
            "winit-web:-1:2",
            "winit-web:4294967296:1",
        ] {
            assert_eq!(
                with_site(bad, "panic", Some(1)).validate(),
                Err(Invalid("site"))
            );
        }
        assert_eq!(
            with_site("winit-web:1:2", "page", None).validate(),
            Err(Invalid("site"))
        );
        assert_eq!(
            with_site("winit-web:1:2", "teardown", Some(1)).validate(),
            Err(Invalid("number"))
        );
    }

    #[test]
    fn older_reports_are_read() {
        let launch = r#"{"install":"0123456789abcdef0123456789abcdef","session":"fedcba9876543210","version":"0.6.0","platform":"web","kind":"launch"}"#;
        let read: Report = serde_json::from_str(launch).unwrap();
        assert_eq!(read, report(Event::launch_plain()));
        assert_eq!(read.validate(), Ok(()));

        let start = r#"{"install":"0123456789abcdef0123456789abcdef","session":"fedcba9876543210","version":"0.6.0","platform":"web","kind":"match_start","number":2,"mode":"skirmish","map":"east_west","opponents":3,"humans":1,"difficulty":"medium","victory":"capital","empire":"british","leader":"elizabeth","requirements":true,"goals":false}"#;
        let read: Report = serde_json::from_str(start).unwrap();
        assert_eq!(read, report(match_start("", "", false)));

        let progress = r#"{"install":"0123456789abcdef0123456789abcdef","session":"fedcba9876543210","version":"0.6.0","platform":"web","kind":"match_progress","number":2,"played":300,"clock":1500,"age":3,"fps":58}"#;
        let read: Report = serde_json::from_str(progress).unwrap();
        assert_eq!(read, report(match_progress(0)));

        let end = r#"{"install":"0123456789abcdef0123456789abcdef","session":"fedcba9876543210","version":"0.6.0","platform":"web","kind":"match_end","number":2,"result":"won","played":2400,"clock":3600,"age":6,"fps":0}"#;
        let read: Report = serde_json::from_str(end).unwrap();
        assert_eq!(read, report(match_end(false, false, 0, "")));
    }

    #[test]
    fn text_is_escaped_whatever_it_holds() {
        let mut odd = report(Event::launch_plain());
        odd.platform = "a\"b\\c\nd\u{1}é".to_owned();
        let read: Report = serde_json::from_str(&odd.to_json()).unwrap();
        assert_eq!(read, odd);
    }

    #[test]
    fn a_field_a_server_does_not_know_is_passed_over() {
        let json = report(Event::launch_plain()).to_json().replace(
            "\"kind\"",
            "\"from_a_newer_game\":[1,{\"a\":null}],\"kind\"",
        );
        let read: Report = serde_json::from_str(&json).expect(&json);
        assert_eq!(read, report(Event::launch_plain()));
        // But not a kind it doesn't know.
        let other = json.replace("launch", "something_new");
        assert!(serde_json::from_str::<Report>(&other).is_err());
    }

    #[test]
    fn ids_must_have_their_shape() {
        let good = report(Event::launch_plain());
        for install in [
            "",
            "0123",
            "0123456789ABCDEF0123456789ABCDEF",
            "g123456789abcdef0123456789abcdef",
        ] {
            let mut bad = good.clone();
            bad.install = install.to_owned();
            assert_eq!(bad.validate(), Err(Invalid("install")), "{install}");
        }
        let mut bad = good.clone();
        bad.session = "short".to_owned();
        assert_eq!(bad.validate(), Err(Invalid("session")));
        let mut bad = good.clone();
        bad.version = "<script>".to_owned();
        assert_eq!(bad.validate(), Err(Invalid("version")));
        let mut bad = good;
        bad.platform = String::new();
        assert_eq!(bad.validate(), Err(Invalid("platform")));
    }

    #[test]
    fn labels_and_numbers_must_be_within_reason() {
        let mut events = every_event();
        if let Event::MatchStart { map, .. } = &mut events[1] {
            *map = "<b>east</b>".to_owned();
        }
        assert_eq!(report(events[1].clone()).validate(), Err(Invalid("map")));
        if let Event::MatchProgress { played, .. } = &mut events[2] {
            *played = u32::MAX;
        }
        assert_eq!(
            report(events[2].clone()).validate(),
            Err(Invalid("seconds"))
        );
        if let Event::MatchEnd { result, .. } = &mut events[3] {
            *result = "x".repeat(MAX_LABEL + 1);
        }
        assert_eq!(report(events[3].clone()).validate(), Err(Invalid("result")));
        assert_eq!(
            report(Event::TutorialStep {
                number: Some(0),
                step: 1,
                of: 26,
                skipped: 0,
            })
            .validate(),
            Err(Invalid("number"))
        );
        for (step, of, skipped) in [(5, 4, 0), (3, 9, 3), (3, 9, 8)] {
            assert_eq!(
                report(Event::TutorialStep {
                    number: None,
                    step,
                    of,
                    skipped,
                })
                .validate(),
                Err(Invalid("step")),
                "{step} of {of}, {skipped} skipped"
            );
        }
    }

    #[test]
    fn new_fields_must_have_their_shape() {
        let mut bad_hash = report(Event::launch_plain());
        bad_hash.device_hash = Some("nope".to_owned());
        assert_eq!(bad_hash.validate(), Err(Invalid("device_hash")));
        bad_hash.device_hash = Some(DEVICE_HASH.to_ascii_uppercase());
        assert_eq!(bad_hash.validate(), Err(Invalid("device_hash")));
        bad_hash.device_hash = Some(DEVICE_HASH[..63].to_owned());
        assert_eq!(bad_hash.validate(), Err(Invalid("device_hash")));

        let mut bad_start = report(match_start("", "not-a-uuid", false));
        assert_eq!(bad_start.validate(), Err(Invalid("match_id")));
        if let Event::MatchStart { match_id, .. } = &mut bad_start.event {
            *match_id = "g".repeat(36);
        }
        assert_eq!(bad_start.validate(), Err(Invalid("match_id")));

        let bad_end = report(match_end(false, false, 0, "abc"));
        assert_eq!(bad_end.validate(), Err(Invalid("match_id")));

        let mut long_gpu = report(Event::launch_plain());
        if let Event::Launch { gpu, .. } = &mut long_gpu.event {
            *gpu = "x".repeat(MAX_TEXT + 1);
        }
        assert_eq!(long_gpu.validate(), Err(Invalid("gpu")));

        let long_message = Event::ClientError {
            site: None,
            number: None,
            source: "wasm".to_owned(),
            message: "x".repeat(MAX_ERROR_MESSAGE + 1),
        };
        assert_eq!(report(long_message).validate(), Err(Invalid("message")));

        let control = Event::ClientError {
            site: None,
            number: None,
            source: "wasm".to_owned(),
            message: "out\nof memory".to_owned(),
        };
        assert_eq!(report(control).validate(), Err(Invalid("message")));
        let tab = Event::ClientError {
            site: None,
            number: None,
            source: "wasm".to_owned(),
            message: "out\tof memory".to_owned(),
        };
        assert_eq!(report(tab).validate(), Err(Invalid("message")));
    }

    #[test]
    fn a_label_is_made_of_whatever_text_there_is() {
        assert_eq!(label("East-West"), "east-west");
        assert_eq!(label("Élan vital!"), "_lan_vital_");
        assert_eq!(label(&"x".repeat(100)).len(), MAX_LABEL);
        for text in ["East West", "", "a/b", "ÅÄÖ", "<script>"] {
            assert!(is_label(&label(text)), "{text}");
        }
        assert_eq!(clean_text("  Apple\nM3  ", MAX_TEXT), "Apple M3");
        assert!(is_clean_text("Apple M3", MAX_TEXT));
        assert!(!is_clean_text("Apple\nM3", MAX_TEXT));
        assert_eq!(
            clean_text(&"x".repeat(MAX_TEXT + 8), MAX_TEXT)
                .chars()
                .count(),
            MAX_TEXT
        );
    }
}
