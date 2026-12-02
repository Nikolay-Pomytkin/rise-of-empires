//! Generated terrain: which tiles are land and which are water.
//!
//! The map is generated from the match seed, so the sim and anything that
//! replays it get the same tiles. Generation uses only integer hashing and
//! basic float arithmetic (`+ - * /`, `sqrt`, `floor`), which give the same
//! results on every platform, native or WebAssembly.

use serde::{Deserialize, Serialize};

use crate::hash::StateHasher;

/// Where a unit may go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Domain {
    /// Dry land only.
    #[default]
    Land,
    /// Land, and water too, rowing a little boat: a land unit whose owner
    /// has a dockyard.
    Amphibious,
    /// Water only: ships and fishing boats.
    Sea,
}

impl Domain {
    /// Whether a unit of this domain may be at grid position (x, z).
    pub fn allows(self, map: &GameMap, x: f32, z: f32) -> bool {
        match self {
            Domain::Land => map.is_land(x, z),
            Domain::Amphibious => map.on_map(x, z),
            Domain::Sea => map.on_map(x, z) && !map.is_land(x, z),
        }
    }
}

/// What a tile is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Terrain {
    Water = 0,
    Land = 1,
}

/// Map layouts the generator knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum MapKind {
    /// One large island for each empire, separated by water channels, with
    /// ocean around the edge of the map.
    #[default]
    #[serde(alias = "Continents")]
    Islands,
    /// Two great land masses, west and east, split by a wide channel running
    /// north to south. Players alternate sides.
    EastWest,
    /// The same turned on its side: north and south, split by a channel
    /// running east to west.
    NorthSouth,
    /// Land everywhere. Useful for tests and sandbox play.
    Open,
}

impl MapKind {
    /// The maps a player can pick for a match.
    pub const CHOICES: [MapKind; 3] = [MapKind::Islands, MapKind::EastWest, MapKind::NorthSouth];

    pub fn label(self) -> &'static str {
        match self {
            MapKind::Islands => "Islands",
            MapKind::EastWest => "East–West",
            MapKind::NorthSouth => "North–South",
            MapKind::Open => "Open Land",
        }
    }

    /// The map named `text`, ignoring case, spaces and dashes:
    /// "islands", "east-west", "NorthSouth", "open".
    pub fn parse(text: &str) -> Option<MapKind> {
        let squash = |s: &str| -> String {
            s.chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .map(|c| c.to_ascii_lowercase())
                .collect()
        };
        let wanted = squash(text);
        [Self::Islands, Self::EastWest, Self::NorthSouth, Self::Open]
            .into_iter()
            .find(|kind| squash(&format!("{kind:?}")) == wanted || squash(kind.label()) == wanted)
    }

    /// One line for the match settings screen.
    pub fn describe(self) -> &'static str {
        match self {
            MapKind::Islands => "An island for every empire, with the sea between",
            MapKind::EastWest => "Two great lands, west and east, split by a channel",
            MapKind::NorthSouth => "Two great lands, north and south, split by a channel",
            MapKind::Open => "Land everywhere",
        }
    }
}

/// Width of the guaranteed water channel between two continents, in tiles.
const CHANNEL: f32 = 14.0;
/// Ocean kept clear along the map edge, in tiles.
const EDGE_OCEAN: f32 = 14.0;
/// Every start position has dry land at least this far around it, in tiles.
const START_CLEARANCE: f32 = 14.0;
/// Starts are kept at least this far apart, in tiles, so two bases never
/// share their cleared land. (Every layout guarantees it; tests check.)
const START_SPACING: f32 = 50.0;
/// A start has natural dry land (before any clearing) at least this far
/// around it, so it is never by the coast, a lake or the map's edge.
const START_ROOM: f32 = 14.0;
/// How far a start's coast is, in tiles, along one of the compass
/// directions: just past its dry land and well inside its borders
/// ([`crate::BORDER_RADIUS`]), so a dockyard fits there from the start.
const COAST_REACH: [f32; 2] = [15.0, 16.0];
/// Random spots tried for each start before settling for one inland, and
/// then for its middle.
const START_TRIES: usize = 48;

/// Unit vectors for the eight compass directions, written out so no
/// platform's trigonometry can change a map.
const COMPASS: [(f32, f32); 8] = [
    (1.0, 0.0),
    (FRAC_1_SQRT_2, FRAC_1_SQRT_2),
    (0.0, 1.0),
    (-FRAC_1_SQRT_2, FRAC_1_SQRT_2),
    (-1.0, 0.0),
    (-FRAC_1_SQRT_2, -FRAC_1_SQRT_2),
    (0.0, -1.0),
    (FRAC_1_SQRT_2, -FRAC_1_SQRT_2),
];

/// Whether `land` (the terrain before any clearing) is dry at (x, z) and
/// all round it out to [`START_ROOM`], sampled on two rings.
fn roomy(land: &impl Fn(f32, f32) -> bool, x: f32, z: f32) -> bool {
    land(x, z)
        && [START_ROOM * 0.5, START_ROOM].iter().all(|&reach| {
            COMPASS
                .iter()
                .all(|&(dx, dz)| land(x + dx * reach, z + dz * reach))
        })
}

/// Whether `land` has water [`COAST_REACH`] from (x, z) along one of the
/// compass directions: a shore within reach of a start's borders.
fn coastal(land: &impl Fn(f32, f32) -> bool, x: f32, z: f32) -> bool {
    COMPASS.iter().any(|&(dx, dz)| {
        COAST_REACH
            .iter()
            .any(|&reach| !land(x + dx * reach, z + dz * reach))
    })
}

/// `land` on whole tiles, the way the finished map is sampled
/// ([`GameMap::is_land`]).
fn tile_land(land: &impl Fn(f32, f32) -> bool, x: f32, z: f32) -> bool {
    land((x + 0.5).floor(), (z + 0.5).floor())
}

/// A spot [`COAST_REACH`] inland from the first water found walking from
/// `from` along compass direction `direction` (at most `reach` tiles).
fn back_from_shore(
    rng: &mut Rng,
    land: &impl Fn(f32, f32) -> bool,
    from: (f32, f32),
    direction: usize,
    reach: f32,
) -> (f32, f32) {
    let (dx, dz) = COMPASS[direction % COMPASS.len()];
    let back = COAST_REACH[(rng.next() % COAST_REACH.len() as u64) as usize];
    let mut step = 0.0;
    while step < reach && tile_land(land, from.0 + dx * step, from.1 + dz * step) {
        step += 1.0;
    }
    (from.0 + dx * (step - back), from.1 + dz * (step - back))
}

/// A start near `middle`: the first of [`START_TRIES`] random spots from
/// `by_shore` that is [`roomy`], [`coastal`] and [`START_SPACING`] from
/// every start in `taken`; failing that, the first from `inland` that is
/// roomy and apart; failing that, `middle` itself.
fn random_start(
    rng: &mut Rng,
    middle: (f32, f32),
    taken: &[(f32, f32)],
    land: &impl Fn(f32, f32) -> bool,
    mut by_shore: impl FnMut(&mut Rng) -> (f32, f32),
    mut inland: impl FnMut(&mut Rng) -> (f32, f32),
) -> (f32, f32) {
    let apart = |(x, z): (f32, f32)| {
        taken.iter().all(|&(tx, tz)| {
            let (dx, dz) = (x - tx, z - tz);
            (dx * dx + dz * dz).sqrt() >= START_SPACING
        })
    };
    let tiles = |x: f32, z: f32| tile_land(land, x, z);
    for _ in 0..START_TRIES {
        let (x, z) = by_shore(rng);
        let spot = (x.floor(), z.floor());
        if roomy(&tiles, spot.0, spot.1) && coastal(&tiles, spot.0, spot.1) && apart(spot) {
            return spot;
        }
    }
    for _ in 0..START_TRIES {
        let (x, z) = inland(rng);
        let spot = (x.floor(), z.floor());
        if roomy(&tiles, spot.0, spot.1) && apart(spot) {
            return spot;
        }
    }
    middle
}
/// The generator always places at least this many starts.
const MIN_STARTS: usize = 2;
/// Most starts a map can hold: one per player in a full match.
pub const MAX_STARTS: usize = 8;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameMap {
    kind: MapKind,
    /// Tiles run from `-half` to `half` on both axes.
    half: i32,
    side: usize,
    /// Row-major by z, then x.
    tiles: Vec<Terrain>,
    /// Player start positions (grid x, z), on land, one per player in
    /// player order.
    starts: Vec<(f32, f32)>,
    digest: u64,
}

impl GameMap {
    /// Generate a map with the usual two start positions.
    pub fn generate(kind: MapKind, seed: u64, half: i32) -> Self {
        Self::generate_for_players(kind, seed, half, MIN_STARTS)
    }

    /// Generate a map with a start position for each of `players` players
    /// (between two and [`MAX_STARTS`]). The layout depends on the number of
    /// players: an islands map has one island each.
    pub fn generate_for_players(kind: MapKind, seed: u64, half: i32, players: usize) -> Self {
        let half = half.max(1);
        let side = (half * 2 + 1) as usize;
        let players = players.clamp(MIN_STARTS, MAX_STARTS);
        let (tiles, starts) = match kind {
            MapKind::Open => (vec![Terrain::Land; side * side], open_starts(half, players)),
            MapKind::Islands => islands(seed, half, players),
            MapKind::EastWest => split(seed, half, players, Split::EastWest),
            MapKind::NorthSouth => split(seed, half, players, Split::NorthSouth),
        };

        let mut h = StateHasher::new();
        h.u8(kind as u8);
        h.u64(half as u64);
        for tile in &tiles {
            h.u8(*tile as u8);
        }
        for (x, z) in &starts {
            h.f32(*x);
            h.f32(*z);
        }
        let digest = h.finish();

        Self {
            kind,
            half,
            side,
            tiles,
            starts,
            digest,
        }
    }

    pub fn kind(&self) -> MapKind {
        self.kind
    }

    /// Tiles run from `-half()` to `half()` on both axes.
    pub fn half(&self) -> i32 {
        self.half
    }

    /// Terrain of the tile at integer grid coordinates. Off the map is water.
    pub fn terrain(&self, x: i32, z: i32) -> Terrain {
        if x.abs() > self.half || z.abs() > self.half {
            return Terrain::Water;
        }
        let col = (x + self.half) as usize;
        let row = (z + self.half) as usize;
        self.tiles[row * self.side + col]
    }

    /// Whether a unit may stand at grid position (x, z). Tiles are centred on
    /// integer coordinates.
    pub fn is_land(&self, x: f32, z: f32) -> bool {
        if !x.is_finite() || !z.is_finite() {
            return false;
        }
        self.terrain((x + 0.5).floor() as i32, (z + 0.5).floor() as i32) == Terrain::Land
    }

    /// Whether grid position (x, z) is on the map (land or water).
    pub fn on_map(&self, x: f32, z: f32) -> bool {
        if !x.is_finite() || !z.is_finite() {
            return false;
        }
        let (tx, tz) = ((x + 0.5).floor(), (z + 0.5).floor());
        let half = self.half as f32;
        tx.abs() <= half && tz.abs() <= half
    }

    /// The centre of the land tile nearest (x, z), searching outward one
    /// ring of tiles at a time up to `max_rings`. Returns (x, z) unchanged if
    /// it is already on land. Ties go to the first tile found, so the answer
    /// is the same everywhere.
    pub fn nearest_land(&self, x: f32, z: f32, max_rings: i32) -> Option<(f32, f32)> {
        self.nearest_for(Domain::Land, x, z, max_rings)
    }

    /// Like [`Self::nearest_land`], for wherever a unit of `domain` may be:
    /// the nearest water for a ship.
    pub fn nearest_for(
        &self,
        domain: Domain,
        x: f32,
        z: f32,
        max_rings: i32,
    ) -> Option<(f32, f32)> {
        if domain.allows(self, x, z) {
            return Some((x, z));
        }
        if !x.is_finite() || !z.is_finite() {
            return None;
        }
        let (cx, cz) = ((x + 0.5).floor() as i32, (z + 0.5).floor() as i32);
        for ring in 1..=max_rings {
            let mut best: Option<(i32, i32, i32)> = None;
            for dz in -ring..=ring {
                for dx in -ring..=ring {
                    if dx.abs().max(dz.abs()) != ring {
                        continue;
                    }
                    if !domain.allows(self, (cx + dx) as f32, (cz + dz) as f32) {
                        continue;
                    }
                    let d = dx * dx + dz * dz;
                    if best.is_none_or(|(best_d, ..)| d < best_d) {
                        best = Some((d, cx + dx, cz + dz));
                    }
                }
            }
            if let Some((_, tx, tz)) = best {
                return Some((tx as f32, tz as f32));
            }
        }
        None
    }

    /// Player start positions, in player order.
    pub fn starts(&self) -> &[(f32, f32)] {
        &self.starts
    }

    /// Stable fingerprint of the whole map, for state hashing.
    pub fn digest(&self) -> u64 {
        self.digest
    }

    /// The map's separate stretches of dry land: which one each land tile
    /// is on.
    pub fn land_regions(&self) -> LandRegions {
        let mut regions = vec![0u32; self.tiles.len()];
        let mut count = 0;
        for start in 0..self.tiles.len() {
            if regions[start] != 0 || self.tiles[start] != Terrain::Land {
                continue;
            }
            count += 1;
            regions[start] = count;
            let mut stack = vec![start];
            while let Some(i) = stack.pop() {
                let (row, col) = (i / self.side, i % self.side);
                let mut neighbours = Vec::with_capacity(4);
                if row > 0 {
                    neighbours.push(i - self.side);
                }
                if row + 1 < self.side {
                    neighbours.push(i + self.side);
                }
                if col > 0 {
                    neighbours.push(i - 1);
                }
                if col + 1 < self.side {
                    neighbours.push(i + 1);
                }
                for j in neighbours {
                    if regions[j] == 0 && self.tiles[j] == Terrain::Land {
                        regions[j] = count;
                        stack.push(j);
                    }
                }
            }
        }
        LandRegions {
            half: self.half,
            side: self.side,
            regions,
            count,
        }
    }
}

/// Which stretch of dry land each land tile is on. Two land tiles are in the
/// same region when a walk over land, from tile to tile across their sides,
/// links them. (Tiles touching only at a corner don't count: a unit may not
/// be able to squeeze between them.)
#[derive(Debug, Clone)]
pub struct LandRegions {
    half: i32,
    side: usize,
    /// Per tile, row-major like the map's: 0 for water, otherwise the
    /// region, numbered from 1 in the order their first tiles come.
    regions: Vec<u32>,
    count: u32,
}

impl LandRegions {
    /// The region of the tile under grid position (x, z), or `None` on
    /// water or off the map.
    pub fn at(&self, x: f32, z: f32) -> Option<u32> {
        if !x.is_finite() || !z.is_finite() {
            return None;
        }
        let (tx, tz) = ((x + 0.5).floor() as i32, (z + 0.5).floor() as i32);
        if tx.abs() > self.half || tz.abs() > self.half {
            return None;
        }
        let i = (tz + self.half) as usize * self.side + (tx + self.half) as usize;
        Some(self.regions[i]).filter(|&region| region != 0)
    }

    /// How many tiles each region has, region 1 first.
    pub fn sizes(&self) -> Vec<usize> {
        let mut sizes = vec![0; self.count as usize];
        for &region in self.regions.iter().filter(|&&r| r != 0) {
            sizes[region as usize - 1] += 1;
        }
        sizes
    }
}

fn open_starts(half: i32, players: usize) -> Vec<(f32, f32)> {
    // The centre, then points half way to the edge around it.
    const SLOTS: [(f32, f32); MAX_STARTS] = [
        (0.0, 0.0),
        (1.0, 1.0),
        (-1.0, -1.0),
        (1.0, -1.0),
        (-1.0, 1.0),
        (1.0, 0.0),
        (-1.0, 0.0),
        (0.0, 1.0),
    ];
    let far = (half as f32 * 0.5).floor();
    SLOTS
        .iter()
        .take(players)
        .map(|(x, z)| (x * far, z * far))
        .collect()
}

/// SplitMix64: small, fast, and identical everywhere.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Uniform in [0, 1).
    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
}

struct Continent {
    x: f32,
    z: f32,
    radius: f32,
}

/// One island per player, spread over the map, each player starting at the
/// centre of their own.
fn islands(seed: u64, half: i32, players: usize) -> (Vec<Terrain>, Vec<(f32, f32)>) {
    let mut rng = Rng(seed ^ 0x6d61_7067_656e);
    let h = half as f32;
    let count = players.max(MIN_STARTS);
    // Fewer islands are bigger: about the same land in all.
    let size = (0.78 / (count as f32).sqrt()).clamp(0.22, 0.5);
    // Centres stay where the start's cleared land misses the edge ocean.
    let reach = h - EDGE_OCEAN - START_CLEARANCE - 8.0;

    // Best-candidate sampling: each centre is the one of a handful of random
    // candidates farthest from those already placed (and from the edge), so
    // islands spread evenly whatever their number.
    let mut placed: Vec<Continent> = Vec::with_capacity(count);
    while placed.len() < count {
        let mut best: Option<(f32, f32, f32)> = None;
        for _ in 0..24 {
            let x = rng.range(-reach, reach).floor();
            let z = rng.range(-reach, reach).floor();
            let from_edge = (h - x.abs()).min(h - z.abs()) * 1.6;
            let room = placed
                .iter()
                .map(|c| {
                    let (dx, dz) = (c.x - x, c.z - z);
                    (dx * dx + dz * dz).sqrt()
                })
                .fold(from_edge, f32::min);
            if best.is_none_or(|(most, ..)| room > most) {
                best = Some((room, x, z));
            }
        }
        let (_, x, z) = best.expect("candidates were drawn");
        placed.push(Continent {
            x,
            z,
            radius: h * size * rng.range(0.92, 1.08),
        });
    }
    let noise_seed = rng.next() as u32;

    // Each player somewhere on their island, a little way in from its
    // shore in some direction, never right by it.
    let land = |x: f32, z: f32| continent_tile(&placed, &[], x, z, h, noise_seed) == Terrain::Land;
    let mut starts: Vec<(f32, f32)> = Vec::with_capacity(placed.len());
    for island in &placed {
        let wander = island.radius * 0.45;
        let start = random_start(
            &mut rng,
            (island.x, island.z),
            &starts,
            &land,
            |rng| {
                let from = (
                    island.x + rng.range(-wander, wander) * 0.5,
                    island.z + rng.range(-wander, wander) * 0.5,
                );
                let direction = (rng.next() % COMPASS.len() as u64) as usize;
                back_from_shore(rng, &land, from, direction, island.radius * 2.0)
            },
            |rng| {
                (
                    island.x + rng.range(-wander, wander),
                    island.z + rng.range(-wander, wander),
                )
            },
        );
        starts.push(start);
    }

    let side = (half * 2 + 1) as usize;
    let mut tiles = vec![Terrain::Water; side * side];
    for row in 0..side {
        let z = row as f32 - h;
        for col in 0..side {
            let x = col as f32 - h;
            tiles[row * side + col] = continent_tile(&placed, &starts, x, z, h, noise_seed);
        }
    }
    (tiles, starts)
}

/// Which way a two-land map is split, as the player sees it. The camera
/// looks along the grid diagonal, so screen east is grid (+x, -z) and screen
/// north is grid (+x, +z); the map itself is a diamond on screen.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Split {
    /// West and east lands; the channel runs up the screen.
    EastWest,
    /// South and north lands; the channel runs across the screen.
    NorthSouth,
}

impl Split {
    /// Grid (x, z) to (across the channel, along it), in tiles.
    fn rotate(self, x: f32, z: f32) -> (f32, f32) {
        let (east, north) = ((x - z) * FRAC_1_SQRT_2, (x + z) * FRAC_1_SQRT_2);
        match self {
            Split::EastWest => (east, north),
            Split::NorthSouth => (north, east),
        }
    }

    /// Inverse of [`Self::rotate`].
    fn unrotate(self, across: f32, along: f32) -> (f32, f32) {
        let (east, north) = match self {
            Split::EastWest => (across, along),
            Split::NorthSouth => (along, across),
        };
        (
            (east + north) * FRAC_1_SQRT_2,
            (north - east) * FRAC_1_SQRT_2,
        )
    }
}

/// 1/√2, written out so no platform's square root can differ.
const FRAC_1_SQRT_2: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// Two great lands split by a wide, meandering channel through the middle
/// of the map, with ocean around the edge. Players alternate sides (player 1
/// west, or south), each side's players spread evenly along it.
fn split(seed: u64, half: i32, players: usize, split: Split) -> (Vec<Terrain>, Vec<(f32, f32)>) {
    let mut rng = Rng(seed ^ 0x73_706c_6974);
    let h = half as f32;
    let noise_seed = rng.next() as u32;

    // Each land is half the diamond: a triangle whose tip is a corner of the
    // map. Starts sit a third of the way out (near its middle), spread along
    // it where it is still wide.
    let corner = h / FRAC_1_SQRT_2; // centre to corner, rotated
    let across = (corner / 3.0).floor();
    let along_reach = (corner - across) * 0.72;
    let on_side = |side: usize| (players + 1 - side) / 2; // side 0 gets the odd one
    let land = |x: f32, z: f32| {
        let (across, along) = split.rotate(x, z);
        split_tile(&[], x, z, across, along, h, noise_seed) == Terrain::Land
    };
    let mut starts = Vec::with_capacity(players);
    let mut placed_on = [0usize; 2];
    for player in 0..players {
        let side = player % 2;
        let count = on_side(side) as f32;
        let index = placed_on[side] as f32;
        placed_on[side] += 1;
        // Its share of the side, and the middle of it.
        let slot = 2.0 * along_reach / count;
        let along = (-1.0 + (2.0 * index + 1.0) / count) * along_reach;
        let across = if side == 0 { -across } else { across };
        let (x, z) = split.unrotate(across, along);
        let middle = (x.floor(), z.floor());
        // Somewhere along its share, a little way back from the channel's
        // shore (or, failing that, anywhere in the middle of its share).
        let toward_channel = {
            let (x0, z0) = split.unrotate(0.0, 0.0);
            let (x1, z1) = split.unrotate(if side == 0 { 1.0 } else { -1.0 }, 0.0);
            // The across axis is a grid diagonal: one of the compass points.
            let (dx, dz) = (x1 - x0, z1 - z0);
            COMPASS
                .iter()
                .position(|&(cx, cz)| (cx - dx).abs() < 0.01 && (cz - dz).abs() < 0.01)
                .unwrap_or(0)
        };
        let start = random_start(
            &mut rng,
            middle,
            &starts,
            &land,
            |rng| {
                let from = split.unrotate(
                    across + rng.range(-0.25, 0.25) * across.abs(),
                    along + rng.range(-0.35, 0.35) * slot,
                );
                back_from_shore(rng, &land, from, toward_channel, corner)
            },
            |rng| {
                split.unrotate(
                    across + rng.range(-0.25, 0.25) * across.abs(),
                    along + rng.range(-0.35, 0.35) * slot,
                )
            },
        );
        starts.push(start);
    }

    let side = (half * 2 + 1) as usize;
    let mut tiles = vec![Terrain::Water; side * side];
    for row in 0..side {
        let z = row as f32 - h;
        for col in 0..side {
            let x = col as f32 - h;
            let (across, along) = split.rotate(x, z);
            tiles[row * side + col] = split_tile(&starts, x, z, across, along, h, noise_seed);
        }
    }
    (tiles, starts)
}

/// Half the width of a split map's channel, before it wanders, in tiles.
const CHANNEL_HALF_WIDTH: f32 = 34.0;
/// How far a split map's channel swings off the centre line, in tiles.
const CHANNEL_MEANDER: f32 = 40.0;

fn split_tile(
    starts: &[(f32, f32)],
    x: f32,
    z: f32,
    across: f32,
    along: f32,
    h: f32,
    seed: u32,
) -> Terrain {
    for (sx, sz) in starts {
        let (dx, dz) = (x - sx, z - sz);
        if dx * dx + dz * dz <= START_CLEARANCE * START_CLEARANCE {
            return Terrain::Land;
        }
    }
    // The channel's centre wanders with distance along it, and its width
    // breathes between straits and open water.
    let centre = CHANNEL_MEANDER * (fbm(along / 150.0, 0.5, seed ^ 0x11) * 2.0 - 1.0);
    let width = CHANNEL_HALF_WIDTH + 20.0 * (fbm(along / 60.0, 3.5, seed ^ 0x22) - 0.5);
    // Ragged coasts, on the channel and on the open sea.
    let coast = 7.0 * (fbm(x / 26.0, z / 26.0, seed ^ 0x33) - 0.5);
    if (across - centre).abs() <= width + coast {
        return Terrain::Water;
    }
    // Wide bays bite into the outer coast.
    let edge = (h - x.abs()).min(h - z.abs());
    let bays = 90.0 * (fbm(x / 80.0, z / 80.0, seed ^ 0x9e37) - 0.45).max(0.0);
    if edge <= EDGE_OCEAN + bays + coast {
        return Terrain::Water;
    }
    // And the odd lake inland.
    if fbm(x / 50.0, z / 50.0, seed ^ 0x44) > 0.73 {
        return Terrain::Water;
    }
    Terrain::Land
}

fn continent_tile(
    continents: &[Continent],
    starts: &[(f32, f32)],
    x: f32,
    z: f32,
    h: f32,
    seed: u32,
) -> Terrain {
    for (sx, sz) in starts {
        let (dx, dz) = (x - sx, z - sz);
        if dx * dx + dz * dz <= START_CLEARANCE * START_CLEARANCE {
            return Terrain::Land;
        }
    }

    // Warp the plane before measuring distances, so continents come out as
    // irregular blobs and the straits between them bend.
    let warp = 38.0;
    let wx = x + warp * (fbm(x / 110.0, z / 110.0, seed ^ 0x51) * 2.0 - 1.0);
    let wz = z + warp * (fbm(x / 110.0, z / 110.0, seed ^ 0xa7) * 2.0 - 1.0);

    // Nearest and second-nearest continent, by distance relative to size.
    let (mut d1, mut d2) = (f32::MAX, f32::MAX);
    let mut nearest = 0;
    for (i, c) in continents.iter().enumerate() {
        let (dx, dz) = (wx - c.x, wz - c.z);
        let d = (dx * dx + dz * dz).sqrt() / c.radius;
        if d < d1 {
            d2 = d1;
            d1 = d;
            nearest = i;
        } else if d < d2 {
            d2 = d;
        }
    }

    let radius = continents[nearest].radius;
    // Ragged coastlines: fractal noise pushes the shore in and out.
    let wobble = fbm(x / 46.0, z / 46.0, seed) * 2.0 - 1.0;
    let land = 1.0 - d1 + 0.42 * wobble;
    // Keep a sea lane where two continents would otherwise meet. Its width
    // wanders between narrow straits and open sounds.
    let gap = (d2 - d1) * radius;
    let lane = CHANNEL + 22.0 * fbm(x / 60.0, z / 60.0, seed ^ 0x3c);
    // And open ocean along the map edge.
    let edge = (h - x.abs()).min(h - z.abs());
    let edge_wobble = 6.0 * (fbm(x / 20.0, z / 20.0, seed ^ 0x9e37) - 0.5);

    if land > 0.0 && gap > lane && edge > EDGE_OCEAN + edge_wobble {
        Terrain::Land
    } else {
        Terrain::Water
    }
}

/// Four octaves of value noise, in [0, 1].
fn fbm(x: f32, z: f32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut freq = 1.0;
    let mut norm = 0.0;
    for octave in 0..4u32 {
        sum += amp * value_noise(x * freq, z * freq, seed.wrapping_add(octave * 0x9e37));
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm
}

fn value_noise(x: f32, z: f32, seed: u32) -> f32 {
    let (x0, z0) = (x.floor(), z.floor());
    let (tx, tz) = (smooth(x - x0), smooth(z - z0));
    let (ix, iz) = (x0 as i32, z0 as i32);
    let a = lattice(ix, iz, seed);
    let b = lattice(ix + 1, iz, seed);
    let c = lattice(ix, iz + 1, seed);
    let d = lattice(ix + 1, iz + 1, seed);
    let top = a + (b - a) * tx;
    let bottom = c + (d - c) * tx;
    top + (bottom - top) * tz
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn lattice(x: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (z as u32).wrapping_mul(0xd816_3841)
        ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0xffff) as f32 / 65535.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF: i32 = 256;
    const SEEDS: [u64; 4] = [1, 99, 2024, 12345];

    fn land_fraction(map: &GameMap) -> f32 {
        let land = map.tiles.iter().filter(|t| **t == Terrain::Land).count();
        land as f32 / map.tiles.len() as f32
    }

    /// Sizes of the land masses bigger than `min` tiles, largest first.
    fn land_masses(map: &GameMap, min: usize) -> Vec<usize> {
        let mut sizes: Vec<usize> = map
            .land_regions()
            .sizes()
            .into_iter()
            .filter(|&size| size >= min)
            .collect();
        sizes.sort_unstable_by(|a, b| b.cmp(a));
        sizes
    }

    /// A small map from rows of `#` (land) and `.` (water), top row first
    /// (highest z), each `2 * half + 1` long.
    fn sketch(rows: &[&str]) -> GameMap {
        let side = rows.len();
        let half = (side as i32 - 1) / 2;
        let mut tiles = vec![Terrain::Water; side * side];
        for (r, row) in rows.iter().enumerate() {
            let z = half - r as i32;
            for (c, ch) in row.chars().enumerate() {
                if ch == '#' {
                    tiles[(z + half) as usize * side + c] = Terrain::Land;
                }
            }
        }
        GameMap {
            kind: MapKind::Open,
            half,
            side,
            tiles,
            starts: Vec::new(),
            digest: 0,
        }
    }

    #[test]
    fn land_regions_join_tiles_along_their_sides_only() {
        let map = sketch(&[
            "##...", //
            "##...", //
            "..#..", //
            "...##", //
            "...##",
        ]);
        let regions = map.land_regions();
        // Top left (x -2..-1, z 1..2), the middle tile, and the bottom right
        // touch only at corners: three regions.
        let top_left = regions.at(-2.0, 2.0).unwrap();
        let middle = regions.at(0.0, 0.0).unwrap();
        let bottom_right = regions.at(2.0, -2.0).unwrap();
        assert_eq!(regions.at(-1.0, 1.0), Some(top_left));
        assert_eq!(regions.at(1.4, -1.4), Some(bottom_right));
        assert_ne!(top_left, middle);
        assert_ne!(middle, bottom_right);
        assert_ne!(top_left, bottom_right);
        assert_eq!(regions.sizes().iter().sum::<usize>(), 9);
        // Water and off the map are no region.
        assert_eq!(regions.at(2.0, 2.0), None);
        assert_eq!(regions.at(9.0, 0.0), None);
        assert_eq!(regions.at(f32::NAN, 0.0), None);
    }

    #[test]
    fn each_island_start_is_its_own_region() {
        let open = GameMap::generate_for_players(MapKind::Open, 1, 64, 2);
        assert_eq!(open.land_regions().sizes().len(), 1);
        let islands = GameMap::generate_for_players(MapKind::Islands, 1, HALF, 3);
        let regions = islands.land_regions();
        let starts: Vec<u32> = islands
            .starts()
            .iter()
            .map(|&(x, z)| regions.at(x, z).expect("starts are on land"))
            .collect();
        assert_eq!(starts.len(), 3);
        assert!(starts[0] != starts[1] && starts[1] != starts[2] && starts[0] != starts[2]);
    }

    fn water_between(map: &GameMap, (ax, az): (f32, f32), (bx, bz): (f32, f32)) -> bool {
        (0..=400).any(|i| {
            let t = i as f32 / 400.0;
            !map.is_land(ax + (bx - ax) * t, az + (bz - az) * t)
        })
    }

    #[test]
    fn same_seed_same_map() {
        for kind in MapKind::CHOICES {
            let a = GameMap::generate(kind, 7, HALF);
            let b = GameMap::generate(kind, 7, HALF);
            assert_eq!(a.digest(), b.digest());
            let c = GameMap::generate(kind, 8, HALF);
            assert_ne!(a.digest(), c.digest(), "{kind:?}");
        }
    }

    #[test]
    fn every_map_has_land_and_sea() {
        for kind in MapKind::CHOICES {
            for players in [2, MAX_STARTS] {
                for seed in SEEDS {
                    let map = GameMap::generate_for_players(kind, seed, HALF, players);
                    let land = land_fraction(&map);
                    assert!(
                        (0.25..0.8).contains(&land),
                        "{kind:?}, {players} players, seed {seed}: land {land}"
                    );
                }
            }
        }
    }

    #[test]
    fn islands_maps_have_an_island_per_empire() {
        for players in 2..=MAX_STARTS {
            for seed in SEEDS {
                let map = GameMap::generate_for_players(MapKind::Islands, seed, HALF, players);
                // Big islands, not the odd rock off a coast.
                let islands = land_masses(&map, 2_000);
                assert_eq!(
                    islands.len(),
                    players,
                    "seed {seed}, {players} players: {islands:?}"
                );
                // Everyone starts on their own.
                let starts = map.starts();
                for (i, a) in starts.iter().enumerate() {
                    for b in &starts[..i] {
                        assert!(
                            water_between(&map, *a, *b),
                            "seed {seed}, {players} players: {a:?} and {b:?} share land"
                        );
                    }
                }
            }
        }
        // Alone, there are still two: someone to face later.
        let solo = GameMap::generate_for_players(MapKind::Islands, 1, HALF, 1);
        assert_eq!(land_masses(&solo, 2_000).len(), 2);
    }

    #[test]
    fn split_maps_are_two_lands_with_players_on_alternate_sides() {
        for (kind, axis) in [(MapKind::EastWest, 0), (MapKind::NorthSouth, 1)] {
            for players in 2..=MAX_STARTS {
                for seed in SEEDS {
                    let map = GameMap::generate_for_players(kind, seed, HALF, players);
                    let lands = land_masses(&map, 2_000);
                    assert_eq!(lands.len(), 2, "{kind:?}, seed {seed}: {lands:?}");
                    // Two great lands of much the same size.
                    assert!(lands[1] * 10 >= lands[0] * 7, "{kind:?}: {lands:?}");
                    let starts = map.starts();
                    for (i, start) in starts.iter().enumerate() {
                        // Screen east is grid x - z; screen north, x + z.
                        let across = if axis == 0 {
                            start.0 - start.1
                        } else {
                            start.0 + start.1
                        };
                        assert_eq!(across < 0.0, i % 2 == 0, "{kind:?}: start {i} {start:?}");
                        for (j, other) in starts[..i].iter().enumerate() {
                            // Rivals across the channel have water between.
                            if j % 2 != i % 2 {
                                assert!(water_between(&map, *start, *other));
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn two_player_maps_are_the_default_and_counts_clamp() {
        for kind in [
            MapKind::Islands,
            MapKind::EastWest,
            MapKind::NorthSouth,
            MapKind::Open,
        ] {
            let plain = GameMap::generate(kind, 12345, HALF);
            let two = GameMap::generate_for_players(kind, 12345, HALF, 2);
            assert_eq!(plain.digest(), two.digest());
            assert_eq!(
                GameMap::generate_for_players(kind, 12345, HALF, 0).digest(),
                plain.digest()
            );
            assert_eq!(
                GameMap::generate_for_players(kind, 12345, HALF, 99)
                    .starts()
                    .len(),
                MAX_STARTS
            );
        }
    }

    #[test]
    fn every_player_gets_a_start_with_room_around_it() {
        for kind in MapKind::CHOICES {
            for seed in [1, 7, 99, 2024, 12345, 987_654_321] {
                for players in 2..=MAX_STARTS {
                    let map = GameMap::generate_for_players(kind, seed, HALF, players);
                    let starts = map.starts();
                    assert_eq!(starts.len(), players, "{kind:?}, seed {seed}");
                    for (i, (x, z)) in starts.iter().enumerate() {
                        for (dx, dz) in [(0.0, 0.0), (11.0, 6.0), (-10.0, 6.0), (-10.0, -6.0)] {
                            assert!(
                                map.is_land(x + dx, z + dz),
                                "{kind:?}, seed {seed}, {players} players: start {i} + ({dx}, {dz})"
                            );
                        }
                        for (ox, oz) in &starts[..i] {
                            let (dx, dz) = (x - ox, z - oz);
                            let apart = (dx * dx + dz * dz).sqrt();
                            assert!(
                                apart >= START_SPACING,
                                "{kind:?}, seed {seed}, {players} players: start {i} is {apart} from another"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn starts_have_room_from_the_coast_and_the_map_edge() {
        for kind in MapKind::CHOICES {
            for seed in [1, 7, 99, 2024, 12345, 987_654_321] {
                for players in 2..=MAX_STARTS {
                    let map = GameMap::generate_for_players(kind, seed, HALF, players);
                    for (i, &(x, z)) in map.starts().iter().enumerate() {
                        // Past the cleared ground, so this is the land as
                        // generated: no coast, lake or edge that near.
                        let reach = START_ROOM;
                        for (dx, dz) in COMPASS {
                            assert!(
                                map.is_land(x + dx * reach, z + dz * reach),
                                "{kind:?}, seed {seed}, {players} players: start {i} at ({x}, {z})"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn every_start_has_a_shore_within_reach_of_its_borders() {
        for kind in MapKind::CHOICES {
            for seed in [1, 7, 99, 2024, 12345, 987_654_321] {
                for players in 2..=MAX_STARTS {
                    let map = GameMap::generate_for_players(kind, seed, HALF, players);
                    for (i, &(x, z)) in map.starts().iter().enumerate() {
                        let land = |x: f32, z: f32| map.is_land(x, z);
                        assert!(
                            coastal(&land, x, z),
                            "{kind:?}, seed {seed}, {players} players: start {i} at ({x}, {z})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn domains_go_where_they_may() {
        let map = GameMap::generate(MapKind::Islands, 3, HALF);
        let (sx, sz) = map.starts()[0];
        let sea = map.nearest_for(Domain::Sea, sx, sz, 40).unwrap();
        assert!(!map.is_land(sea.0, sea.1));
        assert!(Domain::Sea.allows(&map, sea.0, sea.1));
        assert!(!Domain::Land.allows(&map, sea.0, sea.1));
        assert!(Domain::Amphibious.allows(&map, sea.0, sea.1));
        assert!(Domain::Amphibious.allows(&map, sx, sz));
        assert!(!Domain::Sea.allows(&map, sx, sz));
        // Off the map is nowhere.
        let off = HALF as f32 + 3.0;
        assert!(!Domain::Sea.allows(&map, off, 0.0));
        assert!(!Domain::Amphibious.allows(&map, off, 0.0));
    }

    #[test]
    fn starts_move_from_seed_to_seed() {
        for kind in MapKind::CHOICES {
            let firsts: std::collections::BTreeSet<(i32, i32)> = (0..8)
                .map(|seed| {
                    let map = GameMap::generate_for_players(kind, seed, HALF, 4);
                    let (x, z) = map.starts()[0];
                    (x as i32, z as i32)
                })
                .collect();
            assert!(firsts.len() >= 6, "{kind:?}: {firsts:?}");
        }
    }

    #[test]
    fn open_map_starts_are_spread_out() {
        let map = GameMap::generate_for_players(MapKind::Open, 1, HALF, MAX_STARTS);
        let starts = map.starts();
        assert_eq!(starts.len(), MAX_STARTS);
        for (i, a) in starts.iter().enumerate() {
            assert!(map.is_land(a.0, a.1));
            for b in &starts[..i] {
                let (dx, dz) = (a.0 - b.0, a.1 - b.1);
                assert!((dx * dx + dz * dz).sqrt() >= START_SPACING);
            }
        }
    }

    #[test]
    fn map_edge_is_ocean() {
        for kind in MapKind::CHOICES {
            for players in [2, MAX_STARTS] {
                let map = GameMap::generate_for_players(kind, 12345, HALF, players);
                for i in -HALF..=HALF {
                    for (x, z) in [(i, HALF), (i, -HALF), (HALF, i), (-HALF, i)] {
                        assert_eq!(map.terrain(x, z), Terrain::Water, "{kind:?} ({x}, {z})");
                    }
                }
            }
        }
        let map = GameMap::generate(MapKind::Islands, 12345, HALF);
        assert_eq!(map.terrain(HALF + 1, 0), Terrain::Water);
    }

    #[test]
    fn map_names_parse() {
        assert_eq!(MapKind::parse("islands"), Some(MapKind::Islands));
        assert_eq!(MapKind::parse("east-west"), Some(MapKind::EastWest));
        assert_eq!(MapKind::parse("NorthSouth"), Some(MapKind::NorthSouth));
        assert_eq!(MapKind::parse("Open Land"), Some(MapKind::Open));
        assert_eq!(MapKind::parse("swamp"), None);
    }

    #[test]
    fn old_setups_naming_continents_load_as_islands() {
        let kind: MapKind = ron::from_str("Continents").unwrap();
        assert_eq!(kind, MapKind::Islands);
    }

    #[test]
    fn nearest_land_steps_ashore() {
        let map = GameMap::generate(MapKind::Islands, 12345, HALF);
        let (sx, sz) = map.starts()[0];
        assert_eq!(map.nearest_land(sx + 0.3, sz, 4), Some((sx + 0.3, sz)));
        let mut x = sx as i32;
        while map.terrain(x + 1, sz as i32) == Terrain::Land {
            x += 1;
        }
        // Two tiles out to sea, the nearest land is the shore tile.
        let shore = map.nearest_land(x as f32 + 2.0, sz, 4).unwrap();
        assert!(map.is_land(shore.0, shore.1));
        assert!(
            (shore.0 - x as f32).abs() <= 1.0,
            "{shore:?} vs shore x {x}"
        );
        // Far out at sea there may be nothing within reach.
        assert_eq!(map.nearest_land(0.0, HALF as f32, 3), None);
    }

    #[test]
    fn open_map_is_all_land() {
        let map = GameMap::generate(MapKind::Open, 1, 16);
        assert_eq!(land_fraction(&map), 1.0);
        assert!(map.is_land(0.0, 0.0));
        assert!(!map.is_land(17.0, 0.0));
        assert!(!map.is_land(f32::NAN, 0.0));
    }
}
