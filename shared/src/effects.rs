//! Effects: what a technology does once researched, and what a wonder does
//! while its owner holds it (`assets/data/techs.roe`,
//! `assets/data/buildings.roe`). The sim turns them into each player's
//! modifiers (`sim::Modifiers`).

use serde::{Deserialize, Serialize};

use crate::commands::UnitType;
use crate::resources::ResourceType;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Effect {
    /// Bonus to gather rate for a resource type (percentage)
    GatherRateBonus {
        resource: ResourceType,
        percent: i32,
    },
    /// Bonus to build speed (percentage)
    BuildSpeedBonus { percent: i32 },
    /// Bonus to unit production speed (percentage)
    ProductionSpeedBonus { percent: i32 },
    /// Bonus to unit HP (percentage)
    UnitHpBonus { percent: i32 },
    /// Bonus to unit attack (flat amount)
    UnitAttackBonus { amount: i32 },
    /// Every city building that boosts `resource` (a granary for food)
    /// boosts it `percent` more.
    BoostBonus {
        resource: ResourceType,
        percent: u32,
    },
    /// The population cap rises by `amount`, once.
    PopulationCapBonus { amount: u32 },
    /// The player may found `amount` more cities (town centers).
    CityLimitBonus { amount: u32 },
    /// Every town center's border reaches `tiles` further.
    BorderBonus { tiles: u32 },
    /// The player can store `amount` more of each resource.
    StorageBonus { amount: u32 },
    /// Research (technologies and ages) costs `percent` less and takes
    /// `percent` less time.
    ResearchDiscount { percent: u32 },
    /// Unlock a unit type
    UnlockUnit { unit_id: String },
    /// Unlock a building type
    UnlockBuilding { building_id: String },
    /// `per_minute` of `resource` paid to the holder every minute, up to
    /// their storage (a wonder's tribute).
    Tribute {
        resource: ResourceType,
        per_minute: u32,
    },
    /// Enemy units on the holder's land lose `per_second` more hit points a
    /// second to attrition.
    AttritionBonus { per_second: u32 },
    /// The building sends out a `unit` of its owner's every `every_seconds`
    /// while they have room under their population cap. Buildings only.
    FreeUnit { unit: UnitType, every_seconds: u32 },
    /// Every `unit` its researcher has, and every one they train from then
    /// on, is of `tier` (`units.roe`): a new name and new numbers, and in
    /// time a new look. Technologies only.
    UnitUpgrade { unit: UnitType, tier: u8 },
    /// Religion: every building that arms its city (a temple,
    /// `arms_city` in `buildings.roe`) pushes its border `border` tiles
    /// further and its town center shoots `range` tiles further, and every
    /// town center has `hp_percent` more hit points. Technologies only.
    CityDefenceBonus {
        border: u32,
        range: u32,
        hp_percent: u32,
    },
    /// Taxation: gold every minute for the land the player holds,
    /// `percent` of a gold for every [`TAX_TILES`] land tiles inside their
    /// borders. Technologies only.
    Taxation { percent: u32 },
    /// The holder's caravans are paid `percent` more for every trip
    /// ([`crate::trade::paid_per_trip`]).
    TradeBonus { percent: u32 },
    /// The holder's wounded units heal `per_second` more hit points a second
    /// inside their own borders, unless fighting.
    Healing { per_second: u32 },
    /// The holder's units take no attrition on anyone else's land, whatever
    /// that land's owner adds to it.
    NoAttrition,
    /// The holder sees the whole map; what it showed stays explored once the
    /// effect is gone.
    RevealMap,
}

/// Land tiles that pay a gold a minute at a taxation rate of 100%.
pub const TAX_TILES: u32 = 30;

/// Gold a minute a player holding `land_tiles` of land pays at a taxation
/// rate of `percent`.
pub fn tax_per_minute(land_tiles: u32, percent: u32) -> u32 {
    (u64::from(land_tiles) * u64::from(percent) / (100 * u64::from(TAX_TILES))) as u32
}
