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

mod coasts;

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet};

use bevy_ecs::prelude::*;
use shared::{BuildingType, Domain, EntityId, GameMap, LandRegions, PlayerId, GRID_STEPS};

use crate::components::*;
use crate::systems::roads::Roads;
use crate::world::WorldMap;

/// How far a unit's centre keeps from a building's edge, in tiles. Claims
/// look for standing room by the same rule (`shared::claim_nodes`).
pub const UNIT_RADIUS: f32 = shared::UNIT_RADIUS;
/// Cells A* may expand before giving up (the unit then walks straight).
pub(crate) const MAX_EXPANSIONS: usize = 24_000;
/// How many cells of searching a player's units may be behind by
/// ([`PathWork`]): sixteen searches that go the whole way. Two hundred
/// soldiers sent from one base to another plan about six hundred cells
/// each, a third of it, and in long matches between hard computer opponents
/// no player came to an eighth of it.
pub(crate) const WORK_AT_ONCE: u32 = 16 * MAX_EXPANSIONS as u32;
/// How far behind a player's units may be for one whose last search fell
/// short of its goal ([`Unreached`]) to be planned: half of
/// [`WORK_AT_ONCE`], so the other half is always there for the rest.
pub(crate) const WORK_FOR_UNREACHED: u32 = WORK_AT_ONCE / 2;
/// How many cells of searching a player's units get in one tick, however
/// little they are behind: eight searches that go the whole way.
pub(crate) const WORK_IN_A_TICK: u32 = 8 * MAX_EXPANSIONS as u32;
/// How many cells of searching a player gets back each tick: one search that
/// goes the whole way.
pub(crate) const WORK_PER_TICK: u32 = MAX_EXPANSIONS as u32;
/// What planning a path costs before its search expands a cell.
pub(crate) const WORK_TO_PLAN: u32 = 32;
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
    /// The gates among them, and whose each is: it lets only their units
    /// through.
    gates: BTreeMap<EntityId, PlayerId>,
}

impl Obstacles {
    /// Set the gates among what blocks, and whose each is.
    pub fn set_gates(&mut self, gates: BTreeMap<EntityId, PlayerId>) {
        if gates != self.gates {
            self.gates = gates;
        }
    }

    /// Whether `building` is a gate that lets `player`'s units through.
    pub fn opens_for(&self, building: EntityId, player: Option<PlayerId>) -> bool {
        player.is_some() && self.gates.get(&building).copied() == player
    }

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
pub fn obstacle_system(
    mut obstacles: ResMut<Obstacles>,
    buildings: Query<(&SimEntity, &SimPosition, &Building, &Owner)>,
    nodes: Query<(&SimEntity, &SimPosition, &ResourceNode)>,
) {
    let gates: BTreeMap<EntityId, PlayerId> = buildings
        .iter()
        .filter(|(.., b, _)| b.building_type == BuildingType::Gate)
        .map(|(sim, .., owner)| (sim.id, owner.player_id))
        .collect();
    obstacles.set_gates(gates);
    let mut list: Vec<(EntityId, f32, f32, f32)> = buildings
        .iter()
        .filter(|(_, _, b, _)| b.building_type != BuildingType::Farm)
        .map(|(sim, pos, b, _)| (sim.id, pos.x, pos.z, b.footprint as f32 / 2.0))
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

/// How much searching for paths each player's units have had lately, in
/// cells expanded.
///
/// A search that cannot reach its goal expands [`MAX_EXPANSIONS`] cells, and
/// an order is a few bytes: a player who sent every unit somewhere out of
/// reach again and again had the sim searching for longer than a tick lasts,
/// and the match fell behind for everyone in it. So each player's units get
/// only so much. What they are behind by falls by [`WORK_PER_TICK`] a tick,
/// and while it stands at [`WORK_AT_ONCE`] or more, or they have had
/// [`WORK_IN_A_TICK`] this tick, their units that need a path wait for one
/// ([`PathDue`]). One that waits heads straight for where it was sent
/// meanwhile and stands at whatever is in its way (`movement_system`), so
/// an army sent a long way all sets off together, and each unit turns on to
/// its own path as it gets it. Another player's units are planned as ever.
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
    ),
    Or<(Changed<MoveTarget>, With<Repath>, With<PathDue>)>,
>;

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
/// unit waits its turn ([`PathDue`]), heading straight for where it was
/// sent meanwhile.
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
                // Its last path was to somewhere else, or ran into
                // something (and `Repath` stays, for when its turn comes).
                commands
                    .entity(entity)
                    .remove::<Path>()
                    .insert(PathDue { since: now });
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
        let start = cell_of(pos.x, pos.z);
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
        let (mut found, mut cells) =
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
        if !reaches(&found) && hemmed_in(&map.0, &obstacles, &walker, start) {
            walker.escape = Some(start);
            let again = find_path_counting(&map.0, &obstacles, &roads, &walker, start, aim);
            found = again.0;
            cells += again.1;
        }
        if let Some(player) = player {
            *had.entry(player).or_default() += work.spend(player, cells);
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

    /// Whether this search has found a way to `cell`.
    fn reached(&self, cell: Cell) -> bool {
        self.index(cell)
            .is_some_and(|at| self.stamp[at] == self.search && self.cost[at] != u32::MAX)
    }

    /// Whether `walker` can get to no cell nearer `goal` than `nearest`, a
    /// distance as [`run_search`] measures it (off-road prices): whether
    /// every free cell that near is shut in, with the goal or without, away
    /// from everything the search has reached.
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
        map: &GameMap,
        obstacles: &Obstacles,
        walker: &Walker,
        start: Cell,
        goal: Cell,
        nearest: u32,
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
                if octile(cell, goal, STRAIGHT, DIAGONAL) < nearest
                    && self.is_free(map, obstacles, walker, start, cell)
                {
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
                let mut free = |cell: Cell| self.is_free(map, obstacles, walker, start, cell);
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
/// cheapest. On the regional maps, detours over twice the direct distance
/// can use an additional factor of 1.25 while turning around the coast.
///
/// What it knows of each cell is kept in arrays ([`Scratch`]) rather than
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
    find_path_counting(map, obstacles, roads, walker, start, goal).0
}

/// [`find_path`], and how many cells the search expanded.
fn find_path_counting(
    map: &GameMap,
    obstacles: &Obstacles,
    roads: &Roads,
    walker: &Walker,
    start: Cell,
    goal: Cell,
) -> (Option<Vec<Cell>>, usize) {
    if start == goal {
        return (Some(vec![goal]), 0);
    }
    SCRATCH.with_borrow_mut(|scratch| search(scratch, map, obstacles, roads, walker, start, goal))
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
    run_search(s, map, obstacles, roads, walker, start, goal, true)
}

/// [`search`]. With `stops_early` it stops as soon as going on could not
/// change its answer; without, it goes on until it has reached the goal, run
/// out of cells or spent its expansions. The path is the same either way (a
/// test compares them).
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
    s.begin(map, start);
    // How far from the goal a cell is, roads aside.
    let distance = |cell: Cell| octile(cell, goal, STRAIGHT, DIAGONAL);
    let estimate = Estimate::new(roads.reach(), goal);
    let guide = coasts::Guide::new(map, roads, walker.domain, start, goal);
    let detour = guide.as_ref().map_or(0, |g| g.bound(start, false));
    let long = distance(start).max(detour) > LONG_WALK;
    let weight = if long { LONG_WALK_WEIGHT } else { 100 };
    // Across a deep inlet the direct estimate points at the far bank
    // while the terrain estimate points upstream. Keep the latter in
    // charge through the turn. Cap the extra weight at 25% of the bound.
    let turn = if long && detour > distance(start) * 2 {
        guide.as_ref().map_or(0, coasts::Guide::end_distance)
    } else {
        0
    };
    let estimate = |cell: Cell| {
        let via = guide.as_ref().map_or(0, |g| g.bound(cell, long));
        estimate.from(cell).max(via + turn.min(via / 4)) * weight / 100
    };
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
    // How many cells to expand before asking whether the goal is shut off.
    let mut ask_at = if stops_early && weight == 100 {
        ASK_IF_SHUT_OFF
    } else {
        usize::MAX
    };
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
        if expanded >= ask_at {
            if s.nothing_nearer(map, obstacles, walker, start, goal, closest.0) {
                break;
            }
            ask_at *= 2;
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

/// How many of a line's points [`smooth`] tries first, around where the
/// line before it was blocked.
const BLOCKED_AGAIN: i32 = 3;

/// Cut a cell path down to the corners that matter: from each point, skip
/// ahead to the furthest cell in a straight, clear line.
///
/// The path is smoothed a stretch at a time, a stretch being cells all on
/// road or all off it, so the waypoints still join and leave a road where
/// the path does. Along a road, a line must stay on the road, so a unit
/// follows a road round its corners instead of cutting across.
///
/// A line is clear when every point checked along it is ([`line_points`]),
/// whatever order they are looked at in. From one point the lines are tried
/// to the far end of the stretch first and then to each cell before it, so
/// each is close to the last, and what blocked the last usually blocks this
/// one about as far along. Those points are looked at first: a long path
/// through woods would otherwise walk every line up to the same tree, for
/// each of its hundreds of cells.
fn smooth(
    map: &GameMap,
    obstacles: &Obstacles,
    roads: &Roads,
    walker: &Walker,
    from: (f32, f32),
    cells: &[Cell],
) -> Vec<(f32, f32)> {
    smooth_counting(map, obstacles, roads, walker, from, cells).0
}

/// [`smooth`], and how many points it looked at.
fn smooth_counting(
    map: &GameMap,
    obstacles: &Obstacles,
    roads: &Roads,
    walker: &Walker,
    from: (f32, f32),
    cells: &[Cell],
) -> (Vec<(f32, f32)>, usize) {
    let mut waypoints = Vec::new();
    let looked_at = std::cell::Cell::new(0);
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
        let mut furthest = i;
        // How far from `at` the last line was blocked, in tiles.
        let mut blocked_at: Option<f32> = None;
        for j in (i + 1..=end).rev() {
            let next = cell_centre(cells[j]);
            let length = shared::distance(at.0, at.1, next.0, next.1);
            let steps = line_steps(length);
            // Whether the line may pass one of its points without squeezing
            // diagonally between two blocked cells that touch only at a corner.
            let passes = |point: i32| {
                looked_at.set(looked_at.get() + 1);
                let (px, pz) = line_point(at, next, steps, point - 1);
                let (x, z) = line_point(at, next, steps, point);
                step_free(map, obstacles, walker, px, pz, x, z) && (!road || roads.at(x, z))
            };
            let again = blocked_at.and_then(|tiles| {
                // The point that far along this line (any, for a line of no
                // length), and a couple after it: the first blocked point
                // of a line is just inside whatever blocks it, and this
                // line may meet that a little further on.
                let about = ((tiles / length * steps as f32) as i32).clamp(1, steps);
                (0..BLOCKED_AGAIN)
                    .map(|deeper| (about + 2 * deeper).min(steps))
                    .find(|&point| !passes(point))
            });
            let blocked = again.or_else(|| (1..=steps).find(|&point| !passes(point)));
            match blocked {
                Some(point) => blocked_at = Some(length * point as f32 / steps as f32),
                None => {
                    furthest = j;
                    break;
                }
            }
        }
        at = cell_centre(cells[furthest]);
        waypoints.push(at);
        i = furthest + 1;
    }
    (waypoints, looked_at.get())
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
    fn ships_sail_into_riverlands_and_only_boats_cross_the_channel() {
        let obstacles = Obstacles::default();
        let roads = Roads::default();
        let ship = Walker::default().on(Domain::Sea);
        for seed in [1, 7, 23, 99] {
            let map = GameMap::generate(MapKind::Riverlands, seed, 256);
            // Centre of a single, undivided reach below the confluence.
            let z = 50;
            let channel: Vec<_> = (-256..=256)
                .filter(|&x| map.river(x, z).flow != [0, 0])
                .collect();
            let x = channel[channel.len() / 2];
            let goal = cell_of(x as f32, z as f32);
            let route =
                find_path(&map, &obstacles, &roads, &ship, cell_of(0., 240.), goal).unwrap();
            assert_eq!(route.last(), Some(&goal), "ship stopped short, seed {seed}");
            let left = ((channel[0] - 1) as f32, z as f32);
            let right = ((channel.last().unwrap() + 1) as f32, z as f32);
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
                walk.iter().any(|&(_, z)| z < -250),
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

    /// Whether a straight line from `a` to `b` stays on road all the way.
    fn keeps_to_road(roads: &Roads, a: (f32, f32), b: (f32, f32)) -> bool {
        line_points(a, b).all(|(x, z)| roads.at(x, z))
    }

    /// [`smooth`] the plain way, and how many points it looked at: every
    /// line checked from its first point to the first that is blocked,
    /// whatever the line before it ran into. `smooth` must give these
    /// waypoints.
    fn smooth_plainly(
        map: &GameMap,
        obstacles: &Obstacles,
        roads: &Roads,
        walker: &Walker,
        from: (f32, f32),
        cells: &[Cell],
    ) -> (Vec<(f32, f32)>, usize) {
        let looked_at = std::cell::Cell::new(0);
        // Whether every point checked along a line is `ok` (as `clear_line`
        // and `keeps_to_road`).
        let all_steps = |a: (f32, f32), b: (f32, f32), road: bool| {
            let steps = line_steps(shared::distance(a.0, a.1, b.0, b.1));
            (1..=steps).all(|point| {
                looked_at.set(looked_at.get() + 1);
                let (px, pz) = line_point(a, b, steps, point - 1);
                let (x, z) = line_point(a, b, steps, point);
                step_free(map, obstacles, walker, px, pz, x, z) && (!road || roads.at(x, z))
            })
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
            let mut furthest = i;
            for j in (i + 1..=end).rev() {
                let next = cell_centre(cells[j]);
                if all_steps(at, next, road) {
                    furthest = j;
                    break;
                }
            }
            at = cell_centre(cells[furthest]);
            waypoints.push(at);
            i = furthest + 1;
        }
        (waypoints, looked_at.get())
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
                let smoothed = smooth(&map, &obstacles, &roads, &walker, from, &cells);
                let (plain, _) = smooth_plainly(&map, &obstacles, &roads, &walker, from, &cells);
                assert_eq!(
                    smoothed, plain,
                    "{kind:?} {start:?} -> {goal:?} as {walker:?}"
                );
                // And as a blocked unit plans again: from its next cell.
                let first = cell_centre(cells[0]);
                assert_eq!(
                    smooth(&map, &obstacles, &roads, &walker, first, &cells[1..]),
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
    fn smoothing_a_long_way_through_woods_looks_at_few_points() {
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
        let (smoothed, looked_at) =
            smooth_counting(&map, &obstacles, &roads, &walker, from, &cells);
        assert!(smoothed.len() > 10, "{smoothed:?}");
        walk_is_clear(&map, &obstacles, from, &smoothed);
        let (plain, plainly_looked_at) =
            smooth_plainly(&map, &obstacles, &roads, &walker, from, &cells);
        assert_eq!(smoothed, plain);
        // The lines that are clear in full, and a point or two of each that
        // isn't.
        assert!(
            looked_at * 10 < plainly_looked_at,
            "{looked_at} against {plainly_looked_at} for {} cells",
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
            let edge = GRID_STEPS * map.half() + 4;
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
                let estimate = Estimate::new(roads.reach(), goal);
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
                .iter()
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
