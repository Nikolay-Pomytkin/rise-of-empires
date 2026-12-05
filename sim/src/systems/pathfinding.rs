//! Walking around buildings and water.
//!
//! The map is divided into cells half a tile across (the placement grid). A
//! cell is blocked by terrain the unit can't cross (water for a land unit
//! whose owner has no dockyard, land for a ship; see [`Domain`]), or by a
//! building, tree or mountain peak whose
//! solid square, grown by [`UNIT_RADIUS`], covers the cell's centre. Farms
//! are fields and never block. A unit is never blocked by the building it is building or working
//! in, nor by one it is standing inside (so it can walk out).
//!
//! A unit can also end up in a space closed off on every side: a gap among
//! the trees it was cutting, or a yard that buildings were laid around. From
//! there no path leads anywhere else, so a unit that is hemmed in
//! ([`hemmed_in`]) may push past whatever stands within [`ESCAPE_REACH`] of
//! where it started.
//!
//! [`pathfinding_system`] plans a path with A* whenever a unit's
//! [`MoveTarget`] changes and smooths it to a few waypoints. A step onto a
//! cell whose tile is road costs two thirds of one off the road, as units
//! walk half as fast again there (see [`ROAD_SPEED_PERCENT`]), so a unit
//! takes the road when the detour is small. Smoothing never cuts a corner off
//! a road it follows.
//!
//! The estimate A* is guided by never exceeds the real cost, so paths are
//! the cheapest there are. Scaling it down to road prices everywhere would
//! make A* search a wide area on every long walk, so it counts at off-road
//! prices the steps no road can help with: those to reach the nearest road,
//! between stretches of road, and from the last road to the goal
//! ([`RoadReach`]). That still runs a fifth or so under the real cost of a
//! walk across the map, which leaves A* a band too wide to search, so a walk
//! longer than [`LONG_WALK`] raises it ([`LONG_WALK_WEIGHT`]) and settles
//! for a path a little dearer than the cheapest. An army ordered across the
//! map plans a path for every soldier in the same tick, so a search keeps
//! what it knows of each cell in arrays reused from one search to the next
//! ([`Scratch`]) rather than hash maps. Everything is deterministic: integer
//! costs, ordered ties, and lookups (never iteration) in hash maps.
//!
//! [`ROAD_SPEED_PERCENT`]: crate::systems::ROAD_SPEED_PERCENT

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet};

use bevy_ecs::prelude::*;
use shared::{BuildingType, Domain, EntityId, GameMap, GRID_STEPS};

use crate::components::*;
use crate::systems::roads::Roads;
use crate::world::WorldMap;

/// How far a unit's centre keeps from a building's edge, in tiles. Claims
/// look for standing room by the same rule (`shared::claim_nodes`).
pub const UNIT_RADIUS: f32 = shared::UNIT_RADIUS;
/// Cells A* may expand before giving up (the unit then walks straight).
const MAX_EXPANSIONS: usize = 24_000;
/// A walk longer than this, in cost (48 tiles of open ground), is planned
/// with its estimate raised by [`LONG_WALK_WEIGHT`].
const LONG_WALK: u32 = 96 * STRAIGHT;
/// How much a long walk's estimate is raised, in percent. Road prices make
/// the true estimate run a fifth or so under the real cost of a long walk,
/// and over hundreds of cells that leaves a band too wide for A* to search
/// within [`MAX_EXPANSIONS`]. Raised, the path found costs at most this much
/// more than the cheapest, and A* expands little more than the cells along
/// it.
const LONG_WALK_WEIGHT: u32 = 120;
/// How far around a blocked destination to look for a free cell, in cells.
const GOAL_SEARCH: i32 = 8;
/// Spacing of the points checked along a smoothed path segment, in tiles.
const SIGHT_STEP: f32 = 0.1;
/// A unit that can reach fewer cells than this, and not its destination, is
/// hemmed in. 1024 cells are 256 tiles of ground: a gap among trees or a
/// yard walled in by buildings, but far less than any island.
const CLOSED_SPACE_CELLS: usize = 1024;
/// How far from where it started a hemmed-in unit may push past obstacles,
/// in cells: three tiles, enough to cross the trees or the building wall
/// that shut it in.
pub const ESCAPE_REACH: i32 = 6;

/// A cell of the movement grid: centre at (x, z) / [`GRID_STEPS`].
pub type Cell = (i32, i32);

/// A quick hasher for cells. The standard one (SipHash) guards against keys
/// chosen to collide, which cells never are, at several times the cost, and
/// every step A* considers looks a cell up. The maps it serves are only
/// looked things up in, so the order it would give them never matters.
#[derive(Default, Clone, Copy)]
struct CellHasher(u64);

impl CellHasher {
    fn add(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
}

impl std::hash::Hasher for CellHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.add(u64::from(byte));
        }
    }

    fn write_i32(&mut self, n: i32) {
        self.add(u64::from(n as u32));
    }
}

/// A map keyed by cell, hashed with [`CellHasher`].
type CellMap<V> = HashMap<Cell, V, std::hash::BuildHasherDefault<CellHasher>>;

/// The cell whose centre is nearest (x, z).
pub fn cell_of(x: f32, z: f32) -> Cell {
    let steps = GRID_STEPS as f32;
    ((x * steps).round() as i32, (z * steps).round() as i32)
}

pub fn cell_centre(cell: Cell) -> (f32, f32) {
    shared::grid_position(cell.0, cell.1)
}

/// Which building or resource node blocks each cell, rebuilt when they
/// change.
#[derive(Resource, Default)]
pub struct Obstacles {
    /// (id, x, z, half the side of its solid square) of everything that
    /// blocks, by id.
    buildings: Vec<(EntityId, f32, f32, f32)>,
    cells: CellMap<EntityId>,
}

impl Obstacles {
    /// Rebuild from what blocks, given in id order.
    pub fn set(&mut self, buildings: Vec<(EntityId, f32, f32, f32)>) {
        if buildings == self.buildings {
            return;
        }
        let mut cells = CellMap::default();
        let steps = GRID_STEPS as f32;
        for &(id, x, z, half) in &buildings {
            let reach = half + UNIT_RADIUS;
            let (lo_x, hi_x) = (((x - reach) * steps).floor(), ((x + reach) * steps).ceil());
            let (lo_z, hi_z) = (((z - reach) * steps).floor(), ((z + reach) * steps).ceil());
            for cz in lo_z as i32..=hi_z as i32 {
                for cx in lo_x as i32..=hi_x as i32 {
                    let (px, pz) = cell_centre((cx, cz));
                    if (px - x).abs() < reach && (pz - z).abs() < reach {
                        // Overlapping buildings: the older one owns the cell.
                        cells.entry((cx, cz)).or_insert(id);
                    }
                }
            }
        }
        self.buildings = buildings;
        self.cells = cells;
    }

    /// The building blocking `cell`, if any.
    pub fn building_at(&self, cell: Cell) -> Option<EntityId> {
        self.cells.get(&cell).copied()
    }

    /// Everything that blocks, in id order: (id, x, z, half the side of
    /// its solid square).
    pub fn solids(&self) -> &[(EntityId, f32, f32, f32)] {
        &self.buildings
    }
}

/// Who is walking, for deciding what blocks them.
#[derive(Clone, Copy, Debug, Default)]
pub struct Walker {
    /// The building they are building or working in.
    pub own: Option<EntityId>,
    /// The building they are standing inside, which they may walk out of.
    pub inside: Option<EntityId>,
    /// The cell they were hemmed in at, if they were: nothing within
    /// [`ESCAPE_REACH`] of it blocks them (see [`hemmed_in`]).
    pub escape: Option<Cell>,
    /// Land, sea, or both.
    pub domain: Domain,
}

impl Walker {
    pub fn new(obstacles: &Obstacles, own: Option<EntityId>, x: f32, z: f32) -> Self {
        Self {
            own,
            inside: obstacles.building_at(cell_of(x, z)),
            escape: None,
            domain: Domain::Land,
        }
    }

    /// The same walker, going where `domain` allows.
    pub fn on(self, domain: Domain) -> Self {
        Self { domain, ..self }
    }

    /// Whether `cell` is near enough to where they were hemmed in for them
    /// to push past whatever stands on it.
    fn escapes(&self, cell: Cell) -> bool {
        self.escape.is_some_and(|from| {
            (cell.0 - from.0).abs() <= ESCAPE_REACH && (cell.1 - from.1).abs() <= ESCAPE_REACH
        })
    }

    fn passes(&self, building: EntityId) -> bool {
        Some(building) == self.own || Some(building) == self.inside
    }
}

/// Whether nothing solid on `cell` stops `walker`: no building, tree or
/// peak, or one it passes, or one it may push past while escaping.
fn unobstructed(obstacles: &Obstacles, walker: &Walker, cell: Cell) -> bool {
    walker.escapes(cell)
        || obstacles
            .building_at(cell)
            .is_none_or(|building| walker.passes(building))
}

/// Whether `walker` may stand on `cell`: its centre is on terrain it can
/// cross and nothing solid is in the way.
pub fn cell_free(map: &GameMap, obstacles: &Obstacles, walker: &Walker, cell: Cell) -> bool {
    let (x, z) = cell_centre(cell);
    walker.domain.allows(map, x, z) && unobstructed(obstacles, walker, cell)
}

/// Whether `walker` may stand at (x, z): the point itself is on terrain it
/// can cross (its cell's centre may lie just over the shoreline) and nothing
/// solid is in the way.
pub fn point_free(map: &GameMap, obstacles: &Obstacles, walker: &Walker, x: f32, z: f32) -> bool {
    walker.domain.allows(map, x, z) && unobstructed(obstacles, walker, cell_of(x, z))
}

/// Keep [`Obstacles`] in step with the buildings, trees and mountains on
/// the map.
pub fn obstacle_system(
    mut obstacles: ResMut<Obstacles>,
    buildings: Query<(&SimEntity, &SimPosition, &Building)>,
    nodes: Query<(&SimEntity, &SimPosition, &ResourceNode)>,
) {
    let mut list: Vec<(EntityId, f32, f32, f32)> = buildings
        .iter()
        .filter(|(_, _, b)| b.building_type != BuildingType::Farm)
        .map(|(sim, pos, b)| (sim.id, pos.x, pos.z, b.footprint as f32 / 2.0))
        .chain(
            nodes
                .iter()
                // Fish sites are not solid.
                .filter(|(.., node)| node.resource_type.solid_half() > 0.0)
                .map(|(sim, pos, node)| (sim.id, pos.x, pos.z, node.resource_type.solid_half())),
        )
        .collect();
    list.sort_by_key(|row| row.0);
    obstacles.set(list);
}

type PathQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static SimPosition,
        &'static mut MoveTarget,
        Option<&'static mut CitizenTask>,
        Option<&'static Repath>,
        Option<&'static Mobility>,
    ),
    Or<(Changed<MoveTarget>, With<Repath>)>,
>;

/// Plan a path for every unit whose target changed or whose path is blocked.
///
/// A destination inside a building moves to the nearest free cell (and so
/// does a citizen's goal, if that was the destination). One out of reach
/// (across the sea) gets a path to the nearest point the unit can reach. If no
/// path is found, a new order walks straight (and stops at whatever is in the
/// way), while a unit whose path became blocked stops.
pub fn pathfinding_system(
    mut commands: Commands,
    map: Res<WorldMap>,
    obstacles: Res<Obstacles>,
    roads: Res<Roads>,
    mut units: PathQuery,
) {
    for (entity, pos, mut target, mut task, repath, mobility) in units.iter_mut() {
        let own = task.as_ref().and_then(|t| t.building());
        let domain = mobility.map_or(Domain::Land, |m| m.0);
        let mut walker = Walker::new(&obstacles, own, pos.x, pos.z).on(domain);
        if repath.is_some() {
            commands.entity(entity).remove::<Repath>();
        }
        let start = cell_of(pos.x, pos.z);
        let goal = cell_of(target.x, target.z);
        // Move the destination (and a citizen's goal, if that was it). Not a
        // new order, so no change is flagged: that would plan again, and send
        // a citizen off again.
        let mut retarget = |cell: Cell| {
            let (x, z) = cell_centre(cell);
            if let Some(task) = task.as_mut() {
                let task = task.bypass_change_detection();
                if task.goal == (target.x, target.z) {
                    task.goal = (x, z);
                }
            }
            let target = target.bypass_change_detection();
            target.x = x;
            target.z = z;
        };
        let goal = if cell_free(&map.0, &obstacles, &walker, goal) {
            goal
        } else {
            match nearest_free_cell(&map.0, &obstacles, &walker, goal) {
                Some(cell) => {
                    retarget(cell);
                    cell
                }
                None => goal,
            }
        };
        let mut found = find_path(&map.0, &obstacles, &roads, &walker, start, goal);
        // Nowhere to go, or not all the way: if that is because the unit is
        // shut in where it stands, let it push past what is around it. The
        // destination was settled above by the usual rules, so it never
        // comes to rest on something solid.
        let reaches = |cells: &Option<Vec<Cell>>| {
            cells
                .as_ref()
                .is_some_and(|cells| cells.last() == Some(&goal))
        };
        if !reaches(&found) && hemmed_in(&map.0, &obstacles, &walker, start) {
            walker.escape = Some(start);
            found = find_path(&map.0, &obstacles, &roads, &walker, start, goal);
        }
        match found {
            Some(cells) => {
                let reaches = cells.last() == Some(&goal);
                let mut waypoints = if repath.is_some() {
                    // The last path's first stretch ran into something: a
                    // smoothed line is only checked at points along it, and
                    // a step can land in a corner between two of them.
                    // Planning the same line again would stop the unit for
                    // good, so this time it goes to the centre of the next
                    // cell first, which is always clear from anywhere in its
                    // own cell, and the rest is smoothed from there.
                    let first = cell_centre(cells[0]);
                    let mut waypoints = vec![first];
                    waypoints.extend(smooth(
                        &map.0,
                        &obstacles,
                        &roads,
                        &walker,
                        first,
                        &cells[1..],
                    ));
                    waypoints
                } else {
                    smooth(&map.0, &obstacles, &roads, &walker, (pos.x, pos.z), &cells)
                };
                // The last cell is the target's own; the unit walks to the
                // exact target after the waypoints. Out of reach, the path
                // ends as near as it gets, and the unit then heads straight
                // for the target until water or a building stops it (a
                // citizen whose job is out of reach then goes idle). The
                // target itself is left alone: moving it to where the path
                // ends would let a citizen "arrive" at a job across the sea.
                if reaches {
                    waypoints.pop();
                }
                commands.entity(entity).insert(Path {
                    waypoints,
                    escape: walker.escape,
                });
            }
            None if repath.is_some() => {
                commands.entity(entity).remove::<(MoveTarget, Path)>();
            }
            None => {
                commands.entity(entity).remove::<Path>();
            }
        }
    }
}

/// The four straight steps, then the four diagonal ones.
const STEPS: [(i32, i32); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

/// Whether `walker` may step from `cell` to the neighbour at (dx, dz), given
/// which cells are `free`: onto a free cell, and never diagonally between
/// two blocked ones.
fn may_step(free: impl Fn(Cell) -> bool, cell: Cell, (dx, dz): (i32, i32)) -> bool {
    free((cell.0 + dx, cell.1 + dz))
        && (dx == 0 || dz == 0 || (free((cell.0 + dx, cell.1)) && free((cell.0, cell.1 + dz))))
}

/// Whether `walker`, standing on `start`, is shut in: the ground it can
/// reach is closed off on every side, and small.
///
/// Walking in a straight line can slip diagonally between two blocked cells,
/// which a planned path never does, so a unit can get into a gap among trees
/// and not plan its way back out. Buildings laid around a unit close off a
/// yard the same way. Water on every side is being hemmed in as well, but
/// pushing past obstacles does not help there: water still stops a unit.
pub fn hemmed_in(map: &GameMap, obstacles: &Obstacles, walker: &Walker, start: Cell) -> bool {
    let free = |cell: Cell| cell == start || cell_free(map, obstacles, walker, cell);
    // Fill outward from the start, in a fixed order (the set is only looked
    // things up in). The space is closed if the fill runs out of cells
    // before it has found many.
    let mut reached = vec![start];
    let mut seen = HashSet::from([start]);
    let mut next = 0;
    while next < reached.len() {
        let cell = reached[next];
        next += 1;
        for step in STEPS {
            let neighbour = (cell.0 + step.0, cell.1 + step.1);
            if may_step(free, cell, step) && seen.insert(neighbour) {
                reached.push(neighbour);
                if reached.len() >= CLOSED_SPACE_CELLS {
                    return false;
                }
            }
        }
    }
    true
}

/// The free cell nearest `goal`, within [`GOAL_SEARCH`] cells. Ties go to
/// the first in row order.
pub fn nearest_free_cell(
    map: &GameMap,
    obstacles: &Obstacles,
    walker: &Walker,
    goal: Cell,
) -> Option<Cell> {
    let mut best: Option<(i32, Cell)> = None;
    for dz in -GOAL_SEARCH..=GOAL_SEARCH {
        for dx in -GOAL_SEARCH..=GOAL_SEARCH {
            let cell = (goal.0 + dx, goal.1 + dz);
            let d2 = dx * dx + dz * dz;
            if best.is_some_and(|(b, _)| b <= d2) || !cell_free(map, obstacles, walker, cell) {
                continue;
            }
            best = Some((d2, cell));
        }
    }
    best.map(|(_, cell)| cell)
}

/// Cost of a straight step onto a cell off the road.
const STRAIGHT: u32 = 30;
/// Cost of a diagonal step onto a cell off the road (about √2 straight ones).
const DIAGONAL: u32 = 42;
/// Cost of a straight step onto a road: two thirds, as units walk half as
/// fast again there.
const ROAD_STRAIGHT: u32 = 20;
/// Cost of a diagonal step onto a road.
const ROAD_DIAGONAL: u32 = 28;

/// What a step off the road costs beyond the same step onto one, at least.
const OFF_ROAD_EXTRA: u32 = STRAIGHT - ROAD_STRAIGHT;
/// Road tiles are gathered into blocks this many tiles square before the
/// blocks are grouped into [`RoadReach`] boxes.
const REACH_BLOCK: i32 = 16;
/// Blocks of road at most this many tiles apart share a box.
const REACH_JOIN: i32 = 4;
/// Most boxes [`RoadReach`] keeps; beyond that the nearest are merged.
const REACH_BOXES: usize = 32;

/// Whether the tile under `cell`'s centre is road.
fn on_road(roads: &Roads, cell: Cell) -> bool {
    let (x, z) = cell_centre(cell);
    roads.at(x, z)
}

/// The cost of walking from `a` to `b` over open ground, with steps of
/// `straight` and `diagonal`.
fn octile(a: Cell, b: Cell, straight: u32, diagonal: u32) -> u32 {
    let (dx, dz) = ((a.0 - b.0).unsigned_abs(), (a.1 - b.1).unsigned_abs());
    straight * dx.max(dz) + (diagonal - straight) * dx.min(dz)
}

/// A rectangle of cells, inclusive on every side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CellBox {
    x0: i32,
    z0: i32,
    x1: i32,
    z1: i32,
}

impl CellBox {
    fn union(self, other: CellBox) -> CellBox {
        CellBox {
            x0: self.x0.min(other.x0),
            z0: self.z0.min(other.z0),
            x1: self.x1.max(other.x1),
            z1: self.z1.max(other.z1),
        }
    }

    /// Steps (eight ways) from `cell` to the nearest cell inside.
    fn steps_from(self, cell: Cell) -> u32 {
        let dx = (self.x0 - cell.0).max(cell.0 - self.x1).max(0);
        let dz = (self.z0 - cell.1).max(cell.1 - self.z1).max(0);
        dx.max(dz) as u32
    }

    /// Steps (eight ways) between the nearest cells of two boxes.
    fn gap(self, other: CellBox) -> u32 {
        let dx = (other.x0 - self.x1).max(self.x0 - other.x1).max(0);
        let dz = (other.z0 - self.z1).max(self.z0 - other.z1).max(0);
        dx.max(dz) as u32
    }
}

/// Where the roads are, coarsely, so A* can tell how much of a walk could
/// be on road: boxes of cells that hold every road cell between them, and
/// the fewest steps off the road a walk from one box to another must take.
#[derive(Debug, Clone, Default)]
pub struct RoadReach {
    boxes: Vec<CellBox>,
    /// `chain[a * boxes + b]`: the fewest off-road steps between leaving a
    /// road in box `a` and reaching one in box `b`, by way of any others.
    chain: Vec<u32>,
}

impl RoadReach {
    pub fn new(roads: &shared::RoadNetwork) -> Self {
        // Road tiles in blocks, each the box round its own road.
        let mut blocks: BTreeMap<(i32, i32), CellBox> = BTreeMap::new();
        let steps = GRID_STEPS;
        for (x, z) in roads.tiles() {
            // The cells whose centres lie on tile (x, z).
            let cells = CellBox {
                x0: x * steps - steps / 2,
                z0: z * steps - steps / 2,
                x1: x * steps + steps / 2 - 1,
                z1: z * steps + steps / 2 - 1,
            };
            blocks
                .entry((x.div_euclid(REACH_BLOCK), z.div_euclid(REACH_BLOCK)))
                .and_modify(|b| *b = b.union(cells))
                .or_insert(cells);
        }
        let blocks: Vec<CellBox> = blocks.into_values().collect();

        // Group blocks that are near each other: the parts of one town.
        fn root(group: &mut [usize], mut i: usize) -> usize {
            while group[i] != i {
                group[i] = group[group[i]];
                i = group[i];
            }
            i
        }
        let mut group: Vec<usize> = (0..blocks.len()).collect();
        let join = (REACH_JOIN * GRID_STEPS) as u32;
        for a in 0..blocks.len() {
            for b in a + 1..blocks.len() {
                if blocks[a].gap(blocks[b]) <= join {
                    let (ra, rb) = (root(&mut group, a), root(&mut group, b));
                    group[ra.max(rb)] = ra.min(rb);
                }
            }
        }
        let mut boxes: Vec<CellBox> = Vec::new();
        let mut slot: Vec<Option<usize>> = vec![None; blocks.len()];
        for (i, block) in blocks.iter().enumerate() {
            let r = root(&mut group, i);
            match slot[r] {
                Some(at) => boxes[at] = boxes[at].union(*block),
                None => {
                    slot[r] = Some(boxes.len());
                    boxes.push(*block);
                }
            }
        }
        // Too many: merge the nearest two (the first pair on a tie).
        while boxes.len() > REACH_BOXES {
            let mut nearest = (u32::MAX, 0, 1);
            for a in 0..boxes.len() {
                for b in a + 1..boxes.len() {
                    let gap = boxes[a].gap(boxes[b]);
                    if gap < nearest.0 {
                        nearest = (gap, a, b);
                    }
                }
            }
            let (_, a, b) = nearest;
            boxes[a] = boxes[a].union(boxes[b]);
            boxes.remove(b);
        }

        // Off-road steps from one box to another: at least the gap, less
        // the step onto the road at the far end. Then the fewest by way of
        // any others.
        let n = boxes.len();
        let mut chain = vec![0u32; n * n];
        for a in 0..n {
            for b in 0..n {
                if a != b {
                    chain[a * n + b] = boxes[a].gap(boxes[b]).saturating_sub(1);
                }
            }
        }
        for k in 0..n {
            for a in 0..n {
                for b in 0..n {
                    let via = chain[a * n + k] + chain[k * n + b];
                    if via < chain[a * n + b] {
                        chain[a * n + b] = via;
                    }
                }
            }
        }
        Self { boxes, chain }
    }
}

/// A* estimates for the walk to `goal`: the cheapest it could be, never
/// more than the real cost.
///
/// A walk costs at least its length at road prices, plus
/// [`OFF_ROAD_EXTRA`] for each step that is not onto a road. There are at
/// least as many of those as the steps to the first road (less the step
/// onto it), from road to road wherever the walk leaves one (see
/// [`RoadReach`]), and from the last road to the goal. A walk that never
/// touches a road costs at least its length at off-road prices.
struct Estimate<'a> {
    goal: Cell,
    reach: &'a RoadReach,
    /// Per box: the fewest off-road steps from a road in it to the goal.
    to_goal: Vec<u32>,
}

impl<'a> Estimate<'a> {
    fn new(reach: &'a RoadReach, goal: Cell) -> Self {
        let n = reach.boxes.len();
        let to_goal = (0..n)
            .map(|a| {
                (0..n)
                    .map(|b| reach.chain[a * n + b] + reach.boxes[b].steps_from(goal))
                    .min()
                    .unwrap_or(u32::MAX)
            })
            .collect();
        Self {
            goal,
            reach,
            to_goal,
        }
    }

    fn from(&self, cell: Cell) -> u32 {
        let off_road = octile(cell, self.goal, STRAIGHT, DIAGONAL);
        let Some(fewest) = self
            .reach
            .boxes
            .iter()
            .zip(&self.to_goal)
            .map(|(b, to_goal)| b.steps_from(cell).saturating_sub(1) + to_goal)
            .min()
        else {
            return off_road;
        };
        let on_road = octile(cell, self.goal, ROAD_STRAIGHT, ROAD_DIAGONAL);
        off_road.min(on_road.saturating_add(fewest.saturating_mul(OFF_ROAD_EXTRA)))
    }
}

/// No cell: a cell's entry in [`Scratch::from`] when nothing led to it.
const NONE: u32 = u32::MAX;
/// What [`Scratch::free`] holds for a cell not yet looked at.
const UNKNOWN: u8 = 0;
/// What [`Scratch::free`] holds for a cell the walker may stand on.
const FREE: u8 = 1;
/// What [`Scratch::free`] holds for a cell it may not.
const BLOCKED: u8 = 2;

/// What one A* search knows of each cell, in arrays over the whole map,
/// kept from one search to the next so that a search allocates nothing and
/// looks nothing up in a hash map (see [`find_path`]).
///
/// An entry belongs to the search that last stamped it; any other is stale
/// and is reset the first time the search touches it, so beginning a search
/// costs nothing however many cells the last one reached. Nothing in here
/// outlives a search in any way that matters: what a search finds depends
/// only on what it is given.
#[derive(Default)]
struct Scratch {
    /// The lowest cell the arrays cover on either axis.
    lo: i32,
    /// How many cells they cover along each axis.
    side: usize,
    /// The search that owns each entry.
    stamp: Vec<u32>,
    /// The current search.
    search: u32,
    /// The cheapest cost found to each cell, `u32::MAX` if none yet.
    cost: Vec<u32>,
    /// The cell each was reached from, as an index, or [`NONE`].
    from: Vec<u32>,
    /// Whether the walker may stand on each: [`UNKNOWN`], [`FREE`] or
    /// [`BLOCKED`]. Every step A* considers asks this of up to three cells,
    /// and asking the map and the obstacles costs far more than remembering.
    free: Vec<u8>,
    /// Cells to expand: (estimated total, estimate to go, cell).
    open: BinaryHeap<Reverse<(u32, u32, Cell)>>,
}

thread_local! {
    static SCRATCH: std::cell::RefCell<Scratch> = std::cell::RefCell::new(Scratch::default());
}

impl Scratch {
    /// Get ready for a search from `start` on `map`: arrays covering every
    /// cell of the map with a margin round it (a cell off the map is never
    /// free) and `start` itself, which always is.
    fn begin(&mut self, map: &GameMap, start: Cell) {
        let reach = (map.half() + 2) * GRID_STEPS;
        let lo = (-reach).min(start.0).min(start.1);
        let hi = reach.max(start.0).max(start.1);
        if lo < self.lo || hi >= self.lo + self.side as i32 {
            let side = (hi - lo + 1) as usize;
            self.lo = lo;
            self.side = side;
            self.stamp = vec![0; side * side];
            self.cost = vec![0; side * side];
            self.from = vec![0; side * side];
            self.free = vec![0; side * side];
            self.search = 0;
        }
        self.search = self.search.wrapping_add(1);
        if self.search == 0 {
            // Wrapped: stamps from long ago would look current.
            self.stamp.fill(0);
            self.search = 1;
        }
        self.open.clear();
    }

    /// Where `cell` is in the arrays, if they cover it.
    fn index(&self, cell: Cell) -> Option<usize> {
        let (x, z) = (cell.0 - self.lo, cell.1 - self.lo);
        let side = self.side as i32;
        (x >= 0 && z >= 0 && x < side && z < side).then(|| z as usize * self.side + x as usize)
    }

    fn cell(&self, index: usize) -> Cell {
        (
            (index % self.side) as i32 + self.lo,
            (index / self.side) as i32 + self.lo,
        )
    }

    /// Make the entry at `index` this search's, if it isn't yet.
    fn touch(&mut self, index: usize) {
        if self.stamp[index] != self.search {
            self.stamp[index] = self.search;
            self.cost[index] = u32::MAX;
            self.from[index] = NONE;
            self.free[index] = UNKNOWN;
        }
    }

    /// Whether `walker` may stand on `cell` ([`cell_free`]), asked once a
    /// search. The start is always free.
    fn is_free(
        &mut self,
        map: &GameMap,
        obstacles: &Obstacles,
        walker: &Walker,
        start: Cell,
        cell: Cell,
    ) -> bool {
        if cell == start {
            return true;
        }
        // Not covered: off the map, where nothing may stand.
        let Some(index) = self.index(cell) else {
            return false;
        };
        self.touch(index);
        if self.free[index] == UNKNOWN {
            self.free[index] = if cell_free(map, obstacles, walker, cell) {
                FREE
            } else {
                BLOCKED
            };
        }
        self.free[index] == FREE
    }

    /// The cells after the start on the way to `to`, ending with `to`.
    fn walk_back(&self, start: Cell, to: Cell) -> Vec<Cell> {
        let mut cells = vec![to];
        let mut at = self.index(to).expect("a reached cell is covered");
        loop {
            let previous = self.from[at];
            if previous == NONE {
                break;
            }
            let cell = self.cell(previous as usize);
            if cell == start {
                break;
            }
            cells.push(cell);
            at = previous as usize;
        }
        cells.reverse();
        cells
    }
}

/// A* from `start` to `goal` over free cells, eight ways, without cutting
/// corners, preferring roads. Returns the cells after `start`, ending with
/// `goal`, or, if the goal can't be reached, with the reachable cell nearest
/// it. `None` if the unit can't get any nearer than it is.
///
/// A path is the cheapest there is, unless the walk is longer than
/// [`LONG_WALK`]: then it costs at most [`LONG_WALK_WEIGHT`] percent of the
/// cheapest.
///
/// What it knows of each cell is kept in arrays ([`Scratch`]) rather than
/// hash maps: a long walk expands thousands of cells, and an army ordered
/// across the map plans one for each soldier in the same tick.
pub fn find_path(
    map: &GameMap,
    obstacles: &Obstacles,
    roads: &Roads,
    walker: &Walker,
    start: Cell,
    goal: Cell,
) -> Option<Vec<Cell>> {
    if start == goal {
        return Some(vec![goal]);
    }
    SCRATCH.with_borrow_mut(|scratch| search(scratch, map, obstacles, roads, walker, start, goal).0)
}

/// [`find_path`]'s search, in `scratch`, and how many cells it expanded.
fn search(
    s: &mut Scratch,
    map: &GameMap,
    obstacles: &Obstacles,
    roads: &Roads,
    walker: &Walker,
    start: Cell,
    goal: Cell,
) -> (Option<Vec<Cell>>, usize) {
    s.begin(map, start);
    // How far from the goal a cell is, roads aside.
    let distance = |cell: Cell| octile(cell, goal, STRAIGHT, DIAGONAL);
    let estimate = Estimate::new(roads.reach(), goal);
    let weight = if distance(start) > LONG_WALK {
        LONG_WALK_WEIGHT
    } else {
        100
    };
    let estimate = |cell: Cell| estimate.from(cell) * weight / 100;
    let start_at = s.index(start).expect("the start is covered");
    s.touch(start_at);
    s.cost[start_at] = 0;
    let to_go = estimate(start);
    // Ties go to the cell nearer the goal, then the lowest cell.
    s.open.push(Reverse((to_go, to_go, start)));
    // The cell reached so far that is nearest the goal (first found on a
    // tie), for when the goal can't be reached.
    let mut closest = (distance(start), start);
    let mut expanded = 0;
    while let Some(Reverse((total, to_go, cell))) = s.open.pop() {
        // Only free cells are queued, and they are all covered.
        let at = s.index(cell).expect("a queued cell is covered");
        // A cell queued again since, at a lower cost: done already.
        if total - to_go > s.cost[at] {
            continue;
        }
        if cell == goal {
            return (Some(s.walk_back(start, goal)), expanded);
        }
        let away = distance(cell);
        if away < closest.0 {
            closest = (away, cell);
        }
        expanded += 1;
        if expanded > MAX_EXPANSIONS {
            break;
        }
        let here = s.cost[at];
        for (dx, dz) in STEPS {
            let next = (cell.0 + dx, cell.1 + dz);
            // Onto a free cell, and no squeezing between two blocked ones
            // (as `may_step`).
            let mut free = |cell: Cell| s.is_free(map, obstacles, walker, start, cell);
            if !(free(next)
                && (dx == 0
                    || dz == 0
                    || (free((cell.0 + dx, cell.1)) && free((cell.0, cell.1 + dz)))))
            {
                continue;
            }
            let step = match (dx != 0 && dz != 0, on_road(roads, next)) {
                (false, false) => STRAIGHT,
                (true, false) => DIAGONAL,
                (false, true) => ROAD_STRAIGHT,
                (true, true) => ROAD_DIAGONAL,
            };
            let through = here + step;
            // Free, so covered and touched by this search.
            let next_at = s.index(next).expect("a free cell is covered");
            if s.cost[next_at] <= through {
                continue;
            }
            s.cost[next_at] = through;
            s.from[next_at] = at as u32;
            let to_go = estimate(next);
            s.open.push(Reverse((through + to_go, to_go, next)));
        }
    }
    // Out of reach (across water, or walled in): as near as it gets.
    let path = (closest.1 != start).then(|| s.walk_back(start, closest.1));
    (path, expanded)
}

/// The points checked along a straight line from `a` to `b`: every
/// [`SIGHT_STEP`] or so, ending at `b`.
fn line_points(a: (f32, f32), b: (f32, f32)) -> impl Iterator<Item = (f32, f32)> {
    let length = shared::distance(a.0, a.1, b.0, b.1);
    let steps = (length / SIGHT_STEP).ceil().max(1.0) as i32;
    (1..=steps).map(move |i| {
        let t = i as f32 / steps as f32;
        (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
    })
}

/// Whether `walker` can walk straight from `a` to `b`.
pub fn clear_line(
    map: &GameMap,
    obstacles: &Obstacles,
    walker: &Walker,
    a: (f32, f32),
    b: (f32, f32),
) -> bool {
    line_points(a, b).all(|(x, z)| point_free(map, obstacles, walker, x, z))
}

/// Whether a straight line from `a` to `b` stays on road all the way.
fn keeps_to_road(roads: &Roads, a: (f32, f32), b: (f32, f32)) -> bool {
    line_points(a, b).all(|(x, z)| roads.at(x, z))
}

/// Cut a cell path down to the corners that matter: from each point, skip
/// ahead to the furthest cell in a straight, clear line.
///
/// The path is smoothed a stretch at a time, a stretch being cells all on
/// road or all off it, so the waypoints still join and leave a road where
/// the path does. Along a road, a line must stay on the road, so a unit
/// follows a road round its corners instead of cutting across.
fn smooth(
    map: &GameMap,
    obstacles: &Obstacles,
    roads: &Roads,
    walker: &Walker,
    from: (f32, f32),
    cells: &[Cell],
) -> Vec<(f32, f32)> {
    let mut waypoints = Vec::new();
    let mut at = from;
    let mut i = 0;
    while i < cells.len() {
        let road = on_road(roads, cells[i]);
        let mut end = i;
        while end + 1 < cells.len() && on_road(roads, cells[end + 1]) == road {
            end += 1;
        }
        let mut furthest = i;
        for j in (i + 1..=end).rev() {
            let next = cell_centre(cells[j]);
            if clear_line(map, obstacles, walker, at, next)
                && (!road || keeps_to_road(roads, at, next))
            {
                furthest = j;
                break;
            }
        }
        at = cell_centre(cells[furthest]);
        waypoints.push(at);
        i = furthest + 1;
    }
    waypoints
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::MapKind;

    fn open_map() -> GameMap {
        GameMap::generate(MapKind::Open, 1, 40)
    }

    fn walk_is_clear(map: &GameMap, obstacles: &Obstacles, from: (f32, f32), path: &[(f32, f32)]) {
        let walker = Walker::default();
        let mut at = from;
        for &next in path {
            assert!(
                clear_line(map, obstacles, &walker, at, next),
                "{at:?} -> {next:?}"
            );
            at = next;
        }
    }

    #[test]
    fn paths_go_around_buildings_but_through_farms() {
        let map = open_map();
        let mut obstacles = Obstacles::default();
        obstacles.set(vec![(EntityId(1), 0.0, 0.0, 2.0)]);
        let walker = Walker::default();
        let (from, to) = ((-5.0, 0.0), (5.0, 0.0));
        assert!(!clear_line(&map, &obstacles, &walker, from, to));
        let cells = find_path(
            &map,
            &obstacles,
            &Roads::default(),
            &walker,
            cell_of(from.0, from.1),
            cell_of(to.0, to.1),
        )
        .expect("a way round");
        let path = smooth(&map, &obstacles, &Roads::default(), &walker, from, &cells);
        assert!(path.len() >= 2, "{path:?}");
        assert_eq!(*path.last().unwrap(), to);
        walk_is_clear(&map, &obstacles, from, &path);

        // The building's own worker may cross it; nobody else may.
        let own = Walker {
            own: Some(EntityId(1)),
            ..Walker::default()
        };
        assert!(clear_line(&map, &obstacles, &own, from, to));
        // Someone standing inside may walk out.
        let inside = Walker::new(&obstacles, None, 0.5, 0.0);
        assert_eq!(inside.inside, Some(EntityId(1)));
        assert!(find_path(
            &map,
            &obstacles,
            &Roads::default(),
            &inside,
            cell_of(0.5, 0.0),
            cell_of(5.0, 0.0)
        )
        .is_some());
    }

    /// Four trees round the origin: each blocks the cells beside it, so the
    /// origin's cell is free but shut in on all eight sides.
    fn pocket() -> Obstacles {
        let mut obstacles = Obstacles::default();
        let half = shared::ResourceType::Wood.solid_half();
        obstacles.set(vec![
            (EntityId(1), 1.0, 0.0, half),
            (EntityId(2), -1.0, 0.0, half),
            (EntityId(3), 0.0, 1.0, half),
            (EntityId(4), 0.0, -1.0, half),
        ]);
        obstacles
    }

    #[test]
    fn a_unit_shut_in_a_pocket_plans_a_way_out() {
        let map = open_map();
        let obstacles = pocket();
        let walker = Walker::default();
        let (start, goal) = (cell_of(0.0, 0.0), cell_of(6.0, 0.0));
        // The pocket: its own cell is free, every neighbour is blocked.
        assert!(cell_free(&map, &obstacles, &walker, start));
        for (dx, dz) in [
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
            (0, -1),
            (1, -1),
        ] {
            assert!(!cell_free(
                &map,
                &obstacles,
                &walker,
                (start.0 + dx, start.1 + dz)
            ));
        }
        // Planned the usual way there is nowhere to go.
        assert_eq!(
            find_path(&map, &obstacles, &Roads::default(), &walker, start, goal),
            None
        );
        assert!(hemmed_in(&map, &obstacles, &walker, start));

        // Hemmed in, it may push past what stands right around it.
        let escaping = Walker {
            escape: Some(start),
            ..walker
        };
        let cells = find_path(&map, &obstacles, &Roads::default(), &escaping, start, goal)
            .expect("a way out");
        assert_eq!(cells.last(), Some(&goal));
        // Beyond its reach the usual rules hold: it goes round a building
        // in the way further on.
        let half = shared::ResourceType::Wood.solid_half();
        let mut walled = Obstacles::default();
        walled.set(vec![
            (EntityId(1), 1.0, 0.0, half),
            (EntityId(2), -1.0, 0.0, half),
            (EntityId(3), 0.0, 1.0, half),
            (EntityId(4), 0.0, -1.0, half),
            (EntityId(5), 8.0, 0.0, 1.5),
        ]);
        let far = cell_of(12.0, 0.0);
        let cells = find_path(&map, &walled, &Roads::default(), &escaping, start, far)
            .expect("a way round");
        assert_eq!(cells.last(), Some(&far));
        assert!(cells
            .iter()
            .all(|cell| walled.building_at(*cell) != Some(EntityId(5))));
    }

    #[test]
    fn a_unit_walled_into_a_yard_is_hemmed_in_too() {
        let map = open_map();
        // Four long buildings round a yard four tiles square.
        let mut obstacles = Obstacles::default();
        obstacles.set(vec![
            (EntityId(1), 0.0, -4.0, 2.0),
            (EntityId(2), 0.0, 4.0, 2.0),
            (EntityId(3), -4.0, 0.0, 2.0),
            (EntityId(4), 4.0, 0.0, 2.0),
            // The corners.
            (EntityId(5), -4.0, -4.0, 2.0),
            (EntityId(6), 4.0, -4.0, 2.0),
            (EntityId(7), -4.0, 4.0, 2.0),
            (EntityId(8), 4.0, 4.0, 2.0),
        ]);
        let walker = Walker::default();
        let (start, goal) = (cell_of(0.0, 0.0), cell_of(12.0, 0.0));
        // There is room to walk about inside, and no way out.
        assert!(cell_free(&map, &obstacles, &walker, cell_of(1.0, 1.0)));
        let cells = find_path(&map, &obstacles, &Roads::default(), &walker, start, goal)
            .expect("to the wall");
        assert_ne!(cells.last(), Some(&goal));
        assert!(hemmed_in(&map, &obstacles, &walker, start));

        // It may push through the wall next to it, and only that: from the
        // middle of the yard the far side of the wall is out of reach, so it
        // first walks up to the wall.
        let escaping = Walker {
            escape: Some(start),
            ..walker
        };
        let cells = find_path(&map, &obstacles, &Roads::default(), &escaping, start, goal)
            .expect("further");
        let (nearest, _) = *cells.last().unwrap();
        assert!(nearest > start.0 && nearest <= start.0 + ESCAPE_REACH);
        let at_the_wall = *cells.last().unwrap();
        let escaping = Walker {
            escape: Some(at_the_wall),
            ..walker
        };
        let cells = find_path(
            &map,
            &obstacles,
            &Roads::default(),
            &escaping,
            at_the_wall,
            goal,
        )
        .expect("out");
        assert_eq!(cells.last(), Some(&goal));
    }

    #[test]
    fn only_a_small_closed_space_counts_as_hemmed_in() {
        let map = open_map();
        let walker = Walker::default();
        // Open ground.
        assert!(!hemmed_in(
            &map,
            &Obstacles::default(),
            &walker,
            cell_of(0.0, 0.0)
        ));
        // Beside the trees rather than among them.
        assert!(!hemmed_in(&map, &pocket(), &walker, cell_of(3.0, 0.0)));
        // Standing inside a building is not being hemmed in: it may walk
        // out of that anyway.
        let mut obstacles = Obstacles::default();
        obstacles.set(vec![(EntityId(1), 0.0, 0.0, 2.0)]);
        let inside = Walker::new(&obstacles, None, 0.5, 0.0);
        assert!(!hemmed_in(&map, &obstacles, &inside, cell_of(0.5, 0.0)));
    }

    #[test]
    fn dry_land_at_the_waters_edge_is_free_to_stand_on() {
        // A shore: walk east from a start until the next tile is water.
        let map = GameMap::generate(MapKind::Islands, 12345, 64);
        let (sx, sz) = map.starts()[0];
        let (mut x, z) = (sx as i32, sz as i32);
        while map.terrain(x + 1, z) == shared::Terrain::Land {
            x += 1;
        }
        let (obstacles, walker) = (Obstacles::default(), Walker::default());
        // The last four tenths of the shore tile are dry land, but nearest
        // to a cell whose centre is on the tile boundary, which counts as
        // the water tile. A unit may stand there (units are trained onto
        // such spots); only planning treats the cell as blocked.
        let shore = (x as f32 + 0.4, z as f32);
        assert!(map.is_land(shore.0, shore.1));
        assert!(!cell_free(
            &map,
            &obstacles,
            &walker,
            cell_of(shore.0, shore.1)
        ));
        assert!(point_free(&map, &obstacles, &walker, shore.0, shore.1));
        // And it can step inland from there.
        assert!(point_free(
            &map,
            &obstacles,
            &walker,
            shore.0 - 0.1,
            shore.1
        ));
        assert!(clear_line(
            &map,
            &obstacles,
            &walker,
            shore,
            (x as f32 - 2.0, z as f32)
        ));
        // The water itself is not free.
        assert!(!point_free(
            &map,
            &obstacles,
            &walker,
            x as f32 + 0.6,
            z as f32
        ));
    }

    #[test]
    fn a_footprint_blocks_its_cells_and_a_margin() {
        let mut obstacles = Obstacles::default();
        obstacles.set(vec![(EntityId(7), 2.0, 2.0, 1.0)]);
        // A 2x2 centred on (2, 2) spans 1..3; the margin reaches 0.75..3.25.
        assert_eq!(obstacles.building_at(cell_of(1.0, 1.0)), Some(EntityId(7)));
        assert_eq!(obstacles.building_at(cell_of(3.0, 2.0)), Some(EntityId(7)));
        assert_eq!(obstacles.building_at(cell_of(3.5, 2.0)), None);
        assert_eq!(obstacles.building_at(cell_of(0.5, 2.0)), None);
    }

    #[test]
    fn blocked_destinations_move_to_the_nearest_free_cell() {
        let map = open_map();
        let mut obstacles = Obstacles::default();
        obstacles.set(vec![(EntityId(1), 0.0, 0.0, 2.0)]);
        let free =
            nearest_free_cell(&map, &obstacles, &Walker::default(), cell_of(0.0, 0.0)).unwrap();
        assert!(obstacles.building_at(free).is_none());
        let (x, z) = cell_centre(free);
        assert!(x.abs().max(z.abs()) <= 2.5 + 0.01, "{free:?}");
    }

    /// Road laid by hand on these tiles.
    fn roads_on(map: &GameMap, tiles: impl IntoIterator<Item = (i32, i32)>) -> Roads {
        Roads::new(shared::RoadNetwork::from_tiles(map.half(), tiles))
    }

    /// What walking `cells` from `start` costs.
    fn path_cost(roads: &Roads, start: Cell, cells: &[Cell]) -> u32 {
        let mut at = start;
        let mut total = 0;
        for &cell in cells {
            let diagonal = cell.0 != at.0 && cell.1 != at.1;
            total += match (diagonal, on_road(roads, cell)) {
                (false, false) => STRAIGHT,
                (true, false) => DIAGONAL,
                (false, true) => ROAD_STRAIGHT,
                (true, true) => ROAD_DIAGONAL,
            };
            at = cell;
        }
        total
    }

    /// The cheapest cost from `start` to `goal`, by Dijkstra's search with
    /// no estimate at all.
    fn cheapest(
        map: &GameMap,
        obstacles: &Obstacles,
        roads: &Roads,
        start: Cell,
        goal: Cell,
    ) -> u32 {
        let walker = Walker::default();
        let free = |cell: Cell| cell == start || cell_free(map, obstacles, &walker, cell);
        let mut best: HashMap<Cell, u32> = HashMap::from([(start, 0)]);
        let mut open = BinaryHeap::from([Reverse((0u32, start))]);
        while let Some(Reverse((cost, cell))) = open.pop() {
            if cell == goal {
                return cost;
            }
            if cost > best[&cell] {
                continue;
            }
            for (dx, dz) in STEPS {
                if !may_step(free, cell, (dx, dz)) {
                    continue;
                }
                let next = (cell.0 + dx, cell.1 + dz);
                let through = cost + path_cost(roads, cell, &[next]);
                if best.get(&next).is_none_or(|&known| through < known) {
                    best.insert(next, through);
                    open.push(Reverse((through, next)));
                }
            }
        }
        u32::MAX
    }

    #[test]
    fn paths_take_a_road_when_the_detour_is_small() {
        let map = open_map();
        let obstacles = Obstacles::default();
        let walker = Walker::default();
        let roads = roads_on(&map, (-12..=12).map(|x| (x, 0)));
        let on = |cells: &[Cell]| cells.iter().filter(|&&c| on_road(&roads, c)).count();

        // A tile and a half off the road at both ends: down to it, along
        // it and back up beats the straight line.
        let (from, to) = ((-10.0, 1.5), (10.0, 1.5));
        let (start, goal) = (cell_of(from.0, from.1), cell_of(to.0, to.1));
        let near = find_path(&map, &obstacles, &roads, &walker, start, goal).unwrap();
        assert_eq!(near.last(), Some(&goal));
        assert!(on(&near) * 4 >= near.len() * 3, "{near:?}");
        let straight = find_path(&map, &obstacles, &Roads::default(), &walker, start, goal);
        assert!(path_cost(&roads, start, &near) < path_cost(&roads, start, &straight.unwrap()));

        // Smoothed, it still follows the road rather than cutting across.
        let waypoints = smooth(&map, &obstacles, &roads, &walker, from, &near);
        assert!(
            waypoints.iter().any(|&(x, z)| z == 0.0 && x > 0.0),
            "{waypoints:?}"
        );
        let mut at = from;
        for &next in &waypoints {
            if roads.at(at.0, at.1) && roads.at(next.0, next.1) {
                assert!(keeps_to_road(&roads, at, next), "{at:?} -> {next:?}");
            }
            at = next;
        }

        // Six tiles off, the detour doesn't pay: straight across.
        let (start, goal) = (cell_of(-10.0, 6.0), cell_of(10.0, 6.0));
        let far = find_path(&map, &obstacles, &roads, &walker, start, goal).unwrap();
        assert_eq!(on(&far), 0, "{far:?}");
        assert!(far.iter().all(|c| c.1 == start.1));
    }

    #[test]
    fn paths_with_roads_about_are_still_the_cheapest() {
        let map = open_map();
        let mut obstacles = Obstacles::default();
        obstacles.set(vec![
            (EntityId(1), 4.0, 4.0, 2.0),
            (EntityId(2), -6.0, 2.0, 1.5),
            (EntityId(3), 12.0, -8.0, 2.0),
        ]);
        // Two towns' worth of road: a ring and a spur, and a road far off.
        let mut tiles: Vec<(i32, i32)> = Vec::new();
        for i in -3..=3 {
            tiles.extend([(i, -3), (i, 3), (-3, i), (3, i)]);
        }
        tiles.extend((3..=18).map(|x| (x, -1)));
        tiles.extend((-30..=-20).flat_map(|x| [(x, 20), (x, 21)]));
        let roads = roads_on(&map, tiles);
        let walker = Walker::default();
        for (from, to) in [
            ((-8.0, -8.0), (16.0, 2.0)),
            ((0.0, 9.0), (18.0, -1.0)),
            ((-25.0, 15.0), (8.0, -12.0)),
            ((-35.0, 21.0), (-15.0, 19.0)),
            ((6.5, 0.5), (-2.0, 7.0)),
        ] {
            let (start, goal) = (cell_of(from.0, from.1), cell_of(to.0, to.1));
            let cells = find_path(&map, &obstacles, &roads, &walker, start, goal).unwrap();
            assert_eq!(cells.last(), Some(&goal));
            assert_eq!(
                path_cost(&roads, start, &cells),
                cheapest(&map, &obstacles, &roads, start, goal),
                "{from:?} -> {to:?}"
            );
        }
        // And a spread of other walks, from a fixed sequence.
        let mut seed = 12345u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as i32 % 81 - 40
        };
        for _ in 0..40 {
            let (start, goal) = ((next(), next()), (next(), next()));
            if !cell_free(&map, &obstacles, &walker, start)
                || !cell_free(&map, &obstacles, &walker, goal)
            {
                continue;
            }
            let cells = find_path(&map, &obstacles, &roads, &walker, start, goal).unwrap();
            assert_eq!(
                path_cost(&roads, start, &cells),
                cheapest(&map, &obstacles, &roads, start, goal),
                "{start:?} -> {goal:?}"
            );
        }
    }

    #[test]
    fn a_long_walk_past_towns_reaches_its_goal_and_costs_little_more_than_the_cheapest() {
        // Across a big map between towns on either side, as an army ordered
        // from one side to the other walks. Their roads bring the true
        // estimate well under the cost of the walk, which they don't help,
        // and A* guided by it searched a wide band round the way.
        let map = GameMap::generate(MapKind::Open, 1, 160);
        let mut tiles: Vec<(i32, i32)> = Vec::new();
        let towns = [-100, -50, 0, 50, 100]
            .into_iter()
            .flat_map(|x| [(x, 24), (x, -24)]);
        for (cx, cz) in towns {
            for i in -10..=10 {
                tiles.extend([(cx + i, cz - 10), (cx + i, cz + 10), (cx + i, cz)]);
                tiles.extend([(cx - 10, cz + i), (cx + 10, cz + i), (cx, cz + i)]);
            }
        }
        let roads = roads_on(&map, tiles);
        // And a forest across the way, with a gap to one side.
        let mut obstacles = Obstacles::default();
        obstacles.set(
            (-20..=14)
                .map(|z| (EntityId((z + 100) as u64), 30.0, z as f32 * 2.0, 1.0))
                .collect(),
        );
        let (start, goal) = (cell_of(-140.0, 0.0), cell_of(140.0, 20.0));
        let walker = Walker::default();
        let (cells, expanded) = SCRATCH.with_borrow_mut(|scratch| {
            search(scratch, &map, &obstacles, &roads, &walker, start, goal)
        });
        let cells = cells.unwrap();
        assert_eq!(cells.last(), Some(&goal));
        // A few cells round the way, not a wide band: every soldier in an
        // army plans one of these in the same tick.
        assert!(expanded < MAX_EXPANSIONS / 4, "{expanded}");
        let cost = path_cost(&roads, start, &cells);
        let cheapest = cheapest(&map, &obstacles, &roads, start, goal);
        assert!(
            cost * 100 <= cheapest * LONG_WALK_WEIGHT,
            "{cost} against {cheapest}"
        );
    }

    #[test]
    fn a_search_finds_the_same_path_whatever_searches_came_before() {
        // Searches share their arrays on a thread; nothing of one may show
        // in the next, nor depend on the map an earlier one was on.
        let map = open_map();
        let mut obstacles = Obstacles::default();
        obstacles.set(vec![
            (EntityId(1), 4.0, 4.0, 2.0),
            (EntityId(2), -6.0, 2.0, 1.5),
        ]);
        let roads = roads_on(&map, (-12..=12).map(|x| (x, 0)));
        let walker = Walker::default();
        // The last two start off the map: just off it, and beyond the cells
        // the arrays cover for this map.
        let walks = [
            ((-60, -40), (48, 60)),
            ((20, 20), (-24, -12)),
            ((-16, 32), (32, -32)),
            ((-82, 0), (0, 0)),
            ((-120, 3), (0, 0)),
        ];
        let plan_all = || -> Vec<Option<Vec<Cell>>> {
            walks
                .iter()
                .map(|&(start, goal)| find_path(&map, &obstacles, &roads, &walker, start, goal))
                .collect()
        };
        // First, on a thread of its own, where no search came before.
        let fresh = std::thread::scope(|scope| scope.spawn(plan_all).join().unwrap());
        assert!(fresh[..4].iter().all(Option::is_some), "{fresh:?}");
        // Then here, after a long search on a bigger map with nothing in the
        // way, and again after this map's.
        let big = GameMap::generate(MapKind::Open, 1, 128);
        find_path(
            &big,
            &Obstacles::default(),
            &Roads::default(),
            &walker,
            (-240, -200),
            (230, 180),
        );
        assert_eq!(plan_all(), fresh);
        assert_eq!(plan_all(), fresh);
    }

    #[test]
    fn long_walks_stay_quick_with_roads_about() {
        // Across a big map from one town to another: the estimate counts the
        // open ground between them at off-road prices, so A* doesn't search
        // a wide band round the way (it would run out of expansions).
        let map = GameMap::generate(MapKind::Open, 1, 256);
        let mut tiles: Vec<(i32, i32)> = Vec::new();
        for (cx, cz) in [(-200, 0), (200, 0)] {
            for i in -6..=6 {
                tiles.extend([(cx + i, cz - 6), (cx + i, cz + 6), (cx - 6, cz + i)]);
                tiles.extend([(cx + 6, cz + i), (cx + i, cz)]);
            }
        }
        let roads = roads_on(&map, tiles);
        let (start, goal) = (cell_of(-200.0, 1.0), cell_of(200.0, 2.0));
        let cells = find_path(
            &map,
            &Obstacles::default(),
            &roads,
            &Walker::default(),
            start,
            goal,
        )
        .unwrap();
        assert_eq!(cells.last(), Some(&goal));
        // Along the road out of town, across, and along the road in.
        assert!(cells.iter().filter(|&&c| on_road(&roads, c)).count() > 20);
    }
}
