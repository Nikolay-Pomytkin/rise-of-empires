//! Generated terrain: which tiles are land and which are water.
//!
//! The map is generated from the match seed, so the sim and anything that
//! replays it get the same tiles. Generation uses only integer hashing and
//! basic float arithmetic (`+ - * /`, `sqrt`, `floor`), which give the same
//! results on every platform, native or WebAssembly.

use serde::{Deserialize, Serialize};

use crate::hash::StateHasher;

/// What a tile is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Terrain {
    Water = 0,
    Land = 1,
}

/// Map layouts the generator knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MapKind {
    /// A few very large islands separated by water channels, with ocean
    /// around the edge of the map.
    #[default]
    Continents,
    /// Land everywhere. Useful for tests and sandbox play.
    Open,
}

/// Width of the guaranteed water channel between two continents, in tiles.
const CHANNEL: f32 = 14.0;
/// Ocean kept clear along the map edge, in tiles.
const EDGE_OCEAN: f32 = 14.0;
/// Every start position has dry land at least this far around it, in tiles.
const START_CLEARANCE: f32 = 20.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameMap {
    kind: MapKind,
    /// Tiles run from `-half` to `half` on both axes.
    half: i32,
    side: usize,
    /// Row-major by z, then x.
    tiles: Vec<Terrain>,
    /// Player start positions (grid x, z), on land, one per continent.
    starts: Vec<(f32, f32)>,
    digest: u64,
}

impl GameMap {
    pub fn generate(kind: MapKind, seed: u64, half: i32) -> Self {
        let half = half.max(1);
        let side = (half * 2 + 1) as usize;
        let (tiles, starts) = match kind {
            MapKind::Open => (vec![Terrain::Land; side * side], open_starts(half)),
            MapKind::Continents => continents(seed, half),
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

    /// The centre of the land tile nearest (x, z), searching outward one
    /// ring of tiles at a time up to `max_rings`. Returns (x, z) unchanged if
    /// it is already on land. Ties go to the first tile found, so the answer
    /// is the same everywhere.
    pub fn nearest_land(&self, x: f32, z: f32, max_rings: i32) -> Option<(f32, f32)> {
        if self.is_land(x, z) {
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
                    if self.terrain(cx + dx, cz + dz) != Terrain::Land {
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
}

fn open_starts(half: i32) -> Vec<(f32, f32)> {
    let far = (half as f32 * 0.5).floor();
    vec![(0.0, 0.0), (far, far)]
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

fn continents(seed: u64, half: i32) -> (Vec<Terrain>, Vec<(f32, f32)>) {
    let mut rng = Rng(seed ^ 0x6d61_7067_656e);
    let h = half as f32;
    let count = 5 + (rng.next() % 2) as usize;

    // Scatter centres with a minimum spacing so continents stay large and
    // distinct. Relax the spacing if the dart throwing keeps missing.
    let mut placed: Vec<Continent> = Vec::with_capacity(count);
    let mut spacing = h * 0.62;
    let mut attempts = 0;
    while placed.len() < count {
        let x = rng.range(-h * 0.6, h * 0.6);
        let z = rng.range(-h * 0.6, h * 0.6);
        let radius = rng.range(h * 0.3, h * 0.42);
        let clear = placed.iter().all(|c| {
            let (dx, dz) = (c.x - x, c.z - z);
            (dx * dx + dz * dz).sqrt() >= spacing
        });
        if clear {
            placed.push(Continent {
                x: x.floor(),
                z: z.floor(),
                radius,
            });
        }
        attempts += 1;
        if attempts % 200 == 0 {
            spacing *= 0.9;
        }
    }

    // Starts: the two continents farthest apart, so players begin on
    // different land masses with sea between them.
    let (mut a, mut b, mut best) = (0, 1, -1.0);
    for i in 0..placed.len() {
        for j in i + 1..placed.len() {
            let (dx, dz) = (placed[i].x - placed[j].x, placed[i].z - placed[j].z);
            let d = dx * dx + dz * dz;
            if d > best {
                (a, b, best) = (i, j, d);
            }
        }
    }
    let starts = vec![(placed[a].x, placed[a].z), (placed[b].x, placed[b].z)];

    let noise_seed = rng.next() as u32;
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

    fn land_fraction(map: &GameMap) -> f32 {
        let land = map.tiles.iter().filter(|t| **t == Terrain::Land).count();
        land as f32 / map.tiles.len() as f32
    }

    #[test]
    fn same_seed_same_map() {
        let a = GameMap::generate(MapKind::Continents, 7, HALF);
        let b = GameMap::generate(MapKind::Continents, 7, HALF);
        assert_eq!(a.digest(), b.digest());
        let c = GameMap::generate(MapKind::Continents, 8, HALF);
        assert_ne!(a.digest(), c.digest());
    }

    #[test]
    fn continents_have_land_and_sea() {
        for seed in [1, 12345, 99, 2024] {
            let map = GameMap::generate(MapKind::Continents, seed, HALF);
            let land = land_fraction(&map);
            assert!((0.25..0.7).contains(&land), "seed {seed}: land {land}");
        }
    }

    #[test]
    fn starts_are_on_dry_land_on_different_continents() {
        for seed in [1, 12345, 99, 2024] {
            let map = GameMap::generate(MapKind::Continents, seed, HALF);
            let [(ax, az), (bx, bz)] = map.starts()[..] else {
                panic!("two starts expected");
            };
            for (x, z) in [(ax, az), (bx, bz)] {
                for (dx, dz) in [(0.0, 0.0), (12.0, 8.0), (-12.0, -8.0), (8.0, 12.0)] {
                    assert!(
                        map.is_land(x + dx, z + dz),
                        "seed {seed}: ({x}, {z}) + ({dx}, {dz})"
                    );
                }
            }
            // A straight walk from one start to the other crosses water.
            let crosses_water = (0..=200).any(|i| {
                let t = i as f32 / 200.0;
                !map.is_land(ax + (bx - ax) * t, az + (bz - az) * t)
            });
            assert!(crosses_water, "seed {seed}: starts share a continent");
        }
    }

    #[test]
    fn map_edge_is_ocean() {
        let map = GameMap::generate(MapKind::Continents, 12345, HALF);
        for i in -HALF..=HALF {
            for (x, z) in [(i, HALF), (i, -HALF), (HALF, i), (-HALF, i)] {
                assert_eq!(map.terrain(x, z), Terrain::Water, "({x}, {z})");
            }
        }
        assert_eq!(map.terrain(HALF + 1, 0), Terrain::Water);
    }

    #[test]
    fn nearest_land_steps_ashore() {
        let map = GameMap::generate(MapKind::Continents, 12345, HALF);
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
