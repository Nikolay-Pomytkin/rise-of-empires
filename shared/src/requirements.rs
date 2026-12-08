//! What a player must have before they may lay certain buildings: a wonder's
//! requirements ("a library in 2 cities").
//!
//! They are data (`requires` in `buildings.roe`) and are judged once, when
//! the foundation is laid: nothing a player loses afterwards stops the
//! building or takes it away. The sim (the `Build` command), the client (the
//! build menu's checklist and the placement ghost) and the computer
//! opponents all judge them from [`Holdings::of`] with
//! [`Requirement::progress`], so they agree. A match may be played without
//! them ([`crate::SkirmishSetup::requirements`]).

use serde::{Deserialize, Serialize};

use crate::commands::{BuildingType, UnitType};
use crate::ids::PlayerId;
use crate::territory::Territory;

/// One thing a building requires of whoever lays it.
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
            Requirement::Soldiers { count } => (holdings.soldiers, count),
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
            Requirement::Soldiers { .. } => None,
        }
    }

    /// What it asks, for a checklist: "A granary", "6 farms", "A library in
    /// 2 cities", "20 soldiers".
    pub fn describe(&self) -> String {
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
            Requirement::Soldiers { count: 1 } => "A soldier".to_owned(),
            Requirement::Soldiers { count } => format!("{count} soldiers"),
        }
    }
}

/// "A library", "An oil well".
fn a(noun: &str) -> String {
    let article = match noun.chars().next() {
        Some('a' | 'e' | 'i' | 'o') => "An",
        _ => "A",
    };
    format!("{article} {noun}")
}

/// What a player holds, as far as requirements ask.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Holdings {
    /// Each of their buildings that stands finished and settled: its type,
    /// and the city it is in (the town center's id), if it is in one.
    buildings: Vec<(BuildingType, Option<u64>)>,
    /// Their soldiers alive.
    soldiers: u32,
}

impl Holdings {
    /// What `player` holds. `buildings` is every building standing finished
    /// and settled (not a foundation, nor a captured one still settling in)
    /// as (type, owner, x, z), and `units` every unit alive as (type,
    /// owner), those inside a building or aboard a ship too.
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
        let soldiers = units
            .into_iter()
            .filter(|&(kind, owner)| owner == player && kind.is_military())
            .count() as u32;
        Self {
            buildings,
            soldiers,
        }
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
    }
}
