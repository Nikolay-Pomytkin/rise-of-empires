//! Tech tree data structures and loading

use serde::{Deserialize, Serialize};
use shared::{BuildingType, ResourceBundle, ResourceType};

/// The most research can be discounted, in percent.
pub const MAX_RESEARCH_DISCOUNT: u32 = 75;

fn library() -> BuildingType {
    BuildingType::Library
}

/// Effect that a technology can apply
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TechEffect {
    /// Bonus to gather rate for a resource type (percentage)
    GatherRateBonus {
        resource: ResourceType,
        percent: i32,
    },
    /// Bonus to build speed (percentage)
    BuildSpeedBonus { percent: i32 },
    /// Bonus to unit production speed (percentage)
    ProductionSpeedBonus { percent: i32 },
    /// Bonus to unit HP (percentage)
    UnitHpBonus { percent: i32 },
    /// Bonus to unit attack (flat amount)
    UnitAttackBonus { amount: i32 },
    /// Every city building that boosts `resource` (a granary for food)
    /// boosts it `percent` more.
    BoostBonus {
        resource: ResourceType,
        percent: u32,
    },
    /// The population cap rises by `amount`, once.
    PopulationCapBonus { amount: u32 },
    /// The player may found `amount` more cities (town centers).
    CityLimitBonus { amount: u32 },
    /// Every town center's border reaches `tiles` further.
    BorderBonus { tiles: u32 },
    /// The player can store `amount` more of each resource.
    StorageBonus { amount: u32 },
    /// Research (technologies and ages) costs `percent` less and takes
    /// `percent` less time.
    ResearchDiscount { percent: u32 },
    /// Unlock a unit type
    UnlockUnit { unit_id: String },
    /// Unlock a building type
    UnlockBuilding { building_id: String },
}

/// A single technology definition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TechDef {
    pub id: String,
    pub name: String,
    pub description: String,
    pub cost: TechCost,
    pub research_time_ticks: u32,
    pub effects: Vec<TechEffect>,
    /// Required techs to research this one
    pub requires: Vec<String>,
    /// Required age to research
    pub required_age: Option<String>,
    /// The building it is researched at.
    #[serde(default = "library")]
    pub researched_at: BuildingType,
    /// The line it belongs to (`"science"`, `"granary"`): a ladder of levels,
    /// each requiring the one before. The command card offers only a line's
    /// next level.
    #[serde(default)]
    pub line: Option<String>,
}

/// Cost to research a technology
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TechCost {
    #[serde(default)]
    pub food: u32,
    #[serde(default)]
    pub wood: u32,
    #[serde(default)]
    pub stone: u32,
}

impl From<TechCost> for ResourceBundle {
    fn from(cost: TechCost) -> Self {
        ResourceBundle::new(cost.food, cost.wood, cost.stone)
    }
}

/// An age in the tech tree
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgeDef {
    pub id: String,
    pub name: String,
    pub order: u32,
    /// Cost to advance to this age
    pub cost: TechCost,
    /// Time in ticks to advance
    pub advance_time_ticks: u32,
    /// Required age (previous age)
    pub requires: Option<String>,
    /// A player's population cap in this age.
    #[serde(default)]
    pub population_cap: u32,
    /// The building the advance is researched at.
    #[serde(default = "library")]
    pub researched_at: BuildingType,
}

/// Complete tech tree definition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TechTree {
    pub ages: Vec<AgeDef>,
    pub techs: Vec<TechDef>,
}

impl TechTree {
    /// Load tech tree from RON string
    pub fn from_ron(data: &str) -> Result<Self, ron::error::SpannedError> {
        ron::from_str(data)
    }

    /// Get a tech by ID
    pub fn get_tech(&self, id: &str) -> Option<&TechDef> {
        self.techs.iter().find(|t| t.id == id)
    }

    /// Get an age by ID
    pub fn get_age(&self, id: &str) -> Option<&AgeDef> {
        self.ages.iter().find(|a| a.id == id)
    }

    /// The discount, in percent, on research for a player who has
    /// researched `researched`.
    pub fn research_discount(&self, researched: &[String]) -> u32 {
        let total: u32 = researched
            .iter()
            .filter_map(|id| self.get_tech(id))
            .flat_map(|tech| &tech.effects)
            .map(|effect| match effect {
                TechEffect::ResearchDiscount { percent } => *percent,
                _ => 0,
            })
            .sum();
        total.min(MAX_RESEARCH_DISCOUNT)
    }

    /// The cost and time of researching `id` (a technology or an age) after
    /// `discount` percent off, or `None` if there is no such research.
    pub fn research_price(&self, id: &str, discount: u32) -> Option<(ResourceBundle, u32)> {
        let (cost, ticks) = if let Some(age) = self.get_age(id) {
            (age.cost.clone(), age.advance_time_ticks)
        } else {
            let tech = self.get_tech(id)?;
            (tech.cost.clone(), tech.research_time_ticks)
        };
        let keep = 100 - discount.min(MAX_RESEARCH_DISCOUNT);
        // Rounded down, in integers, so every build agrees.
        let off = |amount: u32| amount * keep / 100;
        let cost = ResourceBundle::new(off(cost.food), off(cost.wood), off(cost.stone));
        Some((cost, (ticks * keep / 100).max(1)))
    }

    /// Where research `id` (a technology or an age) is done.
    pub fn researched_at(&self, id: &str) -> Option<BuildingType> {
        self.get_age(id)
            .map(|age| age.researched_at)
            .or_else(|| self.get_tech(id).map(|tech| tech.researched_at))
    }

    /// The techs researched at `building`, as the command card offers them:
    /// for each line, its first level not yet researched; then every tech
    /// outside a line that isn't researched yet. In file order.
    pub fn offered_at(&self, building: BuildingType, researched: &[String]) -> Vec<&TechDef> {
        let mut lines_seen: Vec<&str> = Vec::new();
        let mut offered = Vec::new();
        for tech in self.techs.iter().filter(|t| t.researched_at == building) {
            if researched.contains(&tech.id) {
                continue;
            }
            if let Some(line) = tech.line.as_deref() {
                if lines_seen.contains(&line) {
                    continue;
                }
                lines_seen.push(line);
            }
            offered.push(tech);
        }
        offered
    }

    /// Why `tech_id` can't be researched yet in `current_age` with
    /// `researched` done, or `None` if it can (or is already researched).
    pub fn locked_because(
        &self,
        tech_id: &str,
        current_age: &str,
        researched: &[String],
    ) -> Option<String> {
        let tech = self.get_tech(tech_id)?;
        if let Some(age) = tech.required_age.as_deref().and_then(|id| self.get_age(id)) {
            let current = self.get_age(current_age).map_or(0, |a| a.order);
            if current < age.order {
                return Some(format!("Needs the {}", age.name));
            }
        }
        tech.requires
            .iter()
            .find(|id| !researched.contains(id))
            .map(|id| match self.get_tech(id) {
                Some(needed) => format!("Needs {}", needed.name),
                None => format!("Needs {id}"),
            })
    }

    /// Get techs available in a given age
    pub fn techs_for_age(&self, age_id: &str) -> Vec<&TechDef> {
        self.techs
            .iter()
            .filter(|t| t.required_age.as_deref() == Some(age_id) || t.required_age.is_none())
            .collect()
    }

    /// Check if a tech can be researched given current state
    pub fn can_research(&self, tech_id: &str, current_age: &str, researched: &[String]) -> bool {
        let Some(tech) = self.get_tech(tech_id) else {
            return false;
        };

        // Check if already researched
        if researched.contains(&tech.id) {
            return false;
        }

        // Check age requirement
        if let Some(ref req_age) = tech.required_age {
            let current_order = self.get_age(current_age).map(|a| a.order).unwrap_or(0);
            let required_order = self.get_age(req_age).map(|a| a.order).unwrap_or(0);
            if current_order < required_order {
                return false;
            }
        }

        // Check tech requirements
        for req in &tech.requires {
            if !researched.contains(req) {
                return false;
            }
        }

        true
    }
}

/// Default tech tree for testing
impl Default for TechTree {
    fn default() -> Self {
        Self {
            ages: vec![
                AgeDef {
                    id: "dark_age".to_string(),
                    name: "Dark Age".to_string(),
                    order: 1,
                    cost: TechCost::default(),
                    advance_time_ticks: 0,
                    requires: None,
                    population_cap: 30,
                    researched_at: BuildingType::Library,
                },
                AgeDef {
                    id: "feudal_age".to_string(),
                    name: "Feudal Age".to_string(),
                    order: 2,
                    cost: TechCost {
                        food: 500,
                        wood: 0,
                        stone: 0,
                    },
                    advance_time_ticks: 260, // 13 seconds at 20 Hz
                    requires: Some("dark_age".to_string()),
                    population_cap: 60,
                    researched_at: BuildingType::Library,
                },
            ],
            techs: vec![
                TechDef {
                    id: "loom".to_string(),
                    name: "Loom".to_string(),
                    description: "Citizens +15 HP".to_string(),
                    cost: TechCost {
                        food: 0,
                        wood: 0,
                        stone: 0,
                    },
                    research_time_ticks: 50,
                    effects: vec![TechEffect::UnitHpBonus { percent: 15 }],
                    requires: vec![],
                    required_age: None,
                    researched_at: BuildingType::Library,
                    line: None,
                },
                TechDef {
                    id: "wheelbarrow".to_string(),
                    name: "Wheelbarrow".to_string(),
                    description: "+10% gather rate".to_string(),
                    cost: TechCost {
                        food: 175,
                        wood: 50,
                        stone: 0,
                    },
                    research_time_ticks: 150,
                    effects: vec![
                        TechEffect::GatherRateBonus {
                            resource: ResourceType::Food,
                            percent: 10,
                        },
                        TechEffect::GatherRateBonus {
                            resource: ResourceType::Wood,
                            percent: 10,
                        },
                        TechEffect::GatherRateBonus {
                            resource: ResourceType::Stone,
                            percent: 10,
                        },
                    ],
                    requires: vec![],
                    required_age: Some("feudal_age".to_string()),
                    researched_at: BuildingType::Library,
                    line: None,
                },
                TechDef {
                    id: "double_bit_axe".to_string(),
                    name: "Double-Bit Axe".to_string(),
                    description: "+20% wood gathering".to_string(),
                    cost: TechCost {
                        food: 100,
                        wood: 50,
                        stone: 0,
                    },
                    research_time_ticks: 50,
                    effects: vec![TechEffect::GatherRateBonus {
                        resource: ResourceType::Wood,
                        percent: 20,
                    }],
                    requires: vec![],
                    required_age: Some("feudal_age".to_string()),
                    researched_at: BuildingType::Library,
                    line: None,
                },
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tech_tree_default() {
        let tree = TechTree::default();
        assert_eq!(tree.ages.len(), 2);
        assert_eq!(tree.techs.len(), 3);
    }

    #[test]
    fn test_can_research() {
        let tree = TechTree::default();

        // Loom available in dark age
        assert!(tree.can_research("loom", "dark_age", &[]));

        // Wheelbarrow requires feudal age
        assert!(!tree.can_research("wheelbarrow", "dark_age", &[]));
        assert!(tree.can_research("wheelbarrow", "feudal_age", &[]));

        // Can't research already researched tech
        assert!(!tree.can_research("loom", "dark_age", &["loom".to_string()]));
    }

    #[test]
    fn discounts_round_down_and_stop_at_the_limit() {
        let tree = TechTree::default();
        let (cost, ticks) = tree.research_price("wheelbarrow", 10).unwrap();
        assert_eq!(cost, ResourceBundle::new(157, 45, 0));
        assert_eq!(ticks, 135);
        let (cost, _) = tree.research_price("feudal_age", 200).unwrap();
        assert_eq!(cost.food, 500 * (100 - MAX_RESEARCH_DISCOUNT) / 100);
        assert!(tree.research_price("no_such_thing", 0).is_none());
    }

    #[test]
    fn a_line_offers_only_its_next_level() {
        let mut tree = TechTree::default();
        for (id, line) in [("loom", "craft"), ("wheelbarrow", "craft")] {
            let tech = tree.techs.iter_mut().find(|t| t.id == id).unwrap();
            tech.line = Some(line.into());
        }
        let offered = |done: &[String]| -> Vec<String> {
            tree.offered_at(BuildingType::Library, done)
                .iter()
                .map(|t| t.id.clone())
                .collect()
        };
        assert_eq!(offered(&[]), ["loom", "double_bit_axe"]);
        assert_eq!(offered(&["loom".into()]), ["wheelbarrow", "double_bit_axe"]);
        assert!(tree.offered_at(BuildingType::Granary, &[]).is_empty());
        assert_eq!(
            tree.locked_because("wheelbarrow", "dark_age", &[])
                .as_deref(),
            Some("Needs the Feudal Age")
        );
    }
}
