//! The way round the water.
//!
//! A* is guided by an estimate of how far each cell still is from the goal.
//! Over open ground the straight line makes a good one. With a river, a bay
//! or an inland sea across that line it makes a bad one: every cell on the
//! near bank looks closer than the way round, and a search spends all it may
//! on them. So a walk with water across it is guided by how far each tile
//! really is from the goal on foot, over the map's bare ground with roads at
//! their own price. Trees, peaks and buildings are left out: a search gets
//! past those soon enough. The same goes for a ship with land in its way.
//!
//! The distances come from a flood outward from the goal, tile by tile, that
//! goes only as far as the search asks ([`Distances`]). Units sent to much
//! the same place in one tick share it ([`NEARBY`]), so an army costs one
//! flood and not one a soldier.
//!
//! They are forgotten before each tick's planning ([`Coasts::forget`]).
//! Which goal a shared flood began at has a small say in the paths found
//! with it, so if any were kept, a path would depend on what was searched
//! for in the ticks before. A match carried on from a save doesn't know that,
//! and it has to give the same paths.

use shared::{RoadNetwork, Terrain};

use super::{
    octile, Cell, Domain, GameMap, Roads, DIAGONAL, GRID_STEPS, ROAD_DIAGONAL, ROAD_STRAIGHT,
    STRAIGHT,
};

/// Distances are kept in quarters of what A* counts in, so that the longest
/// walk a map holds fits in sixteen bits.
const SCALE: u32 = 4;
/// What a step from one tile to the next costs: straight, then diagonal.
const ON_GROUND: (u16, u16) = (15, 21);
/// The same onto a road.
const ON_ROAD: (u16, u16) = (10, 14);
/// A tile is two cells across, so a step from tile to tile costs what two
/// from cell to cell do.
const _: () = assert!(
    GRID_STEPS == 2
        && ON_GROUND.0 as u32 * SCALE == 2 * STRAIGHT
        && ON_GROUND.1 as u32 * SCALE == 2 * DIAGONAL
        && ON_ROAD.0 as u32 * SCALE == 2 * ROAD_STRAIGHT
        && ON_ROAD.1 as u32 * SCALE == 2 * ROAD_DIAGONAL
);
/// More than the dearest step, so tiles waiting in this many buckets, by
/// cost, never mix two costs in one (Dial's algorithm). A power of two.
const BUCKETS: usize = 32;
/// Goals this near each other on foot (ten tiles of open ground) may share
/// one flood: a formation of two hundred soldiers is thirteen tiles across.
const NEARBY: u16 = 10 * ON_GROUND.0;
/// But only for a walk this many times as long as the goals are apart. The
/// two are taken for one until the last of the way.
const FAR_FROM_BOTH: u32 = 12;
/// Most floods kept at once, half a megabyte each. The oldest goes first.
const MOST_KEPT: usize = 8;
/// A tile nothing has reached yet.
const UNREACHED: u16 = u16::MAX;

/// A tile's place in arrays over the whole map (see [`Ground::index`]).
type Tile = usize;

/// The map's bare ground, laid out for flooding: which tiles are land and
/// which water, with a margin of neither round the edge.
#[derive(Default)]
struct Ground {
    /// The map it is of ([`GameMap::terrain_digest`]).
    digest: Option<u64>,
    half: i32,
    side: usize,
    tiles: Vec<Option<Terrain>>,
}

impl Ground {
    fn new(map: &GameMap) -> Self {
        let half = map.half();
        let side = (2 * half + 3) as usize;
        let mut tiles = vec![None; side * side];
        for z in -half..=half {
            let row = (z + half + 1) as usize * side;
            for x in -half..=half {
                tiles[row + (x + half + 1) as usize] = Some(map.terrain(x, z));
            }
        }
        Self {
            digest: Some(map.terrain_digest()),
            half,
            side,
            tiles,
        }
    }

    fn index(&self, (x, z): (i32, i32)) -> Option<Tile> {
        let (col, row) = (x + self.half + 1, z + self.half + 1);
        let side = self.side as i32;
        (col >= 0 && row >= 0 && col < side && row < side)
            .then(|| row as usize * self.side + col as usize)
    }

    fn is(&self, terrain: Terrain, tile: (i32, i32)) -> bool {
        self.index(tile)
            .is_some_and(|at| self.tiles[at] == Some(terrain))
    }

    /// Whether the straight way from tile `a` to tile `b` can be walked:
    /// every tile on it is `terrain`, and it slips between no two that touch
    /// only at a corner. Then the plain estimate is as good as any.
    fn straight(&self, terrain: Terrain, a: (i32, i32), b: (i32, i32)) -> bool {
        let (dx, dz) = (b.0 - a.0, b.1 - a.1);
        let steps = dx.abs().max(dz.abs()).max(1);
        // `by * step / steps`, to the nearest whole tile.
        let along = |by: i32, step: i32| (2 * by * step + steps).div_euclid(2 * steps);
        let mut last = a;
        (0..=steps).all(|step| {
            let next = (a.0 + along(dx, step), a.1 + along(dz, step));
            let (before, beside) = ((next.0, last.1), (last.0, next.1));
            last = next;
            self.is(terrain, next) && self.is(terrain, before) && self.is(terrain, beside)
        })
    }
}

/// The tile a cell belongs to: the one under its centre.
fn tile_of(cell: Cell) -> (i32, i32) {
    // A centre on the line between two tiles is on the higher one.
    let tile = |at: i32| (at + 1).div_euclid(GRID_STEPS);
    (tile(cell.0), tile(cell.1))
}

/// What the walk to one tile, the origin, costs from every other, over bare
/// ground: worked out from the origin outward, and only as far as asked.
struct Distances {
    terrain: Terrain,
    origin: (i32, i32),
    /// The least each tile is known to cost.
    cost: Vec<u16>,
    /// Tiles reached whose neighbours are still to be looked at, by cost.
    edge: [Vec<u32>; BUCKETS],
    /// How many there are.
    waiting: usize,
    /// Every tile that costs less than this has had its neighbours looked at.
    level: u32,
}

impl Default for Distances {
    fn default() -> Self {
        Self {
            terrain: Terrain::Land,
            origin: (0, 0),
            cost: Vec::new(),
            edge: std::array::from_fn(|_| Vec::new()),
            waiting: 0,
            level: 0,
        }
    }
}

impl Distances {
    /// Begin again from `origin`, in the space this already has.
    fn begin(&mut self, ground: &Ground, terrain: Terrain, origin: (i32, i32)) {
        self.terrain = terrain;
        self.origin = origin;
        self.cost.clear();
        self.cost.resize(ground.tiles.len(), UNREACHED);
        self.edge.iter_mut().for_each(Vec::clear);
        self.waiting = 0;
        self.level = 0;
        if let Some(at) = ground.index(origin) {
            self.cost[at] = 0;
            self.edge[0].push(at as u32);
            self.waiting = 1;
        }
    }

    /// Whether `cost` can no longer be bettered: whatever is still to be
    /// looked at costs at least [`Self::level`], and a step at least
    /// [`ON_ROAD`].
    fn settled(&self, cost: u16) -> bool {
        u32::from(cost) < self.level + u32::from(ON_ROAD.0)
    }

    /// Look at the neighbours of every tile at the next cost. Returns how
    /// many tiles that was, or `None` when there are none left anywhere.
    fn spread(&mut self, ground: &Ground, roads: &RoadNetwork) -> Option<usize> {
        if self.waiting == 0 {
            return None;
        }
        let bucket = self.level as usize % BUCKETS;
        // No step is as dear as there are buckets, so none lands in here.
        let mut here = std::mem::take(&mut self.edge[bucket]);
        self.waiting -= here.len();
        let mut looked_at = 0;
        for &at in &here {
            let at = at as Tile;
            // Reached again since, for less.
            if u32::from(self.cost[at]) != self.level {
                continue;
            }
            looked_at += 1;
            let side = ground.side;
            let (x, z) = ((at % side) as i32, (at / side) as i32);
            let margin = ground.half + 1;
            // The walk goes the other way, onto this tile.
            let (straight, diagonal) = if roads.is_road(x - margin, z - margin) {
                ON_ROAD
            } else {
                ON_GROUND
            };
            let mut reach = |tile: Tile, step: u16| {
                let cost = self.level + u32::from(step);
                if cost < u32::from(self.cost[tile]) {
                    self.cost[tile] = cost as u16;
                    self.edge[cost as usize % BUCKETS].push(tile as u32);
                    self.waiting += 1;
                }
            };
            // The map's margin is neither land nor water, so a tile with
            // neighbours to look at has all eight.
            let open = |tile: Tile| ground.tiles[tile] == Some(self.terrain);
            let (west, east) = (open(at - 1), open(at + 1));
            for (row, beside) in [(at - side, open(at - side)), (at + side, open(at + side))] {
                if !beside {
                    continue;
                }
                reach(row, straight);
                // Diagonally only where both straight ways round are open,
                // as A* steps.
                if west && open(row - 1) {
                    reach(row - 1, diagonal);
                }
                if east && open(row + 1) {
                    reach(row + 1, diagonal);
                }
            }
            if west {
                reach(at - 1, straight);
            }
            if east {
                reach(at + 1, straight);
            }
        }
        here.clear();
        self.edge[bucket] = here;
        self.level += 1;
        Some(looked_at)
    }
}

/// Everything known this tick of the ways round the water.
#[derive(Default)]
pub(super) struct Coasts {
    ground: Ground,
    known: Vec<Distances>,
    /// Finished with, for their space.
    spare: Vec<Distances>,
    /// Tiles looked at since they were last asked for ([`Self::looked_at`]).
    tiles: usize,
}

impl Coasts {
    /// Start afresh, as before each tick's planning. What is learned after
    /// this depends only on what is asked, and in what order.
    pub(super) fn forget(&mut self) {
        self.spare.append(&mut self.known);
        self.tiles = 0;
    }

    /// How many tiles have been looked at since this was last asked: what
    /// the distances cost to work out.
    pub(super) fn looked_at(&mut self) -> usize {
        std::mem::take(&mut self.tiles)
    }

    /// A guide for the walk from `start` to `goal`, if it needs one: `None`
    /// when nothing but trees and buildings can be in the way of the
    /// straight line, or when no walk gets there at all.
    pub(super) fn guide<'a>(
        &'a mut self,
        map: &GameMap,
        roads: &'a Roads,
        domain: Domain,
        start: Cell,
        goal: Cell,
    ) -> Option<Guide<'a>> {
        let terrain = match domain {
            Domain::Land => Terrain::Land,
            Domain::Sea => Terrain::Water,
            // Goes straight across.
            Domain::Amphibious | Domain::Air => return None,
        };
        if self.ground.digest != Some(map.terrain_digest()) {
            self.ground = Ground::new(map);
            self.known.clear();
            self.spare.clear();
        }
        let (from, to) = (tile_of(start), tile_of(goal));
        if !self.ground.is(terrain, from)
            || !self.ground.is(terrain, to)
            || self.ground.straight(terrain, from, to)
        {
            return None;
        }
        let roads = roads.network();
        for which in 0..self.known.len() {
            let known = &self.known[which];
            let apart = octile(known.origin, to, ON_ROAD.0.into(), ON_ROAD.1.into());
            if known.terrain != terrain || apart > u32::from(NEARBY) {
                continue;
            }
            let Some(beside) = self.cost_from(which, roads, goal, NEARBY) else {
                continue;
            };
            let walk = self.cost_from(which, roads, start, UNREACHED)?;
            if walk >= beside * FAR_FROM_BOTH {
                return Some(self.guide_by(which, roads, goal, beside));
            }
        }
        if self.known.len() == MOST_KEPT {
            self.spare.push(self.known.remove(0));
        }
        let mut distances = self.spare.pop().unwrap_or_default();
        distances.begin(&self.ground, terrain, to);
        self.known.push(distances);
        let which = self.known.len() - 1;
        // Another stretch of water, for a ship: no way there.
        self.cost_from(which, roads, start, UNREACHED)?;
        let beside = self.cost_from(which, roads, goal, NEARBY)?;
        Some(self.guide_by(which, roads, goal, beside))
    }

    fn guide_by<'a>(
        &'a mut self,
        which: usize,
        roads: &'a RoadNetwork,
        goal: Cell,
        beside: u32,
    ) -> Guide<'a> {
        Guide {
            coasts: self,
            roads,
            which,
            goal,
            beside,
        }
    }

    /// What the walk from `cell` to the origin of `known[which]` costs, in
    /// A*'s terms, flooding on as far as it takes to know. `None` when there
    /// is no walk there, or none that costs as little as `most` (in the
    /// flood's own terms).
    fn cost_from(
        &mut self,
        which: usize,
        roads: &RoadNetwork,
        cell: Cell,
        most: u16,
    ) -> Option<u32> {
        // A cell's centre is a tile's, or lies on the line between two, or
        // where four meet: a step in from each.
        let margin = GRID_STEPS * (self.ground.half + 1);
        let (x, z) = (cell.0 + margin, cell.1 + margin);
        let side = self.ground.side as i32;
        if x < 0 || z < 0 || x + 1 >= GRID_STEPS * side || z + 1 >= GRID_STEPS * side {
            return None;
        }
        let (between_x, between_z) = ((x % 2) as usize, (z % 2) as usize);
        let low = (z / 2 * side + x / 2) as Tile;
        let touched = [
            low,
            low + between_x,
            low + between_z * self.ground.side,
            low + between_z * self.ground.side + between_x,
        ];
        let step = match between_x + between_z {
            0 => 0,
            1 => STRAIGHT,
            _ => DIAGONAL,
        };
        let distances = &mut self.known[which];
        loop {
            // A tile that is not the walker's to cross never gets a cost.
            let least = touched.iter().map(|&tile| distances.cost[tile]).min()?;
            if least != UNREACHED && distances.settled(least) {
                return (least <= most).then(|| u32::from(least) * SCALE + step);
            }
            if distances.level > u32::from(most) {
                return None;
            }
            self.tiles += distances.spread(&self.ground, roads)?;
        }
    }
}

/// Guides one search round the water.
pub(super) struct Guide<'a> {
    coasts: &'a mut Coasts,
    roads: &'a RoadNetwork,
    which: usize,
    goal: Cell,
    /// How far the goal is from where the flood began: nothing to speak of,
    /// unless another goal's is shared.
    beside: u32,
}

impl Guide<'_> {
    /// About what is left of the walk at `cell`. Right to a step or two when
    /// the flood is this goal's own and nothing solid is in the way.
    ///
    /// By way of another goal's flood it is that goal's distance and the
    /// step across from there, until both goals are close; then the straight
    /// line, or what the flood says it must be at least. It is never low
    /// along the way, which is what would send a search back over all of it.
    pub(super) fn estimate(&mut self, cell: Cell) -> u32 {
        let straight = octile(cell, self.goal, STRAIGHT, DIAGONAL);
        let Some(walk) = self
            .coasts
            .cost_from(self.which, self.roads, cell, UNREACHED)
        else {
            return straight;
        };
        if walk > 2 * self.beside {
            walk + self.beside
        } else {
            straight.max(walk.saturating_sub(self.beside))
        }
    }
}
