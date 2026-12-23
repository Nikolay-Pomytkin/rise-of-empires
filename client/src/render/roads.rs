//! One mesh per chunk and territorial era. World-space textures run across
//! chunk boundaries. Each vertex carries the distance to the road edge,
//! the mixture of paving and rural ground, how heavily the way is used,
//! and the direction of any painted line. The shader blends these in one
//! pass so neither a junction nor a courtyard stacks translucent decals.

mod paving;

use std::collections::BTreeMap;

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
use crate::camera::MainCamera;
use crate::iso::{grid_to_screen, TILE_H, TILE_W};
use crate::session::{
    streets::{Finish, Streets},
    BuildingWalls, SimSession,
};

/// Chunk side, in tiles.
const CHUNK: i32 = 32;
/// The road texture repeats every this many tiles along both grid axes.
const TEXTURE_TILES: f32 = 6.0;
/// Side of the road texture, in texels.
const TEXTURE_SIZE: usize = 256;
/// Base width in tiles. The shader adds a kerb to paving and erodes
/// unpaved edges. Units still walk the whole road tile.
pub const ROAD_WIDTH: f32 = 0.75;
/// Lattice points per tile, along each axis.
const STEPS: i32 = 4;
/// Lattice cells along a chunk's side, a bit each in a `u128`.
const CELLS: usize = (CHUNK * STEPS) as usize;
/// How many frames apart chunks out of view are drawn again.
const UNSEEN_EVERY: u32 = 30;
/// How far either way the signed distance a vertex carries reaches, in
/// tiles.
const SIGNED_RANGE: f32 = 1.0;
/// Allow for the noise and feather of lanes and building landings.
const MARGIN: f32 = 0.32;
/// Largest street half-width (0.69 tiles in road.wesl) with room for
/// antialiasing. Keep this independent of the landing along a wall.
const STREET_REACH: f32 = 0.84;
const UNDER_WALL: f32 = 0.06;
const ERAS: u8 = 4;

/// The era's index into per-era lists, clamped to the eras there are.
fn era_index(era: u8) -> usize {
    usize::from(era.clamp(1, ERAS)) - 1
}

/// A road's material: the painted texture, cut to the road's shape.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct RoadMaterial {
    #[uniform(0)]
    look: Vec4,
    #[texture(1)]
    #[sampler(2)]
    track: Handle<Image>,
    #[uniform(3)]
    pub(super) edge: Vec4,
    #[texture(4)]
    #[sampler(5)]
    paving: Handle<Image>,
}

impl Material2d for RoadMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/road.wesl".into()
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
    /// One per era, index era - 1.
    materials: Vec<Handle<RoadMaterial>>,
}

/// Marker for road chunk meshes, so a match teardown can remove them.
#[derive(Component)]
pub struct RoadChunk;

/// What the road meshes show.
#[derive(Resource, Default)]
pub struct DrawnRoads {
    /// The roads, buildings and claims (with the eras) drawn, by digest.
    digest: Option<(u64, u64, u64)>,
    /// Per chunk: the fingerprint of what its meshes were built from, and
    /// their entities, one per era with roads in it.
    chunks: BTreeMap<(i32, i32), (u64, Vec<Entity>)>,
    /// The chunks still to be drawn again, with their new fingerprints.
    waiting: Vec<((i32, i32), u64)>,
    /// How many frames they have waited since the last one was.
    waited: u32,
}

/// Paint the road textures and make their materials, one per era.
pub fn setup_road_art(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<RoadMaterial>>,
) {
    let side = TEXTURE_SIZE as u32;
    let mut upload = |texels| {
        let mut image = Image::new(
            Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            texels,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        );
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            ..ImageSamplerDescriptor::linear()
        });
        images.add(image)
    };
    let sand = upload(sand_texels(TEXTURE_SIZE));
    let gravel = upload(gravel_texels(TEXTURE_SIZE));
    let materials = (1..=ERAS)
        .map(|era| {
            materials.add(RoadMaterial {
                look: Vec4::new(
                    SIGNED_RANGE,
                    ROAD_WIDTH * 0.5,
                    TEXTURE_TILES,
                    f32::from(era),
                ),
                track: if era == 1 {
                    sand.clone()
                } else {
                    gravel.clone()
                },
                paving: upload(paving::texels(TEXTURE_SIZE, era)),
                edge: Vec4::new(1.0 / TILE_W, 1.0 / TILE_H, 0., 0.),
            })
        })
        .collect();
    commands.insert_resource(RoadArt { materials });
}

/// A digest of the borders and the eras: what decides each road tile's
/// surface besides the roads themselves.
fn claims_digest(info: &crate::session::MatchInfo) -> u64 {
    let mut h = StateHasher::default();
    for claim in info.territory().claims() {
        h.u64(claim.id);
        h.u8(claim.owner.0);
        h.u32(claim.x.to_bits());
        h.u32(claim.z.to_bits());
        h.u32(claim.radius.to_bits());
    }
    for (player, era) in info.eras() {
        h.u8(player.0);
        h.u8(era);
    }
    h.finish()
}

/// The part of the world a camera shows, and half as much again round it.
fn view_of(camera: &Transform, projection: &Projection) -> Rect {
    let Projection::Orthographic(ortho) = projection else {
        return Rect::default();
    };
    let (middle, size) = (ortho.area.center(), ortho.area.size());
    Rect::from_center_size(middle + camera.translation.truncate(), size * 1.5)
}

/// Which of the `waiting` chunks to draw next: the nearest to the middle of
/// `view` that reaches into it.
fn next_in_view(waiting: &[((i32, i32), u64)], view: Rect) -> Option<usize> {
    let on_screen = |(cx, cz): (i32, i32)| {
        let middle = |c: i32| (c * CHUNK) as f32 + (CHUNK - 1) as f32 / 2.0;
        Rect::from_center_size(
            grid_to_screen(middle(cx), middle(cz)),
            CHUNK as f32 * Vec2::new(TILE_W, TILE_H),
        )
    };
    waiting
        .iter()
        .map(|(chunk, _)| on_screen(*chunk))
        .enumerate()
        .filter(|(_, at)| !at.intersect(view).is_empty())
        .map(|(i, at)| (i, at.center().distance_squared(view.center())))
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(i, _)| i)
}

/// Rebuild the road meshes of the chunks whose roads, or eras, changed: all
/// at once as a match opens, and after that one a frame, which keeps its old
/// meshes until its turn. Late in a match somebody's town changes about twice
/// a second, and all of its chunks in one frame are a stutter. Those in view
/// go first. The others, which nobody sees, take a turn now and then, and
/// often change again before they get one.
pub fn update_roads(
    mut commands: Commands,
    session: NonSend<SimSession>,
    art: Option<Res<RoadArt>>,
    camera: Query<(&Transform, &Projection), With<MainCamera>>,
    mut drawn: ResMut<DrawnRoads>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let (Some(info), Some(art)) = (session.info.as_ref(), art) else {
        return;
    };
    let roads = info.roads();
    let digest = (roads.digest(), info.buildings_digest(), claims_digest(info));
    let changed = drawn.digest != Some(digest);
    if !changed && drawn.waiting.is_empty() {
        return;
    }

    let (map, nodes) = (info.map(), info.node_tiles());
    let blocked = |x: i32, z: i32| !map.is_land(x as f32, z as f32) || nodes.contains(&(x, z));
    let look = || RoadShape::with_streets(roads, info.buildings(), blocked, &info.streets);
    // The era of the road on a tile: its owner's, or the first on land nobody
    // holds. It is asked for several times a tile.
    let mut eras = [1; 256];
    for (player, era) in info.eras() {
        eras[usize::from(player.0)] = era;
    }
    let territory = info.territory();
    let era = |x: i32, z: i32| {
        territory
            .owner(x, z)
            .map_or(1, |owner| eras[usize::from(owner.0)])
    };

    let drawn = &mut *drawn;
    let opening = drawn.chunks.is_empty();
    let mut shape = None;
    if changed {
        drawn.digest = Some(digest);
        let wanted = chunk_prints(shape.insert(look()), &era);
        drawn.chunks.retain(|chunk, (_, entities)| {
            let stays = wanted.contains_key(chunk);
            if !stays {
                for entity in entities {
                    commands.entity(*entity).despawn();
                }
            }
            stays
        });
        drawn.waiting = wanted
            .into_iter()
            .filter(|(chunk, print)| drawn.chunks.get(chunk).is_none_or(|(had, _)| had != print))
            .collect();
    }

    let turn = if opening {
        std::mem::take(&mut drawn.waiting)
    } else {
        drawn.waited += 1;
        let view = camera.iter().next().map(|(at, lens)| view_of(at, lens));
        let next = view
            .and_then(|view| next_in_view(&drawn.waiting, view))
            .or((drawn.waited >= UNSEEN_EVERY && !drawn.waiting.is_empty()).then_some(0));
        let Some(next) = next else {
            return;
        };
        vec![drawn.waiting.swap_remove(next)]
    };
    drawn.waited = 0;
    let shape = shape.unwrap_or_else(look);
    for (chunk, print) in turn {
        let entities = chunk_meshes(&shape, chunk, &era)
            .into_iter()
            .zip(&art.materials)
            .filter_map(|(mesh, material)| Some((mesh?, material.clone())))
            .map(|(mesh, material)| {
                commands
                    .spawn((
                        RoadChunk,
                        Mesh2d(meshes.add(mesh)),
                        MeshMaterial2d(material),
                        Transform::from_xyz(0.0, 0.0, layers::ROADS),
                    ))
                    .id()
            })
            .collect();
        if let Some((_, old)) = drawn.chunks.insert(chunk, (print, entities)) {
            for entity in old {
                commands.entity(entity).despawn();
            }
        }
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

/// Hash each chunk's road links, finishes, buildings, alleys and territorial
/// eras. Include the four-tile margin so reshaping a junction also updates
/// approaches on the other side of a chunk boundary.
fn chunk_prints(shape: &RoadShape, era: &impl Fn(i32, i32) -> u8) -> BTreeMap<(i32, i32), u64> {
    let (roads, buildings) = (shape.roads, shape.buildings);
    let mut hashers: BTreeMap<(i32, i32), StateHasher> = BTreeMap::new();
    // Something at tile (x, z), described by `what`, shapes the chunks
    // within four tiles of it, including the approaches to junctions.
    let add = |x: i32, z: i32, what: [u64; 3], hashers: &mut BTreeMap<(i32, i32), StateHasher>| {
        // The eras of the tile and those touching it, three bits each.
        let eras = (-1..=1)
            .flat_map(|dz| (-1..=1).map(move |dx| (dx, dz)))
            .fold(0u64, |all, (dx, dz)| {
                all << 3 | u64::from(era(x + dx, z + dz).clamp(1, ERAS))
            });
        for cz in chunk_of(z - 4)..=chunk_of(z + 4) {
            for cx in chunk_of(x - 4)..=chunk_of(x + 4) {
                let h = hashers.entry((cx, cz)).or_default();
                h.i32(x);
                h.i32(z);
                what.iter().for_each(|&v| h.u64(v));
                h.u64(eras);
            }
        }
    };
    for (x, z) in roads.tiles() {
        let links = u64::from(roads.joined(x, z, true)) | u64::from(roads.joined(x, z, false)) << 1;
        add(x, z, [0, links, shape.finish(x, z) as u64], &mut hashers);
    }
    // Only chunks with roads are drawn; a building counts where it does,
    // its walls and whether it is finished as well as where it stands.
    for (&(x, z), walls) in buildings {
        let near_road = (-2..=2).any(|dz| (-2..=2).any(|dx| roads.is_road(x + dx, z + dz)));
        if near_road {
            let what = [
                1 | ((walls.paved as u64) << 8) | ((walls.is_wall as u64) << 9),
                u64::from(walls.x.to_bits()) << 32 | u64::from(walls.z.to_bits()),
                u64::from(walls.half.to_bits()) << 1 | u64::from(walls.finished),
            ];
            add(x, z, what, &mut hashers);
        }
    }
    // And each alley, wherever it reaches (it may have no road tile in it
    // at all).
    for &(centre, half, paved) in &shape.alleys {
        let what = [
            2 | ((paved as u64) << 8),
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

/// An alley: its box's centre and half sides, and whether it is paved.
type Alley = (Vec2, Vec2, bool);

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
    finish: Finish,
    street: Option<StreetPoint>,
}

/// Paint on a connected paved tile, independent of nearby walls and paths.
#[derive(Debug, Clone, Copy, PartialEq)]
struct StreetPoint {
    /// -1 along Z, +1 along X, zero at a bend or junction.
    marking: f32,
    crossing: bool,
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

/// Streets and lanes follow straight links between the tile centres joined
/// by [`RoadNetwork::joined`]. Ground along walls is sampled separately so
/// landings can reach a doorway without moving the street. A block of four
/// tiles joined all round fills its middle. Facing walls at most [`ALLEY`]
/// apart also get a landing across the gap.
pub struct RoadShape<'a> {
    pub roads: &'a RoadNetwork,
    pub buildings: &'a Buildings,
    alleys: Vec<Alley>,
    streets: &'a Streets,
}

/// The alley from building `a` to building `b` along x (`axis` 0) or z (1):
/// where the far wall of `a` faces the near one of `b` across a gap of at
/// most [`ALLEY`], with some length of wall facing, the box between them
/// (centre and half sides), reaching just under each wall.
fn alley_between(a: &BuildingWalls, b: &BuildingWalls, axis: usize) -> Option<(Vec2, Vec2)> {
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
}

/// The alleys between the finished `buildings`, but none across a `blocked`
/// tile, in an order that depends on nothing but where they stand.
fn find_alleys(buildings: &Buildings, blocked: impl Fn(i32, i32) -> bool) -> Vec<Alley> {
    let mut finished: Vec<BuildingWalls> = buildings
        .values()
        .filter(|walls| walls.finished && !walls.is_wall)
        .copied()
        .collect();
    // Each once. It has a few tiles in a row, so most repeats go unsorted.
    finished.dedup();
    finished.sort_by(|a, b| {
        (a.x.total_cmp(&b.x))
            .then(a.z.total_cmp(&b.z))
            .then(a.half.total_cmp(&b.half))
            .then(a.paved.cmp(&b.paved))
    });
    finished.dedup();
    let mut alleys = Vec::new();
    for axis in [0, 1] {
        // With the near walls in order, the few a building's far wall can
        // face stand together.
        let middle = |w: &BuildingWalls| if axis == 0 { w.x } else { w.z };
        let near = |w: &BuildingWalls| middle(w) - w.half;
        finished.sort_by(|a, b| near(a).total_cmp(&near(b)));
        for a in &finished {
            let from = middle(a) + a.half;
            let first = finished.partition_point(|b| near(b) <= from);
            for b in &finished[first..] {
                if near(b) - from > ALLEY {
                    break;
                }
                let Some((centre, half)) = alley_between(a, b, axis) else {
                    continue;
                };
                // The gap itself, not the strip just under each wall.
                let inner = (half - Vec2::splat(UNDER_WALL + 0.01)).max(Vec2::ZERO);
                if !alley_tiles(centre, inner).any(|(x, z)| blocked(x, z)) {
                    alleys.push((centre, half, a.paved && b.paved));
                }
            }
        }
    }
    alleys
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
    #[cfg(test)]
    pub fn new(
        roads: &'a RoadNetwork,
        buildings: &'a Buildings,
        blocked: impl Fn(i32, i32) -> bool,
    ) -> Self {
        static EMPTY: Streets = Streets::new();
        Self::with_streets(roads, buildings, blocked, &EMPTY)
    }

    fn with_streets(
        roads: &'a RoadNetwork,
        buildings: &'a Buildings,
        blocked: impl Fn(i32, i32) -> bool,
        streets: &'a Streets,
    ) -> Self {
        Self {
            roads,
            buildings,
            alleys: find_alleys(buildings, blocked),
            streets,
        }
    }

    /// The building on tile (x, z), if any: its centre and half side.
    fn building(&self, x: i32, z: i32) -> Option<(Vec2, f32)> {
        self.buildings
            .get(&(x, z))
            .map(|walls| (Vec2::new(walls.x, walls.z), walls.half))
    }

    fn finish(&self, x: i32, z: i32) -> Finish {
        self.streets.get(&(x, z)).copied().unwrap_or_default()
    }

    /// Only joined paved neighbours count. A worn path behind a lot
    /// must not break the centre line of a street passing along its front.
    fn paved_links(&self, x: i32, z: i32) -> [bool; 4] {
        [(1, 0), (-1, 0), (0, 1), (0, -1)].map(|(dx, dz)| {
            let (nx, nz) = (x + dx, z + dz);
            self.roads.joined(x.min(nx), z.min(nz), dx != 0)
                && matches!(self.finish(nx, nz), Finish::Court | Finish::Street)
        })
    }

    fn street_point(&self, x: i32, z: i32, finish: Finish) -> Option<StreetPoint> {
        if !matches!(finish, Finish::Street | Finish::Court) {
            return None;
        }
        let [e, w, n, s] = self.paved_links(x, z);
        if !(e || w || n || s) {
            return None;
        }
        let marking = match (e, w, n, s) {
            (true, true, false, false) => 1.,
            (false, false, true, true) => -1.,
            _ => 0.,
        };
        // One crosswalk per axis on a straight approach to a junction.
        // Pick the same side on every tile, including across chunk seams.
        let junction = |a, b| self.paved_links(a, b).into_iter().filter(|&ok| ok).count() >= 3;
        let crossing = (marking > 0. && junction(x + 1, z)) || (marking < 0. && junction(x, z - 1));
        Some(StreetPoint { marking, crossing })
    }

    /// Ground under a road or yard reaches just under half a road's width
    /// out from the nearest wall. In an inside corner it follows both walls.
    fn anchor(&self, x: i32, z: i32) -> Anchor {
        let centre = Vec2::new(x as f32, z as f32);
        let finish = self.finish(x, z);
        let street = self.street_point(x, z, finish);
        let east = self.roads.joined(x, z, true);
        let west = self.roads.joined(x - 1, z, true);
        let north = self.roads.joined(x, z, false);
        let south = self.roads.joined(x, z - 1, false);
        // Keep the wall-side fill on the vertex lattice along straight streets.
        let straight = (east && west && !north && !south) || (north && south && !east && !west);
        let out = if finish == Finish::Street && straight {
            1.0 / STEPS as f32
        } else {
            ROAD_WIDTH / 2.0 - UNDER_WALL
        };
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
                finish,
                street,
            };
        }
        let at = match nearest {
            // A diagonal corner of a nearby building should not drag the
            // shoulder across the grass on either side of a straight run.
            _ if finish != Finish::Yard && across == [None, None] => centre,
            Some((d, q)) if d > 1e-4 => q + (centre - q) / d * out,
            // Keep soft bends on the dirt paths behind buildings.
            None if finish == Finish::Yard && east != west && north != south => {
                centre
                    + Vec2::new(
                        if east { 0.23 } else { -0.23 },
                        if north { 0.23 } else { -0.23 },
                    )
            }
            _ => centre,
        };
        Anchor {
            at,
            corner: None,
            finish,
            street,
        }
    }

    /// The roads on the `side` by `side` tiles from (x0, z0) on.
    fn patch(&self, x0: i32, z0: i32, side: i32) -> Patch {
        let tiles = (z0..z0 + side)
            .flat_map(|z| (x0..x0 + side).map(move |x| (x, z)))
            .map(|(x, z)| {
                self.roads.is_road(x, z).then(|| RoadTile {
                    line: self.anchor(x, z),
                    east: self.roads.joined(x, z, true),
                    north: self.roads.joined(x, z, false),
                })
            })
            .collect();
        let lo = Vec2::new(x0 as f32, z0 as f32) - Vec2::splat(0.5);
        let hi = lo + Vec2::splat(side as f32);
        let reaches = |&&(centre, half, _): &&Alley| {
            (centre + half).cmpge(lo).all() && (centre - half).cmple(hi).all()
        };
        Patch {
            x0,
            z0,
            side,
            tiles,
            alleys: self.alleys.iter().filter(reaches).copied().collect(),
        }
    }
}

/// A road tile: where its line runs, and whether it is joined to the road
/// tiles east (toward +x) and north (toward +z) of it.
#[derive(Clone, Copy)]
struct RoadTile {
    line: Anchor,
    east: bool,
    north: bool,
}

/// The roads round one chunk, worked out and laid flat: every point of its
/// lattice asks about all the tiles near it.
struct Patch {
    x0: i32,
    z0: i32,
    side: i32,
    /// By z, then x. `None` where there is no road.
    tiles: Vec<Option<RoadTile>>,
    alleys: Vec<Alley>,
}

impl Patch {
    /// How many tiles from the one it is in a point depends on: two to
    /// either side, and the ones joined to the last of those.
    const REACH: i32 = 3;

    fn tile(&self, x: i32, z: i32) -> Option<&RoadTile> {
        let (x, z) = (x - self.x0, z - self.z0);
        debug_assert!((0..self.side).contains(&x) && (0..self.side).contains(&z));
        self.tiles[(z * self.side + x) as usize].as_ref()
    }

    /// Signed distance from grid point `p` to the road's edge, in tiles:
    /// negative on the road.
    fn sample(&self, p: Vec2) -> Sample {
        let half = ROAD_WIDTH / 2.0;
        let (tx, tz) = (p.x.round() as i32, p.y.round() as i32);
        let mut best = Sample::default();
        // Distances to perpendicular streets, excluding their end caps.
        let mut sides = Vec2::splat(1.);
        for z in tz - 2..=tz + 2 {
            for x in tx - 2..=tx + 2 {
                let Some(&RoadTile {
                    line: here,
                    east,
                    north,
                }) = self.tile(x, z)
                else {
                    continue;
                };
                let a = here.at;
                let centre = Vec2::new(x as f32, z as f32);
                best.add(p.distance(a) - half, here.finish);
                if let Some(node) = here.street {
                    best.paint(p - centre, node);
                }
                if let Some(corner) = here.corner {
                    // Into the corner: from just under both walls out to the
                    // line's point.
                    let reach = (a - corner).abs() / 2.0;
                    let centre = (a + corner) / 2.0;
                    best.add(
                        box_distance(p, centre, reach + Vec2::splat(UNDER_WALL)),
                        here.finish,
                    );
                }
                // Only tiles the network joins: two rings that merely lie
                // side by side stay two roads.
                for (joined, tx, tz) in [(east, x + 1, z), (north, x, z + 1)] {
                    if !joined {
                        continue;
                    }
                    let Some(&RoadTile { line: next, .. }) = self.tile(tx, tz) else {
                        continue;
                    };
                    let finish = here.finish.min(next.finish);
                    let end = Vec2::new(tx as f32, tz as f32);
                    // Wall-side fill and paths behind a lot can hug the building.
                    if finish == Finish::Yard || a != centre || next.at != end {
                        best.add(segment_distance(p, a, next.at) - half, finish);
                    }
                    if finish == Finish::Yard {
                        continue;
                    }
                    // Expand a rectangular core to the finished width. This
                    // keeps straights and the centre of each end flat, with
                    // a short arc where they meet. The kerb follows the same
                    // centre of curvature as the paving.
                    let core = if finish == Finish::Lane { 0.25 } else { 0.34 };
                    let off = (p - p.clamp(centre, end)).abs();
                    let dist = if off.min_element() > core {
                        core + (off - Vec2::splat(core)).length()
                    } else {
                        off.max_element()
                    };
                    best.add(dist - half, finish);
                    if finish >= Finish::Court {
                        best.carriage = best.carriage.min(dist);
                        let along = if x == tx { 1 } else { 0 };
                        if off[along] == 0. {
                            sides[along] = sides[along].min(dist);
                        }
                    } else if here.street.is_some() || next.street.is_some() {
                        best.ramp(dist);
                    }
                }
                if !(east && north) {
                    continue;
                }
                // The other two sides of the block, all four tiles road.
                let (Some(e), Some(n)) = (self.tile(x + 1, z), self.tile(x, z + 1)) else {
                    continue;
                };
                if !(e.north && n.east) {
                    continue;
                }
                if let Some(far) = self.tile(x + 1, z + 1) {
                    if inside_quad(p, [a, e.line.at, far.line.at, n.line.at]) {
                        best.add(-half, here.finish);
                    }
                }
            }
        }
        // Ease just the inside of a turn. Within one tile, two perpendicular
        // sides can only overlap at a shared node. The quadratic smooth
        // minimum adds at most 0.05 tile at the very corner.
        if sides.max_element() < 1. {
            const BLEND: f32 = 0.2;
            let overlap = (BLEND - (sides.x - sides.y).abs()).max(0.);
            let inside = sides.min_element() - overlap * overlap / (4. * BLEND);
            best.carriage = best.carriage.min(inside.max(0.));
        }
        for &(centre, extent, paved) in &self.alleys {
            let off = (p - centre).abs() - extent;
            if off.max_element() < 1. {
                best.add(
                    box_distance(p, centre, extent),
                    if paved { Finish::Court } else { Finish::Yard },
                );
            }
        }
        best
    }
}

/// At a fork the stone can end gradually
/// over the earth even when the outside edge stays straight.
#[derive(Clone, Copy)]
struct Sample {
    edge: f32,
    paving: f32,
    traffic: f32,
    carriage: f32,
    marking: f32,
    crossing: f32,
}
impl Default for Sample {
    fn default() -> Self {
        Self {
            edge: 10.,
            paving: 10.,
            traffic: 10.,
            carriage: 10.,
            marking: 0.,
            crossing: 0.,
        }
    }
}
impl Sample {
    fn add(&mut self, d: f32, finish: Finish) {
        self.edge = self.edge.min(d);
        if matches!(finish, Finish::Street | Finish::Court) {
            self.paving = self.paving.min(d);
        }
        if matches!(finish, Finish::Street | Finish::Lane) {
            self.traffic = self.traffic.min(d);
        }
    }

    // Negative values drop the kerb at a real connection to a country
    // lane. Positive values are reserved for crosswalks.
    fn ramp(&mut self, d: f32) {
        if d < 0.5 {
            self.crossing = self.crossing.min(-smoothstep((0.5 - d) * 5.0));
        }
    }

    fn paint(&mut self, offset: Vec2, node: StreetPoint) {
        if node.marking == 0. {
            return;
        }
        let delta = offset.abs();
        let along = if node.marking > 0. { delta.x } else { delta.y };
        let across = if node.marking > 0. { delta.y } else { delta.x };
        if across <= 0.5 {
            let weight = smoothstep((1. - along) * 2.);
            if weight > self.marking.abs() {
                self.marking = weight * node.marking;
            }
            if node.crossing && along <= 0.25 && self.crossing >= 0. {
                self.crossing = 1.;
            }
        }
    }

    fn channels(self) -> [f32; 4] {
        let blend = |d: f32| smoothstep((0.51 - d) * 2.15);
        [
            blend(self.paving),
            blend(self.traffic),
            0.5 + self.marking * 0.5,
            encode(-self.edge),
        ]
    }
}

/// One era's part of a chunk's mesh as it is built, column by column.
struct EraMesh {
    positions: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
    /// The vertex at each lattice point of the two columns either side of
    /// the cells being added, or `NONE`.
    ids: [[u32; CELLS + 1]; 2],
}

impl EraMesh {
    const NONE: u32 = u32::MAX;

    fn new() -> Self {
        Self {
            positions: Vec::new(),
            uvs: Vec::new(),
            colors: Vec::new(),
            indices: Vec::new(),
            ids: [[Self::NONE; CELLS + 1]; 2],
        }
    }

    /// The vertex at grid point `at`, the `b`th of the left (0) or right (1)
    /// column.
    fn vertex(&mut self, column: usize, b: usize, at: Vec2, sample: &Sample) -> u32 {
        if self.ids[column][b] == Self::NONE {
            self.ids[column][b] = self.positions.len() as u32;
            self.positions
                .push(grid_to_screen(at.x, at.y).extend(0.0).to_array());
            // The fragment already has world position for the repeating
            // textures. Reuse UV for distance in tiles and crossing or curb cut.
            self.uvs.push([sample.carriage.min(1.5), sample.crossing]);
            self.colors.push(sample.channels());
        }
        self.ids[column][b]
    }

    fn next_column(&mut self) {
        self.ids[0] = self.ids[1];
        self.ids[1] = [Self::NONE; CELLS + 1];
    }

    fn mesh(self) -> Mesh {
        let normals = vec![[0.0, 0.0, 1.0]; self.positions.len()];
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// The lattice cells of the chunk whose first tile is (x0, z0) that a road
/// may reach, as a bit per cell in each column (along x). Cell (0, 0) is at
/// that tile's lower corner.
fn reached_cells(patch: &Patch, x0: i32, z0: i32) -> [u128; CELLS] {
    let mut cells = [0u128; CELLS];
    // From the first to the last of these cells along each axis.
    let mut mark = |(a0, a1): (i32, i32), (b0, b1): (i32, i32)| {
        let last = CELLS as i32 - 1;
        let (a0, a1, b0, b1) = (a0.max(0), a1.min(last), b0.max(0), b1.min(last));
        if a0 > a1 || b0 > b1 {
            return;
        }
        let rows = (u128::MAX >> (last - (b1 - b0))) << b0;
        for column in &mut cells[a0 as usize..=a1 as usize] {
            *column |= rows;
        }
    };
    // A road reaches at most a little past its own tile; a cell more, so
    // that where it runs in under a wall a tile from its middle the mesh
    // ends beyond the road's edge and the shader cuts it, not the mesh's own
    // hard edge.
    let around = |t: i32| ((t - 1) * STEPS + 1, (t + 2) * STEPS - 2);
    for z in -1..=CHUNK {
        for x in -1..=CHUNK {
            if patch.tile(x0 + x, z0 + z).is_some() {
                mark(around(x), around(z));
            }
        }
    }
    // And the alleys, which may have no road tile in them: the whole box,
    // and a cell past it for its edge.
    let steps = STEPS as f32;
    let first = IVec2::new(x0, z0) * STEPS - STEPS / 2;
    for &(centre, half, _) in &patch.alleys {
        let lo = ((centre - half) * steps).floor().as_ivec2() - 1 - first;
        let hi = ((centre + half) * steps).ceil().as_ivec2() - first;
        mark((lo.x, hi.x), (lo.y, hi.y));
    }
    cells
}

/// A road chunk's meshes, one per era, or `None` where no road on that era's
/// land reaches into it. Every cell is in the tile its middle lies in, so it
/// lands in exactly one era's mesh, and the signed distances at a seam are
/// those of one road.
fn chunk_meshes(
    shape: &RoadShape,
    (cx, cz): (i32, i32),
    era: impl Fn(i32, i32) -> u8,
) -> [Option<Mesh>; ERAS as usize] {
    let (x0, z0) = (cx * CHUNK, cz * CHUNK);
    // A point on the chunk's edge can count as in the tile beyond it.
    let margin = Patch::REACH + 1;
    let patch = shape.patch(x0 - margin, z0 - margin, CHUNK + 2 * margin);
    // Lattice point (i, j) is grid (i, j) / STEPS. The chunk owns the cells
    // whose lower corner lies from its first tile's lower edge up to (not
    // including) its last tile's upper edge.
    let (i0, j0) = (x0 * STEPS - STEPS / 2, z0 * STEPS - STEPS / 2);
    let point = |a: usize, b: usize| {
        Vec2::new((i0 + a as i32) as f32, (j0 + b as i32) as f32) / STEPS as f32
    };
    let mut eras: [Option<Box<EraMesh>>; ERAS as usize] = [const { None }; ERAS as usize];
    // The roads at the lattice points of two columns, a cell apart.
    let mut samples = [[None; CELLS + 1]; 2];
    for (a, mut column) in reached_cells(&patch, x0, z0).into_iter().enumerate() {
        // Four cells in a row share a tile.
        let x = x0 + a as i32 / STEPS;
        let mut tile = (i32::MIN, 1);
        while column != 0 {
            let b = column.trailing_zeros() as usize;
            column &= column - 1;
            let corners = [(0, b), (1, b), (1, b + 1), (0, b + 1)];
            let depth: [Sample; 4] = corners.map(|(side, b)| {
                *samples[side][b].get_or_insert_with(|| patch.sample(point(a + side, b)))
            });
            if depth
                .iter()
                .all(|s| s.edge > MARGIN && s.carriage > STREET_REACH)
            {
                continue;
            }
            let z = z0 + b as i32 / STEPS;
            if tile.0 != z {
                tile = (z, era(x, z));
            }
            let mesh = eras[era_index(tile.1)].get_or_insert_with(|| Box::new(EraMesh::new()));
            let mut ids = [0; 4];
            for ((id, (side, b)), sample) in ids.iter_mut().zip(corners).zip(&depth) {
                *id = mesh.vertex(side, b, point(a + side, b), sample);
            }
            let [a, b, c, d] = ids;
            // Follow the bend along the diagonal with the larger change
            // in distance so both ends have the same corner profile.
            let [da, db, dc, dd] = if depth.iter().any(|s| s.carriage <= STREET_REACH) {
                depth.map(|s| s.carriage)
            } else {
                depth.map(|s| s.edge)
            };
            mesh.indices
                .extend_from_slice(&if (db - dd).abs() > (da - dc).abs() {
                    [a, b, d, b, c, d]
                } else {
                    [a, b, c, a, c, d]
                });
        }
        samples[0] = samples[1];
        samples[1] = [None; CELLS + 1];
        eras.iter_mut().flatten().for_each(|m| m.next_column());
    }
    eras.map(|mesh| mesh.map(|mesh| mesh.mesh()))
}

/// How far inside a road's edge a point is (tiles, negative outside), as
/// the vertex alpha `road.wesl` reads back.
fn encode(inside: f32) -> f32 {
    (0.5 + inside / (2.0 * SIGNED_RANGE)).clamp(0.0, 1.0)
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
pub(crate) fn fractal(u: f32, v: f32, size: usize, cells: i32, octaves: u32, seed: u32) -> f32 {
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
pub(crate) fn features(
    u: f32,
    v: f32,
    size: usize,
    cells: i32,
    seed: u32,
) -> (f32, f32, (i32, i32)) {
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

/// Light a height field with an albedo and a shadow factor per texel, from
/// the top of the screen, into sRGB bytes. `relief` is how strongly slopes
/// catch the light; `edge` (0 to 1) is written to the alpha, where
/// `road.wesl` reads how far a soft edge wavers (0.5: not at all).
fn lit_texels(
    size: usize,
    height: &[f32],
    albedo: &[[f32; 3]],
    hollow: &[f32],
    relief: f32,
    edge: &[f32],
) -> Vec<u8> {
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
            let lit = (1.0 + relief * (normal.dot(light) - light.z)).clamp(0.6, 1.3);
            let i = v as usize * size + u as usize;
            for c in 0..3 {
                let value = albedo[i][c] * lit * hollow[i];
                texels.push((value.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
            texels.push((edge[i].clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    texels
}

/// Where a soft edge wavers in and out, from 0 to 1 (0.5 on the line):
/// smooth noise a tile or so across, so the grass meets a track along a
/// gently wandering line rather than a ruled one.
fn edge_noise(fu: f32, fv: f32, size: usize, seed: u32) -> f32 {
    ((fractal(fu, fv, size, 6, 2, seed) - 0.5) * 2.0 + 0.5).clamp(0.0, 1.0)
}

/// Era 1, Antiquity: a sandy track. Pale, warm sand, mottled and finely
/// grained, in low ripples a fifth of a tile apart (across one way in some
/// patches and the other way in others), packed harder and a little darker
/// where feet and wheels have gone, with the odd pebble.
fn sand_texels(size: usize) -> Vec<u8> {
    let sf = size as f32;
    let mut height = vec![0.0f32; size * size];
    let mut albedo = vec![[0.0f32; 3]; size * size];
    let mut hollow = vec![1.0f32; size * size];
    let mut edge = vec![0.5f32; size * size];
    for v in 0..size {
        for u in 0..size {
            let (fu, fv) = (u as f32 + 0.5, v as f32 + 0.5);
            let i = v * size + u;
            let broad = fractal(fu, fv, size, 4, 3, 131);
            let mid = fractal(fu, fv, size, 16, 3, 133);
            let grain = hash01(u as i32, v as i32, 141);
            let dark = [0.66, 0.56, 0.4];
            let light = [0.9, 0.81, 0.62];
            let t = (0.2 + 0.55 * broad + 0.2 * mid + 0.08 * (grain - 0.5)).clamp(0.0, 1.0);
            let mut colour: [f32; 3] = std::array::from_fn(|c| dark[c] + (light[c] - dark[c]) * t);
            // Ripples: a whole number of them across the texture, so it
            // tiles, wavering.
            let waver = (fractal(fu, fv, size, 6, 2, 151) - 0.5) * 0.25;
            let ripple = |across: f32| {
                0.5 + 0.5 * (std::f32::consts::TAU * (30.0 * across / sf + waver)).sin()
            };
            let which = smoothstep((fractal(fu, fv, size, 3, 2, 153) - 0.5) / 0.1);
            let rippled = ripple(fv) * (1.0 - which) + ripple(fu) * which;
            let packed = smoothstep((fractal(fu, fv, size, 6, 2, 161) - 0.52) / 0.18);
            for c in colour.iter_mut() {
                *c *= 1.0 - 0.07 * packed;
            }
            let mut h =
                0.08 * broad + 0.03 * mid + 0.035 * rippled * (1.0 - packed) + 0.015 * grain;
            // The odd pebble, with a little shadow at its foot.
            let (d1, _, cell) = features(fu, fv, size, 40, 171);
            if hash01(cell.0, cell.1, 173) < 0.12 {
                let r = 0.16 + 0.1 * hash01(cell.0, cell.1, 175);
                if d1 < r {
                    let lift = smoothstep((r - d1) / r * 2.0);
                    let tone = 0.48 + 0.2 * hash01(cell.0, cell.1, 177);
                    for c in colour.iter_mut() {
                        *c += (tone - *c) * 0.8 * lift;
                    }
                    h += 0.08 * lift;
                } else if d1 < r * 1.4 {
                    hollow[i] = 0.88 + 0.12 * (d1 - r) / (0.4 * r);
                }
            }
            height[i] = h;
            albedo[i] = colour;
            edge[i] = edge_noise(fu, fv, size, 181);
        }
    }
    lit_texels(size, &height, &albedo, &hollow, 0.55, &edge)
}

/// Gravel for tracks and shoulders. A bed of grey-brown grit packed
/// hard and almost covered in gravel of three sizes, the largest fewest,
/// each stone its own tone of grey, buff or ochre, domed and with a little
/// shadow at its foot; thinner and dustier in patches packed down by the
/// traffic.
fn gravel_texels(size: usize) -> Vec<u8> {
    // (cells across the texture, seed, share of cells with a stone, its
    // radius in cells and how much that varies, how high it stands)
    const STONES: [(i32, u32, f32, f32, f32, f32); 3] = [
        (32, 71, 0.35, 0.28, 0.1, 0.18),
        (56, 81, 0.7, 0.3, 0.12, 0.11),
        (100, 91, 0.8, 0.32, 0.1, 0.06),
    ];
    let mut height = vec![0.0f32; size * size];
    let mut albedo = vec![[0.0f32; 3]; size * size];
    let mut hollow = vec![1.0f32; size * size];
    let mut edge = vec![0.5f32; size * size];
    for v in 0..size {
        for u in 0..size {
            let (fu, fv) = (u as f32 + 0.5, v as f32 + 0.5);
            let i = v * size + u;
            let bed = fractal(fu, fv, size, 8, 4, 31);
            let grain = hash01(u as i32, v as i32, 41);
            let packed = smoothstep((fractal(fu, fv, size, 4, 3, 51) - 0.45) / 0.25);
            let dust = fractal(fu, fv, size, 16, 3, 61);
            let dark = [0.42, 0.38, 0.32];
            let light = [0.6, 0.55, 0.47];
            let t = (0.25 + 0.6 * bed + 0.08 * (grain - 0.5)).clamp(0.0, 1.0);
            let mut colour: [f32; 3] = std::array::from_fn(|c| dark[c] + (light[c] - dark[c]) * t);
            let mut h = 0.1 * bed + 0.02 * grain;
            let mut shade = 1.0;
            // Stones, the largest first: a smaller one only shows between.
            for (cells, seed, share, r0, spread, rise) in STONES {
                let (d1, _, cell) = features(fu, fv, size, cells, seed);
                if hash01(cell.0, cell.1, seed + 2) >= share * (1.0 - 0.45 * packed) {
                    continue;
                }
                let r = r0 + spread * hash01(cell.0, cell.1, seed + 4);
                if d1 < r {
                    let tone = 0.4 + 0.32 * hash01(cell.0, cell.1, seed + 5);
                    let hue = hash01(cell.0, cell.1, seed + 6);
                    let stone = if hue < 0.5 {
                        [tone, tone * 0.98, tone * 0.96]
                    } else if hue < 0.8 {
                        [tone * 1.08, tone, tone * 0.86]
                    } else {
                        [tone * 1.12, tone * 0.96, tone * 0.78]
                    };
                    let over = 0.1 + 0.3 * dust * packed;
                    let solid = smoothstep((r - d1) / (r * 0.3));
                    for c in 0..3 {
                        let s = stone[c] + (colour[c] - stone[c]) * over;
                        colour[c] += (s - colour[c]) * solid;
                    }
                    h += rise * smoothstep((r - d1) / r * 1.5);
                    break;
                } else if d1 < r * 1.35 {
                    shade *= 0.82 + 0.18 * (d1 - r) / (0.35 * r);
                }
            }
            // Dust settled over the packed patches.
            let dusty = 0.22 * packed * dust;
            for (c, settled) in colour.iter_mut().zip([0.64, 0.59, 0.51]) {
                *c += (settled - *c) * dusty;
            }
            height[i] = h;
            albedo[i] = colour;
            hollow[i] = shade;
            edge[i] = edge_noise(fu, fv, size, 191);
        }
    }
    lit_texels(size, &height, &albedo, &hollow, 0.9, &edge)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;
    use shared::BuildingType;
    use std::collections::BTreeSet;

    fn line(tiles: impl IntoIterator<Item = (i32, i32)>) -> RoadNetwork {
        RoadNetwork::from_tiles(200, tiles)
    }

    fn sample(shape: &RoadShape, x: f32, z: f32) -> Sample {
        let first = |t: f32| t.round() as i32 - Patch::REACH;
        shape
            .patch(first(x), first(z), 2 * Patch::REACH + 1)
            .sample(Vec2::new(x, z))
    }

    fn distance(shape: &RoadShape, x: f32, z: f32) -> f32 {
        sample(shape, x, z).edge
    }

    /// The mesh of the cells in the tiles `keep` accepts.
    fn chunk_mesh(
        shape: &RoadShape,
        chunk: (i32, i32),
        keep: impl Fn((i32, i32)) -> bool,
    ) -> Option<Mesh> {
        let [kept, ..] = chunk_meshes(shape, chunk, |x, z| if keep((x, z)) { 1 } else { 2 });
        kept
    }

    /// The tiles a building of `size` centred on (x, z) stands on.
    fn building(size: u32, x: f32, z: f32) -> Buildings {
        let walls = BuildingWalls {
            x,
            z,
            half: size as f32 / 2.0,
            finished: true,
            is_wall: false,
            paved: true,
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
    fn the_unpaved_yard_layer_keeps_its_soft_ends() {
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
            barrier: shared::Barrier::None,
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
        assert!(chunk_mesh(&shape, (5, 5), |_| true).is_none());
        let mesh = chunk_mesh(&shape, (0, 0), |_| true).expect("roads in the first chunk");
        let count = mesh.count_vertices();
        // Five tiles of road, three quarters of a tile wide plus its margin:
        // a strip of quarter-tile cells about 23 long and 4 to 5 across.
        assert!((60..=160).contains(&count), "{count}");
        // A road along the chunk's edge reaches into the next chunk too.
        let edge = line([(-1, 5), (0, 5)]);
        let shape = RoadShape::new(&edge, &none, |_, _| false);
        assert!(chunk_mesh(&shape, (-1, 0), |_| true).is_some());
        assert!(chunk_mesh(&shape, (0, 0), |_| true).is_some());
    }

    #[test]
    fn paving_a_shared_lane_invalidates_both_sides_of_a_chunk_seam() {
        let roads = line((-5..=5).map(|x| (x, 4)).chain([(100, 100)]));
        let lots = Buildings::new();
        let mut finishes: Streets = roads.tiles().map(|t| (t, Finish::Lane)).collect();
        let prints = |finishes: &Streets| {
            let shape = RoadShape::with_streets(&roads, &lots, |_, _| false, finishes);
            chunk_prints(&shape, &|_, _| 2)
        };
        let before = prints(&finishes);
        finishes.insert((0, 4), Finish::Street);
        let after = prints(&finishes);
        for cx in [-1, 0] {
            assert_ne!(before[&(cx, 0)], after[&(cx, 0)]);
        }
        assert_eq!(before[&(3, 3)], after[&(3, 3)]);
    }

    #[test]
    fn a_forecourt_cannot_cut_the_carriageway_in_two() {
        let roads = line((-4..=4).map(|x| (x, 0)));
        let lots = Buildings::new();
        let finishes: Streets = roads
            .tiles()
            .map(|t| {
                (
                    t,
                    if t.0.abs() <= 2 {
                        Finish::Court
                    } else {
                        Finish::Street
                    },
                )
            })
            .collect();
        let shape = RoadShape::with_streets(&roads, &lots, |_, _| false, &finishes);
        // Include both transitions and the gaps between road tile centres.
        for step in -12..=12 {
            let x = step as f32 * 0.25;
            let sample = sample(&shape, x, 0.);
            assert!(sample.carriage < 0.05, "gap at {x}");
            assert_eq!(sample.marking, 1., "lost the line at {x}");
        }
        // The underlying apron is still available beside the carriageway.
        assert_eq!(sample(&shape, 0., 0.).channels()[..2], [1., 0.]);
    }

    #[test]
    fn paved_streets_hold_their_width_and_only_round_the_tips() {
        // One end sits across a chunk boundary, the other turns through
        // a forecourt. Check both sides all the way around the outside.
        let roads = line((29..=32).map(|x| (x, 3)).chain((4..=6).map(|z| (29, z))));
        let lots = Buildings::new();
        let mut finishes: Streets = roads.tiles().map(|t| (t, Finish::Street)).collect();
        finishes.insert((29, 3), Finish::Court);
        let shape = RoadShape::with_streets(&roads, &lots, |_, _| false, &finishes);
        let dist = |x, z| sample(&shape, x, z).carriage;
        // The middle half tile of each end stays flat. At the corner
        // the distance falls between a square (0.5) and a full cap (0.707).
        for d in [-0.25, 0., 0.25] {
            assert!((dist(32.5, 3. + d) - 0.5).abs() < 1e-5);
            assert!((dist(29. + d, 6.5) - 0.5).abs() < 1e-5);
        }
        let tip = dist(32.5, 3.5);
        assert!((0.53..0.60).contains(&tip), "{tip}");
        for (x, z) in [(32.5, 2.5), (28.5, 6.5), (29.5, 6.5), (28.5, 2.5)] {
            assert!((dist(x, z) - tip).abs() < 1e-5, "at ({x}, {z})");
        }
        for quarter in -1..=13 {
            let d = quarter as f32 * 0.25;
            assert_eq!(dist(29. + d, 2.5), 0.5);
            assert_eq!(dist(28.5, 3. + d), 0.5);
        }
        // Inside the L, soften the join but leave the approach alone.
        assert!((0.44..0.48).contains(&dist(29.5, 3.5)));
        assert_eq!(dist(30., 3.5), 0.5);
        assert_eq!(dist(32.75, 3.), 0.75);
        assert_eq!(dist(29., 6.75), 0.75);
    }

    #[test]
    fn both_corners_of_a_flat_end_survive_triangulation_across_a_chunk_seam() {
        let roads = line((27..CHUNK).map(|x| (x, 3)));
        let lots = Buildings::new();
        let finishes: Streets = roads.tiles().map(|t| (t, Finish::Street)).collect();
        let shape = RoadShape::with_streets(&roads, &lots, |_, _| false, &finishes);
        // Both meshes must agree on the arc at the seam. Check that
        // each triangle follows it in the same direction at both corners.
        let seam = CHUNK as f32 - 0.5;
        let mut seam_distance = None;
        for cx in 0..=1 {
            let mesh = chunk_mesh(&shape, (cx, 0), |_| true).unwrap();
            let Some(VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("missing street positions");
            };
            let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
            else {
                panic!("missing street distances");
            };
            let vertex = |x, z| {
                let pos = grid_to_screen(x, z).extend(0.).to_array();
                positions.iter().position(|&p| p == pos).unwrap()
            };
            let Some(Indices::U32(indices)) = mesh.indices() else {
                panic!("missing triangles")
            };
            let dx = if cx == 0 { -0.25 } else { 0.25 };
            for side in [-1., 1.] {
                let corner = vertex(seam, 3. + side * 0.5);
                let other = vertex(seam + dx, 3. + side * (0.5 + dx));
                let dist = uvs[corner][0];
                assert!((0.53..0.60).contains(&dist));
                assert_eq!(dist, *seam_distance.get_or_insert(dist));
                assert!((uvs[other][0] - dist) * dx > 0.);
                assert!(indices
                    .chunks_exact(3)
                    .any(|t| t.contains(&(corner as u32)) && t.contains(&(other as u32))));
            }
        }
    }

    #[test]
    fn junction_approaches_get_crosswalks_and_lane_connections_get_kerb_cuts() {
        let roads = line(
            (-5..=5)
                .map(|x| (x, 0))
                .chain((1..=4).map(|z| (0, z)))
                .chain((-3..0).map(|z| (-3, z))),
        );
        // The wall beside the lane used to pull its entrance sideways.
        let lots = building(3, -5., -2.);
        let finishes: Streets = roads
            .tiles()
            .map(|t| {
                (
                    t,
                    if t.1 < 0 {
                        Finish::Lane
                    } else {
                        Finish::Street
                    },
                )
            })
            .collect();
        let shape = RoadShape::with_streets(&roads, &lots, |_, _| false, &finishes);
        let sample = |x, z| sample(&shape, x, z);
        assert_eq!(sample(-1., 0.).crossing, 1.);
        assert_eq!(sample(0., 0.).crossing, 0.);
        assert_eq!(sample(1., 0.).crossing, 0.);
        assert!(sample(-3., -0.6).crossing < 0.);
        assert_eq!(sample(-2.625, -1.).edge, 0.);
        assert_eq!(sample(-2.625, -2.).edge, 0.);
        assert_eq!(
            sample(-3.375, -0.625).crossing,
            sample(-2.625, -0.625).crossing
        );
        let lane = sample(-3., -2.);
        assert_eq!(lane.marking, 0.);
        assert!(lane.carriage > 1.);
    }

    #[test]
    fn offset_junctions_keep_their_approaches_on_the_grid() {
        let roads = line(
            (-4..=0)
                .map(|x| (x, 1))
                .chain((0..=4).map(|z| (0, z)))
                .chain((1..=4).map(|x| (x, 0)))
                .chain((-4..0).map(|z| (1, z))),
        );
        let lots = Buildings::new();
        let finishes: Streets = roads.tiles().map(|t| (t, Finish::Street)).collect();
        let shape = RoadShape::with_streets(&roads, &lots, |_, _| false, &finishes);
        let dist = |x, z| sample(&shape, x, z).carriage;
        assert_eq!(dist(0., 1.), 0.);
        assert_eq!(dist(1., 0.), 0.);
        assert_eq!(dist(-0.5, 0.), 0.5);
        assert_eq!(dist(0., -0.5), 0.5);
    }

    #[test]
    fn paint_stays_on_straights_and_out_of_forks_and_country_lanes() {
        let roads = line((-5..=5).map(|x| (x, 0)).chain((1..=5).map(|z| (0, z))));
        let lots = Buildings::new();
        let finishes: Streets = roads
            .tiles()
            .map(|t| {
                (
                    t,
                    if t.0 < 0 {
                        Finish::Lane
                    } else {
                        Finish::Street
                    },
                )
            })
            .collect();
        let shape = RoadShape::with_streets(&roads, &lots, |_, _| false, &finishes);
        let channels = |x, z| sample(&shape, x, z).channels();
        // The axis is signed about 0.5. Sample halfway between anchors too.
        assert_eq!(channels(3.5, 0.)[..3], [1., 1., 1.]);
        assert_eq!(channels(0., 2.5)[..3], [1., 1., 0.]);
        assert_eq!(channels(-2., 0.)[..3], [0., 1., 0.5]);
        assert_eq!(channels(0., 0.)[..3], [1., 1., 0.5]);
        let transition = channels(-0.75, 0.);
        assert!(transition[0] > 0. && transition[0] < 1.);
        assert_eq!(transition[1], 1.);
    }

    #[test]
    fn only_chunks_whose_roads_changed_are_rebuilt() {
        let none = Buildings::new();
        let a = line((0..5).map(|x| (x, 0)).chain([(100, 100)]));
        let b = line((0..5).map(|x| (x, 0)).chain([(101, 100)]));
        let prints = |roads, buildings| {
            chunk_prints(&RoadShape::new(roads, buildings, |_, _| false), &|_, _| 1)
        };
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
            is_wall: false,
            paved: true,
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

    /// The chunks still to be drawn again, once `schedule` has run a frame.
    fn next_frame(world: &mut World, schedule: &mut Schedule) -> Vec<(i32, i32)> {
        schedule.run(world);
        let drawn = world.resource::<DrawnRoads>();
        let entities: BTreeSet<Entity> = (drawn.chunks.values())
            .flat_map(|(_, entities)| entities.clone())
            .collect();
        let waiting = drawn.waiting.iter().map(|(chunk, _)| *chunk).collect();
        // Each mesh in the world is some chunk's, and none is missing.
        let mut meshes = world.query_filtered::<Entity, With<RoadChunk>>();
        assert_eq!(meshes.iter(world).collect::<BTreeSet<_>>(), entities);
        waiting
    }

    #[test]
    fn a_change_is_drawn_a_chunk_a_frame_and_what_nobody_sees_later() {
        // The player looks at their own town. The opponent's is far off.
        let mut session = SimSession::default();
        session.start_skirmish(
            crate::session::DEFAULT_TICK_RATE,
            crate::session::DEFAULT_SEED,
            &shared::SkirmishSetup {
                ai_opponents: 1,
                ..Default::default()
            },
        );
        let mut snapshot = session.current.clone().unwrap();
        let towns: Vec<_> = (snapshot.entities.iter())
            .filter(|e| e.entity_type == shared::EntityType::Building(BuildingType::TownCenter))
            .cloned()
            .collect();
        let [mine, theirs] = &towns[..] else {
            panic!("{} town centers", towns.len());
        };
        let home = grid_to_screen(mine.position[0], mine.position[2]);
        let away = home.distance(grid_to_screen(theirs.position[0], theirs.position[2]));
        let mut world = World::new();
        world.insert_non_send(session);
        world.insert_resource(RoadArt {
            materials: vec![Handle::default(); usize::from(ERAS)],
        });
        world.init_resource::<DrawnRoads>();
        world.init_resource::<Assets<Mesh>>();
        world.spawn((
            MainCamera,
            Transform::from_translation(home.extend(0.0)),
            Projection::Orthographic(OrthographicProjection {
                area: Rect::from_center_size(Vec2::ZERO, Vec2::new(800.0, 500.0)),
                ..OrthographicProjection::default_2d()
            }),
        ));
        let mut schedule = Schedule::default();
        schedule.add_systems(update_roads);

        // As the match opens, all of it at once.
        assert_eq!(next_frame(&mut world, &mut schedule), []);
        assert!(world.resource::<DrawnRoads>().chunks.len() > 1);

        // Then a library goes up in both towns.
        for (id, town) in [(90_001, mine), (90_002, theirs)] {
            let mut library = town.clone();
            library.id = shared::EntityId(id);
            library.entity_type = shared::EntityType::Building(BuildingType::Library);
            library.position[0] += 8.0;
            snapshot.entities.push(library);
        }
        world.non_send_mut::<SimSession>().show(snapshot, false);
        let seen = |chunk: &(i32, i32)| {
            let middle = grid_to_screen(chunk.0 as f32 + 0.5, chunk.1 as f32 + 0.5) * CHUNK as f32;
            middle.distance(home) < away / 2.0
        };
        let mut waiting = next_frame(&mut world, &mut schedule);
        let mut turns = 1;
        while waiting.iter().any(seen) {
            let now = next_frame(&mut world, &mut schedule);
            assert_eq!(now.len() + 1, waiting.len());
            waiting = now;
            turns += 1;
        }
        assert!(turns > 1, "the whole town in one frame");
        // Nobody sees the rest, which can wait for a while.
        assert!(!waiting.is_empty());
        for _ in 1..UNSEEN_EVERY {
            assert_eq!(next_frame(&mut world, &mut schedule), waiting);
        }
        assert!(next_frame(&mut world, &mut schedule).len() < waiting.len());
        // Looked at, it is drawn right away.
        let mut camera = world.query_filtered::<&mut Transform, With<MainCamera>>();
        let there = grid_to_screen(theirs.position[0], theirs.position[2]);
        camera.single_mut(&mut world).unwrap().translation = there.extend(0.0);
        for _ in 1..waiting.len() {
            next_frame(&mut world, &mut schedule);
        }
        // In the end it is what a match that opened like this would show.
        let prints = |world: &World| -> BTreeMap<_, _> {
            let drawn = world.resource::<DrawnRoads>();
            assert!(drawn.waiting.is_empty());
            (drawn.chunks.iter())
                .map(|(chunk, (print, entities))| (*chunk, (*print, entities.len())))
                .collect()
        };
        let late = prints(&world);
        world.run_system_cached(teardown_roads).unwrap();
        assert_eq!(next_frame(&mut world, &mut schedule), []);
        assert_eq!(prints(&world), late);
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
        let mesh = chunk_mesh(&shape, (0, 0), |_| true).expect("roads in the first chunk");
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
        let without = chunk_prints(&RoadShape::new(&ring, &alone, |_, _| false), &|_, _| 1);
        assert_ne!(chunk_prints(&shape, &|_, _| 1)[&(0, 0)], without[&(0, 0)]);
    }

    /// The triangles of a mesh, each as its corners' positions (as bits),
    /// in order.
    fn triangles(mesh: &Mesh) -> BTreeSet<[[u32; 2]; 3]> {
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("no positions");
        };
        let Some(Indices::U32(indices)) = mesh.indices() else {
            panic!("no indices");
        };
        let at = |i: u32| {
            let p = positions[i as usize];
            [p[0].to_bits(), p[1].to_bits()]
        };
        indices
            .chunks(3)
            .map(|t| [at(t[0]), at(t[1]), at(t[2])])
            .collect()
    }

    #[test]
    fn a_chunk_split_between_eras_puts_every_cell_in_one_mesh() {
        // A road across a chunk whose west half is one owner's, the east
        // half another's, and the far end a third's, the owners in
        // different eras.
        let roads = line((0..24).map(|x| (x, 0)));
        let none = Buildings::new();
        let shape = RoadShape::new(&roads, &none, |_, _| false);
        let era = |x: i32| match x {
            ..=7 => 1,
            8..=15 => 3,
            _ => 4,
        };
        let whole = triangles(&chunk_mesh(&shape, (0, 0), |_| true).expect("a road"));
        let mut union = BTreeSet::new();
        let mut total = 0;
        for want in [1, 3, 4] {
            let keep = |(x, _): (i32, i32)| era(x) == want;
            let part = triangles(&chunk_mesh(&shape, (0, 0), keep).expect("a part"));
            assert!(union.is_disjoint(&part), "era {want} shares a cell");
            total += part.len();
            union.extend(part);
        }
        assert_eq!(total, union.len());
        assert_eq!(union, whole);
        // A cell in the first era's tiles is not in a later era's mesh.
        let first = triangles(&chunk_mesh(&shape, (0, 0), |(x, _)| era(x) == 1).unwrap());
        let last = triangles(&chunk_mesh(&shape, (0, 0), |(x, _)| era(x) == 4).unwrap());
        assert!(first.is_disjoint(&last));
        assert!(first.len() < whole.len() && last.len() < whole.len());
        // And an era with no tiles has no mesh.
        assert!(chunk_mesh(&shape, (0, 0), |(x, _)| x > 100).is_none());
    }

    #[test]
    fn a_chunks_print_follows_the_era_of_its_roads_owner() {
        let none = Buildings::new();
        let roads = line((0..5).map(|x| (x, 0)).chain([(100, 100)]));
        let shape = RoadShape::new(&roads, &none, |_, _| false);
        let before = chunk_prints(&shape, &|_, _| 1);
        // The player holding the far road's land reaches the next era.
        let after = chunk_prints(&shape, &|x, _| if x >= 64 { 2 } else { 1 });
        assert_eq!(before[&(0, 0)], after[&(0, 0)]);
        assert_ne!(before[&(3, 3)], after[&(3, 3)]);
        // The land changing hands is the same as its era changing.
        let handed = chunk_prints(&shape, &|x, _| if x >= 64 { 3 } else { 1 });
        assert_ne!(handed[&(3, 3)], after[&(3, 3)]);
        // A border moving past a road changes the chunk it shapes.
        let near = chunk_prints(&shape, &|x, _| if (3..64).contains(&x) { 2 } else { 1 });
        assert_ne!(near[&(0, 0)], before[&(0, 0)]);
        assert_eq!(near[&(3, 3)], before[&(3, 3)]);
    }

    #[test]
    fn the_gravel_base_is_unchanged() {
        // The rural mix uses the original gravel texture.
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for byte in gravel_texels(64) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        assert_eq!(hash, 0x677b_82d5_1fed_271b);
    }

    #[test]
    fn the_industrial_road_is_red_brick() {
        let texels = paving::texels(64, 3);
        let mut mean = [0.0f32; 3];
        for t in texels.chunks(4) {
            for c in 0..3 {
                mean[c] += f32::from(t[c]) / (64.0 * 64.0);
            }
        }
        // Clearly red: red well over green over blue.
        assert!(mean[0] > mean[1] + 30.0 && mean[1] > mean[2], "{mean:?}");
    }

    #[test]
    fn country_textures_supply_noise_for_broken_edges() {
        for texels in [sand_texels(64), gravel_texels(64)] {
            let alpha: Vec<u8> = texels.chunks(4).map(|t| t[3]).collect();
            assert!(alpha.iter().any(|&a| a < 100) && alpha.iter().any(|&a| a > 156));
        }
    }

    #[test]
    fn the_texture_is_earthy_and_tiles_seamlessly() {
        let size = 64;
        let texels = gravel_texels(size);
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
