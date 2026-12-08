//! Unit data definitions

use std::collections::BTreeMap;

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
    /// Attack against the unit types it counters, in percent of its usual
    /// attack (150 is half as much again).
    #[serde(default)]
    pub bonus_vs: BTreeMap<UnitType, u32>,
    /// Attack against buildings, in percent of its usual attack.
    #[serde(default = "half")]
    pub vs_buildings: u32,
    /// Attack against units it has no `bonus_vs` for, in percent of its
    /// usual attack (a siege engine's stones are made for walls).
    #[serde(default = "whole")]
    pub vs_units: u32,
    /// Whether it crosses water by itself, rowing a little boat, while its
    /// owner has a finished dockyard (citizens, scouts, caravans). Other
    /// land units cross aboard a transport.
    #[serde(default)]
    pub crosses_water: bool,
    /// How much population of land units it carries across water (a
    /// transport; see `GameCommand::Board`). 0 for everything else.
    #[serde(default)]
    pub carries: u32,
    /// Which of its type's tiers this is, from 1: a type's tiers are its
    /// name and numbers in each era. Research at its building
    /// (`Effect::UnitUpgrade`) moves a player on to the next, and promotes
    /// every one they have.
    #[serde(default = "first_tier")]
    pub tier: u8,
    /// Whether it trades: walks between two of its owner's trade posts in
    /// different cities and is paid in gold at each end (a caravan; see
    /// `GameCommand::Trade`).
    #[serde(default)]
    pub trades: bool,
    /// Whether it camps at rare resource sites, bringing its owner the
    /// rare (a merchant; see `GameCommand::Exploit`).
    #[serde(default)]
    pub exploits: bool,
    /// Where it stands in a formation, front to back.
    #[serde(default)]
    pub rank: shared::FormationRank,
}

fn first_tier() -> u8 {
    1
}

fn half() -> u32 {
    50
}

fn whole() -> u32 {
    100
}

/// Attacks with a longer reach than this, in tiles, are missiles.
pub const MELEE_RANGE: f32 = 1.0;

/// A fishing boat's catch per minute while casting its nets at a fish site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FishingDef {
    pub food_per_minute: u32,
    pub gold_per_minute: u32,
}

impl UnitDef {
    /// Whether it carries land units across water (a transport).
    pub fn is_transport(&self) -> bool {
        self.carries > 0
    }

    /// Whether it may go aboard a transport: a land unit.
    pub fn boards(&self) -> bool {
        self.domain == Domain::Land
    }

    /// Whether it fights at all.
    pub fn fights(&self) -> bool {
        self.attack > 0
    }

    /// Whether its blows are missiles (arrows) rather than melee.
    pub fn is_ranged(&self) -> bool {
        self.attack_range > MELEE_RANGE
    }

    /// Damage one blow does to a unit of `target` with `armor`, with
    /// `bonus` added to the attack (from techs).
    pub fn damage_to_unit(&self, target: UnitType, armor: u32, bonus: i32) -> u32 {
        let percent = self.bonus_vs.get(&target).copied().unwrap_or(self.vs_units);
        blow(self.attack, bonus, percent, armor)
    }

    /// Damage one blow does to a building with `armor`.
    pub fn damage_to_building(&self, armor: u32, bonus: i32) -> u32 {
        blow(self.attack, bonus, self.vs_buildings, armor)
    }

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

/// Whether two tiers of a unit type do the same kind of thing, so that what
/// they share can be read from the first: the place they take, where they
/// go, what they gather, whether they explore, suffer attrition, board
/// boats, trade, fight and shoot.
fn same_shape(a: &UnitDef, b: &UnitDef) -> bool {
    a.population == b.population
        && a.domain == b.domain
        && a.fishing.is_some() == b.fishing.is_some()
        && a.explores == b.explores
        && a.attrition_immune == b.attrition_immune
        && a.crosses_water == b.crosses_water
        && a.carries == b.carries
        && a.trades == b.trades
        && a.exploits == b.exploits
        && a.fights() == b.fights()
        && a.is_ranged() == b.is_ranged()
        && a.rank == b.rank
}

/// Integer damage: (attack + bonus) × percent / 100, less armour, at least 1.
pub(crate) fn blow(attack: u32, bonus: i32, percent: u32, armor: u32) -> u32 {
    let attack = (i64::from(attack) + i64::from(bonus)).max(0) as u64;
    let raw = attack * u64::from(percent) / 100;
    raw.saturating_sub(u64::from(armor)).max(1) as u32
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

    /// The first tier of a unit type: what every tier shares (population,
    /// domain, what it does) is read from it. Always present once
    /// [`Self::validate`] passed.
    pub fn for_type(&self, unit_type: UnitType) -> Option<&UnitDef> {
        self.for_tier(unit_type, 1)
    }

    /// A unit type at `tier`, or at its highest tier below that.
    pub fn for_tier(&self, unit_type: UnitType, tier: u8) -> Option<&UnitDef> {
        self.units
            .iter()
            .filter(|u| u.unit_type == unit_type && u.tier <= tier)
            .max_by_key(|u| u.tier)
    }

    /// How many tiers a unit type has.
    pub fn tiers(&self, unit_type: UnitType) -> u8 {
        self.units
            .iter()
            .filter(|u| u.unit_type == unit_type)
            .map(|u| u.tier)
            .max()
            .unwrap_or(0)
    }

    /// Check that commands, which name units by `UnitType`, resolve to one
    /// definition per tier, tiers 1, 2, 3… that all do the same kind of
    /// thing, and that the numbers are usable by the sim.
    pub fn validate(&self) -> Result<(), String> {
        for unit_type in UnitType::ALL {
            let mut tiers: Vec<u8> = self
                .units
                .iter()
                .filter(|u| u.unit_type == unit_type)
                .map(|u| u.tier)
                .collect();
            tiers.sort_unstable();
            if tiers.is_empty() {
                return Err(format!(
                    "expected a unit definition for {unit_type:?}, found none"
                ));
            }
            if !tiers.iter().copied().eq(1..=tiers.len() as u8) {
                return Err(format!(
                    "{unit_type:?}'s tiers are {tiers:?}: expected one each of 1, 2, 3…"
                ));
            }
            let first = self.for_type(unit_type).expect("tier 1");
            for other in self.units.iter().filter(|u| u.unit_type == unit_type) {
                if !same_shape(first, other) {
                    return Err(format!(
                        "'{}' must be the same kind of unit as '{}' (population, domain, \
                         fishing, exploring, attrition, water, carrying, trade, rares, fighting, \
                         range, rank)",
                        other.id, first.id
                    ));
                }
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
            if unit.trades && unit.fights() {
                return Err(format!("unit '{}' trades, so it can't fight", unit.id));
            }
            if unit.exploits && (unit.fights() || unit.domain != Domain::Land) {
                return Err(format!(
                    "unit '{}' camps at rare resources, so it must be a land unit that doesn't fight",
                    unit.id
                ));
            }
            if unit.carries > 0 && (unit.domain != Domain::Sea || unit.fights()) {
                return Err(format!(
                    "unit '{}' carries others, so it must be a ship that doesn't fight",
                    unit.id
                ));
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
    const MILITIA: &str = r#"(id: "militia", name: "Militia", unit_type: Infantry,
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

    const ARMY: &str = r#"(id: "archer", name: "Archer", unit_type: Archer, cost: (wood: 50),
        train_time_ticks: 50, hp: 35, speed: 3.5, sight: 9.0, attack: 5, attack_range: 5.0,
        attack_cooldown_ticks: 30, armor: 0, population: 1, bonus_vs: {Infantry: 150},
        vs_buildings: 25),
        (id: "cavalry", name: "Cavalry", unit_type: Cavalry, cost: (food: 100),
        train_time_ticks: 60, hp: 90, speed: 5.5, sight: 9.0, attack: 8, attack_range: 0.5,
        attack_cooldown_ticks: 20, armor: 1, population: 1),
        (id: "mounted_archer", name: "Mounted Archer", unit_type: MountedArcher,
        cost: (food: 80), train_time_ticks: 60, hp: 55, speed: 5.5, sight: 10.0, attack: 5,
        attack_range: 4.0, attack_cooldown_ticks: 30, armor: 0, population: 1)"#;

    const SIEGE: &str = r#"(id: "catapult", name: "Catapult", unit_type: Catapult,
        cost: (wood: 160, stone: 80), train_time_ticks: 140, hp: 140, speed: 2.0, sight: 9.0,
        attack: 18, attack_range: 7.0, attack_cooldown_ticks: 80, armor: 3, population: 3,
        vs_buildings: 300, vs_units: 60),
        (id: "trebuchet", name: "Trebuchet", unit_type: Trebuchet, cost: (wood: 260),
        train_time_ticks: 200, hp: 200, speed: 1.4, sight: 11.0, attack: 40, attack_range: 11.0,
        attack_cooldown_ticks: 130, armor: 4, population: 4, vs_buildings: 400, vs_units: 25)"#;

    const CARAVAN: &str = r#"(id: "caravan", name: "Caravan", unit_type: Caravan,
        cost: (food: 60, wood: 80), train_time_ticks: 60, hp: 80, speed: 2.5, sight: 6.0,
        attack: 0, attack_range: 0.0, attack_cooldown_ticks: 30, armor: 0, population: 1,
        trades: true, crosses_water: true)"#;

    const TRANSPORT: &str = r#"(id: "transport", name: "Transport", unit_type: Transport,
        cost: (wood: 150), train_time_ticks: 90, hp: 250, speed: 3.4, sight: 7.0, attack: 0,
        attack_range: 0.0, attack_cooldown_ticks: 30, armor: 2, population: 1, domain: Sea,
        carries: 10)"#;

    const MERCHANT: &str = r#"(id: "merchant", name: "Merchant", unit_type: Merchant,
        cost: (food: 50, gold: 40), train_time_ticks: 80, hp: 70, speed: 2.8, sight: 6.0,
        attack: 0, attack_range: 0.0, attack_cooldown_ticks: 30, armor: 1, population: 1,
        exploits: true, crosses_water: true)"#;

    #[test]
    fn one_definition_per_unit_type_is_accepted() {
        let defs = UnitDefs::from_ron(&format!(
            "UnitDefs(units: [{CITIZEN}, {MILITIA}, {BOATS_AND_SCHOLAR}, {SCOUT}, {ARMY}, {SIEGE}, {CARAVAN}, {TRANSPORT}, {MERCHANT}])"
        ))
        .expect("valid defs");
        // Only the caravan trades, and only the merchant camps at rares.
        for def in &defs.units {
            assert_eq!(def.trades, def.unit_type == UnitType::Caravan);
            assert_eq!(def.exploits, def.unit_type == UnitType::Merchant);
        }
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
        assert_eq!(defs.for_type(UnitType::Infantry).unwrap().id, "militia");
        // Counters and the default against buildings.
        let archer = defs.for_type(UnitType::Archer).unwrap();
        assert!(archer.is_ranged());
        assert_eq!(archer.damage_to_unit(UnitType::Infantry, 1, 0), 6);
        assert_eq!(archer.damage_to_unit(UnitType::Cavalry, 1, 0), 4);
        assert_eq!(archer.damage_to_building(2, 0), 1);
        let cavalry = defs.for_type(UnitType::Cavalry).unwrap();
        assert!(!cavalry.is_ranged());
        assert_eq!(cavalry.vs_buildings, 50);
        assert_eq!(cavalry.damage_to_building(0, 2), 5);
        assert!(!defs.for_type(UnitType::Scout).unwrap().fights());
        // Siege engines: heavy against buildings, light against soldiers.
        // Only those who say so cross water by themselves (the caravan
        // here); the rest go aboard a transport.
        let catapult = defs.for_type(UnitType::Catapult).unwrap();
        assert!(catapult.is_ranged());
        assert_eq!(catapult.damage_to_building(2, 0), 52);
        assert_eq!(catapult.damage_to_unit(UnitType::Infantry, 1, 0), 9);
        assert!(!catapult.crosses_water);
        assert!(!cavalry.crosses_water);
        assert!(defs.for_type(UnitType::Caravan).unwrap().crosses_water);
        let transport = defs.for_type(UnitType::Transport).unwrap();
        assert!(transport.is_transport() && !transport.boards());
        assert!(cavalry.boards() && catapult.boards() && !cavalry.is_transport());
        assert_eq!(cavalry.vs_units, 100);
        let trebuchet = defs.for_type(UnitType::Trebuchet).unwrap();
        assert_eq!(trebuchet.damage_to_building(2, 0), 158);
        assert_eq!(trebuchet.damage_to_unit(UnitType::Infantry, 1, 0), 9);
    }

    #[test]
    fn missing_unit_type_is_rejected() {
        let err = UnitDefs::from_ron(&format!("UnitDefs(units: [{CITIZEN}])")).unwrap_err();
        assert!(err.contains("Infantry"), "{err}");
    }

    #[test]
    fn two_definitions_of_one_tier_are_rejected() {
        let second = MILITIA.replace("militia", "man_at_arms");
        let err = UnitDefs::from_ron(&format!(
            "UnitDefs(units: [{CITIZEN}, {MILITIA}, {second}])"
        ))
        .unwrap_err();
        assert!(err.contains("[1, 1]"), "{err}");
    }

    #[test]
    fn a_unit_type_has_tiers_one_after_another_of_the_same_kind() {
        let all = |extra: &str| {
            format!(
                "UnitDefs(units: [{CITIZEN}, {MILITIA}, {BOATS_AND_SCHOLAR}, {SCOUT}, {ARMY}, {SIEGE}, {CARAVAN}, {TRANSPORT}, {MERCHANT}{extra}])"
            )
        };
        let pikeman = MILITIA
            .replace("\"militia\"", "\"pikeman\"")
            .replace("hp: 40", "hp: 70")
            .replace("population: 1)", "population: 1, tier: 2)");
        let defs = UnitDefs::from_ron(&all(&format!(", {pikeman}"))).expect("valid tiers");
        assert_eq!(defs.tiers(UnitType::Infantry), 2);
        assert_eq!(defs.tiers(UnitType::Archer), 1);
        assert_eq!(defs.for_type(UnitType::Infantry).unwrap().id, "militia");
        assert_eq!(defs.for_tier(UnitType::Infantry, 2).unwrap().hp, 70);
        // Past its last tier, its last.
        assert_eq!(defs.for_tier(UnitType::Infantry, 4).unwrap().id, "pikeman");
        // A tier skipped.
        let skipped = pikeman.replace("tier: 2", "tier: 3");
        assert!(UnitDefs::from_ron(&all(&format!(", {skipped}"))).is_err());
        // A tier that takes more room, or shoots where the first didn't.
        let bigger = pikeman.replace("population: 1,", "population: 2,");
        assert!(UnitDefs::from_ron(&all(&format!(", {bigger}"))).is_err());
        let shooting = pikeman.replace("attack_range: 0.5", "attack_range: 4.0");
        assert!(UnitDefs::from_ron(&all(&format!(", {shooting}"))).is_err());
        // A tier that trades where the first didn't.
        let trading = pikeman.replace("tier: 2)", "tier: 2, trades: true)");
        assert!(UnitDefs::from_ron(&all(&format!(", {trading}"))).is_err());
    }

    #[test]
    fn a_trader_never_fights() {
        let armed = CARAVAN.replace("attack: 0,", "attack: 2,");
        let err = UnitDefs::from_ron(&format!(
            "UnitDefs(units: [{CITIZEN}, {MILITIA}, {BOATS_AND_SCHOLAR}, {SCOUT}, {ARMY}, {SIEGE}, {armed}, {TRANSPORT}, {MERCHANT}])"
        ))
        .unwrap_err();
        assert!(err.contains("trades"), "{err}");
    }

    #[test]
    fn only_a_ship_that_never_fights_carries_others() {
        let all = |transport: &str| {
            format!(
                "UnitDefs(units: [{CITIZEN}, {MILITIA}, {BOATS_AND_SCHOLAR}, {SCOUT}, {ARMY}, {SIEGE}, {CARAVAN}, {transport}, {MERCHANT}])"
            )
        };
        assert!(UnitDefs::from_ron(&all(TRANSPORT)).is_ok());
        let armed = TRANSPORT.replace("attack: 0,", "attack: 4,");
        let err = UnitDefs::from_ron(&all(&armed)).unwrap_err();
        assert!(err.contains("carries"), "{err}");
        let ashore = TRANSPORT.replace("domain: Sea,", "");
        assert!(UnitDefs::from_ron(&all(&ashore)).is_err());
    }

    #[test]
    fn a_merchant_never_fights() {
        let all = |merchant: &str| {
            format!(
                "UnitDefs(units: [{CITIZEN}, {MILITIA}, {BOATS_AND_SCHOLAR}, {SCOUT}, {ARMY}, {SIEGE}, {CARAVAN}, {TRANSPORT}, {merchant}])"
            )
        };
        assert!(UnitDefs::from_ron(&all(MERCHANT)).is_ok());
        let armed = MERCHANT.replace("attack: 0,", "attack: 3,");
        let err = UnitDefs::from_ron(&all(&armed)).unwrap_err();
        assert!(err.contains("rare"), "{err}");
    }
}
