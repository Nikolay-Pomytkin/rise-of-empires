//! Building placement rules, shared by the sim (which enforces them) and the
//! client (which previews them on the placement ghost).
//!
//! The sim runs these, so they use only deterministic float arithmetic
//! (`+ - * /`, `sqrt`, comparisons).

use crate::buildings::{BuildingDef, Placement};
use crate::commands::BuildingType;
use crate::ids::{EntityId, PlayerId};
use crate::map::{GameMap, Terrain};
use crate::resources::ResourceType;
use crate::territory::Territory;

/// The widest a building may be, in tiles (a wonder). Code that searches
/// near buildings (combat's buckets, the scaffolds) allows for this much.
pub const MAX_FOOTPRINT: u32 = 6;

impl BuildingType {
    pub const ALL: [BuildingType; 23] = [
        BuildingType::TownCenter,
        BuildingType::Farm,
        BuildingType::LumberCamp,
        BuildingType::Mine,
        BuildingType::OilWell,
        BuildingType::Granary,
        BuildingType::LumberMill,
        BuildingType::Smelter,
        BuildingType::Market,
        BuildingType::Barracks,
        BuildingType::Library,
        BuildingType::Dockyard,
        BuildingType::University,
        BuildingType::Stable,
        BuildingType::SiegeFactory,
        BuildingType::Castle,
        BuildingType::HangingGardens,
        BuildingType::GreatLibrary,
        BuildingType::Colossus,
        BuildingType::GreatPyramid,
        BuildingType::TerracottaArmy,
        BuildingType::GreatWall,
        BuildingType::HagiaSophia,
    ];

    /// Lower-case plural for messages ("farms", "libraries").
    pub fn plural(self) -> &'static str {
        match self {
            BuildingType::TownCenter => "town centers",
            BuildingType::Barracks => "barracks",
            BuildingType::Farm => "farms",
            BuildingType::LumberCamp => "lumber camps",
            BuildingType::Mine => "mines",
            BuildingType::Library => "libraries",
            BuildingType::Granary => "granaries",
            BuildingType::LumberMill => "lumber mills",
            BuildingType::Smelter => "smelters",
            BuildingType::Dockyard => "dockyards",
            BuildingType::University => "universities",
            BuildingType::Stable => "stables",
            BuildingType::SiegeFactory => "siege factories",
            BuildingType::OilWell => "oil wells",
            BuildingType::Castle => "castles",
            BuildingType::Market => "markets",
            // One of each in the world; never counted in the plural.
            BuildingType::HangingGardens => "the Hanging Gardens",
            BuildingType::GreatLibrary => "the Great Library",
            BuildingType::Colossus => "the Colossus",
            BuildingType::GreatPyramid => "the Great Pyramid",
            BuildingType::TerracottaArmy => "the Terracotta Army",
            BuildingType::GreatWall => "the Great Wall",
            BuildingType::HagiaSophia => "the Hagia Sophia",
        }
    }

    /// Lower-case name for messages ("farm", "lumber mill").
    pub fn noun(self) -> &'static str {
        match self {
            BuildingType::TownCenter => "town center",
            BuildingType::Barracks => "barracks",
            BuildingType::Farm => "farm",
            BuildingType::LumberCamp => "lumber camp",
            BuildingType::Mine => "mine",
            BuildingType::Library => "library",
            BuildingType::Granary => "granary",
            BuildingType::LumberMill => "lumber mill",
            BuildingType::Smelter => "smelter",
            BuildingType::Dockyard => "dockyard",
            BuildingType::University => "university",
            BuildingType::Stable => "stable",
            BuildingType::SiegeFactory => "siege factory",
            BuildingType::OilWell => "oil well",
            BuildingType::Castle => "castle",
            BuildingType::Market => "market",
            BuildingType::HangingGardens => "the Hanging Gardens",
            BuildingType::GreatLibrary => "the Great Library",
            BuildingType::Colossus => "the Colossus",
            BuildingType::GreatPyramid => "the Great Pyramid",
            BuildingType::TerracottaArmy => "the Terracotta Army",
            BuildingType::GreatWall => "the Great Wall",
            BuildingType::HagiaSophia => "the Hagia Sophia",
        }
    }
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
    /// Who owns it (`None` for a resource node).
    pub owner: Option<PlayerId>,
    /// A resource node already worked by a building that claims its nodes
    /// (a tree a lumber camp cuts). It doesn't count for placement rules.
    pub claimed: bool,
}

/// The free nodes a building at (x, z) claims: up to `max` of `nodes` (id,
/// x, z) within `radius`, nearest first (ties by id).
pub fn claim_nodes(
    x: f32,
    z: f32,
    radius: f32,
    max: u32,
    nodes: impl IntoIterator<Item = (EntityId, f32, f32)>,
) -> Vec<(EntityId, f32, f32)> {
    let mut near: Vec<(f32, EntityId, f32, f32)> = nodes
        .into_iter()
        .map(|(id, nx, nz)| (distance(x, z, nx, nz), id, nx, nz))
        .filter(|(d, ..)| *d <= radius)
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    near.into_iter()
        .take(max as usize)
        .map(|(_, id, nx, nz)| (id, nx, nz))
        .collect()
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
    /// The building's centre is outside every one of the player's cities.
    OutsideCity,
    /// The city already has as many of this building as it may.
    CityLimit { building: BuildingType, limit: u32 },
    /// Needs open water along one side (a dockyard).
    NeedsCoast,
    /// A wonder someone has already finished: there is one in the world.
    WonderBuilt,
    /// A wonder the player is already building (one foundation each).
    AlreadyBuilding,
}

impl SiteProblem {
    pub fn describe(self) -> String {
        let text = match self {
            SiteProblem::OffMap => "Too close to the edge of the map",
            SiteProblem::Water => "Can't build on water",
            SiteProblem::Occupied => "Something is in the way",
            SiteProblem::NeedsResource(ResourceType::Wood) => "Build it next to a forest",
            SiteProblem::NeedsResource(_) => "Build it next to its resource",
            SiteProblem::NeedsDeposit(ResourceType::Stone) => "Build it next to a stone deposit",
            SiteProblem::NeedsDeposit(_) => "Build it next to a deposit",
            SiteProblem::DepositTaken => "That deposit already has one",
            SiteProblem::OutsideBorders => "Build inside your borders",
            SiteProblem::OutsideCity => "Build inside a city's borders",
            SiteProblem::NeedsCoast => "Build it on the shore, with water along one side",
            SiteProblem::WonderBuilt => "It has already been built: there is only one",
            SiteProblem::AlreadyBuilding => "You are already building it",
            SiteProblem::CityLimit { building, limit: 1 } => {
                return format!("This city already has a {}", building.noun());
            }
            SiteProblem::CityLimit { building, limit } => {
                return format!("This city already has {limit} {}", building.plural());
            }
        };
        text.to_owned()
    }
}

/// Why `player` can't lay wonder `kind` anywhere: someone has finished it,
/// or they have a foundation of it already. `buildings` is every building
/// in the world as (type, owner, finished).
pub fn wonder_problem(
    kind: BuildingType,
    player: PlayerId,
    buildings: impl IntoIterator<Item = (BuildingType, Option<PlayerId>, bool)>,
) -> Option<SiteProblem> {
    let mut building = false;
    for (other, owner, finished) in buildings {
        if other != kind {
            continue;
        }
        if finished {
            return Some(SiteProblem::WonderBuilt);
        }
        building |= owner == Some(player);
    }
    building.then_some(SiteProblem::AlreadyBuilding)
}

/// Straight-line distance on the map, in tiles.
pub fn distance(ax: f32, az: f32, bx: f32, bz: f32) -> f32 {
    let (dx, dz) = (ax - bx, az - bz);
    (dx * dx + dz * dz).sqrt()
}

/// Placement steps per tile: buildings snap to half tiles.
pub const GRID_STEPS: i32 = 2;

/// The map position, in tiles, of placement grid step (x, z).
pub fn grid_position(x: i32, z: i32) -> (f32, f32) {
    let steps = GRID_STEPS as f32;
    (x as f32 / steps, z as f32 / steps)
}

/// The placement grid step nearest a map position given in tiles.
pub fn nearest_grid_step(tiles: f32) -> i32 {
    (tiles * GRID_STEPS as f32).round() as i32
}

/// The placement grid step at the centre of whole tile `tile`.
pub fn tile_grid_step(tile: i32) -> i32 {
    tile.saturating_mul(GRID_STEPS)
}

/// Tiles a building of footprint `size` centred at (x, z), in tiles, covers:
/// every tile its square footprint overlaps, so no part of it hangs over
/// water or another player's land. Tile `t` spans `t - 0.5..t + 0.5`.
pub fn footprint_tiles(size: u32, x: f32, z: f32) -> impl Iterator<Item = (i32, i32)> {
    let half = size as f32 / 2.0;
    // Tiles strictly overlapping `centre - half..centre + half`.
    let span = move |centre: f32| {
        let first = (centre - half - 0.5).floor() as i32 + 1;
        let last = (centre + half + 0.5).ceil() as i32 - 1;
        first..=last
    };
    let xs = span(x);
    span(z).flat_map(move |tz| xs.clone().map(move |tx| (tx, tz)))
}

/// A side of a building's square footprint, by the grid direction it faces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    /// Facing +x.
    PlusX,
    /// Facing +z.
    PlusZ,
    /// Facing -x.
    MinusX,
    /// Facing -z.
    MinusZ,
}

impl Side {
    pub const ALL: [Side; 4] = [Side::PlusX, Side::PlusZ, Side::MinusX, Side::MinusZ];

    /// Unit step in grid (x, z) the side faces.
    pub fn step(self) -> (i32, i32) {
        match self {
            Side::PlusX => (1, 0),
            Side::PlusZ => (0, 1),
            Side::MinusX => (-1, 0),
            Side::MinusZ => (0, -1),
        }
    }
}

/// Water tiles a side must have along it for a coastal building: at least
/// all but one of the footprint's width.
fn coast_needed(size: u32) -> usize {
    size.saturating_sub(1).max(1) as usize
}

/// The side of a building of footprint `size` centred at (x, z) that faces
/// open water: the side whose row of tiles just outside the footprint is
/// (nearly all) water, and the row beyond it too. The side with the most
/// water wins, ties going in [`Side::ALL`] order. `None` if no side does.
/// The sim checks a dockyard's site with it and the client turns the
/// dockyard's art to face the same way.
pub fn coast_side(map: &GameMap, size: u32, x: f32, z: f32) -> Option<Side> {
    let tiles: Vec<(i32, i32)> = footprint_tiles(size, x, z).collect();
    let (min_x, max_x) = (
        tiles.iter().map(|t| t.0).min()?,
        tiles.iter().map(|t| t.0).max()?,
    );
    let (min_z, max_z) = (
        tiles.iter().map(|t| t.1).min()?,
        tiles.iter().map(|t| t.1).max()?,
    );
    let water = |tx: i32, tz: i32| map.terrain(tx, tz) == Terrain::Water;
    let mut best: Option<(usize, Side)> = None;
    for side in Side::ALL {
        // The row just outside the side, and the one beyond it.
        let rows: [Vec<(i32, i32)>; 2] = [1, 2].map(|out| match side {
            Side::PlusX => (min_z..=max_z).map(|tz| (max_x + out, tz)).collect(),
            Side::MinusX => (min_z..=max_z).map(|tz| (min_x - out, tz)).collect(),
            Side::PlusZ => (min_x..=max_x).map(|tx| (tx, max_z + out)).collect(),
            Side::MinusZ => (min_x..=max_x).map(|tx| (tx, min_z - out)).collect(),
        });
        let near = rows[0].iter().filter(|&&(tx, tz)| water(tx, tz)).count();
        let far = rows[1].iter().filter(|&&(tx, tz)| water(tx, tz)).count();
        let needed = coast_needed(size);
        if near >= needed && far >= needed && best.is_none_or(|(most, _)| near + far > most) {
            best = Some((near + far, side));
        }
    }
    best.map(|(_, side)| side)
}

/// Check whether `player` may place the building `def` centred on placement
/// grid step (x, z) (see [`GRID_STEPS`]): on dry land, inside their borders
/// (with its centre in a city, for city buildings), clear of everything,
/// under the city's limit for the building, and meeting the building's own
/// placement rule.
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
    let limit = tile_grid_step(half).unsigned_abs();
    if x.unsigned_abs() > limit || z.unsigned_abs() > limit {
        return Err(SiteProblem::OffMap);
    }
    let (cx, cz) = grid_position(x, z);
    let mut on_water = false;
    for (tx, tz) in footprint_tiles(def.footprint, cx, cz) {
        if tx.abs() > half || tz.abs() > half {
            return Err(SiteProblem::OffMap);
        }
        on_water |= map.terrain(tx, tz) == Terrain::Water;
    }
    if on_water {
        return Err(SiteProblem::Water);
    }
    if !territory.covers(player, footprint_tiles(def.footprint, cx, cz)) {
        return Err(SiteProblem::OutsideBorders);
    }

    let size = def.footprint as f32;
    for occupant in occupants {
        // Two squares overlap when their centres are closer than half the
        // sum of their sides on both axes.
        let reach = (size + occupant.size as f32) / 2.0;
        if (occupant.x - cx).abs() < reach && (occupant.z - cz).abs() < reach {
            return Err(SiteProblem::Occupied);
        }
    }

    // Only the centre must be in the city, so a building may straddle the
    // city's border line.
    if def.city_only && territory.city_at(player, cx, cz).is_none() {
        return Err(SiteProblem::OutsideCity);
    }
    if let Some(limit) = def.per_city {
        let Some(city) = territory.city_at(player, cx, cz) else {
            return Err(SiteProblem::OutsideCity);
        };
        let in_city = occupants
            .iter()
            .filter(|o| {
                o.kind == OccupantKind::Building(def.building_type)
                    && o.owner == Some(player)
                    && territory.city_at(player, o.x, o.z).map(|c| c.id) == Some(city.id)
            })
            .count();
        if in_city as u32 >= limit {
            return Err(SiteProblem::CityLimit {
                building: def.building_type,
                limit,
            });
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
                        && !o.claimed
                        && distance(o.x, o.z, cx, cz) <= radius
                })
                .count();
            if nearby as u32 >= count {
                Ok(())
            } else {
                Err(SiteProblem::NeedsResource(resource))
            }
        }
        Placement::Coast => {
            if coast_side(map, def.footprint, cx, cz).is_some() {
                Ok(())
            } else {
                Err(SiteProblem::NeedsCoast)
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
                per_node: false,
                workers: crate::commands::UnitType::Citizen,
                on_completion: 0,
            }),
            placement,
            city_only: false,
            per_city: None,
            boost: None,
            storage: ResourceBundle::ZERO,
            armor: 0,
            category: crate::buildings::BuildingCategory::Civilian,
            required_age: None,
            max_builders: None,
            effects: Vec::new(),
            unlocked_by: None,
            attack: None,
            garrison: None,
            border_push: 0,
            trade_post: false,
        }
    }

    const ME: PlayerId = PlayerId(1);

    /// [`check_site`] for a building centred on whole tile (x, z).
    fn check_tile(
        map: &GameMap,
        territory: &Territory,
        player: PlayerId,
        def: &BuildingDef,
        x: i32,
        z: i32,
        occupants: &[Occupant],
    ) -> Result<(), SiteProblem> {
        check_site(
            map,
            territory,
            player,
            def,
            tile_grid_step(x),
            tile_grid_step(z),
            occupants,
        )
    }

    /// Borders around (x, z) for player 1.
    fn borders(map: &GameMap, x: f32, z: f32) -> Territory {
        Territory::compute(map.half(), &[Claim::new(1, ME, x, z)])
    }

    fn resource(x: f32, z: f32, resource: ResourceType) -> Occupant {
        Occupant {
            claimed: false,
            x,
            z,
            size: 1,
            kind: OccupantKind::Resource(resource),
            owner: None,
        }
    }

    fn building(x: f32, z: f32, building_type: BuildingType, owner: PlayerId) -> Occupant {
        Occupant {
            x,
            z,
            size: 2,
            kind: OccupantKind::Building(building_type),
            owner: Some(owner),
            claimed: false,
        }
    }

    #[test]
    fn footprint_covers_the_building_square() {
        let tiles: Vec<_> = footprint_tiles(3, 10.0, -4.0).collect();
        assert_eq!(tiles.len(), 9);
        assert!(tiles.contains(&(9, -5)) && tiles.contains(&(11, -3)));
        // An even footprint on a tile centre touches half tiles at its edges.
        assert_eq!(footprint_tiles(4, 0.0, 0.0).count(), 25);
        assert_eq!(footprint_tiles(2, 0.0, 0.0).count(), 9);
        // Half a tile over, its edges fall between tiles.
        let tiles: Vec<_> = footprint_tiles(2, 0.5, 0.5).collect();
        assert_eq!(tiles, vec![(0, 0), (1, 0), (0, 1), (1, 1)]);
        // And an odd one half a tile over straddles tiles instead.
        assert_eq!(footprint_tiles(3, 0.5, 0.0).count(), 4 * 3);
    }

    #[test]
    fn grid_steps_are_half_tiles() {
        assert_eq!(grid_position(3, -5), (1.5, -2.5));
        assert_eq!(nearest_grid_step(1.3), 3);
        assert_eq!(nearest_grid_step(-2.2), -4);
        assert_eq!(tile_grid_step(7), 14);
        assert_eq!(tile_grid_step(i32::MAX), i32::MAX);
    }

    #[test]
    fn rejects_water_edges_and_overlaps() {
        let map = GameMap::generate(MapKind::Islands, 12345, 64);
        let (sx, sz) = map.starts()[0];
        let (sx, sz) = (sx as i32, sz as i32);
        let barracks = def(BuildingType::Barracks, 3, Placement::Anywhere);
        // Borders everywhere near the start, so only the land rules matter.
        let land = Territory::compute(
            map.half(),
            &[sx, sx + 14, sx + 28, sx - 14]
                .iter()
                .enumerate()
                .map(|(i, &cx)| Claim::new(i as u64, ME, cx as f32, sz as f32))
                .collect::<Vec<_>>(),
        );
        assert_eq!(check_tile(&map, &land, ME, &barracks, sx, sz, &[]), Ok(()));

        let mut x = sx;
        while map.terrain(x + 1, sz) == Terrain::Land {
            x += 1;
        }
        assert_eq!(
            check_tile(&map, &land, ME, &barracks, x, sz, &[]),
            Err(SiteProblem::Water)
        );
        assert_eq!(
            check_tile(&map, &land, ME, &barracks, 64, 0, &[]),
            Err(SiteProblem::OffMap)
        );
        assert_eq!(
            check_tile(&map, &land, ME, &barracks, i32::MIN, i32::MAX, &[]),
            Err(SiteProblem::OffMap)
        );

        let tree = resource(sx as f32 + 1.5, sz as f32, ResourceType::Wood);
        assert_eq!(
            check_tile(&map, &land, ME, &barracks, sx, sz, &[tree]),
            Err(SiteProblem::Occupied)
        );
        assert_eq!(
            check_tile(&map, &land, ME, &barracks, sx - 2, sz, &[tree]),
            Ok(())
        );
    }

    #[test]
    fn a_dockyard_stands_on_the_shore_facing_the_water() {
        let map = GameMap::generate(MapKind::Islands, 12345, 64);
        let (sx, sz) = map.starts()[0];
        let (sx, sz) = (sx as i32, sz as i32);
        let land = Territory::compute(
            map.half(),
            &[Claim {
                radius: 60.0,
                ..Claim::new(1, ME, sx as f32, sz as f32)
            }],
        );
        let dockyard = def(BuildingType::Dockyard, 3, Placement::Coast);
        // Inland: no water beside it.
        assert_eq!(
            check_tile(&map, &land, ME, &dockyard, sx, sz, &[]),
            Err(SiteProblem::NeedsCoast)
        );
        // Somewhere on this island's shore there is a site, facing water.
        let mut found = None;
        'search: for r in 4..60 {
            for (dx, dz) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                let (cx, cz) = (sx + dx * r, sz + dz * r);
                if check_tile(&map, &land, ME, &dockyard, cx, cz, &[]).is_ok() {
                    found = Some((cx, cz));
                    break 'search;
                }
            }
        }
        let (cx, cz) = found.expect("a dockyard site on the shore");
        let side = coast_side(&map, 3, cx as f32, cz as f32).unwrap();
        let (ox, oz) = side.step();
        assert_eq!(map.terrain(cx + ox * 3, cz + oz * 3), Terrain::Water);
        assert_eq!(map.terrain(cx, cz), Terrain::Land);
    }

    #[test]
    fn only_inside_your_borders() {
        let map = GameMap::generate(MapKind::Open, 1, 40);
        let land = borders(&map, 0.0, 0.0);
        let farm = def(BuildingType::Farm, 2, Placement::Anywhere);
        assert_eq!(check_tile(&map, &land, ME, &farm, 5, 5, &[]), Ok(()));
        // Straddling the border, and well outside it.
        assert_eq!(
            check_tile(&map, &land, ME, &farm, 22, 0, &[]),
            Err(SiteProblem::OutsideBorders)
        );
        assert_eq!(
            check_tile(&map, &land, ME, &farm, 30, 0, &[]),
            Err(SiteProblem::OutsideBorders)
        );
        // Someone else's land.
        assert_eq!(
            check_tile(&map, &land, PlayerId(2), &farm, 5, 5, &[]),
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
        assert_eq!(check_tile(&map, &land, ME, &camp, 0, 0, &forest), Ok(()));
        assert_eq!(
            check_tile(&map, &land, ME, &camp, 0, 0, &forest[..2]),
            Err(SiteProblem::NeedsResource(ResourceType::Wood))
        );
        assert_eq!(
            check_tile(&map, &land, ME, &camp, -10, 0, &forest),
            Err(SiteProblem::NeedsResource(ResourceType::Wood))
        );
    }

    #[test]
    fn trees_another_camp_works_dont_count() {
        let map = GameMap::generate(MapKind::Open, 1, 32);
        let land = borders(&map, 0.0, 0.0);
        let camp = def(
            BuildingType::LumberCamp,
            2,
            Placement::NearResource {
                resource: ResourceType::Wood,
                count: 1,
                radius: 6.0,
            },
        );
        let mut forest: Vec<Occupant> = (0..2)
            .map(|i| resource(4.0 + i as f32, 0.0, ResourceType::Wood))
            .collect();
        assert_eq!(check_tile(&map, &land, ME, &camp, 0, 0, &forest), Ok(()));
        for tree in &mut forest {
            tree.claimed = true;
        }
        assert_eq!(
            check_tile(&map, &land, ME, &camp, 0, 0, &forest),
            Err(SiteProblem::NeedsResource(ResourceType::Wood))
        );
    }

    #[test]
    fn buildings_claim_the_nearest_free_nodes() {
        let nodes = [
            (EntityId(5), 3.0, 0.0),
            (EntityId(2), 1.0, 0.0),
            (EntityId(9), 0.0, 1.0),
            (EntityId(4), 9.0, 0.0),
        ];
        let claimed = claim_nodes(0.0, 0.0, 6.0, 2, nodes);
        // Nearest first; on a tie, the lower id.
        assert_eq!(
            claimed.iter().map(|n| n.0).collect::<Vec<_>>(),
            vec![EntityId(2), EntityId(9)]
        );
        // Out of range never counts.
        assert_eq!(claim_nodes(0.0, 0.0, 6.0, 9, nodes).len(), 3);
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
        assert_eq!(check_tile(&map, &land, ME, &mine, 2, 0, &[deposit]), Ok(()));
        assert_eq!(
            check_tile(&map, &land, ME, &mine, 0, 0, &[deposit]),
            Err(SiteProblem::Occupied)
        );
        assert_eq!(
            check_tile(&map, &land, ME, &mine, 6, 0, &[deposit]),
            Err(SiteProblem::NeedsDeposit(ResourceType::Stone))
        );
        let existing = building(0.0, 2.0, BuildingType::Mine, ME);
        assert_eq!(
            check_tile(&map, &land, ME, &mine, 2, 0, &[deposit, existing]),
            Err(SiteProblem::DepositTaken)
        );
    }

    #[test]
    fn city_buildings_stay_inside_a_city() {
        let map = GameMap::generate(MapKind::Open, 1, 40);
        let land = borders(&map, 0.0, 0.0);
        let mut library = def(BuildingType::Library, 3, Placement::Anywhere);
        library.city_only = true;
        assert_eq!(check_tile(&map, &land, ME, &library, 5, 0, &[]), Ok(()));
        // Inside the national borders but past the city's.
        assert_eq!(
            check_tile(&map, &land, ME, &library, 0, 15, &[]),
            Err(SiteProblem::OutsideCity)
        );
        // Only the centre has to be in the city: 12.5 tiles out, the
        // library reaches 14 but still fits; at 13.5 it doesn't.
        assert_eq!(check_site(&map, &land, ME, &library, 25, 0, &[]), Ok(()));
        assert_eq!(
            check_site(&map, &land, ME, &library, 27, 0, &[]),
            Err(SiteProblem::OutsideCity)
        );
        // Mines and lumber camps aren't city buildings.
        let camp = def(BuildingType::LumberCamp, 2, Placement::Anywhere);
        assert_eq!(check_tile(&map, &land, ME, &camp, 0, 15, &[]), Ok(()));
    }

    #[test]
    fn buildings_fit_half_a_tile_apart() {
        let map = GameMap::generate(MapKind::Open, 1, 40);
        let land = borders(&map, 0.0, 0.0);
        let farm = def(BuildingType::Farm, 2, Placement::Anywhere);
        let other = building(0.0, 0.0, BuildingType::Farm, ME);
        // Edge to edge, two tiles apart: fine. Half a tile nearer: overlap.
        assert_eq!(check_site(&map, &land, ME, &farm, 4, 0, &[other]), Ok(()));
        assert_eq!(
            check_site(&map, &land, ME, &farm, 3, 0, &[other]),
            Err(SiteProblem::Occupied)
        );
        // Off the map in grid steps, not tiles.
        assert_eq!(
            check_site(&map, &land, ME, &farm, 2 * 40 + 1, 0, &[]),
            Err(SiteProblem::OffMap)
        );
    }

    #[test]
    fn a_city_holds_a_limited_number_of_farms() {
        let map = GameMap::generate(MapKind::Open, 1, 60);
        let land = Territory::compute(
            map.half(),
            &[Claim::new(1, ME, 0.0, 0.0), Claim::new(2, ME, 20.0, 0.0)],
        );
        let mut farm = def(BuildingType::Farm, 2, Placement::Anywhere);
        farm.city_only = true;
        farm.per_city = Some(2);
        let farms = [
            building(-4.0, 4.0, BuildingType::Farm, ME),
            building(-4.0, -4.0, BuildingType::Farm, ME),
        ];
        assert_eq!(
            check_tile(&map, &land, ME, &farm, 4, 4, &farms[..1]),
            Ok(())
        );
        assert_eq!(
            check_tile(&map, &land, ME, &farm, 4, 4, &farms),
            Err(SiteProblem::CityLimit {
                building: BuildingType::Farm,
                limit: 2
            })
        );
        // The other city has room, and other players' farms don't count.
        assert_eq!(check_tile(&map, &land, ME, &farm, 24, 4, &farms), Ok(()));
        let theirs = [
            building(-4.0, 4.0, BuildingType::Farm, PlayerId(2)),
            building(-4.0, -4.0, BuildingType::Farm, PlayerId(2)),
        ];
        assert_eq!(check_tile(&map, &land, ME, &farm, 4, 4, &theirs), Ok(()));
        assert_eq!(
            SiteProblem::CityLimit {
                building: BuildingType::Farm,
                limit: 6
            }
            .describe(),
            "This city already has 6 farms"
        );
        assert_eq!(
            SiteProblem::CityLimit {
                building: BuildingType::Library,
                limit: 2
            }
            .describe(),
            "This city already has 2 libraries"
        );
    }
}
