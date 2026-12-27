//! Choices shared by the host, the setup screens and the simulation.

use crate::{ResourceBundle, VictoryCondition};
use serde::{Deserialize, Serialize};

/// One-based orders in techs.roe. The sim checks these against the data.
pub const AGE_NAMES: [&str; 8] = [
    "Ancient",
    "Classical",
    "Medieval",
    "Gunpowder",
    "Enlightenment",
    "Industrial",
    "Modern",
    "Information",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum StartingStock {
    #[default]
    Standard,
    Stocked,
    Rich,
}

impl StartingStock {
    /// On top of the usual 200 food, 300 wood and the empire's own bonus.
    pub fn extra(self) -> ResourceBundle {
        match self {
            Self::Standard => ResourceBundle::ZERO,
            Self::Stocked => ResourceBundle::splat(250),
            Self::Rich => ResourceBundle::splat(500),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Peace {
    #[default]
    Off,
    FiveMinutes,
    TenMinutes,
}

impl Peace {
    pub fn ticks(self, rate: u32) -> u64 {
        let minutes = match self {
            Self::Off => 0,
            Self::FiveMinutes => 5,
            Self::TenMinutes => 10,
        };
        minutes * 60 * u64::from(rate)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MatchRules {
    pub start_age: u8,
    pub final_age: u8,
    pub stock: StartingStock,
    pub peace: Peace,
    pub fast_economy: bool,
}

impl Default for MatchRules {
    fn default() -> Self {
        Self {
            start_age: 1,
            final_age: AGE_NAMES.len() as u8,
            stock: StartingStock::Standard,
            peace: Peace::Off,
            fast_economy: false,
        }
    }
}

impl VictoryCondition {
    /// One initial city plus one per Civic level through Enlightenment.
    pub fn minimum_final_age(self) -> u8 {
        match self {
            Self::Territory | Self::Classic => 3,
            Self::Wonders => 5,
            _ => 1,
        }
    }
}

impl MatchRules {
    pub fn validate(self, victory: VictoryCondition) -> Result<(), &'static str> {
        if self.start_age == 0
            || usize::from(self.final_age) > AGE_NAMES.len()
            || self.start_age > self.final_age
        {
            return Err(
                "Choose ages from 1 to 8. The final age must be at least the starting age.",
            );
        }
        if self.final_age < victory.minimum_final_age() {
            return Err(if victory == VictoryCondition::Wonders {
                "Six wonders need a final age of Enlightenment or later."
            } else {
                "Four cities need a final age of Medieval or later."
            });
        }
        Ok(())
    }

    pub fn income_factor(self) -> u32 {
        if self.fast_economy {
            2
        } else {
            1
        }
    }

    pub fn research_ticks(self, ticks: u32) -> u32 {
        ticks.div_ceil(self.income_factor())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_rules_defaults_and_limits() {
        let old: crate::SkirmishSetup = ron::from_str("()").unwrap();
        assert_eq!(old.rules, MatchRules::default());
        assert_eq!(old.victory, VictoryCondition::Capital);
        let mut rules = old.rules;
        for (start_age, final_age) in [(0, 1), (1, 9), (4, 3)] {
            rules.start_age = start_age;
            rules.final_age = final_age;
            assert!(rules.validate(old.victory).is_err());
        }
        for (mode, min) in [
            (VictoryCondition::Classic, 3),
            (VictoryCondition::Territory, 3),
            (VictoryCondition::Wonders, 5),
        ] {
            let mut rules = MatchRules {
                final_age: min,
                ..Default::default()
            };
            assert!(rules.validate(mode).is_ok());
            rules.final_age -= 1;
            assert!(rules.validate(mode).is_err());
        }
    }
}
