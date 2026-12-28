//! Unit data definitions

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use shared::{Domain, EmpireId, PlayerId, ResourceBundle, UnitType};

/// What the client and wiki show for the same tier the simulation uses.
#[derive(Debug, Clone)]
pub struct Signature {
    pub art: shared::SignatureArt,
    pub detail: String,
}

/// Unit definition loaded from data files
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitDef {
    pub id: String,
    pub name: String,
    /// Replacement, unlock and tradeoffs for a signature unit only.
    #[serde(skip)]
    pub signature: Option<Signature>,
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
    /// Whether it keeps its distance: while it loads it rides off from a
    /// slower soldier who would strike it hand to hand, then turns and shoots
    /// again (a mounted archer).
    #[serde(default)]
    pub skirmishes: bool,
    /// Attack against aircraft in flight, in percent of its usual attack; 0
    /// if it can't hit them.
    #[serde(default)]
    pub vs_air: u32,
    /// Guns it has only for aircraft in flight, which fire whatever else it is
    /// about (a Destroyer).
    #[serde(default)]
    pub flak: Option<FlakDef>,
    /// How it flies and what it carries: a squadron of aircraft.
    #[serde(default)]
    pub flight: Option<FlightDef>,
    /// The era its type's first tier belongs to, the same for every tier.
    #[serde(default = "first_tier")]
    pub first_era: u8,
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

/// Guns against aircraft in flight and nothing else, as an anti-air gun's
/// (`anti_air` in buildings.roe).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FlakDef {
    /// Each burst's attack, before the squadron's armour.
    pub attack: u32,
    /// Reach, in tiles.
    pub range: f32,
    /// Ticks between bursts.
    pub cooldown_ticks: u32,
}

/// How a squadron of aircraft flies and what it carries (see
/// `shared::air`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FlightDef {
    /// How far from its base it may be sent, in tiles.
    pub reach: f32,
    /// Bombs it drops on a raid, each a blow of its attack.
    pub bombs: u32,
    /// Oil each flight burns, paid as it takes off.
    pub oil: u32,
    /// Seconds on the ground between flights.
    pub rearm_seconds: u32,
    /// Seconds it circles a place it covers before it turns for home.
    pub cover_seconds: u32,
    /// How fast it flies without bombs, in percent of its speed.
    pub light_percent: u32,
    /// Radius of its turning circle, in tiles, with bombs and without.
    pub turn: f32,
    pub light_turn: f32,
}

impl UnitDef {
    /// The era this tier belongs to.
    pub fn era(&self) -> u8 {
        self.first_era + self.tier - 1
    }

    /// How much of its attack it does to a unit of `target`, in percent.
    pub fn percent_vs(&self, target: UnitType) -> u32 {
        self.bonus_vs.get(&target).copied().unwrap_or(self.vs_units)
    }

    /// Damage one blow does to a squadron in flight with `armor`.
    pub fn damage_to_aircraft(&self, armor: u32, bonus: i32) -> u32 {
        blow(self.attack, bonus, self.vs_air, armor)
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
        blow(self.attack, bonus, self.percent_vs(target), armor)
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
/// go, what they gather, whether they explore, suffer attrition, trade,
/// fly, fight, and the era they begin in. Tanks exchange lances for guns,
/// but a signature unit must still match the weapon class of its own tier.
fn same_shape(a: &UnitDef, b: &UnitDef) -> bool {
    a.population == b.population
        && a.domain == b.domain
        && a.fishing.is_some() == b.fishing.is_some()
        && a.explores == b.explores
        && a.attrition_immune == b.attrition_immune
        && a.trades == b.trades
        && a.exploits == b.exploits
        && a.fights() == b.fights()
        && (a.is_ranged() == b.is_ranged()
            || (a.unit_type == UnitType::Cavalry && a.tier < 4 && b.tier >= 4 && b.is_ranged()))
        && a.skirmishes == b.skirmishes
        && a.rank == b.rank
        && a.flight.is_some() == b.flight.is_some()
        && a.first_era == b.first_era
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
    #[serde(skip)]
    signatures: Vec<(EmpireId, Vec<UnitDef>)>,
    #[serde(skip)]
    by_player: [Option<usize>; shared::MAX_PLAYERS as usize + 1],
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

    /// All replacements in the empire's data order, including future upgrades.
    pub fn signatures(&self, empire: &EmpireId) -> &[UnitDef] {
        self.signatures
            .iter()
            .find(|(id, _)| id == empire)
            .map_or(&[], |(_, defs)| defs)
    }

    pub fn player_signatures(&self, player: PlayerId) -> &[UnitDef] {
        self.by_player
            .get(usize::from(player.0))
            .and_then(|&slot| self.signatures.get(slot?))
            .map_or(&[], |(_, defs)| defs)
    }

    /// Only the exact replacement, also used for upgrade previews.
    pub fn player_signature(&self, player: PlayerId, unit: UnitType, tier: u8) -> Option<&UnitDef> {
        self.player_signatures(player)
            .iter()
            .find(|def| (def.unit_type, def.tier) == (unit, tier))
    }

    /// For orders and combat, use the owner's version of exactly this tier.
    /// A player without a ruler always has the ordinary line.
    pub fn for_player(&self, player: PlayerId, unit: UnitType, tier: u8) -> Option<&UnitDef> {
        self.player_signature(player, unit, tier)
            .or_else(|| self.for_tier(unit, tier))
    }

    /// Derived solely from the roster (including a save's original rulers).
    /// Keep the lookup off the hot path of every unit in every tick.
    pub fn set_rulers<'a>(
        &mut self,
        empires: &super::EmpireData,
        rulers: impl Iterator<Item = (PlayerId, &'a shared::Ruler)>,
    ) {
        self.by_player.fill(None);
        for (player, ruler) in rulers.filter(|(_, ruler)| empires.is_ruler(ruler)) {
            if let Some(slot) = self.by_player.get_mut(usize::from(player.0)) {
                *slot = self
                    .signatures
                    .iter()
                    .position(|(id, _)| id == &ruler.empire);
            }
        }
    }

    /// Compile the sparse changes once, separately from the shared tiers.
    pub(super) fn load_signatures(
        &mut self,
        empires: &super::EmpireData,
        tree: &super::TechTree,
    ) -> Result<(), String> {
        let mut names: BTreeSet<_> = self.units.iter().map(|d| d.name.to_lowercase()).collect();
        let mut looks = BTreeSet::new();
        self.signatures.clear();
        self.by_player.fill(None);
        for empire in empires.all_empires() {
            let [earlier, modern] = empire.unique_units.as_slice() else {
                return Err(format!("{} needs two signature units", empire.name));
            };
            if (earlier.replaces, earlier.tier) == (modern.replaces, modern.tier) {
                return Err(format!("{} replaces the same tier twice", empire.name));
            }
            if earlier.tier >= 4 || modern.tier != 4 {
                return Err(format!(
                    "{} needs its earlier unit first and tier 4 second",
                    empire.name
                ));
            }
            let mut defs = Vec::new();
            for spec in &empire.unique_units {
                let name = spec.name.trim();
                if name.is_empty()
                    || spec.description.trim().is_empty()
                    || !names.insert(name.to_lowercase())
                    || !looks.insert(spec.art.key())
                {
                    return Err(format!(
                        "{} has an empty or duplicate signature '{name}'",
                        empire.name
                    ));
                }
                defs.push(self.compile_signature(spec, tree)?);
            }
            self.signatures.push((empire.id.clone(), defs));
        }
        Ok(())
    }

    fn compile_signature(
        &self,
        spec: &shared::UniqueUnitDef,
        tree: &super::TechTree,
    ) -> Result<UnitDef, String> {
        let name = &spec.name;
        let base = self
            .for_tier(spec.replaces, spec.tier)
            .filter(|d| d.tier == spec.tier && d.unit_type.is_military() && d.flight.is_none())
            .ok_or_else(|| format!("{name} needs an existing land or sea military tier"))?;
        let mut def = base.clone();
        def.name.clone_from(name);
        let s = &spec.stats;
        let change = |value: u32, delta: i32| {
            value
                .checked_add_signed(delta)
                .ok_or_else(|| format!("{name} has an invalid stat change"))
        };
        def.hp = change(def.hp, s.hp)?;
        def.attack = change(def.attack, s.attack)?;
        def.attack_cooldown_ticks = change(def.attack_cooldown_ticks, s.cooldown)?;
        def.armor = change(def.armor, s.armor)?;
        def.cost.food = change(def.cost.food, s.food)?;
        def.attack_range += s.range;
        if !same_shape(base, &def)
            || def.hp == 0
            || def.attack_cooldown_ticks == 0
            || !def.attack_range.is_finite()
            || def.attack_range < 0.0
        {
            return Err(format!("{name} changes its role or has invalid stats"));
        }
        let mut changes = Vec::new();
        for (amount, what) in [
            (s.hp, "health"),
            (s.attack, "attack"),
            (s.armor, "armour"),
            (s.cooldown, "ticks between attacks"),
            (s.food, "food cost"),
        ] {
            if amount != 0 {
                changes.push(format!("{amount:+} {what}"));
            }
        }
        if s.range != 0.0 {
            changes.push(format!("{:+} range", s.range));
        }
        let when = tree.techs.iter().find(|tech| {
            tech.effects.iter().any(|effect| {
                matches!(
                    effect, shared::Effect::UnitUpgrade { unit, tier }
                        if (*unit, *tier) == (def.unit_type, def.tier)
                )
            })
        });
        let age = when.map_or_else(|| tree.first_age(), |tech| tree.age_of_tech(tech));
        if spec.tier == 4 && age.id != "modern_age" {
            return Err(format!("{name} must be researched in the Modern Age"));
        }
        let unlock = when.map_or_else(
            || age.name.clone(),
            |tech| format!("{} · {}", age.name, tech.name),
        );
        let detail = format!(
            "Replaces {} · Tier {} · {unlock}\n{}\n{}",
            base.name,
            def.tier,
            changes.join(" · "),
            spec.description
        );
        def.signature = Some(Signature {
            art: spec.art,
            detail,
        });
        Ok(def)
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
                         range, skirmishing, rank, flying, first era)",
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
            if unit.skirmishes
                && !(unit.fights() && unit.is_ranged() && unit.domain == Domain::Land)
            {
                return Err(format!(
                    "unit '{}' skirmishes, so it must be a land unit that shoots",
                    unit.id
                ));
            }
            if unit.first_era == 0 {
                return Err(format!("unit '{}' begins in no era", unit.id));
            }
            if unit.flight.is_some() != (unit.domain == Domain::Air) {
                return Err(format!(
                    "unit '{}' must have both `flight` and `domain: Air`, or neither",
                    unit.id
                ));
            }
            if let Some(flight) = unit.flight {
                let positive = |v: f32| v.is_finite() && v > 0.0;
                if !unit.fights()
                    || unit.speed <= 0.0
                    || !positive(flight.reach)
                    || !positive(flight.turn)
                    || !positive(flight.light_turn)
                    || flight.bombs == 0
                    || flight.light_percent == 0
                {
                    return Err(format!("unit '{}' has an unusable flight", unit.id));
                }
            }
            if let Some(guns) = unit.flak {
                let reaches = guns.range.is_finite() && guns.range > 0.0;
                if !unit.fights() || !reaches || guns.attack == 0 || guns.cooldown_ticks == 0 {
                    return Err(format!("unit '{}' has unusable flak", unit.id));
                }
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
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_data_rejects_duplicates_wrong_tiers_and_invalid_changes() {
        let mut data = crate::GameData::embedded();
        let check = |change: fn(&mut shared::UniqueUnitDef)| {
            let mut empires = data.empires.clone();
            let romans = empires.empires.get_mut(&EmpireId::new("romans")).unwrap();
            change(&mut romans.unique_units[1]);
            data.unit_defs
                .clone()
                .load_signatures(&empires, &data.tech_tree)
                .unwrap_err()
        };
        assert!(check(|s| s.tier = 1).contains("same tier"));
        assert!(check(|s| s.tier = 3).contains("tier 4"));
        assert!(check(|s| s.replaces = UnitType::Scout).contains("military"));
        assert!(check(|s| s.art = shared::SignatureArt::Legionary).contains("duplicate"));
        assert!(check(|s| s.name = "Tank".into()).contains("duplicate"));
        assert!(check(|s| s.stats.range = 2.).contains("role"));
        assert!(check(|s| s.stats.cooldown = -22).contains("invalid"));
        assert!(check(|s| s.stats.hp = -999).contains("invalid"));
        let tech = data
            .tech_tree
            .techs
            .iter_mut()
            .find(|t| t.id == "infantry_4")
            .unwrap();
        tech.required_age = Some("industrial_age".into());
        assert!(data
            .unit_defs
            .load_signatures(&data.empires, &data.tech_tree)
            .unwrap_err()
            .contains("Modern Age"));
    }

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
        (id: "heavy_warship", name: "War Galley", unit_type: HeavyWarship, cost: (wood: 240, gold: 110),
        train_time_ticks: 200, hp: 500, speed: 2.2, sight: 11.0, attack: 24, attack_range: 8.0,
        attack_cooldown_ticks: 80, armor: 3, population: 4, domain: Sea),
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
        trades: true)"#;

    const MERCHANT: &str = r#"(id: "merchant", name: "Merchant", unit_type: Merchant,
        cost: (food: 50, gold: 40), train_time_ticks: 80, hp: 70, speed: 2.8, sight: 6.0,
        attack: 0, attack_range: 0.0, attack_cooldown_ticks: 30, armor: 1, population: 1,
        exploits: true)"#;

    const SQUADRON: &str = r#"(id: "squadron", name: "Biplanes", unit_type: Squadron,
        cost: (gold: 140, oil: 60), train_time_ticks: 240, hp: 150, speed: 9.0, sight: 9.0,
        attack: 100, attack_range: 3.0, attack_cooldown_ticks: 10, armor: 0, population: 3,
        domain: Air, bonus_vs: {Warship: 100}, vs_buildings: 100, vs_units: 15, vs_air: 12,
        first_era: 3, flight: Some((reach: 150.0, bombs: 3, oil: 10, rearm_seconds: 30,
        cover_seconds: 45, light_percent: 125, turn: 4.0, light_turn: 1.5)))"#;

    #[test]
    fn one_definition_per_unit_type_is_accepted() {
        let defs = UnitDefs::from_ron(&format!(
            "UnitDefs(units: [{CITIZEN}, {MILITIA}, {BOATS_AND_SCHOLAR}, {SCOUT}, {ARMY}, {SIEGE}, {CARAVAN}, {MERCHANT}, {SQUADRON}])"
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
        let catapult = defs.for_type(UnitType::Catapult).unwrap();
        assert!(catapult.is_ranged());
        assert_eq!(catapult.damage_to_building(2, 0), 52);
        assert_eq!(catapult.damage_to_unit(UnitType::Infantry, 1, 0), 9);
        assert_eq!(catapult.domain, Domain::Land);
        assert_eq!(cavalry.domain, Domain::Land);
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
                "UnitDefs(units: [{CITIZEN}, {MILITIA}, {BOATS_AND_SCHOLAR}, {SCOUT}, {ARMY}, {SIEGE}, {CARAVAN}, {MERCHANT}, {SQUADRON}{extra}])"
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
            "UnitDefs(units: [{CITIZEN}, {MILITIA}, {BOATS_AND_SCHOLAR}, {SCOUT}, {ARMY}, {SIEGE}, {armed}, {MERCHANT}, {SQUADRON}])"
        ))
        .unwrap_err();
        assert!(err.contains("trades"), "{err}");
    }

    #[test]
    fn a_merchant_never_fights() {
        let all = |merchant: &str| {
            format!(
                "UnitDefs(units: [{CITIZEN}, {MILITIA}, {BOATS_AND_SCHOLAR}, {SCOUT}, {ARMY}, {SIEGE}, {CARAVAN}, {merchant}, {SQUADRON}])"
            )
        };
        assert!(UnitDefs::from_ron(&all(MERCHANT)).is_ok());
        let armed = MERCHANT.replace("attack: 0,", "attack: 3,");
        let err = UnitDefs::from_ron(&all(&armed)).unwrap_err();
        assert!(err.contains("rare"), "{err}");
    }
    #[test]
    fn only_aircraft_fly_and_a_flight_must_be_usable() {
        let all = |squadron: &str| {
            UnitDefs::from_ron(&format!(
                "UnitDefs(units: [{CITIZEN}, {MILITIA}, {BOATS_AND_SCHOLAR}, {SCOUT}, {ARMY}, {SIEGE}, {CARAVAN}, {MERCHANT}, {squadron}])"
            ))
        };
        let defs = all(SQUADRON).expect("valid");
        let squadron = defs.for_type(UnitType::Squadron).unwrap();
        assert_eq!((squadron.domain, squadron.era()), (Domain::Air, 3));
        // Its bombs, on a building, a ship and a soldier, and its guns.
        assert_eq!(squadron.damage_to_building(2, 0), 98);
        assert_eq!(squadron.damage_to_unit(UnitType::Warship, 2, 0), 98);
        assert_eq!(squadron.damage_to_unit(UnitType::Infantry, 1, 0), 14);
        assert_eq!(squadron.damage_to_aircraft(1, 0), 11);
        // Nothing else flies, or is of a later era unless it says so.
        let militia = defs.for_type(UnitType::Infantry).unwrap();
        assert_eq!((militia.vs_air, militia.era()), (0, 1));

        // One or the other: a land unit with wings, wings with no flight.
        assert!(all(&SQUADRON.replace("domain: Air,", "")).is_err());
        let start = SQUADRON.find("flight: Some").unwrap();
        assert!(all(&format!("{})", &SQUADRON[..start])).is_err());
        // No bombs, no reach, no era.
        assert!(all(&SQUADRON.replace("bombs: 3", "bombs: 0")).is_err());
        assert!(all(&SQUADRON.replace("reach: 150.0", "reach: 0.0")).is_err());
        assert!(all(&SQUADRON.replace("first_era: 3", "first_era: 0")).is_err());
    }

    #[test]
    fn guns_against_aircraft_must_be_usable() {
        let all = |flak: &str| {
            let armed = BOATS_AND_SCHOLAR.replacen(
                "population: 2, domain: Sea)",
                &format!("population: 2, domain: Sea, flak: Some({flak}))"),
                1,
            );
            assert_ne!(armed, BOATS_AND_SCHOLAR);
            UnitDefs::from_ron(&format!(
                "UnitDefs(units: [{CITIZEN}, {MILITIA}, {armed}, {SCOUT}, {ARMY}, {SIEGE}, {CARAVAN}, {MERCHANT}, {SQUADRON}])"
            ))
        };
        let defs = all("(attack: 70, range: 9.0, cooldown_ticks: 10)").expect("valid");
        let guns = defs.for_type(UnitType::Warship).unwrap().flak.unwrap();
        assert_eq!(
            (guns.attack, guns.range, guns.cooldown_ticks),
            (70, 9.0, 10)
        );
        // Few have any.
        assert_eq!(defs.for_type(UnitType::Infantry).unwrap().flak, None);
        for unusable in [
            "(attack: 0, range: 9.0, cooldown_ticks: 10)",
            "(attack: 70, range: 0.0, cooldown_ticks: 10)",
            "(attack: 70, range: 9.0, cooldown_ticks: 0)",
        ] {
            let err = all(unusable).unwrap_err();
            assert!(err.contains("flak"), "{unusable}: {err}");
        }
    }
}
