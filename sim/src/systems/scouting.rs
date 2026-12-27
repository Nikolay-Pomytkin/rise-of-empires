//! What each player has seen of the map, and scouts that explore by
//! themselves.
//!
//! Fog of war is drawn by the client and is presentation. But a scout sent
//! to explore has to know where its owner has not looked yet, and no rule
//! may depend on what a client draws. So the sim keeps its own record
//! ([`Exploration`]), by the rule the client's fog uses: a tile has been
//! seen once it was within sight of one of the player's units or buildings,
//! or inside the player's own borders.
//!
//! A scout that is exploring ([`Explorer`]) makes for a tile it can get to
//! from which it would see something new ([`explore_system`]): among the
//! nearest such tiles, the one that shows the most for the walk. Near means
//! by the way there, around water it can't cross and whatever stands in the
//! way, not as the crow flies. A long way is walked a stretch at a time.
//! When no such tile is left it stops.
//!
//! Everything here is deterministic: tiles are visited in a fixed order,
//! scouts in id order, and distances are compared as sums of squares.

use std::collections::{BTreeMap, BTreeSet};

use bevy_ecs::prelude::*;
use shared::{Domain, EntityId, GameMap, PlayerId, Territory};

use crate::components::*;
use crate::data::{GameData, PlayerModifiers};
use crate::systems::pathfinding::{Obstacles, PathWork, UNIT_RADIUS};
use crate::systems::TerritoryMap;
use crate::world::{WorldMap, WORLD_HALF_EXTENT};

/// Side of an exploration cell, in tiles. What has been seen is kept per
/// tile; cells only make looking for what hasn't been cheap.
const CELL: usize = 4;
/// How far short of its full sight a scout counts on seeing from a tile it
/// walks to, in tiles: it may come to rest a little off the tile's centre.
const STANDING_SLACK: f32 = 0.75;
/// The longest stretch walked on one plan, in tiles. Short enough for
/// `find_path` to plan around whatever is in the way.
const LEG: usize = 24;
/// A scout this near the end of a stretch that is not its last plans the
/// next one, so it doesn't stop between them. In tiles.
const PLAN_AHEAD: f32 = 6.0;
/// Plans in a row that bring a scout no nearer its goal before it gives
/// that goal up.
const STALLS: u8 = 3;
/// How much farther than the nearest tile with something new in view a
/// scout will go for a better view, in tiles of walking.
const LOOK_FURTHER: u32 = 24;
/// Added to the walk when weighing a view against it, in tiles: without
/// it a sliver in view one step away would beat a wide view ten away.
const WALK_BIAS: u64 = 8;
/// Views are weighed as if a scout saw this much less far, in tiles, so
/// that one pass overlaps the next a little. Passes laid edge to edge
/// leave thin strips unseen between them, which cost more to come back
/// for than the overlap does.
const OVERLAP: f32 = 2.0;

/// The tile under grid position (x, z).
fn tile_of(x: f32, z: f32) -> (i32, i32) {
    ((x + 0.5).floor() as i32, (z + 0.5).floor() as i32)
}

/// Scrambles a tile's index, so that sums of them tell sets of tiles apart.
fn mix(index: u64) -> u64 {
    let mut z = index.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn bit(bits: &[u64], index: usize) -> bool {
    bits[index / 64] & (1 << (index % 64)) != 0
}

/// What one player has seen of the map.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    half: i32,
    side: usize,
    /// Cells along a side.
    cells: usize,
    /// One bit per tile, row-major by z then x, like the map's tiles.
    tiles: Vec<u64>,
    /// How many tiles of each cell are still unseen.
    unseen: Vec<u8>,
    /// How many tiles have been seen.
    count: u32,
    /// Stands for which tiles have been seen, whatever order they were seen
    /// in: the sum of a scramble of each one's index.
    digest: u64,
}

impl Seen {
    fn new(half: i32) -> Self {
        let half = half.max(0);
        let side = (half * 2 + 1) as usize;
        let cells = side.div_ceil(CELL);
        // Cells along the far edges hold fewer tiles.
        let across = |cell: usize| CELL.min(side - cell * CELL);
        let unseen = (0..cells * cells)
            .map(|i| (across(i / cells) * across(i % cells)) as u8)
            .collect();
        Self {
            half,
            side,
            cells,
            tiles: vec![0; (side * side).div_ceil(64)],
            unseen,
            count: 0,
            digest: 0,
        }
    }

    /// What a player has seen, from the runs [`Self::saved`] gave. `None`
    /// if they are not a map of this size's.
    fn restored(half: i32, saved: &[(u32, u64)]) -> Option<Self> {
        let mut seen = Self::new(half);
        let bits = words(saved, seen.tiles.len())?;
        for index in 0..seen.side * seen.side {
            if bit(&bits, index) {
                seen.mark(seen.tile_at(index));
            }
        }
        Some(seen)
    }

    /// The tiles seen, one bit each, as runs of words: all a saved match
    /// keeps, since the rest follows from it.
    fn saved(&self) -> Vec<(u32, u64)> {
        runs(&self.tiles)
    }

    fn on_map(&self, (x, z): (i32, i32)) -> bool {
        x.abs() <= self.half && z.abs() <= self.half
    }

    /// Where tile (x, z), which is on the map, is kept.
    fn index(&self, (x, z): (i32, i32)) -> usize {
        (z + self.half) as usize * self.side + (x + self.half) as usize
    }

    fn tile_at(&self, index: usize) -> (i32, i32) {
        (
            (index % self.side) as i32 - self.half,
            (index / self.side) as i32 - self.half,
        )
    }

    /// The exploration cell a tile on the map is in.
    fn cell_of(&self, (x, z): (i32, i32)) -> (i32, i32) {
        ((x + self.half) / CELL as i32, (z + self.half) / CELL as i32)
    }

    /// Whether the player has seen tile (x, z). Off the map there is
    /// nothing to see.
    pub fn has(&self, tile: (i32, i32)) -> bool {
        !self.on_map(tile) || bit(&self.tiles, self.index(tile))
    }

    /// Whether the player has seen the tile under grid position (x, z).
    pub(crate) fn at(&self, (x, z): (f32, f32)) -> bool {
        self.has(tile_of(x, z))
    }

    /// How many tiles the player has seen.
    pub fn count(&self) -> u32 {
        self.count
    }

    /// How many tiles the map has.
    pub fn total(&self) -> u32 {
        (self.side * self.side) as u32
    }

    fn mark(&mut self, tile: (i32, i32)) {
        let index = self.index(tile);
        if bit(&self.tiles, index) {
            return;
        }
        self.tiles[index / 64] |= 1 << (index % 64);
        self.count += 1;
        self.digest = self.digest.wrapping_add(mix(index as u64));
        let (cx, cz) = self.cell_of(tile);
        self.unseen[cz as usize * self.cells + cx as usize] -= 1;
    }

    /// See the whole map (the Cosmodrome's), keeping the count, each cell's
    /// unseen tiles and the digest as if every tile had been seen one by
    /// one. Nothing to do once it has all been seen.
    fn see_all(&mut self) {
        if self.count == self.total() {
            return;
        }
        for index in 0..self.side * self.side {
            if !bit(&self.tiles, index) {
                self.tiles[index / 64] |= 1 << (index % 64);
                self.digest = self.digest.wrapping_add(mix(index as u64));
            }
        }
        self.count = self.total();
        self.unseen.fill(0);
    }

    /// See every tile within `radius` of grid position (x, z): those whose
    /// centres are no farther than that.
    fn see(&mut self, x: f32, z: f32, radius: f32) {
        if !x.is_finite() || !z.is_finite() || !radius.is_finite() || radius < 0.0 {
            return;
        }
        let reach = radius.ceil() as i32;
        let (cx, cz) = tile_of(x, z);
        let limit = radius * radius;
        // The tiles seen of a row are one run around `cx`, the nearest of
        // them all: as wide as in the row before, give or take a few.
        let mut run = (cx, cx);
        for tz in (cz - reach).max(-self.half)..=(cz + reach).min(self.half) {
            let sees = |tx: i32| {
                let (dx, dz) = (tx as f32 - x, tz as f32 - z);
                dx * dx + dz * dz <= limit
            };
            if !sees(cx) {
                continue;
            }
            for (end, out) in [(&mut run.0, -1), (&mut run.1, 1)] {
                while *end != cx && !sees(*end) {
                    *end -= out;
                }
                while sees(*end + out) {
                    *end += out;
                }
            }
            self.mark_run(tz, run.0.max(-self.half), run.1.min(self.half));
        }
    }

    /// See the tiles `from` to `to` of row `z`, which is on the map. A unit
    /// on the move sees almost nothing new, so whole words of tiles seen
    /// already are passed over.
    fn mark_run(&mut self, z: i32, from: i32, to: i32) {
        if from > to {
            return;
        }
        let (mut at, last) = (self.index((from, z)), self.index((to, z)));
        while at <= last {
            let word = at / 64;
            let end = last.min(word * 64 + 63);
            let run = (u64::MAX >> (63 - (end - at))) << (at % 64);
            let mut new = run & !self.tiles[word];
            while new != 0 {
                let index = word * 64 + new.trailing_zeros() as usize;
                new &= new - 1;
                self.mark(self.tile_at(index));
            }
            at = end + 1;
        }
    }

    /// Whether a unit standing on `tile` that sees `reach` tiles would see
    /// a tile the player has not.
    ///
    /// `claimed` are the tiles other scouts are already going to, and how
    /// far each sees from there. What they will see doesn't count as
    /// unseen, and a tile within their sight is no place to stand: two
    /// scouts side by side see little more than one.
    fn reveals(&self, tile: (i32, i32), reach: f32, claimed: &[((i32, i32), f32)]) -> bool {
        let in_sight = |(x, z): (i32, i32)| {
            claimed.iter().any(|&((gx, gz), sight)| {
                let (dx, dz) = (x - gx, z - gz);
                (dx * dx + dz * dz) as f32 <= sight * sight
            })
        };
        if in_sight(tile) {
            return false;
        }
        let r = reach.ceil() as i32;
        let limit = reach * reach;
        let cell = |v: i32| ((v + self.half).clamp(0, self.side as i32 - 1)) as usize / CELL;
        for cz in cell(tile.1 - r)..=cell(tile.1 + r) {
            for cx in cell(tile.0 - r)..=cell(tile.0 + r) {
                if self.unseen[cz * self.cells + cx] == 0 {
                    continue;
                }
                for row in cz * CELL..((cz + 1) * CELL).min(self.side) {
                    for col in cx * CELL..((cx + 1) * CELL).min(self.side) {
                        let index = row * self.side + col;
                        if bit(&self.tiles, index) {
                            continue;
                        }
                        let (x, z) = self.tile_at(index);
                        let (dx, dz) = (x - tile.0, z - tile.1);
                        if (dx * dx + dz * dz) as f32 > limit {
                            continue;
                        }
                        if !in_sight((x, z)) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    /// About how many unseen tiles a unit standing on `tile` would see: the
    /// unseen tiles of the cells whose middles are within `reach`, less the
    /// cells other scouts will see (`claimed`, as for [`Self::reveals`]).
    /// For weighing one view against another, not for deciding whether
    /// there is one.
    fn gain(&self, tile: (i32, i32), reach: f32, claimed: &[((i32, i32), f32)]) -> u32 {
        let r = reach.ceil() as i32;
        let limit = reach * reach;
        let cell = |v: i32| ((v + self.half).clamp(0, self.side as i32 - 1)) as usize / CELL;
        let middle = |c: usize| (c * CELL) as f32 + (CELL as f32 - 1.0) / 2.0 - self.half as f32;
        let mut gain = 0;
        for cz in cell(tile.1 - r)..=cell(tile.1 + r) {
            for cx in cell(tile.0 - r)..=cell(tile.0 + r) {
                let unseen = self.unseen[cz * self.cells + cx];
                if unseen == 0 {
                    continue;
                }
                let (x, z) = (middle(cx), middle(cz));
                let (dx, dz) = (x - tile.0 as f32, z - tile.1 as f32);
                if dx * dx + dz * dz > limit {
                    continue;
                }
                let spoken_for = claimed.iter().any(|&((gx, gz), sight)| {
                    let (ex, ez) = (x - gx as f32, z - gz as f32);
                    ex * ex + ez * ez <= sight * sight
                });
                if !spoken_for {
                    gain += u32::from(unseen);
                }
            }
        }
        gain
    }

    /// For each cell, whether an unseen tile could be within `reach` of one
    /// of its tiles: whether any cell that near has unseen tiles. Rules
    /// most tiles out of [`Self::reveals`] at a glance.
    fn near_unseen(&self, reach: f32) -> Vec<bool> {
        let cells = self.cells;
        let within = (reach.max(0.0) / CELL as f32).ceil() as usize;
        let span = |c: usize| c.saturating_sub(within)..=(c + within).min(cells - 1);
        let mut along_x = vec![false; cells * cells];
        for cz in 0..cells {
            for cx in 0..cells {
                along_x[cz * cells + cx] = span(cx).any(|c| self.unseen[cz * cells + c] > 0);
            }
        }
        let mut near = vec![false; cells * cells];
        for cz in 0..cells {
            for cx in 0..cells {
                near[cz * cells + cx] = span(cz).any(|c| along_x[c * cells + cx]);
            }
        }
        near
    }
}

/// What every player has seen, as a saved match keeps it: the map's half
/// extent, and for each player (by id) one bit per tile, set for those seen,
/// row-major by z then x, 64 tiles to a word. Seen and unseen land both come
/// in long stretches, so the words are kept as runs: how many in a row, and
/// the word.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SavedSeen {
    pub half: i32,
    pub players: BTreeMap<u8, Vec<(u32, u64)>>,
}

/// `words` as runs of equal ones.
fn runs(words: &[u64]) -> Vec<(u32, u64)> {
    let mut runs: Vec<(u32, u64)> = Vec::new();
    for &word in words {
        match runs.last_mut() {
            Some((count, last)) if *last == word && *count < u32::MAX => *count += 1,
            _ => runs.push((1, word)),
        }
    }
    runs
}

/// The words `runs` stand for, if there are `len` of them.
fn words(runs: &[(u32, u64)], len: usize) -> Option<Vec<u64>> {
    let total: u64 = runs.iter().map(|&(count, _)| u64::from(count)).sum();
    if total != len as u64 {
        return None;
    }
    let mut words = Vec::with_capacity(len);
    for &(count, word) in runs {
        words.extend(std::iter::repeat_n(word, count as usize));
    }
    Some(words)
}

/// What every player has seen of the map so far.
#[derive(Resource, Clone, Debug)]
pub struct Exploration {
    half: i32,
    /// By player id.
    players: BTreeMap<u8, Seen>,
}

impl Default for Exploration {
    fn default() -> Self {
        Self::new(WORLD_HALF_EXTENT as i32)
    }
}

impl Exploration {
    /// Nothing seen yet, on a map of `half` tiles either side of the centre.
    pub fn new(half: i32) -> Self {
        Self {
            half,
            players: BTreeMap::new(),
        }
    }

    /// What `player` has seen, if anything.
    pub fn of(&self, player: PlayerId) -> Option<&Seen> {
        self.players.get(&player.0)
    }

    fn of_mut(&mut self, player: PlayerId) -> &mut Seen {
        let half = self.half;
        self.players
            .entry(player.0)
            .or_insert_with(|| Seen::new(half))
    }

    /// Whether `player` has seen the tile under grid position (x, z).
    pub fn has_seen(&self, player: PlayerId, x: f32, z: f32) -> bool {
        self.of(player).is_some_and(|seen| seen.has(tile_of(x, z)))
    }

    /// How many tiles `player` has seen.
    pub fn seen_tiles(&self, player: PlayerId) -> u32 {
        self.of(player).map_or(0, Seen::count)
    }

    /// `player` sees every tile within `radius` of grid position (x, z).
    pub fn see(&mut self, player: PlayerId, x: f32, z: f32, radius: f32) {
        self.of_mut(player).see(x, z, radius);
    }

    /// `player` sees the whole map.
    pub fn see_all(&mut self, player: PlayerId) {
        self.of_mut(player).see_all();
    }

    /// Every player knows their own land.
    pub fn see_territory(&mut self, territory: &Territory) {
        for claim in territory.claims() {
            let reach = claim.radius.ceil() as i32;
            let (cx, cz) = (claim.x.round() as i32, claim.z.round() as i32);
            let seen = self.of_mut(claim.owner);
            for z in cz - reach..=cz + reach {
                for x in cx - reach..=cx + reach {
                    if seen.on_map((x, z)) && territory.owner(x, z) == Some(claim.owner) {
                        seen.mark((x, z));
                    }
                }
            }
        }
    }

    /// What everyone has seen, for a saved match.
    pub(crate) fn saved(&self) -> SavedSeen {
        SavedSeen {
            half: self.half,
            players: self
                .players
                .iter()
                .map(|(&id, seen)| (id, seen.saved()))
                .collect(),
        }
    }

    /// The record [`Self::saved`] was made from. `None` if the bits are not
    /// a map of that size's.
    pub(crate) fn restored(saved: &SavedSeen) -> Option<Self> {
        let mut players = BTreeMap::new();
        for (&id, bits) in &saved.players {
            players.insert(id, Seen::restored(saved.half, bits)?);
        }
        Some(Self {
            half: saved.half.max(0),
            players,
        })
    }

    /// For the state hash: each player's id, how many tiles they have seen,
    /// and which ([`Seen::digest`]).
    pub fn fingerprint(&self) -> Vec<[u64; 3]> {
        self.players
            .iter()
            .map(|(&id, seen)| [u64::from(id), u64::from(seen.count), seen.digest])
            .collect()
    }

    /// Everything seen by `player` except the tiles within `radius` of
    /// (x, z), for tests of what a scout does when little is left.
    #[cfg(test)]
    pub(crate) fn see_all_but(&mut self, player: PlayerId, x: f32, z: f32, radius: f32) {
        let seen = self.of_mut(player);
        for tz in -seen.half..=seen.half {
            for tx in -seen.half..=seen.half {
                let (dx, dz) = (tx as f32 - x, tz as f32 - z);
                if dx * dx + dz * dz > radius * radius {
                    seen.mark((tx, tz));
                }
            }
        }
    }
}

/// Record what every player's units and buildings see. Only those that
/// moved, are new, or changed hands are looked at: nothing else sees
/// anything it has not seen already.
pub fn exploration_system(
    map: Res<WorldMap>,
    territory: Res<TerritoryMap>,
    game_data: Res<GameData>,
    mut exploration: ResMut<Exploration>,
    mut ruins: ResMut<crate::Ruins>,
    tick: Res<crate::TickScheduler>,
    moved: Query<
        (&Owner, &SimPosition, Option<&Unit>, Option<&Building>),
        // A unit promoted to a tier that sees further looks again.
        Or<(Changed<SimPosition>, Changed<Owner>, Changed<Unit>)>,
    >,
    everyone: Query<(&Owner, &SimPosition, Option<&Unit>, Option<&Building>)>,
    sim_world: Res<crate::world::SimWorld>,
    wonders: Query<(&SimPosition, &Building), (With<Wonder>, Without<UnderConstruction>)>,
    modifiers: Res<PlayerModifiers>,
) {
    // A map of another size: start over, and look again from everything
    // there is, moved or not.
    let fresh = exploration.half != map.0.half();
    if fresh {
        *exploration = Exploration::new(map.0.half());
    }
    if fresh || territory.is_changed() {
        exploration.see_territory(&territory.0);
    }
    // A stationary observer can also see a cache being taken.
    let taken = ruins
        .0
        .iter()
        .any(|site| site.pickup.is_some_and(|p| p.tick == tick.tick()));
    let lookers: Vec<_> = if fresh || taken {
        everyone.iter().collect()
    } else {
        moved.iter().collect()
    };
    for (owner, pos, unit, building) in lookers {
        let sight = match (unit, building) {
            (Some(unit), _) => game_data
                .unit_defs
                .for_tier(unit.unit_type, unit.tier)
                .map(|def| def.sight),
            (None, Some(building)) => game_data
                .building_defs
                .for_type(building.building_type)
                .map(|def| def.sight),
            (None, None) => None,
        };
        if let Some(sight) = sight {
            exploration.see(owner.player_id, pos.x, pos.z, sight);
            ruins.look(owner.player_id, pos.x, pos.z, sight);
        }
    }
    // A finished wonder, and the land right around it, is seen by everyone.
    // (Seeing is idempotent, so query order does not matter.)
    for (pos, building) in &wonders {
        let Some(radius) = game_data
            .building_defs
            .for_type(building.building_type)
            .and_then(|def| def.revealed_radius())
        else {
            continue;
        };
        for &id in sim_world.players.keys() {
            exploration.see(PlayerId(id), pos.x, pos.z, radius);
            ruins.look(PlayerId(id), pos.x, pos.z, radius);
        }
    }
    // The Cosmodrome's holder sees the whole map, and has seen it from then
    // on, whatever becomes of the wonder.
    for &id in sim_world.players.keys() {
        if modifiers.get(PlayerId(id)).reveals_map {
            exploration.see_all(PlayerId(id));
            ruins.look(PlayerId(id), 0.0, 0.0, f32::INFINITY);
        }
    }
}

/// The tiles something solid stands on (a building, a tree, a mountain
/// peak), one bit per tile like [`Seen`]'s: those whose centre a walking
/// unit can't be at.
fn solid_tiles(obstacles: &Obstacles, half: i32) -> Vec<u64> {
    let side = (half * 2 + 1) as usize;
    let mut solid = vec![0u64; (side * side).div_ceil(64)];
    for &(_, x, z, half_side) in obstacles.solids() {
        let reach = half_side + UNIT_RADIUS;
        let (lo_x, hi_x) = ((x - reach).ceil() as i32, (x + reach).floor() as i32);
        let (lo_z, hi_z) = ((z - reach).ceil() as i32, (z + reach).floor() as i32);
        for tz in lo_z.max(-half)..=hi_z.min(half) {
            for tx in lo_x.max(-half)..=hi_x.min(half) {
                if (tx as f32 - x).abs() < reach && (tz as f32 - z).abs() < reach {
                    let index = (tz + half) as usize * side + (tx + half) as usize;
                    solid[index / 64] |= 1 << (index % 64);
                }
            }
        }
    }
    solid
}

/// Where an exploring scout goes next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Plan {
    /// The tile to look from.
    goal: (i32, i32),
    /// The tile to walk to now: the goal, or [`LEG`] tiles along the way.
    leg: (i32, i32),
    /// Tiles of walking to the goal.
    steps: u32,
}

/// The planner's working space, kept from one plan to the next so that a
/// plan doesn't allocate a map's worth of memory (a megabyte on the big
/// map). Only scratch: no plan depends on what was in it before.
#[derive(Default)]
pub struct PlanScratch {
    /// The tile each reached tile was reached from, valid where `stamp`
    /// holds this plan's mark.
    from: Vec<u32>,
    stamp: Vec<u32>,
    mark: u32,
    /// Tiles in the order reached, with how many steps away.
    reached: Vec<(u32, u32)>,
}

impl PlanScratch {
    /// Ready for a plan over `tiles` tiles, with nothing reached yet.
    fn begin(&mut self, tiles: usize) {
        if self.stamp.len() != tiles || self.mark == u32::MAX {
            self.from = vec![0; tiles];
            self.stamp = vec![0; tiles];
            self.mark = 0;
        }
        self.mark += 1;
        self.reached.clear();
    }

    fn reached(&self, index: usize) -> bool {
        self.stamp[index] == self.mark
    }

    fn reach(&mut self, index: usize, from: usize, steps: u32) {
        self.stamp[index] = self.mark;
        self.from[index] = from as u32;
        self.reached.push((index as u32, steps));
    }
}

/// Choose where a scout standing on `start` goes to look next, and the way
/// there.
///
/// It walks from tile to tile across their sides, over terrain its `domain`
/// allows and around the `solid` tiles. Of the tiles from which it would
/// see something new, it takes the one that shows the most for the walk,
/// among those no more than [`LOOK_FURTHER`] farther than the nearest: so
/// it strides out over open ground, and still clears up what is close by
/// before going far. Tiles in the `skipped` cells are passed through but
/// not made for. `None` if there is no such tile.
#[allow(clippy::too_many_arguments)]
fn plan(
    scratch: &mut PlanScratch,
    map: &GameMap,
    solid: &[u64],
    seen: &Seen,
    start: (i32, i32),
    domain: Domain,
    reach: f32,
    claimed: &[((i32, i32), f32)],
    skipped: &BTreeSet<(i32, i32)>,
    caches: &[(i32, i32)],
) -> Option<Plan> {
    if !seen.on_map(start) {
        return None;
    }
    let near = seen.near_unseen(reach);
    // The tile each reached tile was reached from (the start from itself),
    // and the tiles in the order reached, with how many steps away: nearest
    // first, ties in a fixed order.
    scratch.begin(seen.side * seen.side);
    let first = seen.index(start);
    scratch.reach(first, first, 0);
    let mut next = 0;
    // How far away the nearest tile with anything new in view is.
    let mut nearest: Option<u32> = None;
    // The best view so far: (what it shows, steps to it, tile).
    let mut best: Option<(u32, u32, usize)> = None;
    while next < scratch.reached.len() {
        let (index, steps) = scratch.reached[next];
        let index = index as usize;
        next += 1;
        if nearest.is_some_and(|nearest| steps > nearest + LOOK_FURTHER) {
            break;
        }
        let tile = seen.tile_at(index);
        let (cx, cz) = seen.cell_of(tile);
        // Visit a known cache within this leg. The search for a distant
        // patch of fog can span an island, even when no new view is
        // reachable. Don't turn that into a trek back across known land.
        if steps as usize <= LEG
            && caches.contains(&tile)
            && !skipped.contains(&(cx, cz))
            && !claimed.iter().any(|&(goal, _)| goal == tile)
        {
            best = Some((0, steps, index));
            break;
        }
        if near[cz as usize * seen.cells + cx as usize]
            && !skipped.contains(&(cx, cz))
            && seen.reveals(tile, reach, claimed)
        {
            nearest.get_or_insert(steps);
            let gain = seen.gain(tile, reach - OVERLAP, claimed).max(1);
            // More to see for the walk: gain / (steps + bias), compared
            // without dividing. On a tie the nearer (earlier) one stays.
            let better = best.is_none_or(|(best_gain, best_steps, _)| {
                u64::from(gain) * (u64::from(best_steps) + WALK_BIAS)
                    > u64::from(best_gain) * (u64::from(steps) + WALK_BIAS)
            });
            if better {
                best = Some((gain, steps, index));
            }
        }
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let beside = (tile.0 + dx, tile.1 + dz);
            if !seen.on_map(beside) {
                continue;
            }
            let there = seen.index(beside);
            if scratch.reached(there)
                || bit(solid, there)
                || !domain.allows(map, beside.0 as f32, beside.1 as f32)
            {
                continue;
            }
            scratch.reach(there, index, steps + 1);
        }
    }
    let (_, steps, goal) = best?;
    // The way there, start first.
    let mut way = vec![goal];
    while let Some(&at) = way.last() {
        let before = scratch.from[at] as usize;
        if before == at {
            break;
        }
        way.push(before);
    }
    way.reverse();
    Some(Plan {
        goal: seen.tile_at(goal),
        leg: seen.tile_at(way[(steps as usize).min(LEG)]),
        steps,
    })
}

type Scouts<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static SimEntity,
        &'static Owner,
        &'static Unit,
        &'static SimPosition,
        &'static mut Explorer,
        Option<&'static MoveTarget>,
        Option<&'static Mobility>,
    ),
>;

/// Steer the scouts that are exploring: give each somewhere to go when it
/// has none, when it has seen what it was going to look at, when it stops,
/// and as it nears the end of a stretch of a longer way.
///
/// A scout that stops short of its goal several times running, and gets no
/// nearer, gives up standing there and looks for another place. One with
/// nowhere left to go tries the places it gave up once more, from where it
/// now is, and then stops exploring.
///
/// Looking for somewhere to go is a search over the map, so it comes out of
/// the searching the scout's player gets ([`PathWork`]): told to stop and
/// explore again on every tick, a crowd of scouts would otherwise have the
/// sim searching for most of each one. A scout whose player has had theirs
/// waits where it is, and is planned for on a later tick.
#[allow(clippy::too_many_arguments)]
pub fn explore_system(
    mut commands: Commands,
    map: Res<WorldMap>,
    obstacles: Res<Obstacles>,
    exploration: Res<Exploration>,
    ruins: Res<crate::Ruins>,
    game_data: Res<GameData>,
    mut scouts: Scouts,
    mut scratch: Local<PlanScratch>,
    mut work: ResMut<PathWork>,
) {
    let sight_of = |unit: &Unit| {
        game_data
            .unit_defs
            .for_tier(unit.unit_type, unit.tier)
            .map_or(0.0, |def| def.sight)
    };
    // In id order, each knowing where the others are going (and how far
    // they see), so that two scouts don't go for the same look.
    let mut order: Vec<(EntityId, Entity)> = Vec::new();
    let mut going: BTreeMap<EntityId, (PlayerId, (i32, i32), f32)> = BTreeMap::new();
    for (entity, sim, owner, unit, _, explorer, ..) in scouts.iter() {
        if !explorer.exploring {
            continue;
        }
        order.push((sim.id, entity));
        if let Some(goal) = explorer.goal {
            going.insert(sim.id, (owner.player_id, goal, sight_of(unit)));
        }
    }
    if order.is_empty() {
        return;
    }
    order.sort_by_key(|(id, _)| *id);
    // Built for the first scout that needs a plan.
    let mut solid: Option<Vec<u64>> = None;

    for (id, entity) in order {
        let Ok((_, _, owner, unit, pos, mut explorer, target, mobility)) = scouts.get_mut(entity)
        else {
            continue;
        };
        let Some(seen) = exploration.of(owner.player_id) else {
            continue;
        };
        let sight = sight_of(unit);
        let reach = (sight - STANDING_SLACK).max(1.0);
        let discovered =
            |site: &shared::Ruin| seen.has(site.tile) && !site.known_empty(owner.player_id);
        // Keep walking to a cache even after seeing all the land around it.
        let goal = explorer.goal.filter(|&goal| {
            seen.reveals(goal, reach, &[])
                || ruins
                    .0
                    .iter()
                    .any(|site| site.tile == goal && discovered(site))
        });
        if explorer.goal.is_some() && goal.is_none() {
            explorer.stalls = 0;
            explorer.retried = false;
        }
        let stopped = target.is_none();
        let replan = match (goal, explorer.leg) {
            (Some(goal), Some(leg)) if !stopped => {
                leg != goal
                    && shared::distance(pos.x, pos.z, leg.0 as f32, leg.1 as f32) <= PLAN_AHEAD
            }
            _ => true,
        };
        if !replan {
            continue;
        }
        // Exploring has the half of the player's searching that is not
        // kept for units with somewhere to get to.
        if !work.has_room(owner.player_id, true) {
            continue;
        }

        let claimed: Vec<((i32, i32), f32)> = going
            .iter()
            .filter(|(other, (player, ..))| **other != id && *player == owner.player_id)
            .map(|(_, (_, goal, sight))| (*goal, *sight))
            .collect();
        let solid = solid.get_or_insert_with(|| solid_tiles(&obstacles, map.0.half()));
        let domain = mobility.map_or(Domain::Land, |m| m.0);
        let start = tile_of(pos.x, pos.z);
        // How many tiles the looking reached, for what it cost.
        let caches: Vec<_> = ruins
            .0
            .iter()
            .filter(|s| discovered(s))
            .map(|s| s.tile)
            .collect();
        let mut tiles = 0;
        let mut look = |claimed: &[((i32, i32), f32)]| {
            let found = plan(
                &mut scratch,
                &map.0,
                solid,
                seen,
                start,
                domain,
                reach,
                claimed,
                &explorer.skipped,
                &caches,
            );
            tiles += scratch.reached.len();
            found
        };
        // Somewhere of its own; failing that, where another is going
        // (there may be more to find beyond it).
        let found = look(&claimed).or_else(|| look(&[]).filter(|_| !claimed.is_empty()));
        work.spend(owner.player_id, tiles);
        match found {
            Some(plan) => {
                // It stopped before it had its look, and is no nearer one
                // now: it is getting nowhere.
                let stalled = stopped
                    && goal.is_some_and(|goal| plan.goal != goal || plan.steps >= explorer.steps);
                explorer.stalls = if stalled { explorer.stalls + 1 } else { 0 };
                if explorer.stalls >= STALLS {
                    explorer.skipped.insert(seen.cell_of(plan.goal));
                    explorer.stalls = 0;
                    explorer.goal = None;
                    explorer.leg = None;
                    explorer.steps = 0;
                    going.remove(&id);
                    // The next tick plans again, for somewhere else.
                    continue;
                }
                explorer.goal = Some(plan.goal);
                explorer.leg = Some(plan.leg);
                explorer.steps = plan.steps;
                going.insert(id, (owner.player_id, plan.goal, sight));
                commands
                    .entity(entity)
                    .insert(MoveTarget::new(plan.leg.0 as f32, plan.leg.1 as f32));
            }
            None if !explorer.skipped.is_empty() && !explorer.retried => {
                explorer.skipped.clear();
                explorer.retried = true;
                explorer.stalls = 0;
                explorer.goal = None;
                explorer.leg = None;
                explorer.steps = 0;
                going.remove(&id);
            }
            None => {
                explorer.stop();
                going.remove(&id);
                commands.entity(entity).remove::<(MoveTarget, Path)>();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_seen_is_saved_as_runs_and_read_back() {
        let mut exploration = Exploration::new(40);
        let me = PlayerId::PLAYER_1;
        exploration.see(me, 3.0, -7.0, 9.0);
        exploration.see(me, -30.0, 22.0, 5.0);
        exploration.see_all(PlayerId::PLAYER_2);
        let saved = exploration.saved();
        // Far fewer runs than words: a map of 81 by 81 tiles has 103.
        assert!(saved.players[&1].len() < 60, "{}", saved.players[&1].len());
        assert_eq!(saved.players[&2].len(), 2);
        let restored = Exploration::restored(&saved).expect("the same map");
        assert_eq!(restored.fingerprint(), exploration.fingerprint());
        assert_eq!(restored.of(me), exploration.of(me));
        assert_eq!(restored.saved(), saved);

        // Bits of a map of another size are refused.
        let mut wrong = saved.clone();
        wrong.half = 41;
        assert!(Exploration::restored(&wrong).is_none());
        assert_eq!(words(&runs(&[5, 5, 0, 7]), 4), Some(vec![5, 5, 0, 7]));
        assert_eq!(words(&runs(&[5, 5, 0, 7]), 5), None);
    }
    use shared::MapKind;

    const ME: PlayerId = PlayerId::PLAYER_1;

    #[test]
    fn a_look_sees_the_tiles_within_its_radius_and_no_others() {
        // Anywhere on a map and a little past its edges, as far as the
        // farthest a building sees, and right on the edge of a tile.
        let mut roll = 7u64;
        let mut next = |most: f32| {
            roll = mix(roll);
            (roll % 10_000) as f32 / 10_000.0 * most
        };
        let mut looks = vec![(0.5, -0.5, 4.0), (-3.5, 2.0, 0.0), (0.0, 0.0, 0.4)];
        looks.extend((0..300).map(|_| (next(84.0) - 42.0, next(84.0) - 42.0, next(24.0))));
        let (mut one_by_one, mut all) = (Seen::new(40), Seen::new(40));
        for (x, z, radius) in looks {
            let mut seen = Seen::new(40);
            seen.see(x, z, radius);
            all.see(x, z, radius);
            for index in 0..seen.side * seen.side {
                let tile = seen.tile_at(index);
                let (dx, dz) = (tile.0 as f32 - x, tile.1 as f32 - z);
                let within = dx * dx + dz * dz <= radius * radius;
                assert_eq!(seen.has(tile), within, "{tile:?} from {x}, {z} by {radius}");
                if within {
                    one_by_one.mark(tile);
                }
            }
        }
        // The count, the cells and the digest are kept as if tile by tile.
        assert_eq!(all, one_by_one);
    }

    #[test]
    fn a_tile_is_seen_once_it_is_within_sight() {
        let mut seen = Seen::new(16);
        assert_eq!((seen.count(), seen.total()), (0, 33 * 33));
        seen.see(0.0, 0.0, 4.0);
        assert!(seen.has((0, 0)) && seen.has((4, 0)) && seen.has((0, -4)));
        assert!(!seen.has((5, 0)) && !seen.has((3, 3)));
        // The 49 tiles whose centres are within 4 of the middle.
        assert_eq!(seen.count(), 49);
        // Looking again changes nothing.
        let before = seen.clone();
        seen.see(0.0, 0.0, 4.0);
        assert_eq!(seen, before);
        // Off the map there is nothing to see, and nothing to count.
        seen.see(16.0, 16.0, 2.0);
        assert!(seen.has((16, 16)) && seen.has((40, 40)));
        assert_eq!(seen.count(), 49 + 6);
    }

    #[test]
    fn what_was_seen_does_not_depend_on_the_order() {
        let looks = [(0.0, 0.0, 5.0), (7.5, -3.0, 6.0), (-9.0, 9.0, 3.5)];
        let mut forwards = Seen::new(20);
        let mut backwards = Seen::new(20);
        for &(x, z, radius) in &looks {
            forwards.see(x, z, radius);
        }
        for &(x, z, radius) in looks.iter().rev() {
            backwards.see(x, z, radius);
        }
        assert_eq!(forwards, backwards);
        // As many tiles, but other ones, is a different record.
        let (mut one, mut other) = (Seen::new(20), Seen::new(20));
        one.see(3.0, 4.0, 0.0);
        other.see(4.0, 3.0, 0.0);
        assert_eq!((one.count(), other.count()), (1, 1));
        assert_ne!(one.digest, other.digest);
        assert_ne!(one, other);
    }

    #[test]
    fn cells_count_what_is_left_to_see() {
        let mut seen = Seen::new(16);
        let left = |seen: &Seen| seen.unseen.iter().map(|&n| u32::from(n)).sum::<u32>();
        assert_eq!(left(&seen), seen.total());
        seen.see(3.0, -2.0, 6.0);
        assert_eq!(left(&seen), seen.total() - seen.count());
        // 33 tiles a side: eight cells of four and one of a single tile.
        assert_eq!(seen.cells, 9);
        assert_eq!(seen.unseen[8], 4);
        assert_eq!(seen.unseen[9 * 9 - 1], 1);
    }

    #[test]
    fn seeing_the_whole_map_keeps_the_books_as_seeing_it_tile_by_tile() {
        let mut quick = Seen::new(16);
        quick.see(3.0, -2.0, 5.0);
        quick.see_all();
        let mut slow = Seen::new(16);
        slow.see(3.0, -2.0, 5.0);
        for z in -16..=16 {
            for x in -16..=16 {
                slow.mark((x, z));
            }
        }
        assert_eq!(quick, slow);
        assert_eq!(quick.count(), quick.total());
        assert!(quick.unseen.iter().all(|&n| n == 0));
        // Nothing changes the second time.
        let before = quick.clone();
        quick.see_all();
        assert_eq!(quick, before);
    }

    #[test]
    fn a_look_reveals_only_what_is_unseen_and_in_reach() {
        let mut seen = Seen::new(16);
        seen.see(0.0, 0.0, 6.0);
        // From the middle everything in reach is seen already.
        assert!(!seen.reveals((0, 0), 6.0, &[]));
        assert!(!seen.reveals((1, 0), 5.0, &[]));
        // A step on, the look reaches past what was seen.
        assert!(seen.reveals((1, 0), 6.0, &[]));
        // One tile left, five tiles from where the scout would stand.
        let mut last = Seen::new(16);
        for z in -16..=16 {
            for x in -16..=16 {
                if (x, z) != (10, 0) {
                    last.mark((x, z));
                }
            }
        }
        assert!(last.reveals((5, 0), 6.0, &[]));
        assert!(!last.reveals((5, 0), 4.0, &[]));
        // Not if another scout is already going to see it.
        assert!(!last.reveals((5, 0), 6.0, &[((14, 0), 5.0)]));
        assert!(last.reveals((5, 0), 6.0, &[((14, 0), 3.0)]));
        // Nor from beside where another scout is going, whatever it shows.
        assert!(!last.reveals((5, 0), 6.0, &[((5, 4), 4.5)]));
        // Cells near unseen tiles are the only ones worth a closer look.
        let near = seen.near_unseen(6.0);
        assert!(near.iter().all(|&n| n));
        let mut all = Seen::new(16);
        all.see(0.0, 0.0, 40.0);
        assert!(all.near_unseen(6.0).iter().all(|&n| !n));
        assert!(!all.reveals((5, 5), 6.0, &[]));
    }

    #[test]
    fn your_own_land_is_known() {
        let mut exploration = Exploration::new(40);
        let territory = Territory::compute(
            40,
            &[
                shared::Claim::new(1, ME, 0.0, 0.0),
                shared::Claim::new(2, PlayerId(2), 30.0, 0.0),
            ],
        );
        exploration.see_territory(&territory);
        assert!(exploration.has_seen(ME, 0.0, 0.0));
        assert!(exploration.has_seen(ME, 10.0, 5.0));
        // Not the other player's side of the border, nor past the reach.
        assert!(!exploration.has_seen(ME, 20.0, 0.0));
        assert!(exploration.has_seen(ME, 1.0 - shared::BORDER_RADIUS, 0.0));
        assert!(!exploration.has_seen(ME, -1.0 - shared::BORDER_RADIUS, 0.0));
        assert!(exploration.has_seen(PlayerId(2), 20.0, 0.0));
        assert!(!exploration.has_seen(PlayerId(2), 10.0, 5.0));
        // Each player's record is their own.
        let prints = exploration.fingerprint();
        assert_eq!(prints.len(), 2);
        assert_ne!(prints[0][2], prints[1][2]);
    }

    /// A map of the usual kind, and a land tile on it with land all round.
    fn inland() -> (GameMap, (i32, i32)) {
        let map = GameMap::generate(MapKind::default(), 7, 60);
        let (x, z) = map.starts()[0];
        (map, tile_of(x, z))
    }

    #[test]
    fn a_scout_makes_for_the_nearest_tile_with_something_new_in_view() {
        let (map, home) = inland();
        let solid = vec![0u64; (121usize * 121).div_ceil(64)];
        let mut seen = Seen::new(60);
        seen.see(home.0 as f32, home.1 as f32, 12.0);
        let none = BTreeSet::new();
        let found = plan(
            &mut PlanScratch::default(),
            &map,
            &solid,
            &seen,
            home,
            Domain::Land,
            11.0,
            &[],
            &none,
            &[],
        )
        .expect("somewhere to go");
        // Two tiles on, a look would reach past the 12 already seen. It
        // goes farther than that, for a wider view, but not far.
        assert!(seen.reveals(found.goal, 11.0, &[]));
        assert!((2..=2 + LOOK_FURTHER).contains(&found.steps), "{found:?}");
        let two_on = (home.0 + 2, home.1);
        assert!(seen.reveals(two_on, 11.0, &[]));
        assert!(seen.gain(found.goal, 11.0, &[]) > 4 * seen.gain(two_on, 11.0, &[]));
        assert!(found.steps as usize <= LEG && found.leg == found.goal);
        // The same question has the same answer.
        let again = plan(
            &mut PlanScratch::default(),
            &map,
            &solid,
            &seen,
            home,
            Domain::Land,
            11.0,
            &[],
            &none,
            &[],
        );
        assert_eq!(again, Some(found));

        // With everything seen there is nowhere to go.
        seen.see(0.0, 0.0, 200.0);
        assert_eq!(
            plan(
                &mut PlanScratch::default(),
                &map,
                &solid,
                &seen,
                home,
                Domain::Land,
                11.0,
                &[],
                &none,
                &[],
            ),
            None
        );
    }

    #[test]
    fn a_long_way_is_walked_a_stretch_at_a_time() {
        let (map, home) = inland();
        let solid = vec![0u64; (121usize * 121).div_ceil(64)];
        let mut seen = Seen::new(60);
        // Everything seen but a patch well away, on land the scout can reach.
        let regions = map.land_regions();
        let region = regions.at(home.0 as f32, home.1 as f32).expect("land");
        let far = (-60..=60)
            .flat_map(|z| (-60..=60).map(move |x| (x, z)))
            .filter(|&(x, z)| regions.at(x as f32, z as f32) == Some(region))
            .max_by_key(|&(x, z)| ((x - home.0).abs() + (z - home.1).abs(), x, z))
            .expect("more land");
        for z in -60..=60 {
            for x in -60..=60 {
                let (dx, dz) = (x - far.0, z - far.1);
                if dx * dx + dz * dz > 9 {
                    seen.mark((x, z));
                }
            }
        }
        let none = BTreeSet::new();
        let found = plan(
            &mut PlanScratch::default(),
            &map,
            &solid,
            &seen,
            home,
            Domain::Land,
            5.0,
            &[],
            &none,
            &[],
        )
        .expect("the patch can be reached");
        assert!(found.steps as usize > LEG, "{found:?}");
        assert_ne!(found.leg, found.goal);
        let walked = (found.leg.0 - home.0).abs() + (found.leg.1 - home.1).abs();
        assert!(walked as usize <= LEG, "{found:?}");
        assert!(map.is_land(found.leg.0 as f32, found.leg.1 as f32));

        // The planner's buffers, kept from plan to plan, change nothing:
        // the same plans as with fresh ones, whatever came before.
        let mut kept = PlanScratch::default();
        for _ in 0..3 {
            for start in [home, found.leg, (home.0 + 3, home.1 - 2)] {
                let fresh = plan(
                    &mut PlanScratch::default(),
                    &map,
                    &solid,
                    &seen,
                    start,
                    Domain::Land,
                    5.0,
                    &[],
                    &none,
                    &[],
                );
                let again = plan(
                    &mut kept,
                    &map,
                    &solid,
                    &seen,
                    start,
                    Domain::Land,
                    5.0,
                    &[],
                    &none,
                    &[],
                );
                assert_eq!(fresh, again, "{start:?}");
            }
        }

        // Not from a cell the scout has given up standing in.
        let skipped = BTreeSet::from([seen.cell_of(found.goal)]);
        let elsewhere = plan(
            &mut PlanScratch::default(),
            &map,
            &solid,
            &seen,
            home,
            Domain::Land,
            5.0,
            &[],
            &skipped,
            &[],
        )
        .expect("another place to stand");
        assert_ne!(seen.cell_of(elsewhere.goal), seen.cell_of(found.goal));
    }

    #[test]
    fn water_and_solid_tiles_are_walked_around() {
        let (map, home) = inland();
        let mut seen = Seen::new(60);
        seen.see(home.0 as f32, home.1 as f32, 4.0);
        let none = BTreeSet::new();
        let open = vec![0u64; (121usize * 121).div_ceil(64)];
        assert!(plan(
            &mut PlanScratch::default(),
            &map,
            &open,
            &seen,
            home,
            Domain::Land,
            3.0,
            &[],
            &none,
            &[],
        )
        .is_some());
        // Wall the scout in: every tile around it is solid.
        let mut walled = open.clone();
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let index = seen.index((home.0 + dx, home.1 + dz));
            walled[index / 64] |= 1 << (index % 64);
        }
        assert_eq!(
            plan(
                &mut PlanScratch::default(),
                &map,
                &walled,
                &seen,
                home,
                Domain::Land,
                3.0,
                &[],
                &none,
                &[],
            ),
            None
        );
        // One gap, and the way out is through it.
        let gap = seen.index((home.0, home.1 - 1));
        walled[gap / 64] &= !(1 << (gap % 64));
        let around = plan(
            &mut PlanScratch::default(),
            &map,
            &walled,
            &seen,
            home,
            Domain::Land,
            3.0,
            &[],
            &none,
            &[],
        )
        .unwrap();
        // Any way out starts through the gap, so nowhere above it is as
        // near as it looks.
        assert!(around.goal.1 < home.1 || around.steps >= 3, "{around:?}");

        // A land unit never plans to stand on water; one that rows may.
        let mut all_land_seen = Seen::new(60);
        for z in -60..=60 {
            for x in -60..=60 {
                if map.is_land(x as f32, z as f32) {
                    all_land_seen.mark((x, z));
                }
            }
        }
        if let Some(found) = plan(
            &mut PlanScratch::default(),
            &map,
            &open,
            &all_land_seen,
            home,
            Domain::Land,
            3.0,
            &[],
            &none,
            &[],
        ) {
            assert!(map.is_land(found.goal.0 as f32, found.goal.1 as f32));
        }
        let rowing = plan(
            &mut PlanScratch::default(),
            &map,
            &open,
            &all_land_seen,
            home,
            Domain::Amphibious,
            3.0,
            &[],
            &none,
            &[],
        );
        assert!(rowing.is_some(), "the sea is still to be seen");
    }

    #[test]
    fn solid_tiles_match_what_blocks_a_walker() {
        let mut obstacles = Obstacles::default();
        // A tree on a tile, and a 2x2 building between tiles.
        obstacles.set(vec![
            (EntityId::new(1), 3.0, 4.0, 0.3),
            (EntityId::new(2), -5.5, -5.5, 1.0),
        ]);
        let solid = solid_tiles(&obstacles, 16);
        let seen = Seen::new(16);
        for z in -16..=16 {
            for x in -16..=16 {
                let blocked = obstacles
                    .building_at((x * shared::GRID_STEPS, z * shared::GRID_STEPS))
                    .is_some();
                assert_eq!(bit(&solid, seen.index((x, z))), blocked, "({x}, {z})");
            }
        }
        assert!(bit(&solid, seen.index((3, 4))));
        assert!(bit(&solid, seen.index((-5, -6))));
        assert!(!bit(&solid, seen.index((4, 4))));
    }
}
