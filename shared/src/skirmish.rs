//! How a skirmish is set up: the map and the computer opponents.
//!
//! The setup is part of a match's identity. Two runs only replay the same
//! way if they start from the same seed and the same setup.

use serde::{Deserialize, Serialize};

use crate::empires::Ruler;
use crate::map::{Geography, MapKind, Opening};

/// Most computer opponents one match can hold. With the human player that
/// makes eight empires.
pub const MAX_AI_OPPONENTS: u8 = 7;

/// Most players, human or computer, one match can hold: one per start
/// position on the map.
pub const MAX_PLAYERS: u8 = crate::map::MAX_STARTS as u8;

/// How well a computer opponent plays.
///
/// Every level plays by the same rules as a human. A harder opponent decides
/// more often and aims for a larger economy and army; it gets no free
/// resources.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum AiDifficulty {
    Easy,
    #[default]
    Medium,
    Hard,
    /// The tutorial's opponent: builds a small town with a guard, defends
    /// it, and never attacks. Not one of [`AiDifficulty::ALL`], so no setup
    /// screen offers it.
    Peaceful,
}

impl AiDifficulty {
    pub const ALL: [AiDifficulty; 3] =
        [AiDifficulty::Easy, AiDifficulty::Medium, AiDifficulty::Hard];

    pub fn label(self) -> &'static str {
        match self {
            AiDifficulty::Easy => "Easy",
            AiDifficulty::Medium => "Medium",
            AiDifficulty::Hard => "Hard",
            AiDifficulty::Peaceful => "Peaceful",
        }
    }

    /// One line for the setup screen.
    pub fn describe(self) -> &'static str {
        match self {
            AiDifficulty::Easy => "Slow to act, and content with a small town",
            AiDifficulty::Medium => "Builds a steady economy and a modest army",
            AiDifficulty::Hard => "Acts quickly, expands, and fields all it can",
            AiDifficulty::Peaceful => "Builds a small town, defends it, and never attacks",
        }
    }

    /// Parse a label, ignoring case. For command-line tools.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|difficulty| difficulty.label().eq_ignore_ascii_case(text))
    }
}

/// How a match is won. Whatever the condition, a player is out once the
/// capture that beat them has finished assimilating, and the last player
/// left wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum VictoryCondition {
    /// Lose your capital (the town center you started with) and you are
    /// out.
    #[default]
    Capital,
    /// You are out only once you hold no city at all.
    Conquest,
    /// The first player to hold [`TERRITORY_WIN_PERMILLE`] of the settled
    /// land (the land inside anyone's borders), with at least
    /// [`TERRITORY_CITIES`] cities, for [`TERRITORY_HOLD_SECONDS`] on end
    /// wins outright, but not before [`TERRITORY_EARLIEST_SECONDS`]. Everyone
    /// sees the countdown. Losing every city still puts a player out.
    Territory,
    /// The first player to hold [`WONDERS_TO_WIN`] wonders, finished and
    /// settled, wins outright. Losing every city still puts a player out.
    Wonders,
    /// Last capital standing, or a cumulative lead by land or wonders.
    Classic,
}

pub const CLASSIC_WONDER_LEAD: u32 = 3;
pub const CLASSIC_HOLD_SECONDS: u32 = 180;

/// The share of the settled land, in thousandths, that wins a
/// [`VictoryCondition::Territory`] match once it has been held for
/// [`TERRITORY_HOLD_SECONDS`]. Land inside nobody's borders counts for
/// nobody.
pub const TERRITORY_WIN_PERMILLE: u32 = 600;

/// The fewest cities that win a [`VictoryCondition::Territory`] match,
/// finished and settled. Two empires start with half the settled land each,
/// so without it a second city could win the match.
pub const TERRITORY_CITIES: u32 = 4;

/// How long a player must hold the land that wins a
/// [`VictoryCondition::Territory`] match, in seconds. A rival who takes some
/// of it back in that time stops the countdown, and the next one starts from
/// the full time.
pub const TERRITORY_HOLD_SECONDS: u32 = 180;

/// Nobody wins a [`VictoryCondition::Territory`] match by land before this
/// many seconds have been played: a countdown that would end sooner runs
/// until then. A quick builder with a slow rival can have
/// [`TERRITORY_CITIES`] cities in ten minutes.
pub const TERRITORY_EARLIEST_SECONDS: u32 = 20 * 60;

/// How many wonders win a [`VictoryCondition::Wonders`] match. A city holds
/// one wonder, so this is also how many cities the winner needs.
pub const WONDERS_TO_WIN: u32 = 6;

impl VictoryCondition {
    pub const ALL: [VictoryCondition; 5] = [
        VictoryCondition::Capital,
        VictoryCondition::Conquest,
        VictoryCondition::Territory,
        VictoryCondition::Wonders,
        VictoryCondition::Classic,
    ];

    pub fn label(self) -> &'static str {
        match self {
            VictoryCondition::Capital => "Capital",
            VictoryCondition::Conquest => "Conquest",
            VictoryCondition::Territory => "Territory",
            VictoryCondition::Wonders => "Wonders",
            VictoryCondition::Classic => "Classic",
        }
    }

    /// One line for the setup screen.
    pub fn describe(self) -> &'static str {
        match self {
            VictoryCondition::Capital => "Lose your capital and you are out",
            VictoryCondition::Conquest => "You are out once you hold no city",
            VictoryCondition::Territory => {
                "Hold 60% of the settled land with 4 cities for 3 minutes"
            }
            VictoryCondition::Wonders => "Hold 6 wonders to win",
            VictoryCondition::Classic => "Last capital, or lead by land or wonders for 3 minutes",
        }
    }

    /// Parse a label, ignoring case. For command-line tools.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|victory| victory.label().eq_ignore_ascii_case(text))
    }
}

/// Everything besides the seed that decides how a skirmish starts.
///
/// The default is the original skirmish: no computer opponents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkirmishSetup {
    #[serde(default)]
    pub map: MapKind,
    #[serde(default)]
    pub opening: Opening,
    /// Computer opponents, at most [`MAX_AI_OPPONENTS`]. They take the
    /// player ids after the humans: 2 and up in a single-player skirmish.
    #[serde(default)]
    pub ai_opponents: u8,
    /// Difficulty of every computer opponent.
    #[serde(default)]
    pub difficulty: AiDifficulty,
    /// Human players besides player 1, for multiplayer matches. They take
    /// player ids 2 and up, before any computer opponent.
    #[serde(default)]
    pub extra_humans: u8,
    /// How the match is won.
    #[serde(default)]
    pub victory: VictoryCondition,
    #[serde(default)]
    pub rules: crate::MatchRules,
    /// The empire and leader each human chose, in player order (player 1
    /// first); `None`, or a human past the list's end, leads none. The
    /// computer opponents' are drawn from the seed (`sim::rulers_of`),
    /// unless the list goes on and names one: the tutorial's rival is
    /// always the same.
    #[serde(default)]
    pub rulers: Vec<Option<Ruler>>,
    /// Whether buildings' requirements apply (`requires` in buildings.roe:
    /// a wonder's "a library in 2 cities"). On unless the match is set up
    /// without them; see [`crate::requirements`].
    #[serde(default = "on")]
    pub requirements: bool,
    /// Whether the match has goals (`assets/data/goals.roe`: "Three
    /// cities: 200 gold"). On unless the match is set up without them; see
    /// [`crate::goals`].
    #[serde(default = "on")]
    pub goals: bool,
    /// Whether the starts are chosen so that nobody's is much better than
    /// another's, and dealt out among the players ([`GameMap::for_match`]).
    /// Off in saves and replays from before this: their maps have to come
    /// out as they were.
    ///
    /// [`GameMap::for_match`]: crate::GameMap::for_match
    #[serde(default)]
    pub fair_starts: bool,
    /// Which generator places the terrain and resources of this match.
    /// Saves predating this field may already have fair starts.
    #[serde(default)]
    pub geography: Geography,
}

/// What a setting that is on unless switched off reads as when a file
/// leaves it out.
fn on() -> bool {
    true
}

impl Default for SkirmishSetup {
    fn default() -> Self {
        Self::against_ai(0, AiDifficulty::default())
    }
}

impl SkirmishSetup {
    pub fn against_ai(ai_opponents: u8, difficulty: AiDifficulty) -> Self {
        Self {
            map: MapKind::default(),
            opening: Opening::Waterside,
            ai_opponents,
            difficulty,
            extra_humans: 0,
            victory: VictoryCondition::Capital,
            rules: crate::MatchRules::default(),
            rulers: Vec::new(),
            requirements: true,
            goals: true,
            fair_starts: true,
            geography: Geography::CURRENT,
        }
    }

    /// Human players after applying the limit: player 1 and the extra ones,
    /// at most [`MAX_PLAYERS`].
    pub fn human_count(&self) -> u8 {
        self.extra_humans.saturating_add(1).min(MAX_PLAYERS)
    }

    /// Computer opponents after applying the limits: at most
    /// [`MAX_AI_OPPONENTS`], and no more than the seats the humans leave.
    pub fn ai_count(&self) -> u8 {
        self.ai_opponents
            .min(MAX_AI_OPPONENTS)
            .min(MAX_PLAYERS - self.human_count())
    }

    /// Players with a base: every human and every computer opponent.
    pub fn player_count(&self) -> u8 {
        self.human_count() + self.ai_count()
    }

    /// Whether the match honours developer cheats
    /// ([`crate::GameCommand::GrantResources`]): only with a single human,
    /// who can spoil nobody's game but their own.
    pub fn allows_cheats(&self) -> bool {
        self.human_count() == 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opponents_are_capped() {
        let setup = SkirmishSetup::against_ai(200, AiDifficulty::Hard);
        assert_eq!(setup.ai_count(), MAX_AI_OPPONENTS);
        assert_eq!(setup.player_count(), 8);
        assert_eq!(SkirmishSetup::default().player_count(), 1);
    }

    #[test]
    fn difficulty_parses_its_labels() {
        for difficulty in AiDifficulty::ALL {
            assert_eq!(AiDifficulty::parse(difficulty.label()), Some(difficulty));
        }
        assert_eq!(AiDifficulty::parse("HARD"), Some(AiDifficulty::Hard));
        assert_eq!(AiDifficulty::parse("brutal"), None);
    }

    #[test]
    fn victory_conditions_parse_and_say_what_wins() {
        for victory in VictoryCondition::ALL {
            assert_eq!(VictoryCondition::parse(victory.label()), Some(victory));
        }
        assert_eq!(
            VictoryCondition::parse("wonders"),
            Some(VictoryCondition::Wonders)
        );
        // The setup screen's lines name the numbers the sim plays by.
        for number in [
            format!("{}% of the settled land", TERRITORY_WIN_PERMILLE / 10),
            format!("{TERRITORY_CITIES} cities"),
            format!("{} minutes", TERRITORY_HOLD_SECONDS / 60),
        ] {
            assert!(VictoryCondition::Territory.describe().contains(&number));
        }
        assert!(VictoryCondition::Wonders
            .describe()
            .contains(&format!("{WONDERS_TO_WIN} wonders")));
    }

    #[test]
    fn humans_take_seats_before_computer_opponents() {
        let setup = SkirmishSetup {
            extra_humans: 2,
            ..SkirmishSetup::against_ai(7, AiDifficulty::Easy)
        };
        assert_eq!(setup.human_count(), 3);
        assert_eq!(setup.ai_count(), 5);
        assert_eq!(setup.player_count(), MAX_PLAYERS);
        // Cheats are for playing alone, against computers or nobody.
        assert!(!setup.allows_cheats());
        assert!(SkirmishSetup::against_ai(7, AiDifficulty::Easy).allows_cheats());
        assert!(SkirmishSetup::default().allows_cheats());

        let crowded = SkirmishSetup {
            extra_humans: 200,
            ..SkirmishSetup::against_ai(3, AiDifficulty::Easy)
        };
        assert_eq!(crowded.human_count(), MAX_PLAYERS);
        assert_eq!(crowded.ai_count(), 0);
    }

    #[test]
    fn a_setup_written_before_multiplayer_still_reads() {
        let setup: SkirmishSetup =
            ron::from_str("(map: Islands, ai_opponents: 2, difficulty: Hard)").unwrap();
        assert_eq!(setup.extra_humans, 0);
        assert_eq!(setup.human_count(), 1);
        assert_eq!(setup.player_count(), 3);
    }

    #[test]
    fn requirements_are_on_unless_a_setup_switches_them_off() {
        assert!(SkirmishSetup::default().requirements);
        assert!(SkirmishSetup::against_ai(2, AiDifficulty::Hard).requirements);
        // A replay written before there were any plays with them.
        let old: SkirmishSetup = ron::from_str("(map: Islands, ai_opponents: 2)").unwrap();
        assert!(old.requirements);
        assert_eq!(old.opening, Opening::Waterside);
        let off: SkirmishSetup = ron::from_str("(requirements: false)").unwrap();
        assert!(!off.requirements);
    }

    #[test]
    fn goals_are_on_unless_a_setup_switches_them_off() {
        assert!(SkirmishSetup::default().goals);
        let old: SkirmishSetup = ron::from_str("(map: Islands, ai_opponents: 2)").unwrap();
        assert!(old.goals);
        let off: SkirmishSetup = ron::from_str("(goals: false)").unwrap();
        assert!(!off.goals);
    }

    #[test]
    fn starts_are_fair_but_not_in_a_setup_from_before() {
        assert!(SkirmishSetup::default().fair_starts);
        let old: SkirmishSetup = ron::from_str("(map: Islands, ai_opponents: 2)").unwrap();
        assert!(!old.fair_starts);
        assert_eq!(old.geography, Geography::Original);
        let latest: SkirmishSetup = ron::from_str("(fair_starts: true)").unwrap();
        assert_eq!(latest.geography, Geography::Original);
        assert_eq!(SkirmishSetup::default().geography, Geography::CityMines);
    }
}
