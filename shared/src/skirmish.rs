//! How a skirmish is set up: the map and the computer opponents.
//!
//! The setup is part of a match's identity. Two runs only replay the same
//! way if they start from the same seed and the same setup.

use serde::{Deserialize, Serialize};

use crate::map::MapKind;

/// Most computer opponents one match can hold. With the human player that
/// makes eight empires.
pub const MAX_AI_OPPONENTS: u8 = 7;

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
}

impl AiDifficulty {
    pub const ALL: [AiDifficulty; 3] =
        [AiDifficulty::Easy, AiDifficulty::Medium, AiDifficulty::Hard];

    pub fn label(self) -> &'static str {
        match self {
            AiDifficulty::Easy => "Easy",
            AiDifficulty::Medium => "Medium",
            AiDifficulty::Hard => "Hard",
        }
    }

    /// One line for the setup screen.
    pub fn describe(self) -> &'static str {
        match self {
            AiDifficulty::Easy => "Slow to act, and content with a small town",
            AiDifficulty::Medium => "Builds a steady economy and a modest army",
            AiDifficulty::Hard => "Acts quickly, expands, and fields all it can",
        }
    }

    /// Parse a label, ignoring case. For command-line tools.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|difficulty| difficulty.label().eq_ignore_ascii_case(text))
    }
}

/// Everything besides the seed that decides how a skirmish starts.
///
/// The default is the original skirmish: no computer opponents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SkirmishSetup {
    #[serde(default)]
    pub map: MapKind,
    /// Computer opponents, at most [`MAX_AI_OPPONENTS`]. They take player
    /// ids 2 and up; the human is player 1.
    #[serde(default)]
    pub ai_opponents: u8,
    /// Difficulty of every computer opponent.
    #[serde(default)]
    pub difficulty: AiDifficulty,
}

impl SkirmishSetup {
    pub fn against_ai(ai_opponents: u8, difficulty: AiDifficulty) -> Self {
        Self {
            map: MapKind::default(),
            ai_opponents,
            difficulty,
        }
    }

    /// Computer opponents after applying the limit.
    pub fn ai_count(&self) -> u8 {
        self.ai_opponents.min(MAX_AI_OPPONENTS)
    }

    /// Players with a base: the human and every computer opponent.
    pub fn player_count(&self) -> u8 {
        1 + self.ai_count()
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
}
