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
        Ok(Self {
            tech_tree,
            unit_defs,
            building_defs,
        })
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
        let mods = self.get_mut(player_id);
        *mods = Modifiers::default();

        for tech_id in researched_techs {
            if let Some(tech) = tech_tree.get_tech(tech_id) {
                for effect in &tech.effects {
                    mods.apply_effect(effect);
                }
            }
        }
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
}

impl Modifiers {
    /// Create default modifiers (no bonuses)
    pub fn new() -> Self {
        Self::default()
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
        let data = GameData::load(TECHS_ROE, UNITS_ROE, BUILDINGS_ROE)
            .expect("embedded .roe files parse");
        for unit_type in UnitType::ALL {
            assert!(data.unit_defs.for_type(unit_type).is_some());
        }
        for building_type in shared::BuildingType::ALL {
            assert!(data.building_defs.for_type(building_type).is_some());
        }
        assert!(data.tech_tree.get_age("dark_age").is_some());
        assert!(data.tech_tree.get_tech("irrigation").is_some());
        // Every tech's prerequisites and age exist.
        for tech in &data.tech_tree.techs {
            for required in &tech.requires {
                assert!(data.tech_tree.get_tech(required).is_some(), "{required}");
            }
            if let Some(age) = &tech.required_age {
                assert!(data.tech_tree.get_age(age).is_some(), "{age}");
            }
        }
    }
}
