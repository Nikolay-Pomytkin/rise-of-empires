//! Walking around buildings and water.
//!
//! The map is divided into cells half a tile across (the placement grid). A
//! cell is blocked by terrain the unit can't cross (water for a land unit
//! whose owner has no dockyard, land for a ship; see [`Domain`]), or by a
//! building, tree or mountain peak whose
//! solid square, grown by [`UNIT_RADIUS`], covers the cell's centre. Farms
//! are fields and never block. A unit is never blocked by the building it is building or working
//! in, nor by one it is standing inside (so it can walk out), nor by a gate
//! in its owner's wall (gates are shut to everyone else).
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
//! a road it follows. Both keep off the water's edge, where a path has no
//! room for the unit to be pushed about in ([`at_the_edge`]).
//!
//! The estimate A* is guided by never exceeds the real cost, so paths are
//! the cheapest there are. Scaling it down to road prices everywhere would
//! make A* search a wide area on every long walk, so it counts at off-road
//! prices the steps no road can help with: those to reach the nearest road,
//! between stretches of road, and from the last road to the goal
//! ([`RoadReach`]). That still runs a fifth or so under the real cost of a
//! walk across the map, which leaves A* a band too wide to search, so a walk
//! longer than [`LONG_WALK`] raises it ([`LONG_WALK_WEIGHT`]) and settles
//! for a path a little dearer than the cheapest. All of that measures in a
//! straight line, which says nothing of the way round a river or a bay: with
//! water across it, the search is guided by how far it is on foot instead
//! ([`coasts`]).
//!
//! An army ordered across the map plans a path for every soldier in the same
//! tick or the next few, so a search keeps what it knows of each cell in an
//! array reused from one search to the next ([`Scratch`]) rather than hash
//! maps. Everything is deterministic: integer costs, ordered ties, and
//! lookups (never iteration) in hash sets.
//!
//! [`ROAD_SPEED_PERCENT`]: crate::systems::ROAD_SPEED_PERCENT

mod coasts;

use std::collections::{BTreeMap, HashSet};
use std::num::NonZeroU32;

use bevy_ecs::prelude::*;
use shared::{BuildingType, Domain, EntityId, GameMap, LandRegions, PlayerId, GRID_STEPS};

use crate::components::*;
use crate::systems::roads::Roads;
use crate::world::{MapNodes, WorldMap};

/// How far a unit's centre keeps from a building's edge, in tiles. Claims
/// look for standing room by the same rule (`shared::claim_nodes`).
pub const UNIT_RADIUS: f32 = shared::UNIT_RADIUS;
/// Cells A* may expand before giving up (the unit then walks straight).
pub(crate) const MAX_EXPANSIONS: usize = 24_000;
/// How many cells of searching a player's units may be behind by
/// ([`PathWork`]): sixteen searches that go the whole way. Two hundred
/// soldiers sent round a river to the other side of the map plan one or two
/// thousand cells each and stay short of it. Only with the longest ways
/// round, at over four thousand each, do they come to it, and the last of
/// them waits a second for its path.
pub(crate) const WORK_AT_ONCE: u32 = 16 * MAX_EXPANSIONS as u32;
/// How far behind a player's units may be for one whose last search fell
/// short of its goal ([`Unreached`]) to be planned: half of
/// [`WORK_AT_ONCE`], so the other half is always there for the rest.
pub(crate) const WORK_FOR_UNREACHED: u32 = WORK_AT_ONCE / 2;
/// How many cells of searching a player's units get in one tick, however
/// little they are behind: two searches that go the whole way. A large army
/// sent a long way uses all of it, so this decides how long the longest
/// ticks of a match take. Those two hundred soldiers have their paths in
/// five to ten ticks, and are on their way from the first ([`PathDue`]).
///
/// It is twice [`WORK_PER_TICK`]: units that use all of it tick after tick
/// come to [`WORK_AT_ONCE`] in fifteen, and get half as much from then on.
pub(crate) const WORK_IN_A_TICK: u32 = 2 * MAX_EXPANSIONS as u32;
/// How many cells of searching a player gets back each tick: one search that
/// goes the whole way.
pub(crate) const WORK_PER_TICK: u32 = MAX_EXPANSIONS as u32;
/// What planning a path costs before its search expands a cell.
pub(crate) const WORK_TO_PLAN: u32 = 32;
/// How many tiles a flood round the water looks at ([`coasts`]), or cells
/// along a path's straight lines ([`smooth`]), in the time a search takes to
/// expand one. Both count as that much searching.
const LOOKS_TO_A_CELL: usize = 16;
/// The same for what a search throws out of its queue: cells it has queued
/// again since, at a lower cost.
const STALE_TO_A_CELL: usize = 3;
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
/// Cells a search expands before it first asks whether its goal is shut off
/// from it ([`Scratch::nothing_nearer`]); it asks again each time it has
/// expanded twice as many.
const ASK_IF_SHUT_OFF: usize = 1024;
/// It only asks while the nearest cell it has expanded is within this many
/// cells of the goal (eight tiles): what shuts a goal off is a ring of trees
/// or walls close round it.
const SHUT_OFF_REACH: u32 = 16;
/// Spacing of the points checked along a straight line, in tiles, where
/// points will do ([`line_points`]).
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
/// a search may look up thousands. The sets it serves are only looked things
/// up in, so the order it would give them never matters.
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

/// The cell whose centre is nearest (x, z).
pub fn cell_of(x: f32, z: f32) -> Cell {
    let steps = GRID_STEPS as f32;
    ((x * steps).round() as i32, (z * steps).round() as i32)
}

pub fn cell_centre(cell: Cell) -> (f32, f32) {
    shared::grid_position(cell.0, cell.1)
}

/// Something solid: its id, the centre of its square, and half its side.
type Solid = (EntityId, f32, f32, f32);

/// Which building, tree or peak blocks each cell, kept up to date as
/// buildings come and go.
///
/// Late in a match a building is laid or lost every few ticks, among
/// thousands of trees that never change. So only the cells of what came or
/// went are looked at again.
#[derive(Resource, Default)]
pub struct Obstacles {
    /// The trees and peaks that block, in id order.
    nodes: Vec<Solid>,
    /// The buildings that do, in id order.
    buildings: Vec<Solid>,
    cells: Blocked,
    /// The gates among them, and whose each is: it lets only their units
    /// through.
    gates: BTreeMap<EntityId, PlayerId>,
}

impl Obstacles {
    /// Set the gates among what blocks, and whose each is.
    pub fn set_gates(&mut self, gates: BTreeMap<EntityId, PlayerId>) {
        self.gates = gates;
    }

    /// Whether `building` is a gate that lets `player`'s units through.
    pub fn opens_for(&self, building: EntityId, player: Option<PlayerId>) -> bool {
        player.is_some() && self.gates.get(&building).copied() == player
    }

    /// Set the trees and peaks, given in id order.
    pub fn set_nodes(&mut self, nodes: Vec<Solid>) {
        let were = std::mem::replace(&mut self.nodes, nodes);
        let all = self.nodes.iter().chain(&self.buildings);
        self.cells.change(&were, &self.nodes, all);
    }

    /// Set the buildings that block, given in id order.
    pub fn set(&mut self, buildings: Vec<Solid>) {
        let were = std::mem::replace(&mut self.buildings, buildings);
        let all = self.nodes.iter().chain(&self.buildings);
        self.cells.change(&were, &self.buildings, all);
    }

    /// The building, tree or peak blocking `cell`, if any: the older one
    /// where two do.
    pub fn building_at(&self, cell: Cell) -> Option<EntityId> {
        let id = *self.cells.ids.get(self.cells.index(cell)?)?;
        id.map(|id| EntityId(id.get().into()))
    }

    /// Everything that blocks: (id, x, z, half the side of its solid
    /// square).
    pub fn solids(&self) -> impl Iterator<Item = &Solid> {
        self.nodes.iter().chain(&self.buildings)
    }
}

/// What blocks each cell, in an array over the middle of the map as far out
/// as anything does.
#[derive(Default)]
struct Blocked {
    /// How far the array goes from the middle of the map on either axis, in
    /// cells.
    reach: i32,
    /// The id of what blocks each cell, row by row. Ids are counted up from
    /// 1, and no match comes to one past 32 bits.
    ids: Vec<Option<NonZeroU32>>,
}

impl Blocked {
    /// Where `cell` is in the array, unless it is further out.
    fn index(&self, (x, z): Cell) -> Option<usize> {
        let side = 2 * self.reach as usize + 1;
        // Below the reach, a coordinate wraps round to a huge one.
        let x = x.wrapping_add(self.reach) as u32 as usize;
        let z = z.wrapping_add(self.reach) as u32 as usize;
        (x < side && z < side).then(|| z * side + x)
    }

    /// Bring the cells up to date with what has come and gone: `were` is now
    /// `are`, both in id order, among `all` there is now.
    fn change<'a>(&mut self, were: &[Solid], are: &[Solid], all: impl Iterator<Item = &'a Solid>) {
        // One that moved has gone from one place and is new in another.
        let (gone, new) = (missing(were, are), missing(are, were));
        for solid in &gone {
            for cell in blocked_by(solid) {
                if let Some(at) = self.index(cell) {
                    self.ids[at] = self.ids[at].filter(|id| u64::from(id.get()) != solid.0 .0);
                }
            }
        }
        // What shared a cell with one that has gone has it back. Where many
        // went at once, everything is put down again: that takes no longer.
        if !gone.is_empty() {
            let many = gone.len() > MANY_GONE;
            for solid in all.filter(|solid| many || gone.iter().any(|gone| touch(gone, solid))) {
                self.block(solid);
            }
        }
        for solid in &new {
            self.block(solid);
        }
    }

    /// Put `solid` on its cells. Where something else stands as well, the
    /// older one has the cell.
    fn block(&mut self, solid: &Solid) {
        let &(id, x, z, _) = solid;
        let id = u32::try_from(id.0).ok().and_then(NonZeroU32::new);
        let id = id.expect("ids are counted up from 1");
        self.make_room(((x.abs().max(z.abs()) + blocks_to(solid)) * GRID_STEPS as f32).ceil());
        for cell in blocked_by(solid) {
            let Some(at) = self.index(cell) else {
                continue;
            };
            if self.ids[at].is_none_or(|other| id < other) {
                self.ids[at] = Some(id);
            }
        }
    }

    /// Have the array go at least `reach` cells out, though no further than
    /// a search does. It at least doubles, so that it is seldom laid out
    /// anew.
    fn make_room(&mut self, reach: f32) {
        let reach = (reach as i32).min(FURTHEST_OUT);
        if reach <= self.reach {
            return;
        }
        let reach = reach.max(2 * self.reach).clamp(64, FURTHEST_OUT);
        let mut wider = Self {
            reach,
            ids: vec![None; (2 * reach as usize + 1).pow(2)],
        };
        let side = 2 * self.reach as usize + 1;
        for (row, z) in self.ids.chunks_exact(side).zip(-self.reach..) {
            let from = wider.index((-self.reach, z)).expect("it is wider");
            wider.ids[from..from + side].copy_from_slice(row);
        }
        *self = wider;
    }
}

/// No map goes further out from its middle than this, in cells. In a save
/// somebody has been at, something may stand further out. Nobody gets there.
const FURTHEST_OUT: i32 = 1023;

/// More solid things than this gone in one tick, as when a player is beaten,
/// have everything put down on the cells again ([`Blocked::change`]).
const MANY_GONE: usize = 32;

/// Those of `these` that are not among `those`, both in id order.
fn missing(these: &[Solid], those: &[Solid]) -> Vec<Solid> {
    let mut those = those.iter().peekable();
    let mut missing = these.to_vec();
    missing.retain(|solid| {
        while those.next_if(|other| other.0 < solid.0).is_some() {}
        those.peek() != Some(&solid)
    });
    missing
}

/// How far from the middle of its square something solid blocks cells: a
/// walker's room past the edge.
fn blocks_to(solid: &Solid) -> f32 {
    solid.3 + UNIT_RADIUS
}

/// The cells `solid` blocks: those with their centre in its square or less
/// than a walker's room from it.
fn blocked_by(solid: &Solid) -> impl Iterator<Item = Cell> {
    let &(_, x, z, _) = solid;
    let reach = blocks_to(solid);
    let steps = GRID_STEPS as f32;
    let span = |at: f32| {
        let (lo, hi) = (
            ((at - reach) * steps).floor(),
            ((at + reach) * steps).ceil(),
        );
        lo as i32..=hi as i32
    };
    let columns = span(x);
    span(z)
        .flat_map(move |cz| columns.clone().map(move |cx| (cx, cz)))
        .filter(move |&cell| {
            let (px, pz) = cell_centre(cell);
            (px - x).abs() < reach && (pz - z).abs() < reach
        })
}

/// Whether two solid things may block the same cell.
fn touch(a: &Solid, b: &Solid) -> bool {
    let reach = blocks_to(a) + blocks_to(b);
    (a.1 - b.1).abs() < reach && (a.2 - b.2).abs() < reach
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
    /// Whose unit it is: their gates let it through.
    pub player: Option<PlayerId>,
}

impl Walker {
    pub fn new(obstacles: &Obstacles, own: Option<EntityId>, x: f32, z: f32) -> Self {
        Self {
            own,
            inside: obstacles.building_at(cell_of(x, z)),
            escape: None,
            domain: Domain::Land,
            player: None,
        }
    }

    /// The same walker, going where `domain` allows.
    pub fn on(self, domain: Domain) -> Self {
        Self { domain, ..self }
    }

    /// The same walker, one of `player`'s units.
    pub fn of(self, player: PlayerId) -> Self {
        Self {
            player: Some(player),
            ..self
        }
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
/// peak, or one it passes (its own gate among them), or one it may push
/// past while escaping.
fn unobstructed(obstacles: &Obstacles, walker: &Walker, cell: Cell) -> bool {
    walker.escapes(cell)
        || obstacles.building_at(cell).is_none_or(|building| {
            walker.passes(building) || obstacles.opens_for(building, walker.player)
        })
}

/// Whether `walker` may stand on `cell`: its centre is on terrain it can
/// cross and nothing solid is in the way.
pub fn cell_free(map: &GameMap, obstacles: &Obstacles, walker: &Walker, cell: Cell) -> bool {
    let (x, z) = cell_centre(cell);
    walker.domain.allows(map, x, z) && unobstructed(obstacles, walker, cell)
}

/// Set in what [`terrain_at`] says of every cell, to tell it from nothing.
const LOOKED_AT: u8 = 1;
/// Set for a cell on the map, and for one on land.
const ON_MAP: u8 = 2;
const ON_LAND: u8 = 4;
/// Set for a cell that touches a tile that isn't land, and one that isn't
/// water (off the map is neither).
const BY_WATER: u8 = 8;
const BY_LAND: u8 = 16;

/// What the map has at `cell`: under its centre, and on every tile that
/// touches it. The centre can be on the line between two tiles, or where
/// four meet.
fn terrain_at(map: &GameMap, cell: Cell) -> u8 {
    let mut found = LOOKED_AT;
    let (x, z) = cell_centre(cell);
    if map.on_map(x, z) {
        found |= ON_MAP;
    }
    if map.is_land(x, z) {
        found |= ON_LAND;
    }
    let touched = |at: i32| at.div_euclid(GRID_STEPS)..=(at + 1).div_euclid(GRID_STEPS);
    for z in touched(cell.1) {
        for x in touched(cell.0) {
            let land = map.terrain(x, z) == shared::Terrain::Land;
            if !land {
                found |= BY_WATER;
            }
            if land || !map.on_map(x as f32, z as f32) {
                found |= BY_LAND;
            }
        }
    }
    found
}

/// Whether a walker of `domain` may go on a cell with this terrain
/// ([`terrain_at`]), and whether it is at the water's edge for it (or the
/// shore's, for a ship): it touches a tile the walker may not go on.
///
/// A unit may stand at the edge, but a path that runs through has no room at
/// all on that side. The least nudge from another unit puts its next step in
/// the water. Paths keep off such cells as they do off the ones round a
/// building ([`AT_THE_EDGE`], [`smooth`]). Every way from tile to tile leads
/// through cells that are not at the edge, so that closes none.
fn goes_on(terrain: u8, domain: Domain) -> (bool, bool) {
    let is = |what: u8| terrain & what != 0;
    match domain {
        Domain::Land => (is(ON_LAND), is(BY_WATER)),
        Domain::Sea => (is(ON_MAP) && !is(ON_LAND), is(BY_LAND)),
        Domain::Amphibious | Domain::Air => (is(ON_MAP), false),
    }
}

/// Whether `cell` is at the water's edge for a walker of `domain`: see
/// [`goes_on`].
fn at_the_edge(map: &GameMap, domain: Domain, cell: Cell) -> bool {
    goes_on(terrain_at(map, cell), domain).1
}

/// The cell a unit standing at (x, z) sets out from: the one it is in, or,
/// where that is at the water's edge, the middle of the tile it stands on.
/// The centre of a cell at the edge can be in the water, or on a tile the
/// unit gets to only by going round; the middle of its own tile is always
/// a straight step away.
fn setting_out(map: &GameMap, obstacles: &Obstacles, walker: &Walker, x: f32, z: f32) -> Cell {
    let cell = cell_of(x, z);
    if at_the_edge(map, walker.domain, cell) {
        let middle = |at: f32| (at + 0.5).floor() as i32 * GRID_STEPS;
        let middle = (middle(x), middle(z));
        if cell_free(map, obstacles, walker, middle) {
            return middle;
        }
    }
    cell
}

/// Whether `walker` may stand at (x, z): the point itself is on terrain it
/// can cross (its cell's centre may lie just over the shoreline) and nothing
/// solid is in the way.
pub fn point_free(map: &GameMap, obstacles: &Obstacles, walker: &Walker, x: f32, z: f32) -> bool {
    walker.domain.allows(map, x, z) && unobstructed(obstacles, walker, cell_of(x, z))
}

/// Whether `walker` may step directly from `(from_x, from_z)` to
/// `(to_x, to_z)`: the destination point is free, and the step does not
/// squeeze diagonally between two blocked cells that touch only at a corner
/// (such as two corner-touching curved wall pieces).
pub fn step_free(
    map: &GameMap,
    obstacles: &Obstacles,
    walker: &Walker,
    from_x: f32,
    from_z: f32,
    to_x: f32,
    to_z: f32,
) -> bool {
    if !point_free(map, obstacles, walker, to_x, to_z) {
        return false;
    }
    let c0 = cell_of(from_x, from_z);
    let c1 = cell_of(to_x, to_z);
    if c0 == c1 {
        return true;
    }
    let dx = (c1.0 - c0.0).abs();
    let dz = (c1.1 - c0.1).abs();
    if dx <= 1 && dz <= 1 {
        if dx == 1
            && dz == 1
            && !unobstructed(obstacles, walker, (c1.0, c0.1))
            && !unobstructed(obstacles, walker, (c0.0, c1.1))
        {
            return false;
        }
        return true;
    }
    let steps = dx.max(dz) * 2;
    let mut prev = c0;
    for s in 1..=steps {
        let t = s as f32 / steps as f32;
        let cur = cell_of(from_x + (to_x - from_x) * t, from_z + (to_z - from_z) * t);
        if cur == prev {
            continue;
        }
        if cur.0 != prev.0
            && cur.1 != prev.1
            && !unobstructed(obstacles, walker, (cur.0, prev.1))
            && !unobstructed(obstacles, walker, (prev.0, cur.1))
        {
            return false;
        }
        prev = cur;
    }
    true
}

/// Keep [`Obstacles`] in step with the buildings, trees and mountains on
/// the map.
#[allow(clippy::type_complexity)]
pub fn obstacle_system(
    mut obstacles: ResMut<Obstacles>,
    nodes: Res<MapNodes>,
    buildings: Query<(&SimEntity, &SimPosition, &Building, &Owner)>,
    // New ones, and those that have changed hands.
    changed: Query<
        (),
        (
            With<Building>,
            Or<(Changed<Building>, Changed<SimPosition>, Changed<Owner>)>,
        ),
    >,
    // How many there were. With none of them new, it tells whether any have
    // gone.
    mut were: Local<usize>,
) {
    if nodes.is_changed() {
        // Fish sites are not solid.
        let solid = nodes
            .all()
            .iter()
            .filter(|node| node.resource.solid_half() > 0.0);
        let solid = solid.map(|node| {
            let [x, _, z] = node.position;
            (node.id, x, z, node.resource.solid_half())
        });
        obstacles.set_nodes(solid.collect());
    }
    let are = buildings.iter().len();
    if std::mem::replace(&mut *were, are) == are && changed.is_empty() {
        return;
    }
    let gates = buildings
        .iter()
        .filter(|(.., b, _)| b.building_type == BuildingType::Gate)
        .map(|(sim, .., owner)| (sim.id, owner.player_id));
    obstacles.set_gates(gates.collect());
    let mut solid: Vec<Solid> = buildings
        .iter()
        .filter(|(_, _, b, _)| b.building_type != BuildingType::Farm)
        .map(|(sim, pos, b, _)| (sim.id, pos.x, pos.z, b.footprint as f32 / 2.0))
        .collect();
    solid.sort_unstable_by_key(|solid| solid.0);
    obstacles.set(solid);
}

/// How much searching for paths each player's units have had lately, in
/// cells expanded or whatever else takes as long.
///
/// A search that cannot reach its goal expands [`MAX_EXPANSIONS`] cells, and
/// an order is a few bytes: a player who sent every unit somewhere out of
/// reach again and again had the sim searching for longer than a tick lasts,
/// and the match fell behind for everyone in it. So each player's units get
/// only so much. What they are behind by falls by [`WORK_PER_TICK`] a tick,
/// and while it stands at [`WORK_AT_ONCE`] or more, or they have had
/// [`WORK_IN_A_TICK`] this tick, their units that need a path wait for one
/// ([`PathDue`]). One that waits keeps to the path it has while that still
/// leads to about where it is sent now ([`leads_to`]), so an army ordered on
/// over and over walks on. Otherwise it heads straight for where it was sent
/// and stands at whatever is in its way (`movement_system`), so an army sent
/// a long way all sets off together, and each unit turns on to its own path
/// as it gets it. Another player's units are planned as ever.
///
/// Of a player's units, the one that has waited longest goes first, so none
/// waits for ever behind others that keep asking. And one whose last search
/// fell short of its goal ([`Unreached`]) goes after the rest and is planned
/// only while the player is less than [`WORK_FOR_UNREACHED`] behind:
/// soldiers who keep making for an enemy behind a wall, each search going
/// the whole way, cannot hold up the citizens and the orders the player
/// gives meanwhile.
///
/// An exploring scout's next stretch is a search over the map as well
/// (`scouting::explore_system`), and comes out of the same: it is planned
/// only while the player is under [`WORK_FOR_UNREACHED`], and the scout
/// waits where it is otherwise.
///
/// It decides which tick a unit sets off, so it is part of the match's
/// state: saved, and in the state hash.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct PathWork {
    behind: BTreeMap<PlayerId, u32>,
}

impl PathWork {
    /// A tick has passed.
    fn ease(&mut self) {
        self.behind.retain(|_, behind| {
            *behind = behind.saturating_sub(WORK_PER_TICK);
            *behind > 0
        });
    }

    /// Whether `player`'s units may have another path planned now: for a
    /// unit whose last search fell short (`unreached`) or for any other.
    pub(crate) fn has_room(&self, player: PlayerId, unreached: bool) -> bool {
        let most = if unreached {
            WORK_FOR_UNREACHED
        } else {
            WORK_AT_ONCE
        };
        self.behind.get(&player).is_none_or(|&b| b < most)
    }

    /// A path was planned for one of `player`'s units, and its searches
    /// expanded `cells`. Returns what that cost.
    pub(crate) fn spend(&mut self, player: PlayerId, cells: usize) -> u32 {
        let cost = WORK_TO_PLAN.saturating_add(u32::try_from(cells).unwrap_or(u32::MAX));
        let behind = self.behind.entry(player).or_default();
        *behind = behind.saturating_add(cost);
        cost
    }

    /// What each player's units are behind by, in player order, for a saved
    /// match and for the state hash.
    pub fn saved(&self) -> Vec<(PlayerId, u32)> {
        self.behind.iter().map(|(&p, &b)| (p, b)).collect()
    }

    /// As [`Self::saved`] gave it.
    pub fn restored(saved: &[(PlayerId, u32)]) -> Self {
        Self {
            behind: saved.iter().copied().filter(|&(_, b)| b > 0).collect(),
        }
    }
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
        // A formation's spot moves with the destination.
        Option<&'static mut Facing>,
        // Their own gates let them through.
        Option<&'static Owner>,
        // Whose turn comes first, and who has waited for one.
        &'static SimEntity,
        Option<&'static PathDue>,
        Has<Unreached>,
        Option<&'static mut Velocity>,
        Option<&'static Path>,
    ),
    Or<(Changed<MoveTarget>, With<Repath>, With<PathDue>)>,
>;

/// Whether `path` still takes a unit at `from` most of the way to `to`: it
/// ends less than half as far from there as the unit is now.
fn leads_to(path: &Path, from: (f32, f32), to: (f32, f32)) -> bool {
    path.waypoints.last().is_some_and(|&(x, z)| {
        let left = shared::distance(x, z, to.0, to.1);
        2.0 * left < shared::distance(from.0, from.1, to.0, to.1)
    })
}

/// Plan a path for every unit whose target changed or whose path is blocked.
///
/// A destination inside a building moves to the nearest free cell (and so
/// does a citizen's goal, if that was the destination). One a unit on foot
/// cannot walk to because water lies between (another island, the open sea)
/// is known from the map, without a search: the unit is planned to the last
/// of its own land on the line there (`last_of_own_land`) and stops at the
/// water. One out of reach for another reason (behind a wall) gets a path to
/// the nearest point the unit can reach. If no path is found, a new order
/// walks straight (and stops at whatever is in the way), while a unit whose
/// path became blocked stops.
///
/// A player's units get only so much searching ([`PathWork`]). Past that, a
/// unit waits its turn ([`PathDue`]), on its last path or heading straight
/// for where it was sent meanwhile.
#[allow(clippy::too_many_arguments)]
pub fn pathfinding_system(
    mut commands: Commands,
    map: Res<WorldMap>,
    obstacles: Res<Obstacles>,
    roads: Res<Roads>,
    mut units: PathQuery,
    mut work: ResMut<PathWork>,
    // Told to stop while it waited.
    stopped: Query<Entity, (With<PathDue>, Without<MoveTarget>)>,
    tick: Res<crate::TickScheduler>,
    ticks: bevy_ecs::system::SystemChangeTick,
    mut noticed: ResMut<crate::save::Noticed>,
    // Derived from the map alone, so not part of the state.
    mut regions: Local<Option<(u64, LandRegions)>>,
) {
    // A destination that changes after this waits for the next tick: a
    // saved match keeps which.
    noticed.targets = Some(ticks.this_run());
    let digest = map.0.terrain_digest();
    if regions.as_ref().is_none_or(|(d, _)| *d != digest) {
        *regions = Some((digest, map.0.land_regions()));
    }
    let regions = regions.as_ref().map(|(_, regions)| regions);
    // Every way round the water is found again each tick (see `coasts`).
    SCRATCH.with_borrow_mut(|scratch| scratch.coasts.forget());
    work.ease();
    for entity in &stopped {
        commands.entity(entity).remove::<PathDue>();
    }
    let now = tick.tick();
    // Whose turn comes when: units whose last search fell short after the
    // rest, then the longest wait first, then the lowest id. Never the order
    // the world keeps the units in, which a match carried on from a save
    // does not share with the one saved.
    let mut turns: Vec<(bool, u64, EntityId, Entity)> = units
        .iter()
        .map(|row| (row.10, row.9.map_or(now, |due| due.since), row.8.id, row.0))
        .collect();
    turns.sort_unstable_by_key(|&(unreached, since, id, _)| (unreached, since, id));
    // What each player's units have had this tick.
    let mut had: BTreeMap<PlayerId, u32> = BTreeMap::new();
    for (.., entity) in turns {
        let Ok((
            entity,
            pos,
            mut target,
            mut task,
            repath,
            mobility,
            mut facing,
            owner,
            _,
            due,
            unreached,
            velocity,
            path,
        )) = units.get_mut(entity)
        else {
            continue;
        };
        let player = owner.map(|owner| owner.player_id);
        let waits = player.is_some_and(|player| {
            had.get(&player).is_some_and(|&had| had >= WORK_IN_A_TICK)
                || !work.has_room(player, unreached)
        });
        if waits {
            if due.is_none() {
                commands.entity(entity).insert(PathDue { since: now });
            }
            // Its last path may still do. If not, it was to somewhere else,
            // or ran into something (and `Repath` stays, for when its turn
            // comes).
            let (from, to) = ((pos.x, pos.z), (target.x, target.z));
            let keeps = repath.is_none() && path.is_some_and(|path| leads_to(path, from, to));
            if !keeps && (due.is_none() || path.is_some()) {
                commands.entity(entity).remove::<Path>();
                if let Some(mut velocity) = velocity {
                    *velocity = Velocity::zero();
                }
            }
            continue;
        }
        if due.is_some() {
            commands.entity(entity).remove::<PathDue>();
        }
        let own = task.as_ref().and_then(|t| t.building());
        let domain = mobility.map_or(Domain::Land, |m| m.0);
        let mut walker = Walker::new(&obstacles, own, pos.x, pos.z).on(domain);
        if let Some(owner) = owner {
            walker = walker.of(owner.player_id);
        }
        if repath.is_some() {
            commands.entity(entity).remove::<Repath>();
        }
        let start = setting_out(&map.0, &obstacles, &walker, pos.x, pos.z);
        let goal = cell_of(target.x, target.z);
        // Move the destination (and a citizen's goal, if that was it, or a
        // formation's spot, so the unit still turns to face its way once
        // there). Not a new order, so no change is flagged: that would plan
        // again, and send a citizen off again.
        let mut retarget = |cell: Cell| {
            let (x, z) = cell_centre(cell);
            if let Some(task) = task.as_mut() {
                let task = task.bypass_change_detection();
                if task.goal == (target.x, target.z) {
                    task.goal = (x, z);
                }
            }
            if let Some(facing) = facing.as_mut() {
                if facing.spot == (target.x, target.z) {
                    facing.spot = (x, z);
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
        // Somewhere no walk over land gets to: another island, or out at
        // sea. Only a unit that cannot cross (domain land: no dockyard)
        // is spared the search. One that can row is planned across. A
        // search would go the whole way to learn what the map already
        // says, so the unit that cannot cross is planned to the last of
        // its own land on the line to where it was sent. From there it
        // heads on for the destination and stops at the water.
        let aim = regions
            .filter(|_| domain == Domain::Land)
            .and_then(|regions| last_of_own_land(&map.0, &obstacles, &walker, regions, start, goal))
            .unwrap_or(goal);
        let (mut found, mut cells, shut_in) =
            find_path_counting(&map.0, &obstacles, &roads, &walker, start, aim);
        // Nowhere to go, or not all the way: if that is because the unit is
        // shut in where it stands, let it push past what is around it. The
        // destination was settled above by the usual rules, so it never
        // comes to rest on something solid.
        let reaches = |cells: &Option<Vec<Cell>>| {
            cells
                .as_ref()
                .is_some_and(|cells| cells.last() == Some(&aim))
        };
        let shut_in = || shut_in.unwrap_or_else(|| hemmed_in(&map.0, &obstacles, &walker, start));
        if !reaches(&found) && shut_in() {
            walker.escape = Some(start);
            let again = find_path_counting(&map.0, &obstacles, &roads, &walker, start, aim);
            found = again.0;
            cells += again.1;
        }
        // Whether this search got there decides how soon the unit's next
        // one is planned.
        match (reaches(&found), unreached) {
            (false, false) => {
                commands.entity(entity).insert(Unreached);
            }
            (true, true) => {
                commands.entity(entity).remove::<Unreached>();
            }
            _ => {}
        }
        if let Some(way) = found.as_mut() {
            // Not the middle of the cell it stands in, so it walks there
            // first.
            if start != cell_of(pos.x, pos.z) && way.first() != Some(&start) {
                way.insert(0, start);
            }
            // Between the water and a building there can be no straight step
            // even to the next cell. Then no path helps, and planning one
            // after another would never end.
            if repath.is_some() && !dry(&map.0, domain, (pos.x, pos.z), cell_centre(way[0])) {
                found = None;
            }
        }
        match found {
            Some(way) => {
                let reaches = way.last() == Some(&goal);
                let (mut waypoints, looks) = if repath.is_some() {
                    // The last path ran into something: other units pushed
                    // this one off its line, or a building went up on it.
                    // It can be standing where no straight line is clear, so
                    // this time it goes to the centre of the next cell
                    // first, which always is from anywhere in its own cell,
                    // and the rest is smoothed from there.
                    let first = cell_centre(way[0]);
                    let (mut waypoints, looks) =
                        smooth(&map.0, &obstacles, &roads, &walker, first, &way[1..]);
                    waypoints.insert(0, first);
                    (waypoints, looks)
                } else {
                    smooth(&map.0, &obstacles, &roads, &walker, (pos.x, pos.z), &way)
                };
                cells += looks.div_ceil(LOOKS_TO_A_CELL);
                // The last cell is the target's own, so the path ends with
                // the exact target: as long as a unit has a waypoint, it is
                // on a way that gets somewhere (`movement_system`). Out of
                // reach, the path ends as near as it gets, and the unit then
                // heads straight for the target until water or a building
                // stops it (a citizen whose job is out of reach then goes
                // idle). The target itself is left alone: moving it to where
                // the path ends would let a citizen "arrive" at a job across
                // the sea. (A cell can be on land and the target a hair
                // over its edge: that is out of reach too.)
                let reaches = reaches && domain.allows(&map.0, target.x, target.z);
                if let Some(last) = waypoints.last_mut().filter(|_| reaches) {
                    *last = (target.x, target.z);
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
        if let Some(player) = player {
            *had.entry(player).or_default() += work.spend(player, cells);
        }
    }
}

/// Whether a unit of `domain` can step straight from `a` to `b`, less than a
/// couple of tiles off, with nothing it can't cross between. Looked at
/// closer than [`clear_line`] does.
fn dry(map: &GameMap, domain: Domain, a: (f32, f32), b: (f32, f32)) -> bool {
    const LOOKS: i32 = 64;
    (1..=LOOKS).all(|look| {
        let (x, z) = line_point(a, b, LOOKS, look);
        domain.allows(map, x, z)
    })
}

/// Where a unit that walks on dry land is planned to when `goal` is not on
/// the land it stands on (another island, or water): the cell of its own
/// land that is farthest along the straight line from `start` to `goal`.
///
/// `None` when `goal` is on the same stretch of land as `start`, which is
/// the usual search's to plan, or when there is nowhere to stand at that
/// last cell or near it. A building can still stand between the unit and
/// the cell given; the search finds that out as it does for any goal.
///
/// The line is stepped in whole cells, so it is the same on every machine.
fn last_of_own_land(
    map: &GameMap,
    obstacles: &Obstacles,
    walker: &Walker,
    regions: &LandRegions,
    start: Cell,
    goal: Cell,
) -> Option<Cell> {
    let region = |cell: Cell| {
        let (x, z) = cell_centre(cell);
        regions.at(x, z)
    };
    let own = region(start)?;
    if region(goal) == Some(own) {
        return None;
    }
    // From the goal back to the start, two looks to a cell of the longer
    // side, so no cell the line crosses is stepped over.
    let (dx, dz) = (
        i64::from(start.0) - i64::from(goal.0),
        i64::from(start.1) - i64::from(goal.1),
    );
    let looks = 2 * dx.abs().max(dz.abs());
    let along = |from: i32, by: i64, look: i64| {
        // `by * look / looks`, to the nearest whole cell.
        let moved = (2 * by * look + looks).div_euclid(2 * looks);
        i32::try_from(i64::from(from) + moved).unwrap_or(from)
    };
    let last = (1..=looks)
        .map(|look| (along(goal.0, dx, look), along(goal.1, dz, look)))
        .find(|&cell| region(cell) == Some(own))?;
    if cell_free(map, obstacles, walker, last) {
        return Some(last);
    }
    nearest_free_cell(map, obstacles, walker, last).filter(|&cell| region(cell) == Some(own))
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

/// The tile a cell belongs to: the one under its centre.
fn tile_of(cell: Cell) -> (i32, i32) {
    // A centre on the line between two tiles is on the higher one.
    let tile = |at: i32| (at + 1).div_euclid(GRID_STEPS);
    (tile(cell.0), tile(cell.1))
}

/// Whether the tile under `cell`'s centre is road.
fn on_road(roads: &Roads, cell: Cell) -> bool {
    let (x, z) = tile_of(cell);
    roads.network().is_road(x, z)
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

    /// Steps (eight ways) to the nearest cell inside from the cell of
    /// `other` that has the most.
    fn furthest(self, other: CellBox) -> u32 {
        let dx = (self.x0 - other.x0).max(other.x1 - self.x1).max(0);
        let dz = (self.z0 - other.z0).max(other.z1 - self.z1).max(0);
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
///
/// Which box has the fewest steps is asked for thousands of cells, and
/// there are up to [`REACH_BOXES`]. So the map is divided into squares, and
/// from anywhere in one only a box or two can have the fewest.
struct Estimate<'a> {
    goal: Cell,
    reach: &'a RoadReach,
    /// Per box: the fewest off-road steps from a road in it to the goal.
    to_goal: Vec<u32>,
    /// How many squares there are along each axis, and the lowest cell of
    /// the first.
    squares: usize,
    lo: i32,
    /// Per square: the boxes that have the fewest steps from some cell in
    /// it, a bit each, or 0 while nobody has asked.
    near: Vec<u32>,
}

/// How many cells wide the squares of [`Estimate::near`] are.
const SQUARE: i32 = 16;
/// Boxes are told apart by the bits of a `u32`.
const _: () = assert!(REACH_BOXES <= u32::BITS as usize);

impl<'a> Estimate<'a> {
    fn new(reach: &'a RoadReach, map: &GameMap, goal: Cell) -> Self {
        let n = reach.boxes.len();
        let to_goal = (0..n)
            .map(|a| {
                (0..n)
                    .map(|b| reach.chain[a * n + b] + reach.boxes[b].steps_from(goal))
                    .min()
                    .unwrap_or(u32::MAX)
            })
            .collect();
        let lo = -edge_of(map);
        let squares = if n == 0 {
            0
        } else {
            (-2 * lo / SQUARE + 1) as usize
        };
        Self {
            goal,
            reach,
            to_goal,
            squares,
            lo,
            near: vec![0; squares * squares],
        }
    }

    /// What is left of the walk at `cell`.
    fn from(&mut self, cell: Cell) -> u32 {
        let off_road = octile(cell, self.goal, STRAIGHT, DIAGONAL);
        if self.near.is_empty() {
            return off_road;
        }
        // Below the first square it wraps round to one far past the last.
        let square = |at: i32| (at.wrapping_sub(self.lo) as u32 / SQUARE as u32) as usize;
        let square = (square(cell.0), square(cell.1));
        let mut near = if square.0 < self.squares && square.1 < self.squares {
            let at = square.0 * self.squares + square.1;
            if self.near[at] == 0 {
                self.near[at] = self.near_square(square);
            }
            self.near[at]
        } else {
            // Off the map, as beside a goal at its edge: any of them can.
            u32::MAX >> (u32::BITS as usize - self.to_goal.len())
        };
        let mut fewest = u32::MAX;
        while near != 0 {
            let which = near.trailing_zeros() as usize;
            let steps = self.reach.boxes[which].steps_from(cell);
            fewest = fewest.min(steps.saturating_sub(1) + self.to_goal[which]);
            near &= near - 1;
        }
        let on_road = octile(cell, self.goal, ROAD_STRAIGHT, ROAD_DIAGONAL);
        off_road.min(on_road.saturating_add(fewest.saturating_mul(OFF_ROAD_EXTRA)))
    }

    /// The boxes that can have the fewest steps from a cell in `square`:
    /// those that have no more at their nearest than some other has at its
    /// furthest.
    fn near_square(&self, square: (usize, usize)) -> u32 {
        let first = |at: usize| self.lo + at as i32 * SQUARE;
        let square = CellBox {
            x0: first(square.0),
            z0: first(square.1),
            x1: first(square.0) + SQUARE - 1,
            z1: first(square.1) + SQUARE - 1,
        };
        let steps = |far: fn(CellBox, CellBox) -> u32, which: usize| {
            let steps = far(self.reach.boxes[which], square);
            steps.saturating_sub(1) + self.to_goal[which]
        };
        let boxes = 0..self.reach.boxes.len();
        let most = boxes.clone().map(|b| steps(CellBox::furthest, b)).min();
        boxes
            .filter(|&b| Some(steps(CellBox::gap, b)) <= most)
            .fold(0, |near, b| near | 1 << b)
    }
}

/// What a step onto a cell at the water's edge costs on top: enough for a
/// path to step a tile further inland, and not so much that it can't end
/// there, or pass between the water and a building where that is the way.
const AT_THE_EDGE: u32 = 2 * STRAIGHT;

/// What a walker finds on a cell ([`Known::standing`]): nothing in the way.
const FREE: u8 = 1;
/// It may not stand there.
const BLOCKED: u8 = 2;
/// It may, at the water's edge ([`goes_on`]).
const EDGE: u8 = 3;
/// Which step led to a cell that none did ([`Known::step`]).
const NO_STEP: u8 = STEPS.len() as u8;

/// What a search knows of one cell. All in one place: a step asks for most
/// of it, and the next is likely to a cell close by.
#[derive(Clone, Copy, Default)]
struct Known {
    /// The search it is from. What an earlier one knew counts for nothing.
    search: u32,
    /// The cheapest cost found to the cell, `u32::MAX` if none yet.
    cost: u32,
    /// What the estimate says is left of the walk there, once a way to the
    /// cell is found.
    left: u32,
    /// The step that leads to it: its place in [`STEPS`], or [`NO_STEP`].
    step: u8,
    /// Whether the walker may stand on it: [`FREE`], [`EDGE`] or
    /// [`BLOCKED`].
    standing: u8,
    /// Whether it is road, if the walker may stand on it.
    road: bool,
    /// What the map has there, as [`terrain_at`] says, or 0 where no search
    /// has asked yet. This stays true from one search to the next, for as
    /// long as the map is the same one.
    terrain: u8,
}

/// What a search is given of the world: the map, what stands on it, its
/// roads, and who walks.
type World<'a> = (&'a GameMap, &'a Obstacles, &'a Roads, &'a Walker);

/// What one A* search knows of each cell, in an array over the whole map,
/// kept from one search to the next so that a search allocates little and
/// looks nothing up in a hash map (see [`find_path`]).
///
/// An entry belongs to the search that last stamped it; any other is stale
/// and is reset the first time the search looks at it, so beginning a search
/// costs nothing however many cells the last one reached. Nothing in here
/// outlives a search in any way that matters: what a search finds depends
/// only on what it is given.
#[derive(Default)]
struct Scratch {
    /// The lowest cell the array covers on either axis.
    lo: i32,
    /// How many cells it covers along each axis.
    side: usize,
    /// The current search.
    search: u32,
    /// What it knows of each cell, by x, then z: the order in which cells
    /// are taken that are otherwise alike.
    known: Vec<Known>,
    /// The map the entries say the terrain of: its digest.
    map: Option<u64>,
    /// Cells to expand, by what the whole walk is estimated to cost, then
    /// what is left of it, then the cell, all in one number ([`queued`]).
    open: Queue,
    /// How many cells it had found a way to when it gave up on its goal, the
    /// start among them, or 0.
    reached: usize,
    /// The ways round the water worked out this tick. (These do outlive a
    /// search, but not a tick: see [`coasts`].)
    coasts: coasts::Coasts,
}

/// Numbers waiting for their turn, the least first. A heap in which each has
/// up to four below it that are no less. Half as many steps lead down it as
/// down one with two below each ([`std::collections::BinaryHeap`]), and the
/// four lie side by side in memory.
#[derive(Default)]
struct Queue(Vec<u64>);

impl Queue {
    fn first(&self) -> Option<u64> {
        self.0.first().copied()
    }

    fn push(&mut self, key: u64) {
        let mut at = self.0.len();
        self.0.push(key);
        // Those above it that are larger come down.
        while at > 0 {
            let above = (at - 1) / 4;
            if self.0[above] <= key {
                break;
            }
            self.0[at] = self.0[above];
            at = above;
        }
        self.0[at] = key;
    }

    /// Take the first out, and put `key` in.
    fn replace_first(&mut self, key: u64) {
        let keys = &mut self.0[..];
        let mut at = 0;
        loop {
            let below = 4 * at + 1;
            // The least of those below.
            let (which, least) = if let Some(&[a, b, c, d]) = keys.get(below..below + 4) {
                let left = if b < a { (1, b) } else { (0, a) };
                let right = if d < c { (3, d) } else { (2, c) };
                if right.1 < left.1 {
                    right
                } else {
                    left
                }
            } else {
                let last = keys.get(below..).unwrap_or_default();
                let least = last.iter().copied().enumerate().min_by_key(|&(_, key)| key);
                least.unwrap_or((0, u64::MAX))
            };
            if least >= key {
                break;
            }
            // It comes up.
            keys[at] = least;
            at = below + which;
        }
        keys[at] = key;
    }

    fn pop_first(&mut self) {
        let last = self.0.pop();
        if let Some(last) = last.filter(|_| !self.0.is_empty()) {
            self.replace_first(last);
        }
    }
}

/// How far from the middle of `map` the arrays over its cells go: a margin
/// of two tiles round it. A cell off the map is never free, so every
/// neighbour of a free one is covered.
fn edge_of(map: &GameMap) -> i32 {
    (map.half() + 2) * GRID_STEPS
}

/// How many bits of a number in the queue tell where a cell is on each axis,
/// and how many what is left of the walk ([`queued`]).
const PLACE_BITS: u32 = 11;
const LEFT_BITS: u32 = 20;
/// A goal further than this from the middle of the map on either axis, in
/// cells, is taken to be this far, or what is left of the walk would have no
/// room there. Only a save somebody has been at has one.
const FURTHEST_GOAL: i32 = 20_000;
/// The rest is for the total. No walk comes to more: it has a step for every
/// cell expanded at most, none dearer than diagonally onto the water's edge.
const _: () = {
    let straight = (FURTHEST_OUT + FURTHEST_GOAL) as u32 * DIAGONAL;
    let round = coasts::FURTHEST;
    let left = if straight > round { straight } else { round };
    let walked = (MAX_EXPANSIONS as u32 + 1) * (DIAGONAL + AT_THE_EDGE);
    let total = walked + left * LONG_WALK_WEIGHT / 100;
    assert!(2 * FURTHEST_OUT < 1 << PLACE_BITS);
    assert!(left >> LEFT_BITS == 0);
    assert!(total >> (u64::BITS - LEFT_BITS - 2 * PLACE_BITS) == 0);
};

/// What A* queues a cell by: the `total` cost of a walk through it, then
/// what is `left` of that, then where it is in the array over the map. One
/// number is quicker to compare than four, and a search spends much of its
/// time keeping the queue in order.
fn queued(total: u32, left: u32, (x, z): (i32, i32)) -> u64 {
    u64::from(total) << (LEFT_BITS + 2 * PLACE_BITS)
        | u64::from(left) << (2 * PLACE_BITS)
        | (x as u64) << PLACE_BITS
        | z as u64
}

/// What [`queued`] put into one number.
fn unqueued(key: u64) -> (u32, u32, (i32, i32)) {
    let bits = |from: u32, many: u32| (key >> from & ((1 << many) - 1)) as u32;
    (
        (key >> (LEFT_BITS + 2 * PLACE_BITS)) as u32,
        bits(2 * PLACE_BITS, LEFT_BITS),
        (
            bits(PLACE_BITS, PLACE_BITS) as i32,
            bits(0, PLACE_BITS) as i32,
        ),
    )
}

thread_local! {
    static SCRATCH: std::cell::RefCell<Scratch> = std::cell::RefCell::new(Scratch::default());
}

impl Scratch {
    /// Get ready for a search on `map`: an array over every cell of it, with
    /// a margin round it ([`edge_of`]).
    fn begin(&mut self, map: &GameMap) {
        let lo = -edge_of(map);
        if lo != self.lo || self.map != Some(map.terrain_digest()) {
            self.lo = lo;
            self.side = (-2 * lo + 1) as usize;
            assert!(-lo <= FURTHEST_OUT, "the map is too wide");
            self.map = Some(map.terrain_digest());
            self.known.clear();
            let cells = self.side * self.side;
            self.known.resize(cells, Known::default());
            self.search = 0;
        }
        self.search = self.search.wrapping_add(1);
        if self.search == 0 {
            // Wrapped: stamps from long ago would look current.
            self.known.fill(Known::default());
            self.search = 1;
        }
        self.open.0.clear();
        self.reached = 0;
    }

    /// Whether the walker is shut in where the search that has just ended
    /// began, as [`hemmed_in`] has it, if that is known: it goes by the same
    /// steps. A search that has come to many cells says no, and one that has
    /// run out of cells before says yes.
    fn hemmed_in(&self) -> Option<bool> {
        if self.reached >= CLOSED_SPACE_CELLS {
            return Some(false);
        }
        (self.reached > 0 && self.open.0.is_empty()).then_some(true)
    }

    /// Where `cell` is in the array, if it covers it.
    fn index(&self, cell: Cell) -> Option<usize> {
        let (x, z) = (cell.0 - self.lo, cell.1 - self.lo);
        let side = self.side as i32;
        (x >= 0 && z >= 0 && x < side && z < side).then(|| x as usize * self.side + z as usize)
    }

    /// What this search knows of `cell`, which is at `at` in the array. When
    /// it first looks at it, that is what the map, the obstacles and the
    /// roads say: they are asked once a search.
    fn look(&mut self, world: World, at: usize, cell: Cell) -> &mut Known {
        let known = &mut self.known[at];
        if known.search != self.search {
            *known = Known::new(world, self.search, known.terrain, cell);
        }
        known
    }

    /// What the walker finds on `cell`: [`FREE`], [`EDGE`] or [`BLOCKED`].
    fn standing(&mut self, world: World, cell: Cell) -> u8 {
        // Not covered: off the map, where nothing may stand.
        self.index(cell)
            .map_or(BLOCKED, |at| self.look(world, at, cell).standing)
    }

    /// Whether the walker may stand on `cell` ([`cell_free`]). The start is
    /// always free.
    fn is_free(&mut self, world: World, start: Cell, cell: Cell) -> bool {
        cell == start || self.standing(world, cell) != BLOCKED
    }

    /// Whether this search has found a way to `cell`.
    fn reached(&self, cell: Cell) -> bool {
        self.index(cell).is_some_and(|at| {
            let known = &self.known[at];
            known.search == self.search && known.cost != u32::MAX
        })
    }

    /// Whether `walker` can get to no cell nearer `goal` than `nearest`, as
    /// the search measures it (`away`, never less than the straight line at
    /// off-road prices): whether every free cell that near is shut in, with
    /// the goal or without, away from everything the search has reached.
    ///
    /// It fills outward from the cells that near, by the steps the search
    /// takes ([`may_step`], with what the search holds free). A step can
    /// always be taken back, so a fill that runs out of cells without
    /// meeting one the search has reached has found every cell with a way to
    /// any of them, and the start, which the search has reached, is not
    /// among them. It gives up, and says no, once it has found
    /// [`CLOSED_SPACE_CELLS`]: the space is not a small closed one.
    fn nothing_nearer(
        &mut self,
        world: World,
        start: Cell,
        goal: Cell,
        nearest: u32,
        mut away: impl FnMut(Cell) -> u32,
    ) -> bool {
        // A cell this many steps off is at least `nearest` away, so none
        // further out is nearer than that.
        let reach = nearest.saturating_sub(1) / STRAIGHT;
        if nearest == 0 || reach > SHUT_OFF_REACH {
            return false;
        }
        let reach = reach as i32;
        // The cells found, in the order they were (the set is only looked
        // things up in).
        let mut found: Vec<Cell> = Vec::new();
        let mut seen: HashSet<Cell, std::hash::BuildHasherDefault<CellHasher>> = HashSet::default();
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                let cell = (goal.0 + dx, goal.1 + dz);
                if away(cell) < nearest && self.is_free(world, start, cell) {
                    if self.reached(cell) {
                        return false;
                    }
                    seen.insert(cell);
                    found.push(cell);
                }
            }
        }
        let mut next = 0;
        while next < found.len() {
            let cell = found[next];
            next += 1;
            for (dx, dz) in STEPS {
                let neighbour = (cell.0 + dx, cell.1 + dz);
                let mut free = |cell: Cell| self.is_free(world, start, cell);
                // As `may_step`.
                let steps = free(neighbour)
                    && (dx == 0
                        || dz == 0
                        || (free((cell.0 + dx, cell.1)) && free((cell.0, cell.1 + dz))));
                if !steps || !seen.insert(neighbour) {
                    continue;
                }
                if self.reached(neighbour) || found.len() >= CLOSED_SPACE_CELLS {
                    return false;
                }
                found.push(neighbour);
            }
        }
        true
    }

    /// The cells after the start on the way to `to`, ending with `to`.
    fn walk_back(&self, start: Cell, to: Cell) -> Vec<Cell> {
        let mut cells = vec![to];
        let mut cell = to;
        loop {
            let at = self.index(cell).expect("a reached cell is covered");
            let Some(&(dx, dz)) = STEPS.get(usize::from(self.known[at].step)) else {
                break;
            };
            cell = (cell.0 - dx, cell.1 - dz);
            if cell == start {
                break;
            }
            cells.push(cell);
        }
        cells.reverse();
        cells
    }
}

impl Known {
    /// What there is to know of `cell` before the search has found a way to
    /// it. `terrain` is what an earlier one learned from the map, or 0.
    fn new((map, obstacles, roads, walker): World, search: u32, terrain: u8, cell: Cell) -> Self {
        let terrain = if terrain == 0 {
            terrain_at(map, cell)
        } else {
            terrain
        };
        let (allowed, edge) = goes_on(terrain, walker.domain);
        let standing = if !allowed || !unobstructed(obstacles, walker, cell) {
            BLOCKED
        } else if edge {
            EDGE
        } else {
            FREE
        };
        Self {
            search,
            cost: u32::MAX,
            left: 0,
            step: NO_STEP,
            standing,
            road: standing != BLOCKED && on_road(roads, cell),
            terrain,
        }
    }
}

/// A* from `start` to `goal` over free cells, eight ways, without cutting
/// corners, preferring roads. Returns the cells after `start`, ending with
/// `goal`, or, if the goal can't be reached, with the reachable cell nearest
/// it. `None` if the unit can't get any nearer than it is.
///
/// A path is the cheapest there is, unless the walk is longer than
/// [`LONG_WALK`]: then it costs at most [`LONG_WALK_WEIGHT`] percent of the
/// cheapest. It keeps a cell off the water's edge where it can
/// ([`AT_THE_EDGE`]). With water across the straight line, the search is
/// guided by the way round it (see [`coasts`]).
///
/// What it knows of each cell is kept in an array ([`Scratch`]) rather than
/// hash maps: a long walk expands thousands of cells, and an army ordered
/// across the map plans one for each soldier in the same tick.
///
/// A goal that can't be reached costs every expansion a search may make
/// ([`MAX_EXPANSIONS`]), unless the search can tell sooner that it has its
/// answer: see [`run_search`].
pub fn find_path(
    map: &GameMap,
    obstacles: &Obstacles,
    roads: &Roads,
    walker: &Walker,
    start: Cell,
    goal: Cell,
) -> Option<Vec<Cell>> {
    SCRATCH.with_borrow_mut(|scratch| {
        scratch.coasts.forget();
        search(scratch, map, obstacles, roads, walker, start, goal).0
    })
}

/// [`find_path`] for one of the units planned in a tick, and what the search
/// cost, in cells expanded: it shares what the tick's searches before it
/// learned of the ways round the water. And whether the walker is
/// [`hemmed_in`] at `start`, if the search has found that out.
fn find_path_counting(
    map: &GameMap,
    obstacles: &Obstacles,
    roads: &Roads,
    walker: &Walker,
    start: Cell,
    goal: Cell,
) -> (Option<Vec<Cell>>, usize, Option<bool>) {
    SCRATCH.with_borrow_mut(|scratch| {
        let (path, expanded) = search(scratch, map, obstacles, roads, walker, start, goal);
        let tiles = scratch.coasts.looked_at();
        let cells = expanded + tiles.div_ceil(LOOKS_TO_A_CELL);
        (path, cells, scratch.hemmed_in())
    })
}

/// [`find_path`]'s search, in `scratch`, and what it cost in cells expanded.
fn search(
    s: &mut Scratch,
    map: &GameMap,
    obstacles: &Obstacles,
    roads: &Roads,
    walker: &Walker,
    start: Cell,
    goal: Cell,
) -> (Option<Vec<Cell>>, usize) {
    run_search(s, map, obstacles, roads, walker, start, goal, true)
}

/// [`search`]. With `stops_early` it stops as soon as going on could not
/// change where it ends; without, it goes on until it has reached the goal,
/// run out of cells or spent its expansions (a test compares them).
///
/// A search that does not reach its goal answers with the way to the nearest
/// cell it expanded. Once the walker can get to no cell nearer the goal than
/// that one ([`Scratch::nothing_nearer`]: the goal is in a gap among trees,
/// or a yard with walls all round), the goal is out of reach and no cell
/// expanded later can take that one's place. The way to it is settled as
/// well: with an estimate that never falls by more than the step costs (a
/// test checks [`Estimate`] for that), the cost of a cell and the cell it
/// was reached from are final by the time it is expanded, and so are those
/// of every cell on the way to it. A long walk's raised estimate
/// ([`LONG_WALK_WEIGHT`]) does not keep to that, so a long walk never stops
/// early; nor does a walk whose goal is shut off by more than a small closed
/// space (across water).
///
/// A walk round the water does stop early, however long, on whichever way it
/// has found to that same cell. Its nearest cell is the one with the least
/// of the walk left, or it would end on the wrong bank.
#[allow(clippy::too_many_arguments)]
fn run_search(
    s: &mut Scratch,
    map: &GameMap,
    obstacles: &Obstacles,
    roads: &Roads,
    walker: &Walker,
    start: Cell,
    goal: Cell,
    stops_early: bool,
) -> (Option<Vec<Cell>>, usize) {
    if start == goal {
        return (Some(vec![goal]), 0);
    }
    // Nobody gets to either place, and no order leads anywhere near as far.
    let far = |at: i32| at.clamp(-FURTHEST_GOAL, FURTHEST_GOAL);
    let goal = (far(goal.0), far(goal.1));
    let raised = |walk: u32| {
        if walk > LONG_WALK {
            LONG_WALK_WEIGHT
        } else {
            100
        }
    };
    let world = (map, obstacles, roads, walker);
    // Apart from the rest of `s` while the search has that.
    let mut coasts = std::mem::take(&mut s.coasts);
    let found = match coasts.guide(map, roads, walker.domain, start, goal) {
        Some(mut guide) => {
            let weight = raised(guide.estimate(start));
            let estimate = |cell: Cell| guide.estimate(cell);
            expand(s, world, start, goal, weight, stops_early, true, estimate)
        }
        None => {
            let weight = raised(octile(start, goal, STRAIGHT, DIAGONAL));
            let mut estimate = Estimate::new(roads.reach(), map, goal);
            let estimate = |cell: Cell| estimate.from(cell);
            let stops_early = stops_early && weight == 100;
            expand(s, world, start, goal, weight, stops_early, false, estimate)
        }
    };
    s.coasts = coasts;
    found
}

/// The search [`run_search`] describes, guided by `estimate` raised to
/// `weight` percent. Out of reach, it ends at the cell nearest the goal: in
/// a straight line or, `by_walk`, by what the estimate says is left if that
/// is more.
#[allow(clippy::too_many_arguments)]
fn expand(
    s: &mut Scratch,
    world: World,
    start: Cell,
    goal: Cell,
    weight: u32,
    stops_early: bool,
    by_walk: bool,
    mut estimate: impl FnMut(Cell) -> u32,
) -> (Option<Vec<Cell>>, usize) {
    s.begin(world.0);
    // From further off the map than this there is no step onto it.
    let last = (edge_of(world.0) - 2) as u32;
    if start.0.unsigned_abs().max(start.1.unsigned_abs()) > last {
        return (None, 1);
    }
    let raised = |left: u32| left * weight / 100;
    // How far from the goal a cell is, with `left` of the walk to go.
    let away = |cell: Cell, left: u32| {
        let straight = octile(cell, goal, STRAIGHT, DIAGONAL);
        if by_walk {
            straight.max(left)
        } else {
            straight
        }
    };
    // From a cell to its neighbours, in the array.
    let side = s.side as isize;
    let across = STEPS.map(|(dx, dz)| dx as isize * side + dz as isize);
    let start_at = s.index(start).expect("the start is covered");
    let left = estimate(start);
    let known = s.look(world, start_at, start);
    known.cost = 0;
    known.left = left;
    // Free, whatever stands there.
    if known.standing == BLOCKED {
        known.standing = FREE;
    }
    // How many cells there is a way to.
    let mut reached = 1;
    // Ties go to the cell nearer the goal, then the lowest cell.
    let place = |cell: Cell| (cell.0 + edge_of(world.0), cell.1 + edge_of(world.0));
    s.open.push(queued(raised(left), left, place(start)));
    // The cell reached so far that is nearest the goal (first found on a
    // tie), for when the goal can't be reached.
    let mut closest = (u32::MAX, start);
    let mut expanded = 0;
    // How many it found in the queue that had been queued again since.
    let mut stale = 0;
    // How many cells to expand before asking whether the goal is shut off.
    let mut ask_at = if stops_early {
        ASK_IF_SHUT_OFF
    } else {
        usize::MAX
    };
    while let Some(key) = s.open.first() {
        let (total, left, (x, z)) = unqueued(key);
        let at = x as usize * s.side + z as usize;
        let here = s.known[at].cost;
        // A cell queued again since, at a lower cost: done already.
        if total - raised(left) > here {
            s.open.pop_first();
            stale += 1;
            continue;
        }
        let cell = (x + s.lo, z + s.lo);
        if cell == goal {
            let path = s.walk_back(start, goal);
            return (Some(path), expanded + stale / STALE_TO_A_CELL);
        }
        let off = away(cell, left);
        if off < closest.0 {
            closest = (off, cell);
        }
        expanded += 1;
        if expanded > MAX_EXPANSIONS {
            break;
        }
        if expanded >= ask_at {
            let away = |cell: Cell| away(cell, estimate(cell));
            if s.nothing_nearer(world, start, goal, closest.0, away) {
                break;
            }
            ask_at *= 2;
        }
        // The neighbours it found a cheaper way to.
        let mut found = [0; STEPS.len()];
        let mut many = 0;
        // Which of the four straight steps lead onto a free cell. They come
        // first in `STEPS`.
        let mut free = [false; 4];
        for (which, (dx, dz)) in STEPS.into_iter().enumerate() {
            let diagonal = which >= free.len();
            // No squeezing between two blocked cells (as `may_step`).
            if diagonal && !(free[usize::from(dx < 0)] && free[2 + usize::from(dz < 0)]) {
                continue;
            }
            // A free cell is on the map, so all its neighbours are covered.
            let next = (cell.0 + dx, cell.1 + dz);
            let next_at = at.wrapping_add_signed(across[which]);
            let known = s.look(world, next_at, next);
            if known.standing == BLOCKED {
                continue;
            }
            if !diagonal {
                free[which] = true;
            }
            let step = match (diagonal, known.road) {
                (false, false) => STRAIGHT,
                (true, false) => DIAGONAL,
                (false, true) => ROAD_STRAIGHT,
                (true, true) => ROAD_DIAGONAL,
            };
            let edge = if known.standing == EDGE {
                AT_THE_EDGE
            } else {
                0
            };
            let through = here + step + edge;
            if known.cost <= through {
                continue;
            }
            // The estimate stays the same, however it is come to.
            if known.cost == u32::MAX {
                known.left = estimate(next);
                reached += 1;
            }
            known.cost = through;
            known.step = which as u8;
            let total = through + raised(known.left);
            found[many] = queued(total, known.left, (x + dx, z + dz));
            many += 1;
        }
        // The cell itself is still first in the queue. The best of these takes
        // its place, and is often the next. To take the one out and put the
        // other in would put the whole queue in order twice.
        let found = &mut found[..many];
        let Some(best) = (0..many).min_by_key(|&which| found[which]) else {
            s.open.pop_first();
            continue;
        };
        found.swap(0, best);
        s.open.replace_first(found[0]);
        for &key in &found[1..] {
            s.open.push(key);
        }
    }
    s.reached = reached;
    // Out of reach (across water, or walled in): as near as it gets.
    let path = (closest.1 != start).then(|| s.walk_back(start, closest.1));
    (path, expanded + stale / STALE_TO_A_CELL)
}

/// How many points are checked along a straight line `length` tiles long:
/// one every [`SIGHT_STEP`] or so.
fn line_steps(length: f32) -> i32 {
    (length / SIGHT_STEP).ceil().max(1.0) as i32
}

/// Point `i` of the `steps` checked along the line from `a` to `b`, from 1
/// to `steps`, which is `b`.
fn line_point(a: (f32, f32), b: (f32, f32), steps: i32, i: i32) -> (f32, f32) {
    let t = i as f32 / steps as f32;
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

/// The points checked along a straight line from `a` to `b`: every
/// [`SIGHT_STEP`] or so, ending at `b`.
fn line_points(a: (f32, f32), b: (f32, f32)) -> impl Iterator<Item = (f32, f32)> {
    let steps = line_steps(shared::distance(a.0, a.1, b.0, b.1));
    (1..=steps).map(move |i| line_point(a, b, steps, i))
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

/// Parts a cell is divided into to follow a line through it. In whole numbers
/// a line goes through the same cells on every machine, and it is known when
/// it goes exactly through a corner.
const FINE: i64 = 256;

/// A straight line from anywhere to the centre of a cell, for which cells it
/// goes through.
struct Line {
    /// Where it starts, in [`FINE`] parts of a cell.
    from: (i64, i64),
    /// How far it goes from there along each axis.
    by: (i64, i64),
    /// The cells it starts and ends in.
    start: Cell,
    end: Cell,
}

impl Line {
    fn new(from: (f32, f32), end: Cell) -> Self {
        let fine = |at: f32| (at * GRID_STEPS as f32 * FINE as f32).round() as i64;
        let from = (fine(from.0), fine(from.1));
        let cell = |at: i64| (at + FINE / 2).div_euclid(FINE) as i32;
        Self {
            from,
            by: (
                i64::from(end.0) * FINE - from.0,
                i64::from(end.1) * FINE - from.1,
            ),
            start: (cell(from.0), cell(from.1)),
            end,
        }
    }

    /// How many cells it goes along the axis it goes further on.
    fn length(&self) -> i32 {
        let (dx, dz) = (self.end.0 - self.start.0, self.end.1 - self.start.1);
        dx.abs().max(dz.abs())
    }

    /// The cell it is in once it has gone `steps` cells along that axis (from
    /// 1 to [`Self::length`]), halfway through the column or row it is in.
    fn cell_after(&self, steps: i32) -> Cell {
        // As if it went further along x; the other way about, swap them.
        let swapped = self.by.1.abs() > self.by.0.abs();
        let swap = |(x, z): (i64, i64)| if swapped { (z, x) } else { (x, z) };
        let (from, by) = (swap(self.from), swap(self.by));
        let start = swap((self.start.0.into(), self.start.1.into())).0;
        let column = start + by.0.signum() * i64::from(steps);
        let (long, gone) = (by.0.abs(), (column * FINE - from.0).abs());
        // Where it is on the other axis there, times `long`, to whole cells.
        let row = ((from.1 + FINE / 2) * long + gone * by.1).div_euclid(FINE * long.max(1));
        let (x, z) = swap((column, row));
        (x as i32, z as i32)
    }

    /// How far along it (as [`Self::cell_after`] counts) the first cell is
    /// that is not clear ground, if any: one that isn't free, or is at the
    /// water's edge, or that it gets to only by squeezing diagonally between
    /// two blocked ones. `standing` says what each cell is.
    fn blocked(&self, mut standing: impl FnMut(Cell) -> u8) -> Option<i32> {
        let (along_x, along_z) = (self.by.0.abs(), self.by.1.abs());
        let (step_x, step_z) = (self.by.0.signum(), self.by.1.signum());
        // How far it is to the next line between two cells on each axis, times
        // the other's length: the lesser is crossed first.
        let to_edge = |from: i64, cell: i32, step: i64| {
            (i64::from(cell) * FINE + step * (FINE / 2) - from) * step
        };
        let mut next_x = to_edge(self.from.0, self.start.0, step_x) * along_z;
        let mut next_z = to_edge(self.from.1, self.start.1, step_z) * along_x;
        let mut at = self.start;
        loop {
            let gone = (at.0 - self.start.0).abs().max((at.1 - self.start.1).abs());
            if standing(at) != FREE {
                return Some(gone);
            }
            if at == self.end {
                return None;
            }
            let (x, z) = (at.0 + step_x as i32, at.1 + step_z as i32);
            let (across_x, across_z) = (
                step_z == 0 || (step_x != 0 && next_x <= next_z),
                step_x == 0 || (step_z != 0 && next_z <= next_x),
            );
            if across_x
                && across_z
                && standing((x, at.1)) == BLOCKED
                && standing((at.0, z)) == BLOCKED
            {
                return Some(gone + 1);
            }
            if across_x {
                at.0 = x;
                next_x += FINE * along_z;
            }
            if across_z {
                at.1 = z;
                next_z += FINE * along_x;
            }
        }
    }
}

/// How far ahead along a path a straight line reaches, of `ahead` cells: to
/// one that is `clear`, with the next one after it not, or 0. It tries the
/// furthest, comes a sixteenth of the way nearer each time until it finds
/// one, and halves its way back out from there.
///
/// Not always the very furthest: one could be clear between two that were
/// tried and are not. But a path across the map is well over a thousand cells
/// and turns with the coast all the way, and to try every cell from every
/// turn takes longer than finding the path did.
fn reach_of_line(ahead: usize, mut clear: impl FnMut(usize) -> bool) -> usize {
    // The nearest tried that is not clear, and then the furthest that is.
    let mut beyond = ahead + 1;
    let mut reach = ahead;
    while reach > 0 && !clear(reach) {
        beyond = reach;
        reach -= (reach / 16).max(1);
    }
    while reach + 1 < beyond {
        let between = reach.midpoint(beyond);
        if clear(between) {
            reach = between;
        } else {
            beyond = between;
        }
    }
    reach
}

/// Cut a cell path down to the corners that matter: from each point, skip
/// ahead as far as a straight, clear line reaches ([`reach_of_line`]).
///
/// The path is smoothed a stretch at a time, a stretch being cells all on
/// road or all off it, so the waypoints still join and leave a road where
/// the path does. Along a road, a line must stay on the road, so a unit
/// follows a road round its corners instead of cutting across.
///
/// A line is clear when every cell it goes through is ([`Line::blocked`]). A
/// path that runs along the water's edge is walked cell by cell there.
///
/// Each line tried from one point is close to the last, and what blocked the
/// last usually blocks this one about as far along, so that is looked at
/// first: a long path through woods would otherwise follow every line up to
/// the same tree.
///
/// Returns how many cells it looked at as well.
fn smooth(
    map: &GameMap,
    obstacles: &Obstacles,
    roads: &Roads,
    walker: &Walker,
    from: (f32, f32),
    cells: &[Cell],
) -> (Vec<(f32, f32)>, usize) {
    SCRATCH.with_borrow_mut(|scratch| {
        // Only for what it remembers of each cell.
        scratch.begin(map);
        let mut looks = 0;
        let mut standing = |cell: Cell| {
            looks += 1;
            scratch.standing((map, obstacles, roads, walker), cell)
        };
        let mut waypoints = Vec::new();
        let mut at = from;
        let mut i = 0;
        // The stretch `i` is in: whether it is road, and its last cell.
        let mut road = false;
        let mut end = 0;
        while i < cells.len() {
            if i == 0 || i > end {
                road = on_road(roads, cells[i]);
                end = i;
                while end + 1 < cells.len() && on_road(roads, cells[end + 1]) == road {
                    end += 1;
                }
            }
            // How far along the last line was blocked.
            let mut blocked: Option<i32> = None;
            i += reach_of_line(end - i, |ahead| {
                let line = Line::new(at, cells[i + ahead]);
                let again = blocked.and_then(|steps| {
                    // The same way along this one, or a little further on.
                    (steps.max(1)..=(steps + 2).min(line.length()))
                        .find(|&steps| standing(line.cell_after(steps)) != FREE)
                });
                blocked = again.or_else(|| line.blocked(&mut standing));
                blocked.is_none()
                    && (!road
                        || line_points(at, cell_centre(cells[i + ahead]))
                            .all(|(x, z)| roads.at(x, z)))
            });
            at = cell_centre(cells[i]);
            waypoints.push(at);
            i += 1;
        }
        (waypoints, looks)
    })
}

#[cfg(test)]
mod tests {
    use std::cmp::Reverse;
    use std::collections::{BTreeSet, BinaryHeap, HashMap};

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
    fn ships_sail_into_riverlands_and_only_boats_cross_the_channel() {
        let obstacles = Obstacles::default();
        let roads = Roads::default();
        let ship = Walker::default().on(Domain::Sea);
        for seed in [1, 7, 23, 99] {
            let map = GameMap::generate(MapKind::Riverlands, seed, 256);
            // Cut across the lower reach, whichever way the outlet faces.
            let [dx, dz] = map.downstream();
            let row = |u| (dx * 64 + dz * u, dz * 64 - dx * u);
            let channel: Vec<_> = (-256..=256)
                .filter(|&u| {
                    let (x, z) = row(u);
                    map.river(x, z).flow != [0, 0]
                })
                .collect();
            let point = |u| {
                let (x, z) = row(u);
                (x as f32, z as f32)
            };
            let (x, z) = point(channel[channel.len() / 2]);
            let goal = cell_of(x, z);
            let sea = cell_of((dx * 248) as f32, (dz * 248) as f32);
            let route = find_path(&map, &obstacles, &roads, &ship, sea, goal).unwrap();
            assert_eq!(route.last(), Some(&goal), "ship stopped short, seed {seed}");
            let left = point(channel[0] - 1);
            let right = point(channel.last().unwrap() + 1);
            assert!(map.is_land(left.0, left.1) && map.is_land(right.0, right.1));
            let across =
                |domain| clear_line(&map, &obstacles, &Walker::default().on(domain), left, right);
            assert!(!across(Domain::Land));
            assert!(across(Domain::Amphibious));
            let land_goal = cell_of(right.0, right.1);
            let walk = find_path(
                &map,
                &obstacles,
                &roads,
                &Walker::default(),
                cell_of(left.0, left.1),
                land_goal,
            )
            .unwrap();
            assert_eq!(
                walk.last(),
                Some(&land_goal),
                "walk stopped short, seed {seed}"
            );
            assert!(walk
                .iter()
                .all(|&cell| cell_free(&map, &obstacles, &Walker::default(), cell)));
            assert!(
                walk.iter()
                    .any(|&(x, z)| x * dx + z * dz < -90 * GRID_STEPS),
                "walk must pass the sources"
            );
        }
    }

    #[test]
    fn a_gate_lets_its_owner_through_and_no_one_else() {
        let map = open_map();
        let mut obstacles = Obstacles::default();
        // A wall along x = 5 from z = -8 to 8, a gate in its middle.
        let wall: Vec<(EntityId, f32, f32, f32)> = (-8..=8)
            .map(|z| (EntityId(100 + (z + 8) as u64), 5.0, z as f32, 0.5))
            .collect();
        let gate = EntityId(108);
        obstacles.set(wall);
        obstacles.set_gates(BTreeMap::from([(gate, PlayerId::PLAYER_1)]));
        let (from, to) = (cell_of(0.0, 0.0), cell_of(10.0, 0.0));
        let length = |walker: &Walker| {
            find_path(&map, &obstacles, &Roads::default(), walker, from, to)
                .expect("a way")
                .len()
        };
        let mine = Walker::default().of(PlayerId::PLAYER_1);
        let theirs = Walker::default().of(PlayerId::PLAYER_2);
        // Straight through for its owner: twenty cells.
        assert!(length(&mine) <= 21, "{}", length(&mine));
        // Round the end of the wall for anyone else.
        assert!(length(&theirs) > 30, "{}", length(&theirs));
        // Nor may they stand in it.
        assert!(!cell_free(&map, &obstacles, &theirs, cell_of(5.0, 0.0)));
        assert!(cell_free(&map, &obstacles, &mine, cell_of(5.0, 0.0)));
    }

    /// That `obstacles` say of every cell what `solids` do, looked at one by
    /// one: the oldest of those that block it.
    fn says_the_same(obstacles: &Obstacles, solids: &[Solid]) {
        let mut cells: HashMap<Cell, EntityId> = HashMap::new();
        for &(id, x, z, half) in solids {
            let reach = half + UNIT_RADIUS;
            let (middle, far) = (cell_of(x, z), (reach * GRID_STEPS as f32) as i32 + 2);
            for cell in (-far..=far).flat_map(|dx| (-far..=far).map(move |dz| (dx, dz))) {
                let cell = (middle.0 + cell.0, middle.1 + cell.1);
                let centre = cell_centre(cell);
                if (centre.0 - x).abs() < reach && (centre.1 - z).abs() < reach {
                    let oldest = cells.entry(cell).or_insert(id);
                    *oldest = id.min(*oldest);
                }
            }
        }
        for (&cell, &id) in &cells {
            assert_eq!(obstacles.building_at(cell), Some(id), "{cell:?}");
        }
        let blocked = obstacles.cells.ids.iter().flatten().count();
        assert_eq!(blocked, cells.len(), "cells blocked by nothing");
    }

    #[test]
    fn what_blocks_a_cell_is_right_after_any_coming_and_going() {
        let mut next = sequence(99);
        let mut last = 0;
        let mut some = |many: i32, span: i32, next: &mut dyn FnMut(i32) -> i32| -> Vec<Solid> {
            (0..many)
                .map(|_| {
                    last += 1;
                    let mut at = || (next(4 * span) - 2 * span) as f32 / 2.0;
                    let (x, z) = (at(), at());
                    let half = [0.3, 0.5, 0.6, 1.0, 1.3, 2.0, 2.5][next(7) as usize];
                    (EntityId(last), x, z, half)
                })
                .collect()
        };
        let mut obstacles = Obstacles::default();
        assert_eq!(obstacles.building_at((0, 0)), None);
        // Close together, so that most share their cells with others.
        let mut nodes = some(60, 12, &mut next);
        let mut buildings: Vec<Solid> = Vec::new();
        obstacles.set_nodes(nodes.clone());
        for turn in 0..200 {
            // Now and then many go at once, and nearly all.
            let go = [0, 1, 1, 2, 3, MANY_GONE + 8][next(6) as usize];
            for _ in 0..go.min(buildings.len()) {
                buildings.remove(next(buildings.len() as i32) as usize);
            }
            buildings.extend(some([0, 1, 2, 12][next(4) as usize], 12, &mut next));
            if let Some(moved) = buildings.first_mut().filter(|_| turn % 5 == 0) {
                moved.1 += 1.5;
            }
            if turn % 40 == 39 {
                // Further out than anything so far.
                buildings.extend(some(4, 2 * turn, &mut next));
                nodes.extend(some(4, 2 * turn, &mut next));
                obstacles.set_nodes(nodes.clone());
            }
            obstacles.set(buildings.clone());
            says_the_same(&obstacles, &[&nodes[..], &buildings[..]].concat());
        }
        let far_off = [i32::MIN, -5000, 5000, i32::MAX];
        for cell in far_off.iter().flat_map(|&x| far_off.map(|z| (x, z))) {
            assert_eq!(obstacles.building_at(cell), None);
        }
        obstacles.set(Vec::new());
        obstacles.set_nodes(Vec::new());
        says_the_same(&obstacles, &[]);

        // Nor does something further off than any map goes take up the
        // memory for all the cells on the way there.
        let near = (EntityId(1), 0.0, 0.0, 1.0);
        obstacles.set(vec![near, (EntityId(2), 1e9, 0.0, 1.0)]);
        says_the_same(&obstacles, &[near]);
        assert_eq!(obstacles.building_at((2_000_000_000, 0)), None);
        obstacles.set(vec![near]);
        says_the_same(&obstacles, &[near]);
    }

    #[test]
    fn a_path_still_does_for_a_place_close_to_where_it_ends() {
        let path = Path {
            waypoints: vec![(4.0, 3.0), (10.0, 0.0)],
            escape: None,
        };
        let from = (0.0, 0.0);
        // Close by or further on, but not half as far off as the unit is
        // now, nor to the side, nor back the other way.
        assert!(leads_to(&path, from, (10.0, 2.0)));
        assert!(leads_to(&path, from, (19.0, 0.0)));
        assert!(!leads_to(&path, from, (21.0, 0.0)));
        assert!(!leads_to(&path, from, (10.0, 9.0)));
        assert!(!leads_to(&path, from, (-10.0, 0.0)));
        // Nor once the unit is there, or at the end of the path.
        assert!(!leads_to(&path, (10.0, 1.0), (10.0, 2.0)));
        assert!(!leads_to(&Path::default(), from, (10.0, 0.0)));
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
        let (path, _) = smooth(&map, &obstacles, &Roads::default(), &walker, from, &cells);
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

    /// Whether a straight line from `a` to `b` stays on road all the way.
    fn keeps_to_road(roads: &Roads, a: (f32, f32), b: (f32, f32)) -> bool {
        line_points(a, b).all(|(x, z)| roads.at(x, z))
    }

    /// [`smooth`] the plain way, and how many cells it looked at: every line
    /// followed from its start to the first cell that blocks it, whatever the
    /// line before it ran into, and every cell asked of the map afresh.
    /// `smooth` must give these waypoints.
    fn smooth_plainly(
        map: &GameMap,
        obstacles: &Obstacles,
        roads: &Roads,
        walker: &Walker,
        from: (f32, f32),
        cells: &[Cell],
    ) -> (Vec<(f32, f32)>, usize) {
        let mut looks = 0;
        let mut standing = |cell: Cell| {
            looks += 1;
            if !cell_free(map, obstacles, walker, cell) {
                BLOCKED
            } else if at_the_edge(map, walker.domain, cell) {
                EDGE
            } else {
                FREE
            }
        };
        let mut waypoints = Vec::new();
        let mut at = from;
        let mut i = 0;
        while i < cells.len() {
            let road = on_road(roads, cells[i]);
            let mut end = i;
            while end + 1 < cells.len() && on_road(roads, cells[end + 1]) == road {
                end += 1;
            }
            i += reach_of_line(end - i, |ahead| {
                let to = cells[i + ahead];
                Line::new(at, to).blocked(&mut standing).is_none()
                    && (!road || keeps_to_road(roads, at, cell_centre(to)))
            });
            at = cell_centre(cells[i]);
            waypoints.push(at);
            i += 1;
        }
        (waypoints, looks)
    }

    /// Numbers from a fixed sequence, for made-up worlds: each call gives
    /// one from 0 up to but not including `bound`.
    fn sequence(mut seed: u32) -> impl FnMut(i32) -> i32 {
        move |bound| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            ((seed >> 16) % bound as u32) as i32
        }
    }

    /// Woods, a few buildings and some roads scattered over `map` by `next`.
    fn scattered(map: &GameMap, next: &mut impl FnMut(i32) -> i32) -> (Obstacles, Roads) {
        let span = 2 * map.half() - 8;
        let spot =
            |next: &mut dyn FnMut(i32) -> i32| (next(span) - span / 2, next(span) - span / 2);
        let mut solids: Vec<(f32, f32, f32)> = Vec::new();
        let tree = shared::ResourceType::Wood.solid_half();
        for _ in 0..40 {
            let (x0, z0) = spot(next);
            let (wide, deep, thin) = (2 + next(8), 2 + next(8), next(4));
            for dz in 0..deep {
                for dx in 0..wide {
                    if next(4) >= thin {
                        solids.push(((x0 + dx) as f32, (z0 + dz) as f32, tree));
                    }
                }
            }
        }
        for _ in 0..12 {
            let (x, z) = spot(next);
            solids.push((
                x as f32 + 0.5 * next(2) as f32,
                z as f32,
                1.0 + next(3) as f32,
            ));
        }
        let mut obstacles = Obstacles::default();
        obstacles.set(
            solids
                .into_iter()
                .enumerate()
                .map(|(i, (x, z, half))| (EntityId(i as u64 + 1), x, z, half))
                .collect(),
        );
        // Roads: straight runs with a corner, as round a town and out of it.
        let mut tiles: Vec<(i32, i32)> = Vec::new();
        for _ in 0..8 {
            let (x0, z0) = spot(next);
            let (along, up) = (4 + next(30), 4 + next(20));
            tiles.extend((0..=along).map(|i| (x0 + i, z0)));
            tiles.extend((0..=up).map(|i| (x0 + along, z0 + i)));
        }
        (obstacles, roads_on(map, tiles))
    }

    #[test]
    fn a_line_goes_through_every_cell_there_is_a_point_of_it_in() {
        // Lines from anywhere to the centre of a cell, short and long, along
        // the axes, exactly diagonal and in between.
        let mut next = sequence(7);
        for i in 0..400 {
            let far = [3, 12, 90][i % 3];
            let end = (next(2 * far) - far, next(2 * far) - far);
            let from = match i % 4 {
                0 => cell_centre((next(2 * far) - far, next(2 * far) - far)),
                1 => cell_centre((end.0 + far, end.1 - far)),
                _ => (
                    (next(200 * far) - 100 * far) as f32 / 317.0,
                    (next(200 * far) - 100 * far) as f32 / 317.0,
                ),
            };
            let line = Line::new(from, end);
            let mut through = Vec::new();
            let blocked = line.blocked(|cell| {
                through.push(cell);
                FREE
            });
            assert_eq!(blocked, None);
            assert_eq!(through.last(), Some(&end), "{from:?} -> {end:?}");
            // (Corners it goes exactly through are asked about as well.)
            assert!(through.len() as i32 <= 4 * (line.length() + 1));
            // Every point of it is in one of them, but for those too near
            // the line between two cells to say.
            let to = cell_centre(end);
            let looks = 40 * (line.length() + 1);
            for look in 0..=looks {
                let (x, z) = line_point(from, to, looks, look);
                let sure = |at: f32| ((at * 2.0 + 0.5).rem_euclid(1.0) - 0.5).abs() < 0.49;
                assert!(
                    through.contains(&cell_of(x, z)) || !sure(x) || !sure(z),
                    "{from:?} -> {end:?} at {x}, {z}"
                );
            }
            for steps in 1..=line.length() {
                let cell = line.cell_after(steps);
                assert!(through.contains(&cell), "{from:?} -> {end:?}: {cell:?}");
            }
            // Blocked anywhere, it says how far along that is.
            let wall = through[next(through.len() as i32) as usize];
            let stands = |cell: Cell| if cell == wall { BLOCKED } else { FREE };
            if let Some(steps) = line.blocked(stands) {
                let (dx, dz) = (wall.0 - line.start.0, wall.1 - line.start.1);
                assert_eq!(steps, dx.abs().max(dz.abs()));
            }
        }
        // Squeezing between two that touch only at a corner blocks it too,
        // and passing the corner of one does not.
        let line = Line::new((0.0, 0.0), (4, 4));
        let between = |walls: &[Cell]| {
            line.blocked(|cell| if walls.contains(&cell) { BLOCKED } else { FREE })
        };
        assert_eq!(between(&[(2, 1), (1, 2)]), Some(2));
        assert_eq!(between(&[(2, 1)]), None);
    }

    #[test]
    fn smoothing_gives_the_waypoints_of_checking_every_line_in_full() {
        let mut next = sequence(2024);
        // Walks smoothed, and waypoints they were cut down to, so the test
        // can't pass on walks too short to smooth.
        let (mut walks, mut long, mut on_roads) = (0, 0, 0);
        for (kind, seed) in [
            (MapKind::Open, 1),
            (MapKind::EastWest, 2),
            (MapKind::Islands, 3),
            (MapKind::Islands, 4),
        ] {
            let map = GameMap::generate(kind, seed, 56);
            let (obstacles, roads) = scattered(&map, &mut next);
            let span = 4 * map.half();
            for walk in 0..60 {
                let domain =
                    [Domain::Land, Domain::Land, Domain::Amphibious, Domain::Sea][walk % 4];
                let mut walker = Walker::default().on(domain);
                let start = (next(span) - span / 2, next(span) - span / 2);
                let goal = (next(span) - span / 2, next(span) - span / 2);
                if !cell_free(&map, &obstacles, &walker, start) {
                    continue;
                }
                // Now and then one that may push past what is round it.
                if walk % 7 == 0 {
                    walker.escape = Some(start);
                }
                let Some(cells) = find_path(&map, &obstacles, &roads, &walker, start, goal) else {
                    continue;
                };
                // From somewhere in the start's cell, as a unit stands.
                let centre = cell_centre(start);
                let from = (
                    centre.0 + (next(41) - 20) as f32 / 100.0,
                    centre.1 + (next(41) - 20) as f32 / 100.0,
                );
                let (smoothed, _) = smooth(&map, &obstacles, &roads, &walker, from, &cells);
                let (plain, _) = smooth_plainly(&map, &obstacles, &roads, &walker, from, &cells);
                assert_eq!(
                    smoothed, plain,
                    "{kind:?} {start:?} -> {goal:?} as {walker:?}"
                );
                // And as a blocked unit plans again: from its next cell.
                let first = cell_centre(cells[0]);
                assert_eq!(
                    smooth(&map, &obstacles, &roads, &walker, first, &cells[1..]).0,
                    smooth_plainly(&map, &obstacles, &roads, &walker, first, &cells[1..]).0,
                    "{kind:?} {start:?} -> {goal:?} as {walker:?}, again"
                );
                walks += 1;
                if cells.len() > 60 && smoothed.len() > 3 {
                    long += 1;
                }
                if cells.iter().filter(|&&cell| on_road(&roads, cell)).count() > 4 {
                    on_roads += 1;
                }
            }
        }
        assert!(
            walks >= 100 && long >= 40 && on_roads >= 10,
            "{walks} {long} {on_roads}"
        );
    }

    #[test]
    fn smoothing_a_long_way_through_woods_looks_at_few_cells() {
        // Rows of trees across the way, each with a gap every nine tiles
        // and the gaps of one row between those of the next, so the path
        // winds through for a couple of hundred cells, and every line from
        // a point on it to a cell far along runs into the same few trees.
        let map = GameMap::generate(MapKind::Open, 1, 96);
        let tree = shared::ResourceType::Wood.solid_half();
        let mut solids = Vec::new();
        for row in -10i32..=10 {
            for z in -50i32..=50 {
                if (z - 4 * row.rem_euclid(2)).rem_euclid(9) != 0 {
                    let id = EntityId(solids.len() as u64 + 1);
                    solids.push((id, 4.0 * row as f32, z as f32, tree));
                }
            }
        }
        let mut obstacles = Obstacles::default();
        obstacles.set(solids);
        let roads = Roads::default();
        let walker = Walker::default();
        let (from, to) = ((-70.0, 0.0), (70.0, 3.0));
        let (start, goal) = (cell_of(from.0, from.1), cell_of(to.0, to.1));
        let cells = find_path(&map, &obstacles, &roads, &walker, start, goal).unwrap();
        assert!(cells.len() > 250, "{}", cells.len());
        let (smoothed, looks) = smooth(&map, &obstacles, &roads, &walker, from, &cells);
        assert!(smoothed.len() > 10, "{smoothed:?}");
        walk_is_clear(&map, &obstacles, from, &smoothed);
        let (plain, plain_looks) = smooth_plainly(&map, &obstacles, &roads, &walker, from, &cells);
        assert_eq!(smoothed, plain);
        // A dozen for each cell of the path. Following every line up to what
        // blocks it takes several times that.
        assert!(
            looks < 15 * cells.len() && looks * 3 < plain_looks,
            "{looks} against {plain_looks} for {} cells",
            cells.len()
        );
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
        let (waypoints, _) = smooth(&map, &obstacles, &roads, &walker, from, &near);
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
    fn the_way_round_the_water_is_known_and_costs_little_more_than_the_cheapest() {
        // On coasts with woods, buildings and roads about, to goals with
        // water across the way: what is left of the walk is right from the
        // start, near enough, and the path keeps to what a long walk may
        // cost. So does the path to a goal close by, which shares what was
        // worked out for the first and is spared most of it.
        let mut next = sequence(31);
        let walker = Walker::default();
        let mut walks = 0;
        for (kind, seed) in [
            (MapKind::Riverlands, 3),
            (MapKind::InlandSea, 4),
            (MapKind::TwinBays, 5),
        ] {
            // Keep the same twelve detours for the path cache cost comparison.
            let setup = shared::SkirmishSetup {
                map: kind,
                fair_starts: false,
                geography: shared::Geography::Original,
                ..Default::default()
            };
            let map = GameMap::for_match(&setup, seed, 72);
            let (obstacles, roads) = scattered(&map, &mut next);
            let land = map.land_regions();
            let on = |cell: Cell| {
                let (x, z) = cell_centre(cell);
                land.at(x, z)
            };
            let mut found = 0;
            while found < 4 {
                let mut spot = || {
                    let at = (next(260) - 130, next(260) - 130);
                    nearest_free_cell(&map, &obstacles, &walker, at)
                };
                let (Some(start), Some(goal)) = (spot(), spot()) else {
                    continue;
                };
                let beside = (goal.0 + next(13) - 6, goal.1 + next(13) - 6);
                if on(start) != on(goal)
                    || on(beside) != on(goal)
                    || !cell_free(&map, &obstacles, &walker, beside)
                {
                    continue;
                }
                let mut coasts = coasts::Coasts::default();
                let guide = coasts.guide(&map, &roads, Domain::Land, start, goal);
                let Some(left) = guide.map(|mut guide| guide.estimate(start)) else {
                    continue;
                };
                let least = cheapest(&map, &obstacles, &roads, start, goal);
                if least == u32::MAX || least < LONG_WALK {
                    continue;
                }
                assert!(
                    left * 100 <= least * 105 && left * 100 >= least * 80,
                    "{kind:?} {start:?} -> {goal:?}: {left} for {least}"
                );
                SCRATCH.with_borrow_mut(|scratch| scratch.coasts.forget());
                let plan = |to| find_path_counting(&map, &obstacles, &roads, &walker, start, to);
                let (path, first, _) = plan(goal);
                let path = path.expect("a way");
                assert_eq!(path.last(), Some(&goal), "{kind:?} from {start:?}");
                let cost = path_cost(&roads, start, &path);
                assert!(cost * 100 <= least * LONG_WALK_WEIGHT, "{cost} {least}");

                let least = cheapest(&map, &obstacles, &roads, start, beside);
                let (path, second, _) = plan(beside);
                if least == u32::MAX {
                    continue;
                }
                let path = path.expect("a way");
                assert_eq!(path.last(), Some(&beside), "{kind:?} from {start:?}");
                let cost = path_cost(&roads, start, &path);
                assert!(cost * 100 <= least * LONG_WALK_WEIGHT, "{cost} {least}");
                assert!(second < first + 500, "{second} after {first}");
                found += 1;
            }
            walks += found;
        }
        assert_eq!(walks, 12);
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
    fn a_goal_far_off_the_map_is_walked_towards_as_far_as_the_map_goes() {
        let map = open_map();
        let (obstacles, walker) = (Obstacles::default(), Walker::default());
        let roads = roads_on(&map, (-12..=12).map(|x| (x, 0)));
        // In its corner, just past that, and further than any walk is long.
        // (A tile's lower edge is its own, so the last cell is -81.)
        for (far, last) in [(80, -80), (90, -81), (4_000_000, -81)] {
            let goal = (far, -far);
            let path = find_path(&map, &obstacles, &roads, &walker, (-10, 6), goal);
            assert_eq!(path.unwrap().last(), Some(&(80, last)), "{far}");
        }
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

    #[test]
    fn the_estimate_never_falls_by_more_than_a_step_costs() {
        // What lets a search stop early (`run_search`): from a cell to any
        // cell beside it, the estimate falls by no more than the step onto
        // that cell costs. Checked for every step on the map, with roads
        // laid about, to goals on roads and off them.
        let mut next = sequence(77);
        let mut worlds: Vec<(GameMap, Roads)> = Vec::new();
        for seed in 1..=2 {
            let map = GameMap::generate(MapKind::Open, seed, 56);
            let (_, roads) = scattered(&map, &mut next);
            worlds.push((map, roads));
        }
        // And one with more separate roads than the estimate keeps apart
        // (`REACH_BOXES`): short ones, far from each other.
        let map = GameMap::generate(MapKind::Open, 3, 96);
        let stubs: Vec<(i32, i32)> = (-3..=3)
            .flat_map(|i| (-3..=3).map(move |j| (i * 26, j * 26)))
            .flat_map(|(x, z)| [(x, z), (x + 1, z), (x + 1, z + 1)])
            .collect();
        let roads = roads_on(&map, stubs);
        assert_eq!(roads.reach().boxes.len(), REACH_BOXES);
        worlds.push((map, roads));

        let mut onto_roads = 0;
        for (map, roads) in &worlds {
            // Two cells further than the arrays go: beside a goal at the edge
            // of the map, those are asked about as well.
            let edge = edge_of(map) + 2;
            let side = (2 * edge + 1) as usize;
            let at = |cell: Cell| (cell.1 + edge) as usize * side + (cell.0 + edge) as usize;
            let road_cells: Vec<Cell> = (-edge..=edge)
                .flat_map(|z| (-edge..=edge).map(move |x| (x, z)))
                .filter(|&cell| on_road(roads, cell))
                .collect();
            for i in 0..8 {
                let goal = if i % 2 == 0 {
                    (next(2 * edge) - edge, next(2 * edge) - edge)
                } else {
                    road_cells[next(road_cells.len() as i32) as usize]
                };
                let mut estimate = Estimate::new(roads.reach(), map, goal);
                assert_eq!(estimate.from(goal), 0);
                let estimates: Vec<u32> = (-edge..=edge)
                    .flat_map(|z| (-edge..=edge).map(move |x| (x, z)))
                    .map(|cell| estimate.from(cell))
                    .collect();
                for z in 1 - edge..edge {
                    for x in 1 - edge..edge {
                        for (dx, dz) in STEPS {
                            let to = (x + dx, z + dz);
                            let road = on_road(roads, to);
                            let step = match (dx != 0 && dz != 0, road) {
                                (false, false) => STRAIGHT,
                                (true, false) => DIAGONAL,
                                (false, true) => ROAD_STRAIGHT,
                                (true, true) => ROAD_DIAGONAL,
                            };
                            assert!(
                                estimates[at((x, z))] <= step + estimates[at(to)],
                                "from {:?} to {to:?}, going to {goal:?}",
                                (x, z)
                            );
                            onto_roads += usize::from(road);
                        }
                    }
                }
            }
        }
        assert!(onto_roads > 10_000, "{onto_roads}");
    }

    /// The search [`run_search`] describes that runs on to its end, written
    /// down plainly: every question is asked again each time, and the queue
    /// is a sorted set.
    fn search_plainly(
        map: &GameMap,
        obstacles: &Obstacles,
        roads: &Roads,
        walker: &Walker,
        start: Cell,
        goal: Cell,
    ) -> (Option<Vec<Cell>>, usize) {
        let straight = |cell: Cell| octile(cell, goal, STRAIGHT, DIAGONAL);
        let reach = roads.reach();
        let to_goal: Vec<u32> = (0..reach.boxes.len())
            .map(|a| {
                let chain = &reach.chain[a * reach.boxes.len()..];
                let by = reach.boxes.iter().zip(chain);
                by.map(|(b, chain)| chain + b.steps_from(goal)).min()
            })
            .map(Option::unwrap)
            .collect();
        let mut coasts = coasts::Coasts::default();
        let mut guide = coasts.guide(map, roads, walker.domain, start, goal);
        let by_walk = guide.is_some();
        let mut estimate = |cell: Cell| {
            if let Some(guide) = guide.as_mut() {
                return guide.estimate(cell);
            }
            let off_road = reach.boxes.iter().zip(&to_goal);
            let fewest =
                off_road.map(|(b, to_goal)| b.steps_from(cell).saturating_sub(1) + to_goal);
            let on_road = octile(cell, goal, ROAD_STRAIGHT, ROAD_DIAGONAL);
            fewest.min().map_or(straight(cell), |fewest| {
                straight(cell).min(on_road + fewest * OFF_ROAD_EXTRA)
            })
        };
        let left = estimate(start);
        let long = if by_walk { left } else { straight(start) } > LONG_WALK;
        let raised = |left: u32| left * if long { LONG_WALK_WEIGHT } else { 100 } / 100;
        let free = |cell: Cell| cell == start || cell_free(map, obstacles, walker, cell);
        // What each cell costs, and the one before it.
        let mut known = HashMap::from([(start, (0, start))]);
        let mut open = BTreeSet::from([(raised(left), left, start, 0)]);
        let (mut closest, mut expanded, mut stale) = ((u32::MAX, start), 0, 0);
        while let Some((_, left, cell, cost)) = open.pop_first() {
            if cost > known[&cell].0 {
                stale += 1;
                continue;
            }
            if cell == goal {
                closest.1 = goal;
                break;
            }
            let away = straight(cell).max(if by_walk { left } else { 0 });
            if away < closest.0 {
                closest = (away, cell);
            }
            expanded += 1;
            if expanded > MAX_EXPANSIONS {
                break;
            }
            for (dx, dz) in STEPS {
                let next = (cell.0 + dx, cell.1 + dz);
                if !may_step(free, cell, (dx, dz)) {
                    continue;
                }
                let edge = at_the_edge(map, walker.domain, next);
                let edge = if edge { AT_THE_EDGE } else { 0 };
                let through = cost + path_cost(roads, cell, &[next]) + edge;
                if known.get(&next).is_none_or(|&(cost, _)| through < cost) {
                    known.insert(next, (through, cell));
                    let left = estimate(next);
                    open.insert((through + raised(left), left, next, through));
                }
            }
        }
        let mut path = vec![closest.1];
        while path[path.len() - 1] != start {
            path.push(known[&path[path.len() - 1]].1);
        }
        path.pop();
        path.reverse();
        let expanded = expanded + stale / STALE_TO_A_CELL;
        ((!path.is_empty()).then_some(path), expanded)
    }

    #[test]
    fn a_queue_gives_the_least_first() {
        let mut next = sequence(3);
        let mut queue = Queue::default();
        let mut sorted: BTreeSet<u64> = BTreeSet::new();
        let mut emptied = 0;
        for turn in 0..20_000 {
            // It grows for a while, then shrinks until nothing is left.
            let key = next(1 << 30) as u64;
            match next(5) + 2 * (turn / 500 % 2) {
                0..3 if sorted.insert(key) => queue.push(key),
                3 if !sorted.is_empty() && !sorted.contains(&key) => {
                    sorted.pop_first();
                    sorted.insert(key);
                    queue.replace_first(key);
                }
                4.. => {
                    sorted.pop_first();
                    queue.pop_first();
                }
                _ => {}
            }
            assert_eq!(queue.first(), sorted.first().copied());
            assert_eq!(queue.0.len(), sorted.len());
            emptied += usize::from(turn > 0 && sorted.is_empty());
        }
        assert!(emptied >= 10, "{emptied}");
    }

    #[test]
    fn a_search_finds_what_the_plain_one_does_and_costs_the_same() {
        // How much a search costs decides which units get their paths in a
        // tick, so it is as much a part of the match as the path.
        let mut next = sequence(808);
        // Those that got there, those that ran out, and long walks: the test
        // can't pass without some of each.
        let (mut reached, mut ran_out, mut long) = (0, 0, 0);
        for (kind, seed) in [
            (MapKind::Open, 11),
            (MapKind::Riverlands, 12),
            (MapKind::TwinBays, 13),
            (MapKind::Islands, 14),
        ] {
            let map = GameMap::generate(kind, seed, 64);
            let (obstacles, roads) = scattered(&map, &mut next);
            let edge = edge_of(&map);
            for walk in 0..24 {
                let domain =
                    [Domain::Land, Domain::Land, Domain::Amphibious, Domain::Sea][walk % 4];
                let mut spot = |far: i32| (next(2 * far + 1) - far, next(2 * far + 1) - far);
                // Now and then from off the map, and every other walk is a
                // short one.
                let start = spot(if walk % 8 == 5 { edge + 1 } else { edge - 8 });
                let near = spot(40);
                let goal = if walk % 2 == 0 {
                    spot(edge)
                } else {
                    (start.0 + near.0, start.1 + near.1)
                };
                let (x, z) = cell_centre(start);
                let mut walker = Walker::new(&obstacles, None, x, z).on(domain);
                if walk % 5 == 0 {
                    walker.escape = Some(start);
                }
                if start == goal {
                    continue;
                }
                let (_, found) = search_both_ways(&map, &obstacles, &roads, &walker, start, goal);
                let plain = search_plainly(&map, &obstacles, &roads, &walker, start, goal);
                assert_eq!(found, plain, "{kind:?} {start:?} -> {goal:?} as {walker:?}");
                let ended = plain.0.is_some_and(|cells| cells.last() == Some(&goal));
                reached += usize::from(ended);
                ran_out += usize::from(plain.1 > MAX_EXPANSIONS);
                long += usize::from(octile(start, goal, STRAIGHT, DIAGONAL) > LONG_WALK);
            }
        }
        assert!(
            reached >= 25 && ran_out >= 10 && long >= 20,
            "{reached} {ran_out} {long}"
        );
    }

    #[test]
    fn a_search_round_the_water_finds_what_the_plain_one_does_too() {
        let mut next = sequence(809);
        for (kind, seed) in [
            (MapKind::Riverlands, 12),
            (MapKind::TwinBays, 13),
            (MapKind::Islands, 14),
        ] {
            let map = GameMap::generate(kind, seed, 64);
            let (obstacles, roads) = scattered(&map, &mut next);
            let far = edge_of(&map) - 8;
            let mut coasts = coasts::Coasts::default();
            // Only one walk in twenty or so has water in its way, and gets
            // there all the same: a river or a bay for a unit on foot, land
            // for a ship.
            let mut round = 0;
            for turn in 0.. {
                assert!(turn < 4000, "only {round} round the water on {kind:?}");
                let domain = [Domain::Land, Domain::Sea][turn % 2];
                let mut spot = || (next(2 * far + 1) - far, next(2 * far + 1) - far);
                let (start, goal) = (spot(), spot());
                coasts.forget();
                let guide = coasts.guide(&map, &roads, domain, start, goal);
                if start == goal || guide.is_none() {
                    continue;
                }
                let (x, z) = cell_centre(start);
                let walker = Walker::new(&obstacles, None, x, z).on(domain);
                let (_, found) = search_both_ways(&map, &obstacles, &roads, &walker, start, goal);
                let plain = search_plainly(&map, &obstacles, &roads, &walker, start, goal);
                assert_eq!(found, plain, "{kind:?} {start:?} -> {goal:?} as {walker:?}");
                round += 1;
                if round == 8 {
                    break;
                }
            }
        }
    }

    /// A search both ways: stopping early, then running on.
    type BothWays = ((Option<Vec<Cell>>, usize), (Option<Vec<Cell>>, usize));

    fn search_both_ways(
        map: &GameMap,
        obstacles: &Obstacles,
        roads: &Roads,
        walker: &Walker,
        start: Cell,
        goal: Cell,
    ) -> BothWays {
        let search = |stops_early: bool| {
            SCRATCH.with_borrow_mut(|scratch| {
                // As in a tick of its own.
                scratch.coasts.forget();
                run_search(
                    scratch,
                    map,
                    obstacles,
                    roads,
                    walker,
                    start,
                    goal,
                    stops_early,
                )
            })
        };
        (search(true), search(false))
    }

    /// Trees on every tile `out` tiles from (x, z), along either axis: a
    /// ring nobody walks through, unless the tree numbered `gap` is left
    /// out.
    fn ring(x: i32, z: i32, out: i32, gap: Option<i32>) -> Vec<(f32, f32, f32)> {
        let tree = shared::ResourceType::Wood.solid_half();
        (-out..=out)
            .flat_map(|dz| (-out..=out).map(move |dx| (dx, dz)))
            .filter(|&(dx, dz)| dx.abs().max(dz.abs()) == out)
            .enumerate()
            .filter(|&(i, _)| gap != Some(i as i32))
            .map(|(_, (dx, dz))| ((x + dx) as f32, (z + dz) as f32, tree))
            .collect()
    }

    fn solid(solids: Vec<(f32, f32, f32)>) -> Obstacles {
        let mut obstacles = Obstacles::default();
        obstacles.set(
            solids
                .into_iter()
                .enumerate()
                .map(|(i, (x, z, half))| (EntityId(i as u64 + 1), x, z, half))
                .collect(),
        );
        obstacles
    }

    #[test]
    fn a_search_that_falls_short_knows_whether_the_unit_is_shut_in() {
        let (map, roads, walker) = (open_map(), Roads::default(), Walker::default());
        let goal = cell_of(30.0, 0.0);
        let mut said = Vec::new();
        // In the middle of ever larger yards, with trees all round.
        for out in 1..=20 {
            let obstacles = solid(ring(0, 0, out, None));
            let start = cell_of(0.0, 0.0);
            let (path, _, shut_in) =
                find_path_counting(&map, &obstacles, &roads, &walker, start, goal);
            assert_ne!(path.and_then(|cells| cells.last().copied()), Some(goal));
            let looked = hemmed_in(&map, &obstacles, &walker, start);
            assert_eq!(shut_in, Some(looked), "{out}");
            said.push(looked);
        }
        // The small ones count as shut in, the large ones don't.
        assert!(said.is_sorted_by(|a, b| a >= b));
        assert!(said[0] && !said[19]);
        // From off the map there is no search, and nothing to be known by it.
        let off = (500, 0);
        let nothing = Obstacles::default();
        let (.., shut_in) = find_path_counting(&map, &nothing, &roads, &walker, off, goal);
        assert_eq!(shut_in, None);
    }

    #[test]
    fn a_goal_shut_in_among_trees_is_given_up_on_soon() {
        let map = GameMap::generate(MapKind::Open, 1, 96);
        let roads = Roads::default();
        let walker = Walker::default();
        let goal = cell_of(0.0, 0.0);
        // In a gap among four trees, and in a clearing with trees all round.
        for obstacles in [pocket(), solid(ring(0, 0, 3, None))] {
            assert!(cell_free(&map, &obstacles, &walker, goal));
            for start in [
                cell_of(-20.0, 3.0),
                cell_of(9.0, -30.0),
                cell_of(40.0, 12.0),
            ] {
                let ((soon, expanded), (late, in_full)) =
                    search_both_ways(&map, &obstacles, &roads, &walker, start, goal);
                assert_eq!(soon, late);
                let cells = soon.expect("as far as the trees");
                assert_ne!(cells.last(), Some(&goal));
                // Running on, it spends every expansion it has.
                assert!(in_full > MAX_EXPANSIONS, "{in_full}");
                assert!(expanded * 8 < in_full, "{expanded}");
            }
            // A long walk is planned with a raised estimate, which doesn't
            // settle a cell by the time it is expanded: it runs on.
            let start = cell_of(-70.0, 3.0);
            let ((soon, expanded), (late, in_full)) =
                search_both_ways(&map, &obstacles, &roads, &walker, start, goal);
            assert_eq!(soon, late);
            assert_eq!(expanded, in_full);
        }

        // In a yard too big to count as shut in, to a gap among trees in
        // the same yard: the search that runs on stops when it has been all
        // over the yard, the other long before.
        let mut solids = ring(0, 0, 14, None);
        solids.extend(ring(5, 0, 1, None));
        let obstacles = solid(solids);
        let (start, goal) = (cell_of(-6.0, 2.0), cell_of(5.0, 0.0));
        let ((soon, expanded), (late, in_full)) =
            search_both_ways(&map, &obstacles, &roads, &walker, start, goal);
        assert_eq!(soon, late);
        assert_ne!(soon.expect("as far as the trees").last(), Some(&goal));
        assert!(
            in_full > 2 * CLOSED_SPACE_CELLS && in_full < MAX_EXPANSIONS,
            "{in_full}"
        );
        assert!(expanded * 2 <= in_full, "{expanded} {in_full}");
        // A gap just outside the yard's wall is as far out of reach, but
        // the ground between the two is nearer it than the wall and open
        // to the rest of the map: too much to look over, so the search
        // runs on.
        let mut solids = ring(0, 0, 14, None);
        solids.extend(ring(17, 0, 1, None));
        let obstacles = solid(solids);
        let goal = cell_of(17.0, 0.0);
        let ((soon, expanded), (late, in_full)) =
            search_both_ways(&map, &obstacles, &roads, &walker, start, goal);
        assert_eq!(soon, late);
        assert_ne!(soon.expect("to the wall").last(), Some(&goal));
        assert_eq!(expanded, in_full);
        // With a way into the gap in the yard, the goal is reached.
        let mut solids = ring(0, 0, 14, None);
        solids.extend(ring(5, 0, 1, Some(4)));
        let obstacles = solid(solids);
        let goal = cell_of(5.0, 0.0);
        let ((soon, _), (late, _)) =
            search_both_ways(&map, &obstacles, &roads, &walker, start, goal);
        assert_eq!(soon, late);
        assert_eq!(soon.expect("in through the gap").last(), Some(&goal));
    }

    #[test]
    fn a_goal_shut_in_at_the_edge_of_the_map_is_given_up_on_too() {
        // Whether it is shut in is asked of the cells round it, and some of
        // those are off the map.
        let map = GameMap::generate(MapKind::Open, 1, 96);
        let roads = roads_on(&map, (-12..=12).map(|x| (x, 0)));
        let walker = Walker::default();
        for (x, z) in [(94, 94), (-94, 0), (0, -94)] {
            let obstacles = solid(ring(x, z, 1, None));
            let goal = cell_of(x as f32, z as f32);
            let start = cell_of(x as f32 * 0.8, z as f32 * 0.8);
            let ((soon, expanded), (late, in_full)) =
                search_both_ways(&map, &obstacles, &roads, &walker, start, goal);
            assert_eq!(soon, late);
            assert_ne!(soon.expect("as far as the trees").last(), Some(&goal));
            assert!(expanded * 8 < in_full, "{expanded} {in_full}");
        }
    }

    #[test]
    fn a_search_that_stops_early_finds_the_path_of_one_that_runs_on() {
        let mut next = sequence(515);
        // Walks compared, those that didn't reach their goal, and those of
        // them the early stop cut short: the test can't pass without both
        // kinds.
        let (mut walks, mut reached, mut unreached, mut cut_short) = (0, 0, 0, 0);
        for (kind, seed) in [
            (MapKind::Open, 5),
            (MapKind::Open, 6),
            (MapKind::EastWest, 7),
        ] {
            let map = GameMap::generate(kind, seed, 72);
            // Woods, buildings and roads, and rings of trees of every size
            // on top of them: some shut, some with a way in, the largest
            // round more ground than counts as a small closed space.
            let (scattered, roads) = scattered(&map, &mut next);
            let mut solids: Vec<(f32, f32, f32)> = scattered
                .solids()
                .map(|&(_, x, z, half)| (x, z, half))
                .collect();
            let span = 2 * map.half() - 40;
            let mut middles: Vec<Cell> = Vec::new();
            for i in 0..10 {
                let (x, z) = (next(span) - span / 2, next(span) - span / 2);
                let out = [1, 2, 3, 5, 9][i % 5];
                let gap = (i % 4 == 3).then(|| next(8 * out));
                solids.extend(ring(x, z, out, gap));
                middles.push(cell_of(x as f32, z as f32));
            }
            let obstacles = solid(solids);
            let edge = GRID_STEPS * map.half();
            let mut compare = |domain: Domain, escapes: bool, start: Cell, goal: Cell| {
                let start = (start.0.clamp(-edge, edge), start.1.clamp(-edge, edge));
                let (x, z) = cell_centre(start);
                let mut walker = Walker::new(&obstacles, None, x, z).on(domain);
                if escapes {
                    walker.escape = Some(start);
                }
                if start == goal || !domain.allows(&map, x, z) {
                    return;
                }
                let ((soon, expanded), (late, in_full)) =
                    search_both_ways(&map, &obstacles, &roads, &walker, start, goal);
                assert_eq!(
                    soon, late,
                    "{kind:?} {start:?} -> {goal:?} as {walker:?}: {expanded} {in_full}"
                );
                assert!(expanded <= in_full);
                walks += 1;
                if late.is_some_and(|cells| cells.last() == Some(&goal)) {
                    reached += 1;
                    assert_eq!(expanded, in_full);
                } else {
                    unreached += 1;
                    cut_short += usize::from(expanded < in_full);
                }
            };
            // To the middle of each ring, or a cell beside it, from near
            // enough for the true estimate and now and then from further.
            for (i, &middle) in middles.iter().enumerate() {
                for walk in 0..4 {
                    let far = if (i + walk) % 7 == 6 { 140 } else { 56 };
                    let start = (
                        middle.0 + next(2 * far + 1) - far,
                        middle.1 + next(2 * far + 1) - far,
                    );
                    let goal = (middle.0 + next(3) - 1, middle.1 + next(3) - 1);
                    compare(Domain::Land, walk == 3, start, goal);
                    // And out of it again.
                    if walk == 0 {
                        compare(Domain::Land, false, goal, start);
                    }
                }
            }
            // Between any two places, by land and by water.
            for walk in 0..16 {
                let domain =
                    [Domain::Land, Domain::Land, Domain::Amphibious, Domain::Sea][walk % 4];
                let start = (next(2 * edge) - edge, next(2 * edge) - edge);
                let goal = (next(2 * edge) - edge, next(2 * edge) - edge);
                compare(domain, walk % 5 == 0, start, goal);
            }
        }
        assert!(
            walks >= 120 && reached >= 40 && unreached >= 40 && cut_short >= 25,
            "{walks} {reached} {unreached} {cut_short}"
        );
    }
}
