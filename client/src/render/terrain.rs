//! Terrain meshes built from the sim's map.
//!
//! A map is hundreds of thousands of tiles, too many for one sprite each. The
//! map is split into square chunks, and each chunk gets one mesh per terrain
//! layer (grass, sand, water). Each mesh is a grid of tile quads with shared
//! corners and a seamless texture mapped in grid space, so nothing seams
//! between tiles. Bevy culls off-screen chunks.
//!
//! Land that touches water is drawn as sand, and land layers fade out over
//! about a tile at their edges, which softens the tile staircase along
//! coasts. Water is one near-white texture tinted per vertex by how far it is
//! from land, so shallows fade smoothly into deep sea.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::sprite_render::AlphaMode2d;
use shared::{GameMap, Terrain};

use super::{layers, ArtAssets, TerrainLayer};
use crate::iso::grid_to_screen;

/// Chunk side, in tiles.
const CHUNK: i32 = 32;
/// Water this many tiles or more from land is drawn at full depth.
const DEPTH_TILES: f32 = 7.0;

/// Water colours, multiplied with the water texture.
const SHALLOW: Color = Color::srgb(0.62, 0.9, 0.86);
const DEEP: Color = Color::srgb(0.2, 0.36, 0.58);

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

fn water_color(depth: f32) -> [f32; 4] {
    let t = depth.clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    let (a, b) = (SHALLOW.to_linear(), DEEP.to_linear());
    [
        a.red + (b.red - a.red) * t,
        a.green + (b.green - a.green) * t,
        a.blue + (b.blue - a.blue) * t,
        1.0,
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

/// Draw order within the ground layer: land fades out over the water. This
/// goes on the entity's transform, because 2D transparent meshes are sorted
/// by entity depth, not by vertex depth.
fn layer_z(layer: TerrainLayer) -> f32 {
    match layer {
        TerrainLayer::Water => layers::GROUND - 0.02,
        TerrainLayer::Sand => layers::GROUND - 0.01,
        TerrainLayer::Grass => layers::GROUND,
    }
}

/// Spawn every terrain chunk for `map`. Returns the number of chunk meshes.
///
/// Each layer of a chunk is a grid of quads with shared corner vertices, so
/// texture and colour run continuously across tiles. Corner alpha fades land
/// layers out at the coast: sand covers land and fades into the water, grass
/// covers land away from the water and fades into the sand.
pub fn spawn_terrain_chunks(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ColorMaterial>,
    art: Option<&ArtAssets>,
    map: &GameMap,
) -> usize {
    let layer_materials: Vec<Handle<ColorMaterial>> = TerrainLayer::ALL
        .iter()
        .map(|&layer| {
            materials.add(match art {
                Some(art) => ColorMaterial {
                    texture: Some(art.terrain.image(layer)),
                    alpha_mode: AlphaMode2d::Blend,
                    ..default()
                },
                // Plain colours if the art manifest failed to load.
                None => ColorMaterial {
                    color: match layer {
                        TerrainLayer::Grass => Color::srgb(0.24, 0.45, 0.19),
                        TerrainLayer::Sand => Color::srgb(0.78, 0.68, 0.47),
                        TerrainLayer::Water => Color::WHITE,
                    },
                    alpha_mode: AlphaMode2d::Blend,
                    ..default()
                },
            })
        })
        .collect();

    let depth = DepthField::new(map);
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
            for layer in TerrainLayer::ALL {
                let tile_in = |x: i32, z: i32| match layer {
                    TerrainLayer::Grass => grass(x, z),
                    TerrainLayer::Sand => land(x, z),
                    TerrainLayer::Water => wet(x, z),
                };
                // Corner (cx, cz) lies at grid (cx - 0.5, cz - 0.5).
                let cols = (x1 - x0 + 2) as usize;
                let corner_index =
                    |cx: i32, cz: i32| ((cz - z0) as usize * cols + (cx - x0) as usize) as u32;
                let alpha = |cx: i32, cz: i32| match layer {
                    TerrainLayer::Water => 1.0,
                    _ => corner_alpha(cx, cz, tile_in),
                };

                let mut indices = Vec::new();
                for z in z0..=z1 {
                    for x in x0..=x1 {
                        // Skip quads this layer leaves fully transparent.
                        let corners = [(x, z), (x + 1, z), (x + 1, z + 1), (x, z + 1)];
                        let any_tile =
                            (-1..=1).any(|dz| (-1..=1).any(|dx| tile_in(x + dx, z + dz)));
                        if !any_tile || corners.iter().all(|&(cx, cz)| alpha(cx, cz) <= 0.0) {
                            continue;
                        }
                        let [a, b, c, d] = corners.map(|(cx, cz)| corner_index(cx, cz));
                        indices.extend_from_slice(&[a, b, c, a, c, d]);
                    }
                }
                if indices.is_empty() {
                    continue;
                }

                let mut positions = Vec::new();
                let mut uvs = Vec::new();
                let mut colors = Vec::new();
                for cz in z0..=z1 + 1 {
                    for cx in x0..=x1 + 1 {
                        let grid = Vec2::new(cx as f32 - 0.5, cz as f32 - 0.5);
                        positions.push(grid_to_screen(grid.x, grid.y).extend(0.0).to_array());
                        uvs.push(art.map_or(grid, |art| art.terrain.uv(grid)).to_array());
                        colors.push(match layer {
                            TerrainLayer::Water => water_color(depth.sample(grid)),
                            _ => ground_tint(grid, alpha(cx, cz)),
                        });
                    }
                }
                let normals = vec![[0.0, 0.0, 1.0]; positions.len()];
                let mesh = Mesh::new(
                    PrimitiveTopology::TriangleList,
                    RenderAssetUsages::RENDER_WORLD,
                )
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
                .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
                .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
                .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
                .with_inserted_indices(Indices::U32(indices));
                commands.spawn((
                    TerrainChunk,
                    Mesh2d(meshes.add(mesh)),
                    MeshMaterial2d(layer_materials[layer as usize].clone()),
                    Transform::from_xyz(0.0, 0.0, layer_z(layer)),
                ));
                spawned += 1;
            }
            x0 += CHUNK;
        }
        z0 += CHUNK;
    }
    spawned
}

/// Large, soft variation in brightness and hue across the land, so the
/// texture's repeat every few tiles doesn't read as a grid when zoomed out.
fn ground_tint(grid: Vec2, alpha: f32) -> [f32; 4] {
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
        alpha,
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
        let map = GameMap::generate(MapKind::Continents, 12345, 64);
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
    fn corner_alpha_fades_over_one_tile() {
        let left_half = |x: i32, _z: i32| x < 0;
        // Corner 0 sits on the boundary: two of four tiles are inside.
        assert_eq!(corner_alpha(0, 0, left_half), 0.5);
        assert_eq!(corner_alpha(-1, 0, left_half), 1.0);
        assert_eq!(corner_alpha(1, 0, left_half), 0.0);
    }
}
