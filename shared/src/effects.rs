//! Effects: what a technology does once researched, what a wonder does
//! while its owner holds it, and what an empire and its leader give a
//! player for the whole match (`assets/data/techs.roe`,
//! `assets/data/buildings.roe`, `assets/data/empires/*.roe`). The sim turns
//! them into each player's modifiers (`sim::Modifiers`).

use serde::{Deserialize, Serialize};

use crate::commands::UnitType;
use crate::resources::ResourceType;

/// The four independent projects at the end of Library research.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum LibraryProject {
    StrategicShield,
    WorldFederation,
    GlobalProsperity,
    Automation,
}

impl LibraryProject {
    pub const ALL: [Self; 4] = [
        Self::StrategicShield,
        Self::WorldFederation,
        Self::GlobalProsperity,
        Self::Automation,
    ];

    pub fn track(self) -> &'static str {
        match self {
            Self::StrategicShield => "military",
            Self::WorldFederation => "civic",
            Self::GlobalProsperity => "commerce",
            Self::Automation => "science",
        }
    }
}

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
    /// Every tier of the holder's `unit` strikes `percent` harder (of its
    /// own attack, so it keeps pace with the tiers).
    AttackBonus { unit: UnitType, percent: u32 },
    /// Every tier of the holder's `unit` has `amount` more armour.
    ArmorBonus { unit: UnitType, amount: u32 },
    /// Every tier of the holder's `unit` moves `percent` faster.
    SpeedBonus { unit: UnitType, percent: u32 },
    /// The holder's land units move `percent` faster while they are on
    /// water (rowing, once they have a dockyard). Ships are not land units.
    WaterSpeed { percent: u32 },
    /// Library only. Requires every level of all four tracks.
    Project(LibraryProject),
}

impl Effect {
    /// What the effect does, in a line a player reads ("+10% food
    /// gathered"); `None` for one that needs more than a line (a free unit,
    /// an upgrade, an unlock), which its reader words itself.
    pub fn describe(&self) -> Option<String> {
        Some(match self {
            Effect::GatherRateBonus { resource, percent } => {
                format!("+{percent}% {} gathered", resource.word())
            }
            Effect::BuildSpeedBonus { percent } => format!("Buildings go up {percent}% faster"),
            Effect::ProductionSpeedBonus { percent } => format!("Units train {percent}% faster"),
            Effect::UnitHpBonus { percent } => format!("+{percent}% unit hit points"),
            Effect::UnitAttackBonus { amount } => format!("+{amount} unit attack"),
            Effect::BoostBonus { resource, percent } => {
                format!("+{percent}% to every {} boost", resource.word())
            }
            Effect::PopulationCapBonus { amount } => format!("+{amount} population"),
            Effect::CityLimitBonus { amount } => {
                let cities = if *amount == 1 { "city" } else { "cities" };
                format!("{amount} more {cities} allowed")
            }
            Effect::BorderBonus { tiles } => {
                let plural = if *tiles == 1 { "" } else { "s" };
                format!("Borders reach {tiles} tile{plural} further")
            }
            Effect::StorageBonus { amount } => format!("+{amount} storage of each resource"),
            Effect::ResearchDiscount { percent } => {
                format!("Research {percent}% cheaper and faster")
            }
            Effect::Tribute {
                resource,
                per_minute,
            } => format!("+{per_minute} {} a minute", resource.word()),
            Effect::AttritionBonus { per_second } => {
                format!(
                    "Invaders lose {per_second} more {} a second",
                    hit_points(*per_second)
                )
            }
            Effect::CityDefenceBonus {
                border,
                range,
                hp_percent,
            } => format!(
                "Temples push borders {border} more {}, the cities they arm shoot \
                 {range} more {}, and cities have +{hp_percent}% hit points",
                tiles(*border),
                tiles(*range)
            ),
            Effect::Taxation { percent } => format!(
                "Taxes rise by {percent}%: at 100%, a gold a minute for every {TAX_TILES} land \
                 tiles inside your borders"
            ),
            Effect::TradeBonus { percent } => {
                format!("Caravans are paid {percent}% more for every trip")
            }
            Effect::Healing { per_second } => format!(
                "Wounded units inside your borders heal {per_second} more {} a second, \
                 unless they are fighting",
                hit_points(*per_second)
            ),
            Effect::NoAttrition => "Your units take no attrition on anyone else's land".to_owned(),
            Effect::RevealMap => "You see the whole map".to_owned(),
            Effect::AttackBonus { unit, percent } => {
                format!("+{percent}% attack for {}", unit.line())
            }
            Effect::ArmorBonus { unit, amount } => format!("+{amount} armour for {}", unit.line()),
            Effect::SpeedBonus { unit, percent } => {
                format!("{} move {percent}% faster", capitalised(unit.line()))
            }
            Effect::WaterSpeed { percent } => {
                format!("Land units move {percent}% faster on water")
            }
            Effect::Project(project) => match project {
                LibraryProject::StrategicShield => "Buildings take 75% less bomb damage",
                LibraryProject::WorldFederation => "Instant settlement of ordinary buildings",
                LibraryProject::GlobalProsperity => "Workers produce 25% more",
                LibraryProject::Automation => "Units train in half the time",
            }
            .to_owned(),
            Effect::FreeUnit { .. }
            | Effect::UnitUpgrade { .. }
            | Effect::UnlockUnit { .. }
            | Effect::UnlockBuilding { .. } => return None,
        })
    }
}

/// "tile" for one, "tiles" for any other number.
fn tiles(count: u32) -> &'static str {
    if count == 1 {
        "tile"
    } else {
        "tiles"
    }
}

/// "hit point" for one, "hit points" for any other number.
fn hit_points(count: u32) -> &'static str {
    if count == 1 {
        "hit point"
    } else {
        "hit points"
    }
}

fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// Land tiles that pay a gold a minute at a taxation rate of 100%.
pub const TAX_TILES: u32 = 30;

/// Gold a minute a player holding `land_tiles` of land pays at a taxation
/// rate of `percent`.
pub fn tax_per_minute(land_tiles: u32, percent: u32) -> u32 {
    (u64::from(land_tiles) * u64::from(percent) / (100 * u64::from(TAX_TILES))) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bonus_of_one_reads_as_one() {
        let line = |effect: Effect| effect.describe().expect("a line");
        assert_eq!(
            line(Effect::CityLimitBonus { amount: 1 }),
            "1 more city allowed"
        );
        assert_eq!(
            line(Effect::CityLimitBonus { amount: 2 }),
            "2 more cities allowed"
        );
        assert_eq!(
            line(Effect::AttritionBonus { per_second: 1 }),
            "Invaders lose 1 more hit point a second"
        );
        assert_eq!(
            line(Effect::AttritionBonus { per_second: 2 }),
            "Invaders lose 2 more hit points a second"
        );
        assert!(line(Effect::Healing { per_second: 1 }).contains("heal 1 more hit point a second"));
        let religion = line(Effect::CityDefenceBonus {
            border: 1,
            range: 2,
            hp_percent: 25,
        });
        assert!(religion.contains("borders 1 more tile,"), "{religion}");
        assert!(religion.contains("shoot 2 more tiles,"), "{religion}");
    }
}
