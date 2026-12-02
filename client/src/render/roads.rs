//! Roads on the ground: packed earth set with worn cobbles, wherever the
//! client has worked out there are roads (`MatchInfo::roads`, the same ones
//! the sim walks units along).
//!
//! The texture is painted here at startup, in Rust: a height field of
//! earth, flat stones and gravel, lit from the top of the screen, repeating
//! every [`TEXTURE_TILES`] tiles. It is mapped in grid space like the
//! terrain's, so it runs on across tiles and chunks.
//!
//! The map is split into chunks like the terrain, one mesh each. A mesh is a
//! lattice of points half a tile apart: points inside a road are opaque,
//! points on its edge partly see-through and points a tile out clear, so a
//! road fades into the grass over half a tile. The edge points wander a
//! little, so roads read as worn paths rather than squares. Only the chunks
//! whose roads changed are rebuilt.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::NonSend;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::sprite_render::AlphaMode2d;
use shared::{RoadNetwork, StateHasher};

use super::layers;
use crate::iso::grid_to_screen;
use crate::session::SimSession;

/// Chunk side, in tiles.
const CHUNK: i32 = 32;
/// The road texture repeats every this many tiles along both grid axes.
const TEXTURE_TILES: f32 = 6.0;
/// Side of the road texture, in texels.
const TEXTURE_SIZE: usize = 256;
/// How far a road's edge points wander, in tiles.
const EDGE_WANDER: f32 = 0.16;

/// The road material: the painted texture, blended over the terrain.
#[derive(Resource)]
pub struct RoadArt {
    material: Handle<ColorMaterial>,
}

/// Marker for road chunk meshes, so a match teardown can remove them.
#[derive(Component)]
pub struct RoadChunk;

/// What the road meshes show.
#[derive(Resource, Default)]
pub struct DrawnRoads {
    /// The roads drawn, by digest.
    digest: Option<u64>,
    /// Per chunk: the fingerprint of the roads its mesh was built from, and
    /// the mesh's entity.
    chunks: BTreeMap<(i32, i32), (u64, Entity)>,
}

/// Paint the road texture and make its material.
pub fn setup_road_art(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let side = TEXTURE_SIZE as u32;
    let mut image = Image::new(
        Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        road_texels(TEXTURE_SIZE),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
    let material = materials.add(ColorMaterial {
        texture: Some(images.add(image)),
        alpha_mode: AlphaMode2d::Blend,
        ..default()
    });
    commands.insert_resource(RoadArt { material });
}

/// Rebuild the road meshes of the chunks whose roads changed.
pub fn update_roads(
    mut commands: Commands,
    session: NonSend<SimSession>,
    art: Option<Res<RoadArt>>,
    mut drawn: ResMut<DrawnRoads>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let (Some(info), Some(art)) = (session.info.as_ref(), art) else {
        return;
    };
    let roads = info.roads();
    if drawn.digest == Some(roads.digest()) {
        return;
    }
    drawn.digest = Some(roads.digest());

    let wanted = chunk_prints(roads);
    let gone: Vec<(i32, i32)> = drawn
        .chunks
        .iter()
        .filter(|(chunk, (print, _))| wanted.get(chunk) != Some(print))
        .map(|(chunk, _)| *chunk)
        .collect();
    for chunk in gone {
        if let Some((_, entity)) = drawn.chunks.remove(&chunk) {
            commands.entity(entity).despawn();
        }
    }
    for (chunk, print) in wanted {
        if drawn.chunks.contains_key(&chunk) {
            continue;
        }
        let Some(mesh) = chunk_mesh(roads, chunk) else {
            continue;
        };
        let entity = commands
            .spawn((
                RoadChunk,
                Mesh2d(meshes.add(mesh)),
                MeshMaterial2d(art.material.clone()),
                Transform::from_xyz(0.0, 0.0, layers::ROADS),
            ))
            .id();
        drawn.chunks.insert(chunk, (print, entity));
    }
}

/// Remove the road meshes when a match ends.
pub fn teardown_roads(
    mut commands: Commands,
    mut drawn: ResMut<DrawnRoads>,
    chunks: Query<Entity, With<RoadChunk>>,
) {
    for chunk in &chunks {
        commands.entity(chunk).despawn();
    }
    *drawn = DrawnRoads::default();
}

/// The chunk tile `t` is in, along one axis.
fn chunk_of(t: i32) -> i32 {
    t.div_euclid(CHUNK)
}

/// A fingerprint of the roads each chunk's mesh is built from: those in the
/// chunk and a tile round it, which shape its edges.
fn chunk_prints(roads: &RoadNetwork) -> BTreeMap<(i32, i32), u64> {
    let mut hashers: BTreeMap<(i32, i32), StateHasher> = BTreeMap::new();
    for (x, z) in roads.tiles() {
        let cxs: BTreeSet<i32> = [x - 1, x, x + 1].map(chunk_of).into();
        let czs: BTreeSet<i32> = [z - 1, z, z + 1].map(chunk_of).into();
        for &cz in &czs {
            for &cx in &cxs {
                let h = hashers.entry((cx, cz)).or_default();
                h.i32(x);
                h.i32(z);
            }
        }
    }
    hashers
        .into_iter()
        .map(|(chunk, h)| (chunk, h.finish()))
        .collect()
}

/// Tiles on either side of lattice coordinate `l` (half tiles): the one it
/// is the centre of, or the two it lies between.
fn lattice_tiles(l: i32) -> ([i32; 2], usize) {
    if l.rem_euclid(2) == 0 {
        ([l.div_euclid(2), 0], 1)
    } else {
        ([(l - 1).div_euclid(2), (l + 1).div_euclid(2)], 2)
    }
}

/// How much road covers lattice point (i, j), 0..=1: all of it inside a
/// road, partly on its edge, none a tile out.
fn coverage(roads: &RoadNetwork, i: i32, j: i32) -> f32 {
    let (xs, nx) = lattice_tiles(i);
    let (zs, nz) = lattice_tiles(j);
    let mut road = [[false; 2]; 2];
    let mut count = 0;
    for (a, &z) in zs[..nz].iter().enumerate() {
        for (b, &x) in xs[..nx].iter().enumerate() {
            road[a][b] = roads.is_road(x, z);
            count += usize::from(road[a][b]);
        }
    }
    match (nx * nz, count) {
        (_, 0) => 0.0,
        (n, c) if c == n => 1.0,
        // Between a road tile and open ground.
        (2, _) => 0.55,
        // A corner of four tiles.
        (_, 1) => 0.22,
        (_, 3) => 0.85,
        // Two of four: side by side is a straight edge; corner to corner
        // is a pinch.
        _ if road[0][0] == road[1][1] => 0.42,
        _ => 0.55,
    }
}

/// A road chunk's mesh, or `None` if no road reaches into it.
fn chunk_mesh(roads: &RoadNetwork, (cx, cz): (i32, i32)) -> Option<Mesh> {
    let (x0, z0) = (cx * CHUNK, cz * CHUNK);
    let (x1, z1) = (x0 + CHUNK - 1, z0 + CHUNK - 1);
    // The cells of the lattice this chunk draws: those whose lower corner
    // lies from the chunk's first tile edge up to (not including) its last.
    let owns = |i: i32, j: i32| {
        (2 * x0 - 1..2 * x1 + 1).contains(&i) && (2 * z0 - 1..2 * z1 + 1).contains(&j)
    };
    let mut cells: BTreeSet<(i32, i32)> = BTreeSet::new();
    for (x, z) in roads.tiles() {
        if x < x0 - 1 || x > x1 + 1 || z < z0 - 1 || z > z1 + 1 {
            continue;
        }
        // The cells from a tile out on one side to a tile out on the other.
        for j in 2 * z - 2..2 * z + 2 {
            for i in 2 * x - 2..2 * x + 2 {
                if owns(i, j) {
                    cells.insert((i, j));
                }
            }
        }
    }

    let mut alpha_at: HashMap<(i32, i32), f32> = HashMap::new();
    let mut alpha = |i: i32, j: i32| {
        *alpha_at
            .entry((i, j))
            .or_insert_with(|| edge_alpha(coverage(roads, i, j), i, j))
    };
    let mut index: HashMap<(i32, i32), u32> = HashMap::new();
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    for (i, j) in cells {
        let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
        let alphas = corners.map(|(ci, cj)| alpha(ci, cj));
        if alphas.iter().all(|&a| a <= 0.0) {
            continue;
        }
        let ids = corners.map(|(ci, cj)| {
            *index.entry((ci, cj)).or_insert_with(|| {
                let grid = lattice_point(ci, cj);
                positions.push(grid_to_screen(grid.x, grid.y).extend(0.0).to_array());
                uvs.push((grid / TEXTURE_TILES).to_array());
                colors.push(road_tint(grid, alpha(ci, cj)));
                (positions.len() - 1) as u32
            })
        });
        let [a, b, c, d] = ids;
        indices.extend_from_slice(&[a, b, c, a, c, d]);
    }
    if indices.is_empty() {
        return None;
    }
    let normals = vec![[0.0, 0.0, 1.0]; positions.len()];
    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices)),
    )
}

/// The opacity of a lattice point with road `coverage`: an edge point's
/// wavers, so the edge looks worn.
fn edge_alpha(coverage: f32, i: i32, j: i32) -> f32 {
    if coverage <= 0.0 || coverage >= 1.0 {
        return coverage;
    }
    (coverage + (hash01(i, j, 7) - 0.5) * 0.36).clamp(0.05, 0.95)
}

/// Grid position of lattice point (i, j), wandering a little so that road
/// edges don't run ruler-straight. The same point always wanders the same
/// way, so neighbouring chunks meet.
fn lattice_point(i: i32, j: i32) -> Vec2 {
    let wander = Vec2::new(hash01(i, j, 1) - 0.5, hash01(i, j, 2) - 0.5) * 2.0 * EDGE_WANDER;
    Vec2::new(i as f32, j as f32) * 0.5 + wander
}

/// Vertex colour: broad patches of lighter and darker, drier and damper
/// earth, so the texture's repeat doesn't show; a little darker toward the
/// edge, where earth gives way to grass.
fn road_tint(grid: Vec2, alpha: f32) -> [f32; 4] {
    let broad = smooth_noise(grid.x / 17.0, grid.y / 17.0, 21);
    let fine = smooth_noise(grid.x / 5.0, grid.y / 5.0, 22);
    let damp = smooth_noise(grid.x / 23.0, grid.y / 23.0, 23);
    let light = (0.86 + 0.2 * (0.7 * broad + 0.3 * fine)) * (0.88 + 0.12 * alpha);
    let warm = 0.08 * (damp - 0.5);
    [
        light * (1.0 + warm),
        light,
        light * (1.0 - warm * 1.5),
        alpha,
    ]
}

/// A hash of (x, z) and `seed`, in [0, 1).
fn hash01(x: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (z as u32).wrapping_mul(0xd816_3841)
        ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0xffff) as f32 / 65536.0
}

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Smooth value noise in [0, 1].
fn smooth_noise(x: f32, z: f32, seed: u32) -> f32 {
    wrapped_noise(x, z, i32::MAX, seed)
}

/// Smooth value noise in [0, 1] that repeats every `period` lattice cells.
fn wrapped_noise(x: f32, z: f32, period: i32, seed: u32) -> f32 {
    let (x0, z0) = (x.floor(), z.floor());
    let (tx, tz) = (smoothstep(x - x0), smoothstep(z - z0));
    let (x0, z0) = (x0 as i32, z0 as i32);
    let corner = |dx: i32, dz: i32| {
        hash01(
            (x0 + dx).rem_euclid(period),
            (z0 + dz).rem_euclid(period),
            seed,
        )
    };
    let top = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * tx;
    let bottom = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * tx;
    top + (bottom - top) * tz
}

/// Fractal noise in about [0, 1] that repeats across a texture of `size`
/// texels, from `cells` lattice cells across up, an octave at a time.
fn fractal(u: f32, v: f32, size: usize, cells: i32, octaves: u32, seed: u32) -> f32 {
    let mut total = 0.0;
    let mut weight = 0.0;
    let mut amplitude = 1.0;
    let mut cells = cells;
    for octave in 0..octaves {
        let scale = cells as f32 / size as f32;
        total += amplitude * wrapped_noise(u * scale, v * scale, cells, seed + octave);
        weight += amplitude;
        amplitude *= 0.5;
        cells *= 2;
    }
    total / weight
}

/// The nearest feature point of a jittered grid of `cells` cells across a
/// texture of `size` texels, wrapping round: (distance in cells, the
/// distance to the second nearest, and the cell the nearest is in).
fn features(u: f32, v: f32, size: usize, cells: i32, seed: u32) -> (f32, f32, (i32, i32)) {
    let scale = cells as f32 / size as f32;
    let (gx, gz) = (u * scale, v * scale);
    let (cx, cz) = (gx.floor() as i32, gz.floor() as i32);
    let mut nearest = (f32::MAX, f32::MAX, (0, 0));
    for dz in -1..=1 {
        for dx in -1..=1 {
            let (x, z) = (cx + dx, cz + dz);
            let cell = (x.rem_euclid(cells), z.rem_euclid(cells));
            let px = x as f32 + 0.05 + 0.9 * hash01(cell.0, cell.1, seed);
            let pz = z as f32 + 0.05 + 0.9 * hash01(cell.0, cell.1, seed + 1);
            let d = ((px - gx).powi(2) + (pz - gz).powi(2)).sqrt();
            if d < nearest.0 {
                nearest = (d, nearest.0, cell);
            } else if d < nearest.1 {
                nearest.1 = d;
            }
        }
    }
    nearest
}

/// The road texture, `size` texels square, as sRGB bytes: packed earth with
/// flat stones set into it where the road is well made, gravel, and the
/// dust over it all, lit from the top of the screen.
///
/// Texture u runs along grid x and v along grid z, and the top of the
/// screen is grid (+x, +z), so the light comes from (+u, +v).
fn road_texels(size: usize) -> Vec<u8> {
    let mut height = vec![0.0f32; size * size];
    let mut albedo = vec![[0.0f32; 3]; size * size];
    let mut hollow = vec![0.0f32; size * size];
    for v in 0..size {
        for u in 0..size {
            let (fu, fv) = (u as f32 + 0.5, v as f32 + 0.5);
            let earth = fractal(fu, fv, size, 8, 5, 31);
            let grain = hash01(u as i32, v as i32, 41);
            // Where the road is cobbled and where it is bare earth.
            let paved = smoothstep((fractal(fu, fv, size, 4, 3, 51) - 0.38) / 0.24);
            let dust = fractal(fu, fv, size, 16, 3, 61);

            // Packed earth: brown-grey, lighter where it is worn dry and
            // darker in damp hollows.
            let dark = [0.38, 0.31, 0.24];
            let light = [0.64, 0.56, 0.44];
            let t = (0.2 + 0.8 * earth + 0.05 * (grain - 0.5)).clamp(0.0, 1.0);
            let damp = 0.9 + 0.1 * fractal(fu, fv, size, 16, 2, 65);
            let mut colour: [f32; 3] =
                std::array::from_fn(|c| (dark[c] + (light[c] - dark[c]) * t) * damp);
            let mut h = 0.3 * earth;
            let mut shade = 1.0;

            // Flat stones set into the earth: irregular, worn smooth, and
            // dusty where the road is busiest.
            let (d1, d2, cell) = features(fu, fv, size, 14, 71);
            if hash01(cell.0, cell.1, 73) < 0.12 + 0.55 * paved {
                let wobble = (fractal(fu, fv, size, 32, 2, 91) - 0.5) * 0.2;
                let radius = 0.42 + 0.2 * hash01(cell.0, cell.1, 75);
                // F2 - F1 keeps neighbouring stones apart by a joint.
                let edge = (d2 - d1).min(radius - (d1 + wobble));
                if edge > 0.05 {
                    let inside = smoothstep((edge - 0.05) / 0.1);
                    let tone = 0.8 + 0.3 * hash01(cell.0, cell.1, 77);
                    let warm = 0.08 * (hash01(cell.0, cell.1, 79) - 0.5);
                    let stone = [
                        0.55 * tone * (1.0 + warm),
                        0.52 * tone,
                        0.47 * tone * (1.0 - warm),
                    ];
                    let over = 0.25 + 0.45 * dust;
                    for c in 0..3 {
                        let s = stone[c] + (colour[c] - stone[c]) * over;
                        colour[c] += (s - colour[c]) * inside;
                    }
                    h += 0.22 * smoothstep(edge / 0.15);
                } else {
                    // The joint between stones, or the earth at a stone's
                    // foot: in shadow.
                    shade *= 0.86 + 0.14 * (edge.max(0.0) / 0.05);
                }
            }

            // Gravel: small grey pebbles, thicker on bare earth.
            let (p1, _, pebble) = features(fu, fv, size, 48, 81);
            if hash01(pebble.0, pebble.1, 83) < 0.3 - 0.15 * paved {
                let r = 0.18 + 0.12 * hash01(pebble.0, pebble.1, 85);
                if p1 < r {
                    let lift = smoothstep((r - p1) / r * 2.0);
                    let tone = 0.45 + 0.25 * hash01(pebble.0, pebble.1, 87);
                    for c in colour.iter_mut() {
                        *c += (tone - *c) * 0.55 * lift;
                    }
                    h += 0.08 * lift;
                }
            }

            let i = v * size + u;
            height[i] = h;
            albedo[i] = colour;
            hollow[i] = shade;
        }
    }

    // Light it: slopes facing the top of the screen catch the light.
    let at = |u: i32, v: i32| {
        let (u, v) = (
            u.rem_euclid(size as i32) as usize,
            v.rem_euclid(size as i32) as usize,
        );
        height[v * size + u]
    };
    let light = Vec3::new(0.5, 0.5, 0.7).normalize();
    let mut texels = Vec::with_capacity(size * size * 4);
    for v in 0..size as i32 {
        for u in 0..size as i32 {
            let du = (at(u + 1, v) - at(u - 1, v)) * 2.0;
            let dv = (at(u, v + 1) - at(u, v - 1)) * 2.0;
            let normal = Vec3::new(-du, -dv, 1.0).normalize();
            let lit = (1.0 + 0.8 * (normal.dot(light) - light.z)).clamp(0.6, 1.3);
            let i = v as usize * size + u as usize;
            for c in 0..3 {
                let value = albedo[i][c] * lit * hollow[i];
                texels.push((value.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
            texels.push(255);
        }
    }
    texels
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(tiles: impl IntoIterator<Item = (i32, i32)>) -> RoadNetwork {
        RoadNetwork::from_tiles(200, tiles)
    }

    #[test]
    fn roads_are_opaque_inside_and_fade_out_over_half_a_tile() {
        let roads = line((0..10).map(|x| (x, 0)));
        // A tile's centre, and the edge between two road tiles.
        assert_eq!(coverage(&roads, 4, 0), 1.0);
        assert_eq!(coverage(&roads, 5, 0), 1.0);
        // The road's side, and a tile out.
        assert_eq!(coverage(&roads, 4, 1), 0.55);
        assert_eq!(coverage(&roads, 4, 2), 0.0);
        // Its end: a corner of one road tile.
        assert_eq!(coverage(&roads, -1, 1), 0.22);
        // An inside corner is nearly covered.
        let bend = line([(0, 0), (1, 0), (1, 1)]);
        assert_eq!(coverage(&bend, 1, 1), 0.85);
    }

    #[test]
    fn edges_waver_but_insides_stay_solid() {
        for (i, j) in [(0, 0), (3, 7), (-5, 2)] {
            assert_eq!(edge_alpha(1.0, i, j), 1.0);
            assert_eq!(edge_alpha(0.0, i, j), 0.0);
            let a = edge_alpha(0.55, i, j);
            assert!((0.05..=0.95).contains(&a), "{a}");
            assert_eq!(a, edge_alpha(0.55, i, j));
        }
    }

    #[test]
    fn a_chunk_mesh_covers_only_its_roads() {
        let roads = line((0..5).map(|x| (x, 0)));
        assert!(chunk_mesh(&roads, (5, 5)).is_none());
        let mesh = chunk_mesh(&roads, (0, 0)).expect("roads in the first chunk");
        let count = mesh.count_vertices();
        // Five tiles and their edges, a tile round: about 12 x 4 points.
        assert!((20..=60).contains(&count), "{count}");
        // A road along the chunk's edge reaches into the next chunk too.
        let edge = line([(-1, 5), (0, 5)]);
        assert!(chunk_mesh(&edge, (-1, 0)).is_some());
        assert!(chunk_mesh(&edge, (0, 0)).is_some());
    }

    #[test]
    fn only_chunks_whose_roads_changed_are_rebuilt() {
        let a = line((0..5).map(|x| (x, 0)).chain([(100, 100)]));
        let b = line((0..5).map(|x| (x, 0)).chain([(101, 100)]));
        let (pa, pb) = (chunk_prints(&a), chunk_prints(&b));
        // The far road moved within its chunk; the near one didn't.
        assert_eq!(pa[&(0, 0)], pb[&(0, 0)]);
        assert_ne!(pa[&(3, 3)], pb[&(3, 3)]);
        // A road on a chunk's edge shapes the chunk beside it as well.
        assert!(pa.contains_key(&(-1, 0)) && pa.contains_key(&(-1, -1)));
    }

    #[test]
    fn the_texture_is_earthy_and_tiles_seamlessly() {
        let size = 64;
        let texels = road_texels(size);
        assert_eq!(texels.len(), size * size * 4);
        let pixel = |u: usize, v: usize| {
            let i = (v * size + u) * 4;
            [texels[i], texels[i + 1], texels[i + 2]].map(f32::from)
        };
        // Brown-grey on average: red over green over blue, nothing garish.
        let mut mean = [0.0f32; 3];
        for v in 0..size {
            for u in 0..size {
                let p = pixel(u, v);
                for c in 0..3 {
                    mean[c] += p[c] / (size * size) as f32;
                }
            }
        }
        assert!(mean[0] >= mean[1] && mean[1] >= mean[2], "{mean:?}");
        assert!((70.0..190.0).contains(&mean[1]), "{mean:?}");
        assert!(mean[0] - mean[2] < 60.0, "{mean:?}");
        // The repeating noise wraps: the last column leads into the first
        // about as smoothly as any two neighbouring columns do.
        let step = |a: usize, b: usize| -> f32 {
            (0..size)
                .map(|v| {
                    let (p, q) = (pixel(a, v), pixel(b, v));
                    (0..3).map(|c| (p[c] - q[c]).abs()).sum::<f32>()
                })
                .sum::<f32>()
                / size as f32
        };
        let seam = step(size - 1, 0);
        let typical = (1..size).map(|u| step(u - 1, u)).sum::<f32>() / (size - 1) as f32;
        assert!(seam < typical * 2.0, "seam {seam} against {typical}");
    }
}
