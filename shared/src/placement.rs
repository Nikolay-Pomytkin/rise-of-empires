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
    pub const ALL: [BuildingType; 40] = [
        BuildingType::TownCenter,
        BuildingType::Farm,
        BuildingType::LumberCamp,
        BuildingType::Mine,
        BuildingType::OilWell,
        BuildingType::Granary,
        BuildingType::LumberMill,
        BuildingType::Smelter,
        BuildingType::Market,
        BuildingType::Temple,
        BuildingType::Refinery,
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
        BuildingType::TajMahal,
        BuildingType::GrandBazaar,
        BuildingType::RoyalObservatory,
        BuildingType::Versailles,
        BuildingType::EiffelTower,
        BuildingType::StatueOfLiberty,
        BuildingType::HooverDam,
        BuildingType::Kremlin,
        BuildingType::HadronCollider,
        BuildingType::Cosmodrome,
        BuildingType::Wall,
        BuildingType::Gate,
        BuildingType::Airfield,
        BuildingType::AntiAirGun,
        BuildingType::MissileSilo,
    ];

    /// The wonders (`category: Wonder` in buildings.roe, which the sim checks
    /// against this list when it loads the data).
    pub const WONDERS: [BuildingType; 17] = [
        BuildingType::HangingGardens,
        BuildingType::GreatLibrary,
        BuildingType::Colossus,
        BuildingType::GreatPyramid,
        BuildingType::TerracottaArmy,
        BuildingType::GreatWall,
        BuildingType::HagiaSophia,
        BuildingType::TajMahal,
        BuildingType::GrandBazaar,
        BuildingType::RoyalObservatory,
        BuildingType::Versailles,
        BuildingType::EiffelTower,
        BuildingType::StatueOfLiberty,
        BuildingType::HooverDam,
        BuildingType::Kremlin,
        BuildingType::HadronCollider,
        BuildingType::Cosmodrome,
    ];

    /// Whether it is a wonder: one of each in the world, one to a city.
    pub fn is_wonder(self) -> bool {
        Self::WONDERS.contains(&self)
    }

    /// Lower-case plural for messages ("farms", "libraries").
    pub fn plural(self) -> &'static str {
        match self {
            BuildingType::TownCenter => "cities",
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
            BuildingType::Temple => "temples",
            BuildingType::Refinery => "refineries",
            // One of each in the world; never counted in the plural.
            BuildingType::HangingGardens => "the Hanging Gardens",
            BuildingType::GreatLibrary => "the Great Library",
            BuildingType::Colossus => "the Colossus",
            BuildingType::GreatPyramid => "the Great Pyramid",
            BuildingType::TerracottaArmy => "the Terracotta Army",
            BuildingType::GreatWall => "the Great Wall",
            BuildingType::HagiaSophia => "the Hagia Sophia",
            BuildingType::TajMahal => "the Taj Mahal",
            BuildingType::GrandBazaar => "the Grand Bazaar",
            BuildingType::RoyalObservatory => "the Royal Observatory",
            BuildingType::Versailles => "Versailles",
            BuildingType::EiffelTower => "the Eiffel Tower",
            BuildingType::StatueOfLiberty => "the Statue of Liberty",
            BuildingType::HooverDam => "the Hoover Dam",
            BuildingType::Kremlin => "the Kremlin",
            BuildingType::HadronCollider => "the Large Hadron Collider",
            BuildingType::Cosmodrome => "the Cosmodrome",
            BuildingType::Wall => "walls",
            BuildingType::Gate => "gates",
            BuildingType::Airfield => "airfields",
            BuildingType::AntiAirGun => "anti-air guns",
            BuildingType::MissileSilo => "missile silos",
        }
    }

    /// Lower-case name for messages ("farm", "lumber mill").
    pub fn noun(self) -> &'static str {
        match self {
            BuildingType::TownCenter => "city",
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
            BuildingType::Temple => "temple",
            BuildingType::Refinery => "refinery",
            BuildingType::HangingGardens => "the Hanging Gardens",
            BuildingType::GreatLibrary => "the Great Library",
            BuildingType::Colossus => "the Colossus",
            BuildingType::GreatPyramid => "the Great Pyramid",
            BuildingType::TerracottaArmy => "the Terracotta Army",
            BuildingType::GreatWall => "the Great Wall",
            BuildingType::HagiaSophia => "the Hagia Sophia",
            BuildingType::TajMahal => "the Taj Mahal",
            BuildingType::GrandBazaar => "the Grand Bazaar",
            BuildingType::RoyalObservatory => "the Royal Observatory",
            BuildingType::Versailles => "Versailles",
            BuildingType::EiffelTower => "the Eiffel Tower",
            BuildingType::StatueOfLiberty => "the Statue of Liberty",
            BuildingType::HooverDam => "the Hoover Dam",
            BuildingType::Kremlin => "the Kremlin",
            BuildingType::HadronCollider => "the Large Hadron Collider",
            BuildingType::Cosmodrome => "the Cosmodrome",
            BuildingType::Wall => "wall",
            BuildingType::Gate => "gate",
            BuildingType::Airfield => "airfield",
            BuildingType::AntiAirGun => "anti-air gun",
            BuildingType::MissileSilo => "missile silo",
        }
    }

    /// Whether it is a piece of wall: a wall or a gate, laid a tile at a
    /// time along a border (`GameCommand::BuildWall`) rather than one by
    /// one.
    pub fn is_wall(self) -> bool {
        matches!(self, BuildingType::Wall | BuildingType::Gate)
    }
}

/// What already stands on a spot of the map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OccupantKind {
    Building(BuildingType),
    Resource(ResourceType),
    /// A rare resource site: nothing is built on it, but it stops no one.
    Rare,
    /// Walkable like a rare site, but no merchants camp around it.
    Ruin,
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

/// How far a walker's centre keeps from anything solid (a building's walls,
/// a tree, a peak), in tiles. The sim's pathfinding blocks the cells within
/// it, and [`claim_nodes`] looks for standing room by the same rule.
pub const UNIT_RADIUS: f32 = 0.25;

/// How much further out than the cells a node blocks its worker may stand,
/// in tiles: one cell.
const STAND_REACH: f32 = 1.0 / GRID_STEPS as f32;

/// How far beyond its claim radius a building looks for the way to a node,
/// in tiles: room to walk round a mountain to its far side.
const WAY_ROUND: f32 = 5.0;

/// A node a building claimed (see [`claim_nodes`]), and where its worker
/// stands to work it.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct NodeClaim {
    pub node: EntityId,
    pub x: f32,
    pub z: f32,
    /// Right beside the node, on dry land a worker can walk to from the
    /// building.
    pub stand: (f32, f32),
    /// Where a second worker stands, beside the first, at a workplace with
    /// two workers to a node (`WorkDef::workers_per_node`), if there is
    /// room for one.
    pub second: Option<(f32, f32)>,
}

impl NodeClaim {
    /// Where each worker of a workplace with these claims stands, slot by
    /// slot, and the node they work: the first worker at every node, then
    /// the second ones, so a workplace short of hands spreads them over its
    /// nodes.
    pub fn spots(claims: &[NodeClaim]) -> impl Iterator<Item = ((f32, f32), (f32, f32))> + '_ {
        let firsts = claims.iter().map(|c| (c.stand, (c.x, c.z)));
        let seconds = claims
            .iter()
            .filter_map(|c| c.second.map(|second| (second, (c.x, c.z))));
        firsts.chain(seconds)
    }
}

/// The nodes a building centred on `site` claims: up to `max` of the
/// `free` ones (id, x, z) within `radius`, nearest first (ties by id), each
/// with a spot of its own right beside it that a worker can walk to from the
/// building. A node without one isn't claimed: a peak in the middle of a
/// range, or one shut off by other peaks or by water. With two
/// `workers_per_node`, each claimed node then gets a second spot beside it,
/// where there is one left: chosen after every node is claimed, so which
/// nodes are claimed never depends on it.
///
/// Walking is judged as the sim's pathfinding judges it, on its grid of half
/// tiles: a cell is blocked off dry land, or within [`UNIT_RADIUS`] of the
/// square of anything in `solids` (x, z, half its side), which holds every
/// tree and peak near the site, claimed or not, the `free` ones (`half`
/// across) too. Buildings are left out: they come and go, and pathfinding
/// walks round them.
pub fn claim_nodes(
    map: &GameMap,
    site: (f32, f32),
    radius: f32,
    max: u32,
    free: impl IntoIterator<Item = (EntityId, f32, f32)>,
    half: f32,
    solids: &[(f32, f32, f32)],
    workers_per_node: u32,
) -> Vec<NodeClaim> {
    let mut near: Vec<(f32, EntityId, f32, f32)> = free
        .into_iter()
        .map(|(id, nx, nz)| (distance(site.0, site.1, nx, nz), id, nx, nz))
        .filter(|(d, ..)| *d <= radius)
        .collect();
    if near.is_empty() || max == 0 {
        return Vec::new();
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let ground = Ground::around(map, site, radius + WAY_ROUND, solids);
    let room = half + UNIT_RADIUS + STAND_REACH;
    let mut taken: Vec<(i32, i32)> = Vec::new();
    let mut claims = Vec::new();
    // The free cell beside a node nearest the building (ties in row
    // order), so its worker works the side facing home when they can.
    let stand_by = |x: f32, z: f32, taken: &[(i32, i32)]| {
        ground
            .cells_near(x, z, room)
            .filter(|cell| ground.reached(*cell) && !taken.contains(cell))
            .map(|cell| {
                let (px, pz) = grid_position(cell.0, cell.1);
                let (dx, dz) = (px - site.0, pz - site.1);
                (dx * dx + dz * dz, (cell.1, cell.0), cell)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(.., cell)| cell)
    };
    for (_, node, x, z) in near {
        if claims.len() as u32 >= max {
            break;
        }
        if let Some(cell) = stand_by(x, z, &taken) {
            taken.push(cell);
            claims.push(NodeClaim {
                node,
                x,
                z,
                stand: grid_position(cell.0, cell.1),
                second: None,
            });
        }
    }
    if workers_per_node >= 2 {
        for claim in &mut claims {
            if let Some(cell) = stand_by(claim.x, claim.z, &taken) {
                taken.push(cell);
                claim.second = Some(grid_position(cell.0, cell.1));
            }
        }
    }
    claims
}

/// The trees and peaks among `occupants`, as [`claim_nodes`] takes them: (x,
/// z, half the side of the square it blocks).
pub fn solid_nodes(occupants: &[Occupant]) -> Vec<(f32, f32, f32)> {
    occupants
        .iter()
        .filter_map(|o| match o.kind {
            OccupantKind::Resource(r) if r.solid_half() > 0.0 => Some((o.x, o.z, r.solid_half())),
            _ => None,
        })
        .collect()
}

/// The cells (of the placement grid, half a tile across) around a building
/// that a worker can walk to from it, for [`claim_nodes`].
struct Ground {
    /// The cell at the window's low corner.
    low: (i32, i32),
    /// Cells along each side of the window.
    side: i32,
    reached: Vec<bool>,
}

impl Ground {
    /// Fill outward from the cell `site` is in, through every cell within
    /// `reach` tiles of it that is not blocked (see [`claim_nodes`]).
    fn around(map: &GameMap, site: (f32, f32), reach: f32, solids: &[(f32, f32, f32)]) -> Self {
        let steps = GRID_STEPS as f32;
        let centre = (
            (site.0 * steps).round() as i32,
            (site.1 * steps).round() as i32,
        );
        let w = (reach * steps).ceil() as i32;
        let side = 2 * w + 1;
        let low = (centre.0 - w, centre.1 - w);
        let index = |cell: (i32, i32)| ((cell.1 - low.1) * side + (cell.0 - low.0)) as usize;
        let mut blocked = vec![false; (side * side) as usize];
        for j in 0..side {
            for i in 0..side {
                let (x, z) = grid_position(low.0 + i, low.1 + j);
                blocked[(j * side + i) as usize] = !map.is_land(x, z);
            }
        }
        for &(sx, sz, half) in solids {
            let r = half + UNIT_RADIUS;
            let lo_x = (((sx - r) * steps).floor() as i32).max(low.0);
            let hi_x = (((sx + r) * steps).ceil() as i32).min(low.0 + side - 1);
            let lo_z = (((sz - r) * steps).floor() as i32).max(low.1);
            let hi_z = (((sz + r) * steps).ceil() as i32).min(low.1 + side - 1);
            for cz in lo_z..=hi_z {
                for cx in lo_x..=hi_x {
                    let (px, pz) = grid_position(cx, cz);
                    if (px - sx).abs() < r && (pz - sz).abs() < r {
                        blocked[index((cx, cz))] = true;
                    }
                }
            }
        }
        // The building's own cell: its workers set out from it.
        blocked[index(centre)] = false;
        let mut reached = vec![false; blocked.len()];
        reached[index(centre)] = true;
        let mut queue = std::collections::VecDeque::from([centre]);
        while let Some(cell) = queue.pop_front() {
            // Straight steps only: pathfinding steps diagonally only where
            // both straight ways round are free, so this reaches the same.
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let next = (cell.0 + dx, cell.1 + dz);
                let inside =
                    (0..side).contains(&(next.0 - low.0)) && (0..side).contains(&(next.1 - low.1));
                if inside && !blocked[index(next)] && !reached[index(next)] {
                    reached[index(next)] = true;
                    queue.push_back(next);
                }
            }
        }
        Self { low, side, reached }
    }

    fn reached(&self, cell: (i32, i32)) -> bool {
        let (i, j) = (cell.0 - self.low.0, cell.1 - self.low.1);
        (0..self.side).contains(&i)
            && (0..self.side).contains(&j)
            && self.reached[(j * self.side + i) as usize]
    }

    /// The cells whose centres are within `room` of (x, z) on both axes.
    fn cells_near(&self, x: f32, z: f32, room: f32) -> impl Iterator<Item = (i32, i32)> {
        let steps = GRID_STEPS as f32;
        let (lo_x, hi_x) = (
            ((x - room) * steps).floor() as i32,
            ((x + room) * steps).ceil() as i32,
        );
        let (lo_z, hi_z) = (
            ((z - room) * steps).floor() as i32,
            ((z + room) * steps).ceil() as i32,
        );
        (lo_z..=hi_z)
            .flat_map(move |cz| (lo_x..=hi_x).map(move |cx| (cx, cz)))
            .filter(move |&(cx, cz)| {
                let (px, pz) = grid_position(cx, cz);
                (px - x).abs() <= room && (pz - z).abs() <= room
            })
    }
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
    /// Needs to stand on a deposit of this resource (an oil well on a seep).
    NeedsDeposit(ResourceType),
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
    /// The city already has a wonder, finished or going up: one to a city.
    CityHasWonder,
}

impl SiteProblem {
    pub fn describe(self) -> String {
        let text = match self {
            SiteProblem::OffMap => "Too close to the edge of the map",
            SiteProblem::Water => "Can't build on water",
            SiteProblem::Occupied => "Something is in the way",
            SiteProblem::NeedsResource(ResourceType::Wood) => "Build it next to a forest",
            SiteProblem::NeedsResource(_) => "Build it next to its resource",
            SiteProblem::NeedsDeposit(ResourceType::Oil) => "Build it on an oil seep",
            SiteProblem::NeedsDeposit(_) => "Build it on a deposit",
            SiteProblem::OutsideBorders => "Build inside your borders",
            SiteProblem::OutsideCity => "Build inside a city's borders",
            SiteProblem::NeedsCoast => "Build it on the shore, with water along one side",
            SiteProblem::WonderBuilt => "It has already been built: there is only one",
            SiteProblem::AlreadyBuilding => "You are already building it",
            SiteProblem::CityHasWonder => "This city already has a wonder: one to a city",
            SiteProblem::CityLimit { building, limit: 1 } => {
                let noun = building.noun();
                let article = crate::requirements::article(noun).to_lowercase();
                return format!("This city already has {article} {noun}");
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

/// Whether `occupant` is a node of `resource` centred at (x, z), in tiles:
/// the deposit a building placed [`Placement::OnDeposit`] there covers.
fn on_deposit(occupant: &Occupant, resource: ResourceType, x: f32, z: f32) -> bool {
    occupant.kind == OccupantKind::Resource(resource)
        && (occupant.x - x).abs() < 0.01
        && (occupant.z - z).abs() < 0.01
}

/// Strict overlap in tile coordinates. Half-tile offsets count; touching edges do not.
pub fn squares_overlap(ax: f32, az: f32, a_side: u32, bx: f32, bz: f32, b_side: u32) -> bool {
    let reach = (a_side as f32 + b_side as f32) / 2.0;
    (ax - bx).abs() < reach && (az - bz).abs() < reach
}

impl Occupant {
    /// Like a dockyard already in the path of a new wall, the foundation
    /// closes this stretch itself. Only the builder's own pieces can go.
    pub fn replaced_by_dockyard(&self, player: PlayerId, at: (f32, f32), size: u32) -> bool {
        self.owner == Some(player)
            && matches!(self.kind, OccupantKind::Building(kind) if kind.is_wall())
            && squares_overlap(at.0, at.1, size, self.x, self.z, self.size)
    }
}

/// Check whether `player` may place the building `def` centred on placement
/// grid step (x, z) (see [`GRID_STEPS`]): on dry land, inside their borders
/// (with its centre in a city, for city buildings), clear of other occupants
/// except those the building can cover,
/// under the city's limit for the building (and, for a wonder, in a city
/// without one), and meeting the building's own placement rule.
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
        if tx.unsigned_abs() > half.unsigned_abs() || tz.unsigned_abs() > half.unsigned_abs() {
            return Err(SiteProblem::OffMap);
        }
        on_water |= map.terrain(tx, tz) == Terrain::Water;
    }
    if on_water {
        return Err(SiteProblem::Water);
    }
    // A wall may go a little past the border, to go round what stands on
    // it (`walls::wall_plan`).
    let inside = if def.building_type.is_wall() {
        footprint_tiles(def.footprint, cx, cz)
            .all(|(x, z)| crate::walls::may_stand(territory, player, x, z))
    } else {
        territory.covers(player, footprint_tiles(def.footprint, cx, cz))
    };
    if !inside {
        return Err(SiteProblem::OutsideBorders);
    }

    // The deposit a building that stands on one covers (see `on_deposit`),
    // the trees and peaks a wall goes beside, or on where they would leave
    // a way through (`walls::wall_plan` keeps it off them otherwise), and
    // the owner's wall and gates a dockyard builds over.
    let covered = |occupant: &Occupant| match def.placement {
        _ if def.building_type.is_wall() => matches!(
            occupant.kind,
            OccupantKind::Resource(ResourceType::Wood | ResourceType::Stone)
        ),
        Placement::Coast if def.building_type == BuildingType::Dockyard => {
            occupant.replaced_by_dockyard(player, (cx, cz), def.footprint)
        }
        Placement::OnDeposit { resource } => on_deposit(occupant, resource, cx, cz),
        _ => false,
    };
    for occupant in occupants.iter().filter(|o| !covered(o)) {
        if squares_overlap(cx, cz, def.footprint, occupant.x, occupant.z, occupant.size) {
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
    // One wonder to a city, finished or a foundation.
    if def.building_type.is_wonder() {
        let Some(city) = territory.city_at(player, cx, cz) else {
            return Err(SiteProblem::OutsideCity);
        };
        let has_one = occupants.iter().any(|o| {
            matches!(o.kind, OccupantKind::Building(other) if other.is_wonder())
                && territory.city_at(player, o.x, o.z).map(|c| c.id) == Some(city.id)
        });
        if has_one {
            return Err(SiteProblem::CityHasWonder);
        }
    }

    match def.placement {
        Placement::Anywhere => Ok(()),
        Placement::NearResource {
            resource,
            count,
            radius,
        } => {
            let free = occupants
                .iter()
                .enumerate()
                .filter(|(_, o)| {
                    o.kind == OccupantKind::Resource(resource)
                        && !o.claimed
                        && distance(o.x, o.z, cx, cz) <= radius
                })
                .map(|(i, o)| (EntityId(i as u64), o.x, o.z));
            // Only nodes a worker can stand beside count (see claim_nodes);
            // looking for room only once there are enough to look at.
            let enough = free.clone().count() as u32 >= count
                && claim_nodes(
                    map,
                    (cx, cz),
                    radius,
                    count,
                    free,
                    resource.solid_half(),
                    &solid_nodes(occupants),
                    1,
                )
                .len() as u32
                    >= count;
            if enough {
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
        // A deposit with a building on it already is caught above: the
        // two would overlap.
        Placement::OnDeposit { resource } => {
            if occupants.iter().any(|o| on_deposit(o, resource, cx, cz)) {
                Ok(())
            } else {
                Err(SiteProblem::NeedsDeposit(resource))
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
                workers_per_node: 1,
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
            exchange: false,
            arms_city: None,
            requires: Vec::new(),
            gate_upgrades: Vec::new(),
            squadrons: 0,
            anti_air: Vec::new(),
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

    /// Every node as a solid, for claim_nodes: (x, z, half its side).
    fn solids(nodes: &[(EntityId, f32, f32)], half: f32) -> Vec<(f32, f32, f32)> {
        nodes.iter().map(|&(_, x, z)| (x, z, half)).collect()
    }

    #[test]
    fn buildings_claim_the_nearest_free_nodes() {
        let map = GameMap::generate(MapKind::Open, 1, 32);
        let nodes = [
            (EntityId(5), 3.0, 0.0),
            (EntityId(2), 1.0, 0.0),
            (EntityId(9), 0.0, 1.0),
            (EntityId(4), 9.0, 0.0),
        ];
        let wood = ResourceType::Wood.solid_half();
        let claim = |max| {
            claim_nodes(
                &map,
                (0.0, 0.0),
                6.0,
                max,
                nodes,
                wood,
                &solids(&nodes, wood),
                1,
            )
        };
        // Nearest first; on a tie, the lower id.
        assert_eq!(
            claim(2).iter().map(|n| n.node).collect::<Vec<_>>(),
            vec![EntityId(2), EntityId(9)]
        );
        // Out of range never counts.
        assert_eq!(claim(9).len(), 3);
    }

    /// Peaks of a mountain range `PEAK` apart in a grid of `columns` by
    /// `rows`, its low corner at (x, z), leaving out the `gaps` (column,
    /// row); ids count up in row order.
    fn range(
        x: f32,
        z: f32,
        columns: i32,
        rows: i32,
        gaps: &[(i32, i32)],
    ) -> Vec<(EntityId, f32, f32)> {
        const PEAK: f32 = 2.85;
        (0..rows)
            .flat_map(|j| (0..columns).map(move |i| (i, j)))
            .filter(|cell| !gaps.contains(cell))
            .map(|(i, j)| {
                (
                    EntityId((j * columns + i) as u64),
                    x + i as f32 * PEAK,
                    z + j as f32 * PEAK,
                )
            })
            .collect()
    }

    /// Whether a walker can stand at (x, z): no solid within reach of it.
    fn standing_room(solids: &[(f32, f32, f32)], (x, z): (f32, f32)) -> bool {
        solids.iter().all(|&(sx, sz, half)| {
            let reach = half + UNIT_RADIUS;
            (x - sx).abs() >= reach || (z - sz).abs() >= reach
        })
    }

    #[test]
    fn a_peak_in_the_middle_of_a_range_is_not_claimed() {
        let map = GameMap::generate(MapKind::Open, 1, 32);
        // Three by three, above a mine at the origin.
        let peaks = range(-2.85, 4.0, 3, 3, &[]);
        let stone = ResourceType::Stone.solid_half();
        let solids = solids(&peaks, stone);
        let claims = claim_nodes(
            &map,
            (0.0, 0.0),
            12.0,
            9,
            peaks.iter().copied(),
            stone,
            &solids,
            1,
        );
        // Every peak but the middle one: nobody can get at it.
        let middle = EntityId(4);
        assert_eq!(claims.len(), 8);
        assert!(claims.iter().all(|c| c.node != middle));
        for claim in &claims {
            // Right beside its own peak, with room to stand, and alone.
            let reach = stone + UNIT_RADIUS + STAND_REACH;
            assert!(
                (claim.stand.0 - claim.x).abs() <= reach
                    && (claim.stand.1 - claim.z).abs() <= reach
            );
            assert!(standing_room(&solids, claim.stand), "{claim:?}");
            assert_eq!(claims.iter().filter(|c| c.stand == claim.stand).count(), 1);
        }
        // The nearest peak's quarryman works the side facing the mine.
        assert!(claims[0].stand.1 < claims[0].z);
    }

    #[test]
    fn two_to_a_peak_claim_the_same_peaks_each_with_a_second_spot() {
        let map = GameMap::generate(MapKind::Open, 1, 32);
        let peaks = range(-2.85, 4.0, 3, 3, &[]);
        let stone = ResourceType::Stone.solid_half();
        let solids = solids(&peaks, stone);
        let claim = |workers| {
            claim_nodes(
                &map,
                (0.0, 0.0),
                12.0,
                9,
                peaks.iter().copied(),
                stone,
                &solids,
                workers,
            )
        };
        let (one, two) = (claim(1), claim(2));
        // The same peaks, and the same first spots.
        assert_eq!(
            one.iter().map(|c| (c.node, c.stand)).collect::<Vec<_>>(),
            two.iter().map(|c| (c.node, c.stand)).collect::<Vec<_>>()
        );
        assert!(one.iter().all(|c| c.second.is_none()));
        // Most peaks of a small range have room for a second worker, right
        // beside it, and no two workers share a spot.
        let spots: Vec<(f32, f32)> = NodeClaim::spots(&two).map(|(at, _)| at).collect();
        assert!(spots.len() >= 2 * two.len() - 2, "{} spots", spots.len());
        let reach = stone + UNIT_RADIUS + STAND_REACH;
        for claim in &two {
            if let Some(second) = claim.second {
                assert!((second.0 - claim.x).abs() <= reach && (second.1 - claim.z).abs() <= reach);
                assert!(standing_room(&solids, second), "{claim:?}");
            }
        }
        for (i, a) in spots.iter().enumerate() {
            assert!(spots[i + 1..].iter().all(|b| a != b));
        }
        // Slots go to every peak's first spot before any second one.
        let nodes: Vec<(f32, f32)> = NodeClaim::spots(&two).map(|(_, node)| node).collect();
        let first: Vec<(f32, f32)> = two.iter().map(|c| (c.x, c.z)).collect();
        assert_eq!(nodes[..two.len()], first[..]);
    }

    #[test]
    fn a_peak_whose_only_open_side_is_shut_in_is_not_claimed() {
        let map = GameMap::generate(MapKind::Open, 1, 32);
        // Four by three with a hole in it: the peak right of the hole has
        // peaks on its other three sides, and the hole is closed all round.
        let peaks = range(-4.0, 4.0, 4, 3, &[(1, 1)]);
        let stone = ResourceType::Stone.solid_half();
        let claims = claim_nodes(
            &map,
            (0.0, 0.0),
            14.0,
            20,
            peaks.iter().copied(),
            stone,
            &solids(&peaks, stone),
            1,
        );
        let beside_the_hole = EntityId(4 + 2);
        assert_eq!(claims.len(), peaks.len() - 1);
        assert!(claims.iter().all(|c| c.node != beside_the_hole));
    }

    #[test]
    fn a_mine_needs_a_peak_it_can_work() {
        let map = GameMap::generate(MapKind::Open, 1, 32);
        let land = borders(&map, 0.0, 0.0);
        let mine = def(
            BuildingType::Mine,
            2,
            Placement::NearResource {
                resource: ResourceType::Stone,
                count: 1,
                radius: 7.0,
            },
        );
        // Another mine works the outside of the range, so only its middle
        // peak is free, and nobody can reach that.
        let mut occupants: Vec<Occupant> = range(-2.85, 4.0, 3, 3, &[])
            .into_iter()
            .map(|(_, x, z)| resource(x, z, ResourceType::Stone))
            .collect();
        assert_eq!(check_tile(&map, &land, ME, &mine, 0, 0, &occupants), Ok(()));
        for (i, peak) in occupants.iter_mut().enumerate() {
            peak.claimed = i != 4;
        }
        assert_eq!(
            check_tile(&map, &land, ME, &mine, 0, 0, &occupants),
            Err(SiteProblem::NeedsResource(ResourceType::Stone))
        );
    }

    #[test]
    fn an_oil_well_stands_right_on_its_seep_and_one_to_a_seep() {
        let map = GameMap::generate(MapKind::Open, 1, 32);
        let land = borders(&map, 0.0, 0.0);
        let well = def(
            BuildingType::OilWell,
            3,
            Placement::OnDeposit {
                resource: ResourceType::Oil,
            },
        );
        let seep = Occupant {
            size: ResourceType::Oil.footprint(),
            ..resource(0.0, 0.0, ResourceType::Oil)
        };
        // On top of it, and nowhere beside it.
        assert_eq!(check_tile(&map, &land, ME, &well, 0, 0, &[seep]), Ok(()));
        for (x, z) in [(1, 0), (0, -1), (3, 0), (6, 6)] {
            assert_ne!(check_tile(&map, &land, ME, &well, x, z, &[seep]), Ok(()));
        }
        assert_eq!(
            check_tile(&map, &land, ME, &well, 6, 6, &[seep]),
            Err(SiteProblem::NeedsDeposit(ResourceType::Oil))
        );
        // Only that seep is covered: a tree beside it is still in the way.
        let tree = resource(1.0, 1.0, ResourceType::Wood);
        assert_eq!(
            check_tile(&map, &land, ME, &well, 0, 0, &[seep, tree]),
            Err(SiteProblem::Occupied)
        );
        // One to a seep.
        let existing = building(0.0, 0.0, BuildingType::OilWell, ME);
        assert_eq!(
            check_tile(&map, &land, ME, &well, 0, 0, &[seep, existing]),
            Err(SiteProblem::Occupied)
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
    fn a_city_holds_one_wonder_of_any_kind() {
        let map = GameMap::generate(MapKind::Open, 1, 60);
        let land = Territory::compute(
            map.half(),
            &[Claim::new(1, ME, 0.0, 0.0), Claim::new(2, ME, 24.0, 0.0)],
        );
        let mut pyramid = def(BuildingType::GreatPyramid, 6, Placement::Anywhere);
        pyramid.city_only = true;
        // A foundation of another wonder in the first city (finished or not,
        // it is in the occupants all the same).
        let gardens = [building(-5.0, 5.0, BuildingType::HangingGardens, ME)];
        assert_eq!(check_tile(&map, &land, ME, &pyramid, 5, 5, &[]), Ok(()));
        assert_eq!(
            check_tile(&map, &land, ME, &pyramid, 5, 5, &gardens),
            Err(SiteProblem::CityHasWonder)
        );
        // The other city has room for it.
        assert_eq!(
            check_tile(&map, &land, ME, &pyramid, 29, 5, &gardens),
            Ok(())
        );
        // Other buildings don't count.
        let library = [building(-5.0, 5.0, BuildingType::Library, ME)];
        assert_eq!(
            check_tile(&map, &land, ME, &pyramid, 5, 5, &library),
            Ok(())
        );
        assert!(BuildingType::GreatPyramid.is_wonder());
        assert!(!BuildingType::Castle.is_wonder());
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

    #[test]
    fn dockyards_replace_only_overlapping_friendly_pieces() {
        let piece = Occupant {
            size: 1,
            ..building(2.0, 1.0, BuildingType::Wall, ME)
        };
        assert!(!piece.replaced_by_dockyard(ME, (0.0, 0.0), 3));
        assert!(piece.replaced_by_dockyard(ME, (0.5, 0.0), 3));
        assert!(!piece.replaced_by_dockyard(PlayerId(2), (0.5, 0.0), 3));
        assert!(!resource(1.0, 0.0, ResourceType::Wood).replaced_by_dockyard(ME, (0.0, 0.0), 3));
    }
}
