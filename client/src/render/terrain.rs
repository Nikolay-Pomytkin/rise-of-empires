//! Terrain meshes built from the sim's map.
//!
//! A map is hundreds of thousands of tiles, too many for one sprite each. The
//! map is split into square chunks, and each chunk gets one mesh per terrain
//! layer (grass, sand, water) and biome. Each mesh is a grid of tile quads
//! with shared corners and a seamless texture mapped in grid space, so
//! nothing seams between tiles. Bevy culls off-screen chunks.
//!
//! Coasts are smooth curves, not the tiles' staircase: [`CoastField`] blurs
//! the land/water layout over a few tiles, and the land layers are cut
//! against it per pixel (`render::LandMaterial`): sand from just inside the
//! coast, grass a tile or two further in. The water shader lights a
//! depth-tinted mesh with moving waves over a fixed seabed.
//!
//! Biomes (temperate, winter, desert; [`shared::Biome`]) blend into each
//! other over a few tiles. [`BiomeField`] blurs which biome each tile is in
//! into a smooth weight per biome, and each layer of a chunk gets a mesh for
//! every biome present there, drawn one over another with vertex alpha from
//! those weights ([`biome_opacity`]). A biome whose texture the art manifest
//! doesn't have yet borrows a temperate texture close in colour, tinted
//! ([`stand_in`]). Both snow and dunes can use sand.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::sprite_render::AlphaMode2d;
use shared::{Biome, GameMap, MapNode, ResourceType, Terrain};

use super::{layers, ArtAssets, TerrainLayer};
use crate::iso::grid_to_screen;

/// Chunk side, in tiles.
const CHUNK: i32 = 32;
/// Water this many tiles or more from land is drawn at full depth.
pub(super) const DEPTH_TILES: f32 = 7.0;
/// Each blur pass of the biome weights reaches this many tiles to either
/// side. Biomes blend over about `2 * BLEND_PASSES * BLEND_RADIUS + 1` tiles.
const BLEND_RADIUS: i64 = 2;
const BLEND_PASSES: usize = 2;
/// The coast blur's weights (binomial, close to a Gaussian about 1.4 tiles
/// wide), applied along each axis.
const COAST_BLUR: [f32; 9] = [
    1.0 / 256.0,
    8.0 / 256.0,
    28.0 / 256.0,
    56.0 / 256.0,
    70.0 / 256.0,
    56.0 / 256.0,
    28.0 / 256.0,
    8.0 / 256.0,
    1.0 / 256.0,
];
/// Where each land layer shows, in coast-field values (how much of the land
/// round a spot is land): starting to, and fully. 0.5 is the coast itself on
/// a straight shore; 0.6 is a third of a tile in, 0.66 half a tile, 0.73
/// most of one.
const SAND_SHOWS: (f32, f32) = (0.44, 0.56);
const GRASS_SHOWS: (f32, f32) = (0.63, 0.69);
/// How far the grass's edge wanders either way (coast-field units), over
/// patches about this many tiles across, plus a finer raggedness: a strip of
/// sand about a third to most of a tile wide that swells and narrows.
const GRASS_WANDER: f32 = 0.06;
const GRASS_WANDER_TILES: f32 = 5.0;
const GRASS_RAGGED: f32 = 0.012;

/// The most `land.wesl` moves the edge of a land layer inland: grass by its
/// two wanders and along a riverbank, sand by its own noise and the wash of
/// the waves.
const GRASS_RETREATS: f32 = GRASS_WANDER + GRASS_RAGGED + 0.45 * 0.085 + 0.5 * 0.13;
const SAND_RETREATS: f32 = 0.5 * 0.037 + 0.5 * 0.032 + 0.023;

/// Draw-order step from one biome's copy of a layer to the next.
const BIOME_Z: f32 = 0.002;

// The highest water plane is the desert at -0.016. Leave room above it
// for dock reflections, then boat wakes, before the first beach at -0.010.
pub(super) const REFLECTION_Z: f32 = layers::GROUND - 0.014;
pub(super) const WAKE_Z: f32 = layers::GROUND - 0.012;

/// Water colours before lighting, from the shallows to the open sea.
fn water_depths(biome: Biome) -> (Color, Color) {
    match biome {
        Biome::Temperate => (
            Color::srgb(0.25, 0.69, 0.67),
            Color::srgb(0.066, 0.245, 0.383),
        ),
        // Colder and darker.
        Biome::Winter => (
            Color::srgb(0.38, 0.61, 0.69),
            Color::srgb(0.066, 0.164, 0.289),
        ),
        // Turquoise, but soft enough to sit beside pale sand.
        Biome::Desert => (
            Color::srgb(0.135, 0.76, 0.726),
            Color::srgb(0.026, 0.284, 0.438),
        ),
    }
}

/// How `layer` looks in `biome` while the art has no texture of its own for
/// it: the temperate layer whose texture stands in, and a linear colour to
/// multiply it by. Frost, dunes and cold shores use sand. Every biome
/// shares one wave texture and has its own palette ([`water_depths`]).
pub fn stand_in(layer: TerrainLayer, biome: Biome) -> (TerrainLayer, [f32; 3]) {
    match (layer, biome) {
        // Pale gravel. The wave texture contains slopes, not colour.
        (TerrainLayer::Grass, Biome::Winter) => (TerrainLayer::Sand, [1.02, 1.26, 1.68]),
        // A cold, grey shore.
        (TerrainLayer::Sand, Biome::Winter) => (TerrainLayer::Sand, [0.9, 1.15, 2.2]),
        // Warm dunes.
        (TerrainLayer::Grass, Biome::Desert) => (TerrainLayer::Sand, [1.1, 0.95, 0.72]),
        // A pale shore.
        (TerrainLayer::Sand, Biome::Desert) => (TerrainLayer::Sand, [1.3, 1.4, 1.8]),
        _ => (layer, [1.0; 3]),
    }
}

/// Plain colours for each layer and biome, if the art manifest failed to
/// load. Water is tinted by depth.
fn plain_color(layer: TerrainLayer, biome: Biome) -> Color {
    match (layer, biome) {
        (TerrainLayer::Water, _) => Color::WHITE,
        (TerrainLayer::Grass, Biome::Temperate) => Color::srgb(0.24, 0.45, 0.19),
        (TerrainLayer::Grass, Biome::Winter) => Color::srgb(0.86, 0.9, 0.94),
        (TerrainLayer::Grass, Biome::Desert) => Color::srgb(0.8, 0.64, 0.4),
        (TerrainLayer::Sand, Biome::Temperate) => Color::srgb(0.78, 0.68, 0.47),
        (TerrainLayer::Sand, Biome::Winter) => Color::srgb(0.7, 0.7, 0.68),
        (TerrainLayer::Sand, Biome::Desert) => Color::srgb(0.88, 0.78, 0.58),
    }
}

/// Marker for terrain chunk meshes, so a match teardown can remove them.
#[derive(Component)]
pub struct TerrainChunk;

/// Tile classification for drawing (the sim only knows land and water).
pub fn layer_of(map: &GameMap, x: i32, z: i32) -> TerrainLayer {
    if map.terrain(x, z) == Terrain::Water {
        return TerrainLayer::Water;
    }
    for dz in -1..=1 {
        for dx in -1..=1 {
            if map.terrain(x + dx, z + dz) == Terrain::Water {
                return TerrainLayer::Sand;
            }
        }
    }
    TerrainLayer::Grass
}

/// Flow direction (RG), current strength (B) and riverbank influence (A).
/// The coast sampler interpolates across bends. A single texel lets other
/// maps bypass the shader lookup.
fn current_image(map: &GameMap) -> Image {
    let half = if map.kind() == shared::MapKind::Riverlands {
        map.half()
    } else {
        0
    };
    let side = (2 * half + 1) as u32;
    let mut data = vec![0u8; (side * side * 4) as usize];
    let index = |x: i32, z: i32| ((z + half) as usize * side as usize + (x + half) as usize) * 4;
    for z in -half..=half {
        for x in -half..=half {
            let tile = map.river(x, z);
            let [u, v] = tile.flow.map(|d| (i16::from(d) + 128) as u8);
            let i = index(x, z);
            data[i] = u;
            data[i + 1] = v;
            if tile.flow == [0, 0] {
                continue;
            }
            // Let the current dissipate toward this watershed's mouth.
            let downstream = map.river_progress(x, z);
            let strength = ((1. - shows(downstream, (0.69, 0.82))) * 255.).round() as u8;
            if strength == 0 {
                continue;
            }
            data[i + 2] = strength;
            // Reach past the smoothed waterline onto dry ground. Never
            // propagate the flow itself or accumulate at the confluence.
            for bank_z in (z - 4).max(-half)..=(z + 4).min(half) {
                for bank_x in (x - 4).max(-half)..=(x + 4).min(half) {
                    let d2 = (bank_x - x).pow(2) + (bank_z - z).pow(2);
                    let bank = 1. - shows(d2 as f32, (4., 20.));
                    let a = &mut data[index(bank_x, bank_z) + 3];
                    *a = (*a).max((bank * f32::from(strength)).round() as u8);
                }
            }
        }
    }
    Image::new(
        Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// How much of the land round each tile is land: 1 for land, 0 for water,
/// blurred over a few tiles ([`COAST_BLUR`]). Off the map is water. Read
/// with linear filtering between tile centres and cut at a threshold, it
/// draws the coast as smooth curves.
#[derive(Resource)]
pub struct CoastField {
    half: i32,
    side: usize,
    land: Vec<f32>,
}

impl CoastField {
    pub fn new(map: &GameMap) -> Self {
        let half = map.half();
        let side = (half * 2 + 1) as usize;
        let mut land: Vec<f32> = (0..side * side)
            .map(|i| {
                let (x, z) = ((i % side) as i32 - half, (i / side) as i32 - half);
                if map.terrain(x, z) == Terrain::Land {
                    1.0
                } else {
                    0.0
                }
            })
            .collect();
        blur(&mut land, side, 1, side); // along x
        blur(&mut land, side, side, 1); // along z
        Self { half, side, land }
    }

    /// The field at tile (x, z); off the map, 0.
    pub fn tile(&self, x: i32, z: i32) -> f32 {
        let (col, row) = (x + self.half, z + self.half);
        let side = self.side as i32;
        if col < 0 || row < 0 || col >= side || row >= side {
            return 0.0;
        }
        self.land[row as usize * self.side + col as usize]
    }

    /// Sample the same smooth waterline as the bilinear terrain texture.
    pub(crate) fn coverage(&self, grid: Vec2) -> f32 {
        let IVec2 { x, y } = grid.floor().as_ivec2();
        let t = grid - grid.floor();
        let row = |z| self.tile(x, z) * (1.0 - t.x) + self.tile(x + 1, z) * t.x;
        row(y) * (1.0 - t.y) + row(y + 1) * t.y
    }

    /// Whether the whole of tile (x, z) reads more than `level` from the
    /// field's texture. Linear filtering reads the tiles round it too, each
    /// rounded to a byte.
    fn over(&self, x: i32, z: i32, level: f32) -> bool {
        let level = level + 1.0 / 255.0;
        self.tile(x, z) > level
            && (-1..=1).all(|dz| (-1..=1).all(|dx| self.tile(x + dx, z + dz) > level))
    }

    /// The field at corner (x, z), between tiles x-1..=x and z-1..=z: what
    /// linear filtering gives there.
    pub fn corner(&self, x: i32, z: i32) -> f32 {
        (self.tile(x - 1, z - 1) + self.tile(x, z - 1) + self.tile(x - 1, z) + self.tile(x, z))
            / 4.0
    }

    /// Reuse a single linearly filtered lookup per fragment for both
    /// passes. R = coast coverage, G = depth, B = exposure, A = fixed
    /// seabed variation. No neighbouring texture taps during play.
    fn image(&self, depths: &DepthField) -> Image {
        let mut data = Vec::with_capacity(self.land.len() * 4);
        for (i, &coverage) in self.land.iter().enumerate() {
            let x = (i % self.side) as i32 - self.half;
            let z = (i / self.side) as i32 - self.half;
            let depth = depths.tile(x, z);
            // The same stretch of water has larger breakers on a headland
            // than inside a cove. Sample open water around the shore once.
            let exposure = if coverage > 0.99 {
                0.
            } else if depth >= 1. {
                1.
            } else {
                self.exposure(x, z)
            };
            let banks = if coverage > 0.99 {
                0.5
            } else {
                0.64 * value_noise(x as f32 / 5.4, z as f32 / 5.4, 31)
                    + 0.36 * value_noise(x as f32 / 2.25, z as f32 / 2.25, 41)
            };
            data.extend(
                [coverage, depth, exposure, banks].map(|v| (v.clamp(0., 1.) * 255.).round() as u8),
            );
        }
        let mut image = Image::new(
            Extent3d {
                width: self.side as u32,
                height: self.side as u32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::RENDER_WORLD,
        );
        image.sampler = ImageSampler::linear();
        image
    }

    fn exposure(&self, x: i32, z: i32) -> f32 {
        let mut open = 0.;
        for (dx, dz) in [(6, 0), (5, 3), (3, 5), (0, 6), (-3, 5), (-5, 3)] {
            open += 2. - self.tile(x + dx, z + dz) - self.tile(x - dx, z - dz);
        }
        open / 12.
    }
}

/// Blur `side` lines of `side` values with [`COAST_BLUR`]: value `k` of line
/// `l` at `l * stride + k * step`. Beyond the edge counts as 0 (water).
fn blur(values: &mut [f32], side: usize, step: usize, stride: usize) {
    let spread = COAST_BLUR.len() / 2;
    let mut line = vec![0.0; side];
    for l in 0..side {
        let at = |k: usize| l * stride + k * step;
        for (k, out) in line.iter_mut().enumerate() {
            *out = COAST_BLUR
                .iter()
                .enumerate()
                .filter_map(|(j, w)| {
                    let k = (k + j).checked_sub(spread).filter(|&k| k < side)?;
                    Some(w * values[at(k)])
                })
                .sum();
        }
        for (k, &v) in line.iter().enumerate() {
            values[at(k)] = v;
        }
    }
}

/// How much a land layer shows at coast-field value `land`: smoothly from
/// `shows.0` to `shows.1`, as `land.wesl` does per pixel.
fn shows(land: f32, shows: (f32, f32)) -> f32 {
    let t = ((land - shows.0) / (shows.1 - shows.0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Whether nothing of `layer` shows on tile (x, z), because the layer over it
/// is solid there: its edge is further out than the shader can draw it in, and
/// one biome's copy covers the whole tile (`opacity`, of the tile's corners).
/// Most of the land is grass over sand like that.
fn buried(layer: TerrainLayer, coast: &CoastField, x: i32, z: i32, opacity: [[f32; 3]; 4]) -> bool {
    let solid_from = match layer {
        TerrainLayer::Water => SAND_SHOWS.1 + SAND_RETREATS,
        TerrainLayer::Sand => GRASS_SHOWS.1 + GRASS_RETREATS,
        TerrainLayer::Grass => return false,
    };
    coast.over(x, z, solid_from) && (0..3).any(|b| opacity.iter().all(|at| at[b] >= 1.0))
}

/// Distance from each tile to the nearest land, in tiles (octile),
/// capped at [`DEPTH_TILES`]. Land is 0. Row-major by z, then x.
pub struct DepthField {
    half: i32,
    side: usize,
    depth: Vec<f32>,
}

impl DepthField {
    pub fn new(map: &GameMap) -> Self {
        let half = map.half();
        let side = (half * 2 + 1) as usize;
        let mut depth: Vec<f32> = (0..side * side)
            .map(|i| {
                let (x, z) = ((i % side) as i32 - half, (i / side) as i32 - half);
                if map.terrain(x, z) == Terrain::Land {
                    0.
                } else {
                    DEPTH_TILES
                }
            })
            .collect();
        // Two chamfer sweeps instead of cloning the map for every ring.
        // Accounting for diagonal distance avoids square shelves around
        // small islands. Reversal lets both scans use the same neighbours.
        for _ in 0..2 {
            for i in 0..depth.len() {
                if depth[i] == 0. {
                    continue;
                }
                let mut d = depth[i];
                let col = i % side;
                if col > 0 {
                    d = d.min(depth[i - 1] + 1.);
                }
                if i >= side {
                    let above = i - side;
                    d = d.min(depth[above] + 1.);
                    if col > 0 {
                        d = d.min(depth[above - 1] + std::f32::consts::SQRT_2);
                    }
                    if col + 1 < side {
                        d = d.min(depth[above + 1] + std::f32::consts::SQRT_2);
                    }
                }
                depth[i] = d;
            }
            depth.reverse();
        }
        Self { half, side, depth }
    }

    fn at(&self, x: i32, z: i32) -> f32 {
        let col = (x + self.half).clamp(0, self.side as i32 - 1) as usize;
        let row = (z + self.half).clamp(0, self.side as i32 - 1) as usize;
        self.depth[row * self.side + col]
    }

    /// Depth of one tile, 0 (land) ..= 1 (open sea).
    pub fn tile(&self, x: i32, z: i32) -> f32 {
        self.at(x, z) / DEPTH_TILES
    }

    /// Bilinear depth at a fractional grid position, 0..=1.
    pub fn sample(&self, grid: Vec2) -> f32 {
        let (x0, z0) = (grid.x.floor(), grid.y.floor());
        let (tx, tz) = (grid.x - x0, grid.y - z0);
        let (x0, z0) = (x0 as i32, z0 as i32);
        let top = self.at(x0, z0) * (1.0 - tx) + self.at(x0 + 1, z0) * tx;
        let bottom = self.at(x0, z0 + 1) * (1.0 - tx) + self.at(x0 + 1, z0 + 1) * tx;
        (top * (1.0 - tz) + bottom * tz) / DEPTH_TILES
    }
}

/// How much of each biome there is around every tile: which biome each tile
/// is in, blurred over a few tiles so climates blend instead of meeting at a
/// line (or a staircase of tiles). Row-major by z, then x.
pub struct BiomeField {
    half: i32,
    side: usize,
    /// Per tile, a weight for each biome (by `Biome as usize`), summing
    /// to 1.
    weights: Vec<[f32; 3]>,
}

impl BiomeField {
    pub fn new(map: &GameMap) -> Self {
        let half = map.half();
        let side = (half * 2 + 1) as usize;
        let mut weights: Vec<[f32; 3]> = (0..side * side)
            .map(|i| {
                let (x, z) = ((i % side) as i32 - half, (i / side) as i32 - half);
                let mut weight = [0.0; 3];
                weight[map.biome(x, z) as usize] = 1.0;
                weight
            })
            .collect();
        // A map all in one climate has nothing to blend.
        if weights.iter().any(|w| *w != weights[0]) {
            for _ in 0..BLEND_PASSES {
                weights = box_blur(&weights, side, true);
                weights = box_blur(&weights, side, false);
            }
        }
        Self {
            half,
            side,
            weights,
        }
    }

    /// The biome weights of the tile at (x, z); past the edge, of the
    /// nearest edge tile.
    pub fn tile(&self, x: i32, z: i32) -> [f32; 3] {
        let col = (x + self.half).clamp(0, self.side as i32 - 1) as usize;
        let row = (z + self.half).clamp(0, self.side as i32 - 1) as usize;
        self.weights[row * self.side + col]
    }

    /// The biome weights at tile corner (x, z), which lies at grid
    /// (x - 0.5, z - 0.5): the mean of the four tiles around it.
    pub fn corner(&self, x: i32, z: i32) -> [f32; 3] {
        let tiles =
            [(x - 1, z - 1), (x, z - 1), (x - 1, z), (x, z)].map(|(tx, tz)| self.tile(tx, tz));
        std::array::from_fn(|b| tiles.iter().map(|w| w[b]).sum::<f32>() / 4.0)
    }
}

/// One box blur pass over per-tile biome weights, along x (`along_x`) or z,
/// [`BLEND_RADIUS`] tiles to either side. Past the map's edge the edge tile
/// repeats, so weights still sum to 1 there.
fn box_blur(weights: &[[f32; 3]], side: usize, along_x: bool) -> Vec<[f32; 3]> {
    let scale = 1.0 / (2 * BLEND_RADIUS + 1) as f32;
    let last = side as i64 - 1;
    let mut out = vec![[0.0; 3]; weights.len()];
    for line in 0..side {
        let at = |i: usize| {
            if along_x {
                line * side + i
            } else {
                i * side + line
            }
        };
        for i in 0..side {
            let mut sum = [0.0f32; 3];
            for k in -BLEND_RADIUS..=BLEND_RADIUS {
                let w = weights[at((i as i64 + k).clamp(0, last) as usize)];
                for (total, weight) in sum.iter_mut().zip(w) {
                    *total += weight;
                }
            }
            out[at(i)] = sum.map(|total| total * scale);
        }
    }
    out
}

/// How opaque to draw each biome's copy of a layer, given the biomes'
/// weights at a vertex. The copies are drawn one over another in
/// [`Biome::ALL`] order; each covers its own share of the biomes drawn so
/// far, so together they show every biome by its weight.
pub fn biome_opacity(weights: [f32; 3]) -> [f32; 3] {
    let mut drawn = 0.0;
    weights.map(|weight| {
        drawn += weight;
        if weight > 0.0 {
            (weight / drawn).min(1.0)
        } else {
            0.0
        }
    })
}

fn water_color(biome: Biome, depth: f32) -> [f32; 3] {
    let t = depth.clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    let (shallow, deep) = water_depths(biome);
    let (a, b) = (shallow.to_linear(), deep.to_linear());
    [
        a.red + (b.red - a.red) * t,
        a.green + (b.green - a.green) * t,
        a.blue + (b.blue - a.blue) * t,
    ]
}

/// Draw order within the ground layer: land fades out over the water, and
/// each biome's copy of a layer goes over the one before it. This goes on
/// the entity's transform, because 2D transparent meshes are sorted by
/// entity depth, not by vertex depth.
fn layer_z(layer: TerrainLayer, biome: Biome) -> f32 {
    let base = match layer {
        TerrainLayer::Water => layers::GROUND - 0.02,
        TerrainLayer::Sand => layers::GROUND - 0.01,
        TerrainLayer::Grass => layers::GROUND,
    };
    base + BIOME_Z * biome as usize as f32
}

/// What one layer is drawn with in one biome.
struct Look {
    material: LookMaterial,
    /// Multiplies the vertex colour: a stand-in's tint, otherwise white.
    tint: [f32; 3],
    /// The meadow and snow shaders use red and blue for tree and rock proximity.
    cover: bool,
}

/// Temporary per-corner weights for the forest floor and the foot of a ridge.
/// Stamp each static node once, taking the strongest influence of each kind.
/// Adjacent chunks then agree at every shared vertex without another texture.
struct GroundCover {
    half: i32,
    side: usize,
    weights: Vec<Vec2>,
}

impl GroundCover {
    fn new(half: i32, nodes: &[MapNode]) -> Self {
        let side = (2 * half + 2) as usize;
        let mut weights = vec![Vec2::ZERO; side * side];
        for node in nodes {
            let (radius, channel) = match node.resource {
                ResourceType::Wood => (3.0, 0),
                ResourceType::Stone => (5.5, 1),
                _ => continue,
            };
            let [x, _, z] = node.position;
            // Corner (0, 0) in this buffer is half a tile beyond the first centre.
            let centre = Vec2::new(x, z) + Vec2::splat(half as f32 + 0.5);
            let lo = (centre - radius).ceil().max(Vec2::ZERO).as_uvec2();
            let hi = (centre + radius)
                .floor()
                .as_uvec2()
                .min(UVec2::splat(side as u32 - 1));
            for row in lo.y..=hi.y {
                for col in lo.x..=hi.x {
                    let d = centre.distance(Vec2::new(col as f32, row as f32)) / radius;
                    let weight = 1. - smooth(((d - 0.13) / 0.87).clamp(0., 1.));
                    let at = &mut weights[row as usize * side + col as usize][channel];
                    *at = at.max(weight);
                }
            }
        }
        Self {
            half,
            side,
            weights,
        }
    }

    fn corner(&self, x: i32, z: i32) -> Vec2 {
        self.weights[(z + self.half) as usize * self.side + (x + self.half) as usize]
    }
}

/// With art, land draws with the coast-cut land material and water with the
/// moving water material (`water.rs`); without, plain colours.
enum LookMaterial {
    Plain(Handle<ColorMaterial>),
    Land(Handle<super::LandMaterial>),
    Water(Handle<super::WaterMaterial>),
}

/// The meshes and materials a terrain needs added.
pub struct TerrainAssets<'a> {
    pub meshes: &'a mut Assets<Mesh>,
    pub materials: &'a mut Assets<ColorMaterial>,
    pub land_materials: &'a mut Assets<super::LandMaterial>,
    pub water_materials: &'a mut Assets<super::WaterMaterial>,
    pub images: &'a mut Assets<Image>,
}

/// Spawn every terrain chunk for `map`. Returns the number of chunk meshes.
///
/// Each layer of a chunk is a grid of quads with shared corner vertices, so
/// texture and colour run continuously across tiles. The coast field cuts
/// the land layers: sand covers land and gives way to the water, grass
/// covers land away from the water and gives way to the sand. Each layer
/// has a copy per biome present in the chunk, faded by that biome's weight.
/// A layer is left out where the one over it hides it ([`buried`]).
pub fn spawn_terrain_chunks(
    commands: &mut Commands,
    assets: TerrainAssets,
    art: Option<&ArtAssets>,
    map: &GameMap,
    nodes: &[MapNode],
    scenery: bool,
) -> usize {
    let TerrainAssets {
        meshes,
        materials,
        land_materials,
        water_materials,
        images,
    } = assets;
    let coast = CoastField::new(map);
    let depth = DepthField::new(map);
    let coast_image = images.add(coast.image(&depth));
    let currents = images.add(current_image(map));
    let cover = GroundCover::new(map.half(), nodes);
    let looks: Vec<[Look; 3]> = TerrainLayer::ALL
        .iter()
        .map(|&layer| {
            Biome::ALL.map(|biome| match art {
                Some(art) => {
                    let own = art.terrain.biome_image(layer, biome);
                    // A stand-in is always ordinary colour, even on a snow mesh.
                    let shading = if own.is_some() {
                        biome as u8 as f32
                    } else {
                        -1.
                    };
                    let use_cover = own.is_some()
                        && layer == TerrainLayer::Grass
                        && matches!(biome, Biome::Temperate | Biome::Winter);
                    let (texture, tint) = match own {
                        Some(own) => (own, [1.0; 3]),
                        None => {
                            let (source, tint) = stand_in(layer, biome);
                            (art.terrain.image(source), tint)
                        }
                    };
                    let on = if scenery { 1.0 } else { 0.0 };
                    let material = match layer {
                        TerrainLayer::Water => {
                            LookMaterial::Water(water_materials.add(super::WaterLayer {
                                ripples: texture,
                                currents: currents.clone(),
                                params: Vec4::new(
                                    art.terrain.tiles,
                                    map.half() as f32,
                                    on,
                                    biome as u8 as f32,
                                ),
                                coast: coast_image.clone(),
                            }))
                        }
                        TerrainLayer::Sand | TerrainLayer::Grass => {
                            let (from, to) = if layer == TerrainLayer::Sand {
                                SAND_SHOWS
                            } else {
                                GRASS_SHOWS
                            };
                            let wander = if layer == TerrainLayer::Grass {
                                Vec4::new(GRASS_WANDER, GRASS_WANDER_TILES, GRASS_RAGGED, 0.0)
                            } else {
                                Vec4::new(0.0, 1.0, 0.0, 0.0)
                            };
                            LookMaterial::Land(land_materials.add(super::LandLayer {
                                params: Vec4::new(art.terrain.tiles, map.half() as f32, from, to),
                                ground: texture,
                                coast: coast_image.clone(),
                                currents: currents.clone(),
                                wander,
                                look: Vec4::new(
                                    on,
                                    if layer == TerrainLayer::Sand {
                                        1.0
                                    } else {
                                        0.0
                                    },
                                    0.0,
                                    shading,
                                ),
                            }))
                        }
                    };
                    Look {
                        material,
                        tint,
                        cover: use_cover,
                    }
                }
                // Plain colours if the art manifest failed to load.
                None => Look {
                    material: LookMaterial::Plain(materials.add(ColorMaterial {
                        color: plain_color(layer, biome),
                        alpha_mode: AlphaMode2d::Blend,
                        ..default()
                    })),
                    tint: [1.0; 3],
                    cover: false,
                },
            })
        })
        .collect();

    let biomes = BiomeField::new(map);
    // Water runs under the whole coast so fading land never shows a gap.
    let wet = |x: i32, z: i32| layer_of(map, x, z) != TerrainLayer::Grass;
    // The most a quad's coast field reaches: at a corner, or at its tile's
    // centre.
    let quad_land = |x: i32, z: i32| {
        [(x, z), (x + 1, z), (x + 1, z + 1), (x, z + 1)]
            .into_iter()
            .map(|(cx, cz)| coast.corner(cx, cz))
            .fold(coast.tile(x, z), f32::max)
    };

    let h = map.half();
    let mut spawned = 0;
    let mut z0 = -h;
    while z0 <= h {
        let z1 = (z0 + CHUNK - 1).min(h);
        let mut x0 = -h;
        while x0 <= h {
            let x1 = (x0 + CHUNK - 1).min(h);
            // Corner (cx, cz) lies at grid (cx - 0.5, cz - 0.5). Every mesh of
            // the chunk shares the same corners.
            let cols = (x1 - x0 + 2) as usize;
            let corner_index = |cx: i32, cz: i32| (cz - z0) as usize * cols + (cx - x0) as usize;
            let corners: Vec<(i32, i32)> = (z0..=z1 + 1)
                .flat_map(|cz| (x0..=x1 + 1).map(move |cx| (cx, cz)))
                .collect();
            let grids: Vec<Vec2> = corners
                .iter()
                .map(|&(cx, cz)| Vec2::new(cx as f32 - 0.5, cz as f32 - 0.5))
                .collect();
            let positions: Vec<[f32; 3]> = grids
                .iter()
                .map(|grid| grid_to_screen(grid.x, grid.y).extend(0.0).to_array())
                .collect();
            let uvs: Vec<[f32; 2]> = grids
                .iter()
                .map(|&grid| art.map_or(grid, |art| art.terrain.uv(grid)).to_array())
                .collect();
            let opacity: Vec<[f32; 3]> = corners
                .iter()
                .map(|&(cx, cz)| biome_opacity(biomes.corner(cx, cz)))
                .collect();

            for layer in TerrainLayer::ALL {
                let showing = match layer {
                    TerrainLayer::Sand => Some(SAND_SHOWS),
                    TerrainLayer::Grass => Some(GRASS_SHOWS),
                    TerrainLayer::Water => None,
                };
                // As far toward the shore as the grass's edge can wander.
                let reach = match layer {
                    TerrainLayer::Grass => GRASS_WANDER + GRASS_RAGGED,
                    TerrainLayer::Sand => 0.06,
                    TerrainLayer::Water => 0.,
                };
                // Vertex alpha: with art, the land material cuts the coast
                // per pixel; without, the coast is cut at the corners.
                let coverage: Vec<f32> = corners
                    .iter()
                    .map(|&(cx, cz)| match showing {
                        Some(range) if art.is_none() => shows(coast.corner(cx, cz), range),
                        _ => 1.0,
                    })
                    .collect();
                // The quads this layer shows on, by their corners.
                let mut quads = Vec::new();
                for z in z0..=z1 {
                    for x in x0..=x1 {
                        let quad = [(x, z), (x + 1, z), (x + 1, z + 1), (x, z + 1)]
                            .map(|(cx, cz)| corner_index(cx, cz));
                        let needed = match showing {
                            Some((from, _)) => quad_land(x, z) > from - reach,
                            None => (-1..=1).any(|dz| (-1..=1).any(|dx| wet(x + dx, z + dz))),
                        };
                        // Plain colours are cut at the corners instead.
                        let hidden =
                            art.is_some() && buried(layer, &coast, x, z, quad.map(|i| opacity[i]));
                        if needed && !hidden && quad.iter().any(|&i| coverage[i] > 0.0) {
                            quads.push(quad);
                        }
                    }
                }
                if quads.is_empty() {
                    continue;
                }

                for biome in Biome::ALL {
                    let alpha = |i: usize| coverage[i] * opacity[i][biome as usize];
                    // Skip quads this biome leaves fully transparent.
                    let mut indices = Vec::new();
                    for quad in &quads {
                        if quad.iter().all(|&i| alpha(i) <= 0.0) {
                            continue;
                        }
                        let [a, b, c, d] = quad.map(|i| i as u32);
                        indices.extend_from_slice(&[a, b, c, a, c, d]);
                    }
                    if indices.is_empty() {
                        continue;
                    }
                    let look = &looks[layer as usize][biome as usize];
                    let colors: Vec<[f32; 4]> = grids
                        .iter()
                        .enumerate()
                        .map(|(i, &grid)| {
                            let [r, g, b] = match layer {
                                TerrainLayer::Water => water_color(biome, depth.sample(grid)),
                                TerrainLayer::Grass if look.cover => {
                                    let (cx, cz) = corners[i];
                                    let weights = cover.corner(cx, cz);
                                    [weights.x, ground_tint(grid)[1], weights.y]
                                }
                                _ => ground_tint(grid),
                            };
                            let [tr, tg, tb] = look.tint;
                            [r * tr, g * tg, b * tb, alpha(i)]
                        })
                        .collect();
                    let normals = vec![[0.0, 0.0, 1.0]; positions.len()];
                    let mesh = Mesh::new(
                        PrimitiveTopology::TriangleList,
                        RenderAssetUsages::RENDER_WORLD,
                    )
                    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions.clone())
                    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
                    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs.clone())
                    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
                    .with_inserted_indices(Indices::U32(indices));
                    let chunk = (
                        TerrainChunk,
                        Mesh2d(meshes.add(mesh)),
                        Transform::from_xyz(0.0, 0.0, layer_z(layer, biome)),
                    );
                    match &look.material {
                        LookMaterial::Plain(material) => {
                            commands.spawn((chunk, MeshMaterial2d(material.clone())));
                        }
                        LookMaterial::Land(material) => {
                            commands.spawn((chunk, MeshMaterial2d(material.clone())));
                        }
                        LookMaterial::Water(material) => {
                            commands.spawn((chunk, MeshMaterial2d(material.clone())));
                        }
                    }
                    spawned += 1;
                }
            }
            x0 += CHUNK;
        }
        z0 += CHUNK;
    }
    commands.insert_resource(coast);
    spawned
}

/// Large, soft variation in brightness and hue across the land, so the
/// texture's repeat every few tiles doesn't read as a grid when zoomed out.
pub(super) fn ground_tint(grid: Vec2) -> [f32; 3] {
    let broad = value_noise(grid.x / 29.0, grid.y / 29.0, 11);
    let mid = value_noise(grid.x / 11.0, grid.y / 11.0, 12);
    let dry = value_noise(grid.x / 37.0, grid.y / 37.0, 13);
    let light = 0.8 + 0.32 * (0.65 * broad + 0.35 * mid);
    // Drier, yellower stretches against lusher, bluer ones.
    let warm = 0.16 * (dry - 0.45);
    [
        light * (1.0 + warm),
        light * (1.0 + warm * 0.25),
        light * (1.0 - warm),
    ]
}

/// Smooth value noise in [0, 1].
pub fn value_noise(x: f32, z: f32, seed: u32) -> f32 {
    let (x0, z0) = (x.floor(), z.floor());
    let (tx, tz) = (smooth(x - x0), smooth(z - z0));
    let corner = |dx: f32, dz: f32| lattice(x0 as i32 + dx as i32, z0 as i32 + dz as i32, seed);
    let top = corner(0.0, 0.0) + (corner(1.0, 0.0) - corner(0.0, 0.0)) * tx;
    let bottom = corner(0.0, 1.0) + (corner(1.0, 1.0) - corner(0.0, 1.0)) * tx;
    top + (bottom - top) * tz
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

pub(super) fn lattice(x: i32, z: i32, seed: u32) -> f32 {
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
    use shared::MapKind;

    #[test]
    fn current_texture_follows_the_river_and_fades_out_at_sea() {
        let map = GameMap::generate(MapKind::Riverlands, 7, 256);
        let image = current_image(&map);
        let pixels = image.data.as_ref().unwrap();
        let mut flowing = 0;
        let mut banks = 0;
        for (i, pixel) in pixels.chunks_exact(4).enumerate() {
            let x = (i % 513) as i32 - 256;
            let z = (i / 513) as i32 - 256;
            if pixel[3] != 0 && map.terrain(x, z) == Terrain::Land {
                assert_eq!(&pixel[..3], &[128, 128, 0]);
                assert!((-4..=4).any(|dz| (-4..=4).any(|dx| {
                    dx * dx + dz * dz < 20 && map.river(x + dx, z + dz).flow != [0, 0]
                })));
                banks += 1;
            }
            if pixel[2] != 0 {
                assert!(pixel[3] >= pixel[2]);
                flowing += 1;
                assert_eq!(layer_of(&map, x, z), TerrainLayer::Water);
                assert_eq!(
                    map.river(x, z).flow,
                    [
                        (i16::from(pixel[0]) - 128) as i8,
                        (i16::from(pixel[1]) - 128) as i8
                    ]
                );
                assert!(map.river_progress(x, z) < 0.82);
            }
        }
        assert!(flowing > 1000);
        assert!(banks > 500);
        let still = current_image(&GameMap::generate(MapKind::Open, 7, 64));
        assert_eq!(still.data.unwrap(), [128, 128, 0, 0]);
    }

    #[test]
    fn ground_cover_is_local_and_independent_of_node_order() {
        let node = |resource, x, z| MapNode {
            id: shared::EntityId(1),
            resource,
            position: [x, 0., z],
        };
        let mut nodes = [
            node(ResourceType::Wood, -0.5, -0.5),
            node(ResourceType::Wood, 0.5, -0.5),
            node(ResourceType::Stone, -0.5, -0.5),
            node(ResourceType::Wood, -8., -8.),
            node(ResourceType::Stone, 8., 8.),
        ];
        let field = GroundCover::new(8, &nodes);
        assert_eq!(field.corner(0, 0), Vec2::ONE);
        assert_eq!(field.corner(1, 0).x, 1.);
        assert_eq!(field.corner(0, 3).x, 0.);
        assert!(field.corner(0, 3).y > 0.);
        assert_eq!(field.corner(0, 6), Vec2::ZERO);
        assert!(field.corner(-8, -8).x > 0.);
        assert!(field.corner(9, 9).y > 0.);
        nodes.reverse();
        assert_eq!(field.weights, GroundCover::new(8, &nodes).weights);
    }

    #[test]
    fn coast_is_sand_and_depth_grows_offshore() {
        let map = GameMap::generate(MapKind::Islands, 12345, 64);
        let depth = DepthField::new(&map);
        let (sx, sz) = map.starts()[0];
        let (sx, sz) = (sx as i32, sz as i32);
        assert_eq!(layer_of(&map, sx, sz), TerrainLayer::Grass);
        assert_eq!(depth.at(sx, sz), 0.0);

        // Walk east from the start until the sea, checking the bands.
        let mut x = sx;
        while map.terrain(x + 1, sz) == Terrain::Land {
            x += 1;
        }
        assert_eq!(layer_of(&map, x, sz), TerrainLayer::Sand);
        assert_eq!(layer_of(&map, x + 1, sz), TerrainLayer::Water);
        assert_eq!(depth.at(x + 1, sz), 1.0);
        // The map edge is open ocean.
        assert_eq!(depth.at(64, 64), DEPTH_TILES);
    }

    #[test]
    fn depth_matches_nearest_land_including_diagonals_and_map_edges() {
        let map = GameMap::generate(MapKind::Islands, 8123, 64);
        let depth = DepthField::new(&map);
        let h = map.half();
        let reach = DEPTH_TILES as i32;
        let mut diagonal = false;
        for z in (-h..=h).step_by(2) {
            for x in (-h..=h).step_by(2) {
                let mut expected = DEPTH_TILES;
                for tz in (z - reach).max(-h)..=(z + reach).min(h) {
                    for tx in (x - reach).max(-h)..=(x + reach).min(h) {
                        if map.terrain(tx, tz) == Terrain::Land {
                            let (dx, dz) = ((x - tx).abs(), (z - tz).abs());
                            let travel = dx.min(dz) as f32 * std::f32::consts::SQRT_2
                                + (dx - dz).abs() as f32;
                            expected = expected.min(travel);
                        }
                    }
                }
                diagonal |= expected.fract() > 0.;
                assert!((expected - depth.at(x, z)).abs() < 1e-5, "tile ({x},{z})");
            }
        }
        assert!(diagonal);
    }

    #[test]
    fn coast_texels_separate_open_sea_from_sheltered_water_at_the_same_depth() {
        // Compare an isolated patch of beach and a narrow inlet with
        // the same local coverage and depth.
        let side = 17;
        let depths = DepthField {
            half: 8,
            side,
            depth: vec![1.; side * side],
        };
        let mut coast = CoastField {
            half: 8,
            side,
            land: vec![0.; side * side],
        };
        let middle = (side * side) / 2;
        let packed = |field: &CoastField| -> [u8; 4] {
            let image = field.image(&depths);
            assert_eq!(image.texture_descriptor.format, TextureFormat::Rgba8Unorm);
            image.data.unwrap()[middle * 4..middle * 4 + 4]
                .try_into()
                .unwrap()
        };
        coast.land[middle] = 0.46;
        let open = packed(&coast);
        coast.land.fill(1.);
        for row in coast.land.chunks_exact_mut(side) {
            row[7..=9].fill(0.);
        }
        coast.land[middle] = 0.46;
        let sheltered = packed(&coast);
        assert_eq!(&open[..3], &[117, 36, 255]);
        assert_eq!(sheltered, [open[0], open[1], 43, open[3]]);
    }

    /// A small map with more than one biome.
    fn mixed_map() -> GameMap {
        (0..64)
            .map(|seed| GameMap::generate(MapKind::EastWest, seed, 64))
            .find(|map| {
                let biomes: std::collections::BTreeSet<u8> = (-64..=64)
                    .flat_map(|z| (-64..=64).map(move |x| (x, z)))
                    .map(|(x, z)| map.biome(x, z) as u8)
                    .collect();
                biomes.len() == 3
            })
            .expect("some seed mixes all three biomes")
    }

    #[test]
    fn biome_weights_sum_to_one_and_change_gently() {
        let map = mixed_map();
        let field = BiomeField::new(&map);
        // One blur pass moves a weight at most one share of its window per
        // tile; a second can't make it steeper.
        let steepest = 1.0 / (2 * BLEND_RADIUS + 1) as f32 + 1e-4;
        let mut blended = 0;
        for z in -65..=66 {
            for x in -65..=66 {
                let w = field.corner(x, z);
                assert!(
                    (w.iter().sum::<f32>() - 1.0).abs() < 1e-4,
                    "{w:?} at ({x}, {z})"
                );
                assert!(w.iter().all(|&v| (0.0..=1.0 + 1e-5).contains(&v)));
                for (nx, nz) in [(x + 1, z), (x, z + 1)] {
                    let n = field.corner(nx, nz);
                    for b in 0..3 {
                        assert!(
                            (w[b] - n[b]).abs() <= steepest,
                            "{w:?} to {n:?} at ({x}, {z})"
                        );
                    }
                }
                if w.iter().all(|&v| v < 0.99) {
                    blended += 1;
                }
            }
        }
        // Biomes do blend, over a band some tiles wide.
        assert!(blended > 100, "{blended} blended corners");
        // Away from any border a tile is wholly its own biome.
        let reach = BLEND_RADIUS as i32 * BLEND_PASSES as i32 + 1;
        for z in -64..=64 {
            for x in -64..=64 {
                let biome = map.biome(x, z);
                let settled = (-reach..=reach)
                    .all(|dz| (-reach..=reach).all(|dx| map.biome(x + dx, z + dz) == biome));
                if settled {
                    assert!((field.tile(x, z)[biome as usize] - 1.0).abs() < 1e-5);
                }
            }
        }
    }

    #[test]
    fn biome_copies_drawn_in_order_mix_by_weight() {
        // Draw each biome's colour over a background with its opacity, as
        // the chunk meshes are drawn, and compare with the weighted mix.
        let colors = [[0.2, 0.5, 0.1], [0.9, 0.95, 1.0], [0.8, 0.6, 0.3]];
        for weights in [
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.5, 0.5, 0.0],
            [0.0, 0.3, 0.7],
            [0.2, 0.5, 0.3],
            [0.6, 0.0, 0.4],
        ] {
            let opacity = biome_opacity(weights);
            let mut shown = [0.05, 0.05, 0.05]; // whatever lies under
            for b in 0..3 {
                for c in 0..3 {
                    shown[c] = shown[c] * (1.0 - opacity[b]) + colors[b][c] * opacity[b];
                }
            }
            for c in 0..3 {
                let mix: f32 = (0..3).map(|b| weights[b] * colors[b][c]).sum();
                assert!((shown[c] - mix).abs() < 1e-5, "{weights:?}: {shown:?}");
            }
            // A biome with no weight is not drawn at all.
            for b in 0..3 {
                assert_eq!(opacity[b] == 0.0, weights[b] == 0.0);
            }
        }
    }

    #[test]
    fn biomes_without_their_own_texture_borrow_a_tinted_temperate_one() {
        // Temperate is always its own texture, untinted.
        for layer in TerrainLayer::ALL {
            assert_eq!(stand_in(layer, Biome::Temperate), (layer, [1.0; 3]));
        }
        // Snow and dunes can both fall back to tinted sand.
        let (snow, tint) = stand_in(TerrainLayer::Grass, Biome::Winter);
        assert_eq!(snow, TerrainLayer::Sand);
        assert!(tint.iter().all(|&c| c >= 1.0));
        assert_eq!(
            stand_in(TerrainLayer::Grass, Biome::Desert).0,
            TerrainLayer::Sand
        );
        // Water keeps its texture; its colour comes from the depth tint,
        // colder in winter and more turquoise in the desert.
        for biome in Biome::ALL {
            assert_eq!(
                stand_in(TerrainLayer::Water, biome),
                (TerrainLayer::Water, [1.0; 3])
            );
        }
        let [tr, tg, tb] = water_color(Biome::Temperate, 1.0);
        let [wr, wg, wb] = water_color(Biome::Winter, 1.0);
        let [_, dg, db] = water_color(Biome::Desert, 1.0);
        assert!(wr + wg + wb < tr + tg + tb, "winter sea is darker");
        assert!(dg > tg && dg / db > tg / tb, "desert sea is greener");
    }

    #[test]
    fn all_shores_occlude_wakes_and_reflections_in_every_biome() {
        for biome in Biome::ALL {
            assert!(layer_z(TerrainLayer::Water, biome) < REFLECTION_Z);
            assert!(layer_z(TerrainLayer::Sand, biome) > WAKE_Z);
        }
        assert!(REFLECTION_Z < WAKE_Z);
    }

    #[test]
    fn layer_copies_stack_in_biome_order_within_their_layer() {
        let mut order: Vec<f32> = Vec::new();
        for layer in [TerrainLayer::Water, TerrainLayer::Sand, TerrainLayer::Grass] {
            for biome in Biome::ALL {
                order.push(layer_z(layer, biome));
            }
        }
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{order:?}");
        assert!(order[order.len() - 1] < layers::FIELDS);
    }

    #[test]
    fn the_coast_field_is_a_smooth_ramp_across_the_shore() {
        // A straight stretch perpendicular to the x axis on this seed.
        let setup = shared::SkirmishSetup {
            map: MapKind::Islands,
            fair_starts: false,
            geography: shared::Geography::Original,
            ..Default::default()
        };
        let map = GameMap::for_match(&setup, 7, 64);
        let field = CoastField::new(&map);
        // Deep inland 1, open sea 0, in between where land meets water.
        let (sx, sz) = map.starts()[0];
        let (sx, sz) = (sx as i32, sz as i32);
        assert!(field.tile(sx, sz) > 0.99);
        assert_eq!(field.tile(-64, -64), 0.0);
        assert_eq!(field.tile(500, 0), 0.0);
        let mut x = sx;
        while map.terrain(x + 1, sz) == Terrain::Land {
            x += 1;
        }
        // The last land tile and the first water tile straddle the middle.
        assert!(field.tile(x, sz) > 0.5 && field.tile(x + 1, sz) < 0.5);
        // Walking out from inland, it only falls, and never by a step.
        let line: Vec<f32> = (sx..x + 6).map(|x| field.tile(x, sz)).collect();
        for pair in line.windows(2) {
            assert!(pair[1] <= pair[0] + 0.15, "{line:?}");
            assert!(pair[0] - pair[1] < 0.3, "{line:?}");
        }
        // A corner is the average of the four tiles round it.
        let c = field.corner(x + 1, sz);
        let avg = (field.tile(x, sz - 1)
            + field.tile(x + 1, sz - 1)
            + field.tile(x, sz)
            + field.tile(x + 1, sz))
            / 4.0;
        assert!((c - avg).abs() < 1e-6);
    }

    #[test]
    fn a_staircase_coast_is_drawn_as_a_straight_line() {
        // Land below the diagonal x + z < 0, in tile steps. Where the coast
        // field crosses the sand's middle along a line across it, measured
        // at many points along the diagonal, should hardly move.
        let half = 20;
        let field = CoastField {
            half,
            side: (2 * half + 1) as usize,
            land: (0..(2 * half + 1).pow(2))
                .map(|i| {
                    let side = 2 * half + 1;
                    let (x, z) = (i % side - half, i / side - half);
                    if x + z < 0 {
                        1.0
                    } else {
                        0.0
                    }
                })
                .collect(),
        };
        let mut field = field;
        let side = field.side;
        blur(&mut field.land, side, 1, side);
        blur(&mut field.land, side, side, 1);
        // Bilinear, as the GPU filters it.
        let sample = |x: f32, z: f32| {
            let (x0, z0) = (x.floor(), z.floor());
            let (tx, tz) = (x - x0, z - z0);
            let (x0, z0) = (x0 as i32, z0 as i32);
            let a = field.tile(x0, z0) * (1.0 - tx) + field.tile(x0 + 1, z0) * tx;
            let b = field.tile(x0, z0 + 1) * (1.0 - tx) + field.tile(x0 + 1, z0 + 1) * tx;
            a * (1.0 - tz) + b * tz
        };
        let mid = (SAND_SHOWS.0 + SAND_SHOWS.1) / 2.0;
        let crossings: Vec<f32> = (0..40)
            .map(|k| {
                // Along the line perpendicular to the coast through
                // (s, -s), find where the field passes `mid`.
                let s = -5.0 + k as f32 * 0.25;
                let mut t = -4.0;
                while sample(s + t, -s + t) > mid {
                    t += 0.01;
                }
                t
            })
            .collect();
        let (lo, hi) = crossings
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), &t| (lo.min(t), hi.max(t)));
        assert!(hi - lo < 0.12, "the coast wobbles by {}", hi - lo);
    }

    #[test]
    fn sand_shows_before_grass_and_both_ramp_smoothly() {
        assert_eq!(shows(0.0, SAND_SHOWS), 0.0);
        assert_eq!(shows(1.0, SAND_SHOWS), 1.0);
        assert_eq!(shows(SAND_SHOWS.1, GRASS_SHOWS), 0.0);
        assert!(SAND_SHOWS.1 < GRASS_SHOWS.0);
        let a = shows(0.49, SAND_SHOWS);
        let b = shows(0.5, SAND_SHOWS);
        assert!(b > a && b - a < 0.2);
        // Wandered as far toward the shore as it goes, the grass still
        // starts inland of the waterline (0.5) and over sand, never water.
        let lowest = GRASS_SHOWS.0 - GRASS_WANDER - GRASS_RAGGED;
        assert!(lowest > 0.5, "{lowest}");
        assert!(shows(lowest, SAND_SHOWS) > 0.9);
        // And the strip stays narrow: grass is fully shown within a tile of
        // a straight shore (where the field is about 0.75).
        assert!(GRASS_SHOWS.1 + GRASS_WANDER + GRASS_RAGGED < 0.78);
    }

    /// The coast field as the graphics chip reads it: a byte a tile, linear
    /// between the tiles' centres.
    fn read(coast: &CoastField, x: f32, z: f32) -> f32 {
        let (x0, z0) = (x.floor(), z.floor());
        let (tx, tz) = (x - x0, z - z0);
        let texel = |dx, dz| {
            // Clamped to the edge, as the sampler does.
            let at = |v: f32| (v as i32).clamp(-coast.half, coast.half);
            (coast.tile(at(x0 + dx), at(z0 + dz)) * 255.0).round() / 255.0
        };
        let top = texel(0.0, 0.0) * (1.0 - tx) + texel(1.0, 0.0) * tx;
        let bottom = texel(0.0, 1.0) * (1.0 - tx) + texel(1.0, 1.0) * tx;
        top * (1.0 - tz) + bottom * tz
    }

    #[test]
    fn ground_is_left_out_only_where_the_layer_over_it_is_solid() {
        let maps = [
            GameMap::generate(MapKind::Islands, 7, 64),
            GameMap::generate(MapKind::Riverlands, 7, 128),
            GameMap::generate(MapKind::Open, 3, 64),
            mixed_map(),
        ];
        for map in &maps {
            let coast = CoastField::new(map);
            let biomes = BiomeField::new(map);
            let h = map.half();
            let (mut inland, mut left_out, mut under_sand) = (0, 0, 0);
            for z in -h..=h {
                for x in -h..=h {
                    let corners = [(x, z), (x + 1, z), (x + 1, z + 1), (x, z + 1)];
                    let opacity = corners.map(|(cx, cz)| biome_opacity(biomes.corner(cx, cz)));
                    assert!(!buried(TerrainLayer::Grass, &coast, x, z, opacity));
                    inland += u32::from(coast.tile(x, z) > 0.99);
                    for (layer, over, retreats) in [
                        (TerrainLayer::Water, SAND_SHOWS, SAND_RETREATS),
                        (TerrainLayer::Sand, GRASS_SHOWS, GRASS_RETREATS),
                    ] {
                        if !buried(layer, &coast, x, z, opacity) {
                            continue;
                        }
                        match layer {
                            TerrainLayer::Sand => left_out += 1,
                            _ => under_sand += 1,
                        }
                        // One copy covers all of the tile.
                        assert!((0..3).any(|b| opacity.iter().all(|at| at[b] == 1.0)));
                        // And nowhere on it does the edge come through, at
                        // the furthest the shader moves it.
                        let edge = (over.0 + retreats, over.1 + retreats);
                        for i in 0..=4 {
                            for j in 0..=4 {
                                let at = |v: i32, k: i32| v as f32 - 0.5 + k as f32 / 4.0;
                                let land = read(&coast, at(x, i), at(z, j));
                                assert_eq!(shows(land, edge), 1.0, "{layer:?} ({x}, {z}): {land}");
                            }
                        }
                    }
                }
            }
            // It is worth it: hardly any sand is left under the grass, but
            // where climates meet.
            assert!(
                left_out * 10 > inland * 8,
                "{:?}: {left_out} of {inland}",
                map.kind()
            );
            assert!(under_sand > 0);
        }
    }

    #[test]
    fn where_climates_meet_the_sand_stays_under_the_grass() {
        let coast = CoastField {
            half: 4,
            side: 9,
            land: vec![1.0; 81],
        };
        let buried = |weights: [[f32; 3]; 4]| {
            buried(
                TerrainLayer::Sand,
                &coast,
                0,
                0,
                weights.map(|weights| biome_opacity(weights)),
            )
        };
        let (grass, snow) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        assert!(buried([grass; 4]));
        assert!(buried([snow; 4]));
        // Snow drawn half over grass that is solid all over the tile.
        assert!(buried([[0.5, 0.5, 0.0]; 4]));
        // Grass fades out towards one corner and snow isn't solid at the
        // others yet, so in between both let the sand through.
        assert!(!buried([snow, [0.2, 0.8, 0.0], grass, [0.2, 0.8, 0.0]]));
        // The edge of the map is coast.
        assert!(!super::buried(TerrainLayer::Sand, &coast, 4, 0, [grass; 4]));
    }

    #[test]
    fn a_layer_goes_once_the_one_over_it_is_solid_at_its_furthest() {
        for (layer, solid_from) in [
            (TerrainLayer::Water, SAND_SHOWS.1 + SAND_RETREATS),
            (TerrainLayer::Sand, GRASS_SHOWS.1 + GRASS_RETREATS),
        ] {
            let on = |land: f32| {
                let coast = CoastField {
                    half: 2,
                    side: 5,
                    land: vec![land; 25],
                };
                buried(layer, &coast, 0, 0, [[1.0, 0.0, 0.0]; 4])
            };
            // The texture keeps the field in steps of a 255th.
            assert!(!on(solid_from), "{layer:?}");
            assert!(on(solid_from + 0.01), "{layer:?}");
        }
    }

    #[test]
    fn the_furthest_an_edge_moves_is_what_the_shader_does() {
        // `buried` counts on these lines of the shader. If one changes, so
        // do `GRASS_RETREATS` and `SAND_RETREATS`: `broad`, `fine` and the
        // field's alpha go from 0 to 1, the sine from -1 to 1.
        let shader = include_str!("../../assets/shaders/land.wesl");
        for line in [
            "wash = 0.023*sin(6.2831853*phase)*(1.-river);",
            "let wash_edge = (fine-0.5)*0.037 + (broad-0.5)*0.032 + wash;",
            "let shift = (broad - 0.5) * 2.0 * wander.x + (fine - 0.5) * 2.0 * wander.z\n              \
             + look.x*look.y*wash_edge + river*(1.-look.y)*((fine-0.55)*0.085+(field.a-0.5)*0.13);",
            "color.a = color.a * smoothstep(params.z + shift, params.w + shift, land);",
        ] {
            assert!(shader.contains(line), "land.wesl no longer has: {line}");
        }
        // And on ground that has no holes.
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/sprites/terrain/");
        for name in [
            "sand",
            "sand_winter",
            "sand_desert",
            "grass",
            "grass_winter",
            "grass_desert",
        ] {
            let file = std::fs::File::open(format!("{dir}{name}.png")).unwrap();
            let mut picture = png::Decoder::new(std::io::BufReader::new(file))
                .read_info()
                .unwrap();
            let channels = picture.info().color_type.samples();
            if channels == 4 {
                while let Some(row) = picture.next_row().unwrap() {
                    let solid = row.data().chunks_exact(4).all(|texel| texel[3] == 255);
                    assert!(solid, "{name} is not solid");
                }
            } else {
                assert_eq!(channels, 3, "{name}");
            }
        }
    }
}
