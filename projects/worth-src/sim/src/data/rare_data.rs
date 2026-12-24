//! Rare resources' definitions (`assets/data/rares.roe`; see
//! `shared::rares`).

use serde::{Deserialize, Serialize};
use shared::{Effect, Rare, RareDef};

use crate::data::TechTree;

const RARES_ROE: &str = include_str!("../../../assets/data/rares.roe");

/// Every rare's definition, one each.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RareDefs {
    pub rares: Vec<RareDef>,
}

impl RareDefs {
    /// Parse rare definitions from a RON string (checked against the ages
    /// by [`RareDefs::validate`]).
    pub fn from_ron(data: &str) -> Result<Self, String> {
        ron::from_str(data).map_err(|err| err.to_string())
    }

    /// The rares compiled into this build.
    pub fn embedded() -> Result<Self, String> {
        Self::from_ron(&crate::data::game_data::lab_data("rares", RARES_ROE))
    }

    pub fn get(&self, rare: Rare) -> Option<&RareDef> {
        self.rares.iter().find(|def| def.rare == rare)
    }

    /// Every rare defined once, revealed in an age that exists, and giving
    /// only effects a rare may give ([`rare_effect`]).
    pub fn validate(&self, tree: &TechTree) -> Result<(), String> {
        for rare in Rare::ALL {
            let count = self.rares.iter().filter(|def| def.rare == rare).count();
            if count != 1 {
                return Err(format!("{rare:?} is defined {count} times: expected once"));
            }
        }
        for def in &self.rares {
            if tree.get_age(&def.revealed_in).is_none() {
                return Err(format!(
                    "{} is revealed in unknown age '{}'",
                    def.name, def.revealed_in
                ));
            }
            if def.per_minute == 0 && def.effects.is_empty() {
                return Err(format!("{} gives nothing", def.name));
            }
            if let Some(effect) = def.effects.iter().find(|e| !rare_effect(e)) {
                return Err(format!("{} can't give {effect:?}", def.name));
            }
        }
        Ok(())
    }
}

/// Whether a rare may give `effect`: one that lasts while it is held and
/// goes cleanly when it is lost. Nothing that moves borders or the city
/// limit (a lost rare would leave buildings stranded), unlocks or upgrades,
/// raises population or hit points, or spares a unit attrition.
pub fn rare_effect(effect: &Effect) -> bool {
    crate::data::standing_effect(effect)
        && !matches!(
            effect,
            Effect::CityLimitBonus { .. }
                | Effect::BorderBonus { .. }
                | Effect::CityDefenceBonus { .. }
                | Effect::Taxation { .. }
                | Effect::NoAttrition
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::GameData;

    #[test]
    fn the_embedded_rares_are_valid() {
        let data = GameData::embedded();
        data.rares.validate(&data.tech_tree).expect("rares.roe");
        for rare in Rare::ALL {
            let def = data.rares.get(rare).unwrap();
            // Every one has a bonus a player can read.
            assert!(!def.effects.is_empty(), "{rare:?}");
            for effect in &def.effects {
                assert!(effect.describe().is_some(), "{rare:?}: {effect:?}");
            }
        }
    }

    #[test]
    fn a_rare_that_moves_borders_is_refused() {
        let data = GameData::embedded();
        let mut rares = data.rares.clone();
        rares.rares[0]
            .effects
            .push(Effect::BorderBonus { tiles: 2 });
        assert!(rares.validate(&data.tech_tree).is_err());
        let mut rares = data.rares.clone();
        rares.rares.pop();
        assert!(rares.validate(&data.tech_tree).is_err());
        let mut rares = data.rares.clone();
        rares.rares[0].revealed_in = "bronze_age".into();
        assert!(rares.validate(&data.tech_tree).is_err());
    }
}
