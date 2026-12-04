//! Building definitions, loaded from `assets/data/buildings.roe` by the sim.
//!
//! The types live here so the client can read the same definitions (costs,
//! footprints, placement rules) for its build menu and placement ghost. The
//! sim owns loading and validation (`sim::data::BuildingDefs`).

use serde::{Deserialize, Serialize};

use crate::commands::{BuildingType, UnitType};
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
    /// The technology (an id in techs.roe) a player must have researched
    /// before they can lay one; `None` if it is there from the start.
    #[serde(default)]
    pub unlocked_by: Option<String>,
}

impl BuildingDef {
    /// The technology a player who has `researched` these still needs before
    /// they may build one, if any.
    pub fn locked_for(&self, researched: &[String]) -> Option<&str> {
        self.unlocked_by
            .as_deref()
            .filter(|tech| !researched.iter().any(|done| done == tech))
    }

    /// Whether some unit it trains comes out onto the map, so a rally point
    /// means something. A university's scholars stay inside it.
    pub fn sends_units_out(&self) -> bool {
        self.trains
            .iter()
            .any(|&unit| self.work.is_none_or(|work| work.workers != unit))
    }
}

/// A city-wide bonus to one resource (a granary for farms).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoostDef {
    pub resource: ResourceType,
    /// Extra output, in percent.
    pub percent: u32,
}

/// A building citizens work in.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WorkDef {
    pub resource: ResourceType,
    /// Citizens that can work here at once.
    pub slots: u32,
    /// Resource each working citizen produces per minute.
    pub per_minute: u32,
    /// Each worker needs a resource node of their own: the building claims
    /// up to `slots` free nodes within its placement radius when it is laid,
    /// and has one slot per node it claimed.
    #[serde(default)]
    pub per_node: bool,
    /// Who works here: citizens, or the units the building trains and
    /// keeps inside (scholars at a university).
    #[serde(default = "citizens")]
    pub workers: UnitType,
    /// Of its resource, given once to its owner when it is finished (up to
    /// their storage limit): a camp's or a field's first load.
    #[serde(default)]
    pub on_completion: u32,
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
    /// Next to a node of `resource` (within `radius` tiles) that no other
    /// building of the same type already uses (a mine at a stone deposit).
    NextToDeposit { resource: ResourceType, radius: f32 },
    /// On dry land at the shore, with open water along one side (a
    /// dockyard). See [`crate::coast_side`].
    Coast,
}
