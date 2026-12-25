//! Goals: things to work toward in a match, each paid for with a reward the
//! moment a player has it ("Three cities: 200 gold").
//!
//! A goal is data (`assets/data/goals.roe`): its requirements, the same
//! [`Requirement`]s buildings ask for and counted the same way
//! ([`crate::Holdings`]), its reward, and whether it is a race. A race is
//! won by the first to reach it (everyone who reaches it in the same check
//! shares it) and is closed to the rest after; any other goal is reached
//! once by each player who gets there. The sim looks once a second
//! (`goals_system`) and pays the reward in full, past the storage cap.
//! Each player's goals reached travel in `PlayerSnapshot::goals`, by id. A
//! match may be played without them ([`crate::SkirmishSetup::goals`]).

use serde::{Deserialize, Serialize};

use crate::commands::UnitType;
use crate::requirements::{unit_nouns, Holdings, Requirement};
use crate::resources::{ResourceBundle, ResourceType};

/// How often the sim looks for goals reached, in seconds.
pub const GOAL_CHECK_SECONDS: u32 = 1;

/// One goal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GoalDef {
    /// How it is known in saves and snapshots: never changed once shipped.
    pub id: String,
    pub name: String,
    /// All of these, at once.
    pub requires: Vec<Requirement>,
    pub reward: Reward,
    /// Whether only the first to reach it is paid.
    #[serde(default)]
    pub race: bool,
}

/// What reaching a goal pays.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Reward {
    /// Paid in full, past the storage cap.
    #[serde(default)]
    pub resources: ResourceBundle,
    /// Units that step out of the player's capital (or another of their
    /// town centers), past the population cap if need be.
    #[serde(default)]
    pub units: Vec<(UnitType, u32)>,
}

impl Reward {
    /// "200 gold", "150 food and 150 wood", "2 citizens".
    pub fn describe(&self) -> String {
        let mut parts: Vec<String> = ResourceType::ALL
            .into_iter()
            .filter_map(|resource| {
                let amount = self.resources.get(resource);
                (amount > 0).then(|| format!("{amount} {}", resource.word()))
            })
            .collect();
        for &(unit, count) in &self.units {
            let (one, many) = unit_nouns(unit);
            parts.push(match count {
                1 => format!("a {one}"),
                count => format!("{count} {many}"),
            });
        }
        match parts.len() {
            0 => String::new(),
            1 => parts.remove(0),
            _ => {
                let last = parts.pop().unwrap_or_default();
                format!("{} and {last}", parts.join(", "))
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.resources.total() == 0 && self.units.iter().all(|&(_, count)| count == 0)
    }
}

impl GoalDef {
    /// Whether a player with `holdings` has everything it asks.
    pub fn met(&self, holdings: &Holdings) -> bool {
        self.requires
            .iter()
            .all(|requirement| requirement.met(holdings))
    }

    /// "Race" or "Everyone", for a list of goals.
    pub fn kind_label(&self) -> &'static str {
        if self.race {
            "Race"
        } else {
            "Everyone"
        }
    }
}

/// Whether `goals` makes sense: ids unique and not blank, each asking for
/// something and paying something, no unit count of nothing.
pub fn validate_goals(goals: &[GoalDef]) -> Result<(), String> {
    for (i, goal) in goals.iter().enumerate() {
        if goal.id.trim().is_empty() || goal.name.trim().is_empty() {
            return Err(format!("goal {i} has no id or name"));
        }
        if goals[..i].iter().any(|other| other.id == goal.id) {
            return Err(format!("goal '{}' is listed twice", goal.id));
        }
        if goal.requires.is_empty() {
            return Err(format!("goal '{}' asks for nothing", goal.id));
        }
        for requirement in &goal.requires {
            let (_, need) = requirement.progress(&Holdings::default());
            if need == 0 {
                return Err(format!(
                    "goal '{}' asks for none of something: {requirement:?}",
                    goal.id
                ));
            }
        }
        if goal.reward.is_empty() || goal.reward.units.iter().any(|&(_, count)| count == 0) {
            return Err(format!(
                "goal '{}' pays nothing, or none of a unit",
                goal.id
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::requirements::Standing;

    fn goal(id: &str, requires: Vec<Requirement>, reward: Reward) -> GoalDef {
        GoalDef {
            id: id.to_owned(),
            name: id.to_owned(),
            requires,
            reward,
            race: false,
        }
    }

    fn gold(amount: u32) -> Reward {
        Reward {
            resources: ResourceBundle {
                gold: amount,
                ..ResourceBundle::ZERO
            },
            units: Vec::new(),
        }
    }

    #[test]
    fn rewards_read_as_a_list() {
        assert_eq!(gold(200).describe(), "200 gold");
        let settlers = Reward {
            resources: ResourceBundle {
                food: 150,
                wood: 150,
                ..ResourceBundle::ZERO
            },
            units: Vec::new(),
        };
        assert_eq!(settlers.describe(), "150 food and 150 wood");
        let mixed = Reward {
            resources: ResourceBundle {
                gold: 100,
                ..ResourceBundle::ZERO
            },
            units: vec![(UnitType::Citizen, 2), (UnitType::Scout, 1)],
        };
        assert_eq!(mixed.describe(), "100 gold, 2 citizens and a scout");
    }

    #[test]
    fn a_goal_is_met_when_everything_it_asks_is() {
        let both = goal(
            "both",
            vec![
                Requirement::Population { count: 40 },
                Requirement::TradeRoads { count: 1 },
            ],
            gold(100),
        );
        let standing = |population, trade_roads| {
            Holdings::default().standing(Standing {
                population,
                trade_roads,
                rares: 0,
            })
        };
        assert!(!both.met(&standing(40, 0)));
        assert!(!both.met(&standing(39, 1)));
        assert!(both.met(&standing(40, 1)));
    }

    #[test]
    fn nonsense_goals_are_refused() {
        let fine = goal("a", vec![Requirement::Cities { count: 2 }], gold(10));
        assert!(validate_goals(std::slice::from_ref(&fine)).is_ok());
        assert!(validate_goals(&[fine.clone(), fine.clone()]).is_err());
        assert!(validate_goals(&[goal("b", Vec::new(), gold(10))]).is_err());
        assert!(
            validate_goals(&[goal("c", vec![Requirement::Cities { count: 0 }], gold(10))]).is_err()
        );
        assert!(validate_goals(&[goal(
            "d",
            vec![Requirement::Cities { count: 2 }],
            Reward::default()
        )])
        .is_err());
        let none_of = Reward {
            units: vec![(UnitType::Citizen, 0)],
            ..gold(10)
        };
        assert!(
            validate_goals(&[goal("e", vec![Requirement::Cities { count: 2 }], none_of)]).is_err()
        );
    }
}
