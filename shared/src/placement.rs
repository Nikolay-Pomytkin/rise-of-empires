//! Building placement rules, shared by the sim (which enforces them) and the
//! client (which previews them on the placement ghost).

use crate::commands::BuildingType;
use crate::map::{GameMap, Terrain};
use crate::resources::ResourceBundle;

impl BuildingType {
    pub const ALL: [BuildingType; 2] = [BuildingType::TownCenter, BuildingType::Barracks];

    /// Side of the building's square footprint, in tiles.
    pub fn footprint(self) -> u32 {
        match self {
            BuildingType::TownCenter => 4,
            BuildingType::Barracks => 3,
        }
    }

    /// How far the building sees, in tiles. Drives its owner's fog of war.
    pub fn sight(self) -> f32 {
        match self {
            BuildingType::TownCenter => 10.0,
            BuildingType::Barracks => 7.0,
        }
    }

    pub fn cost(self) -> ResourceBundle {
        match self {
            BuildingType::TownCenter => ResourceBundle::new(0, 400, 0, 200),
            BuildingType::Barracks => ResourceBundle::new(0, 200, 0, 100),
        }
    }
}

/// Something already standing on the map that a new building may not overlap.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Obstacle {
    pub x: f32,
    pub z: f32,
    /// Side of its square footprint, in tiles (1 for a resource node).
    pub size: u32,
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
}

impl SiteProblem {
    pub fn describe(self) -> &'static str {
        match self {
            SiteProblem::OffMap => "Too close to the edge of the map",
            SiteProblem::Water => "Can't build on water",
            SiteProblem::Occupied => "Something is in the way",
        }
    }
}

/// Tiles a building centred on tile (x, z) covers: every tile its square
/// footprint touches, so no part of it hangs over water.
pub fn footprint_tiles(building: BuildingType, x: i32, z: i32) -> impl Iterator<Item = (i32, i32)> {
    let size = building.footprint() as i32;
    // A footprint of side n centred on a tile centre spans n/2 either side;
    // it touches tiles whose centres are less than (n + 1) / 2 away.
    let reach = size / 2;
    (z - reach..=z + reach).flat_map(move |tz| (x - reach..=x + reach).map(move |tx| (tx, tz)))
}

/// Check whether `building` may be placed centred on tile (x, z).
pub fn check_site(
    map: &GameMap,
    building: BuildingType,
    x: i32,
    z: i32,
    obstacles: impl IntoIterator<Item = Obstacle>,
) -> Result<(), SiteProblem> {
    let half = map.half();
    // Checked before building the footprint, so extreme coordinates from a
    // client can't overflow.
    if x.unsigned_abs() > half as u32 || z.unsigned_abs() > half as u32 {
        return Err(SiteProblem::OffMap);
    }
    let mut on_water = false;
    for (tx, tz) in footprint_tiles(building, x, z) {
        if tx.abs() > half || tz.abs() > half {
            return Err(SiteProblem::OffMap);
        }
        on_water |= map.terrain(tx, tz) == Terrain::Water;
    }
    if on_water {
        return Err(SiteProblem::Water);
    }

    let size = building.footprint() as f32;
    for obstacle in obstacles {
        // Two squares overlap when their centres are closer than half the
        // sum of their sides on both axes.
        let reach = (size + obstacle.size as f32) / 2.0;
        if (obstacle.x - x as f32).abs() < reach && (obstacle.z - z as f32).abs() < reach {
            return Err(SiteProblem::Occupied);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::MapKind;

    #[test]
    fn footprint_covers_the_building_square() {
        let tiles: Vec<_> = footprint_tiles(BuildingType::Barracks, 10, -4).collect();
        assert_eq!(tiles.len(), 9);
        assert!(tiles.contains(&(9, -5)) && tiles.contains(&(11, -3)));
        // An even footprint touches half tiles at its edges, so it covers 5 x 5.
        assert_eq!(footprint_tiles(BuildingType::TownCenter, 0, 0).count(), 25);
    }

    #[test]
    fn rejects_water_edges_and_overlaps() {
        let map = GameMap::generate(MapKind::Continents, 12345, 64);
        let (sx, sz) = map.starts()[0];
        let (sx, sz) = (sx as i32, sz as i32);
        assert_eq!(check_site(&map, BuildingType::Barracks, sx, sz, []), Ok(()));

        // Walk east to the shore: a barracks centred on the last land tile
        // hangs over the water.
        let mut x = sx;
        while map.terrain(x + 1, sz) == Terrain::Land {
            x += 1;
        }
        assert_eq!(
            check_site(&map, BuildingType::Barracks, x, sz, []),
            Err(SiteProblem::Water)
        );
        assert_eq!(
            check_site(&map, BuildingType::Barracks, 64, 0, []),
            Err(SiteProblem::OffMap)
        );
        assert_eq!(
            check_site(&map, BuildingType::Barracks, i32::MIN, i32::MAX, []),
            Err(SiteProblem::OffMap)
        );

        let tree = Obstacle {
            x: sx as f32 + 1.5,
            z: sz as f32,
            size: 1,
        };
        assert_eq!(
            check_site(&map, BuildingType::Barracks, sx, sz, [tree]),
            Err(SiteProblem::Occupied)
        );
        // Three tiles away the tree is clear of a 3 x 3 barracks.
        assert_eq!(
            check_site(&map, BuildingType::Barracks, sx - 2, sz, [tree]),
            Ok(())
        );
    }
}
