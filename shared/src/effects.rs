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
}
