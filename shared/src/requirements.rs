//! What a player must have: before they may lay certain buildings (a
//! wonder's requirements, "a library in 2 cities"), and to reach a goal
//! (`crate::goals`).
//!
//! A building's are data (`requires` in `buildings.roe`) and are judged once,
//! when the foundation is laid: nothing a player loses afterwards stops the
//! building or takes it away. The sim (the `Build` command), the client (the
//! build menu's checklist and the placement ghost) and the computer
//! opponents all judge them from [`Holdings::of`] (with
//! [`Holdings::standing`]) with [`Requirement::progress`], so they agree. A
//! match may be played without them ([`crate::SkirmishSetup::requirements`]).

use serde::{Deserialize, Serialize};

use crate::commands::{BuildingType, UnitType};
use crate::ids::PlayerId;
use crate::territory::Territory;

/// One thing asked of a player. New kinds are appended: goals travel to
/// clients by their variant's place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Requirement {
    /// At least `count` of the building, finished. Asked of walls, it
    /// counts every piece: walls and gates.
    Buildings { building: BuildingType, count: u32 },
    /// The building, finished, in at least `cities` of their cities.
    CitiesWith { building: BuildingType, cities: u32 },
    /// At least `count` soldiers ([`UnitType::MILITARY`]), wherever they
    /// are.
    Soldiers { count: u32 },
    /// At least `count` units of a kind (scholars, caravans), wherever they
    /// are: inside a building too.
    Units { unit: UnitType, count: u32 },
    /// At least `count` trade roads opened (`PlayerState::trade_roads`: a
    /// caravan's first trip between two of their trade posts).
    TradeRoads { count: u32 },
    /// At least `count` rare resources held (a merchant camped at each).
    Rares { count: u32 },
    /// A population of at least `count`.
    Population { count: u32 },
    /// At least `count` cities: town centers, finished and settled.
    Cities { count: u32 },
    /// At least `count` wonders, finished.
    Wonders { count: u32 },
}

impl Requirement {
    /// How far along a player with `holdings` is: what they have of it and
    /// what it asks, the first never more than the second.
    pub fn progress(&self, holdings: &Holdings) -> (u32, u32) {
        let (have, need) = match *self {
            Requirement::Buildings { building, count } => (holdings.count(building), count),
            Requirement::CitiesWith { building, cities } => {
                (holdings.cities_with(building), cities)
            }
            Requirement::Soldiers { count } => (holdings.soldiers(), count),
            Requirement::Units { unit, count } => (holdings.units_of(unit), count),
            Requirement::TradeRoads { count } => (holdings.standing.trade_roads, count),
            Requirement::Rares { count } => (holdings.standing.rares, count),
            Requirement::Population { count } => (holdings.standing.population, count),
            Requirement::Cities { count } => (holdings.count(BuildingType::TownCenter), count),
            Requirement::Wonders { count } => (holdings.wonders(), count),
        };
        (have.min(need), need)
    }

    pub fn met(&self, holdings: &Holdings) -> bool {
        let (have, need) = self.progress(holdings);
        have >= need
    }

    /// The building it asks for, if it asks for one.
    pub fn building(&self) -> Option<BuildingType> {
        match *self {
            Requirement::Buildings { building, .. } | Requirement::CitiesWith { building, .. } => {
                Some(building)
            }
            _ => None,
        }
    }

    /// What it asks, for a checklist: "A granary", "6 farms", "A library in
    /// 2 cities", "20 soldiers", "8 scholars", "A population of 40".
    pub fn describe(&self) -> String {
        let counted = |count: u32, one: &str, many: &str| match count {
            1 => a(one),
            count => format!("{count} {many}"),
        };
        match *self {
            Requirement::Buildings {
                building: BuildingType::Wall,
                count,
            } => match count {
                1 => "A piece of wall".to_owned(),
                count => format!("{count} pieces of wall"),
            },
            Requirement::Buildings { building, count: 1 }
            | Requirement::CitiesWith {
                building,
                cities: 1,
            } => a(building.noun()),
            Requirement::Buildings { building, count } => {
                format!("{count} {}", building.plural())
            }
            Requirement::CitiesWith { building, cities } => {
                format!("{} in {cities} cities", a(building.noun()))
            }
            Requirement::Soldiers { count } => counted(count, "soldier", "soldiers"),
            Requirement::Units { unit, count } => {
                let (one, many) = unit_nouns(unit);
                counted(count, one, many)
            }
            Requirement::TradeRoads { count } => counted(count, "trade road", "trade roads"),
            Requirement::Rares { count } => counted(count, "rare resource", "rare resources"),
            Requirement::Population { count } => format!("A population of {count}"),
            Requirement::Cities { count } => counted(count, "city", "cities"),
            Requirement::Wonders { count } => counted(count, "wonder", "wonders"),
        }
    }
}

/// "A library", "An oil well".
fn a(noun: &str) -> String {
    format!("{} {noun}", article(noun))
}

/// "An" before a vowel, else "A".
pub(crate) fn article(noun: &str) -> &'static str {
    match noun.chars().next() {
        Some('a' | 'e' | 'i' | 'o') => "An",
        _ => "A",
    }
}

/// A unit type in a checklist, one and many: by its first tier's name, as
/// the data has them all alike from era to era.
pub(crate) fn unit_nouns(unit: UnitType) -> (&'static str, &'static str) {
    match unit {
        UnitType::Citizen => ("citizen", "citizens"),
        UnitType::Infantry => ("foot soldier", "foot soldiers"),
        UnitType::FishingBoat => ("fishing boat", "fishing boats"),
        UnitType::Warship => ("warship", "warships"),
        UnitType::HeavyWarship => ("heavy warship", "heavy warships"),
        UnitType::Scholar => ("scholar", "scholars"),
        UnitType::Scout => ("scout", "scouts"),
        UnitType::Archer => ("archer", "archers"),
        UnitType::Cavalry => ("horseman", "horsemen"),
        UnitType::MountedArcher => ("mounted archer", "mounted archers"),
        UnitType::Catapult => ("catapult", "catapults"),
        UnitType::Trebuchet => ("trebuchet", "trebuchets"),
        UnitType::Caravan => ("caravan", "caravans"),
        UnitType::Merchant => ("merchant", "merchants"),
        UnitType::Squadron => ("squadron", "squadrons"),
    }
}

/// What a player's state says of them, beyond their buildings and units:
/// as many as requirements ask about.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Standing {
    /// Their population.
    pub population: u32,
    /// Trade roads they have opened.
    pub trade_roads: u32,
    /// Rare resources they hold.
    pub rares: u32,
}

impl Standing {
    /// What a snapshot says of a player.
    pub fn of_snapshot(player: &crate::snapshot::PlayerSnapshot) -> Self {
        Self {
            population: player.population,
            trade_roads: player.trade_roads.len() as u32,
            rares: player.rares.len() as u32,
        }
    }
}

/// What a player holds, as far as requirements ask.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Holdings {
    /// Each of their buildings that stands finished and settled: its type,
    /// and the city it is in (the town center's id), if it is in one.
    buildings: Vec<(BuildingType, Option<u64>)>,
    /// Their units alive, by type, in [`UnitType`] order.
    units: Vec<(UnitType, u32)>,
    standing: Standing,
}

impl Holdings {
    /// What `player` holds. `buildings` is every building standing finished
    /// and settled (not a foundation, nor a captured one still settling in)
    /// as (type, owner, x, z), and `units` every unit alive as (type,
    /// owner), those inside a building too. What their
    /// state says comes with [`Self::standing`].
    pub fn of(
        player: PlayerId,
        territory: &Territory,
        buildings: impl IntoIterator<Item = (BuildingType, PlayerId, f32, f32)>,
        units: impl IntoIterator<Item = (UnitType, PlayerId)>,
    ) -> Self {
        let buildings = buildings
            .into_iter()
            .filter(|&(_, owner, ..)| owner == player)
            .map(|(kind, _, x, z)| (kind, territory.city_at(player, x, z).map(|city| city.id)))
            .collect();
        let mut counted: Vec<(UnitType, u32)> = Vec::new();
        for (kind, owner) in units {
            if owner != player {
                continue;
            }
            match counted.iter_mut().find(|(seen, _)| *seen == kind) {
                Some((_, count)) => *count += 1,
                None => counted.push((kind, 1)),
            }
        }
        Self {
            buildings,
            units: counted,
            standing: Standing::default(),
        }
    }

    /// The same, with what their state says.
    pub fn standing(mut self, standing: Standing) -> Self {
        self.standing = standing;
        self
    }

    /// Their buildings that count as `wanted`: that building, or for a wall
    /// any piece of one.
    fn counted(&self, wanted: BuildingType) -> impl Iterator<Item = Option<u64>> + '_ {
        self.buildings
            .iter()
            .filter(move |&&(kind, _)| {
                kind == wanted || (wanted == BuildingType::Wall && kind.is_wall())
            })
            .map(|&(_, city)| city)
    }

    /// How many of the building they have.
    pub fn count(&self, building: BuildingType) -> u32 {
        self.counted(building).count() as u32
    }

    /// How many of their cities have the building.
    pub fn cities_with(&self, building: BuildingType) -> u32 {
        let mut cities: Vec<u64> = self.counted(building).flatten().collect();
        cities.sort_unstable();
        cities.dedup();
        cities.len() as u32
    }

    /// Whether the city with town center `city` has the building.
    pub fn city_has(&self, city: u64, building: BuildingType) -> bool {
        self.counted(building).any(|in_city| in_city == Some(city))
    }

    /// How many units of the type they have.
    pub fn units_of(&self, unit: UnitType) -> u32 {
        self.units
            .iter()
            .find(|(kind, _)| *kind == unit)
            .map_or(0, |(_, count)| *count)
    }

    /// Their soldiers alive.
    pub fn soldiers(&self) -> u32 {
        self.units
            .iter()
            .filter(|(kind, _)| kind.is_military())
            .map(|(_, count)| count)
            .sum()
    }

    /// Their wonders, finished.
    pub fn wonders(&self) -> u32 {
        self.buildings
            .iter()
            .filter(|(kind, _)| kind.is_wonder())
            .count() as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::territory::Claim;

    const ME: PlayerId = PlayerId(1);
    const RIVAL: PlayerId = PlayerId(2);

    /// Two cities of mine, far apart, and a rival's.
    fn land() -> Territory {
        Territory::compute(
            120,
            &[
                Claim::new(1, ME, -60.0, 0.0),
                Claim::new(2, ME, 0.0, 0.0),
                Claim::new(3, RIVAL, 60.0, 0.0),
            ],
        )
    }

    fn holdings(
        buildings: &[(BuildingType, PlayerId, f32, f32)],
        units: &[(UnitType, PlayerId)],
    ) -> Holdings {
        Holdings::of(
            ME,
            &land(),
            buildings.iter().copied(),
            units.iter().copied(),
        )
    }

    #[test]
    fn buildings_are_counted_and_only_the_players_own() {
        let farms = Requirement::Buildings {
            building: BuildingType::Farm,
            count: 3,
        };
        let held = holdings(
            &[
                (BuildingType::Farm, ME, -58.0, 2.0),
                (BuildingType::Farm, ME, 2.0, 2.0),
                (BuildingType::Farm, RIVAL, 60.0, 2.0),
                (BuildingType::Library, ME, 2.0, -2.0),
            ],
            &[],
        );
        assert_eq!(farms.progress(&held), (2, 3));
        assert!(!farms.met(&held));
        let two = Requirement::Buildings {
            building: BuildingType::Farm,
            count: 2,
        };
        assert!(two.met(&held));
        // More than asked reads as all of it.
        let one = Requirement::Buildings {
            building: BuildingType::Farm,
            count: 1,
        };
        assert_eq!(one.progress(&held), (1, 1));
    }

    #[test]
    fn a_building_in_every_city_counts_each_city_once() {
        let libraries = Requirement::CitiesWith {
            building: BuildingType::Library,
            cities: 2,
        };
        // Two libraries in one city are one city with a library.
        let crowded = holdings(
            &[
                (BuildingType::Library, ME, 2.0, 2.0),
                (BuildingType::Library, ME, -2.0, -2.0),
            ],
            &[],
        );
        assert_eq!(libraries.progress(&crowded), (1, 2));
        let spread = holdings(
            &[
                (BuildingType::Library, ME, 2.0, 2.0),
                (BuildingType::Library, ME, -58.0, 2.0),
            ],
            &[],
        );
        assert!(libraries.met(&spread));
        assert!(spread.city_has(1, BuildingType::Library));
        assert!(spread.city_has(2, BuildingType::Library));
        assert!(!spread.city_has(2, BuildingType::Temple));
        // One out on the player's land past any city's border is in none.
        let outlying = holdings(
            &[
                (BuildingType::Library, ME, 2.0, 2.0),
                (BuildingType::Library, ME, -30.0, 0.0),
            ],
            &[],
        );
        assert_eq!(libraries.progress(&outlying), (1, 2));
        assert_eq!(outlying.count(BuildingType::Library), 2);
    }

    #[test]
    fn a_wall_is_counted_by_its_pieces_gates_too() {
        let wall = Requirement::Buildings {
            building: BuildingType::Wall,
            count: 3,
        };
        let held = holdings(
            &[
                (BuildingType::Wall, ME, 20.0, 0.0),
                (BuildingType::Gate, ME, 20.0, 1.0),
                (BuildingType::Wall, ME, 20.0, 2.0),
            ],
            &[],
        );
        assert!(wall.met(&held));
        assert_eq!(wall.describe(), "3 pieces of wall");
        // A gate asked for by name is only a gate.
        assert_eq!(held.count(BuildingType::Gate), 1);
    }

    #[test]
    fn soldiers_are_the_players_military_units() {
        let army = Requirement::Soldiers { count: 3 };
        let held = holdings(
            &[],
            &[
                (UnitType::Infantry, ME),
                (UnitType::Archer, ME),
                (UnitType::Citizen, ME),
                (UnitType::Scout, ME),
                (UnitType::Cavalry, RIVAL),
            ],
        );
        assert_eq!(army.progress(&held), (2, 3));
        assert_eq!(army.building(), None);
    }

    #[test]
    fn units_of_a_kind_and_what_their_state_says_are_counted() {
        let held = holdings(
            &[
                (BuildingType::TownCenter, ME, 0.0, 0.0),
                (BuildingType::TownCenter, ME, -60.0, 0.0),
                (BuildingType::TownCenter, RIVAL, 60.0, 0.0),
                (BuildingType::Colossus, ME, 4.0, 4.0),
            ],
            &[
                (UnitType::Scholar, ME),
                (UnitType::Scholar, ME),
                (UnitType::Scholar, RIVAL),
                (UnitType::Infantry, ME),
            ],
        )
        .standing(Standing {
            population: 41,
            trade_roads: 2,
            rares: 1,
        });
        let progress = |requirement: Requirement| requirement.progress(&held);
        assert_eq!(
            progress(Requirement::Units {
                unit: UnitType::Scholar,
                count: 8
            }),
            (2, 8)
        );
        assert_eq!(progress(Requirement::Soldiers { count: 2 }), (1, 2));
        assert_eq!(progress(Requirement::TradeRoads { count: 2 }), (2, 2));
        assert_eq!(progress(Requirement::Rares { count: 2 }), (1, 2));
        assert_eq!(progress(Requirement::Population { count: 40 }), (40, 40));
        assert_eq!(progress(Requirement::Cities { count: 3 }), (2, 3));
        assert_eq!(progress(Requirement::Wonders { count: 1 }), (1, 1));
        // None of them asks for a building.
        assert_eq!(Requirement::Cities { count: 3 }.building(), None);
    }

    #[test]
    fn requirements_read_as_a_checklist() {
        let line = |requirement: Requirement| requirement.describe();
        assert_eq!(
            line(Requirement::Buildings {
                building: BuildingType::Granary,
                count: 1
            }),
            "A granary"
        );
        assert_eq!(
            line(Requirement::Buildings {
                building: BuildingType::OilWell,
                count: 1
            }),
            "An oil well"
        );
        assert_eq!(
            line(Requirement::Buildings {
                building: BuildingType::Farm,
                count: 6
            }),
            "6 farms"
        );
        assert_eq!(
            line(Requirement::CitiesWith {
                building: BuildingType::Library,
                cities: 2
            }),
            "A library in 2 cities"
        );
        assert_eq!(
            line(Requirement::CitiesWith {
                building: BuildingType::University,
                cities: 1
            }),
            "A university"
        );
        assert_eq!(line(Requirement::Soldiers { count: 20 }), "20 soldiers");
        assert_eq!(
            line(Requirement::Units {
                unit: UnitType::Scholar,
                count: 8
            }),
            "8 scholars"
        );
        assert_eq!(line(Requirement::TradeRoads { count: 1 }), "A trade road");
        assert_eq!(line(Requirement::Rares { count: 2 }), "2 rare resources");
        assert_eq!(
            line(Requirement::Population { count: 40 }),
            "A population of 40"
        );
        assert_eq!(line(Requirement::Cities { count: 3 }), "3 cities");
        assert_eq!(line(Requirement::Wonders { count: 1 }), "A wonder");
    }
}
