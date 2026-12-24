//! Roads: paths of packed earth that towns lay down by themselves.
//!
//! - Every finished building gets a ring of road on the free land tiles
//!   touching its footprint (the eight around each edge tile). Buildings
//!   that stand side by side leave no free tiles between them, so one ring
//!   runs round the whole block.
//! - Every other finished building inside its owner's borders is joined to
//!   the owner's nearest finished town center (the older one on a tie), in
//!   id order. The road takes the cheapest way over free land, four ways
//!   from tile to tile: a new tile costs [`NEW_ROAD_COST`], a tile that is
//!   already road only [`ROAD_REUSE_COST`], so the paths merge into a
//!   network, and every turn adds [`TURN_COST`], so they run straight. The
//!   search stays within [`SEARCH_MARGIN`] tiles of the two buildings; a
//!   building it can't reach that way is left unjoined.
//! - Every trade road is laid last: the road between two trade posts
//!   (markets and town centers) in different cities that a caravan has
//!   walked between ([`RoadInputs::with_trade_roads`]), while both stand
//!   finished. It is searched the same way, as far as
//!   [`TRADE_SEARCH_MARGIN`] beyond the two, without the cost of turns but
//!   with [`DEVIATION_COST`] for every tile a new tile lies off the straight
//!   line between the two, so it runs close to that line in short steps
//!   rather than as one long bend, and units walking from one end to the
//!   other keep to it.
//!
//! Besides its tiles, the network knows which neighbouring road tiles are
//! joined: two tiles side by side in one building's ring, or a step a joining
//! road takes. Two rings that only happen to lie side by side are not, so the
//! client draws them as two roads (`RoadNetwork::joined`). Only the tiles are
//! sim state: units walk on any road tile, joined or not.
//!
//! A road never goes on water, on a tile any building covers (finished or
//! not) but a gate, or on a tile holding a tree or a mountain peak. Walls
//! and gates get no ring and are joined to nothing: a road crosses a wall
//! only through a gate. Roads never block
//! anything either: a building laid over one just moves the road the next
//! time roads are worked out.
//!
//! Units walk faster on roads and plan their paths along them, so roads are
//! sim state. The sim and the client both work them out here, from the map,
//! the borders, the buildings and the resource nodes, with integer costs and
//! ordered tie-breaks only.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::Arc;

use crate::hash::StateHasher;
use crate::ids::PlayerId;
use crate::map::{GameMap, Terrain};
use crate::placement::footprint_tiles;
use crate::resources::ResourceType;
use crate::territory::{Claim, Territory};

/// Cost of laying road on a new tile.
pub const NEW_ROAD_COST: u32 = 10;
/// Cost of following a tile that is already road.
pub const ROAD_REUSE_COST: u32 = 3;
/// Extra cost of a turn, so roads run straight.
pub const TURN_COST: u32 = 4;
/// How far beyond the two buildings a joining road may stray, in tiles.
pub const SEARCH_MARGIN: i32 = 6;
/// How far beyond its two trade posts a trade road may stray, in tiles: far
/// enough to go round a lake or a forest between two cities.
pub const TRADE_SEARCH_MARGIN: i32 = 12;
/// Extra cost of laying a new tile of trade road, for each whole tile it
/// lies off the straight line between the two trade posts' centres.
pub const DEVIATION_COST: u32 = 2;

/// The four ways a road runs from a tile: +x, -x, +z, -z.
const DIRECTIONS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
/// The heading of a search state that has not moved yet.
const START: usize = DIRECTIONS.len();
/// Headings per tile in the search: the four, and none.
const HEADINGS: usize = DIRECTIONS.len() + 1;

/// A building, as roads see it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoadSite {
    /// Entity id: buildings are joined in id order, and the older town
    /// center wins a tie.
    pub id: u64,
    pub owner: Option<PlayerId>,
    pub town_center: bool,
    /// Centre, in tiles.
    pub x: f32,
    pub z: f32,
    /// Side of its square footprint, in tiles.
    pub footprint: u32,
    /// Built, rather than a construction site.
    pub finished: bool,
    /// Whether it is a piece of wall.
    pub barrier: Barrier,
}

/// Whether a building is a piece of wall, as roads see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Barrier {
    /// Any other building.
    #[default]
    None,
    /// Wall: no road on it, and none round it.
    Wall,
    /// A gate: a road may run through it.
    Gate,
}

impl Barrier {
    pub fn of(kind: crate::BuildingType) -> Self {
        match kind {
            crate::BuildingType::Wall => Barrier::Wall,
            crate::BuildingType::Gate => Barrier::Gate,
            _ => Barrier::None,
        }
    }
}

/// The tiles trees and mountain peaks stand on, sorted. There are thousands
/// and they never change in a match, so whoever lays roads again and again
/// sorts them once ([`RoadInputs::among`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RoadNodes(Arc<Vec<(i32, i32)>>);

impl RoadNodes {
    /// The tiles of these resource nodes (type and centre), in any order.
    /// Only solid ones count: fish sites are out on the water.
    pub fn new(nodes: impl IntoIterator<Item = (ResourceType, f32, f32)>) -> Self {
        let mut tiles: Vec<(i32, i32)> = nodes
            .into_iter()
            .filter(|&(resource, x, z)| {
                resource.solid_half() > 0.0 && x.is_finite() && z.is_finite()
            })
            .flat_map(|(resource, x, z)| footprint_tiles(resource.footprint(), x, z))
            .collect();
        tiles.sort_unstable();
        tiles.dedup();
        Self(Arc::new(tiles))
    }
}

/// Everything besides the map and the borders that roads depend on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RoadInputs {
    /// Sorted by id.
    sites: Vec<RoadSite>,
    nodes: RoadNodes,
    /// Trade roads: pairs of building ids, the lower first, sorted.
    trade: Vec<(u64, u64)>,
}

impl RoadInputs {
    /// The inputs for these buildings and resource nodes (type and centre),
    /// in any order. Only solid nodes count: fish sites are out on the water.
    pub fn new(
        sites: impl IntoIterator<Item = RoadSite>,
        nodes: impl IntoIterator<Item = (ResourceType, f32, f32)>,
    ) -> Self {
        Self::among(RoadNodes::new(nodes), sites)
    }

    /// The same for resource nodes whose tiles are known.
    pub fn among(nodes: RoadNodes, sites: impl IntoIterator<Item = RoadSite>) -> Self {
        let mut sites: Vec<RoadSite> = sites
            .into_iter()
            .filter(|site| site.x.is_finite() && site.z.is_finite())
            .collect();
        sites.sort_by_key(|site| site.id);
        Self {
            sites,
            nodes,
            trade: Vec::new(),
        }
    }

    /// The same, with a trade road between each of these pairs of trade
    /// posts (building ids, in any order).
    pub fn with_trade_roads(mut self, roads: impl IntoIterator<Item = (u64, u64)>) -> Self {
        self.trade = roads
            .into_iter()
            .filter(|(a, b)| a != b)
            .map(|(a, b)| (a.min(b), a.max(b)))
            .collect();
        self.trade.sort_unstable();
        self.trade.dedup();
        self
    }

    /// The trade roads, as pairs of building ids, the lower first, sorted.
    pub fn trade_roads(&self) -> &[(u64, u64)] {
        &self.trade
    }

    pub fn sites(&self) -> &[RoadSite] {
        &self.sites
    }

    /// The tiles solid resource nodes stand on (trees, peaks), sorted.
    pub fn nodes(&self) -> &[(i32, i32)] {
        &self.nodes.0
    }
}

/// A fingerprint of everything roads depend on, cheap enough to take every
/// tick: buildings and nodes are added in any order, with no sorting and no
/// allocation. When it hasn't changed, neither have the roads. (Two
/// different worlds share a fingerprint about once in 2^128 tries.)
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RoadFingerprint {
    count: u64,
    sum: u64,
    xor: u64,
}

impl RoadFingerprint {
    /// The fingerprint of `map` and `territory`, before any buildings or
    /// nodes are added.
    pub fn new(map: &GameMap, territory: &Territory) -> Self {
        let mut print = Self::default();
        print.add(&[map.digest(), map.half() as u64]);
        for claim in territory.claims() {
            print.add(&[
                1,
                claim.id,
                u64::from(claim.owner.0),
                u64::from(claim.x.to_bits()),
                u64::from(claim.z.to_bits()),
                u64::from(claim.radius.to_bits()),
            ]);
        }
        print
    }

    /// Add a building.
    pub fn site(&mut self, site: &RoadSite) {
        self.add(&[
            2,
            site.id,
            site.owner.map_or(0, |owner| u64::from(owner.0) + 1),
            u64::from(site.town_center),
            u64::from(site.x.to_bits()),
            u64::from(site.z.to_bits()),
            u64::from(site.footprint),
            u64::from(site.finished),
            site.barrier as u64,
        ]);
    }

    /// Add a trade road between two trade posts (building ids, in either
    /// order).
    pub fn trade_road(&mut self, a: u64, b: u64) {
        if a != b {
            self.add(&[4, a.min(b), a.max(b)]);
        }
    }

    /// Add a resource node. Only solid ones count, as in [`RoadInputs`].
    pub fn node(&mut self, resource: ResourceType, x: f32, z: f32) {
        if resource.solid_half() > 0.0 {
            self.add(&[
                3,
                resource as u64,
                u64::from(x.to_bits()),
                u64::from(z.to_bits()),
            ]);
        }
    }

    /// Add everything that `other` is of.
    pub fn add_all(&mut self, other: &Self) {
        self.count += other.count;
        self.sum = self.sum.wrapping_add(other.sum);
        self.xor ^= other.xor;
    }

    fn add(&mut self, parts: &[u64]) {
        let mut h = 0u64;
        for &part in parts {
            h = mix(h ^ part);
        }
        self.count += 1;
        self.sum = self.sum.wrapping_add(h);
        self.xor ^= mix(h ^ 0x5bd1_e995_9e37_79b9);
    }
}

/// SplitMix64's finaliser: every bit of the input stirs every bit of the
/// output.
fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// The tiles of a map, row-major by z, then x.
#[derive(Clone, Copy)]
struct Grid {
    half: i32,
    side: usize,
}

impl Grid {
    fn new(half: i32) -> Self {
        let half = half.max(0);
        Self {
            half,
            side: (half * 2 + 1) as usize,
        }
    }

    fn len(self) -> usize {
        self.side * self.side
    }

    fn index(self, x: i32, z: i32) -> Option<usize> {
        let half = self.half.unsigned_abs();
        if x.unsigned_abs() > half || z.unsigned_abs() > half {
            return None;
        }
        Some((z + self.half) as usize * self.side + (x + self.half) as usize)
    }

    fn tile(self, index: usize) -> (i32, i32) {
        (
            (index % self.side) as i32 - self.half,
            (index / self.side) as i32 - self.half,
        )
    }
}

/// A rectangle of tiles, inclusive on every side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rect {
    x0: i32,
    z0: i32,
    x1: i32,
    z1: i32,
}

impl Rect {
    /// The tiles a building covers.
    fn footprint(site: &RoadSite) -> Self {
        let mut rect: Option<Rect> = None;
        for (x, z) in footprint_tiles(site.footprint, site.x, site.z) {
            rect = Some(match rect {
                None => Rect {
                    x0: x,
                    z0: z,
                    x1: x,
                    z1: z,
                },
                Some(r) => Rect {
                    x0: r.x0.min(x),
                    z0: r.z0.min(z),
                    x1: r.x1.max(x),
                    z1: r.z1.max(z),
                },
            });
        }
        // A footprint always covers at least the tile under its centre.
        rect.unwrap_or_else(|| {
            let (x, z) = ((site.x + 0.5).floor() as i32, (site.z + 0.5).floor() as i32);
            Rect {
                x0: x,
                z0: z,
                x1: x,
                z1: z,
            }
        })
    }

    fn grow(self, by: i32) -> Self {
        Rect {
            x0: self.x0 - by,
            z0: self.z0 - by,
            x1: self.x1 + by,
            z1: self.z1 + by,
        }
    }

    fn union(self, other: Rect) -> Self {
        Rect {
            x0: self.x0.min(other.x0),
            z0: self.z0.min(other.z0),
            x1: self.x1.max(other.x1),
            z1: self.z1.max(other.z1),
        }
    }

    /// The part on a map of `half` tiles either side of the centre.
    fn clamp(self, half: i32) -> Self {
        Rect {
            x0: self.x0.max(-half),
            z0: self.z0.max(-half),
            x1: self.x1.min(half),
            z1: self.z1.min(half),
        }
    }

    fn contains(self, x: i32, z: i32) -> bool {
        (self.x0..=self.x1).contains(&x) && (self.z0..=self.z1).contains(&z)
    }

    fn width(self) -> usize {
        (self.x1 - self.x0 + 1).max(0) as usize
    }

    fn height(self) -> usize {
        (self.z1 - self.z0 + 1).max(0) as usize
    }

    /// Steps (four ways) from (x, z) to the nearest tile inside.
    fn steps_to(self, x: i32, z: i32) -> u32 {
        let dx = (self.x0 - x).max(x - self.x1).max(0);
        let dz = (self.z0 - z).max(z - self.z1).max(0);
        (dx + dz) as u32
    }

    /// The tiles just outside, in row order: the ring round a footprint.
    fn ring(self) -> impl Iterator<Item = (i32, i32)> {
        let outer = self.grow(1);
        (outer.z0..=outer.z1)
            .flat_map(move |z| (outer.x0..=outer.x1).map(move |x| (x, z)))
            .filter(move |&(x, z)| !self.contains(x, z))
    }
}

/// Every road tile on the map, and what they were worked out from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RoadNetwork {
    half: i32,
    side: usize,
    /// One bit per tile, row-major by z, then x.
    bits: Vec<u64>,
    count: usize,
    digest: u64,
    /// For each tile, whether it is joined to the road tile east of it (bit
    /// 0, toward +x) and north of it (bit 1, toward +z). `None` for roads
    /// laid by hand, where every two neighbouring road tiles are joined.
    links: Option<Vec<u8>>,
    map_digest: u64,
    claims: Vec<Claim>,
    inputs: RoadInputs,
    /// Each tile once the rings lay and before the first joining road
    /// ([`Ground::tiles`]), and those roads in the order they were laid: what
    /// the next network needs to tell which of them can stay
    /// ([`Self::compute_after`]).
    rings: Vec<u8>,
    routes: Vec<Route>,
}

impl RoadNetwork {
    /// The roads on `map`, with these borders, buildings and resource nodes.
    pub fn compute(map: &GameMap, territory: &Territory, inputs: RoadInputs) -> Self {
        Self::compute_with_routes(map, territory, inputs, |_, _| {})
    }

    /// Compute the same roads, reporting the tiles of each successful connection
    /// as it is laid. A town route runs from the destination building's ring back
    /// to the town center's ring, tagged with `Some(building_id)`. Trade routes
    /// are tagged with `None`. Each route includes both endpoints and any reused
    /// tiles. Laying the rings themselves makes no calls.
    pub fn compute_with_routes(
        map: &GameMap,
        territory: &Territory,
        inputs: RoadInputs,
        visit: impl FnMut(Option<u64>, (i32, i32)),
    ) -> Self {
        Self::compute_after(&Self::default(), map, territory, inputs, visit)
    }

    /// The same roads and the same calls as [`Self::compute_with_routes`],
    /// whatever `before` is, but sooner if it is the network from before a
    /// building or two changed. Late in a match a new building otherwise costs
    /// a search for every building there is. A search depends only on the
    /// tiles it may use, so each joining road stays as it was unless one of
    /// those is different by the time it is laid, and better for a road than
    /// before or part of this one ([`Known::route`]).
    pub fn compute_after(
        before: &Self,
        map: &GameMap,
        territory: &Territory,
        inputs: RoadInputs,
        mut visit: impl FnMut(Option<u64>, (i32, i32)),
    ) -> Self {
        let grid = Grid::new(map.half());
        let footprints: Vec<Rect> = inputs.sites.iter().map(Rect::footprint).collect();
        let mut ground = Ground {
            map,
            grid,
            tiles: vec![0; grid.len()],
            laid: Vec::new(),
            links: vec![0; grid.len()],
        };
        // A gate leaves its tile open.
        let solid = inputs
            .sites
            .iter()
            .zip(&footprints)
            .filter(|(site, _)| site.barrier != Barrier::Gate)
            .map(|(_, rect)| rect);
        for rect in solid {
            for z in rect.z0..=rect.z1 {
                for x in rect.x0..=rect.x1 {
                    if let Some(i) = grid.index(x, z) {
                        ground.tiles[i] = Ground::TAKEN;
                    }
                }
            }
        }
        for &(x, z) in inputs.nodes() {
            if let Some(i) = grid.index(x, z) {
                ground.tiles[i] = Ground::TAKEN;
            }
        }

        let finished = || {
            inputs
                .sites
                .iter()
                .zip(&footprints)
                .filter(|(site, _)| site.finished && site.barrier == Barrier::None)
        };
        // Rings first, so the joining roads can follow them.
        for (_, rect) in finished() {
            for (x, z) in rect.ring() {
                if let Some(i) = ground.open(x, z) {
                    ground.lay(i);
                }
            }
        }
        // Each ring is joined all the way round, where it is road.
        for (_, rect) in finished() {
            let ring = rect.grow(1);
            let in_ring = |x: i32, z: i32| ring.contains(x, z) && !rect.contains(x, z);
            for (x, z) in rect.ring() {
                for (nx, nz) in [(x + 1, z), (x, z + 1)] {
                    if in_ring(nx, nz) {
                        ground.join((x, z), (nx, nz));
                    }
                }
            }
        }

        let rings = ground.tiles.clone();
        let same_map = before.map_digest == map.digest() && before.half == map.half();
        let mut known = same_map.then(|| Known::new(before, &rings));
        let mut space = Space::default();
        let mut routes = Vec::new();
        let mut connect = |ground: &mut Ground, key: RouteKey, from: Rect, to: Rect| {
            let style = match key {
                RouteKey::Town(_) => Style::TOWN,
                RouteKey::Trade(..) => Style::trade(from, to),
            };
            let kept = known
                .as_mut()
                .and_then(|known| known.route(ground, key, from, to, style));
            let route = kept.unwrap_or_else(|| Route {
                key,
                from,
                to,
                tiles: search(ground, &mut space, from, to, style),
            });
            let destination = match key {
                RouteKey::Town(id) => Some(id),
                RouteKey::Trade(..) => None,
            };
            let mut after = None;
            for &i in &route.tiles {
                let tile = grid.tile(i as usize);
                ground.lay(i as usize);
                if let Some(next) = after {
                    ground.join(tile, next);
                }
                visit(destination, tile);
                after = Some(tile);
            }
            if let Some(known) = &mut known {
                known.laid(ground, &route);
            }
            routes.push(route);
        };

        // Then join each building to its town center, in id order.
        let town_centers: Vec<(&RoadSite, &Rect)> =
            finished().filter(|(site, _)| site.town_center).collect();
        for (site, rect) in finished().filter(|(site, _)| !site.town_center) {
            let Some(owner) = site.owner else {
                continue;
            };
            if territory.owner_at(site.x, site.z) != Some(owner) {
                continue;
            }
            // Sorted by id, so strictly nearer keeps the older on a tie.
            let mut nearest: Option<(f32, &Rect)> = None;
            for (town, town_rect) in town_centers.iter().filter(|(t, _)| t.owner == Some(owner)) {
                let (dx, dz) = (town.x - site.x, town.z - site.z);
                let d2 = dx * dx + dz * dz;
                if nearest.is_none_or(|(best, _)| d2 < best) {
                    nearest = Some((d2, town_rect));
                }
            }
            if let Some((_, town_rect)) = nearest {
                connect(&mut ground, RouteKey::Town(site.id), *town_rect, *rect);
            }
        }

        // Last, the trade roads, between trade posts that both stand
        // finished.
        let finished_rect = |id: u64| {
            let at = inputs
                .sites
                .binary_search_by_key(&id, |site| site.id)
                .ok()?;
            inputs.sites[at].finished.then_some(footprints[at])
        };
        for &(a, b) in &inputs.trade {
            if let (Some(from), Some(to)) = (finished_rect(a), finished_rect(b)) {
                connect(&mut ground, RouteKey::Trade(a, b), from, to);
            }
        }

        Self {
            map_digest: map.digest(),
            claims: territory.claims().to_vec(),
            inputs,
            links: Some(ground.links),
            rings,
            routes,
            ..Self::with_tiles(grid, ground.laid)
        }
    }

    /// Road on exactly `tiles` (those on a map of `half` tiles either side
    /// of the centre), laid by hand rather than worked out from a town: for
    /// tests and tools.
    pub fn from_tiles(half: i32, tiles: impl IntoIterator<Item = (i32, i32)>) -> Self {
        let grid = Grid::new(half);
        let laid = tiles
            .into_iter()
            .filter_map(|(x, z)| grid.index(x, z))
            .collect();
        Self::with_tiles(grid, laid)
    }

    /// Road on the tiles at these indices, in any order.
    fn with_tiles(grid: Grid, laid: Vec<usize>) -> Self {
        let mut network = Self {
            half: grid.half,
            side: grid.side,
            bits: vec![0; grid.len().div_ceil(64)],
            ..Self::default()
        };
        for i in laid {
            network.bits[i / 64] |= 1 << (i % 64);
        }
        network.count = network.bits.iter().map(|b| b.count_ones() as usize).sum();
        let mut h = StateHasher::new();
        h.i32(grid.half);
        h.len(network.count);
        for i in network.indices() {
            h.u32(i as u32);
        }
        network.digest = h.finish();
        network
    }

    /// Whether these are the roads for `map`, `territory` and `inputs`, so
    /// there is nothing to work out again.
    pub fn is_for(&self, map: &GameMap, territory: &Territory, inputs: &RoadInputs) -> bool {
        self.side != 0
            && self.map_digest == map.digest()
            && self.half == map.half()
            && self.claims == territory.claims()
            && self.inputs == *inputs
    }

    /// Whether tile (x, z) is road.
    pub fn is_road(&self, x: i32, z: i32) -> bool {
        Grid {
            half: self.half,
            side: self.side,
        }
        .index(x, z)
        .is_some_and(|i| self.side != 0 && self.bits[i / 64] >> (i % 64) & 1 == 1)
    }

    /// Whether road tile (x, z) is joined to the road tile `east` of it (x +
    /// 1) or else north of it (z + 1): side by side in one building's ring,
    /// or a step of a joining road. Two neighbouring road tiles that are
    /// neither are two roads that happen to run side by side.
    pub fn joined(&self, x: i32, z: i32, east: bool) -> bool {
        let (nx, nz) = if east { (x + 1, z) } else { (x, z + 1) };
        if !self.is_road(x, z) || !self.is_road(nx, nz) {
            return false;
        }
        let Some(links) = &self.links else {
            return true;
        };
        let grid = Grid {
            half: self.half,
            side: self.side,
        };
        let bit = if east { 1 } else { 2 };
        grid.index(x, z).is_some_and(|i| links[i] & bit != 0)
    }

    /// Joined segments of the ring this site would have in this network.
    /// An approach preview needs the ring too, since the route ends on it.
    pub fn ring_links(&self, site: &RoadSite) -> impl Iterator<Item = [(i32, i32); 2]> + '_ {
        let inner = Rect::footprint(site);
        let outer = inner.grow(1);
        inner.ring().flat_map(move |(x, z)| {
            [(x + 1, z), (x, z + 1)]
                .into_iter()
                .filter_map(move |(nx, nz)| {
                    (outer.contains(nx, nz)
                        && !inner.contains(nx, nz)
                        && self.joined(x, z, nx != x))
                    .then_some([(x, z), (nx, nz)])
                })
        })
    }

    /// Whether the tile under grid position (x, z) is road.
    pub fn road_at(&self, x: f32, z: f32) -> bool {
        x.is_finite()
            && z.is_finite()
            && self.is_road((x + 0.5).floor() as i32, (z + 0.5).floor() as i32)
    }

    /// Number of road tiles.
    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Every road tile, row-major by z, then x.
    pub fn tiles(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        let grid = Grid {
            half: self.half,
            side: self.side,
        };
        self.indices().map(move |i| grid.tile(i))
    }

    /// Stable fingerprint of the road tiles, for state hashing.
    pub fn digest(&self) -> u64 {
        self.digest
    }

    fn indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.bits.iter().enumerate().flat_map(|(word, &bits)| {
            // Each time without the lowest one left.
            std::iter::successors(Some(bits), |&left| left.checked_sub(1).map(|b| b & left))
                .take_while(|&left| left != 0)
                .map(move |left| word * 64 + left.trailing_zeros() as usize)
        })
    }
}

/// The map as roads are laid on it.
struct Ground<'a> {
    map: &'a GameMap,
    grid: Grid,
    /// What each tile has: [`Self::TAKEN`], [`Self::ROAD`] or nothing.
    tiles: Vec<u8>,
    /// The road tiles, in the order they were laid.
    laid: Vec<usize>,
    /// Which road tiles are joined to the one east and north of them (see
    /// `RoadNetwork::links`).
    links: Vec<u8>,
}

impl Ground<'_> {
    /// A building, tree or peak stands on it.
    const TAKEN: u8 = 1;
    const ROAD: u8 = 2;

    /// The index of tile (x, z) if a road may go there: dry land on the
    /// map with nothing standing on it.
    fn open(&self, x: i32, z: i32) -> Option<usize> {
        self.grid
            .index(x, z)
            .filter(|&i| self.tiles[i] != Self::TAKEN && self.map.terrain(x, z) == Terrain::Land)
    }

    fn lay(&mut self, i: usize) {
        if self.tiles[i] != Self::ROAD {
            self.tiles[i] = Self::ROAD;
            self.laid.push(i);
        }
    }

    /// Join neighbouring tiles `a` and `b`, if both are road.
    fn join(&mut self, a: (i32, i32), b: (i32, i32)) {
        let ((x, z), east) = match (b.0 - a.0, b.1 - a.1) {
            (1, 0) => (a, true),
            (-1, 0) => (b, true),
            (0, 1) => (a, false),
            (0, -1) => (b, false),
            _ => return,
        };
        let (nx, nz) = if east { (x + 1, z) } else { (x, z + 1) };
        let (Some(i), Some(n)) = (self.grid.index(x, z), self.grid.index(nx, nz)) else {
            return;
        };
        if self.tiles[i] == Self::ROAD && self.tiles[n] == Self::ROAD {
            self.links[i] |= if east { 1 } else { 2 };
        }
    }
}

/// How a road is searched for.
#[derive(Clone, Copy)]
struct Style {
    /// How far beyond the two buildings it may stray, in tiles.
    margin: i32,
    /// What a turn costs.
    turn: u32,
    /// The line it keeps to, if any.
    line: Option<Line>,
}

/// The straight line between two footprints.
#[derive(Clone, Copy)]
struct Line {
    /// Where it starts and how far it goes, in doubled tiles (the sums of a
    /// footprint's first and last tiles), so a footprint's centre is whole.
    from: (i64, i64),
    by: (i64, i64),
    /// The square of twice its length, and the first whole number above twice
    /// its length: what [`Self::tiles_off`] divides by.
    twice2: u64,
    above_twice: u64,
}

impl Line {
    fn between(from: Rect, to: Rect) -> Option<Self> {
        let centre = |r: Rect| (i64::from(r.x0 + r.x1), i64::from(r.z0 + r.z1));
        let (from, to) = (centre(from), centre(to));
        let by = (to.0 - from.0, to.1 - from.1);
        let twice2 = 4 * (by.0 * by.0 + by.1 * by.1) as u64;
        (twice2 != 0).then_some(Self {
            from,
            by,
            twice2,
            above_twice: twice2.isqrt() + 1,
        })
    }

    /// How many whole tiles (x, z) lies off it.
    fn tiles_off(self, x: i32, z: i32) -> u64 {
        // In doubled tiles: the cross product is twice the distance in tiles
        // times the length.
        let (px, pz) = (
            2 * i64::from(x) - self.from.0,
            2 * i64::from(z) - self.from.1,
        );
        let cross = (self.by.0 * pz - self.by.1 * px).unsigned_abs();
        // Divided by a little too much, it can come out one tile short.
        let mut tiles = cross / self.above_twice;
        let square = |n: u64| u128::from(n) * u128::from(n);
        while square(tiles + 1) * u128::from(self.twice2) <= square(cross) {
            tiles += 1;
        }
        tiles
    }
}

impl Style {
    /// A road joining a building to its town center.
    const TOWN: Style = Style {
        margin: SEARCH_MARGIN,
        turn: TURN_COST,
        line: None,
    };

    /// A trade road between the trade posts covering `from` and `to`.
    fn trade(from: Rect, to: Rect) -> Self {
        Style {
            margin: TRADE_SEARCH_MARGIN,
            turn: 0,
            line: Line::between(from, to),
        }
    }

    /// The tiles a road from `from` to `to` may use.
    fn area(self, from: Rect, to: Rect, grid: Grid) -> Rect {
        from.union(to).grow(1 + self.margin).clamp(grid.half)
    }

    /// The extra cost of a new tile at (x, z): [`DEVIATION_COST`] for each
    /// whole tile it lies off the line.
    fn off_line(self, x: i32, z: i32) -> u32 {
        let tiles = self.line.map_or(0, |line| line.tiles_off(x, z));
        let tiles = u32::try_from(tiles).unwrap_or(u32::MAX);
        tiles.saturating_mul(DEVIATION_COST)
    }
}

/// What a joining road is for. Roads are laid in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum RouteKey {
    /// From this building to its town center.
    Town(u64),
    /// Between these two trade posts.
    Trade(u64, u64),
}

/// A joining road.
#[derive(Debug, Clone, PartialEq)]
struct Route {
    key: RouteKey,
    from: Rect,
    to: Rect,
    /// Its tiles by index, from the ring round `to` back to the one round
    /// `from`. None if there was no way.
    tiles: Vec<u32>,
}

/// The network before this one, laid again beside it road by road, to tell
/// which of its roads a search would only find again.
struct Known<'a> {
    /// Its joining roads still to be laid.
    routes: std::iter::Peekable<std::slice::Iter<'a, Route>>,
    /// Its tiles so far.
    tiles: Vec<u8>,
    /// Every tile that differs between the two so far, and some that no
    /// longer do.
    changed: Vec<usize>,
}

impl<'a> Known<'a> {
    fn new(before: &'a RoadNetwork, rings: &[u8]) -> Self {
        // Most of the map is the same, and quickly passed over in one piece.
        const PIECE: usize = 64;
        let pieces = before.rings.chunks(PIECE).zip(rings.chunks(PIECE));
        let changed = pieces
            .enumerate()
            .filter(|(_, (was, is))| was != is)
            .flat_map(|(at, (was, is))| {
                let changed = (0..was.len()).filter(move |&i| was[i] != is[i]);
                changed.map(move |i| at * PIECE + i)
            })
            .collect();
        Self {
            routes: before.routes.iter().peekable(),
            tiles: before.rings.clone(),
            changed,
        }
    }

    /// The road for `key` as it was, if a search on `ground` could only find
    /// the same: it joins the same two places, and nothing has changed on the
    /// tiles it may use, or only for the worse on some it doesn't.
    ///
    /// Of two ways that cost the same, a search takes the one it comes to
    /// first. A tile that is now taken, or road no more, makes the ways over
    /// it dearer and has the search come to them later, if at all. So the
    /// way it took before is still the cheapest, and it still comes to that
    /// first. A foundation laid in the country between two cities leaves the
    /// trade road past it alone.
    fn route(
        &mut self,
        ground: &Ground,
        key: RouteKey,
        from: Rect,
        to: Rect,
        style: Style,
    ) -> Option<Route> {
        // Roads that are gone lay before this one all the same.
        while let Some(gone) = self.routes.next_if(|route| route.key < key) {
            self.lay(ground, gone);
        }
        let route = self.routes.next_if(|route| route.key == key)?;
        let area = style.area(from, to, ground.grid);
        self.changed.retain(|&i| self.tiles[i] != ground.tiles[i]);
        let same = route.from == from
            && route.to == to
            && !self.changed.iter().any(|&i| {
                let (x, z) = ground.grid.tile(i);
                let worse = ground.tiles[i] == Ground::TAKEN || self.tiles[i] == Ground::ROAD;
                area.contains(x, z) && !(worse && !route.tiles.contains(&(i as u32)))
            });
        self.lay(ground, route);
        same.then(|| route.clone())
    }

    /// Lay one of its roads.
    fn lay(&mut self, ground: &Ground, route: &Route) {
        for &i in &route.tiles {
            self.tiles[i as usize] = Ground::ROAD;
        }
        self.laid(ground, route);
    }

    /// After `route` was laid in either network: note where they differ.
    fn laid(&mut self, ground: &Ground, route: &Route) {
        for &i in &route.tiles {
            let i = i as usize;
            if self.tiles[i] != ground.tiles[i] {
                self.changed.push(i);
            }
        }
    }
}

/// What a search for a road knows of one place it can be at: a tile, and
/// where turns cost something, the way it came onto it.
#[derive(Clone, Copy)]
struct Reached {
    /// The least it costs to get there.
    cost: u32,
    /// The place before it, or [`NOWHERE`].
    from: u32,
    /// The way it comes onto the tile, in [`DIRECTIONS`], or [`START`].
    way: u8,
    /// Whether the search has gone on from there.
    done: bool,
}

/// No place: a road starts here.
const NOWHERE: u32 = u32::MAX;
/// A step onto a tile where no road may go.
const CLOSED: u32 = u32::MAX;
/// How many bits of a number in the queue tell the place, and how many the
/// estimate of what is left. The rest are for the total.
const PLACE_BITS: u32 = 22;
const LEFT_BITS: u32 = 14;

/// The working space of a search, kept for the next.
#[derive(Default)]
struct Space {
    reached: Vec<Reached>,
    /// What a step onto each tile costs, without the turn: 0 while nobody
    /// has asked, [`CLOSED`] where no road may go.
    steps: Vec<u32>,
    /// By estimated total, then what is left of that, then the place, all in
    /// one number.
    open: BinaryHeap<Reverse<u64>>,
}

impl Space {
    fn begin(&mut self, places: usize, tiles: usize) {
        assert!(places <= 1 << PLACE_BITS, "a road over too much ground");
        let nothing = Reached {
            cost: u32::MAX,
            from: NOWHERE,
            way: START as u8,
            done: false,
        };
        self.reached.clear();
        self.reached.resize(places, nothing);
        self.steps.clear();
        self.steps.resize(tiles, 0);
        self.open.clear();
    }

    fn queue(&mut self, cost: u32, left: u32, place: usize) {
        let total = u64::from(cost + left);
        debug_assert!(total >> (u64::BITS - LEFT_BITS - PLACE_BITS) == 0 && left >> LEFT_BITS == 0);
        let key = total << (LEFT_BITS + PLACE_BITS) | u64::from(left) << PLACE_BITS;
        self.open.push(Reverse(key | place as u64));
    }
}

/// The cheapest road from the ring round `from` to the ring round `to`, over
/// open ground, within the style's margin of the two: the indices of its
/// tiles from `to` back to `from`, or none if there is no way.
///
/// Where turns cost something, a tile is as many places as there are ways
/// onto it. Where they don't, it is one, and that finds the same road: the
/// ways onto a tile that cost the same are gone on from in their order, and
/// all but the first for nothing.
fn search(ground: &Ground, space: &mut Space, from: Rect, to: Rect, style: Style) -> Vec<u32> {
    #[cfg(test)]
    tests::SEARCHES.with(|count| count.set(count.get() + 1));
    let grid = ground.grid;
    let area = style.area(from, to, grid);
    let width = area.width();
    let tiles = width * area.height();
    let open = |(x, z): (i32, i32)| area.contains(x, z) && ground.open(x, z).is_some();
    if tiles == 0 || !to.ring().any(open) {
        return Vec::new();
    }
    // Never more than the real cost: every step costs at least a reused
    // tile, and a goal is no nearer than the ring's outer edge.
    let target = to.grow(1);
    let estimate = |x: i32, z: i32| target.steps_to(x, z) * ROAD_REUSE_COST;
    let headings = if style.turn == 0 { 1 } else { HEADINGS };
    let local = |x: i32, z: i32| (z - area.z0) as usize * width + (x - area.x0) as usize;
    let tile_of = |place: usize| {
        let tile = (place / headings) as u32;
        let (x, z) = (tile % width as u32, tile / width as u32);
        (area.x0 + x as i32, area.z0 + z as i32)
    };

    space.begin(tiles * headings, tiles);
    // Ties go to the place nearer the goal, then the lowest.
    for (x, z) in from.ring().filter(|&tile| open(tile)) {
        let place = local(x, z) * headings + if headings == 1 { 0 } else { START };
        space.reached[place].cost = 0;
        space.queue(0, estimate(x, z), place);
    }

    while let Some(Reverse(key)) = space.open.pop() {
        let place = (key & ((1 << PLACE_BITS) - 1)) as usize;
        // Queued again since, at a lower cost: gone on from already.
        if std::mem::replace(&mut space.reached[place].done, true) {
            continue;
        }
        let here = space.reached[place];
        let (x, z) = tile_of(place);
        if target.contains(x, z) && !to.contains(x, z) {
            // Walk back to the start.
            let mut route = Vec::new();
            let mut at = place;
            loop {
                let (x, z) = tile_of(at);
                route.extend(grid.index(x, z).map(|i| i as u32));
                match space.reached[at].from {
                    NOWHERE => return route,
                    previous => at = previous as usize,
                }
            }
        }
        for (way, (dx, dz)) in DIRECTIONS.into_iter().enumerate() {
            let (nx, nz) = (x + dx, z + dz);
            if !area.contains(nx, nz) {
                continue;
            }
            let tile = local(nx, nz);
            if space.steps[tile] == 0 {
                space.steps[tile] = match ground.open(nx, nz) {
                    None => CLOSED,
                    Some(i) if ground.tiles[i] == Ground::ROAD => ROAD_REUSE_COST,
                    Some(_) => NEW_ROAD_COST + style.off_line(nx, nz),
                };
            }
            let mut step = space.steps[tile];
            if step == CLOSED {
                continue;
            }
            let heading = usize::from(here.way);
            if heading != START && heading != way {
                step += style.turn;
            }
            let next = tile * headings + if headings == 1 { 0 } else { way };
            let through = here.cost + step;
            let known = &mut space.reached[next];
            let better = through < known.cost;
            // As good, and it would be first in the queue.
            let first = through == known.cost && !known.done && way < usize::from(known.way);
            if better || first {
                *known = Reached {
                    cost: through,
                    from: place as u32,
                    way: way as u8,
                    done: false,
                };
            }
            if better {
                space.queue(through, estimate(nx, nz), next);
            }
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;
    use crate::map::MapKind;

    const P1: PlayerId = PlayerId(1);
    const P2: PlayerId = PlayerId(2);

    fn site(id: u64, x: f32, z: f32, footprint: u32) -> RoadSite {
        RoadSite {
            id,
            owner: Some(P1),
            town_center: false,
            x,
            z,
            footprint,
            finished: true,
            barrier: Barrier::None,
        }
    }

    fn town_center(id: u64, x: f32, z: f32) -> RoadSite {
        RoadSite {
            town_center: true,
            ..site(id, x, z, 5)
        }
    }

    fn open_map() -> GameMap {
        GameMap::generate(MapKind::Open, 1, 48)
    }

    fn roads(map: &GameMap, sites: &[RoadSite], trees: &[(f32, f32)]) -> (RoadNetwork, Territory) {
        let claims: Vec<Claim> = sites
            .iter()
            .filter(|s| s.town_center && s.finished)
            .map(|s| Claim::new(s.id, s.owner.unwrap(), s.x, s.z))
            .collect();
        let territory = Territory::compute(map.half(), &claims);
        let inputs = RoadInputs::new(
            sites.iter().copied(),
            trees.iter().map(|&(x, z)| (ResourceType::Wood, x, z)),
        );
        (RoadNetwork::compute(map, &territory, inputs), territory)
    }

    /// Two town centers far apart on open ground, each with a market, and
    /// the roads with a trade road between the two markets.
    fn trade_town(trade: &[(u64, u64)], finished: bool) -> (GameMap, Vec<RoadSite>, RoadNetwork) {
        let map = open_map();
        let sites = vec![
            town_center(1, -20.0, -12.0),
            town_center(2, 22.0, 14.0),
            RoadSite {
                finished,
                ..site(3, -14.5, -14.5, 3)
            },
            site(4, 27.5, 9.5, 3),
        ];
        let claims: Vec<Claim> = sites
            .iter()
            .filter(|s| s.town_center)
            .map(|s| Claim::new(s.id, P1, s.x, s.z))
            .collect();
        let territory = Territory::compute(map.half(), &claims);
        let inputs =
            RoadInputs::new(sites.iter().copied(), []).with_trade_roads(trade.iter().copied());
        let roads = RoadNetwork::compute(&map, &territory, inputs);
        (map, sites, roads)
    }

    /// The tiles of a building's ring that are road.
    fn ring_roads(roads: &RoadNetwork, site: &RoadSite) -> Vec<(i32, i32)> {
        Rect::footprint(site)
            .ring()
            .filter(|&(x, z)| roads.is_road(x, z))
            .collect()
    }

    #[test]
    fn each_destination_reports_the_whole_route_even_when_reused() {
        let map = open_map();
        // The two rings share their west corner at (13, 3). The first
        // connection reaches it in a straight run and the second reuses it.
        let sites = [
            town_center(1, 0.0, 0.0),
            site(2, 15.0, 5.0, 3),
            site(3, 15.0, 1.0, 3),
        ];
        let (plain, territory) = roads(&map, &sites, &[]);
        let mut trace = Vec::new();
        let observed = RoadNetwork::compute_with_routes(
            &map,
            &territory,
            RoadInputs::new(sites, []),
            |id, tile| trace.push((id, tile)),
        );
        assert_eq!(observed, plain);
        let expected: Vec<_> = [2, 3]
            .into_iter()
            .flat_map(|id| (3..=13).rev().map(move |x| (Some(id), (x, 3))))
            .collect();
        assert_eq!(trace, expected);
    }

    #[test]
    fn trade_routes_report_both_ends_and_skip_unfinished_posts() {
        let map = open_map();
        let sites = [
            town_center(1, -18.0, 0.0),
            town_center(2, 18.0, 0.0),
            RoadSite {
                finished: false,
                ..site(3, 0.0, 9.0, 3)
            },
        ];
        let (_, territory) = roads(&map, &sites, &[]);
        let inputs = RoadInputs::new(sites, []).with_trade_roads([(1, 2), (1, 3)]);
        let plain = RoadNetwork::compute(&map, &territory, inputs.clone());
        let mut trace = Vec::new();
        let observed = RoadNetwork::compute_with_routes(&map, &territory, inputs, |id, tile| {
            assert_eq!(id, None);
            trace.push(tile);
        });
        assert_eq!(observed, plain);
        assert!(ring_roads(&observed, &sites[1]).contains(trace.first().unwrap()));
        assert!(ring_roads(&observed, &sites[0]).contains(trace.last().unwrap()));
        assert!(trace.windows(2).all(|pair| {
            let [(x, z), (nx, nz)] = [pair[0], pair[1]];
            x.abs_diff(nx) + z.abs_diff(nz) == 1 && observed.joined(x.min(nx), z.min(nz), x != nx)
        }));
    }

    #[test]
    fn a_road_crosses_a_wall_only_at_its_gate() {
        let map = open_map();
        let piece = |id: u64, z: i32, barrier: Barrier| RoadSite {
            barrier,
            ..site(id, 7.0, z as f32, 1)
        };
        let mut sites = vec![town_center(1, 0.0, 0.0), site(2, 14.5, 0.5, 3)];
        for z in -6..=6 {
            let barrier = if z == 0 { Barrier::Gate } else { Barrier::Wall };
            sites.push(piece(10 + (z + 6) as u64, z, barrier));
        }
        let (roads, _) = roads(&map, &sites, &[]);
        assert!(roads.is_road(7, 0), "through the gate");
        for z in (-6..=6).filter(|&z| z != 0) {
            assert!(!roads.is_road(7, z), "over the wall at {z}");
            // No ring round the wall.
            assert!(
                !roads.is_road(6, z) || z.abs() <= 1,
                "beside the wall at {z}"
            );
        }
    }
    #[test]
    fn a_trade_road_joins_two_cities_along_the_line_between_them() {
        let (_, sites, without) = trade_town(&[], true);
        let (_, _, with) = trade_town(&[(4, 3)], true);
        // Without it, the two towns' roads never meet.
        let (a, b) = (
            ring_roads(&without, &sites[2])[0],
            ring_roads(&without, &sites[3])[0],
        );
        assert!(!joined(&without, a, b));
        // With it they do, and the trade road is all that was added.
        assert!(joined(&with, a, b));
        assert!(without.tiles().all(|(x, z)| with.is_road(x, z)));
        let new: Vec<(i32, i32)> = with
            .tiles()
            .filter(|&(x, z)| !without.is_road(x, z))
            .collect();
        // Close to the straight line between the markets: never more than
        // two tiles off it, and not much longer than the walk four ways.
        let line = Style::trade(Rect::footprint(&sites[2]), Rect::footprint(&sites[3]));
        for &(x, z) in &new {
            assert!(
                line.off_line(x, z) <= 2 * DEVIATION_COST,
                "({x}, {z}) strays"
            );
        }
        let (dx, dz) = (27.5_f32 - -14.5, 9.5_f32 - -14.5);
        assert!((new.len() as f32) < dx + dz, "{} tiles", new.len());
        // Every step of it is joined, for the client to draw as one road.
        for &(x, z) in &new {
            let neighbours = [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)];
            let links = neighbours
                .iter()
                .filter(|&&(nx, nz)| {
                    let (lx, lz, east) = match (nx - x, nz - z) {
                        (1, 0) => (x, z, true),
                        (-1, 0) => (nx, nz, true),
                        (0, 1) => (x, z, false),
                        _ => (nx, nz, false),
                    };
                    with.joined(lx, lz, east)
                })
                .count();
            assert!(links >= 1, "({x}, {z}) stands alone");
        }
    }

    #[test]
    fn a_trade_road_needs_both_ends_finished_and_is_given_either_way_round() {
        let (_, _, without) = trade_town(&[], true);
        let (_, _, unfinished) = trade_town(&[(3, 4)], false);
        let (_, _, unfinished_plain) = trade_town(&[], false);
        assert_eq!(unfinished.tiles().count(), unfinished_plain.tiles().count());
        let (_, _, one_way) = trade_town(&[(3, 4)], true);
        let (_, _, other_way) = trade_town(&[(4, 3), (3, 4), (4, 4)], true);
        assert_eq!(one_way, other_way);
        assert!(one_way.len() > without.len());
        // A post that isn't there lays nothing.
        let (_, _, missing) = trade_town(&[(3, 99)], true);
        assert_eq!(missing.tiles().count(), without.tiles().count());

        let inputs = RoadInputs::new([], []).with_trade_roads([(9, 2), (2, 9), (5, 5), (1, 3)]);
        assert_eq!(inputs.trade_roads(), [(1, 3), (2, 9)]);
    }

    /// Whether road joins tile `a` to tile `b`, four ways.
    fn joined(roads: &RoadNetwork, a: (i32, i32), b: (i32, i32)) -> bool {
        let mut seen = vec![a];
        let mut next = 0;
        while next < seen.len() {
            let (x, z) = seen[next];
            next += 1;
            if (x, z) == b {
                return true;
            }
            for (dx, dz) in DIRECTIONS {
                let n = (x + dx, z + dz);
                if roads.is_road(n.0, n.1) && !seen.contains(&n) {
                    seen.push(n);
                }
            }
        }
        false
    }

    fn covered(sites: &[RoadSite]) -> Vec<(i32, i32)> {
        sites
            .iter()
            .flat_map(|s| footprint_tiles(s.footprint, s.x, s.z))
            .collect()
    }

    /// Whether joined road (`RoadNetwork::joined`) leads from tile `a` to
    /// tile `b`.
    fn linked(roads: &RoadNetwork, a: (i32, i32), b: (i32, i32)) -> bool {
        let mut seen = vec![a];
        let mut next = 0;
        while next < seen.len() {
            let (x, z) = seen[next];
            next += 1;
            if (x, z) == b {
                return true;
            }
            let steps = [
                ((x + 1, z), roads.joined(x, z, true)),
                ((x - 1, z), roads.joined(x - 1, z, true)),
                ((x, z + 1), roads.joined(x, z, false)),
                ((x, z - 1), roads.joined(x, z - 1, false)),
            ];
            for (n, joined) in steps {
                if joined && !seen.contains(&n) {
                    seen.push(n);
                }
            }
        }
        false
    }

    #[test]
    fn rings_that_lie_side_by_side_are_joined_only_where_the_road_crosses() {
        let map = open_map();
        // A library three tiles off the town center's wall: their rings lie
        // on neighbouring rows (z 3 and 4).
        let sites = [town_center(1, 0.0, 0.0), site(2, 0.5, 6.5, 3)];
        let (roads, _) = roads(&map, &sites, &[]);
        let side_by_side: Vec<i32> = (-12..=12)
            .filter(|&x| roads.is_road(x, 3) && roads.is_road(x, 4))
            .collect();
        assert!(side_by_side.len() >= 4, "{side_by_side:?}");
        let crossings = side_by_side
            .iter()
            .filter(|&&x| roads.joined(x, 3, false))
            .count();
        assert_eq!(crossings, 1, "one road across, not a paved block");
        // Each ring is joined all the way round, and the two are joined.
        for site in &sites {
            let ring: Vec<(i32, i32)> = Rect::footprint(site).ring().collect();
            assert!(ring.iter().all(|&t| linked(&roads, ring[0], t)));
        }
        let library = Rect::footprint(&sites[1]).ring().next().unwrap();
        assert!(linked(&roads, (-3, -3), library));
        // The tiles are what they always were: roads laid by hand join
        // every two neighbours.
        let by_hand = RoadNetwork::from_tiles(48, roads.tiles());
        assert!(side_by_side.iter().all(|&x| by_hand.joined(x, 3, false)));
        assert_eq!(by_hand.digest(), roads.digest());
    }

    #[test]
    fn a_building_in_the_borders_is_joined_to_its_town_center() {
        let map = open_map();
        let sites = [town_center(1, 0.0, 0.0), site(2, 12.5, 7.5, 2)];
        let (roads, _) = roads(&map, &sites, &[]);
        // A ring round each, and a road between them. The town center
        // covers -2..=2 on both axes.
        assert!(roads.is_road(-3, 0) && roads.is_road(3, 3));
        let farm = Rect::footprint(&sites[1]);
        assert!(farm.ring().all(|(x, z)| roads.is_road(x, z)));
        assert!(joined(&roads, (-3, -3), (farm.x1 + 1, farm.z1 + 1)));
        // Not much more than the two rings and a straight run between them.
        assert!(roads.len() < 20 + 12 + 25, "{}", roads.len());
    }

    #[test]
    fn buildings_outside_the_borders_or_unfinished_are_not_joined() {
        let map = open_map();
        let far = site(2, 30.5, 0.5, 2);
        let mut unfinished = site(3, 0.5, 10.5, 2);
        unfinished.finished = false;
        let (roads, territory) = roads(&map, &[town_center(1, 0.0, 0.0), far, unfinished], &[]);
        assert_eq!(territory.owner_at(30.5, 0.5), None);
        // The far one has its ring, and nothing joins it.
        assert!(roads.is_road(29, 0));
        assert!(!joined(&roads, (-3, -3), (29, 0)));
        // The construction site has no ring and blocks the road.
        assert!(!roads.is_road(0, 12));
        for (x, z) in footprint_tiles(2, 0.5, 10.5) {
            assert!(!roads.is_road(x, z));
        }
    }

    #[test]
    fn a_building_joins_its_owners_nearest_town_center() {
        let map = open_map();
        let mut theirs = town_center(3, 10.0, 0.0);
        theirs.owner = Some(P2);
        let sites = [
            town_center(1, -12.0, 0.0),
            town_center(2, 12.0, 20.0),
            theirs,
            site(4, -2.5, 10.5, 2),
        ];
        let (roads, territory) = roads(&map, &sites, &[]);
        assert_eq!(territory.owner_at(-2.5, 10.5), Some(P1));
        // Joined to town center 1 (nearer than 2); nothing runs to the
        // other player's town center beside it, nor to town center 2.
        assert!(joined(&roads, (-2, 12), (-15, 0)));
        assert!(!joined(&roads, (-2, 12), (10, 3)));
        assert!(!joined(&roads, (-2, 12), (12, 23)));
    }

    #[test]
    fn rings_wrap_a_block_of_buildings_side_by_side() {
        let map = open_map();
        // Three 2x2 farms in a row, touching, ten tiles from the town center.
        let farms = [
            site(2, 10.5, 0.5, 2),
            site(3, 12.5, 0.5, 2),
            site(4, 14.5, 0.5, 2),
        ];
        let mut sites = vec![town_center(1, 0.0, 0.0)];
        sites.extend(farms);
        let (roads, _) = roads(&map, &sites, &[]);
        // The block covers x 10..=15, z 0..=1. Its ring runs right round it.
        for x in 9..=16 {
            assert!(roads.is_road(x, -1) && roads.is_road(x, 2), "x {x}");
        }
        for z in -1..=2 {
            assert!(roads.is_road(9, z) && roads.is_road(16, z), "z {z}");
        }
        // Never between the farms: those tiles are fields.
        for (x, z) in covered(&farms) {
            assert!(!roads.is_road(x, z), "({x}, {z})");
        }
    }

    #[test]
    fn roads_keep_off_water_buildings_and_trees() {
        let map = GameMap::generate(MapKind::Islands, 12345, 64);
        let (sx, sz) = map.starts()[0];
        let mut sites = vec![town_center(1, sx, sz)];
        let mut trees = Vec::new();
        // Buildings and trees all round the town center.
        let mut id = 2;
        for (dx, dz) in [
            (8.0, 0.0),
            (-8.0, 3.0),
            (2.0, 9.0),
            (-3.0, -9.0),
            (9.0, 9.0),
        ] {
            let (x, z) = (sx + dx, sz + dz);
            if map.is_land(x, z) {
                sites.push(site(id, x, z, 2));
                id += 1;
            }
        }
        for dz in (-12..=12).step_by(3) {
            trees.push((sx + 5.0, sz + dz as f32));
        }
        let (roads, _) = roads(&map, &sites, &trees);
        assert!(roads.len() > 20);
        let blocked = covered(&sites);
        let wood: Vec<(i32, i32)> = trees
            .iter()
            .flat_map(|&(x, z)| footprint_tiles(1, x, z))
            .collect();
        for (x, z) in roads.tiles() {
            assert!(map.is_land(x as f32, z as f32), "({x}, {z}) is water");
            assert!(!blocked.contains(&(x, z)), "({x}, {z}) is under a building");
            assert!(!wood.contains(&(x, z)), "({x}, {z}) is under a tree");
        }
    }

    #[test]
    fn the_same_inputs_give_the_same_roads() {
        let map = GameMap::generate(MapKind::Islands, 7, 64);
        let (sx, sz) = map.starts()[0];
        let sites = [
            town_center(5, sx, sz),
            site(9, sx + 6.5, sz + 1.5, 2),
            site(7, sx - 5.0, sz + 6.0, 3),
            site(8, sx + 1.0, sz - 7.0, 2),
        ];
        let trees = [(sx + 3.0, sz + 3.0), (sx - 2.0, sz + 4.0)];
        let (a, territory) = roads(&map, &sites, &trees);
        // In another order.
        let mut shuffled = sites;
        shuffled.reverse();
        let inputs = RoadInputs::new(
            shuffled,
            trees.iter().rev().map(|&(x, z)| (ResourceType::Wood, x, z)),
        );
        assert!(a.is_for(&map, &territory, &inputs));
        let b = RoadNetwork::compute(&map, &territory, inputs);
        assert_eq!(a, b);
        assert_eq!(a.digest(), b.digest());
        assert!(!a.is_empty());

        // A building more changes them.
        let (c, _) = roads(&map, &[sites[0], sites[1]], &trees);
        assert_ne!(a.digest(), c.digest());
    }

    thread_local! {
        /// How many roads have been searched for.
        pub(super) static SEARCHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    #[test]
    fn many_networks_0() { many(0) }
    #[test]
    fn many_networks_1() { many(1) }
    #[test]
    fn many_networks_2() { many(2) }
    #[test]
    fn many_networks_3() { many(3) }
    fn many(part: u64) {
        let mut done = 0;
        for seed in (1..=60u64).filter(|seed| seed % 4 == part) {
            for kind in [MapKind::Islands, MapKind::Riverlands, MapKind::Open] {
                one_long(kind, 1000 + seed, 7919 * seed);
                done += 1;
            }
        }
        eprintln!("{done} long runs alike");
    }
    fn one_long(kind: MapKind, map_seed: u64, first: u64) {
        // Four cities of two players among trees and water, where buildings
        // are founded, finished, lost and captured, trade roads open and in
        // the end all but the town centers fall.
        let map = GameMap::generate(kind, map_seed, 64);
        let (sx, sz) = map.starts()[0];
        let mut random = first;
        let mut below = |n: u64| {
            random = mix(random);
            random % n
        };
        let mut sites = vec![town_center(1, sx, sz)];
        for (id, owner, dx, dz) in [(2, P1, 16.0, 6.0), (3, P2, -4.0, 17.0), (4, P1, 13.0, 24.0)] {
            sites.push(RoadSite {
                owner: Some(owner),
                ..town_center(id, sx + dx, sz + dz)
            });
        }
        let trees: Vec<(f32, f32)> = (0..60)
            .map(|_| (sx + below(50) as f32 - 25.0, sz + below(50) as f32 - 25.0))
            .collect();
        let mut trees_left = trees.len();
        let mut trade: Vec<(u64, u64)> = Vec::new();
        let (mut next, mut before) = (5, RoadNetwork::default());
        let (mut fresh_searches, mut searches) = (0, 0);
        for step in 0..400u64 {
            for _ in 0..=below(2) {
                let at = below(sites.len() as u64) as usize;
                match below(10) {
                    0..=4 if sites.len() < 60 => {
                        let near = sites[below(4) as usize];
                        // Now and then far out in the country.
                        let mut out = |far: u64| {
                            let reach = if far == 0 { 48 } else { 18 };
                            below(2 * reach) as f32 * 0.5 - reach as f32 * 0.5
                        };
                        let (dx, dz) = (out(step % 4), out(step % 3));
                        sites.push(RoadSite {
                            owner: near.owner,
                            finished: below(3) > 0,
                            barrier: match below(12) {
                                0 => Barrier::Wall,
                                1 => Barrier::Gate,
                                _ => Barrier::None,
                            },
                            ..site(next, near.x + dx, near.z + dz, 1 + below(4) as u32)
                        });
                        next += 1;
                    }
                    5 => sites[at].finished ^= true,
                    6 => sites[at].owner = Some(if below(2) == 0 { P1 } else { P2 }),
                    7 if at >= 4 => {
                        sites.remove(at);
                    }
                    8 => trees_left = trees_left.saturating_sub(1),
                    _ => {
                        let other = below(sites.len() as u64) as usize;
                        trade.push((sites[at].id, sites[other].id));
                        if trade.len() > 4 {
                            trade.remove(0);
                        }
                    }
                }
            }
            if step == 300 {
                sites.truncate(4);
            }
            let claims: Vec<Claim> = sites
                .iter()
                .filter(|s| s.town_center && s.finished)
                .map(|s| Claim::new(s.id, s.owner.unwrap(), s.x, s.z))
                .collect();
            let territory = Territory::compute(map.half(), &claims);
            let inputs = RoadInputs::new(
                sites.iter().copied(),
                trees[..trees_left]
                    .iter()
                    .map(|&(x, z)| (ResourceType::Wood, x, z)),
            )
            .with_trade_roads(trade.iter().copied());

            let mut fresh_calls = Vec::new();
            SEARCHES.set(0);
            let fresh =
                RoadNetwork::compute_with_routes(&map, &territory, inputs.clone(), |id, tile| {
                    fresh_calls.push((id, tile))
                });
            fresh_searches += SEARCHES.replace(0);
            let mut calls = Vec::new();
            let after =
                RoadNetwork::compute_after(&before, &map, &territory, inputs, |id, tile| {
                    calls.push((id, tile))
                });
            searches += SEARCHES.get();
            assert_eq!(after, fresh, "{kind:?} {map_seed} {first} step {step}");
            assert_eq!(calls, fresh_calls, "{kind:?} {map_seed} {first} step {step}");
            before = after;
        }
        eprintln!("{kind:?} {map_seed}: {searches} searches instead of {fresh_searches}");
    }

    #[test]
    fn a_foundation_moves_only_the_roads_it_is_laid_on() {
        // A trade road between two markets far apart. A site in the country
        // between them takes ground a search looks at, but not the road's.
        let (map, mut sites, before) = trade_town(&[(3, 4)], true);
        let territory = Territory::compute(map.half(), &before.claims);
        let mut lay = |x: i32, z: i32, finished: bool| {
            sites.truncate(4);
            sites.push(RoadSite {
                finished,
                ..site(9, x as f32, z as f32, 1)
            });
            let inputs = RoadInputs::new(sites.iter().copied(), [])
                .with_trade_roads(before.inputs.trade.clone());
            SEARCHES.set(0);
            let after =
                RoadNetwork::compute_after(&before, &map, &territory, inputs.clone(), |_, _| {});
            let searches = SEARCHES.get();
            assert_eq!(after, RoadNetwork::compute(&map, &territory, inputs));
            searches
        };
        let trade = before.routes.last().unwrap();
        assert_eq!(trade.key, RouteKey::Trade(3, 4));
        let grid = Grid::new(map.half());
        let way: Vec<(i32, i32)> = trade.tiles.iter().map(|&i| grid.tile(i as usize)).collect();
        let (x, z) = way[way.len() / 2];
        let beside = [(0, 1), (1, 0), (0, -1), (-1, 0)]
            .into_iter()
            .map(|(dx, dz)| (x + dx, z + dz))
            .find(|tile| !way.contains(tile))
            .unwrap();
        assert_eq!(lay(beside.0, beside.1, false), 0);
        assert_eq!(lay(x, z, false), 1);
        // Finished, it has a road round it that might be a way for others.
        assert!(lay(beside.0, beside.1, true) >= 1);
    }

    /// The search written down plainly: a place for every way onto a tile,
    /// whatever turns cost, and every question asked again each time.
    fn search_plainly(ground: &Ground, from: Rect, to: Rect, style: Style) -> Vec<u32> {
        let area = style.area(from, to, ground.grid);
        let open = |x: i32, z: i32| ground.open(x, z).filter(|_| area.contains(x, z));
        let estimate = |x: i32, z: i32| to.grow(1).steps_to(x, z) * ROAD_REUSE_COST;
        // The whole tiles off the line between the middles of the two.
        let middle = |r: Rect| (i64::from(r.x0 + r.x1), i64::from(r.z0 + r.z1));
        let ((ax, az), (bx, bz)) = (middle(from), middle(to));
        let (dx, dz) = (bx - ax, bz - az);
        let off_line = |x: i32, z: i32| {
            let length2 = (dx * dx + dz * dz) as u64;
            if style.line.is_none() || length2 == 0 {
                return 0;
            }
            let (px, pz) = (2 * i64::from(x) - ax, 2 * i64::from(z) - az);
            let cross = (dx * pz - dz * px).unsigned_abs();
            ((cross * cross / length2).isqrt() / 2) as u32 * DEVIATION_COST
        };
        // By place, as (z, x, way onto it): the cost, and the place before.
        type Place = (i32, i32, usize);
        let mut known: BTreeMap<Place, (u32, Option<Place>)> = BTreeMap::new();
        let mut queue: BTreeSet<(u32, u32, Place, u32)> = BTreeSet::new();
        for (x, z) in from.ring().filter(|&(x, z)| open(x, z).is_some()) {
            known.insert((z, x, START), (0, None));
            queue.insert((estimate(x, z), estimate(x, z), (z, x, START), 0));
        }
        while let Some((_, _, place, cost)) = queue.pop_first() {
            if cost > known[&place].0 {
                continue;
            }
            let (z, x, heading) = place;
            if to.ring().any(|tile| tile == (x, z)) {
                let before = |place: &Place| known[place].1;
                return std::iter::successors(Some(place), before)
                    .map(|(z, x, _)| ground.grid.index(x, z).unwrap() as u32)
                    .collect();
            }
            for (way, (dx, dz)) in DIRECTIONS.into_iter().enumerate() {
                let (nx, nz) = (x + dx, z + dz);
                let Some(i) = open(nx, nz) else {
                    continue;
                };
                let turns = heading != START && heading != way;
                let step = if ground.tiles[i] == Ground::ROAD {
                    ROAD_REUSE_COST
                } else {
                    NEW_ROAD_COST + off_line(nx, nz)
                };
                let through = cost + step + if turns { style.turn } else { 0 };
                let next = (nz, nx, way);
                if known.get(&next).is_none_or(|&(cost, _)| through < cost) {
                    known.insert(next, (through, Some(place)));
                    let left = estimate(nx, nz);
                    queue.insert((through + left, left, next, through));
                }
            }
        }
        Vec::new()
    }

    #[test]
    fn a_search_finds_the_road_the_plain_one_does() {
        let mut random = 11u64;
        let mut below = |n: u64| {
            random = mix(random);
            (random % n) as i32
        };
        let map = GameMap::generate(MapKind::Islands, 12345, 64);
        let (sx, sz) = map.starts()[0];
        let grid = Grid::new(map.half());
        // One working space for all, as in a match.
        let mut space = Space::default();
        let (mut found, mut cut_off) = (0, 0);
        for turn in 0..240 {
            let mut ground = Ground {
                map: &map,
                grid,
                tiles: vec![0; grid.len()],
                laid: Vec::new(),
                links: Vec::new(),
            };
            let mut spot = |reach: u64| {
                let at = |middle: f32, by: i32| middle as i32 + by - reach as i32;
                (at(sx, below(2 * reach)), at(sz, below(2 * reach)))
            };
            // Trees in the way, few or many, and roads in all directions.
            for _ in 0..[20, 200, 700][turn % 3] {
                let (x, z) = spot(26);
                ground.tiles[grid.index(x, z).unwrap()] = Ground::TAKEN;
            }
            for run in 0..turn % 8 {
                let (x, z) = spot(24);
                for along in 0..12 {
                    let tile = if run % 2 == 0 {
                        (x + along, z)
                    } else {
                        (x, z + along)
                    };
                    if let Some(i) = ground.open(tile.0, tile.1) {
                        ground.tiles[i] = Ground::ROAD;
                    }
                }
            }
            let mut lot = |size: i32| {
                let (x, z) = spot(20);
                Rect {
                    x0: x,
                    z0: z,
                    x1: x + size - 1,
                    z1: z + size - 1,
                }
            };
            let (from, to) = (lot(5), lot(1 + turn as i32 % 4));
            for style in [Style::TOWN, Style::trade(from, to)] {
                let road = search(&ground, &mut space, from, to, style);
                assert_eq!(
                    road,
                    search_plainly(&ground, from, to, style),
                    "turn {turn}"
                );
                found += usize::from(road.len() > 8);
                cut_off += usize::from(road.is_empty());
            }
        }
        assert!(found >= 150 && cut_off >= 20, "{found} {cut_off}");
    }

    #[test]
    fn a_joining_road_changes_with_whatever_it_rests_on() {
        let map = open_map();
        // One claim over all of it, so that only the buildings differ.
        let claim = Claim {
            radius: 60.0,
            ..Claim::new(1, P1, 0.0, 0.0)
        };
        let territory = Territory::compute(map.half(), &[claim]);
        let after = |before: &RoadNetwork, sites: &[RoadSite], trees: &[(i32, i32)]| {
            let wood = |&(x, z): &(i32, i32)| (ResourceType::Wood, x as f32, z as f32);
            let inputs = RoadInputs::new(sites.iter().copied(), trees.iter().map(wood));
            RoadNetwork::compute_after(before, &map, &territory, inputs, |_, _| {})
        };
        let changes = |was: (&[RoadSite], &[(i32, i32)]), is: (&[RoadSite], &[(i32, i32)])| {
            let none = RoadNetwork::default();
            let before = after(&none, was.0, was.1);
            let network = after(&before, is.0, is.1);
            assert_eq!(network, after(&none, is.0, is.1));
            let last = |network: &RoadNetwork| network.routes.last().map(|r| r.tiles.clone());
            assert_ne!(last(&network), last(&before));
        };
        let town = town_center(1, 0.0, 0.0);
        // The only gap in the trees is on the last row a road may use, and
        // then there is none.
        let farm = site(2, 14.0, 0.0, 3);
        let gap = 2 + 1 + SEARCH_MARGIN;
        let trees: Vec<_> = (-40..=40).filter(|&z| z != gap).map(|z| (7, z)).collect();
        let closed: Vec<_> = (-40..=40).map(|z| (7, z)).collect();
        changes((&[town, farm], &trees), (&[town, farm], &closed));
        // The town center it led to is taken, and the next one is farther.
        let other = town_center(3, 32.0, 0.0);
        let taken = RoadSite {
            owner: Some(P2),
            ..town
        };
        changes((&[town, farm, other], &[]), (&[taken, farm, other], &[]));
        // The road it followed goes, with a building far beyond its reach.
        let far = site(2, 36.0, 0.0, 3);
        let near = site(3, 13.0, 7.0, 3);
        changes((&[town, far, near], &[]), (&[town, near], &[]));
    }

    #[test]
    fn a_new_building_leaves_the_roads_across_town_alone() {
        let map = open_map();
        let mut sites = vec![town_center(1, 0.0, 0.0)];
        for (i, (x, z)) in [(-14.5, 0.5), (-14.5, 8.5), (-8.5, 14.5), (14.5, 0.5)]
            .into_iter()
            .enumerate()
        {
            sites.push(site(2 + i as u64, x, z, 3));
        }
        let (before, territory) = roads(&map, &sites, &[]);
        let after = |sites: &[RoadSite], before: &RoadNetwork| {
            SEARCHES.set(0);
            let inputs = RoadInputs::new(sites.iter().copied(), []);
            let network = RoadNetwork::compute_after(before, &map, &territory, inputs, |_, _| {});
            (network, SEARCHES.get())
        };
        assert_eq!(after(&sites, &before), (before.clone(), 0));
        // Beside the building in the east: its road and the new one's.
        sites.push(site(9, 14.5, 6.5, 3));
        let (network, searches) = after(&sites, &before);
        assert_eq!(searches, 2);
        assert_eq!(network, roads(&map, &sites, &[]).0);
        // A network on another map is no help.
        let elsewhere = GameMap::generate(MapKind::Open, 2, 40);
        let (other, _) = roads(&elsewhere, &sites, &[]);
        let (network, searches) = after(&sites, &other);
        assert_eq!(searches, 5);
        assert_eq!(network, roads(&map, &sites, &[]).0);
    }

    #[test]
    fn joining_roads_share_the_way() {
        let map = open_map();
        // Two buildings far out in the same direction: the second road
        // follows the first instead of running beside it.
        let sites = [
            town_center(1, 0.0, 0.0),
            site(2, 14.5, 0.5, 2),
            site(3, 14.5, 6.5, 2),
        ];
        let (both, _) = roads(&map, &sites, &[]);
        let (one, _) = roads(&map, &sites[..2], &[]);
        let ring = Rect::footprint(&sites[2]).ring().count();
        // The third building adds its ring and a short spur, not a second
        // road all the way back.
        assert!(
            both.len() <= one.len() + ring + 4,
            "{} {}",
            both.len(),
            one.len()
        );
    }

    #[test]
    fn roads_are_found_by_grid_position() {
        let map = open_map();
        let (roads, _) = roads(&map, &[town_center(1, 0.0, 0.0)], &[]);
        // A five-tile city covers -2..=2. Its ring is at -3 and 3.
        assert!(roads.road_at(-3.2, 0.0));
        assert!(roads.road_at(3.4, 1.0));
        assert!(!roads.road_at(2.4, 1.0));
        assert!(!roads.road_at(0.0, 0.0));
        assert!(!roads.road_at(f32::NAN, 0.0));
        assert!(!RoadNetwork::default().road_at(0.0, 0.0));
        assert!(!RoadNetwork::default().is_road(0, 0));
    }

    #[test]
    fn roads_laid_by_hand_are_where_they_were_laid() {
        let roads = RoadNetwork::from_tiles(10, [(0, 0), (1, 0), (1, 0), (40, 0)]);
        assert_eq!(roads.tiles().collect::<Vec<_>>(), vec![(0, 0), (1, 0)]);
        assert_eq!(roads.len(), 2);
        // The same tiles hash the same however they were laid.
        let again = RoadNetwork::from_tiles(10, [(1, 0), (0, 0)]);
        assert_eq!(roads.digest(), again.digest());
    }

    #[test]
    fn the_fingerprint_follows_the_inputs_in_any_order() {
        let map = open_map();
        let territory = Territory::compute(map.half(), &[Claim::new(1, P1, 0.0, 0.0)]);
        let sites = [town_center(1, 0.0, 0.0), site(2, 6.5, 0.5, 2)];
        let print = |sites: &[RoadSite], trees: &[(f32, f32)]| {
            let mut print = RoadFingerprint::new(&map, &territory);
            for site in sites {
                print.site(site);
            }
            for &(x, z) in trees {
                print.node(ResourceType::Wood, x, z);
                // Fish sites don't matter to roads.
                print.node(ResourceType::Food, x, z);
            }
            print
        };
        let a = print(&sites, &[(3.0, 4.0), (5.0, 4.0)]);
        assert_eq!(a, print(&[sites[1], sites[0]], &[(5.0, 4.0), (3.0, 4.0)]));
        // A building finishing, a tree felled, or the borders moving change it.
        let mut unfinished = sites;
        unfinished[1].finished = false;
        assert_ne!(a, print(&unfinished, &[(3.0, 4.0), (5.0, 4.0)]));
        assert_ne!(a, print(&sites, &[(3.0, 4.0)]));
        let wider = Territory::compute(
            map.half(),
            &[Claim {
                radius: BORDER_RADIUS_FOR_TEST,
                ..Claim::new(1, P1, 0.0, 0.0)
            }],
        );
        assert_ne!(
            RoadFingerprint::new(&map, &territory),
            RoadFingerprint::new(&map, &wider)
        );
    }

    const BORDER_RADIUS_FOR_TEST: f32 = crate::territory::BORDER_RADIUS + 2.0;
}
