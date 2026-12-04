//! Building definitions, loaded from `assets/data/buildings.roe`.

use serde::{Deserialize, Serialize};
use shared::{BuildingDef, BuildingType, Placement};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildingDefs {
    pub buildings: Vec<BuildingDef>,
}

impl BuildingDefs {
    /// Parse and validate building definitions from a RON string.
    pub fn from_ron(data: &str) -> Result<Self, String> {
        let defs: BuildingDefs = ron::from_str(data).map_err(|err| err.to_string())?;
        defs.validate()?;
        Ok(defs)
    }

    /// The definition for a building type. Always present once
    /// [`Self::validate`] passed.
    pub fn for_type(&self, building_type: BuildingType) -> Option<&BuildingDef> {
        self.buildings
            .iter()
            .find(|b| b.building_type == building_type)
    }

    /// Check that every `BuildingType` has exactly one definition and that
    /// the numbers are usable by the sim.
    pub fn validate(&self) -> Result<(), String> {
        for building_type in BuildingType::ALL {
            let count = self
                .buildings
                .iter()
                .filter(|b| b.building_type == building_type)
                .count();
            if count != 1 {
                return Err(format!(
                    "expected exactly one building definition for {building_type:?}, found {count}"
                ));
            }
        }
        for b in &self.buildings {
            let name = &b.name;
            if b.footprint == 0 || b.build_ticks == 0 || b.hp == 0 {
                return Err(format!(
                    "building '{name}' needs a footprint, build time and hp"
                ));
            }
            if !b.sight.is_finite() || b.sight <= 0.0 {
                return Err(format!("building '{name}' has invalid sight"));
            }
            if b.per_city == Some(0) {
                return Err(format!("building '{name}' has a per-city limit of 0"));
            }
            if b.max_builders == Some(0) {
                return Err(format!("building '{name}' allows no builders"));
            }
            if b.footprint > shared::MAX_FOOTPRINT {
                return Err(format!(
                    "building '{name}' is wider than {} tiles",
                    shared::MAX_FOOTPRINT
                ));
            }
            // A wonder changes hands only with its city, so it stands in one.
            if b.is_wonder() && !b.city_only {
                return Err(format!("wonder '{name}' must be city_only"));
            }
            for effect in &b.effects {
                // Research's once-only, unlock and upgrade effects mean
                // nothing on a building; unit hit points aren't applied
                // anywhere yet.
                if matches!(
                    effect,
                    shared::Effect::PopulationCapBonus { .. }
                        | shared::Effect::UnlockUnit { .. }
                        | shared::Effect::UnlockBuilding { .. }
                        | shared::Effect::UnitHpBonus { .. }
                        | shared::Effect::UnitUpgrade { .. }
                ) {
                    return Err(format!(
                        "building '{name}' has an effect buildings can't have: {effect:?}"
                    ));
                }
                if let shared::Effect::FreeUnit {
                    every_seconds: 0, ..
                } = effect
                {
                    return Err(format!("building '{name}' sends out units with no wait"));
                }
            }
            if let Some(boost) = b.boost {
                if boost.percent == 0 || boost.percent > 500 {
                    return Err(format!("building '{name}' has a boost outside 1-500%"));
                }
            }
            if let Some(work) = b.work {
                if work.slots == 0 || work.per_minute == 0 {
                    return Err(format!("building '{name}' has an unusable work definition"));
                }
            }
            let radius = match b.placement {
                Placement::Anywhere => 1.0,
                Placement::NearResource { count, radius, .. } if count > 0 => radius,
                Placement::NearResource { .. } => 0.0,
                Placement::NextToDeposit { radius, .. } => radius,
                Placement::Coast => 1.0,
            };
            if !radius.is_finite() || radius <= 0.0 {
                return Err(format!("building '{name}' has an unusable placement rule"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_duplicate_types_are_rejected() {
        let farm = r#"(building_type: Farm, name: "Farm", description: "", cost: (wood: 60),
            build_ticks: 10, hp: 10, footprint: 2, sight: 4.0)"#;
        let err =
            BuildingDefs::from_ron(&format!("BuildingDefs(buildings: [{farm}])")).unwrap_err();
        assert!(err.contains("TownCenter"), "{err}");
    }
}
