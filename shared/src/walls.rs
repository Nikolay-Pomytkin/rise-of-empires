//! Walls: a line of wall a player draws along their own border, a tile at a
//! time, with gates in it that open for them and stay shut to everyone
//! else.
//!
//! The player picks two places by their border; [`wall_plan`] finds the
//! shortest way between them along it (through their [`on_border`] tiles,
//! four ways from tile to tile, so the wall has no gaps a unit could slip
//! through diagonally) and lays a piece on each tile of the way that
//! nothing stands on. A building in the way closes the line itself. A tree
//! or a peak stops a walker only round its middle, so it takes only the
//! tiles whose middle it blocks, and the wall goes right up to it; and
//! since two trees side by side may still stand far enough apart to walk
//! between, the line is followed on the movement grid as pathfinding has it,
//! and a piece goes on a tree or peak wherever a walker would otherwise get
//! across ([`seal`]). Something people walk over (a farm, an oil seep, a
//! rare site and the ground its merchants camp on) would leave a gap, so
//! the way goes round it: round its far side, on no one's land
//! up to [`PAST_BORDER`] tiles past the border, so it ends up inside the
//! wall; where that side is closed (someone else's land, water), round its
//! near side on the player's own land, with a gate in the way round so
//! their own can still get to it; and only where neither will do does the
//! line cross it and leave the gap. The border includes the land side of
//! a beach, even where the player's territory extends into the water.
//!
//! Gates come by themselves: a piece is a gate where a road crosses the
//! line, in the middle of each way round the near side, and then wherever
//! the line has gone [`GATE_EVERY`] tiles without one and the ground
//! either side of it is open. On a beach one side can be water if the
//! land approach is open. The sim and the client's placement ghost both
//! plan with this, so they agree.

use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap, HashMap, HashSet, VecDeque};
use std::ops::Range;

use crate::ids::PlayerId;
use crate::map::{GameMap, Terrain};
use crate::placement::{
    footprint_tiles, grid_position, Occupant, OccupantKind, GRID_STEPS, UNIT_RADIUS,
};
use crate::resources::ResourceType;
use crate::territory::Territory;
use crate::BuildingType;

/// A gate every this many tiles of wall, at most, where there is room for
/// one.
pub const GATE_EVERY: u32 = 10;

/// Minimum steps along the planned way between a gate and a corner tile that
/// [`wall_plan_smoothed`] may leave out (`0` protects only the gate's own tile,
/// letting corner pieces beside one-tile gate towers drop).
pub const SMOOTH_GATE_CLEARANCE: usize = 0;

/// The longest wall laid in one go, in tiles along it.
pub const MAX_WALL_TILES: usize = 120;

/// How far from where the player pointed a wall's end looks for their
/// border, in tiles.
pub const SNAP_REACH: i32 = 4;

/// How far past their own border a player's wall may go, in tiles (on no
/// one's land, and only to go round something on the border).
pub const PAST_BORDER: i32 = 4;

/// What a tile of the wall's way costs: one along the border, ...
const BORDER_STEP: u32 = 1;
/// ... one past it, going round the far side of something on it that
/// people walk over (so the way keeps to the border wherever it can), ...
const FAR_SIDE_STEP: u32 = 2;
/// ... one inside it, going round the near side, which leaves the thing
/// outside the wall (so only where the far side is much longer, or shut),
/// ...
const NEAR_SIDE_STEP: u32 = 4;
/// ... and one across such a thing, leaving a gap: only where going round
/// would take far more tiles.
const GAP_STEP: u32 = 20;

/// What stands on a tile, as a wall sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WallGround {
    /// Nothing: a piece of wall may go there.
    Open,
    /// Something that doesn't stop a walker (a farm, an oil seep, a rare
    /// site and the ring round it its merchants camp on): no wall goes
    /// there, so the wall goes round it.
    Taken,
    /// A tree or a mountain peak, solid round its middle only, on a tile
    /// whose middle it blocks. No wall goes there unless a walker could
    /// get through between it and the next ([`seal`]).
    Node,
    /// Something solid: a building, a wall.
    Solid,
}

impl WallGround {
    /// Which wins where two things share a tile.
    fn weight(self) -> u8 {
        match self {
            WallGround::Open => 0,
            WallGround::Node => 1,
            WallGround::Taken => 2,
            WallGround::Solid => 3,
        }
    }
}

/// A cell of the movement grid, half a tile across ([`GRID_STEPS`] to a
/// tile), as pathfinding has them: centre at (x, z) / [`GRID_STEPS`].
type Cell = (i32, i32);

// A tile's cells below are its middle, its edges and its corners.
const _: () = assert!(GRID_STEPS == 2);

/// The cells of tile (x, z), edges and corners included: those a piece of
/// wall on it blocks.
fn cells_of((x, z): (i32, i32)) -> impl Iterator<Item = Cell> {
    (-1..=1).flat_map(move |dz| (-1..=1).map(move |dx| (2 * x + dx, 2 * z + dz)))
}

/// The tiles cell `cell` lies on: one, or two or four where it is on their
/// edge.
fn tiles_of((cx, cz): Cell) -> impl Iterator<Item = (i32, i32)> {
    let span = |c: i32| {
        if c % 2 == 0 {
            c / 2..=c / 2
        } else {
            (c - 1).div_euclid(2)..=(c + 1).div_euclid(2)
        }
    };
    let xs = span(cx);
    span(cz).flat_map(move |z| xs.clone().map(move |x| (x, z)))
}

/// What stands on each tile, from everything on the map that a building
/// may not overlap ([`Occupant`]s), for [`wall_plan`].
#[derive(Debug, Clone, Default)]
pub struct TileGround {
    /// Looked up, never iterated.
    tiles: HashMap<(i32, i32), WallGround>,
    /// The solid squares that stop a walker (centre and how far from it a
    /// walker's centre is stopped), under each tile they reach into, as
    /// pathfinding's obstacles are: buildings but farms, trees, peaks and
    /// oil seeps. Looked up, never iterated.
    solids: HashMap<(i32, i32), Vec<(f32, f32, f32)>>,
}

impl TileGround {
    pub fn new(occupants: &[Occupant]) -> Self {
        let mut ground = Self::default();
        for occupant in occupants {
            // How far round its centre it stops a walker, if it does.
            let solid = match occupant.kind {
                OccupantKind::Building(BuildingType::Farm)
                | OccupantKind::Rare
                | OccupantKind::Ruin => None,
                OccupantKind::Building(_) => Some(occupant.size as f32 / 2.0),
                OccupantKind::Resource(resource) => {
                    Some(resource.solid_half()).filter(|&half| half > 0.0)
                }
            };
            let reach = solid.map(|half| half + UNIT_RADIUS);
            if let Some(reach) = reach {
                ground.add_solid(occupant.x, occupant.z, reach);
            }
            let kind = match occupant.kind {
                OccupantKind::Building(BuildingType::Farm) => WallGround::Taken,
                OccupantKind::Building(_) => WallGround::Solid,
                OccupantKind::Resource(ResourceType::Wood | ResourceType::Stone) => {
                    WallGround::Node
                }
                // An oil seep is walked over round its middle, and an oil
                // well goes on it; fish are out on the water.
                OccupantKind::Resource(_) | OccupantKind::Rare | OccupantKind::Ruin => {
                    WallGround::Taken
                }
            };
            // A rare site keeps the ring of tiles round it, where its
            // merchants camp (`rares::spot`), clear of wall too.
            let size = match occupant.kind {
                OccupantKind::Rare => occupant.size + 2,
                _ => occupant.size,
            };
            for (x, z) in footprint_tiles(size, occupant.x, occupant.z) {
                // A tree or a peak only where it blocks the tile's middle:
                // a piece of wall may stand right beside it.
                if kind == WallGround::Node {
                    let reach = reach.unwrap_or(0.0);
                    if (x as f32 - occupant.x).abs() >= reach
                        || (z as f32 - occupant.z).abs() >= reach
                    {
                        continue;
                    }
                }
                let here = ground.tiles.entry((x, z)).or_insert(kind);
                if kind.weight() > here.weight() {
                    *here = kind;
                }
            }
        }
        ground
    }

    fn add_solid(&mut self, x: f32, z: f32, reach: f32) {
        let tiles = |c: f32| (c - reach + 0.5).floor() as i32..=(c + reach + 0.5).floor() as i32;
        for tz in tiles(z) {
            for tx in tiles(x) {
                self.solids.entry((tx, tz)).or_default().push((x, z, reach));
            }
        }
    }

    /// What stands on tile (x, z).
    pub fn at(&self, x: i32, z: i32) -> WallGround {
        self.tiles.get(&(x, z)).copied().unwrap_or(WallGround::Open)
    }

    /// Whether something solid stops a walker on `cell`, as pathfinding
    /// would have it: the cell's centre within reach of a solid square.
    fn blocks(&self, (cx, cz): Cell) -> bool {
        let (x, z) = grid_position(cx, cz);
        let tile = ((x + 0.5).floor() as i32, (z + 0.5).floor() as i32);
        self.solids.get(&tile).is_some_and(|squares| {
            squares
                .iter()
                .any(|&(sx, sz, reach)| (sx - x).abs() < reach && (sz - z).abs() < reach)
        })
    }
}

/// A piece of a planned wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WallPiece {
    pub tile: (i32, i32),
    pub gate: bool,
}

/// Owned land facing water or another territory (including unclaimed land).
/// Count diagonal neighbours so a stepped shoreline stays four-connected.
pub fn on_border(map: &GameMap, territory: &Territory, player: PlayerId, x: i32, z: i32) -> bool {
    if territory.owner(x, z) != Some(player) || map.terrain(x, z) != Terrain::Land {
        return false;
    }
    let half = map.half();
    (-1..=1).any(|dz| {
        (-1..=1).any(|dx| {
            let (nx, nz) = (x + dx, z + dz);
            (dx, dz) != (0, 0)
                && nx.unsigned_abs() <= half.unsigned_abs()
                && nz.unsigned_abs() <= half.unsigned_abs()
                && (map.terrain(nx, nz) == Terrain::Water
                    || territory.owner(nx, nz) != Some(player))
        })
    })
}

/// Whether a piece of `player`'s wall may stand on tile (x, z), as far as
/// whose land it is goes: their own, or no one's within [`PAST_BORDER`]
/// tiles of their own.
pub fn may_stand(territory: &Territory, player: PlayerId, x: i32, z: i32) -> bool {
    match territory.owner(x, z) {
        Some(owner) => owner == player,
        None => (-PAST_BORDER..=PAST_BORDER).any(|dz| {
            (-PAST_BORDER..=PAST_BORDER).any(|dx| territory.owner(x + dx, z + dz) == Some(player))
        }),
    }
}

/// The tile of `player`'s border nearest map position (x, z), within
/// [`SNAP_REACH`] tiles of it (the lowest z, then x, on a tie).
pub fn snap_to_border(
    map: &GameMap,
    territory: &Territory,
    player: PlayerId,
    x: f32,
    z: f32,
) -> Option<(i32, i32)> {
    nearby_border(map, territory, player, x, z, |_| true)
}

fn nearby_border(
    map: &GameMap,
    territory: &Territory,
    player: PlayerId,
    x: f32,
    z: f32,
    accepts: impl Fn((i32, i32)) -> bool,
) -> Option<(i32, i32)> {
    if !x.is_finite() || !z.is_finite() {
        return None;
    }
    let (cx, cz) = ((x + 0.5).floor() as i32, (z + 0.5).floor() as i32);
    // Nowhere near the map: no border to find, and nothing added to a
    // coordinate a client may have set to anything at all.
    let limit = map.half().unsigned_abs() + SNAP_REACH.unsigned_abs();
    if cx.unsigned_abs() > limit || cz.unsigned_abs() > limit {
        return None;
    }
    let mut best: Option<(i32, (i32, i32))> = None;
    for dz in -SNAP_REACH..=SNAP_REACH {
        for dx in -SNAP_REACH..=SNAP_REACH {
            let d = dx * dx + dz * dz;
            if d > SNAP_REACH * SNAP_REACH || best.is_some_and(|(b, _)| d >= b) {
                continue;
            }
            let tile = (cx + dx, cz + dz);
            if on_border(map, territory, player, tile.0, tile.1) && accepts(tile) {
                best = Some((d, tile));
            }
        }
    }
    best.map(|(_, tile)| tile)
}

/// The four steps from tile to tile, in the order the search takes them.
const STEPS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

/// The wall `player` would lay along their border from tile `from` to tile
/// `to` (each one of their [`on_border`] tiles): a piece on every tile of
/// the way whose ground (`tiles`) is open, and on a tree or a peak wherever the
/// line would let a walker through without one ([`seal`]), in order from
/// `from`. The way keeps to the border, and goes round what `tiles` calls
/// [`WallGround::Taken`] (see the module's notes). `road` is whether
/// a road crosses a tile. `None` if the two are not joined by the border
/// within [`MAX_WALL_TILES`]. A way with nowhere open on it is an empty
/// plan.
/// Plan a wall along `player`'s border from `from` to `to`, leaving out
/// inside-corner tiles on open curved borders so curved walls follow a smooth
/// line with one-tile gate towers. `road` is whether a road crosses a tile.
/// `None` if the two are not joined by the border within [`MAX_WALL_TILES`].
/// A way with nowhere open on it is an empty plan.
pub fn wall_plan(
    map: &GameMap,
    territory: &Territory,
    player: PlayerId,
    from: (i32, i32),
    to: (i32, i32),
    tiles: &TileGround,
    road: impl Fn(i32, i32) -> bool,
) -> Option<Vec<WallPiece>> {
    wall_plan_inner(map, territory, player, from, to, tiles, road, true)
}

#[cfg(test)]
fn wall_plan_stepped(
    map: &GameMap,
    territory: &Territory,
    player: PlayerId,
    from: (i32, i32),
    to: (i32, i32),
    tiles: &TileGround,
    road: impl Fn(i32, i32) -> bool,
) -> Option<Vec<WallPiece>> {
    wall_plan_inner(map, territory, player, from, to, tiles, road, false)
}

#[allow(clippy::too_many_arguments)]
fn wall_plan_inner(
    map: &GameMap,
    territory: &Territory,
    player: PlayerId,
    from: (i32, i32),
    to: (i32, i32),
    tiles: &TileGround,
    road: impl Fn(i32, i32) -> bool,
    smooth: bool,
) -> Option<Vec<WallPiece>> {
    let ground = |x: i32, z: i32| tiles.at(x, z);
    let border = |(x, z): (i32, i32)| on_border(map, territory, player, x, z);
    if !border(from) || !border(to) {
        return None;
    }
    let taken = |(x, z): (i32, i32)| ground(x, z) == WallGround::Taken;
    // Two stretches meeting on a walkable site would both stop short,
    // leaving a breach. Move their joint to the same nearby border tile,
    // allowing an existing piece so the second stretch meets the first.
    let joint = |point: (i32, i32)| {
        if from != to && taken(point) {
            nearby_border(
                map,
                territory,
                player,
                point.0 as f32,
                point.1 as f32,
                |tile| !taken(tile),
            )
            .unwrap_or(point)
        } else {
            point
        }
    };
    let (from, to) = (joint(from), joint(to));
    let half = map.half();
    let cost = |tile: (i32, i32)| {
        let (x, z) = tile;
        if x.unsigned_abs() > half.unsigned_abs() || z.unsigned_abs() > half.unsigned_abs() {
            return None;
        }
        if border(tile) {
            return Some(if taken(tile) { GAP_STEP } else { BORDER_STEP });
        }
        // Off the border: only right beside something to go round.
        let beside = (-1..=1).any(|dz| (-1..=1).any(|dx| taken((x + dx, z + dz))));
        if !beside || taken(tile) || map.terrain(x, z) != Terrain::Land {
            return None;
        }
        match territory.owner(x, z) {
            Some(owner) if owner == player => Some(NEAR_SIDE_STEP),
            None if may_stand(territory, player, x, z) => Some(FAR_SIDE_STEP),
            _ => None,
        }
    };
    let way = wall_way(from, to, cost)?;
    // Whether a walker could stand on a tile beside the line.
    let open =
        |(x, z): (i32, i32)| map.terrain(x, z) == Terrain::Land && ground(x, z) == WallGround::Open;
    // Whether a walker could cross it (a farm or a rare site's ground too).
    let walkable = |(x, z): (i32, i32)| {
        map.terrain(x, z) == Terrain::Land
            && matches!(ground(x, z), WallGround::Open | WallGround::Taken)
    };
    // The tiles either side of the line at way[i], across it, if it runs
    // straight there.
    let across = |i: usize| -> Option<[(i32, i32); 2]> {
        let tile = way[i];
        if i == 0 || i + 1 >= way.len() {
            return None;
        }
        match (way[i - 1], way[i + 1]) {
            (a, b) if a.1 == tile.1 && b.1 == tile.1 => {
                Some([(tile.0, tile.1 + 1), (tile.0, tile.1 - 1)])
            }
            (a, b) if a.0 == tile.0 && b.0 == tile.0 => {
                Some([(tile.0 + 1, tile.1), (tile.0 - 1, tile.1)])
            }
            _ => None,
        }
    };
    // A gate in each way round the near side, as near its middle as there
    // is a straight piece with ground to walk on either side: what it goes
    // round is left outside the wall, and the player's own must still get
    // to it. (Off the border, a way runs all inside or all past it: from
    // one to the other is a border tile.)
    let mut round_gates = Vec::new();
    let mut i = 0;
    while i < way.len() {
        if border(way[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < way.len() && !border(way[i]) {
            i += 1;
        }
        if territory.owner(way[start].0, way[start].1) != Some(player) {
            continue;
        }
        let middle = (start + i - 1) as i64;
        let best = (start..i)
            .filter(|&j| ground(way[j].0, way[j].1) == WallGround::Open)
            .filter(|&j| across(j).is_some_and(|sides| sides.iter().all(|&t| walkable(t))))
            .min_by_key(|&j| ((2 * j as i64 - middle).abs(), j));
        round_gates.extend(best);
    }
    let pieced = seal(map, tiles, &way);
    let mut gate_at = vec![false; way.len()];
    // Tiles since the last gate (or since the start: half the stretch, so
    // even a short wall gets one in its middle).
    let mut since = GATE_EVERY / 2;
    for (i, &tile) in way.iter().enumerate() {
        since += 1;
        if !pieced[i] {
            continue;
        }
        // A piece among the trees is never a gate.
        let clear = ground(tile.0, tile.1) == WallGround::Open;
        let crossed = clear && road(tile.0, tile.1);
        // A gate in a straight stretch, with open ground either side to
        // walk through to.
        let straight = clear && across(i).is_some_and(|sides| sides.iter().all(|&t| open(t)));
        let gate = crossed || round_gates.contains(&i) || (since >= GATE_EVERY && straight);
        if gate {
            since = 0;
        }
        gate_at[i] = gate;
    }

    if !smooth {
        let pieces = way
            .iter()
            .enumerate()
            .filter(|&(i, _)| pieced[i])
            .map(|(i, &tile)| WallPiece {
                tile,
                gate: gate_at[i],
            })
            .collect();
        return Some(pieces);
    }

    // A. Leave out inside-corner tiles on open border turns where the fourth
    // tile of the 2x2 block is not the player's land.
    let mut omitted = vec![false; way.len()];
    for i in 1..way.len().saturating_sub(1) {
        if omitted[i - 1] {
            continue;
        }
        let (prev, cur, next) = (way[i - 1], way[i], way[i + 1]);
        if (next.0 - prev.0).abs() != 1 || (next.1 - prev.1).abs() != 1 {
            continue;
        }
        if ![i - 1, i, i + 1]
            .iter()
            .all(|&k| pieced[k] && border(way[k]) && ground(way[k].0, way[k].1) == WallGround::Open)
        {
            continue;
        }
        let lo = i.saturating_sub(SMOOTH_GATE_CLEARANCE);
        let hi = (i + SMOOTH_GATE_CLEARANCE).min(way.len() - 1);
        if (lo..=hi).any(|k| gate_at[k]) {
            continue;
        }
        let fourth = (prev.0 + next.0 - cur.0, prev.1 + next.1 - cur.1);
        let fourth_not_ours = territory.owner(fourth.0, fourth.1) != Some(player)
            || map.terrain(fourth.0, fourth.1) != Terrain::Land;
        if fourth_not_ours {
            omitted[i] = true;
        }
    }

    // Count the pieces left after smoothing, so a beach gets the same
    // spacing on stairs as on a straight stretch. Keep road gates clear.
    let min_between = (GATE_EVERY / 2) as usize;
    let mut since = GATE_EVERY / 2;
    for i in 0..way.len().saturating_sub(1) {
        if omitted[i] || !pieced[i] {
            continue;
        }
        since += 1;
        if gate_at[i] {
            since = 0;
            continue;
        }
        let (x, z) = way[i];
        if since < GATE_EVERY
            || i == 0
            || !open((x, z))
            || (i + 1..way.len())
                .filter(|&j| pieced[j] && !omitted[j])
                .take(min_between)
                .any(|j| gate_at[j])
        {
            continue;
        }
        // On an end-on diagonal the tower needs an axis to face. Keep
        // the next stair of the original route beside it in that case.
        let (prev, next) = (way[i - 1], way[i + 1]);
        let keep_step = omitted[i - 1] && omitted[i + 1] && next.0 - prev.0 == next.1 - prev.1;
        let clear = STEPS.iter().any(|&(dx, dz)| {
            let land = (x - dx, z - dz);
            let sea = (x + dx, z + dz);
            sea.0.abs() <= half
                && sea.1.abs() <= half
                && map.terrain(sea.0, sea.1) == Terrain::Water
                && open(land)
                && (land != prev || omitted[i - 1])
                && (land != next || (omitted[i + 1] && !keep_step))
        });
        if clear {
            gate_at[i] = true;
            if keep_step {
                omitted[i + 1] = false;
            }
            since = 0;
        }
    }

    let mut pieces: Vec<WallPiece> = way
        .iter()
        .enumerate()
        .filter(|&(i, _)| pieced[i] && !omitted[i])
        .map(|(i, &tile)| WallPiece {
            tile,
            gate: gate_at[i],
        })
        .collect();

    // B. Add gates on face-on (+x, -z) diagonal triples when open on all four
    // edge neighbours and far enough from other gates and from both ends.
    let count = pieces.len();
    for i in 1..count.saturating_sub(1) {
        if i < min_between || count - 1 - i < min_between {
            continue;
        }
        let (prev, cur, next) = (pieces[i - 1].tile, pieces[i].tile, pieces[i + 1].tile);
        let ew_a = (cur.0 - 1, cur.1 + 1);
        let ew_b = (cur.0 + 1, cur.1 - 1);
        let face_on_triple = (prev == ew_a && next == ew_b) || (prev == ew_b && next == ew_a);
        if !face_on_triple {
            continue;
        }
        if pieces[i - 1].gate
            || pieces[i].gate
            || pieces[i + 1].gate
            || ground(cur.0, cur.1) != WallGround::Open
        {
            continue;
        }
        if !STEPS.iter().all(|&(dx, dz)| open((cur.0 + dx, cur.1 + dz))) {
            continue;
        }
        let lo = i.saturating_sub(min_between);
        let hi = (i + min_between).min(count - 1);
        if (lo..i).any(|g| pieces[g].gate) || ((i + 1)..=hi).any(|g| pieces[g].gate) {
            continue;
        }
        pieces[i].gate = true;
    }

    Some(pieces)
}

/// Which tiles of `way` get a piece of wall: each open one, then a tree or
/// a peak wherever a walker could still get across the line without one.
///
/// A tree stops a walker only round its trunk, so a tree on the line between
/// two pieces closes it, but two side by side on it may stand far enough
/// apart for a walker to pass between them, and so may a peak and what is
/// beside it. So each stretch of the line without pieces (between pieces,
/// or the line's ends) is followed on the movement grid as pathfinding has
/// it ([`TileGround::blocks`]), and while there is a way across it a piece
/// goes on the first tree or peak that way passes. Ground people walk over
/// is left to its gap.
fn seal(map: &GameMap, tiles: &TileGround, way: &[(i32, i32)]) -> Vec<bool> {
    let ground = |k: usize| tiles.at(way[k].0, way[k].1);
    let mut pieced: Vec<bool> = (0..way.len())
        .map(|k| ground(k) == WallGround::Open)
        .collect();
    // Looked up, never iterated.
    let index: HashMap<(i32, i32), usize> = way.iter().enumerate().map(|(k, &t)| (t, k)).collect();
    let mut start = 0;
    while start < way.len() {
        let bare = |k: usize, pieced: &[bool]| !pieced[k] && ground(k) != WallGround::Taken;
        if !bare(start, &pieced) {
            start += 1;
            continue;
        }
        let mut end = start;
        while end < way.len() && bare(end, &pieced) {
            end += 1;
        }
        while let Some(passed) = way_across(map, tiles, way, &index, start..end, &pieced) {
            let Some(k) = passed.into_iter().find(|&k| ground(k) == WallGround::Node) else {
                break;
            };
            pieced[k] = true;
        }
        start = end;
    }
    pieced
}

/// A way a walker could cross the line at `way[run]` (tiles without a
/// piece), on the movement grid: from a cell beside the line on one side to
/// one on the other, through the cells of the run's tiles and of those
/// beside them. Every other tile of the way, and the ground just past
/// either end of the line, counts as shut. The tiles of the run it passes,
/// in order, if there is one.
fn way_across(
    map: &GameMap,
    tiles: &TileGround,
    way: &[(i32, i32)],
    index: &HashMap<(i32, i32), usize>,
    run: Range<usize>,
    pieced: &[bool],
) -> Option<Vec<usize>> {
    let step = |a: (i32, i32), b: (i32, i32)| (b.0 - a.0, b.1 - a.1);
    // The tiles to the left and the right of each step into and out of the
    // run's tiles.
    let mut left = BTreeSet::new();
    let mut right = BTreeSet::new();
    for k in run.clone() {
        let tile = way[k];
        let into = k.checked_sub(1).map(|j| step(way[j], tile));
        let out = way.get(k + 1).map(|&next| step(tile, next));
        for (dx, dz) in into.into_iter().chain(out) {
            // A quarter turn to the left of the step.
            let (lx, lz) = (-dz, dx);
            for (side, (sx, sz)) in [(&mut left, (lx, lz)), (&mut right, (-lx, -lz))] {
                let beside = (tile.0 + sx, tile.1 + sz);
                if !index.contains_key(&beside) {
                    side.insert(beside);
                }
            }
        }
    }
    // A tile on both sides lies between two stretches of the run: it is on
    // neither.
    let between: Vec<(i32, i32)> = left.intersection(&right).copied().collect();
    for tile in &between {
        left.remove(tile);
        right.remove(tile);
    }
    // Just past the line's ends, where the wall stops.
    let past_ends: Vec<(i32, i32)> = [
        (run.start == 0 && way.len() > 1).then(|| {
            let (dx, dz) = step(way[0], way[1]);
            (way[0].0 - dx, way[0].1 - dz)
        }),
        (run.end == way.len() && way.len() > 1).then(|| {
            let last = way.len() - 1;
            let (dx, dz) = step(way[last - 1], way[last]);
            (way[last].0 + dx, way[last].1 + dz)
        }),
    ]
    .into_iter()
    .flatten()
    .collect();
    let shut = |cell: Cell| {
        tiles_of(cell).any(|tile| {
            past_ends.contains(&tile)
                || index
                    .get(&tile)
                    .is_some_and(|&k| !run.contains(&k) || pieced[k])
        })
    };
    // Looked up, never iterated.
    let region: HashSet<Cell> = run
        .clone()
        .map(|k| way[k])
        .chain(left.iter().copied())
        .chain(right.iter().copied())
        .chain(between)
        .flat_map(cells_of)
        .collect();
    let free = |cell: Cell| {
        let (x, z) = grid_position(cell.0, cell.1);
        region.contains(&cell) && !shut(cell) && map.is_land(x, z) && !tiles.blocks(cell)
    };
    // Beside the line, not on it.
    let off_line = |cell: Cell| tiles_of(cell).all(|tile| !index.contains_key(&tile));
    let ends: HashSet<Cell> = right
        .iter()
        .flat_map(|&tile| cells_of(tile))
        .filter(|&cell| off_line(cell) && free(cell))
        .collect();
    // Each cell reached, from the cell before it. Looked up, never iterated.
    let mut came: HashMap<Cell, Cell> = HashMap::new();
    let mut queue = VecDeque::new();
    for cell in left.iter().flat_map(|&tile| cells_of(tile)) {
        if off_line(cell) && free(cell) && !came.contains_key(&cell) {
            came.insert(cell, cell);
            queue.push_back(cell);
        }
    }
    while let Some(cell) = queue.pop_front() {
        if ends.contains(&cell) {
            let mut cells = vec![cell];
            let mut at = cell;
            while came[&at] != at {
                at = came[&at];
                cells.push(at);
            }
            let mut passed = Vec::new();
            for cell in cells.into_iter().rev() {
                for tile in tiles_of(cell) {
                    if let Some(&k) = index.get(&tile) {
                        if run.contains(&k) && !passed.contains(&k) {
                            passed.push(k);
                        }
                    }
                }
            }
            return Some(passed);
        }
        // Four ways: a diagonal step needs both cells beside it free, so it
        // reaches nothing these don't.
        for (dx, dz) in STEPS {
            let next = (cell.0 + dx, cell.1 + dz);
            if !came.contains_key(&next) && free(next) {
                came.insert(next, cell);
                queue.push_back(next);
            }
        }
    }
    None
}

/// The cheapest way from `from` to `to`, each tile costing what `cost`
/// says (`None`: not on the way), four ways from tile to tile, both ends
/// included. Ties go to the tile found first (steps tried in [`STEPS`]
/// order), so it is the same way every time. `None` if there is none
/// within [`MAX_WALL_TILES`] tiles.
fn wall_way(
    from: (i32, i32),
    to: (i32, i32),
    cost: impl Fn((i32, i32)) -> Option<u32>,
) -> Option<Vec<(i32, i32)>> {
    // Each tile reached: the tile before it, the cost so far and the tiles
    // so far. Looked up, never iterated.
    let mut best: HashMap<(i32, i32), ((i32, i32), u32, usize)> = HashMap::new();
    best.insert(from, (from, 0, 1));
    // Cheapest first, then first found.
    let mut queue = BinaryHeap::from([Reverse((0u32, 0u32, from))]);
    let mut found = 0u32;
    while let Some(Reverse((spent, _, tile))) = queue.pop() {
        let (_, known, tiles) = best[&tile];
        if spent > known {
            continue;
        }
        if tile == to {
            let mut way = vec![to];
            let mut at = to;
            while at != from {
                at = best[&at].0;
                way.push(at);
            }
            way.reverse();
            return Some(way);
        }
        if tiles >= MAX_WALL_TILES {
            continue;
        }
        for (dx, dz) in STEPS {
            let next = (tile.0 + dx, tile.1 + dz);
            let Some(step) = cost(next) else {
                continue;
            };
            let total = spent + step;
            if best.get(&next).is_some_and(|&(_, known, _)| known <= total) {
                continue;
            }
            best.insert(next, (tile, total, tiles + 1));
            found += 1;
            queue.push(Reverse((total, found, next)));
        }
    }
    None
}

/// Which way a gate at `tile` faces, from the wall pieces beside it
/// (`walled`): `true` when the wall runs along x (so the way through runs
/// along z). A gate with wall on both axes, or none, runs along x.
pub fn runs_along_x(tile: (i32, i32), walled: impl Fn(i32, i32) -> bool) -> bool {
    let along_x = walled(tile.0 + 1, tile.1) || walled(tile.0 - 1, tile.1);
    let along_z = walled(tile.0, tile.1 + 1) || walled(tile.0, tile.1 - 1);
    along_x || !along_z
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::MapKind;
    use crate::territory::Claim;

    /// An open map all land, with player 1 holding a disc round the middle.
    fn world() -> (GameMap, Territory) {
        let map = GameMap::generate(MapKind::Open, 1, 40);
        let claims = [Claim {
            radius: 12.0,
            ..Claim::new(1, PlayerId(1), 0.0, 0.0)
        }];
        let territory = Territory::compute(map.half(), &claims);
        (map, territory)
    }

    #[test]
    fn the_border_is_a_ring_one_or_two_tiles_wide() {
        let (map, territory) = world();
        let me = PlayerId(1);
        // The edge of the disc, straight out along x.
        assert!(on_border(&map, &territory, me, 12, 0));
        assert!(!on_border(&map, &territory, me, 10, 0));
        assert!(!on_border(&map, &territory, me, 13, 0));
        assert!(!on_border(&map, &territory, me, 0, 0));
        // Someone else's border is not.
        assert!(!on_border(&map, &territory, PlayerId(2), 12, 0));
    }

    #[test]
    fn both_slopes_of_beach_get_gates_at_the_normal_interval() {
        let me = PlayerId(1);
        for (kind, from, to) in [
            (MapKind::EastWest, (-38, 25), (-60, 3)),
            (MapKind::NorthSouth, (-41, -21), (-62, 0)),
        ] {
            // Both stretches of beach are coordinates on the original coast.
            let setup = crate::SkirmishSetup {
                map: kind,
                fair_starts: false,
                geography: crate::Geography::Original,
                ..Default::default()
            };
            let map = GameMap::for_match(&setup, 12345, 256);
            let (x, z) = map.starts()[0];
            let land = Territory::compute(map.half(), &[Claim::new(1, me, x, z)]);
            let plan = wall_plan(&map, &land, me, from, to, &TileGround::default(), |_, _| {
                false
            })
            .unwrap();
            let gates: Vec<_> = plan
                .iter()
                .enumerate()
                .filter_map(|(i, p)| p.gate.then_some(i))
                .collect();
            assert!(gates.len() >= 2, "{kind:?}: {gates:?}");
            assert!(gates
                .windows(2)
                .all(|pair| pair[1] - pair[0] == GATE_EVERY as usize));
            for i in gates {
                let (x, z) = plan[i].tile;
                assert!(on_border(&map, &land, me, x, z));
                assert!(STEPS.iter().any(|&(dx, dz)| {
                    map.terrain(x + dx, z + dz) == Terrain::Water
                        && map.terrain(x - dx, z - dz) == Terrain::Land
                        && !plan.iter().any(|p| p.tile == (x - dx, z - dz))
                }));
            }
        }
    }

    /// Ends a client set to anything at all: off the map, and so nowhere.
    #[test]
    fn an_end_far_off_the_map_finds_no_border() {
        let (map, territory) = world();
        let me = PlayerId(1);
        for far in [i32::MIN, i32::MIN + 1, i32::MAX - 1, i32::MAX] {
            assert_eq!(map.terrain(far, 0), Terrain::Water, "{far}");
            assert_eq!(map.terrain(0, far), Terrain::Water, "{far}");
            assert_eq!(map.land_regions().at(far as f32, 0.0), None, "{far}");
            assert!(!on_border(&map, &territory, me, far, 0), "{far}");
            assert!(!on_border(&map, &territory, me, 0, far), "{far}");
            assert_eq!(snap_to_border(&map, &territory, me, far as f32, 0.0), None);
            assert_eq!(snap_to_border(&map, &territory, me, 0.0, far as f32), None);
            assert!(wall_plan(
                &map,
                &territory,
                me,
                (far, 0),
                (12, 0),
                &TileGround::default(),
                |_, _| false,
            )
            .is_none());
        }
        // Just off the map's edge is still looked at.
        assert_eq!(
            snap_to_border(&map, &territory, me, 14.0, 0.0),
            Some((12, 0))
        );
    }

    #[test]
    fn a_wall_follows_the_border_without_diagonal_gaps() {
        let (map, territory) = world();
        let me = PlayerId(1);
        let from = snap_to_border(&map, &territory, me, 14.0, 0.0).unwrap();
        let to = snap_to_border(&map, &territory, me, 0.0, 14.0).unwrap();
        let plan = wall_plan(
            &map,
            &territory,
            me,
            from,
            to,
            &TileGround::default(),
            |_, _| false,
        )
        .unwrap();
        assert_eq!(plan.first().unwrap().tile, from);
        assert_eq!(plan.last().unwrap().tile, to);
        for pair in plan.windows(2) {
            let (a, b) = (pair[0].tile, pair[1].tile);
            assert_eq!((a.0 - b.0).abs().max((a.1 - b.1).abs()), 1, "{a:?} {b:?}");
        }
        for piece in &plan {
            assert!(on_border(&map, &territory, me, piece.tile.0, piece.tile.1));
        }
        // A quarter of the way round: gates, but not many.
        let gates = plan.iter().filter(|p| p.gate).count();
        assert!(gates >= 1 && gates <= plan.len() / GATE_EVERY as usize + 1);
    }

    #[test]
    fn a_road_gets_a_gate_and_what_stands_in_the_way_gets_no_wall() {
        let (map, territory) = world();
        let me = PlayerId(1);
        let (from, to) = ((12, 0), (0, 12));
        let open = wall_plan(
            &map,
            &territory,
            me,
            from,
            to,
            &TileGround::default(),
            |_, _| false,
        )
        .unwrap();
        let (tree, road) = (open[5].tile, open[2].tile);
        let plan = wall_plan(
            &map,
            &territory,
            me,
            from,
            to,
            &TileGround::new(&[Occupant {
                x: tree.0 as f32,
                z: tree.1 as f32,
                size: 1,
                kind: OccupantKind::Building(BuildingType::Wall),
                owner: Some(me),
                claimed: false,
            }]),
            |x, z| (x, z) == road,
        )
        .unwrap();
        let tiles: Vec<(i32, i32)> = plan.iter().map(|p| p.tile).collect();
        assert!(!tiles.contains(&tree));
        assert!(tiles.contains(&road));
        assert!(plan.iter().any(|p| p.tile == road && p.gate));
    }

    /// A tree at (x, z).
    fn tree(x: f32, z: f32) -> Occupant {
        Occupant {
            x,
            z,
            size: ResourceType::Wood.footprint(),
            kind: OccupantKind::Resource(ResourceType::Wood),
            owner: None,
            claimed: false,
        }
    }

    /// Two tiles side by side on a straight stretch of a wall from (12, 0)
    /// to (0, 12) on open ground, and the way it takes from one to the other
    /// (a step of one tile).
    fn straight_stretch() -> ((i32, i32), (i32, i32), (i32, i32)) {
        let (map, territory) = world();
        let open = wall_plan(
            &map,
            &territory,
            PlayerId(1),
            (12, 0),
            (0, 12),
            &TileGround::default(),
            |_, _| false,
        )
        .unwrap();
        let tiles: Vec<(i32, i32)> = open.iter().map(|p| p.tile).collect();
        let i = (1..tiles.len() - 2)
            .find(|&i| {
                let step = |a: (i32, i32), b: (i32, i32)| (b.0 - a.0, b.1 - a.1);
                let s = step(tiles[i], tiles[i + 1]);
                step(tiles[i - 1], tiles[i]) == s && step(tiles[i + 1], tiles[i + 2]) == s
            })
            .expect("a straight stretch");
        let s = (tiles[i + 1].0 - tiles[i].0, tiles[i + 1].1 - tiles[i].1);
        (tiles[i], tiles[i + 1], s)
    }

    #[test]
    fn a_tree_takes_only_the_tiles_whose_middle_it_blocks() {
        // Near a tile's middle: that tile only.
        let ground = TileGround::new(&[tree(3.1, 4.0)]);
        assert_eq!(ground.at(3, 4), WallGround::Node);
        assert_eq!(ground.at(4, 4), WallGround::Open);
        assert_eq!(ground.at(2, 4), WallGround::Open);
        // On the edge between two: both, as it blocks both middles.
        let ground = TileGround::new(&[tree(3.48, 4.0)]);
        assert_eq!(ground.at(3, 4), WallGround::Node);
        assert_eq!(ground.at(4, 4), WallGround::Node);
        // An oil seep is walked over round its middle, and an oil well goes
        // on it: the wall goes round it.
        let seep = TileGround::new(&[Occupant {
            size: ResourceType::Oil.footprint(),
            kind: OccupantKind::Resource(ResourceType::Oil),
            ..tree(3.0, 4.0)
        }]);
        assert_eq!(seep.at(4, 5), WallGround::Taken);
    }

    #[test]
    fn a_wall_goes_between_the_trees_and_on_one_only_where_a_walker_would_pass() {
        let (map, territory) = world();
        let me = PlayerId(1);
        let plan = |trees: &[Occupant]| {
            wall_plan(
                &map,
                &territory,
                me,
                (12, 0),
                (0, 12),
                &TileGround::new(trees),
                |_, _| false,
            )
            .unwrap()
        };
        let open = plan(&[]);
        let (a, b, (dx, dz)) = straight_stretch();
        let has = |plan: &[WallPiece], tile| plan.iter().any(|p| p.tile == tile);

        // A tree on the line between two pieces closes it: no piece on it,
        // and one on each tile beside it.
        let lone = plan(&[tree(a.0 as f32, a.1 as f32)]);
        assert!(!has(&lone, a));
        assert_eq!(lone.len(), open.len() - 1);

        // Two side by side, but standing apart along the line (each well
        // off its tile's middle, away from the other): a walker passes
        // between them, so one of them gets a piece too.
        let apart = [
            tree(a.0 as f32 - 0.4 * dx as f32, a.1 as f32 - 0.4 * dz as f32),
            tree(b.0 as f32 + 0.4 * dx as f32, b.1 as f32 + 0.4 * dz as f32),
        ];
        let ground = TileGround::new(&apart);
        assert_eq!(ground.at(a.0, a.1), WallGround::Node);
        assert_eq!(ground.at(b.0, b.1), WallGround::Node);
        let sealed = plan(&apart);
        assert!(has(&sealed, a) != has(&sealed, b), "{a:?} {b:?}");
        assert_eq!(sealed.len(), open.len() - 1);
        // No gate among the trees.
        assert!(sealed.iter().all(|p| !p.gate || p.tile != a && p.tile != b));

        // Close together, they shut the line between them themselves.
        let close = [
            tree(a.0 as f32 + 0.3 * dx as f32, a.1 as f32 + 0.3 * dz as f32),
            tree(b.0 as f32 - 0.3 * dx as f32, b.1 as f32 - 0.3 * dz as f32),
        ];
        let shut = plan(&close);
        assert!(!has(&shut, a) && !has(&shut, b));
        assert_eq!(shut.len(), open.len() - 2);
    }

    /// [`world`], with player 2 holding a disc right beside player 1's east
    /// side, so the land past it there is someone else's.
    fn neighbours() -> (GameMap, Territory) {
        let map = GameMap::generate(MapKind::Open, 1, 40);
        let claims = [
            Claim {
                radius: 12.0,
                ..Claim::new(1, PlayerId(1), 0.0, 0.0)
            },
            Claim {
                radius: 12.0,
                ..Claim::new(2, PlayerId(2), 25.0, 0.0)
            },
        ];
        let territory = Territory::compute(map.half(), &claims);
        (map, territory)
    }

    /// A wall up player 1's east side, from about (12, -7) to (12, 7),
    /// past whatever `ground` says is there.
    fn east_wall((map, territory): &(GameMap, Territory), ground: &TileGround) -> Vec<WallPiece> {
        let me = PlayerId(1);
        let from = snap_to_border(map, territory, me, 12.0, -7.0).unwrap();
        let to = snap_to_border(map, territory, me, 12.0, 7.0).unwrap();
        wall_plan(map, territory, me, from, to, ground, |_, _| false).unwrap()
    }

    /// A rare site on player 1's east border, at (11, 0).
    fn site_on_the_border() -> TileGround {
        TileGround::new(&[Occupant {
            x: 11.0,
            z: 0.0,
            size: crate::SITE_SIZE,
            kind: OccupantKind::Rare,
            owner: None,
            claimed: false,
        }])
    }

    /// Every piece on open ground, each beside the next: no gap.
    fn assert_unbroken(plan: &[WallPiece], ground: &TileGround) {
        for piece in plan {
            assert_eq!(ground.at(piece.tile.0, piece.tile.1), WallGround::Open);
        }
        for pair in plan.windows(2) {
            let (a, b) = (pair[0].tile, pair[1].tile);
            assert_eq!((a.0 - b.0).abs().max((a.1 - b.1).abs()), 1, "{a:?} {b:?}");
        }
    }

    #[test]
    fn a_rare_site_keeps_the_ring_its_merchants_camp_on_clear_of_wall() {
        let ground = site_on_the_border();
        for index in 0..crate::MERCHANT_SPOTS {
            let (x, z) = crate::rares::spot((11.0, 0.0), index);
            let tile = ((x + 0.5).floor() as i32, (z + 0.5).floor() as i32);
            assert_eq!(ground.at(tile.0, tile.1), WallGround::Taken, "{tile:?}");
        }
        assert_eq!(ground.at(11, 3), WallGround::Open);
    }

    #[test]
    fn a_wall_goes_round_the_far_side_of_a_rare_site_on_the_border() {
        let world = world();
        let (map, territory) = &world;
        let me = PlayerId(1);
        assert!(on_border(map, territory, me, 12, 0));
        let ground = site_on_the_border();
        let plan = east_wall(&world, &ground);
        assert_unbroken(&plan, &ground);
        // Past the border, on no one's land and not far past it.
        let past: Vec<&WallPiece> = plan
            .iter()
            .filter(|p| territory.owner(p.tile.0, p.tile.1) != Some(me))
            .collect();
        assert!(!past.is_empty());
        for piece in &past {
            assert_eq!(territory.owner(piece.tile.0, piece.tile.1), None);
            assert!(may_stand(territory, me, piece.tile.0, piece.tile.1));
        }
        // The site and its ring inside: the wall runs east of every tile of
        // it.
        for z in -2..=2 {
            for x in 9..=13 {
                assert_eq!(ground.at(x, z), WallGround::Taken);
                assert!(
                    plan.iter().any(|p| p.tile.1 == z && p.tile.0 > x),
                    "({x}, {z}) is outside"
                );
            }
        }
    }

    #[test]
    fn where_the_far_side_is_someone_elses_a_wall_goes_round_the_near_side_with_a_gate() {
        let world = neighbours();
        let (map, territory) = &world;
        let me = PlayerId(1);
        assert_eq!(territory.owner(13, 0), Some(PlayerId(2)));
        let ground = site_on_the_border();
        let plan = east_wall(&world, &ground);
        assert_unbroken(&plan, &ground);
        // Never on player 2's land: round the inside of the site.
        for piece in &plan {
            assert_eq!(territory.owner(piece.tile.0, piece.tile.1), Some(me));
        }
        let inside: Vec<&WallPiece> = plan
            .iter()
            .filter(|p| !on_border(map, territory, me, p.tile.0, p.tile.1))
            .collect();
        assert!(!inside.is_empty());
        // With a gate in the way round, onto the site's ground, so the
        // player's merchants can get to it.
        let gate = inside.iter().find(|p| p.gate).expect("a gate to the site");
        let (gx, gz) = gate.tile;
        assert!([(gx + 1, gz), (gx - 1, gz), (gx, gz + 1), (gx, gz - 1)]
            .iter()
            .any(|&(x, z)| ground.at(x, z) == WallGround::Taken));
    }

    #[test]
    fn a_wall_leaves_a_gap_only_where_there_is_no_short_way_round() {
        let walled_off = neighbours();
        let (map, territory) = &walled_off;
        // A long, narrow field from the middle out to the border, with
        // player 2's land past it: going round would be most of the way to
        // the middle and back.
        let field = |to: i32| {
            TileGround::new(
                &(0..=to)
                    .map(|x| Occupant {
                        x: x as f32,
                        z: 0.0,
                        size: 1,
                        kind: OccupantKind::Building(BuildingType::Farm),
                        owner: Some(PlayerId(1)),
                        claimed: false,
                    })
                    .collect::<Vec<_>>(),
            )
        };
        let ground = field(12);
        let plan = east_wall(&walled_off, &ground);
        for piece in &plan {
            assert!(on_border(
                map,
                territory,
                PlayerId(1),
                piece.tile.0,
                piece.tile.1
            ));
            assert_eq!(ground.at(piece.tile.0, piece.tile.1), WallGround::Open);
        }
        // Without the field, one more piece: the gap.
        assert_eq!(
            plan.len() + 1,
            east_wall(&walled_off, &TileGround::default()).len()
        );
        // With no one's land past it, the wall steps round its end instead.
        let open = world();
        let ground = field(12);
        assert_unbroken(&east_wall(&open, &ground), &ground);
    }

    #[test]
    fn a_wall_goes_past_the_border_only_a_little_and_never_onto_someone_elses_land() {
        let (_, territory) = neighbours();
        let me = PlayerId(1);
        // Player 1's disc reaches x = -12 going west, where no one is.
        assert!(may_stand(&territory, me, 0, 0));
        assert!(may_stand(&territory, me, -12 - PAST_BORDER, 0));
        assert!(!may_stand(&territory, me, -12 - PAST_BORDER - 1, 0));
        assert!(!may_stand(&territory, me, 13, 0));
    }

    #[test]
    fn no_wall_off_the_border() {
        let (map, territory) = world();
        let me = PlayerId(1);
        let open = &TileGround::default();
        let no_road = |_: i32, _: i32| false;
        assert!(wall_plan(&map, &territory, me, (0, 0), (12, 0), open, no_road).is_none());
        // Too far round in one go.
        let far = wall_plan(&map, &territory, me, (12, 0), (-12, 0), open, no_road);
        assert!(far.is_none() || far.unwrap().len() <= MAX_WALL_TILES);
        assert!(snap_to_border(&map, &territory, me, 0.0, 0.0).is_none());
    }

    #[test]
    fn a_gate_faces_across_its_wall() {
        let walled = |tiles: &'static [(i32, i32)]| move |x: i32, z: i32| tiles.contains(&(x, z));
        assert!(runs_along_x((0, 0), walled(&[(1, 0), (-1, 0)])));
        assert!(!runs_along_x((0, 0), walled(&[(0, 1), (0, -1)])));
        assert!(runs_along_x((0, 0), walled(&[])));
    }

    /// Wall a full circular default `Claim` (radius 22) in four stretches, each
    /// later stretch seeing the earlier pieces as solid ground.
    fn plan_full_default_claim(
        map: &GameMap,
        territory: &Territory,
        me: PlayerId,
        smooth: bool,
    ) -> (Vec<Vec<WallPiece>>, Vec<WallPiece>) {
        // Four evenly spaced border anchors (not on the 1-tile cardinal spikes)
        // so four stretches wall the entire radius-22 disc within MAX_WALL_TILES.
        let anchors = [
            snap_to_border(map, territory, me, 21.0, 4.0).unwrap(),
            snap_to_border(map, territory, me, -4.0, 21.0).unwrap(),
            snap_to_border(map, territory, me, -21.0, -4.0).unwrap(),
            snap_to_border(map, territory, me, 4.0, -21.0).unwrap(),
        ];
        let mut occupants: Vec<Occupant> = Vec::new();
        let mut stretches = Vec::new();
        let mut all = Vec::new();
        for s in 0..4 {
            let from = anchors[s];
            let to = anchors[(s + 1) % 4];
            let ground = TileGround::new(&occupants);
            let plan = if smooth {
                wall_plan(map, territory, me, from, to, &ground, |_, _| false)
            } else {
                wall_plan_stepped(map, territory, me, from, to, &ground, |_, _| false)
            }
            .unwrap_or_else(|| panic!("stretch {s} failed"));
            for &piece in &plan {
                occupants.push(Occupant {
                    x: piece.tile.0 as f32,
                    z: piece.tile.1 as f32,
                    size: 1,
                    kind: OccupantKind::Building(if piece.gate {
                        BuildingType::Gate
                    } else {
                        BuildingType::Wall
                    }),
                    owner: Some(me),
                    claimed: false,
                });
                all.push(piece);
            }
            stretches.push(plan);
        }
        (stretches, all)
    }

    fn four_way_outside_flood_reaches_player_land(
        map: &GameMap,
        territory: &Territory,
        me: PlayerId,
        pieces: &[WallPiece],
    ) -> Option<(i32, i32)> {
        let walled: HashSet<(i32, i32)> = pieces.iter().map(|p| p.tile).collect();
        let half = map.half();
        let start = (half - 1, 0);
        assert_ne!(territory.owner(start.0, start.1), Some(me));
        assert!(!walled.contains(&start));
        let mut seen = HashSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some((x, z)) = queue.pop_front() {
            if territory.owner(x, z) == Some(me) {
                return Some((x, z));
            }
            for (dx, dz) in STEPS {
                let next = (x + dx, z + dz);
                if next.0.abs() > half || next.1.abs() > half {
                    continue;
                }
                if !walled.contains(&next) && seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        None
    }

    #[test]
    fn smoothed_default_claim_ring_stays_closed_and_adds_face_on_gates() {
        let map = GameMap::generate(MapKind::Open, 1, 50);
        let me = PlayerId(1);
        // A city may be placed on half tiles. This case avoids 1-tile
        // cardinal spikes at the edge of its claim.
        let claims = [Claim::new(1, me, 0.5, 0.5)];
        assert_eq!(claims[0].radius, crate::BORDER_RADIUS);
        let territory = Territory::compute(map.half(), &claims);

        let (_plain_stretches, plain_all) = plan_full_default_claim(&map, &territory, me, false);
        let (smooth_stretches, smooth_all) = plan_full_default_claim(&map, &territory, me, true);

        let plain_gates = plain_all.iter().filter(|p| p.gate).count();
        let smooth_gates = smooth_all.iter().filter(|p| p.gate).count();
        eprintln!(
            "default Claim (r=22) 4-stretch ring: plain={} pieces ({} gates), smoothed={} pieces ({} gates)",
            plain_all.len(),
            plain_gates,
            smooth_all.len(),
            smooth_gates,
        );
        assert!(smooth_all.len() < plain_all.len());
        assert!(smooth_gates >= plain_gates);

        // 1. Consecutive pieces touch at an edge or a corner; corner-touching
        // pairs have neither shared edge tile walled and at least one not the
        // player's land.
        let smooth_set: HashSet<(i32, i32)> = smooth_all.iter().map(|p| p.tile).collect();
        for stretch in &smooth_stretches {
            for pair in stretch.windows(2) {
                let (a, b) = (pair[0].tile, pair[1].tile);
                let dx = (a.0 - b.0).abs();
                let dz = (a.1 - b.1).abs();
                assert!(dx <= 1 && dz <= 1 && (dx + dz) >= 1, "{a:?} -> {b:?}");
                if dx == 1 && dz == 1 {
                    let s1 = (a.0, b.1);
                    let s2 = (b.0, a.1);
                    assert!(
                        !smooth_set.contains(&s1) && !smooth_set.contains(&s2),
                        "corner pair {a:?}->{b:?} has walled shared tile"
                    );
                    let s1_ours = territory.owner(s1.0, s1.1) == Some(me)
                        && map.terrain(s1.0, s1.1) == Terrain::Land;
                    let s2_ours = territory.owner(s2.0, s2.1) == Some(me)
                        && map.terrain(s2.0, s2.1) == Terrain::Land;
                    assert!(
                        !s1_ours || !s2_ours,
                        "corner pair {a:?}->{b:?} has both shared tiles inside player's land"
                    );
                }
            }
        }
        // Check seams between stretches too.
        for s in 0..4 {
            let a = smooth_stretches[s].last().unwrap().tile;
            let b = smooth_stretches[(s + 1) % 4].first().unwrap().tile;
            let dx = (a.0 - b.0).abs();
            let dz = (a.1 - b.1).abs();
            assert!(
                dx <= 1 && dz <= 1 && (dx + dz) >= 1,
                "seam {s}: {a:?} -> {b:?}"
            );
        }

        // 2. Four-way tile flood from outside reaches no tile of player's land
        // (both plain control and smoothed).
        assert_eq!(
            four_way_outside_flood_reaches_player_land(&map, &territory, me, &plain_all),
            None,
            "plain control leaked"
        );
        assert_eq!(
            four_way_outside_flood_reaches_player_land(&map, &territory, me, &smooth_all),
            None,
            "smoothed plan leaked"
        );

        // 3. Every smoothed piece is a wall_plan piece on the same tile, and
        // every wall_plan gate is still a gate.
        let plain_by_tile: HashMap<(i32, i32), bool> =
            plain_all.iter().map(|p| (p.tile, p.gate)).collect();
        let smooth_by_tile: HashMap<(i32, i32), bool> =
            smooth_all.iter().map(|p| (p.tile, p.gate)).collect();
        for piece in &smooth_all {
            assert!(
                plain_by_tile.contains_key(&piece.tile),
                "smoothed tile {:?} not in wall_plan",
                piece.tile
            );
        }
        for piece in &plain_all {
            if !piece.gate {
                continue;
            }
            assert_eq!(
                smooth_by_tile.get(&piece.tile),
                Some(&true),
                "plain gate {:?} missing in smoothed plan",
                piece.tile
            );
        }

        // 4. Movement-grid seal & individual gate crossability (using the same
        // sub-tile cell model as `seal` and `way_across`).
        let cell_reaches_outside =
            |blocked: &HashSet<(i32, i32)>, start_tile: (i32, i32)| -> bool {
                let half = map.half();
                let free = |cell: Cell| {
                    let (x, z) = grid_position(cell.0, cell.1);
                    x.abs() <= half as f32
                        && z.abs() <= half as f32
                        && map.is_land(x, z)
                        && tiles_of(cell).all(|t| !blocked.contains(&t))
                };
                let mut seen: HashSet<Cell> = HashSet::new();
                let mut queue: VecDeque<Cell> = VecDeque::new();
                for cell in cells_of(start_tile) {
                    if free(cell) && seen.insert(cell) {
                        queue.push_back(cell);
                    }
                }
                while let Some(cell) = queue.pop_front() {
                    if tiles_of(cell).all(|t| territory.owner(t.0, t.1) != Some(me)) {
                        return true;
                    }
                    for (dx, dz) in STEPS {
                        let next = (cell.0 + dx, cell.1 + dz);
                        if !seen.contains(&next) && free(next) {
                            seen.insert(next);
                            queue.push_back(next);
                        }
                    }
                }
                false
            };
        // With all pieces closed (rival), no movement-grid path crosses the ring.
        assert!(
            !cell_reaches_outside(&smooth_set, (0, 0)),
            "movement-grid rival leaked through closed smoothed ring"
        );
        // Opening each gate individually lets an owner cross the ring through it.
        for piece in &smooth_all {
            if !piece.gate {
                continue;
            }
            let mut without_gate = smooth_set.clone();
            without_gate.remove(&piece.tile);
            assert!(
                cell_reaches_outside(&without_gate, (0, 0)),
                "gate {:?} in smoothed ring is not crossable on the movement grid",
                piece.tile
            );
        }

        // 4. Every added gate meets B1 to B4.
        let min_between = (GATE_EVERY / 2) as usize;
        let mut added_gates = 0usize;
        let mut prior_occupants: Vec<Occupant> = Vec::new();
        for stretch in &smooth_stretches {
            let ground = TileGround::new(&prior_occupants);
            for (i, piece) in stretch.iter().enumerate() {
                if piece.gate && plain_by_tile.get(&piece.tile) != Some(&true) {
                    added_gates += 1;
                    // B1: face-on diagonal triple
                    assert!(i > 0 && i + 1 < stretch.len());
                    let (prev, cur, next) = (stretch[i - 1].tile, piece.tile, stretch[i + 1].tile);
                    let ew_a = (cur.0 - 1, cur.1 + 1);
                    let ew_b = (cur.0 + 1, cur.1 - 1);
                    assert!(
                        (prev == ew_a && next == ew_b) || (prev == ew_b && next == ew_a),
                        "added gate {cur:?} not on face-on triple ({prev:?}, {next:?})"
                    );
                    // B2: neither neighbour is a gate
                    assert!(!stretch[i - 1].gate && !stretch[i + 1].gate);
                    // B3: all four edge neighbours are open land
                    for (dx, dz) in STEPS {
                        let (nx, nz) = (cur.0 + dx, cur.1 + dz);
                        assert_eq!(map.terrain(nx, nz), Terrain::Land);
                        assert_eq!(ground.at(nx, nz), WallGround::Open);
                    }
                    // B4: at least GATE_EVERY / 2 kept pieces to both ends and
                    // to the nearest gate on each side
                    assert!(i >= min_between && stretch.len() - 1 - i >= min_between);
                    for (j, other) in stretch.iter().enumerate() {
                        if j != i && other.gate {
                            assert!(
                                i.abs_diff(j) - 1 >= min_between,
                                "added gate at {i} too close to gate at {j}"
                            );
                        }
                    }
                }
            }
            for &piece in stretch {
                prior_occupants.push(Occupant {
                    x: piece.tile.0 as f32,
                    z: piece.tile.1 as f32,
                    size: 1,
                    kind: OccupantKind::Building(if piece.gate {
                        BuildingType::Gate
                    } else {
                        BuildingType::Wall
                    }),
                    owner: Some(me),
                    claimed: false,
                });
            }
        }
        eprintln!("added face-on diagonal gates on clean r=22 4-stretch ring: {added_gates}");
    }

    #[test]
    fn smoothed_plan_adds_face_on_diagonal_gates_and_never_end_on_gates() {
        // Larger disc (radius 30) gives a long enough face-on diagonal arc
        // between straight runs for B1..B4 to trigger cleanly, and an equally
        // long end-on arc that must receive no diagonal gates.
        let map = GameMap::generate(MapKind::Open, 1, 60);
        let me = PlayerId(1);
        let claims = [Claim {
            radius: 30.0,
            ..Claim::new(1, me, 0.0, 0.0)
        }];
        let territory = Territory::compute(map.half(), &claims);
        let open = TileGround::default();

        // Q1 (+x, +z) arc: face-on (+x, -z) diagonal steps.
        let from_ew = snap_to_border(&map, &territory, me, 30.0, 0.0).unwrap();
        let to_ew = snap_to_border(&map, &territory, me, 0.0, 30.0).unwrap();
        let plain_ew =
            wall_plan_stepped(&map, &territory, me, from_ew, to_ew, &open, |_, _| false).unwrap();
        let smooth_ew =
            wall_plan(&map, &territory, me, from_ew, to_ew, &open, |_, _| false).unwrap();
        let plain_ew_gates: HashSet<(i32, i32)> =
            plain_ew.iter().filter(|p| p.gate).map(|p| p.tile).collect();
        let added_ew: Vec<(i32, i32)> = smooth_ew
            .iter()
            .filter(|p| p.gate && !plain_ew_gates.contains(&p.tile))
            .map(|p| p.tile)
            .collect();
        assert!(
            !added_ew.is_empty(),
            "expected at least one added face-on diagonal gate on Q1 arc"
        );

        // Q4 (+x, -z) arc: end-on (+x, +z) diagonal steps — must add NO gates.
        let from_ns = snap_to_border(&map, &territory, me, 30.0, 0.0).unwrap();
        let to_ns = snap_to_border(&map, &territory, me, 0.0, -30.0).unwrap();
        let plain_ns =
            wall_plan_stepped(&map, &territory, me, from_ns, to_ns, &open, |_, _| false).unwrap();
        let smooth_ns =
            wall_plan(&map, &territory, me, from_ns, to_ns, &open, |_, _| false).unwrap();
        let plain_ns_gates: HashSet<(i32, i32)> =
            plain_ns.iter().filter(|p| p.gate).map(|p| p.tile).collect();
        let added_ns: Vec<(i32, i32)> = smooth_ns
            .iter()
            .filter(|p| p.gate && !plain_ns_gates.contains(&p.tile))
            .map(|p| p.tile)
            .collect();
        assert!(
            added_ns.is_empty(),
            "end-on arc must not add diagonal gates, got {added_ns:?}"
        );
    }
}
