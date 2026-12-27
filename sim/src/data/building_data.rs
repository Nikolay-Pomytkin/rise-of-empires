//! Building definitions, loaded from `assets/data/buildings.roe`.

use serde::{Deserialize, Serialize};
use shared::{BuildingDef, BuildingType, Placement};

/// The furthest a building may shoot, in tiles from its walls: combat looks
/// for targets in buckets, and a reach this long still finds them cheaply.
pub const MAX_BUILDING_RANGE: f32 = 16.0;
/// The most arrows one volley may have.
pub const MAX_ARROWS: u32 = 20;
/// The most tiles a building may push its city's border.
pub const MAX_BORDER_PUSH: u32 = 12;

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
            if let Some(work) = b.work {
                if !(1..=2).contains(&work.workers_per_node)
                    || (work.workers_per_node > 1 && !work.per_node)
                {
                    return Err(format!(
                        "building '{name}': workers_per_node is 1 or 2, and 2 only with per_node"
                    ));
                }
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
            if b.is_wonder() != b.building_type.is_wonder() {
                return Err(format!(
                    "building '{name}' is a wonder in the data but not in BuildingType::WONDERS, or the other way round"
                ));
            }
            // A wonder changes hands only with its city, so it stands in one.
            if b.is_wonder() && !b.city_only {
                return Err(format!("wonder '{name}' must be city_only"));
            }
            for effect in &b.effects {
                // Research's once-only, unlock and upgrade effects mean
                // nothing on a building; unit hit points aren't applied
                // anywhere yet; religion and taxation are a temple's
                // research.
                if matches!(
                    effect,
                    shared::Effect::PopulationCapBonus { .. }
                        | shared::Effect::UnlockUnit { .. }
                        | shared::Effect::UnlockBuilding { .. }
                        | shared::Effect::UnitHpBonus { .. }
                        | shared::Effect::UnitUpgrade { .. }
                        | shared::Effect::CityDefenceBonus { .. }
                        | shared::Effect::Project(_)
                        | shared::Effect::Taxation { .. }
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
            for requirement in &b.requires {
                // Something a player can count up to: at least one, of a
                // building that isn't this one, a wonder (one in the world)
                // or a gate (which come with a wall, and count as pieces
                // of it).
                let (_, need) = requirement.progress(&shared::Holdings::default());
                let asks_too_much = requirement.building().is_some_and(|wanted| {
                    wanted == b.building_type || wanted.is_wonder() || wanted == BuildingType::Gate
                });
                if need == 0 || asks_too_much {
                    return Err(format!(
                        "building '{name}' has a requirement nobody can meet: {requirement:?}"
                    ));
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
            let usable = |attack: shared::BuildingAttack| {
                attack.attack > 0
                    && attack.range.is_finite()
                    && attack.range > 0.0
                    && attack.range <= MAX_BUILDING_RANGE
                    && attack.cooldown_ticks > 0
                    && attack.arrows > 0
                    && attack.max_arrows >= attack.arrows
                    && attack.max_arrows <= MAX_ARROWS
            };
            if let Some(attack) = b.attack {
                if !usable(attack) {
                    return Err(format!("building '{name}' has an unusable attack"));
                }
            }
            for guns in &b.anti_air {
                if guns.attack == 0
                    || guns.cooldown_ticks == 0
                    || !guns.range.is_finite()
                    || guns.range <= 0.0
                    || guns.range > MAX_BUILDING_RANGE
                {
                    return Err(format!(
                        "building '{name}' has unusable guns against aircraft"
                    ));
                }
            }
            // The first are there from the start, and no others.
            if b.anti_air
                .iter()
                .enumerate()
                .any(|(index, guns)| guns.from_age.is_none() != (index == 0))
            {
                return Err(format!(
                    "building '{name}': each entry of anti_air but the first needs its from_age"
                ));
            }
            // A gate's fittings: gates only, each once, priced, and what
            // they do usable.
            let mut fitted: Vec<shared::GateUpgrade> = Vec::new();
            for upgrade in &b.gate_upgrades {
                if b.building_type != BuildingType::Gate {
                    return Err(format!(
                        "building '{name}' is no gate, so it can have no gate upgrades"
                    ));
                }
                if upgrade.cost == shared::ResourceBundle::ZERO {
                    return Err(format!(
                        "building '{name}' fits {} for nothing",
                        upgrade.kind.label()
                    ));
                }
                if !usable(upgrade.attack) {
                    return Err(format!(
                        "building '{name}' has an unusable {} fitting",
                        upgrade.kind.label()
                    ));
                }
                if fitted.contains(&upgrade.kind) {
                    return Err(format!(
                        "building '{name}' fits {} twice",
                        upgrade.kind.label()
                    ));
                }
                fitted.push(upgrade.kind);
            }
            if let Some(garrison) = &b.garrison {
                if garrison.capacity == 0 || garrison.units.is_empty() {
                    return Err(format!("building '{name}' has an unusable garrison"));
                }
                // Those inside a workplace are its workers; a garrison isn't.
                if b.work.is_some() {
                    return Err(format!(
                        "building '{name}' can't both hold a garrison and be worked"
                    ));
                }
            }
            if b.border_push > MAX_BORDER_PUSH {
                return Err(format!(
                    "building '{name}' pushes its border more than {MAX_BORDER_PUSH} tiles"
                ));
            }
            let radius = match b.placement {
                Placement::Anywhere => 1.0,
                Placement::NearResource { count, radius, .. } if count > 0 => radius,
                Placement::NearResource { .. } => 0.0,
                Placement::OnDeposit { .. } => 1.0,
                Placement::Coast => 1.0,
            };
            if !radius.is_finite() || radius <= 0.0 {
                return Err(format!("building '{name}' has an unusable placement rule"));
            }
        }
        self.no_circular_requirements()
    }

    /// No building requires, however far round, a building that requires
    /// it: nobody could lay the first of them.
    fn no_circular_requirements(&self) -> Result<(), String> {
        let wanted_by = |kind: BuildingType| -> Vec<BuildingType> {
            self.for_type(kind)
                .map(|def| def.requires.iter().filter_map(|r| r.building()).collect())
                .unwrap_or_default()
        };
        for start in BuildingType::ALL {
            // Everything `start` leads to, however far round.
            let mut seen: Vec<BuildingType> = Vec::new();
            let mut to_visit = wanted_by(start);
            while let Some(kind) = to_visit.pop() {
                if kind == start {
                    let name = self.for_type(start).map_or("?", |def| def.name.as_str());
                    return Err(format!(
                        "building '{name}' requires, however far round, itself"
                    ));
                }
                if !seen.contains(&kind) {
                    seen.push(kind);
                    to_visit.extend(wanted_by(kind));
                }
            }
        }
        Ok(())
    }

    /// Every gate fitting's `required_age` exists, and each `requires` is an
    /// earlier rung on the gate ladder.
    pub fn validate_gate_upgrade_ladder(
        &self,
        age_known: impl Fn(&str) -> bool,
    ) -> Result<(), String> {
        let Some(gate) = self.for_type(BuildingType::Gate) else {
            return Ok(());
        };
        for (index, upgrade) in gate.gate_upgrades.iter().enumerate() {
            if let Some(age) = &upgrade.required_age {
                if !age_known(age) {
                    return Err(format!(
                        "building 'Gate' fits {} but needs unknown age '{age}'",
                        upgrade.kind.label()
                    ));
                }
            }
            if let Some(req) = upgrade.requires {
                let before = gate.gate_upgrades[..index]
                    .iter()
                    .any(|earlier| earlier.kind == req);
                if !before {
                    return Err(format!(
                        "building 'Gate' fits {} but requires {} which is not an earlier rung",
                        upgrade.kind.label(),
                        req.label()
                    ));
                }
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

    #[test]
    fn a_castles_arrows_garrison_and_push_are_checked() {
        let defs = crate::data::GameData::embedded().building_defs;
        let castle = defs.for_type(BuildingType::Castle).unwrap();
        assert!(castle.attack.is_some() && castle.garrison.is_some());
        assert!(castle.border_push > 0);
        let refused = |change: &dyn Fn(&mut shared::BuildingDef)| {
            let mut defs = defs.clone();
            let castle = defs
                .buildings
                .iter_mut()
                .find(|b| b.building_type == BuildingType::Castle)
                .unwrap();
            change(castle);
            defs.validate().is_err()
        };
        assert!(!refused(&|_| {}));
        assert!(refused(&|b| b.attack.as_mut().unwrap().cooldown_ticks = 0));
        assert!(refused(&|b| b.attack.as_mut().unwrap().range = f32::NAN));
        assert!(refused(&|b| b.attack.as_mut().unwrap().max_arrows = 1));
        assert!(refused(&|b| b.garrison.as_mut().unwrap().capacity = 0));
        assert!(refused(&|b| b.garrison.as_mut().unwrap().units.clear()));
        assert!(refused(&|b| b.border_push = MAX_BORDER_PUSH + 1));
    }

    #[test]
    fn a_gates_fittings_are_checked() {
        let defs = crate::data::GameData::embedded().building_defs;
        let gate = defs.for_type(BuildingType::Gate).unwrap();
        assert_eq!(gate.gate_upgrades.len(), 4);
        assert_eq!(
            gate.gate_upgrade(shared::GateUpgrade::Arrows).unwrap().kind,
            shared::GateUpgrade::Arrows
        );
        let refused = |kind: BuildingType, change: &dyn Fn(&mut shared::BuildingDef)| {
            let mut defs = defs.clone();
            let building = defs
                .buildings
                .iter_mut()
                .find(|b| b.building_type == kind)
                .unwrap();
            change(building);
            defs.validate().is_err()
        };
        // The fittings as embedded are usable.
        assert!(!refused(BuildingType::Gate, &|_| {}));
        // Only a gate can have any; a fitting is priced, usable, and once.
        assert!(refused(BuildingType::Castle, &|b| {
            b.gate_upgrades = gate.gate_upgrades.clone();
        }));
        assert!(refused(BuildingType::Gate, &|b| {
            b.gate_upgrades[0].cost = shared::ResourceBundle::ZERO;
        }));
        assert!(refused(BuildingType::Gate, &|b| {
            b.gate_upgrades[0].attack.cooldown_ticks = 0;
        }));
        assert!(refused(BuildingType::Gate, &|b| {
            b.gate_upgrades[0].attack.range = f32::NAN;
        }));
        assert!(refused(BuildingType::Gate, &|b| {
            let again = b.gate_upgrades[0].clone();
            b.gate_upgrades.push(again);
        }));
    }
}
