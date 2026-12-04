//! Roads on the ground: packed earth set with worn cobbles, wherever the
//! client has worked out there are roads (`MatchInfo::roads`, the same ones
//! the sim walks units along).
//!
//! The texture is painted here at startup, in Rust: a height field of
//! earth, flat stones and gravel, lit from the top of the screen, repeating
//! every [`TEXTURE_TILES`] tiles. It is mapped in grid space like the
//! terrain's, so it runs on across tiles and chunks.
//!
//! A road is drawn narrower than the tiles it runs over ([`ROAD_WIDTH`]),
//! with a clear edge ([`RoadShape`]): a band along the lines joining the
//! middles of neighbouring road tiles, and beside a building, along a line
//! just under half a road's width from its wall, so the road meets the wall
//! with no grass between. The map is
//! split into chunks like the terrain, one mesh each: a lattice of points a
//! quarter of a tile apart, each carrying its signed distance to the road's
//! edge, which `road.wgsl` cuts sharply per pixel and lines in a darker
//! shoulder. Only the chunks whose roads (or buildings) changed are rebuilt.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::NonSend;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin};
use shared::{RoadNetwork, StateHasher};

use super::layers;
use crate::iso::grid_to_screen;
use crate::session::{BuildingWalls, SimSession};

/// Chunk side, in tiles.
const CHUNK: i32 = 32;
/// The road texture repeats every this many tiles along both grid axes.
const TEXTURE_TILES: f32 = 6.0;
/// Side of the road texture, in texels.
const TEXTURE_SIZE: usize = 256;
/// How wide a road is drawn, in tiles: a track across the grass, not a row
/// of paved squares. Units still walk the whole road tile.
pub const ROAD_WIDTH: f32 = 0.75;
/// Lattice points per tile, along each axis.
const STEPS: i32 = 4;
/// How far either way the signed distance a vertex carries reaches, in
/// tiles.
const SIGNED_RANGE: f32 = 1.0;
/// How far past a road's edge its mesh reaches, for the line along it.
const MARGIN: f32 = 0.12;
/// How far a road's edge wavers either way, in tiles: enough that it isn't
/// ruler-straight, not enough to blur it.
const EDGE_WAVER: f32 = 0.025;
/// How far a road ringing a building runs in under its wall, in tiles,
/// where the building's sprite covers it, so no grass shows along the wall.
const UNDER_WALL: f32 = 0.06;

/// The look `road.wgsl` gives a road: (signed range in tiles, the width of
/// the darker shoulder inside its edge in tiles, how much darker the
/// shoulder is, how strong the dark line just outside the edge is).
const LOOK: Vec4 = Vec4::new(SIGNED_RANGE, 0.07, 0.3, 0.55);

/// A road's material: the painted texture, cut to the road's shape.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct RoadMaterial {
    #[uniform(0)]
    look: Vec4,
    #[texture(1)]
    #[sampler(2)]
    texture: Handle<Image>,
}

impl Material2d for RoadMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/road.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

/// Registers the road material.
pub struct RoadMaterialPlugin;

impl Plugin for RoadMaterialPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<RoadMaterial>::default());
    }
}

/// The road material in use.
#[derive(Resource)]
pub struct RoadArt {
    material: Handle<RoadMaterial>,
}

/// Marker for road chunk meshes, so a match teardown can remove them.
#[derive(Component)]
pub struct RoadChunk;

/// What the road meshes show.
#[derive(Resource, Default)]
pub struct DrawnRoads {
    /// The roads and buildings drawn, by digest.
    digest: Option<(u64, u64)>,
    /// Per chunk: the fingerprint of the roads its mesh was built from, and
    /// the mesh's entity.
    chunks: BTreeMap<(i32, i32), (u64, Entity)>,
}

/// Paint the road texture and make its material.
pub fn setup_road_art(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<RoadMaterial>>,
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
    let material = materials.add(RoadMaterial {
        look: LOOK,
        texture: images.add(image),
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
    let digest = (roads.digest(), info.buildings_digest());
    if drawn.digest == Some(digest) {
        return;
    }
    drawn.digest = Some(digest);
    let buildings = info.buildings();

    let (map, nodes) = (info.map(), info.node_tiles());
    let blocked = |x: i32, z: i32| !map.is_land(x as f32, z as f32) || nodes.contains(&(x, z));
    let shape = RoadShape::new(roads, buildings, blocked);
    let wanted = chunk_prints(&shape);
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
        let Some(mesh) = chunk_mesh(&shape, chunk) else {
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

/// A fingerprint of what each chunk's mesh is built from: the road tiles in
/// it and two tiles round it, and which of them are joined, which shape its
/// edges, the building tiles
/// beside them, which the roads hug, and the alleys paved between
/// buildings.
fn chunk_prints(shape: &RoadShape) -> BTreeMap<(i32, i32), u64> {
    let (roads, buildings) = (shape.roads, shape.buildings);
    let mut hashers: BTreeMap<(i32, i32), StateHasher> = BTreeMap::new();
    // Something at tile (x, z), described by `what`, shapes the chunks
    // within two tiles of it.
    let add = |x: i32, z: i32, what: [u64; 3], hashers: &mut BTreeMap<(i32, i32), StateHasher>| {
        let cxs: BTreeSet<i32> = [x - 2, x, x + 2].map(chunk_of).into();
        let czs: BTreeSet<i32> = [z - 2, z, z + 2].map(chunk_of).into();
        for &cz in &czs {
            for &cx in &cxs {
                let h = hashers.entry((cx, cz)).or_default();
                h.i32(x);
                h.i32(z);
                what.iter().for_each(|&v| h.u64(v));
            }
        }
    };
    for (x, z) in roads.tiles() {
        let links = u64::from(roads.joined(x, z, true)) | u64::from(roads.joined(x, z, false)) << 1;
        add(x, z, [0, links, 0], &mut hashers);
    }
    // Only chunks with roads are drawn; a building counts where it does,
    // its walls and whether it is finished as well as where it stands.
    for (&(x, z), walls) in buildings {
        let near_road = (-2..=2).any(|dz| (-2..=2).any(|dx| roads.is_road(x + dx, z + dz)));
        if near_road {
            let what = [
                1,
                u64::from(walls.x.to_bits()) << 32 | u64::from(walls.z.to_bits()),
                u64::from(walls.half.to_bits()) << 1 | u64::from(walls.finished),
            ];
            add(x, z, what, &mut hashers);
        }
    }
    // And each alley, wherever it reaches (it may have no road tile in it
    // at all).
    for &(centre, half) in &shape.alleys {
        let what = [
            2,
            u64::from(centre.x.to_bits()) << 32 | u64::from(centre.y.to_bits()),
            u64::from(half.x.to_bits()) << 32 | u64::from(half.y.to_bits()),
        ];
        for (x, z) in alley_tiles(centre, half) {
            add(x, z, what, &mut hashers);
        }
    }
    hashers
        .into_iter()
        .map(|(chunk, h)| (chunk, h.finish()))
        .collect()
}

/// Every tile a building stands on, even in part, with that building's
/// walls (`MatchInfo::buildings`).
pub type Buildings = BTreeMap<(i32, i32), BuildingWalls>;

/// The widest gap between two finished buildings' facing walls that is
/// paved from wall to wall, in tiles: an alley between them, whether or not
/// a whole road tile fits in it (buildings stand on half tiles, so two can
/// be a tile apart with no free tile between them).
const ALLEY: f32 = 2.0;

/// Signed distance from `p` to the box centred on `centre` with half sides
/// `half`: negative inside.
fn box_distance(p: Vec2, centre: Vec2, half: Vec2) -> f32 {
    let d = (p - centre).abs() - half;
    d.max(Vec2::ZERO).length() + d.x.max(d.y).min(0.0)
}

/// Distance from `p` to the segment from `a` to `b`.
fn segment_distance(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// Where the road's line crosses a road tile ([`RoadShape::anchor`]).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Anchor {
    at: Vec2,
    /// In an inside corner between two walls, where the walls meet: the
    /// road is paved from there out to `at`.
    corner: Option<Vec2>,
}

/// Whether `p` lies inside the convex quad `q` (its corners in order, either
/// way round).
fn inside_quad(p: Vec2, q: [Vec2; 4]) -> bool {
    let sides = (0..4).map(|i| {
        let (a, b) = (q[i], q[(i + 1) % 4]);
        (b - a).perp_dot(p - a)
    });
    let (mut pos, mut neg) = (false, false);
    for side in sides {
        pos |= side > 0.0;
        neg |= side < 0.0;
    }
    !(pos && neg)
}

/// The shape roads are drawn in: within half a road's width of the lines
/// joining the lines' points on neighbouring road tiles the network joins
/// ([`RoadNetwork::joined`]: two rings that only lie side by side are not), and
/// a block of four road tiles joined all round is filled between them. A road tile's point is its middle,
/// or beside a building just under half a road's width from the building's
/// wall, so a ring of road runs right along the wall; in the inside corner
/// where two walls meet, that far from both, so the road turns the corner
/// square and is paved right into it. The ground between two finished
/// buildings whose walls face each other at most [`ALLEY`] apart is paved
/// from one wall to the other.
pub struct RoadShape<'a> {
    pub roads: &'a RoadNetwork,
    pub buildings: &'a Buildings,
    /// Each alley, as its box's centre and half sides.
    alleys: Vec<(Vec2, Vec2)>,
}

/// The alleys between buildings `a` and `b`: where a wall of `a` faces a
/// wall of `b` across a gap of at most [`ALLEY`], with some length of wall
/// facing, the box between them (centre and half sides), reaching just
/// under each wall.
fn alleys_between(a: &BuildingWalls, b: &BuildingWalls) -> impl Iterator<Item = (Vec2, Vec2)> {
    let (a, b) = (*a, *b);
    [0, 1].into_iter().filter_map(move |axis| {
        // Along x, then along z: a's far wall facing b's near one.
        let (ac, bc) = if axis == 0 {
            (Vec2::new(a.x, a.z), Vec2::new(b.x, b.z))
        } else {
            (Vec2::new(a.z, a.x), Vec2::new(b.z, b.x))
        };
        let (from, to) = (ac.x + a.half, bc.x - b.half);
        let gap = to - from;
        let (lo, hi) = (
            (ac.y - a.half).max(bc.y - b.half),
            (ac.y + a.half).min(bc.y + b.half),
        );
        if gap <= 0.0 || gap > ALLEY || hi <= lo {
            return None;
        }
        let centre = Vec2::new((from + to) / 2.0, (lo + hi) / 2.0);
        let half = Vec2::new(gap / 2.0 + UNDER_WALL, (hi - lo) / 2.0);
        Some(if axis == 0 {
            (centre, half)
        } else {
            (centre.yx(), half.yx())
        })
    })
}

/// The tiles the box centred on `centre` with half sides `half` reaches
/// into.
fn alley_tiles(centre: Vec2, half: Vec2) -> impl Iterator<Item = (i32, i32)> {
    let (lo, hi) = (centre - half, centre + half);
    (lo.y.round() as i32..=hi.y.round() as i32)
        .flat_map(move |z| (lo.x.round() as i32..=hi.x.round() as i32).map(move |x| (x, z)))
}

impl<'a> RoadShape<'a> {
    /// The roads, and the alleys between the finished `buildings`, but none
    /// across a `blocked` tile (water, a tree, a peak): ground is paved
    /// between two buildings only where it is open ground all the way.
    pub fn new(
        roads: &'a RoadNetwork,
        buildings: &'a Buildings,
        blocked: impl Fn(i32, i32) -> bool,
    ) -> Self {
        let mut finished: Vec<BuildingWalls> = Vec::new();
        for walls in buildings.values() {
            if walls.finished && !finished.contains(walls) {
                finished.push(*walls);
            }
        }
        let alleys = finished
            .iter()
            .flat_map(|a| finished.iter().flat_map(move |b| alleys_between(a, b)))
            .filter(|&(centre, half)| {
                // The gap itself, not the strip just under each wall.
                let inner = (half - Vec2::splat(UNDER_WALL + 0.01)).max(Vec2::ZERO);
                !alley_tiles(centre, inner).any(|(x, z)| blocked(x, z))
            })
            .collect();
        Self {
            roads,
            buildings,
            alleys,
        }
    }

    /// The building on tile (x, z), if any: its centre and half side.
    fn building(&self, x: i32, z: i32) -> Option<(Vec2, f32)> {
        self.buildings
            .get(&(x, z))
            .map(|walls| (Vec2::new(walls.x, walls.z), walls.half))
    }

    /// Signed distance from `p` to the alleys between the finished
    /// buildings: negative in one.
    fn alley_distance(&self, p: Vec2) -> f32 {
        let mut best = f32::MAX;
        for &(centre, half) in &self.alleys {
            // Only those near enough to matter: further than a tile, a
            // road's edge is never in question.
            let off = (p - centre).abs() - half;
            if off.x > 1.0 || off.y > 1.0 {
                continue;
            }
            best = best.min(box_distance(p, centre, half));
        }
        best
    }

    /// Where the road's line crosses road tile (x, z): its middle, or beside
    /// a building, just under half a road's width out from the nearest
    /// wall. With a wall straight across on each axis (the inside corner of
    /// an L of buildings), that far out from both, so the runs along the two
    /// walls meet square rather than cutting across.
    fn anchor(&self, x: i32, z: i32) -> Anchor {
        let centre = Vec2::new(x as f32, z as f32);
        let out = ROAD_WIDTH / 2.0 - UNDER_WALL;
        let mut nearest: Option<(f32, Vec2)> = None;
        // The nearest wall straight across on x and on z (the tile's middle
        // within the wall's span): its distance and where it is.
        let mut across: [Option<(f32, f32)>; 2] = [None, None];
        for dz in -1..=1 {
            for dx in -1..=1 {
                let Some((c, half)) = self.building(x + dx, z + dz) else {
                    continue;
                };
                let q = centre.clamp(c - Vec2::splat(half), c + Vec2::splat(half));
                let d = centre.distance(q);
                if nearest.is_none_or(|(best, _)| d < best) {
                    nearest = Some((d, q));
                }
                let off = centre - q;
                let axis = match (off.x.abs() > 1e-4, off.y.abs() > 1e-4) {
                    (true, false) => 0,
                    (false, true) => 1,
                    _ => continue,
                };
                if across[axis].is_none_or(|(best, _)| d < best) {
                    across[axis] = Some((d, q[axis]));
                }
            }
        }
        if let [Some((_, wall_x)), Some((_, wall_z))] = across {
            let corner = Vec2::new(wall_x, wall_z);
            let side = (centre - corner).signum();
            return Anchor {
                at: corner + side * out,
                corner: Some(corner),
            };
        }
        let at = match nearest {
            Some((d, q)) if d > 1e-4 => q + (centre - q) / d * out,
            _ => centre,
        };
        Anchor { at, corner: None }
    }

    /// Signed distance from grid point `p` to the road's edge, in tiles:
    /// negative on the road.
    fn distance(&self, p: Vec2, anchors: &mut HashMap<(i32, i32), Anchor>) -> f32 {
        let half = ROAD_WIDTH / 2.0;
        let (tx, tz) = (p.x.round() as i32, p.y.round() as i32);
        let mut anchor_of =
            |x: i32, z: i32| *anchors.entry((x, z)).or_insert_with(|| self.anchor(x, z));
        let mut best = f32::MAX;
        for z in tz - 2..=tz + 2 {
            for x in tx - 2..=tx + 2 {
                if !self.roads.is_road(x, z) {
                    continue;
                }
                let here = anchor_of(x, z);
                let a = here.at;
                best = best.min(p.distance(a) - half);
                if let Some(corner) = here.corner {
                    // Into the corner: from just under both walls out to the
                    // line's point.
                    let reach = (a - corner).abs() / 2.0;
                    let centre = (a + corner) / 2.0;
                    best = best.min(box_distance(p, centre, reach + Vec2::splat(UNDER_WALL)));
                }
                // Only tiles the network joins: two rings that merely lie
                // side by side stay two roads.
                let east = self.roads.joined(x, z, true);
                let north = self.roads.joined(x, z, false);
                if east {
                    best = best.min(segment_distance(p, a, anchor_of(x + 1, z).at) - half);
                }
                if north {
                    best = best.min(segment_distance(p, a, anchor_of(x, z + 1).at) - half);
                }
                if east
                    && north
                    && self.roads.joined(x + 1, z, false)
                    && self.roads.joined(x, z + 1, true)
                {
                    let quad = [
                        a,
                        anchor_of(x + 1, z).at,
                        anchor_of(x + 1, z + 1).at,
                        anchor_of(x, z + 1).at,
                    ];
                    if inside_quad(p, quad) {
                        best = best.min(-half);
                    }
                }
            }
        }
        best.min(self.alley_distance(p))
    }
}

/// A road chunk's mesh, or `None` if no road reaches into it.
fn chunk_mesh(shape: &RoadShape, (cx, cz): (i32, i32)) -> Option<Mesh> {
    let (x0, z0) = (cx * CHUNK, cz * CHUNK);
    let (x1, z1) = (x0 + CHUNK - 1, z0 + CHUNK - 1);
    // Lattice point (i, j) is grid (i, j) / STEPS. The chunk owns the cells
    // whose lower corner lies from its first tile's lower edge up to (not
    // including) its last tile's upper edge.
    let half_tile = STEPS / 2;
    let (i0, i1) = (x0 * STEPS - half_tile, (x1 + 1) * STEPS - half_tile);
    let (j0, j1) = (z0 * STEPS - half_tile, (z1 + 1) * STEPS - half_tile);
    let mut cells: BTreeSet<(i32, i32)> = BTreeSet::new();
    for (x, z) in shape.roads.tiles() {
        if x < x0 - 1 || x > x1 + 1 || z < z0 - 1 || z > z1 + 1 {
            continue;
        }
        // A road reaches at most a little past its own tile.
        for j in (z - 1) * STEPS..(z + 1) * STEPS {
            for i in (x - 1) * STEPS..(x + 1) * STEPS {
                if (i0..i1).contains(&i) && (j0..j1).contains(&j) {
                    cells.insert((i, j));
                }
            }
        }
    }
    // And the alleys, which may have no road tile in them: the whole box,
    // and a cell past it for its edge.
    let steps = STEPS as f32;
    for &(centre, half) in &shape.alleys {
        let (lo, hi) = ((centre - half) * steps, (centre + half) * steps);
        for j in (lo.y.floor() as i32 - 1)..=(hi.y.ceil() as i32) {
            for i in (lo.x.floor() as i32 - 1)..=(hi.x.ceil() as i32) {
                if (i0..i1).contains(&i) && (j0..j1).contains(&j) {
                    cells.insert((i, j));
                }
            }
        }
    }

    let mut anchors = HashMap::new();
    let mut inside_at: HashMap<(i32, i32), f32> = HashMap::new();
    let mut inside = |i: i32, j: i32| {
        *inside_at.entry((i, j)).or_insert_with(|| {
            let p = Vec2::new(i as f32, j as f32) / STEPS as f32;
            let waver = (smooth_noise(p.x * 2.3, p.y * 2.3, 9) - 0.5) * 2.0 * EDGE_WAVER;
            -shape.distance(p, &mut anchors) + waver
        })
    };
    let mut index: HashMap<(i32, i32), u32> = HashMap::new();
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    for (i, j) in cells {
        let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
        let depth = corners.map(|(ci, cj)| inside(ci, cj));
        if depth.iter().all(|&d| d < -MARGIN) {
            continue;
        }
        let ids = corners.map(|(ci, cj)| {
            *index.entry((ci, cj)).or_insert_with(|| {
                let grid = Vec2::new(ci as f32, cj as f32) / STEPS as f32;
                positions.push(grid_to_screen(grid.x, grid.y).extend(0.0).to_array());
                uvs.push((grid / TEXTURE_TILES).to_array());
                let [r, g, b] = road_tint(grid);
                colors.push([r, g, b, encode(inside(ci, cj))]);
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

/// How far inside a road's edge a point is (tiles, negative outside), as
/// the vertex alpha `road.wgsl` reads back.
fn encode(inside: f32) -> f32 {
    (0.5 + inside / (2.0 * SIGNED_RANGE)).clamp(0.0, 1.0)
}

/// Vertex colour: broad patches of lighter and darker, drier and damper
/// earth, so the texture's repeat doesn't show.
fn road_tint(grid: Vec2) -> [f32; 3] {
    let broad = smooth_noise(grid.x / 17.0, grid.y / 17.0, 21);
    let fine = smooth_noise(grid.x / 5.0, grid.y / 5.0, 22);
    let damp = smooth_noise(grid.x / 23.0, grid.y / 23.0, 23);
    let light = 0.88 + 0.2 * (0.7 * broad + 0.3 * fine);
    let warm = 0.08 * (damp - 0.5);
    [light * (1.0 + warm), light, light * (1.0 - warm * 1.5)]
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
    use bevy::mesh::VertexAttributeValues;

    fn line(tiles: impl IntoIterator<Item = (i32, i32)>) -> RoadNetwork {
        RoadNetwork::from_tiles(200, tiles)
    }

    fn distance(shape: &RoadShape, x: f32, z: f32) -> f32 {
        shape.distance(Vec2::new(x, z), &mut HashMap::new())
    }

    /// The tiles a building of `size` centred on (x, z) stands on.
    fn building(size: u32, x: f32, z: f32) -> Buildings {
        let walls = BuildingWalls {
            x,
            z,
            half: size as f32 / 2.0,
            finished: true,
        };
        shared::footprint_tiles(size, x, z)
            .map(|tile| (tile, walls))
            .collect()
    }

    /// Its ring: the tiles touching it.
    fn ring_of(buildings: &Buildings) -> RoadNetwork {
        let near: BTreeSet<(i32, i32)> = buildings
            .keys()
            .flat_map(|&(x, z)| {
                (-1..=1).flat_map(move |dz| (-1..=1).map(move |dx| (x + dx, z + dz)))
            })
            .filter(|tile| !buildings.contains_key(tile))
            .collect();
        line(near)
    }

    #[test]
    fn a_road_is_three_quarters_of_a_tile_wide_with_round_ends() {
        let roads = line((0..10).map(|x| (x, 0)));
        let none = Buildings::new();
        let shape = RoadShape::new(&roads, &none, |_, _| false);
        // Along the middle of the road, deep inside; its edges three eighths
        // of a tile to either side.
        assert!((distance(&shape, 4.5, 0.0) + 0.375).abs() < 1e-5);
        assert!(distance(&shape, 4.5, 0.37) < 0.0);
        assert!(distance(&shape, 4.5, 0.38) > 0.0);
        assert!(distance(&shape, 4.5, -0.4) > 0.0);
        // Its end is round, three eighths of a tile past the last tile's
        // middle.
        assert!(distance(&shape, 9.37, 0.0) < 0.0);
        assert!(distance(&shape, 9.3, 0.3) > 0.0);
        assert!(distance(&shape, 9.4, 0.0) > 0.0);
    }

    #[test]
    fn a_ring_road_hugs_the_buildings_wall() {
        // A barracks (3 tiles) whose walls lie on tile edges, and a town
        // center (4 tiles) whose walls cross the middle of tiles: either
        // way the ring runs from the wall to most of a tile out.
        for (size, wall) in [(3, -1.5), (4, -2.0)] {
            let buildings = building(size, 0.0, 0.0);
            let ring = ring_of(&buildings);
            let shape = RoadShape::new(&ring, &buildings, |_, _| false);
            for out in [0.0, 0.05, 0.2, 0.4, 0.6, 0.65] {
                assert!(distance(&shape, 0.0, wall - out) < 0.0, "{size}: {out}");
            }
            assert!(distance(&shape, 0.0, wall - 0.75) > 0.0, "{size}");
            // Round the corner too.
            assert!(distance(&shape, wall - 0.15, wall - 0.15) < 0.0, "{size}");
            // Not out in the middle of the building.
            assert!(distance(&shape, 0.0, 0.0) > 0.0, "{size}");
        }
    }

    #[test]
    fn a_road_turns_an_inside_corner_square() {
        // Three farms (3 tiles) in an L, touching, their walls on tile edges
        // or across the middle of tiles: the inside corner, where the walls
        // meet at (c, c), has road along both walls and right into the
        // corner, and the road's outer edge turns square there too rather
        // than cutting across.
        for offset in [0.0, 0.5] {
            let mut buildings = building(3, offset, offset);
            buildings.extend(building(3, 3.0 + offset, offset));
            buildings.extend(building(3, offset, 3.0 + offset));
            let ring = ring_of(&buildings);
            let shape = RoadShape::new(&ring, &buildings, |_, _| false);
            let c = 1.5 + offset;
            let road = |dx: f32, dz: f32| distance(&shape, c + dx, c + dz) < 0.0;
            // Along each wall, from the wall to most of a tile out, all the
            // way into the corner.
            for along in [0.02, 0.3, 0.6, 1.0, 2.0] {
                for out in [0.02, 0.3, 0.6] {
                    assert!(road(along, out), "{offset}: along {along}, out {out}");
                    assert!(road(out, along), "{offset}: out {out}, along {along}");
                }
            }
            // The outer edge's corner is square: grass just beyond it, and
            // past each run's edge.
            assert!(road(0.6, 0.6), "{offset}");
            assert!(!road(0.75, 0.9), "{offset}");
            assert!(!road(0.9, 0.75), "{offset}");
            assert!(!road(0.8, 2.0), "{offset}");
            assert!(!road(2.0, 0.8), "{offset}");
        }
    }

    #[test]
    fn rings_three_tiles_apart_stay_two_roads() {
        // A town center and a library three tiles off its wall, laid out by
        // the game: their rings lie on neighbouring rows, but only the road
        // between the two buildings crosses from one to the other, so the
        // ground between the rings is not paved over.
        let map = shared::GameMap::generate(shared::MapKind::Open, 1, 48);
        let claims = [shared::Claim::new(1, shared::PlayerId::PLAYER_1, 0.0, 0.0)];
        let territory = shared::Territory::compute(map.half(), &claims);
        let site = |id: u64, x: f32, z: f32, footprint: u32| shared::RoadSite {
            id,
            owner: Some(shared::PlayerId::PLAYER_1),
            town_center: id == 1,
            x,
            z,
            footprint,
            finished: true,
        };
        let sites = [site(1, 0.0, 0.0, 4), site(2, 0.5, 6.5, 3)];
        let inputs = shared::RoadInputs::new(sites, std::iter::empty());
        let roads = RoadNetwork::compute(&map, &territory, inputs);
        let mut buildings = building(4, 0.0, 0.0);
        buildings.extend(building(3, 0.5, 6.5));
        let shape = RoadShape::new(&roads, &buildings, |_, _| false);
        // The town center's wall is at z 2, the library's at 5, and the
        // library spans x -1 to 2.
        let crossing: Vec<i32> = (-12..=12).filter(|&x| roads.joined(x, 3, false)).collect();
        let [across] = crossing[..] else {
            panic!("one crossing, not {crossing:?}");
        };
        let mut grass = 0;
        for x in (-1..=2).filter(|&x| (x - across).abs() > 1) {
            let x = x as f32;
            // Road along each wall.
            assert!(distance(&shape, x, 2.3) < 0.0, "{x}");
            assert!(distance(&shape, x, 4.7) < 0.0, "{x}");
            // Grass between.
            if distance(&shape, x, 3.5) > 0.0 {
                grass += 1;
            }
        }
        assert!(grass >= 2, "{grass}");
        // And the road across, from one ring to the other.
        let (a, b) = (shape.anchor(across, 3).at, shape.anchor(across, 4).at);
        for k in 0..=8 {
            let p = a.lerp(b, k as f32 / 8.0);
            assert!(distance(&shape, p.x, p.y) < 0.0, "{p}");
        }
    }

    #[test]
    fn a_road_between_two_buildings_fills_the_gap() {
        // Two 3-tile buildings a tile apart, their walls at x = 1.5 and 2.5.
        let mut buildings = building(3, 0.0, 0.0);
        buildings.extend(building(3, 4.0, 0.0));
        let ring = ring_of(&buildings);
        let shape = RoadShape::new(&ring, &buildings, |_, _| false);
        for x in [1.55, 1.8, 2.0, 2.2, 2.45] {
            assert!(distance(&shape, x, 0.0) < 0.0, "{x}");
        }
    }

    #[test]
    fn the_ground_between_buildings_up_to_two_tiles_apart_is_paved() {
        // Farms (3 tiles) facing each other across gaps of 1, 1.5 and 2
        // tiles, their walls on tile edges or across the middle of tiles:
        // whether or not a whole road tile fits between them, the gap is
        // paved from wall to wall, with no seam at tile edges.
        for (b_centre, gap) in [(14.0, 1.0), (14.5, 1.5), (15.0, 2.0), (14.5, 1.5)] {
            let mut buildings = building(3, 10.0, 0.0);
            buildings.extend(building(3, b_centre, 0.0));
            let ring = ring_of(&buildings);
            let shape = RoadShape::new(&ring, &buildings, |_, _| false);
            let wall = 11.5;
            for k in 0..=8 {
                let x = wall + gap * k as f32 / 8.0;
                for z in [-1.4, -0.5, 0.0, 0.5, 1.4] {
                    assert!(distance(&shape, x, z) < 0.0, "gap {gap}: ({x}, {z})");
                }
            }
        }
        // Wider apart, the strip between the two rings stays grass.
        let mut buildings = building(3, 10.0, 0.0);
        buildings.extend(building(3, 16.0, 0.0));
        let ring = ring_of(&buildings);
        let shape = RoadShape::new(&ring, &buildings, |_, _| false);
        assert!(distance(&shape, 13.0, 0.0) > 0.0);
        // And a building still going up gets no alley: no ring round it yet.
        let mut buildings = building(3, 10.0, 0.0);
        let site: Buildings = building(3, 14.0, 0.0)
            .into_iter()
            .map(|(tile, walls)| {
                (
                    tile,
                    BuildingWalls {
                        finished: false,
                        ..walls
                    },
                )
            })
            .collect();
        buildings.extend(site);
        let none = line(std::iter::empty());
        let shape = RoadShape::new(&none, &buildings, |_, _| false);
        assert!(distance(&shape, 12.0, 0.0) > 0.0);
    }

    #[test]
    fn a_block_of_road_is_filled_not_laddered() {
        // Two rows of road side by side: no grass between them.
        let roads = line((0..6).flat_map(|x| [(x, 0), (x, 1)]));
        let none = Buildings::new();
        let shape = RoadShape::new(&roads, &none, |_, _| false);
        for x in [1.5, 2.0, 2.5, 3.0] {
            assert!(distance(&shape, x, 0.5) < 0.0, "{x}");
        }
    }

    #[test]
    fn the_edge_reads_back_from_the_vertex_alpha() {
        assert_eq!(encode(0.0), 0.5);
        assert!(encode(0.25) > 0.5 && encode(-0.25) < 0.5);
        assert_eq!(encode(5.0), 1.0);
        assert_eq!(encode(-5.0), 0.0);
    }

    #[test]
    fn a_chunk_mesh_covers_only_its_roads() {
        let roads = line((0..5).map(|x| (x, 0)));
        let none = Buildings::new();
        let shape = RoadShape::new(&roads, &none, |_, _| false);
        assert!(chunk_mesh(&shape, (5, 5)).is_none());
        let mesh = chunk_mesh(&shape, (0, 0)).expect("roads in the first chunk");
        let count = mesh.count_vertices();
        // Five tiles of road, three quarters of a tile wide plus its margin:
        // a strip of quarter-tile cells about 23 long and 4 to 5 across.
        assert!((60..=160).contains(&count), "{count}");
        // A road along the chunk's edge reaches into the next chunk too.
        let edge = line([(-1, 5), (0, 5)]);
        let shape = RoadShape::new(&edge, &none, |_, _| false);
        assert!(chunk_mesh(&shape, (-1, 0)).is_some());
        assert!(chunk_mesh(&shape, (0, 0)).is_some());
    }

    #[test]
    fn only_chunks_whose_roads_changed_are_rebuilt() {
        let none = Buildings::new();
        let a = line((0..5).map(|x| (x, 0)).chain([(100, 100)]));
        let b = line((0..5).map(|x| (x, 0)).chain([(101, 100)]));
        let prints =
            |roads, buildings| chunk_prints(&RoadShape::new(roads, buildings, |_, _| false));
        let (pa, pb) = (prints(&a, &none), prints(&b, &none));
        // The far road moved within its chunk; the near one didn't.
        assert_eq!(pa[&(0, 0)], pb[&(0, 0)]);
        assert_ne!(pa[&(3, 3)], pb[&(3, 3)]);
        // A road on a chunk's edge shapes the chunk beside it as well.
        assert!(pa.contains_key(&(-1, 0)) && pa.contains_key(&(-1, -1)));
        // A building going up beside a road changes that chunk too.
        let walls = BuildingWalls {
            x: 2.0,
            z: 1.0,
            half: 0.5,
            finished: true,
        };
        let beside: Buildings = [((2, 1), walls)].into();
        assert_ne!(prints(&a, &beside)[&(0, 0)], pa[&(0, 0)]);
        // As does it being finished, though no road changes.
        let going_up: Buildings = [(
            (2, 1),
            BuildingWalls {
                finished: false,
                ..walls
            },
        )]
        .into();
        assert_ne!(prints(&a, &beside)[&(0, 0)], prints(&a, &going_up)[&(0, 0)]);
    }

    #[test]
    fn the_mesh_paves_an_alley_with_no_road_tile_in_it() {
        // Two farms (3 tiles) a tile apart, both on half tiles: their walls
        // at x = 12 and 13 cross the middle of tiles 12 and 13, so no free
        // tile lies between them and the ring has none there. The alley
        // runs the length of their walls, from z = -1.5 to 1.5.
        let mut buildings = building(3, 10.5, 0.0);
        buildings.extend(building(3, 14.5, 0.0));
        let ring = ring_of(&buildings);
        assert!(!ring.is_road(12, 0) && !ring.is_road(13, 0));
        let shape = RoadShape::new(&ring, &buildings, |_, _| false);
        // Paved, along the whole length of the walls.
        for z in [-1.4, -0.7, 0.0, 0.7, 1.4] {
            assert!(distance(&shape, 12.5, z) < 0.0, "{z}");
        }
        // And the mesh covers it: cells round the middle of the gap, far
        // from any road tile, are drawn with the road inside them.
        let mesh = chunk_mesh(&shape, (0, 0)).expect("roads in the first chunk");
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("no positions");
        };
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("no colours");
        };
        let middle = grid_to_screen(12.5, 0.0);
        let paved = positions
            .iter()
            .zip(colors)
            .any(|(at, colour)| Vec2::new(at[0], at[1]).distance(middle) < 1.0 && colour[3] > 0.5);
        assert!(paved, "no road drawn in the middle of the alley");
        // Not across water or a tree: the ground there stays as it is.
        let over_water = RoadShape::new(&ring, &buildings, |x, _| x == 12 || x == 13);
        assert!(over_water.alleys.is_empty());
        assert!(distance(&over_water, 12.5, 0.0) > 0.0);
        // The chunk's fingerprint knows the alley is there.
        let alone = Buildings::new();
        let without = chunk_prints(&RoadShape::new(&ring, &alone, |_, _| false));
        assert_ne!(chunk_prints(&shape)[&(0, 0)], without[&(0, 0)]);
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
