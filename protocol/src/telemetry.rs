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

use serde::{Deserialize, Serialize};

/// Where a server takes reports, beside its other addresses.
pub const EVENTS_PATH: &str = "/events";

/// Largest report a server reads, in bytes. A real one is a few hundred.
pub const MAX_REPORT_BYTES: usize = 1024;

/// Letters in an [`Report::install`] and a [`Report::session`], which are
/// lower-case hexadecimal.
pub const INSTALL_LEN: usize = 32;
pub const SESSION_LEN: usize = 16;

/// Most letters in a label, such as a map's or an empire's.
pub const MAX_LABEL: usize = 32;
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
    #[serde(flatten)]
    pub event: Event,
}

/// What happened. A match's reports share its `number`, which counts the
/// matches of the run from 1, so a server can put them together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event {
    /// The game started.
    Launch,
    /// A match began, or a saved one was carried on.
    MatchStart {
        number: u32,
        /// `skirmish`, `tutorial`, `loaded` (a saved match) or
        /// `multiplayer`.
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
    },
    /// A match was won, lost, or left before either.
    MatchEnd {
        number: u32,
        /// `won`, `lost` or `left`.
        result: String,
        played: u32,
        clock: u32,
        age: u8,
        fps: u16,
    },
    /// The tutorial's player got past a step: `step` of `of` are done.
    TutorialStep { step: u8, of: u8 },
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
        json.text("kind", self.event.kind());
        match &self.event {
            Event::Launch => {}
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
            }
            Event::MatchProgress {
                number,
                played,
                clock,
                age,
                fps,
            } => {
                json.number("number", *number);
                json.number("played", *played);
                json.number("clock", *clock);
                json.number("age", u32::from(*age));
                json.number("fps", u32::from(*fps));
            }
            Event::MatchEnd {
                number,
                result,
                played,
                clock,
                age,
                fps,
            } => {
                json.number("number", *number);
                json.text("result", result);
                json.number("played", *played);
                json.number("clock", *clock);
                json.number("age", u32::from(*age));
                json.number("fps", u32::from(*fps));
            }
            Event::TutorialStep { step, of } => {
                json.number("step", u32::from(*step));
                json.number("of", u32::from(*of));
            }
        }
        json.finish()
    }
}

impl Event {
    /// The event's name in a report's `kind`.
    pub fn kind(&self) -> &'static str {
        match self {
            Event::Launch => "launch",
            Event::MatchStart { .. } => "match_start",
            Event::MatchProgress { .. } => "match_progress",
            Event::MatchEnd { .. } => "match_end",
            Event::TutorialStep { .. } => "tutorial_step",
        }
    }

    fn validate(&self) -> Result<(), Invalid> {
        let labels: &[(&'static str, &String)] = match self {
            Event::Launch | Event::MatchProgress { .. } | Event::TutorialStep { .. } => &[],
            Event::MatchStart {
                mode,
                map,
                difficulty,
                victory,
                empire,
                leader,
                ..
            } => &[
                ("mode", mode),
                ("map", map),
                ("difficulty", difficulty),
                ("victory", victory),
                ("empire", empire),
                ("leader", leader),
            ],
            Event::MatchEnd { result, .. } => &[("result", result)],
        };
        if let Some((name, _)) = labels.iter().find(|(_, label)| !is_label(label)) {
            return Err(Invalid(name));
        }
        match *self {
            Event::Launch => Ok(()),
            Event::MatchStart {
                opponents, humans, ..
            } => {
                if opponents > 64 || humans > 64 {
                    return Err(Invalid("players"));
                }
                Ok(())
            }
            Event::MatchProgress {
                played,
                clock,
                age,
                fps,
                ..
            }
            | Event::MatchEnd {
                played,
                clock,
                age,
                fps,
                ..
            } => {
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
            Event::TutorialStep { step, of } => {
                if step > of || of > 64 {
                    return Err(Invalid("step"));
                }
                Ok(())
            }
        }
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

fn is_hex(text: &str, len: usize) -> bool {
    text.len() == len
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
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

    fn number(&mut self, key: &str, value: u32) {
        self.key(key);
        self.0.push_str(&value.to_string());
    }

    fn flag(&mut self, key: &str, value: bool) {
        self.key(key);
        self.0.push_str(if value { "true" } else { "false" });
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

    fn report(event: Event) -> Report {
        Report {
            install: "0123456789abcdef0123456789abcdef".to_owned(),
            session: "fedcba9876543210".to_owned(),
            version: "0.6.0".to_owned(),
            platform: "web".to_owned(),
            event,
        }
    }

    fn every_event() -> Vec<Event> {
        vec![
            Event::Launch,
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
            },
            Event::MatchProgress {
                number: 2,
                played: 300,
                clock: 1500,
                age: 3,
                fps: 58,
            },
            Event::MatchEnd {
                number: 2,
                result: "won".to_owned(),
                played: 2400,
                clock: 3600,
                age: 6,
                fps: 0,
            },
            Event::TutorialStep { step: 4, of: 9 },
        ]
    }

    #[test]
    fn the_json_written_by_hand_is_what_serde_reads_and_writes() {
        for event in every_event() {
            let report = report(event);
            let json = report.to_json();
            assert!(json.len() <= MAX_REPORT_BYTES, "{json}");
            let read: Report = serde_json::from_str(&json).expect(&json);
            assert_eq!(read, report);
            let by_hand: serde_json::Value = serde_json::from_str(&json).unwrap();
            assert_eq!(by_hand, serde_json::to_value(&report).unwrap(), "{json}");
            assert_eq!(by_hand["kind"], report.event.kind());
            assert_eq!(report.validate(), Ok(()));
        }
    }

    #[test]
    fn text_is_escaped_whatever_it_holds() {
        let mut odd = report(Event::Launch);
        odd.platform = "a\"b\\c\nd\u{1}é".to_owned();
        let read: Report = serde_json::from_str(&odd.to_json()).unwrap();
        assert_eq!(read, odd);
    }

    #[test]
    fn a_field_a_server_does_not_know_is_passed_over() {
        let json = report(Event::Launch).to_json().replace(
            "\"kind\"",
            "\"from_a_newer_game\":[1,{\"a\":null}],\"kind\"",
        );
        let read: Report = serde_json::from_str(&json).expect(&json);
        assert_eq!(read, report(Event::Launch));
        // But not a kind it doesn't know.
        let other = json.replace("launch", "something_new");
        assert!(serde_json::from_str::<Report>(&other).is_err());
    }

    #[test]
    fn ids_must_have_their_shape() {
        let good = report(Event::Launch);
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
            report(Event::TutorialStep { step: 5, of: 4 }).validate(),
            Err(Invalid("step"))
        );
    }

    #[test]
    fn a_label_is_made_of_whatever_text_there_is() {
        assert_eq!(label("East-West"), "east-west");
        assert_eq!(label("Élan vital!"), "_lan_vital_");
        assert_eq!(label(&"x".repeat(100)).len(), MAX_LABEL);
        for text in ["East West", "", "a/b", "ÅÄÖ", "<script>"] {
            assert!(is_label(&label(text)), "{text}");
        }
    }
}
