//! Unit data definitions

use serde::{Deserialize, Serialize};
use shared::{ResourceBundle, UnitType};

/// Unit definition loaded from data files
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitDef {
    pub id: String,
    pub name: String,
    pub unit_type: UnitType,
    pub cost: UnitCost,
    pub train_time_ticks: u32,
    pub hp: u32,
    pub speed: f32,
    /// How far the unit sees, in tiles. Drives the owner's fog of war.
    pub sight: f32,
    pub attack: u32,
    pub attack_range: f32,
    /// Ticks between attacks
    pub attack_cooldown_ticks: u32,
    pub armor: u32,
    pub population: u32,
    /// Added to the cost for every one of these the player has already
    /// ordered (citizens grow dearer as the population does).
    #[serde(default)]
    pub cost_step: UnitCost,
}

impl UnitDef {
    /// The price of the next one for a player who has ordered `ordered`.
    pub fn cost_for(&self, ordered: u32) -> ResourceBundle {
        let step = |base: u32, step: u32| base.saturating_add(step.saturating_mul(ordered));
        ResourceBundle::new(
            step(self.cost.food, self.cost_step.food),
            step(self.cost.wood, self.cost_step.wood),
            step(self.cost.stone, self.cost_step.stone),
        )
    }
}

/// Cost to train a unit
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UnitCost {
    #[serde(default)]
    pub food: u32,
    #[serde(default)]
    pub wood: u32,
    #[serde(default)]
    pub stone: u32,
}

impl From<UnitCost> for ResourceBundle {
    fn from(cost: UnitCost) -> Self {
        ResourceBundle::new(cost.food, cost.wood, cost.stone)
    }
}

/// Collection of unit definitions
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitDefs {
    pub units: Vec<UnitDef>,
}

impl UnitDefs {
    /// Parse and validate unit definitions from a RON string.
    pub fn from_ron(data: &str) -> Result<Self, String> {
        let defs: UnitDefs = ron::from_str(data).map_err(|err| err.to_string())?;
        defs.validate()?;
        Ok(defs)
    }

    pub fn get(&self, id: &str) -> Option<&UnitDef> {
        self.units.iter().find(|u| u.id == id)
    }

    /// The definition for a unit type. Always present once [`Self::validate`] passed.
    pub fn for_type(&self, unit_type: UnitType) -> Option<&UnitDef> {
        self.units.iter().find(|u| u.unit_type == unit_type)
    }

    /// Check that commands, which name units by `UnitType`, resolve to exactly
    /// one definition and that the numbers are usable by the sim.
    pub fn validate(&self) -> Result<(), String> {
        for unit_type in UnitType::ALL {
            let count = self
                .units
                .iter()
                .filter(|u| u.unit_type == unit_type)
                .count();
            if count != 1 {
                return Err(format!(
                    "expected exactly one unit definition for {unit_type:?}, found {count}"
                ));
            }
        }
        for (index, unit) in self.units.iter().enumerate() {
            if self.units[..index].iter().any(|u| u.id == unit.id) {
                return Err(format!("duplicate unit id '{}'", unit.id));
            }
            if !unit.speed.is_finite() || unit.speed < 0.0 {
                return Err(format!("unit '{}' has invalid speed", unit.id));
            }
            if !unit.sight.is_finite() || unit.sight <= 0.0 {
                return Err(format!("unit '{}' has invalid sight", unit.id));
            }
            if !unit.attack_range.is_finite() || unit.attack_range < 0.0 {
                return Err(format!("unit '{}' has invalid attack_range", unit.id));
            }
            if unit.hp == 0 {
                return Err(format!("unit '{}' has zero hp", unit.id));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CITIZEN: &str = r#"(id: "citizen", name: "Citizen", unit_type: Citizen,
        cost: (food: 50), train_time_ticks: 50, hp: 25, speed: 2.0, sight: 7.0, attack: 3,
        attack_range: 0.5, attack_cooldown_ticks: 30, armor: 0, population: 1)"#;
    const MILITIA: &str = r#"(id: "militia", name: "Militia", unit_type: Soldier,
        cost: (food: 60, wood: 20), train_time_ticks: 42, hp: 40, speed: 2.0, sight: 8.0, attack: 4,
        attack_range: 0.5, attack_cooldown_ticks: 20, armor: 0, population: 1)"#;

    #[test]
    fn one_definition_per_unit_type_is_accepted() {
        let defs = UnitDefs::from_ron(&format!("UnitDefs(units: [{CITIZEN}, {MILITIA}])"))
            .expect("valid defs");
        assert_eq!(defs.for_type(UnitType::Soldier).unwrap().id, "militia");
    }

    #[test]
    fn missing_unit_type_is_rejected() {
        let err = UnitDefs::from_ron(&format!("UnitDefs(units: [{CITIZEN}])")).unwrap_err();
        assert!(err.contains("Soldier"), "{err}");
    }

    #[test]
    fn two_definitions_for_one_unit_type_are_rejected() {
        let second = MILITIA.replace("militia", "man_at_arms");
        let err = UnitDefs::from_ron(&format!(
            "UnitDefs(units: [{CITIZEN}, {MILITIA}, {second}])"
        ))
        .unwrap_err();
        assert!(err.contains("found 2"), "{err}");
    }
}
