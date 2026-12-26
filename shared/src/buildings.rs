//! Building definitions, loaded from `assets/data/buildings.roe` by the sim.
//!
//! The types live here so the client can read the same definitions (costs,
//! footprints, placement rules) for its build menu and placement ghost. The
//! sim owns loading and validation (`sim::data::BuildingDefs`).

use serde::{Deserialize, Serialize};

use crate::commands::{BuildingType, UnitType};
use crate::effects::Effect;
use crate::requirements::{Holdings, Requirement};
use crate::resources::{ResourceBundle, ResourceType};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildingDef {
    pub building_type: BuildingType,
    pub name: String,
    /// One line for tooltips.
    pub description: String,
    pub cost: ResourceBundle,
    /// Construction time with one builder, in sim ticks. Each extra builder
    /// adds the same amount of progress per tick.
    pub build_ticks: u32,
    pub hp: u32,
    /// Side of the square footprint, in tiles.
    pub footprint: u32,
    /// How far the building sees, in tiles.
    pub sight: f32,
    /// Population cap the building adds once finished.
    #[serde(default)]
    pub population: u32,
    /// Units the building trains.
    #[serde(default)]
    pub trains: Vec<UnitType>,
    /// Whether technologies (and, at a library, ages) are researched here;
    /// each technology names its building (`techs.roe`).
    #[serde(default)]
    pub researches: bool,
    /// Citizens work here to produce a resource.
    #[serde(default)]
    pub work: Option<WorkDef>,
    #[serde(default)]
    pub placement: Placement,
    /// Must stand inside one of the player's city borders (otherwise anywhere
    /// inside their national borders).
    #[serde(default)]
    pub city_only: bool,
    /// At most this many of the building in each city.
    #[serde(default)]
    pub per_city: Option<u32>,
    /// Raises the output of workplaces of one resource in the same city.
    #[serde(default)]
    pub boost: Option<BoostDef>,
    /// Resources the player can store, added to their limit once finished.
    #[serde(default)]
    pub storage: ResourceBundle,
    /// Taken off every blow it suffers, down to a minimum of 1.
    #[serde(default)]
    pub armor: u32,
    /// Which part of the build menu it is in.
    #[serde(default)]
    pub category: BuildingCategory,
    /// The age (`techs.roe` id) its owner must have reached to lay it.
    #[serde(default)]
    pub required_age: Option<String>,
    /// At most this many builders raise it at once; more add nothing.
    #[serde(default)]
    pub max_builders: Option<u32>,
    /// What it does for its owner while they hold it finished (a wonder's
    /// bonus), in the same terms as research.
    #[serde(default)]
    pub effects: Vec<Effect>,
    /// The technology (an id in techs.roe) a player must have researched
    /// before they can lay one; `None` if it is there from the start.
    #[serde(default)]
    pub unlocked_by: Option<String>,
    /// Arrows it shoots at enemy units in reach once finished (a castle).
    #[serde(default)]
    pub attack: Option<BuildingAttack>,
    /// Soldiers it can hold inside (a castle's garrison).
    #[serde(default)]
    pub garrison: Option<GarrisonDef>,
    /// Tiles its city's border reaches further while it stands finished.
    /// Several in one city don't add up: the largest counts.
    #[serde(default)]
    pub border_push: u32,
    /// Caravans trade here (a market, a town center): they walk between two
    /// of their owner's trade posts in different cities, and are paid in
    /// gold at each end (see [`crate::trade`]).
    #[serde(default)]
    pub trade_post: bool,
    /// Resources are bought and sold for gold here (a market), at prices
    /// every player shares (see [`crate::market`]).
    #[serde(default)]
    pub exchange: bool,
    /// While it stands finished, its city's town center shoots with this (a
    /// temple), its range raised by its owner's religion research
    /// ([`Effect::CityDefenceBonus`]), which also pushes its border further.
    #[serde(default)]
    pub arms_city: Option<BuildingAttack>,
    /// What a player must have before they may lay one (a wonder's
    /// requirements), judged when the foundation is laid, in a match that
    /// plays with them (see [`crate::requirements`]).
    #[serde(default)]
    pub requires: Vec<Requirement>,
    /// Empire upgrades bought at any finished gate (`GameCommand::UpgradeGate`).
    #[serde(default)]
    pub gate_upgrades: Vec<GateUpgradeDef>,
    /// Squadrons it is home to at once: an air base (an airfield). They live
    /// inside it and fly by its orders (see [`crate::air`]).
    #[serde(default)]
    pub squadrons: u32,
    /// Its guns against aircraft, which hit nothing else: one entry for each
    /// age that betters them, in order, each replacing the one before.
    #[serde(default)]
    pub anti_air: Vec<AntiAirDef>,
}

/// A building's guns against aircraft in flight, as they are from one age
/// on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AntiAirDef {
    /// The age (`techs.roe` id) its owner must have reached; `None` for how
    /// it starts out.
    #[serde(default)]
    pub from_age: Option<String>,
    /// Each burst's attack, before the squadron's armour.
    pub attack: u32,
    /// Reach, in tiles from the edge of its footprint.
    pub range: f32,
    /// Ticks between bursts.
    pub cooldown_ticks: u32,
}

/// A building that shoots: volleys of arrows at the nearest enemy unit in
/// reach.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BuildingAttack {
    /// Each arrow's attack, before the target's armour (as a unit's).
    pub attack: u32,
    /// Reach, in tiles from the edge of its footprint.
    pub range: f32,
    /// Ticks between volleys.
    pub cooldown_ticks: u32,
    /// Arrows in each volley with nobody inside.
    pub arrows: u32,
    /// More arrows for every soldier garrisoned inside.
    #[serde(default)]
    pub per_soldier: u32,
    /// The most arrows a volley can have.
    pub max_arrows: u32,
}

impl BuildingAttack {
    /// Arrows in a volley with `soldiers` garrisoned inside.
    pub fn volley(&self, soldiers: u32) -> u32 {
        self.arrows
            .saturating_add(self.per_soldier.saturating_mul(soldiers))
            .min(self.max_arrows)
    }
}

/// An upgrade for all of an empire's gates
/// (`GameCommand::UpgradeGate`): what it is, in `buildings.roe` and in a
/// snapshot's [`crate::EntitySnapshot::gate_upgrades`]. Appended, so the
/// hash keeps every earlier variant's number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum GateUpgrade {
    /// Arrow slits and a fighting top: the gate shoots arrows at enemy
    /// units in reach of its walls, as a castle does less strongly.
    Arrows,
    /// Crossbow posts on the fighting top.
    Crossbows,
    /// Gun ports through the gatehouse walls.
    GunPorts,
    /// Machine-gun nests in armoured positions.
    MachineGuns,
}

impl GateUpgrade {
    /// Every gate upgrade, in ladder order.
    pub const ALL: [GateUpgrade; 4] = [
        GateUpgrade::Arrows,
        GateUpgrade::Crossbows,
        GateUpgrade::GunPorts,
        GateUpgrade::MachineGuns,
    ];

    /// Ladder rung (1–4) for art and combat.
    pub fn tier(self) -> u8 {
        match self {
            GateUpgrade::Arrows => 1,
            GateUpgrade::Crossbows => 2,
            GateUpgrade::GunPorts => 3,
            GateUpgrade::MachineGuns => 4,
        }
    }

    /// What it is called on a gate's card.
    pub fn label(self) -> &'static str {
        match self {
            GateUpgrade::Arrows => "Arrow slits",
            GateUpgrade::Crossbows => "Crossbow posts",
            GateUpgrade::GunPorts => "Gun ports",
            GateUpgrade::MachineGuns => "Machine-gun nests",
        }
    }

    /// What its volley is called on the card, agreeing with `count`.
    pub fn volley_phrase(self, count: u32) -> String {
        let (one, many) = match self {
            GateUpgrade::Arrows => ("arrow", "arrows"),
            GateUpgrade::Crossbows => ("bolt", "bolts"),
            GateUpgrade::GunPorts | GateUpgrade::MachineGuns => ("shot", "shots"),
        };
        if count == 1 {
            format!("1 {one}")
        } else {
            format!("{count} {many}")
        }
    }
}

/// One gate upgrade as `buildings.roe` prices and numbers it: what it
/// costs to fit, once, and what it does once fitted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GateUpgradeDef {
    pub kind: GateUpgrade,
    /// Paid once per empire, when the upgrade is ordered.
    pub cost: ResourceBundle,
    /// What the fitted gate does with it (arrow slits shoot).
    pub attack: BuildingAttack,
    /// The empire must have reached this age (`techs.roe`).
    #[serde(default)]
    pub required_age: Option<String>,
    /// The previous rung that must already be fitted.
    #[serde(default)]
    pub requires: Option<GateUpgrade>,
}

/// Units a building can hold inside: they go in out of sight, and come out
/// when let out or when the building falls or is taken.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GarrisonDef {
    /// How many at once.
    pub capacity: u32,
    /// Which unit types it admits.
    pub units: Vec<UnitType>,
}

impl GarrisonDef {
    pub fn admits(&self, unit: UnitType) -> bool {
        self.units.contains(&unit)
    }
}

/// The build menu's sections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum BuildingCategory {
    /// Homes of the economy and learning: town centers, workplaces,
    /// storehouses, the library and university.
    #[default]
    Civilian,
    /// Where armies (and fleets) are raised.
    Military,
    /// One of a kind in the whole world: once one empire finishes it, nobody
    /// else may build it, and it can't be attacked.
    Wonder,
}

impl BuildingCategory {
    pub const ALL: [BuildingCategory; 3] = [
        BuildingCategory::Civilian,
        BuildingCategory::Military,
        BuildingCategory::Wonder,
    ];

    pub fn name(self) -> &'static str {
        match self {
            BuildingCategory::Civilian => "Civilian",
            BuildingCategory::Military => "Military",
            BuildingCategory::Wonder => "Wonders",
        }
    }
}

/// Different types of finished building that make a Small City a Large one,
/// and a Large one a Major one, and the age (its id) each size waits for. The
/// city's own description in `buildings.roe` says the same.
pub const LARGE_CITY_TYPES: usize = 5;
pub const LARGE_CITY_AGE: &str = "medieval_age";
pub const MAJOR_CITY_TYPES: usize = 9;
pub const MAJOR_CITY_AGE: &str = "industrial_age";

/// Places in the city when its bell rings. Count distinct finished, settled
/// local building types other than the town center and walls.
pub fn shelter_capacity(types: usize, age_reached: impl Fn(&str) -> bool) -> u32 {
    if types >= MAJOR_CITY_TYPES && age_reached(MAJOR_CITY_AGE) {
        8
    } else if types >= LARGE_CITY_TYPES && age_reached(LARGE_CITY_AGE) {
        6
    } else {
        4
    }
}

/// Tiles around a finished wonder that everyone sees.
pub const WONDER_REVEAL_MARGIN: f32 = 2.0;

impl BuildingDef {
    /// Units and upgrades share a single queue at buildings that offer both.
    pub fn queue_capacity(&self) -> Option<usize> {
        if self.trains.is_empty() {
            self.researches.then_some(crate::RESEARCH_QUEUE_SIZE)
        } else {
            Some(crate::PRODUCTION_QUEUE_SIZE)
        }
    }

    /// One of a kind in the world (see [`BuildingCategory::Wonder`]).
    pub fn is_wonder(&self) -> bool {
        self.category == BuildingCategory::Wonder
    }

    /// How far from its centre everyone sees once it is finished, if it is a
    /// wonder: the building and the tiles right around it. The sim's
    /// exploration and the client's fog both go by this.
    pub fn revealed_radius(&self) -> Option<f32> {
        self.is_wonder()
            .then(|| self.footprint as f32 / 2.0 + WONDER_REVEAL_MARGIN)
    }

    /// The unit it sends out by itself, and how often (seconds), if any.
    pub fn free_unit(&self) -> Option<(UnitType, u32)> {
        self.effects.iter().find_map(|effect| match effect {
            Effect::FreeUnit {
                unit,
                every_seconds,
            } => Some((*unit, *every_seconds)),
            _ => None,
        })
    }

    /// The technology a player who has `researched` these still needs before
    /// they may build one, if any.
    pub fn locked_for(&self, researched: &[String]) -> Option<&str> {
        self.unlocked_by
            .as_deref()
            .filter(|tech| !researched.iter().any(|done| done == tech))
    }

    /// What it requires that a player with `holdings` lacks, in the data's
    /// order.
    pub fn unmet<'a>(
        &'a self,
        holdings: &'a Holdings,
    ) -> impl Iterator<Item = &'a Requirement> + 'a {
        self.requires
            .iter()
            .filter(move |requirement| !requirement.met(holdings))
    }

    /// Its work, if units kept inside it do it (a university's scholars)
    /// and not citizens.
    pub fn work_inside(&self) -> Option<WorkDef> {
        self.work.filter(|work| work.workers != UnitType::Citizen)
    }

    /// The fitting `kind`, as its definition prices it, if a building can
    /// be given it (only gates can).
    pub fn gate_upgrade(&self, kind: GateUpgrade) -> Option<&GateUpgradeDef> {
        self.gate_upgrades.iter().find(|def| def.kind == kind)
    }

    /// Its guns against aircraft for an owner who has reached the ages
    /// `reached` says: the last entry they have come to.
    pub fn anti_air_for(&self, reached: impl Fn(&str) -> bool) -> Option<&AntiAirDef> {
        self.anti_air
            .iter()
            .rfind(|guns| guns.from_age.as_deref().is_none_or(&reached))
    }

    /// The attack of the highest tier the owner has bought.
    pub fn highest_gate_attack(&self, fitted: &[GateUpgrade]) -> Option<BuildingAttack> {
        self.gate_upgrades
            .iter()
            .filter(|def| fitted.contains(&def.kind))
            .max_by_key(|def| def.kind.tier())
            .map(|def| def.attack)
    }

    /// Whether some unit it trains comes out onto the map, so a rally point
    /// means something. A university's scholars and an airfield's squadrons
    /// stay inside it.
    pub fn sends_units_out(&self) -> bool {
        self.squadrons == 0
            && self
                .trains
                .iter()
                .any(|&unit| self.work.is_none_or(|work| work.workers != unit))
    }
}

/// Thousandths per worker per tick. Truncate here, before applying bonuses,
/// so a placement estimate and actual production round at the same point.
pub fn worker_rate(per_minute: u32, tick_rate: u32) -> u32 {
    per_minute * 1000 / (60 * tick_rate.max(1))
}

/// Thousandths produced by one workplace per tick, before storage limits.
pub fn workplace_output(rate: u32, workers: u32, gather_bonus: i32, city_boost: u32) -> u32 {
    let percent = (100 + gather_bonus.max(-100)) as u32 + city_boost;
    rate * workers * percent / 100
}

/// A city-wide bonus to one resource (a granary for farms).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoostDef {
    pub resource: ResourceType,
    /// Extra output, in percent.
    pub percent: u32,
    /// It reaches everything on its city's lands (all its town center
    /// holds, `Territory::claim_holding`), not only what stands in the city
    /// itself (a refinery: oil seeps lie beyond the city).
    #[serde(default)]
    pub lands: bool,
}

/// A building citizens work in.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WorkDef {
    pub resource: ResourceType,
    /// Citizens that can work here at once; with `per_node`, the most
    /// nodes it claims (each takes `workers_per_node`).
    pub slots: u32,
    /// Resource each working citizen produces per minute.
    pub per_minute: u32,
    /// Each worker needs a resource node of their own: the building claims
    /// up to `slots` free nodes within its placement radius when it is laid,
    /// each with a spot beside it its worker can walk to (see
    /// [`crate::claim_nodes`]), and has one slot per node it claimed.
    #[serde(default)]
    pub per_node: bool,
    /// With `per_node`, how many may work each node (1 or 2): a second
    /// worker stands beside the first where there is room (see
    /// [`crate::NodeClaim::second`]), and each counts as a slot.
    #[serde(default = "one")]
    pub workers_per_node: u32,
    /// Who works here: citizens, or the units the building trains and
    /// keeps inside (scholars at a university).
    #[serde(default = "citizens")]
    pub workers: UnitType,
    /// Of its resource, given once to its owner when it is finished (up to
    /// their storage limit): a camp's or a field's first load.
    #[serde(default)]
    pub on_completion: u32,
}

fn one() -> u32 {
    1
}

fn citizens() -> UnitType {
    UnitType::Citizen
}

/// Where a building may stand, beyond being on clear dry land.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum Placement {
    #[default]
    Anywhere,
    /// At least `count` nodes of `resource` within `radius` tiles of the
    /// building's centre (a lumber camp by a forest).
    NearResource {
        resource: ResourceType,
        count: u32,
        radius: f32,
    },
    /// Right on a node of `resource`, centred on it and covering it (an oil
    /// well on its seep). The node under it doesn't count as in the way;
    /// anything else, another well included, does.
    OnDeposit { resource: ResourceType },
    /// On dry land at the shore, with open water along one side (a
    /// dockyard). See [`crate::coast_side`].
    Coast,
}

/// The share of a building's price, in percent, that the player who brings
/// it down takes as loot.
pub const LOOT_PERCENT: u32 = 20;

/// What bringing down a building of price `cost` yields: [`LOOT_PERCENT`]
/// of the price, and of a foundation only as much as was built of it
/// (`built` out of `total`), so a site just laid yields next to nothing.
/// Rounded down.
pub fn loot(cost: &ResourceBundle, built: Option<(u32, u32)>) -> ResourceBundle {
    let share = cost.scaled(LOOT_PERCENT, 100);
    match built {
        None => share,
        Some((built, total)) => share.scaled(built.min(total), total.max(1)),
    }
}

/// Hit points of a foundation nobody has harmed, of a building that has
/// `most` when finished, with `built` out of `total` done: a tenth of them
/// when it is laid, growing with the work to all of them.
pub fn foundation_health(most: u32, (built, total): (u32, u32)) -> u32 {
    let share = u64::from(built.min(total)) * 90 / u64::from(total.max(1));
    (u64::from(most) * (10 + share) / 100).max(1) as u32
}

/// What taking back a foundation of price `cost` pays its owner
/// ([`crate::GameCommand::CancelFoundation`]): the share of the price that
/// is not built yet, less what enemies have knocked off it (`health` is its
/// hit points, and those of the finished building). So a site laid by
/// mistake costs nothing, one half built costs half, and taking one back
/// just before it falls saves next to nothing. Rounded down.
pub fn foundation_refund(
    cost: &ResourceBundle,
    (built, total): (u32, u32),
    (health, most): (u32, u32),
) -> ResourceBundle {
    let unharmed = foundation_health(most, (built, total));
    cost.scaled(total.saturating_sub(built), total)
        .scaled(health.min(unharmed), unharmed)
}

#[cfg(test)]
mod foundation_tests {
    use super::*;

    const COST: ResourceBundle = ResourceBundle {
        wood: 150,
        stone: 51,
        ..ResourceBundle::ZERO
    };

    #[test]
    fn a_foundation_grows_from_a_tenth_of_its_hit_points_to_all_of_them() {
        assert_eq!(foundation_health(1500, (0, 1000)), 150);
        assert_eq!(foundation_health(1500, (500, 1000)), 825);
        assert_eq!(foundation_health(1500, (1000, 1000)), 1500);
        assert_eq!(foundation_health(3, (0, 1000)), 1);
    }

    #[test]
    fn what_is_not_built_is_paid_back() {
        let refund = |built| {
            let health = foundation_health(1500, (built, 1000));
            let back = foundation_refund(&COST, (built, 1000), (health, 1500));
            (back.wood, back.stone, back.gold)
        };
        assert_eq!(refund(0), (150, 51, 0));
        assert_eq!(refund(1), (149, 50, 0));
        assert_eq!(refund(500), (75, 25, 0));
        assert_eq!(refund(999), (0, 0, 0));
        assert_eq!(refund(1000), (0, 0, 0));
    }

    #[test]
    fn what_enemies_knocked_off_is_not() {
        let refund = |health| foundation_refund(&COST, (0, 1000), (health, 1500)).wood;
        assert_eq!(refund(150), 150);
        assert_eq!(refund(75), 75);
        assert_eq!(refund(1), 1);
        assert_eq!(refund(0), 0);
        // More than it should have is no more than all of it.
        assert_eq!(refund(1500), 150);
    }
}

#[cfg(test)]
mod loot_tests {
    use super::*;

    #[test]
    fn a_building_yields_a_share_of_its_price() {
        let cost = ResourceBundle {
            wood: 150,
            stone: 51,
            ..ResourceBundle::ZERO
        };
        let finished = loot(&cost, None);
        assert_eq!((finished.wood, finished.stone, finished.gold), (30, 10, 0));
        let half = loot(&cost, Some((500, 1000)));
        assert_eq!((half.wood, half.stone), (15, 5));
        assert_eq!(loot(&cost, Some((0, 1000))), ResourceBundle::ZERO);
        assert_eq!(loot(&cost, Some((2000, 1000))), finished);
    }
}
