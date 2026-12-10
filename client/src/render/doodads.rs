//! Ground details: pebbles, tufts, flowers, twigs, cracked mud, snowy
//! stones, scattered over the land so the ground between buildings isn't
//! bare. Each climate has a handful, rendered by the art pipeline into one
//! image (`tools/art/blender/doodads.py`, `doodads` in `art.roe`).
//!
//! They are presentation only, and the sim knows nothing of them. Where
//! they lie is worked out from the map alone ([`placements`]), with a hash
//! of each tile, so every player sees the same ones, and so does a replay.
//! A tile gets one now and then, more often in patches, so they gather in
//! clumps rather than sprinkle evenly. None lie by the shore, nor where a
//! tree, a peak, an oil seep or a rare site stands, since those never move
//! or go.
//!
//! They lie flat on the ground, under roads, fields and everything standing
//! ([`super::layers::DOODADS`]), and are low enough that nothing needs to
//! be sorted against them: a building's ground pad covers what is under it,
//! a road what it crosses. Like the terrain they are one mesh per chunk of
//! the map and climate, tinted like the ground under them, so tens of
//! thousands cost a few hundred draws, and Bevy skips chunks off screen.
//! The scenery setting hides them ([`super::Scenery`]).

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::sprite_render::AlphaMode2d;
use shared::{Biome, GameMap, ResourceType};

use super::terrain::{ground_tint, lattice, value_noise, BiomeField, CoastField, TerrainChunk};
use super::{layers, TerrainArt};
use crate::iso::grid_to_screen;

/// Chunk side, in tiles, as for the terrain.
const CHUNK: i32 = 32;
/// How likely a tile is to get a detail: everywhere, and on top of that in
/// the patches where they gather ([`PATCH_TILES`] across).
const SPARSE: f32 = 0.04;
const CLUMPED: f32 = 0.3;
const PATCH_TILES: f32 = 6.0;
/// Only well inland: the coast field (how much of the land around is land)
/// at least this, which keeps them off beaches.
const INLAND: f32 = 0.8;
/// How far a detail strays from its tile's centre, in tiles either way.
const JITTER: f32 = 0.38;
/// The range of sizes, as a multiple of the art's.
const SCALE: (f32, f32) = (0.8, 1.15);

/// Marker for ground-detail meshes. They also carry [`TerrainChunk`], so a
/// match teardown removes them with the terrain.
#[derive(Component)]
pub struct Doodads;

/// One detail on the map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// Where it meets the ground, in grid coordinates.
    pub grid: Vec2,
    pub biome: Biome,
    /// Which of its climate's details it is.
    pub item: usize,
    /// Its size, as a multiple of the art's.
    pub scale: f32,
}

/// How far around a resource node nothing lies, in tiles: a grove's
/// trunks, a peak three tiles across, a seep's slick.
pub fn node_clearance(resource: ResourceType) -> f32 {
    match resource {
        ResourceType::Wood => 0.9,
        ResourceType::Stone => 2.2,
        ResourceType::Oil => 1.3,
        _ => 0.6,
    }
}

/// How far around a rare site nothing lies, in tiles: it is a patch two
/// tiles across, and a merchant camps beside it.
pub const RARE_CLEARANCE: f32 = 1.8;

/// A hash of tile (x, z), different for each `seed`, in [0, 1].
fn roll(x: i32, z: i32, seed: u32) -> f32 {
    lattice(x, z, seed.wrapping_add(0x5eed))
}

/// Where the map's ground details lie. `items` is how many details each
/// climate's art has (by `Biome as usize`; a climate with none gets none),
/// and `clear` the spots (grid position, radius in tiles) to keep clear.
pub fn placements(
    map: &GameMap,
    coast: &CoastField,
    biomes: &BiomeField,
    clear: &[(Vec2, f32)],
    items: [usize; 3],
) -> Vec<Placement> {
    let half = map.half();
    let side = (2 * half + 1) as usize;
    // Tiles kept clear, marked once rather than tested against every spot.
    let mut blocked = vec![false; side * side];
    for &(at, radius) in clear {
        let reach = radius.ceil() as i32;
        let (cx, cz) = (at.x.round() as i32, at.y.round() as i32);
        for z in (cz - reach).max(-half)..=(cz + reach).min(half) {
            for x in (cx - reach).max(-half)..=(cx + reach).min(half) {
                if Vec2::new(x as f32, z as f32).distance(at) <= radius + 0.5 {
                    blocked[(z + half) as usize * side + (x + half) as usize] = true;
                }
            }
        }
    }
    let mut out = Vec::new();
    for z in -half..=half {
        for x in -half..=half {
            if blocked[(z + half) as usize * side + (x + half) as usize]
                || coast.tile(x, z) < INLAND
            {
                continue;
            }
            let patch = value_noise(x as f32 / PATCH_TILES, z as f32 / PATCH_TILES, 21);
            let chance = SPARSE + CLUMPED * smoothstep(0.45, 0.8, patch);
            if roll(x, z, 1) >= chance {
                continue;
            }
            // The tile's climate, by its share where climates blend.
            let weights = biomes.tile(x, z);
            let pick = roll(x, z, 2);
            let mut sum = 0.0;
            let biome = Biome::ALL
                .into_iter()
                .find(|&b| {
                    sum += weights[b as usize];
                    pick < sum
                })
                .unwrap_or(Biome::ALL[2]);
            let count = items[biome as usize];
            if count == 0 {
                continue;
            }
            let item = ((roll(x, z, 3) * count as f32) as usize).min(count - 1);
            let jitter = Vec2::new(roll(x, z, 4), roll(x, z, 5)) * 2.0 - 1.0;
            out.push(Placement {
                grid: Vec2::new(x as f32, z as f32) + jitter * JITTER,
                biome,
                item,
                scale: SCALE.0 + (SCALE.1 - SCALE.0) * roll(x, z, 6),
            });
        }
    }
    out
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// What a match's details are drawn with.
pub struct DoodadAssets<'a> {
    pub meshes: &'a mut Assets<Mesh>,
    pub materials: &'a mut Assets<ColorMaterial>,
}

/// Spawn the map's ground details, hidden while the scenery setting is
/// off. Returns how many there are.
pub fn spawn_doodads(
    commands: &mut Commands,
    assets: DoodadAssets,
    art: &TerrainArt,
    map: &GameMap,
    clear: &[(Vec2, f32)],
    scenery: bool,
) -> usize {
    let items = Biome::ALL.map(|biome| art.doodads.get(&biome).map_or(0, |d| d.items.len()));
    if items.iter().all(|&n| n == 0) {
        return 0;
    }
    let coast = CoastField::new(map);
    let biomes = BiomeField::new(map);
    let mut all = placements(map, &coast, &biomes, clear, items);
    // Back to front (higher on screen is further back), so in a mesh the
    // nearer of two that overlap is drawn over the other.
    all.sort_by(|a, b| {
        let (ya, yb) = (a.grid.x + a.grid.y, b.grid.x + b.grid.y);
        yb.total_cmp(&ya)
    });

    let materials: Vec<Option<Handle<ColorMaterial>>> = Biome::ALL
        .iter()
        .map(|biome| {
            art.doodads.get(biome).map(|doodads| {
                assets.materials.add(ColorMaterial {
                    texture: Some(doodads.image.clone()),
                    alpha_mode: AlphaMode2d::Blend,
                    ..default()
                })
            })
        })
        .collect();

    // By chunk and climate.
    let half = map.half();
    let chunks_across = ((2 * half + 1) + CHUNK - 1) / CHUNK;
    let chunk_of = |p: &Placement| {
        let col = ((p.grid.x.round() as i32 + half) / CHUNK).clamp(0, chunks_across - 1);
        let row = ((p.grid.y.round() as i32 + half) / CHUNK).clamp(0, chunks_across - 1);
        ((row * chunks_across + col) as usize, p.biome as usize)
    };
    let mut groups: std::collections::BTreeMap<(usize, usize), Vec<&Placement>> =
        Default::default();
    for p in &all {
        groups.entry(chunk_of(p)).or_default().push(p);
    }

    let visibility = if scenery {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for ((_, biome), group) in groups {
        let (Some(material), Some(doodads)) =
            (&materials[biome], art.doodads.get(&Biome::ALL[biome]))
        else {
            continue;
        };
        let mut positions = Vec::with_capacity(group.len() * 4);
        let mut uvs = Vec::with_capacity(group.len() * 4);
        let mut colors = Vec::with_capacity(group.len() * 4);
        let mut indices = Vec::with_capacity(group.len() * 6);
        for p in group {
            let item = &doodads.items[p.item];
            let ground = grid_to_screen(p.grid.x, p.grid.y);
            let bottom_left = ground - item.anchor * p.scale;
            let size = item.size * p.scale;
            let [r, g, b] = ground_tint(p.grid);
            let [top_left, bottom_right] = item.uv;
            let base = positions.len() as u32;
            for (corner, uv) in [
                (Vec2::ZERO, Vec2::new(top_left.x, bottom_right.y)),
                (Vec2::new(size.x, 0.0), bottom_right),
                (size, Vec2::new(bottom_right.x, top_left.y)),
                (Vec2::new(0.0, size.y), top_left),
            ] {
                positions.push((bottom_left + corner).extend(0.0).to_array());
                uvs.push(uv.to_array());
                colors.push([r, g, b, 1.0]);
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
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
            Doodads,
            Mesh2d(assets.meshes.add(mesh)),
            MeshMaterial2d(material.clone()),
            Transform::from_xyz(0.0, 0.0, layers::DOODADS),
            visibility,
        ));
    }
    all.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::MapKind;

    fn map() -> GameMap {
        GameMap::generate(MapKind::Islands, 7, 64)
    }

    fn place(map: &GameMap, clear: &[(Vec2, f32)], items: [usize; 3]) -> Vec<Placement> {
        placements(
            map,
            &CoastField::new(map),
            &BiomeField::new(map),
            clear,
            items,
        )
    }

    #[test]
    fn the_same_map_gets_the_same_details() {
        let map = map();
        let first = place(&map, &[], [8, 8, 8]);
        assert!(!first.is_empty());
        assert_eq!(first, place(&map, &[], [8, 8, 8]));
    }

    #[test]
    fn details_lie_well_inland_and_name_an_item_their_climate_has() {
        let map = map();
        let coast = CoastField::new(&map);
        let items = [8, 3, 5];
        for p in place(&map, &[], items) {
            let (x, z) = (p.grid.x.round() as i32, p.grid.y.round() as i32);
            assert!(coast.tile(x, z) >= INLAND, "{p:?}");
            assert!(p.item < items[p.biome as usize], "{p:?}");
            assert!((SCALE.0..=SCALE.1).contains(&p.scale), "{p:?}");
        }
    }

    #[test]
    fn a_climate_without_art_gets_none() {
        let map = map();
        let none = place(&map, &[], [0, 0, 0]);
        assert!(none.is_empty());
    }

    #[test]
    fn nothing_lies_where_a_spot_is_kept_clear() {
        let map = map();
        let all = place(&map, &[], [8, 8, 8]);
        let spot = all[all.len() / 2].grid;
        let kept = place(&map, &[(spot, 2.2)], [8, 8, 8]);
        assert!(kept.len() < all.len());
        assert!(kept
            .iter()
            .all(|p| p.grid.distance(spot) > 2.2 - JITTER * 2.0));
    }

    #[test]
    fn they_are_sparse() {
        let map = map();
        let land = (-map.half()..=map.half())
            .flat_map(|z| (-map.half()..=map.half()).map(move |x| (x, z)))
            .filter(|&(x, z)| map.terrain(x, z) == shared::Terrain::Land)
            .count();
        let count = place(&map, &[], [8, 8, 8]).len();
        // A tenth to a fifth of the land, give or take.
        assert!(count * 25 > land && count * 4 < land, "{count} of {land}");
    }
}
