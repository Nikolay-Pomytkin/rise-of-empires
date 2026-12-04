//! Game data resource - holds all loaded RON data and computed modifiers

use bevy_ecs::prelude::*;
use shared::{PlayerId, ResourceType};
use std::collections::HashMap;

use crate::data::{BuildingDefs, TechEffect, TechTree, UnitDefs};

/// Unit stats, embedded at compile time so native and WASM builds agree.
const UNITS_ROE: &str = include_str!("../../../assets/data/units.roe");
/// Ages and technologies, embedded at compile time.
const TECHS_ROE: &str = include_str!("../../../assets/data/techs.roe");
/// Building stats, embedded at compile time.
const BUILDINGS_ROE: &str = include_str!("../../../assets/data/buildings.roe");

/// Resource holding all game data loaded from `.roe` files
#[derive(Resource, Debug, Clone)]
pub struct GameData {
    pub tech_tree: TechTree,
    pub unit_defs: UnitDefs,
    pub building_defs: BuildingDefs,
}

impl Default for GameData {
    fn default() -> Self {
        Self::embedded()
    }
}

impl GameData {
    /// Load and validate game data from RON strings
    pub fn load(tech_ron: &str, units_ron: &str, buildings_ron: &str) -> Result<Self, String> {
        let tech_tree = TechTree::from_ron(tech_ron).map_err(|err| format!("techs: {err}"))?;
        let unit_defs = UnitDefs::from_ron(units_ron).map_err(|err| format!("units: {err}"))?;
        let building_defs =
            BuildingDefs::from_ron(buildings_ron).map_err(|err| format!("buildings: {err}"))?;
        // A building unlocked by research is unlocked by a technology that
        // exists, researched somewhere that is there from the start.
        for def in &building_defs.buildings {
            let Some(id) = &def.unlocked_by else {
                continue;
            };
            let Some(tech) = tech_tree.get_tech(id) else {
                return Err(format!(
                    "buildings: {:?} is unlocked by {id}, which is not a technology",
                    def.building_type
                ));
            };
            let at = building_defs.for_type(tech.researched_at);
            if at.is_none_or(|at| at.unlocked_by.is_some()) {
                return Err(format!(
                    "buildings: {:?} is unlocked by {id}, researched at {:?}, which is not there from the start",
                    def.building_type, tech.researched_at
                ));
            }
        }
        Ok(Self {
            tech_tree,
            unit_defs,
            building_defs,
        })
    }

    /// The buildings researching `tech` unlocks, in the data file's order.
    pub fn unlocked_by(&self, tech: &str) -> Vec<&shared::BuildingDef> {
        self.building_defs
            .buildings
            .iter()
            .filter(|def| def.unlocked_by.as_deref() == Some(tech))
            .collect()
    }

    /// The data files compiled into this build.
    ///
    /// Panics if they do not parse. They are part of the binary, and
    /// `embedded_data_loads` in this module keeps them valid in CI.
    pub fn embedded() -> Self {
        Self::load(TECHS_ROE, UNITS_ROE, BUILDINGS_ROE)
            .unwrap_or_else(|err| panic!("embedded game data is invalid: {err}"))
    }
}

/// Per-player modifiers computed from researched techs
#[derive(Resource, Default)]
pub struct PlayerModifiers {
    pub modifiers: HashMap<PlayerId, Modifiers>,
}

impl PlayerModifiers {
    pub fn get(&self, player_id: PlayerId) -> Modifiers {
        self.modifiers.get(&player_id).cloned().unwrap_or_default()
    }

    pub fn get_mut(&mut self, player_id: PlayerId) -> &mut Modifiers {
        self.modifiers.entry(player_id).or_default()
    }

    /// Recalculate modifiers for a player based on their researched techs
    pub fn recalculate(
        &mut self,
        player_id: PlayerId,
        researched_techs: &[String],
        tech_tree: &TechTree,
    ) {
        *self.get_mut(player_id) = Modifiers::from_techs(researched_techs, tech_tree);
    }
}

/// Computed modifiers for a single player
#[derive(Debug, Clone, Default)]
pub struct Modifiers {
    /// Gather rate bonus per resource type (percentage, e.g., 10 = +10%)
    pub gather_rate_bonus: HashMap<ResourceType, i32>,
    /// Build speed bonus (percentage)
    pub build_speed_bonus: i32,
    /// Production speed bonus (percentage)
    pub production_speed_bonus: i32,
    /// Unit HP bonus (percentage)
    pub unit_hp_bonus: i32,
    /// Unit attack bonus (flat)
    pub unit_attack_bonus: i32,
    /// Extra boost from each city building that boosts a resource (percent).
    pub boost_bonus: HashMap<ResourceType, u32>,
    /// Cities (town centers) allowed beyond [`shared::BASE_CITY_LIMIT`].
    pub city_limit_bonus: u32,
    /// Tiles every border reaches beyond [`shared::BORDER_RADIUS`].
    pub border_bonus: u32,
    /// Extra storage for each resource.
    pub storage_bonus: u32,
    /// Discount on research cost and time (percent, uncapped here; see
    /// [`TechTree::research_discount`]).
    pub research_discount: u32,
}

impl Modifiers {
    /// Create default modifiers (no bonuses)
    pub fn new() -> Self {
        Self::default()
    }

    /// The modifiers of a player who has researched `researched`.
    pub fn from_techs(researched: &[String], tech_tree: &TechTree) -> Self {
        let mut mods = Self::default();
        for tech in researched.iter().filter_map(|id| tech_tree.get_tech(id)) {
            for effect in &tech.effects {
                mods.apply_effect(effect);
            }
        }
        mods
    }

    /// How many cities (town centers) the player may have.
    pub fn city_limit(&self) -> u32 {
        shared::BASE_CITY_LIMIT + self.city_limit_bonus
    }

    /// How far each of the player's town centers claims land, in tiles.
    pub fn border_radius(&self) -> f32 {
        shared::BORDER_RADIUS + self.border_bonus as f32
    }

    /// The extra boost from a city building that boosts `resource`.
    pub fn boost_bonus(&self, resource: ResourceType) -> u32 {
        self.boost_bonus.get(&resource).copied().unwrap_or(0)
    }

    /// Apply a tech effect to these modifiers
    pub fn apply_effect(&mut self, effect: &TechEffect) {
        match effect {
            TechEffect::GatherRateBonus { resource, percent } => {
                *self.gather_rate_bonus.entry(*resource).or_insert(0) += percent;
            }
            TechEffect::BuildSpeedBonus { percent } => {
                self.build_speed_bonus += percent;
            }
            TechEffect::ProductionSpeedBonus { percent } => {
                self.production_speed_bonus += percent;
            }
            TechEffect::UnitHpBonus { percent } => {
                self.unit_hp_bonus += percent;
            }
            TechEffect::UnitAttackBonus { amount } => {
                self.unit_attack_bonus += amount;
            }
            TechEffect::BoostBonus { resource, percent } => {
                *self.boost_bonus.entry(*resource).or_insert(0) += percent;
            }
            TechEffect::CityLimitBonus { amount } => self.city_limit_bonus += amount,
            TechEffect::BorderBonus { tiles } => self.border_bonus += tiles,
            TechEffect::StorageBonus { amount } => self.storage_bonus += amount,
            TechEffect::ResearchDiscount { percent } => self.research_discount += percent,
            // Raises the cap once, when researched (`production_system`).
            TechEffect::PopulationCapBonus { .. } => {}
            TechEffect::UnlockUnit { .. } | TechEffect::UnlockBuilding { .. } => {
                // Handled elsewhere (unlock tracking)
            }
        }
    }

    /// Get the gather rate multiplier for a resource (1.0 = normal, 1.1 = +10%)
    pub fn gather_rate_multiplier(&self, resource: ResourceType) -> f32 {
        let bonus = self.gather_rate_bonus.get(&resource).copied().unwrap_or(0);
        1.0 + (bonus as f32 / 100.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::UnitType;

    #[test]
    fn embedded_data_loads() {
        let data =
            GameData::load(TECHS_ROE, UNITS_ROE, BUILDINGS_ROE).expect("embedded .roe files parse");
        for unit_type in UnitType::ALL {
            assert!(data.unit_defs.for_type(unit_type).is_some());
        }
        for building_type in shared::BuildingType::ALL {
            assert!(data.building_defs.for_type(building_type).is_some());
        }
        assert!(data.tech_tree.get_age("dark_age").is_some());
        assert!(data.tech_tree.get_tech("science_1").is_some());
        // Every tech's prerequisites and age exist, and it is researched at
        // a building that researches.
        for tech in &data.tech_tree.techs {
            for required in &tech.requires {
                assert!(data.tech_tree.get_tech(required).is_some(), "{required}");
            }
            if let Some(age) = &tech.required_age {
                assert!(data.tech_tree.get_age(age).is_some(), "{age}");
            }
            let at = data.building_defs.for_type(tech.researched_at);
            assert!(at.is_some_and(|def| def.researches), "{}", tech.id);
        }
        for age in &data.tech_tree.ages {
            let at = data.building_defs.for_type(age.researched_at);
            assert!(at.is_some_and(|def| def.researches), "{}", age.id);
        }
    }

    #[test]
    fn some_buildings_are_unlocked_by_library_research() {
        use shared::BuildingType::*;
        let data = GameData::embedded();
        let unlock = |building| {
            data.building_defs
                .for_type(building)
                .unwrap()
                .unlocked_by
                .clone()
        };
        // The basics are there from the start.
        for building in [
            TownCenter, Farm, LumberCamp, Mine, Barracks, Library, Dockyard,
        ] {
            assert_eq!(unlock(building), None, "{building:?}");
        }
        assert_eq!(unlock(Granary).as_deref(), Some("commerce_1"));
        assert_eq!(unlock(University).as_deref(), Some("science_1"));
        assert_eq!(unlock(Stable).as_deref(), Some("military_1"));
        assert_eq!(unlock(SiegeFactory).as_deref(), Some("military_2"));
        let commerce: Vec<_> = data
            .unlocked_by("commerce_1")
            .iter()
            .map(|def| def.building_type)
            .collect();
        assert_eq!(commerce, vec![Granary, LumberMill, Smelter]);
        // Locked until researched.
        let granary = data.building_defs.for_type(Granary).unwrap();
        assert_eq!(granary.locked_for(&[]), Some("commerce_1"));
        assert_eq!(granary.locked_for(&["commerce_1".to_owned()]), None);
    }

    #[test]
    fn an_unlock_must_name_a_technology_researched_somewhere_unlocked() {
        let unknown = BUILDINGS_ROE.replacen(
            "unlocked_by: Some(\"commerce_1\")",
            "unlocked_by: Some(\"alchemy\")",
            1,
        );
        let err = GameData::load(TECHS_ROE, UNITS_ROE, &unknown)
            .err()
            .unwrap();
        assert!(err.contains("alchemy"), "{err}");
        // A library that research at a library would unlock: never.
        let circular = BUILDINGS_ROE.replacen(
            "            building_type: Library,\n",
            "            building_type: Library,\n            unlocked_by: Some(\"science_1\"),\n",
            1,
        );
        assert_ne!(circular, BUILDINGS_ROE);
        assert!(GameData::load(TECHS_ROE, UNITS_ROE, &circular).is_err());
    }

    #[test]
    fn each_line_is_a_ladder_at_one_building() {
        let tree = GameData::embedded().tech_tree;
        let mut lines: Vec<&str> = tree
            .techs
            .iter()
            .filter_map(|t| t.line.as_deref())
            .collect();
        lines.dedup();
        for line in lines {
            let levels: Vec<_> = tree
                .techs
                .iter()
                .filter(|t| t.line.as_deref() == Some(line))
                .collect();
            assert!(levels.len() >= 2, "{line}");
            assert!(levels[0].requires.is_empty(), "{line}");
            for pair in levels.windows(2) {
                assert_eq!(pair[1].requires, [pair[0].id.clone()], "{line}");
                assert_eq!(pair[1].researched_at, pair[0].researched_at, "{line}");
            }
        }
        // Each city building has upgrades to research, and the library
        // has its four lines.
        for building in [
            shared::BuildingType::Granary,
            shared::BuildingType::LumberMill,
            shared::BuildingType::Smelter,
        ] {
            assert_eq!(tree.offered_at(building, &[]).len(), 1, "{building:?}");
        }
        let library = tree.offered_at(shared::BuildingType::Library, &[]);
        let lines: Vec<_> = library.iter().filter_map(|t| t.line.as_deref()).collect();
        assert_eq!(lines, ["military", "civic", "commerce", "science"]);
    }

    #[test]
    fn modifiers_add_up_what_was_researched() {
        let tree = GameData::embedded().tech_tree;
        let done: Vec<String> = ["civic_1", "civic_2", "commerce_1", "granary_1", "granary_2"]
            .map(String::from)
            .into();
        let mods = Modifiers::from_techs(&done, &tree);
        assert_eq!(mods.city_limit(), shared::BASE_CITY_LIMIT + 2);
        assert_eq!(mods.border_radius(), shared::BORDER_RADIUS + 4.0);
        assert_eq!(mods.storage_bonus, 200);
        assert_eq!(mods.boost_bonus(ResourceType::Food), 75);
        assert_eq!(mods.boost_bonus(ResourceType::Wood), 0);
    }
}
