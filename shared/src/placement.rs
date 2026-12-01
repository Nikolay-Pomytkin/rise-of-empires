//! Building placement rules, shared by the sim (which enforces them) and the
//! client (which previews them on the placement ghost).
//!
//! The sim runs these, so they use only deterministic float arithmetic
//! (`+ - * /`, `sqrt`, comparisons).

use crate::buildings::{BuildingDef, Placement};
use crate::commands::BuildingType;
use crate::ids::PlayerId;
use crate::map::{GameMap, Terrain};
use crate::resources::ResourceType;
use crate::territory::Territory;

impl BuildingType {
    pub const ALL: [BuildingType; 6] = [
        BuildingType::TownCenter,
        BuildingType::Farm,
        BuildingType::LumberCamp,
        BuildingType::Mine,
        BuildingType::Barracks,
        BuildingType::Library,
    ];
}

/// What already stands on a spot of the map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OccupantKind {
    Building(BuildingType),
    Resource(ResourceType),
}

/// Something on the map a new building may not overlap, and that some
/// placement rules look for (forests, deposits, existing mines).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Occupant {
    pub x: f32,
    pub z: f32,
    /// Side of its square footprint, in tiles (1 for a resource node).
    pub size: u32,
    pub kind: OccupantKind,
}

/// Why a building can't go on a site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiteProblem {
    /// Part of the footprint is off the map.
    OffMap,
    /// Part of the footprint is on water.
    Water,
    /// The footprint overlaps a building or resource.
    Occupied,
    /// Needs to be near more of this resource (a lumber camp by a forest).
    NeedsResource(ResourceType),
    /// Needs to be next to a deposit of this resource (a mine).
    NeedsDeposit(ResourceType),
    /// The nearby deposit already has one.
    DepositTaken,
    /// Part of the footprint is outside the player's borders.
    OutsideBorders,
}

impl SiteProblem {
    pub fn describe(self) -> &'static str {
        match self {
            SiteProblem::OffMap => "Too close to the edge of the map",
            SiteProblem::Water => "Can't build on water",
            SiteProblem::Occupied => "Something is in the way",
            SiteProblem::NeedsResource(ResourceType::Wood) => "Build it next to a forest",
            SiteProblem::NeedsResource(_) => "Build it next to its resource",
            SiteProblem::NeedsDeposit(ResourceType::Stone) => "Build it next to a stone deposit",
            SiteProblem::NeedsDeposit(_) => "Build it next to a deposit",
            SiteProblem::DepositTaken => "That deposit already has one",
            SiteProblem::OutsideBorders => "Build inside your borders",
        }
    }
}

/// Straight-line distance on the map, in tiles.
pub fn distance(ax: f32, az: f32, bx: f32, bz: f32) -> f32 {
    let (dx, dz) = (ax - bx, az - bz);
    (dx * dx + dz * dz).sqrt()
}

/// Tiles a building of footprint `size` centred on tile (x, z) covers: every
/// tile its square footprint touches, so no part of it hangs over water.
pub fn footprint_tiles(size: u32, x: i32, z: i32) -> impl Iterator<Item = (i32, i32)> {
    // A footprint of side n centred on a tile centre spans n/2 either side;
    // it touches tiles whose centres are less than (n + 1) / 2 away.
    let reach = size as i32 / 2;
    (z - reach..=z + reach).flat_map(move |tz| (x - reach..=x + reach).map(move |tx| (tx, tz)))
}

/// Check whether `player` may place the building `def` centred on tile
/// (x, z): on dry land, inside their borders, clear of everything, and
/// meeting the building's own placement rule.
pub fn check_site(
    map: &GameMap,
    territory: &Territory,
    player: PlayerId,
    def: &BuildingDef,
    x: i32,
    z: i32,
    occupants: &[Occupant],
) -> Result<(), SiteProblem> {
    let half = map.half();
    // Checked before building the footprint, so extreme coordinates from a
    // client can't overflow.
    if x.unsigned_abs() > half as u32 || z.unsigned_abs() > half as u32 {
        return Err(SiteProblem::OffMap);
    }
    let mut on_water = false;
    for (tx, tz) in footprint_tiles(def.footprint, x, z) {
        if tx.abs() > half || tz.abs() > half {
            return Err(SiteProblem::OffMap);
        }
        on_water |= map.terrain(tx, tz) == Terrain::Water;
    }
    if on_water {
        return Err(SiteProblem::Water);
    }
    if !territory.covers(player, footprint_tiles(def.footprint, x, z)) {
        return Err(SiteProblem::OutsideBorders);
    }

    let (cx, cz) = (x as f32, z as f32);
    let size = def.footprint as f32;
    for occupant in occupants {
        // Two squares overlap when their centres are closer than half the
        // sum of their sides on both axes.
        let reach = (size + occupant.size as f32) / 2.0;
        if (occupant.x - cx).abs() < reach && (occupant.z - cz).abs() < reach {
            return Err(SiteProblem::Occupied);
        }
    }

    match def.placement {
        Placement::Anywhere => Ok(()),
        Placement::NearResource {
            resource,
            count,
            radius,
        } => {
            let nearby = occupants
                .iter()
                .filter(|o| {
                    o.kind == OccupantKind::Resource(resource)
                        && distance(o.x, o.z, cx, cz) <= radius
                })
                .count();
            if nearby as u32 >= count {
                Ok(())
            } else {
                Err(SiteProblem::NeedsResource(resource))
            }
        }
        Placement::NextToDeposit { resource, radius } => {
            let mut deposits = occupants.iter().filter(|o| {
                o.kind == OccupantKind::Resource(resource) && distance(o.x, o.z, cx, cz) <= radius
            });
            let Some(first) = deposits.next() else {
                return Err(SiteProblem::NeedsDeposit(resource));
            };
            // A deposit is taken if another building of this type is within
            // reach of it.
            let taken = |deposit: &Occupant| {
                occupants.iter().any(|o| {
                    o.kind == OccupantKind::Building(def.building_type)
                        && distance(o.x, o.z, deposit.x, deposit.z) <= radius
                })
            };
            if !taken(first) || deposits.any(|d| !taken(d)) {
                Ok(())
            } else {
                Err(SiteProblem::DepositTaken)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buildings::WorkDef;
    use crate::map::MapKind;
    use crate::resources::ResourceBundle;
    use crate::territory::Claim;

    fn def(building_type: BuildingType, footprint: u32, placement: Placement) -> BuildingDef {
        BuildingDef {
            building_type,
            name: format!("{building_type:?}"),
            description: String::new(),
            cost: ResourceBundle::ZERO,
            build_ticks: 10,
            hp: 100,
            footprint,
            sight: 5.0,
            population: 0,
            trains: Vec::new(),
            researches: false,
            work: Some(WorkDef {
                resource: ResourceType::Wood,
                slots: 1,
                per_minute: 1,
            }),
            placement,
        }
    }

    const ME: PlayerId = PlayerId(1);

    /// Borders around (x, z) for player 1.
    fn borders(map: &GameMap, x: f32, z: f32) -> Territory {
        Territory::compute(
            map.half(),
            &[Claim {
                id: 1,
                owner: ME,
                x,
                z,
            }],
        )
    }

    fn resource(x: f32, z: f32, resource: ResourceType) -> Occupant {
        Occupant {
            x,
            z,
            size: 1,
            kind: OccupantKind::Resource(resource),
        }
    }

    #[test]
    fn footprint_covers_the_building_square() {
        let tiles: Vec<_> = footprint_tiles(3, 10, -4).collect();
        assert_eq!(tiles.len(), 9);
        assert!(tiles.contains(&(9, -5)) && tiles.contains(&(11, -3)));
        // An even footprint touches half tiles at its edges.
        assert_eq!(footprint_tiles(4, 0, 0).count(), 25);
        assert_eq!(footprint_tiles(2, 0, 0).count(), 9);
    }

    #[test]
    fn rejects_water_edges_and_overlaps() {
        let map = GameMap::generate(MapKind::Continents, 12345, 64);
        let (sx, sz) = map.starts()[0];
        let (sx, sz) = (sx as i32, sz as i32);
        let barracks = def(BuildingType::Barracks, 3, Placement::Anywhere);
        // Borders everywhere near the start, so only the land rules matter.
        let land = Territory::compute(
            map.half(),
            &[sx, sx + 14, sx + 28, sx - 14]
                .iter()
                .enumerate()
                .map(|(i, &cx)| Claim {
                    id: i as u64,
                    owner: ME,
                    x: cx as f32,
                    z: sz as f32,
                })
                .collect::<Vec<_>>(),
        );
        assert_eq!(check_site(&map, &land, ME, &barracks, sx, sz, &[]), Ok(()));

        let mut x = sx;
        while map.terrain(x + 1, sz) == Terrain::Land {
            x += 1;
        }
        assert_eq!(
            check_site(&map, &land, ME, &barracks, x, sz, &[]),
            Err(SiteProblem::Water)
        );
        assert_eq!(
            check_site(&map, &land, ME, &barracks, 64, 0, &[]),
            Err(SiteProblem::OffMap)
        );
        assert_eq!(
            check_site(&map, &land, ME, &barracks, i32::MIN, i32::MAX, &[]),
            Err(SiteProblem::OffMap)
        );

        let tree = resource(sx as f32 + 1.5, sz as f32, ResourceType::Wood);
        assert_eq!(
            check_site(&map, &land, ME, &barracks, sx, sz, &[tree]),
            Err(SiteProblem::Occupied)
        );
        assert_eq!(
            check_site(&map, &land, ME, &barracks, sx - 2, sz, &[tree]),
            Ok(())
        );
    }

    #[test]
    fn only_inside_your_borders() {
        let map = GameMap::generate(MapKind::Open, 1, 40);
        let land = borders(&map, 0.0, 0.0);
        let farm = def(BuildingType::Farm, 2, Placement::Anywhere);
        assert_eq!(check_site(&map, &land, ME, &farm, 5, 5, &[]), Ok(()));
        // Straddling the border, and well outside it.
        assert_eq!(
            check_site(&map, &land, ME, &farm, 14, 0, &[]),
            Err(SiteProblem::OutsideBorders)
        );
        assert_eq!(
            check_site(&map, &land, ME, &farm, 30, 0, &[]),
            Err(SiteProblem::OutsideBorders)
        );
        // Someone else's land.
        assert_eq!(
            check_site(&map, &land, PlayerId(2), &farm, 5, 5, &[]),
            Err(SiteProblem::OutsideBorders)
        );
    }

    #[test]
    fn lumber_camps_need_a_forest() {
        let map = GameMap::generate(MapKind::Open, 1, 32);
        let land = borders(&map, 0.0, 0.0);
        let camp = def(
            BuildingType::LumberCamp,
            2,
            Placement::NearResource {
                resource: ResourceType::Wood,
                count: 3,
                radius: 6.0,
            },
        );
        let forest: Vec<Occupant> = (0..3)
            .map(|i| resource(4.0 + i as f32, 0.0, ResourceType::Wood))
            .collect();
        assert_eq!(check_site(&map, &land, ME, &camp, 0, 0, &forest), Ok(()));
        assert_eq!(
            check_site(&map, &land, ME, &camp, 0, 0, &forest[..2]),
            Err(SiteProblem::NeedsResource(ResourceType::Wood))
        );
        assert_eq!(
            check_site(&map, &land, ME, &camp, -10, 0, &forest),
            Err(SiteProblem::NeedsResource(ResourceType::Wood))
        );
    }

    #[test]
    fn one_mine_per_deposit() {
        let map = GameMap::generate(MapKind::Open, 1, 32);
        let land = borders(&map, 0.0, 0.0);
        let mine = def(
            BuildingType::Mine,
            2,
            Placement::NextToDeposit {
                resource: ResourceType::Stone,
                radius: 2.6,
            },
        );
        let deposit = resource(0.0, 0.0, ResourceType::Stone);
        // Beside the deposit, not on top of it.
        assert_eq!(check_site(&map, &land, ME, &mine, 2, 0, &[deposit]), Ok(()));
        assert_eq!(
            check_site(&map, &land, ME, &mine, 0, 0, &[deposit]),
            Err(SiteProblem::Occupied)
        );
        assert_eq!(
            check_site(&map, &land, ME, &mine, 6, 0, &[deposit]),
            Err(SiteProblem::NeedsDeposit(ResourceType::Stone))
        );
        let existing = Occupant {
            x: 0.0,
            z: 2.0,
            size: 2,
            kind: OccupantKind::Building(BuildingType::Mine),
        };
        assert_eq!(
            check_site(&map, &land, ME, &mine, 2, 0, &[deposit, existing]),
            Err(SiteProblem::DepositTaken)
        );
    }
}
