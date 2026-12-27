//! Tech tree data structures and loading

use serde::{Deserialize, Serialize};
use shared::{BuildingType, ResourceBundle, ResourceType};

/// The most research can be discounted, in percent.
pub const MAX_RESEARCH_DISCOUNT: u32 = 75;

fn library() -> BuildingType {
    BuildingType::Library
}

fn first_era() -> u8 {
    1
}

/// What a technology (or a wonder) does: see [`shared::Effect`].
pub use shared::Effect as TechEffect;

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

impl TechDef {
    pub fn project(&self) -> Option<shared::LibraryProject> {
        match self.effects.as_slice() {
            [TechEffect::Project(project)] => Some(*project),
            _ => None,
        }
    }

    pub fn library_level(&self) -> bool {
        self.researched_at == BuildingType::Library && self.line.is_some()
    }
}

/// Cost to research a technology or advance an age: any resources,
/// knowledge and gold included.
pub type TechCost = ResourceBundle;

/// An era: a run of ages that share one look for buildings, units and
/// roads. Eras are numbered from 1, in the order they are listed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EraDef {
    pub name: String,
    /// What art of this era adds to a sprite's name, after its culture
    /// (`town_center_asian_industrial`). `None` for the era today's plain
    /// art belongs to.
    #[serde(default)]
    pub art: Option<String>,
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
    /// The era it belongs to (from 1; see [`TechTree::eras`]).
    #[serde(default = "first_era")]
    pub era: u8,
    /// What reaching it does for the player, on top of the ages before
    /// (storage and borders only; see `GameData::load`).
    #[serde(default)]
    pub effects: Vec<TechEffect>,
    /// Number of distinct Library tracks to complete at the preceding
    /// age's level before advancing into this one ([`TechTree::age_of_tech`]).
    #[serde(default)]
    pub needs_research: u32,
}

/// Complete tech tree definition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TechTree {
    /// The eras, in order: the first is era 1.
    #[serde(default)]
    pub eras: Vec<EraDef>,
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

    /// The age every player starts in: the first.
    pub fn first_age(&self) -> &AgeDef {
        self.ages
            .iter()
            .min_by_key(|age| age.order)
            .expect("the tech tree has an age")
    }

    /// The age after `current`, or `None` in the last (or an unknown) age.
    pub fn next_age(&self, current: &str) -> Option<&AgeDef> {
        let order = self.get_age(current)?.order;
        self.ages.iter().find(|age| age.order == order + 1)
    }

    /// The age before `age`, or `None` for the first.
    pub fn age_before(&self, age: &AgeDef) -> Option<&AgeDef> {
        self.ages.iter().find(|a| a.order + 1 == age.order)
    }

    /// Every age up to and including `current`, in order.
    pub fn ages_through(&self, current: &str) -> Vec<&AgeDef> {
        let order = self.get_age(current).map_or(0, |age| age.order);
        let mut ages: Vec<&AgeDef> = self.ages.iter().filter(|a| a.order <= order).collect();
        ages.sort_by_key(|age| age.order);
        ages
    }

    /// The era of age `age` (1 for an unknown age).
    pub fn era_of(&self, age: &str) -> u8 {
        self.get_age(age).map_or(1, |age| age.era)
    }

    /// Era `era` (from 1), if there is one.
    pub fn era(&self, era: u8) -> Option<&EraDef> {
        self.eras.get(usize::from(era).checked_sub(1)?)
    }

    /// The first age of era `era`, if it has one.
    pub fn first_age_of_era(&self, era: u8) -> Option<&AgeDef> {
        self.ages
            .iter()
            .filter(|age| age.era == era)
            .min_by_key(|age| age.order)
    }

    /// The age a technology belongs to: the one it needs, or the first age
    /// for one that needs none.
    pub fn age_of_tech(&self, tech: &TechDef) -> &AgeDef {
        tech.required_age
            .as_deref()
            .and_then(|id| self.get_age(id))
            .unwrap_or_else(|| self.first_age())
    }

    /// Each Library track offers one level per age. Standalone upgrades
    /// and research at other buildings never contribute to an advance.
    pub fn library_tracks_in<'a>(&'a self, age: &'a str) -> impl Iterator<Item = &'a TechDef> {
        self.techs
            .iter()
            .filter(move |tech| tech.library_level() && self.age_of_tech(tech).id == age)
    }

    /// Only completed Library levels count. Queues, ages, optional upgrades
    /// and other projects cannot stand in for a skipped level.
    pub fn projects_unlocked(&self, current: &str, researched: &[String]) -> bool {
        let Some(age) = self.get_age(current) else {
            return false;
        };
        age.order as usize == self.ages.len()
            && self
                .techs
                .iter()
                .filter(|tech| tech.library_level())
                .all(|tech| researched.contains(&tech.id))
    }

    /// Count completed levels, once per track even if an id is repeated.
    pub fn researched_in(&self, age: &str, researched: &[String]) -> u32 {
        let count = self
            .library_tracks_in(age)
            .filter(|tech| researched.contains(&tech.id))
            .count();
        u32::try_from(count).unwrap_or(u32::MAX)
    }

    /// Why a player in `current` with `researched` done can't advance into
    /// `next` yet, for want of research, or `None` if research isn't what
    /// holds them back.
    pub fn advance_needs(
        &self,
        current: &str,
        next: &AgeDef,
        researched: &[String],
    ) -> Option<String> {
        let done = self.researched_in(current, researched);
        let age = self.get_age(current)?;
        (done < next.needs_research).then(|| {
            format!(
                "Complete {} of {} {} tracks ({done} done)",
                next.needs_research,
                self.library_tracks_in(current).count(),
                age.name
            )
        })
    }

    /// Whether a player in age `current` has reached age `required` (an
    /// unknown age is never reached).
    pub fn age_reached(&self, current: &str, required: &str) -> bool {
        match (self.get_age(current), self.get_age(required)) {
            (Some(current), Some(required)) => current.order >= required.order,
            _ => false,
        }
    }

    /// The discount, in percent, on research for a player who has
    /// researched `researched` (research alone; a wonder's discount is in
    /// their [`crate::Modifiers`]).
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
            (age.cost, age.advance_time_ticks)
        } else {
            let tech = self.get_tech(id)?;
            (tech.cost, tech.research_time_ticks)
        };
        let keep = 100 - discount.min(MAX_RESEARCH_DISCOUNT);
        // Rounded down, in integers, so every build agrees.
        Some((cost.scaled(keep, 100), (ticks * keep / 100).max(1)))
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
        if tech.project().is_some() && !self.projects_unlocked(current_age, researched) {
            return Some("Finish every level of all four Library tracks".to_owned());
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

        if tech.project().is_some() && !self.projects_unlocked(current_age, researched) {
            return false;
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
            eras: vec![EraDef {
                name: "Middle Ages".to_string(),
                art: None,
            }],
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
                    era: 1,
                    effects: Vec::new(),
                    needs_research: 0,
                },
                AgeDef {
                    id: "feudal_age".to_string(),
                    name: "Feudal Age".to_string(),
                    order: 2,
                    cost: TechCost::new(500, 0, 0),
                    advance_time_ticks: 260, // 13 seconds at 20 Hz
                    requires: Some("dark_age".to_string()),
                    population_cap: 60,
                    researched_at: BuildingType::Library,
                    era: 1,
                    effects: Vec::new(),
                    needs_research: 0,
                },
            ],
            techs: vec![
                TechDef {
                    id: "loom".to_string(),
                    name: "Loom".to_string(),
                    description: "Citizens +15 HP".to_string(),
                    cost: TechCost::ZERO,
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
                    cost: TechCost::new(175, 50, 0),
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
                    cost: TechCost::new(100, 50, 0),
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
