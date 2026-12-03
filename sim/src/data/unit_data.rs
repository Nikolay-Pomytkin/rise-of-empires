//! Unit data definitions

use serde::{Deserialize, Serialize};
use shared::{Domain, ResourceBundle, UnitType};

/// Unit definition loaded from data files
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitDef {
    pub id: String,
    pub name: String,
    pub unit_type: UnitType,
    pub cost: ResourceBundle,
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
    pub cost_step: ResourceBundle,
    /// Where it goes: land (the default) or sea.
    #[serde(default)]
    pub domain: Domain,
    /// What it catches each minute at a fish site (fishing boats).
    #[serde(default)]
    pub fishing: Option<FishingDef>,
    /// Whether it can be sent to explore by itself (`GameCommand::Explore`).
    #[serde(default)]
    pub explores: bool,
    /// Whether it is spared attrition inside other players' borders.
    #[serde(default)]
    pub attrition_immune: bool,
}

/// A fishing boat's catch per minute while casting its nets at a fish site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FishingDef {
    pub food_per_minute: u32,
    pub gold_per_minute: u32,
}

impl UnitDef {
    /// The price of the next one for a player who has ordered `ordered`.
    pub fn cost_for(&self, ordered: u32) -> ResourceBundle {
        let mut cost = self.cost;
        for resource in shared::ResourceType::ALL {
            let step = self.cost_step.get(resource).saturating_mul(ordered);
            cost.set(resource, cost.get(resource).saturating_add(step));
        }
        cost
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

    const BOATS_AND_SCHOLAR: &str = r#"(id: "fishing_boat", name: "Fishing Boat",
        unit_type: FishingBoat, cost: (wood: 60), train_time_ticks: 60, hp: 60, speed: 3.0,
        sight: 7.0, attack: 0, attack_range: 0.0, attack_cooldown_ticks: 30, armor: 0,
        population: 1, domain: Sea, fishing: Some((food_per_minute: 24, gold_per_minute: 12))),
        (id: "galley", name: "Galley", unit_type: Warship, cost: (wood: 140, gold: 60),
        train_time_ticks: 120, hp: 300, speed: 3.2, sight: 9.0, attack: 10, attack_range: 5.0,
        attack_cooldown_ticks: 40, armor: 2, population: 2, domain: Sea),
        (id: "scholar", name: "Scholar", unit_type: Scholar, cost: (food: 40, gold: 40),
        train_time_ticks: 80, hp: 20, speed: 3.0, sight: 5.0, attack: 0, attack_range: 0.5,
        attack_cooldown_ticks: 30, armor: 0, population: 1)"#;

    const SCOUT: &str = r#"(id: "scout", name: "Scout", unit_type: Scout, cost: (food: 50),
        train_time_ticks: 40, hp: 30, speed: 5.5, sight: 12.0, attack: 0, attack_range: 0.5,
        attack_cooldown_ticks: 30, armor: 0, population: 1, explores: true,
        attrition_immune: true)"#;

    #[test]
    fn one_definition_per_unit_type_is_accepted() {
        let defs = UnitDefs::from_ron(&format!(
            "UnitDefs(units: [{CITIZEN}, {MILITIA}, {BOATS_AND_SCHOLAR}, {SCOUT}])"
        ))
        .expect("valid defs");
        // Only the scout explores and is spared attrition.
        for def in &defs.units {
            let scout = def.unit_type == UnitType::Scout;
            assert_eq!((def.explores, def.attrition_immune), (scout, scout));
        }
        let galley = defs.for_type(UnitType::Warship).unwrap();
        assert_eq!(galley.cost, ResourceBundle::new(0, 140, 0).with_gold(60));
        assert_eq!(galley.domain, Domain::Sea);
        assert!(defs
            .for_type(UnitType::FishingBoat)
            .unwrap()
            .fishing
            .is_some());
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
