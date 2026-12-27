//! Ground details: pebbles, tufts, flowers, twigs, cracked mud, snowy
//! stones, scattered over the land so the ground between buildings isn't
//! bare. Each climate has a handful, rendered by the art pipeline into one
//! image (`tools/art/blender/doodads.py`, `doodads` in `art.roe`).
//!
//! They are presentation only, and the sim knows nothing of them. Where
//! they lie is worked out from the map alone ([`placements`]), with a hash
//! of each tile, so every player sees the same ones, and so does a replay.
//! Inland patches leave at least three tiles between details, including
//! across chunk and climate boundaries. On beaches, a separate set of
//! rocks and rushes follows the waterline. Both sets avoid trees, peaks,
//! oil seeps and rare sites.
//!
//! They lie flat on the ground, under roads, fields and everything standing
//! ([`super::layers::DOODADS`]), and are low enough that nothing needs to
//! be sorted against them: a building's ground pad covers what is under it,
//! a road what it crosses. Each chunk uses one mesh per atlas, tinted like
//! the ground under it. Bevy skips chunks off screen.
//! The scenery setting hides them ([`super::Scenery`]).

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::sprite_render::AlphaMode2d;
use shared::{Biome, GameMap, ResourceType};

use super::terrain::{ground_tint, lattice, value_noise, BiomeField, CoastField, TerrainChunk};
use super::{layers, TerrainArt};
use crate::iso::grid_to_screen;

mod bank;
mod shore;

/// Chunk side, in tiles, as for the terrain.
const CHUNK: i32 = 32;
/// Candidate probabilities before thinning, with a bonus in patches.
const SPARSE: f32 = 0.04;
const CLUMPED: f32 = 0.3;
const PATCH_TILES: f32 = 6.0;
/// Minimum distance between the jittered centres of two inland details.
const INLAND_GAP: f32 = 3.0;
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

/// The river uses the coast atlas too, with taller reed beds and flatter stones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Surface {
    Inland,
    Coast,
    Riverbank,
}

/// One detail on the map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// Where it meets the ground, in grid coordinates.
    pub grid: Vec2,
    pub biome: Biome,
    surface: Surface,
    /// Index on that sheet.
    pub item: usize,
    /// Its size, as a multiple of the art's.
    pub scale: f32,
}

impl Placement {
    fn on_shore(&self) -> bool {
        self.surface != Surface::Inland
    }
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
    let blocked_at = |x: i32, z: i32| {
        x.abs() > half
            || z.abs() > half
            || blocked[(z + half) as usize * side + (x + half) as usize]
    };
    // One inland detail per three-tile cell. Pad by one cell on each side
    // so we can always check the eight neighbours, even at the map edge.
    let offset = ((half as f32 + JITTER) / INLAND_GAP).ceil() as i32 + 1;
    let stride = (2 * offset + 1) as usize;
    let mut occupied: Vec<Option<Vec2>> = vec![None; stride * stride];
    let mut out = Vec::new();
    for z in -half..=half {
        for x in -half..=half {
            if blocked_at(x, z) {
                continue;
            }
            let land = coast.tile(x, z);
            if land < INLAND {
                let Some(p) = shore::candidate(map, coast, x, z, land) else {
                    continue;
                };
                if items[p.biome as usize] > 0 {
                    let mut add = |detail: Placement| {
                        if !blocked_at(detail.grid.x.round() as i32, detail.grid.y.round() as i32) {
                            out.push(detail);
                        }
                    };
                    add(p);
                    if p.surface == Surface::Riverbank {
                        bank::fringe(coast, x, z, p, add);
                    }
                }
                continue;
            }
            // Halve the candidate pool independently of the patch pattern.
            if roll(x, z, 57) > 0.5 {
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
            let jitter = Vec2::new(roll(x, z, 4), roll(x, z, 5)) * 2.0 - 1.0;
            let grid = Vec2::new(x as f32, z as f32) + jitter * JITTER;
            let cell = (grid / INLAND_GAP).floor().as_ivec2() + IVec2::splat(offset);
            let index = cell.y as usize * stride + cell.x as usize;
            if occupied[index].is_some()
                || [index - stride, index, index + stride]
                    .into_iter()
                    .any(|i| {
                        occupied[i - 1..=i + 1]
                            .iter()
                            .flatten()
                            .any(|&other| grid.distance_squared(other) < INLAND_GAP * INLAND_GAP)
                    })
            {
                continue;
            }
            occupied[index] = Some(grid);
            let item = ((roll(x, z, 3) * count as f32) as usize).min(count - 1);
            out.push(Placement {
                grid,
                biome,
                surface: Surface::Inland,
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
    pub asset_server: &'a AssetServer,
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

    // All three shore palettes share a single small sheet. No request on
    // all-land maps, or where no shoreline detail could be placed.
    let shore = all
        .iter()
        .any(|p| p.on_shore())
        .then(|| shore::atlas(assets.asset_server));
    let mut sheets = Biome::ALL.map(|b| art.doodads.get(&b)).to_vec();
    let shore_index = sheets.len();
    sheets.push(shore.as_ref());
    let materials: Vec<Option<Handle<ColorMaterial>>> = sheets
        .iter()
        .map(|sheet| {
            sheet.map(|doodads| {
                assets.materials.add(ColorMaterial {
                    texture: Some(doodads.image.clone()),
                    alpha_mode: AlphaMode2d::Blend,
                    ..default()
                })
            })
        })
        .collect();

    // By chunk and atlas.
    let half = map.half();
    let chunks_across = ((2 * half + 1) + CHUNK - 1) / CHUNK;
    let chunk_of = |p: &Placement| {
        let col = ((p.grid.x.round() as i32 + half) / CHUNK).clamp(0, chunks_across - 1);
        let row = ((p.grid.y.round() as i32 + half) / CHUNK).clamp(0, chunks_across - 1);
        let sheet = if p.on_shore() {
            shore_index
        } else {
            p.biome as usize
        };
        ((row * chunks_across + col) as usize, sheet)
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
    for ((_, sheet), group) in groups {
        let (Some(material), Some(doodads)) = (&materials[sheet], sheets[sheet]) else {
            continue;
        };
        let mut positions = Vec::with_capacity(group.len() * 4);
        let mut uvs = Vec::with_capacity(group.len() * 4);
        let mut colors = Vec::with_capacity(group.len() * 4);
        let mut indices = Vec::with_capacity(group.len() * 6);
        for p in group {
            let item = &doodads.items[p.item];
            let ground = grid_to_screen(p.grid.x, p.grid.y);
            let tint = Vec3::from_array(ground_tint(p.grid));
            let (stretch, root, tip) = if p.surface == Surface::Riverbank {
                bank::profile(p.item % shore::COLUMNS, tint)
            } else {
                (1.0, tint, tint)
            };
            let scale = Vec2::new(p.scale, p.scale * stretch);
            let bottom_left = ground - item.anchor * scale;
            let size = item.size * scale;
            let [top_left, bottom_right] = item.uv;
            let base = positions.len() as u32;
            for (corner, uv, color) in [
                (Vec2::ZERO, Vec2::new(top_left.x, bottom_right.y), root),
                (Vec2::new(size.x, 0.0), bottom_right, root),
                (size, Vec2::new(bottom_right.x, top_left.y), tip),
                (Vec2::new(0.0, size.y), top_left, tip),
            ] {
                positions.push((bottom_left + corner).extend(0.0).to_array());
                uvs.push(uv.to_array());
                colors.push(color.extend(1.0).to_array());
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
    fn inland_details_avoid_beaches_and_name_an_item_their_climate_has() {
        let map = map();
        let coast = CoastField::new(&map);
        let items = [8, 3, 5];
        for p in place(&map, &[], items).iter().filter(|p| !p.on_shore()) {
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
    fn blurred_edges_on_open_maps_get_no_shore_details() {
        let open = GameMap::generate(MapKind::Open, 7, 64);
        let all = place(&open, &[], [8; 3]);
        assert!(!all.is_empty());
        assert!(all.iter().all(|p| !p.on_shore()));
    }

    #[test]
    fn shore_details_follow_the_filtered_waterline_across_layouts() {
        let mut seen = [false; shore::COLUMNS * Biome::ALL.len()];
        for seed in [0, 1, 2, 3, 7, 10] {
            for kind in MapKind::CHOICES {
                let map = GameMap::generate(kind, seed, 96);
                let coast = CoastField::new(&map);
                let details = placements(&map, &coast, &BiomeField::new(&map), &[], [8; 3]);
                for p in details.iter().filter(|p| p.on_shore()) {
                    assert_eq!(p.item / shore::COLUMNS, p.biome as usize);
                    if p.surface == Surface::Riverbank {
                        assert_eq!(kind, MapKind::Riverlands);
                    }
                    seen[p.item] = true;
                    // Bilinear filtering at the foot, as sampled by the beach shader.
                    let (x, z) = (p.grid.x.floor() as i32, p.grid.y.floor() as i32);
                    let t = p.grid - p.grid.floor();
                    let row = |z| coast.tile(x, z) * (1.0 - t.x) + coast.tile(x + 1, z) * t.x;
                    let land = row(z) * (1.0 - t.y) + row(z + 1) * t.y;
                    assert!((0.43..=0.70).contains(&land), "{p:?} at {land}");
                }
            }
        }
        assert!(seen.into_iter().all(|found| found), "{seen:?}");
    }

    #[test]
    fn riverbeds_keep_to_the_flowing_banks_and_leave_the_bay_clear() {
        let map = GameMap::generate(MapKind::Riverlands, 7, 256);
        let all = place(&map, &[], [8; 3]);
        let bank: Vec<_> = all
            .iter()
            .filter(|p| p.surface == Surface::Riverbank)
            .collect();
        let reeds = bank.iter().filter(|p| p.item % shore::COLUMNS >= 5).count();
        assert!(reeds > 20 && bank.len() - reeds > 20);
        for p in &bank {
            let IVec2 { x, y: z } = p.grid.round().as_ivec2();
            assert!(map.river_progress(x, z) <= 0.78 + 1. / (2 * map.half()) as f32);
            assert!(
                (-2..=2).any(|dx| (-2..=2).any(|dz| { map.river(x + dx, z + dz).flow != [0, 0] })),
                "{p:?}"
            );
        }
        // A resource clearing cuts through the ends of a bed too.
        let at = bank[bank.len() / 2].grid;
        let kept = place(&map, &[(at, RARE_CLEARANCE)], [8; 3]);
        assert!(kept
            .iter()
            .filter(|p| p.on_shore())
            .all(|p| p.grid.distance(at) > RARE_CLEARANCE));
    }

    #[test]
    fn a_resource_on_the_beach_keeps_its_clearance() {
        let map = map();
        let all = place(&map, &[], [8; 3]);
        let at = all.iter().find(|p| p.on_shore()).unwrap().grid;
        let radius = node_clearance(ResourceType::Stone);
        let kept = place(&map, &[(at, radius)], [8; 3]);
        assert!(kept.iter().all(|p| p.grid.distance(at) > radius));
    }

    #[test]
    fn nothing_lies_where_a_spot_is_kept_clear() {
        let map = map();
        let all = place(&map, &[], [8, 8, 8]);
        let spot = all[all.len() / 2].grid;
        let kept = place(&map, &[(spot, 2.2)], [8, 8, 8]);
        // Clearing a spot can free a nearby candidate to take its place.
        assert!(!kept.iter().any(|p| p.grid == spot));
        assert!(kept
            .iter()
            .all(|p| p.grid.distance(spot) > 2.2 - JITTER * 2.0));
    }

    #[test]
    fn inland_spacing_preserves_every_shore_candidate() {
        let map = map();
        let coast = CoastField::new(&map);
        let mut expected = Vec::new();
        for z in -map.half()..=map.half() {
            for x in -map.half()..=map.half() {
                let land = coast.tile(x, z);
                if land < INLAND {
                    expected.extend(shore::candidate(&map, &coast, x, z, land));
                }
            }
        }
        let actual = place(&map, &[], [8; 3]);
        assert!(!expected.is_empty());
        assert!(actual.into_iter().filter(|p| p.on_shore()).eq(expected));
    }

    #[test]
    fn inland_details_keep_three_tiles_apart_across_the_whole_map() {
        let map = GameMap::generate(MapKind::Open, 7, 64);
        let details = place(&map, &[], [8; 3]);
        // About three percent of the open ground has a detail.
        let land = (2 * map.half() as usize + 1).pow(2);
        assert!((land / 50..land / 25).contains(&details.len()));
        for (i, p) in details.iter().enumerate() {
            for q in &details[..i] {
                assert!(p.grid.distance_squared(q.grid) >= 9.0, "{p:?}, {q:?}");
                assert_ne!((p.grid / 3.0).floor(), (q.grid / 3.0).floor());
            }
        }
    }

    #[test]
    fn open_ground_keeps_the_reviewed_subset_at_the_origin() {
        let map = GameMap::generate(MapKind::Open, 7, 64);
        let tiles: Vec<_> = place(&map, &[], [8; 3])
            .into_iter()
            .map(|p| p.grid.round().as_ivec2())
            .filter(|tile| tile.abs().max_element() <= 10)
            .map(|tile| (tile.x, tile.y))
            .collect();
        assert_eq!(
            tiles,
            [
                (3, -10),
                (-7, -4),
                (8, 3),
                (-7, 4),
                (10, 5),
                (1, 6),
                (6, 10)
            ]
        );
    }
}
