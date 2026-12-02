//! Terrain meshes built from the sim's map.
//!
//! A map is hundreds of thousands of tiles, too many for one sprite each. The
//! map is split into square chunks, and each chunk gets one mesh per terrain
//! layer (grass, sand, water) and biome. Each mesh is a grid of tile quads
//! with shared corners and a seamless texture mapped in grid space, so
//! nothing seams between tiles. Bevy culls off-screen chunks.
//!
//! Land that touches water is drawn as sand, and land layers fade out over
//! about a tile at their edges, which softens the tile staircase along
//! coasts. Water is one near-white texture tinted per vertex by how far it is
//! from land, so shallows fade smoothly into deep sea.
//!
//! Biomes (temperate, winter, desert; [`shared::Biome`]) blend into each
//! other over a few tiles. [`BiomeField`] blurs which biome each tile is in
//! into a smooth weight per biome, and each layer of a chunk gets a mesh for
//! every biome present there, drawn one over another with vertex alpha from
//! those weights ([`biome_opacity`]). A biome whose texture the art manifest
//! doesn't have yet borrows a temperate texture close in colour, tinted
//! ([`stand_in`]): snow is the pale water texture, dunes are the sand.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::sprite_render::AlphaMode2d;
use shared::{Biome, GameMap, Terrain};

use super::{layers, ArtAssets, TerrainLayer};
use crate::iso::grid_to_screen;

/// Chunk side, in tiles.
const CHUNK: i32 = 32;
/// Water this many tiles or more from land is drawn at full depth.
const DEPTH_TILES: f32 = 7.0;
/// Each blur pass of the biome weights reaches this many tiles to either
/// side. Biomes blend over about `2 * BLEND_PASSES * BLEND_RADIUS + 1` tiles.
const BLEND_RADIUS: i64 = 2;
const BLEND_PASSES: usize = 2;
/// Draw-order step from one biome's copy of a layer to the next.
const BIOME_Z: f32 = 0.002;

/// Water colours in a biome, multiplied with the water texture: the
/// shallows, then the open sea.
fn water_depths(biome: Biome) -> (Color, Color) {
    match biome {
        Biome::Temperate => (Color::srgb(0.62, 0.9, 0.86), Color::srgb(0.2, 0.36, 0.58)),
        // Colder and darker.
        Biome::Winter => (Color::srgb(0.6, 0.77, 0.84), Color::srgb(0.13, 0.22, 0.38)),
        // Turquoise.
        Biome::Desert => (Color::srgb(0.5, 0.96, 0.88), Color::srgb(0.07, 0.47, 0.6)),
    }
}

/// How `layer` looks in `biome` while the art has no texture of its own for
/// it: the temperate layer whose texture stands in, and a linear colour to
/// multiply it by. Snow is the near-white water texture; dunes and cold
/// shores are the sand. Water is the same texture everywhere, tinted by
/// depth per biome ([`water_depths`]).
pub fn stand_in(layer: TerrainLayer, biome: Biome) -> (TerrainLayer, [f32; 3]) {
    match (layer, biome) {
        // Snow, faintly blue.
        (TerrainLayer::Grass, Biome::Winter) => (TerrainLayer::Water, [1.08, 1.07, 1.04]),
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

/// Distance from each tile to the nearest land, in tiles (Chebyshev),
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
        let cap = DEPTH_TILES as u8;
        let mut depth: Vec<u8> = (0..side * side)
            .map(|i| {
                let (x, z) = ((i % side) as i32 - half, (i / side) as i32 - half);
                if map.terrain(x, z) == Terrain::Land {
                    0
                } else {
                    cap
                }
            })
            .collect();
        // Grow outward from the coast one ring per pass.
        for ring in 1..cap {
            let previous = depth.clone();
            for row in 0..side {
                for col in 0..side {
                    let i = row * side + col;
                    if previous[i] <= ring {
                        continue;
                    }
                    let near = (row.saturating_sub(1)..=(row + 1).min(side - 1)).any(|r| {
                        (col.saturating_sub(1)..=(col + 1).min(side - 1))
                            .any(|c| previous[r * side + c] == ring - 1)
                    });
                    if near {
                        depth[i] = ring;
                    }
                }
            }
        }
        Self {
            half,
            side,
            depth: depth.into_iter().map(f32::from).collect(),
        }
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

/// Coverage of one layer at a tile corner: the share of the four tiles
/// around the corner that belong to the layer, sharpened so the transition
/// takes about one tile. `inside(x, z)` says whether a tile counts.
fn corner_alpha(x: i32, z: i32, inside: impl Fn(i32, i32) -> bool) -> f32 {
    // Corner (x, z) sits between tiles x-1..=x and z-1..=z.
    let count = [(x - 1, z - 1), (x, z - 1), (x - 1, z), (x, z)]
        .into_iter()
        .filter(|&(tx, tz)| inside(tx, tz))
        .count();
    ((count as f32 / 4.0 - 0.25) / 0.5).clamp(0.0, 1.0)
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
}

/// Land draws with a plain textured material; water, when there is art,
/// with the moving water material (`water.rs`).
enum LookMaterial {
    Plain(Handle<ColorMaterial>),
    Water(Handle<super::WaterMaterial>),
}

/// Spawn every terrain chunk for `map`. Returns the number of chunk meshes.
///
/// Each layer of a chunk is a grid of quads with shared corner vertices, so
/// texture and colour run continuously across tiles. Corner alpha fades land
/// layers out at the coast: sand covers land and fades into the water, grass
/// covers land away from the water and fades into the sand. Each layer has a
/// copy per biome present in the chunk, faded by that biome's weight.
pub fn spawn_terrain_chunks(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ColorMaterial>,
    water_materials: &mut Assets<super::WaterMaterial>,
    art: Option<&ArtAssets>,
    map: &GameMap,
) -> usize {
    let looks: Vec<[Look; 3]> = TerrainLayer::ALL
        .iter()
        .map(|&layer| {
            Biome::ALL.map(|biome| match art {
                Some(art) => {
                    let (texture, tint) = match art.terrain.biome_image(layer, biome) {
                        Some(own) => (own, [1.0; 3]),
                        None => {
                            let (source, tint) = stand_in(layer, biome);
                            (art.terrain.image(source), tint)
                        }
                    };
                    let material = if layer == TerrainLayer::Water {
                        LookMaterial::Water(
                            water_materials.add(super::WaterMaterial { ripples: texture }),
                        )
                    } else {
                        LookMaterial::Plain(materials.add(ColorMaterial {
                            texture: Some(texture),
                            alpha_mode: AlphaMode2d::Blend,
                            ..default()
                        }))
                    };
                    Look { material, tint }
                }
                // Plain colours if the art manifest failed to load.
                None => Look {
                    material: LookMaterial::Plain(materials.add(ColorMaterial {
                        color: plain_color(layer, biome),
                        alpha_mode: AlphaMode2d::Blend,
                        ..default()
                    })),
                    tint: [1.0; 3],
                },
            })
        })
        .collect();

    let depth = DepthField::new(map);
    let biomes = BiomeField::new(map);
    let land = |x: i32, z: i32| map.terrain(x, z) == Terrain::Land;
    let grass = |x: i32, z: i32| layer_of(map, x, z) == TerrainLayer::Grass;
    // Water runs under the whole coast so fading land never shows a gap.
    let wet = |x: i32, z: i32| layer_of(map, x, z) != TerrainLayer::Grass;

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
                let tile_in = |x: i32, z: i32| match layer {
                    TerrainLayer::Grass => grass(x, z),
                    TerrainLayer::Sand => land(x, z),
                    TerrainLayer::Water => wet(x, z),
                };
                let coverage: Vec<f32> = corners
                    .iter()
                    .map(|&(cx, cz)| match layer {
                        TerrainLayer::Water => 1.0,
                        _ => corner_alpha(cx, cz, tile_in),
                    })
                    .collect();
                // The quads this layer shows on, by their corners.
                let mut quads = Vec::new();
                for z in z0..=z1 {
                    for x in x0..=x1 {
                        let quad = [(x, z), (x + 1, z), (x + 1, z + 1), (x, z + 1)]
                            .map(|(cx, cz)| corner_index(cx, cz));
                        let any_tile =
                            (-1..=1).any(|dz| (-1..=1).any(|dx| tile_in(x + dx, z + dz)));
                        if any_tile && quad.iter().any(|&i| coverage[i] > 0.0) {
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
    spawned
}

/// Large, soft variation in brightness and hue across the land, so the
/// texture's repeat every few tiles doesn't read as a grid when zoomed out.
fn ground_tint(grid: Vec2) -> [f32; 3] {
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
    use shared::MapKind;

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
        // Snow is the pale water texture, a little brighter; dunes are sand.
        let (snow, tint) = stand_in(TerrainLayer::Grass, Biome::Winter);
        assert_eq!(snow, TerrainLayer::Water);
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
    fn corner_alpha_fades_over_one_tile() {
        let left_half = |x: i32, _z: i32| x < 0;
        // Corner 0 sits on the boundary: two of four tiles are inside.
        assert_eq!(corner_alpha(0, 0, left_half), 0.5);
        assert_eq!(corner_alpha(-1, 0, left_half), 1.0);
        assert_eq!(corner_alpha(1, 0, left_half), 0.0);
    }
}
