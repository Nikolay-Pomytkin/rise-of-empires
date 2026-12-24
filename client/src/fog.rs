//! Fog of war, for the local player.
//!
//! Each tile is unexplored (black), explored (dimmed: terrain and resources
//! show, enemy units and buildings don't), or in sight (fully visible). Sight
//! comes from the player's own units and buildings. Tiles stay explored once
//! seen.
//!
//! The texture has one texel per tile, filtered linearly, so its edges are
//! only as smooth as the values in it: a tile that is simply on or off draws a
//! staircase, and a value that curves with distance draws ripples a tile
//! apart. So every edge fades linearly with distance over a few tiles, which
//! the filtering reproduces: sight around its radius, and your own territory
//! inside its border. A tile remembers how far it was ever seen rather than
//! just whether it was, so what has been explored keeps the same soft edge.
//!
//! It is drawn with its own shader ([`FogMaterial`], `assets/shaders/fog.wesl`):
//! unexplored land is covered by clouds, a map or a shroud. Explored land
//! out of sight is dimmed. All three use the same information.
//!
//! The fog is presentation, like the rest of the client: every client runs the
//! whole deterministic sim, so the fog only decides what this player is shown.
//! It never feeds back into the sim. It updates once per sim tick, from the
//! latest snapshot, and only where a viewer came, went or moved: late in a
//! match hundreds of units and buildings see, and most stand still.

use std::collections::HashSet;

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::NonSend;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, Origin3d, TexelCopyBufferLayout, TexelCopyTextureInfo, TextureDimension,
    TextureFormat,
};
use bevy::render::renderer::RenderQueue;
use bevy::render::texture::GpuImage;
use bevy::render::{ExtractSchedule, MainWorld, Render, RenderApp, RenderSystems};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin};
use shared::{EntityType, PlayerId, WorldSnapshot};

use crate::game_state::GameState;
use crate::input::SelectionState;
use crate::iso::grid_to_screen;
use crate::render::{features, fractal, layers};
use crate::session::SimSession;
use crate::settings::{FogStyle, Settings};

/// Fog darkness over explored tiles that nothing currently sees.
const EXPLORED_SHADE: f32 = 0.5;

/// Width of the fade at an edge of the fog, in tiles. It is centred on the
/// edge (a sight radius, a border), so what counts as in sight or explored
/// is unchanged.
const FADE: f32 = 3.0;

/// How clear the fog is `inside` tiles inside an edge (negative: outside):
/// 0.5 on the edge, rising linearly to 1 half a [`FADE`] in.
fn fade(inside: f32) -> f32 {
    (inside / FADE + 0.5).clamp(0.0, 1.0)
}

/// How much of a tile is in sight of a viewer `distance` tiles away that
/// sees `radius` tiles.
fn sight_amount(radius: f32, distance: f32) -> f32 {
    fade(radius - distance)
}

/// How far grid point `p` is inside `player`'s territory, in tiles (negative
/// outside). Follow the same town and frontier priorities as the simulation,
/// with a continuous distance for the fade.
pub(crate) fn inside_territory(claims: &[shared::Claim], player: PlayerId, p: Vec2) -> f32 {
    let mut best = f32::NEG_INFINITY;
    for own in claims.iter().filter(|c| c.owner == player) {
        let at = Vec2::new(own.x, own.z);
        let d = p.distance(at);
        let mut inside = own.radius - d;
        for other in claims.iter().filter(|c| c.owner != player) {
            let there = Vec2::new(other.x, other.z);
            // Castles fill neutral ground only. A town always wins, then
            // the earlier castle. Only towns split overlap by distance.
            if !own.is_city() || !other.is_city() {
                if other.priority() < own.priority() {
                    inside = inside.min(p.distance(there) - other.radius);
                }
                continue;
            }
            let e = p.distance(there);
            // Distance to the line half way between the two claims,
            // positive on our side; and how far outside the other's reach.
            let half_way = (e * e - d * d) / (2.0 * at.distance(there).max(1e-3));
            inside = inside.min(half_way.max(e - other.radius));
        }
        best = best.max(inside);
    }
    best
}

/// A rectangle of tiles: its first column and row, then its last.
type Area = (usize, usize, usize, usize);

/// How wide the squares are that sight is worked out in, in tiles
/// ([`FogOfWar::restamp`]).
const BLOCK: usize = 32;

/// How far from the frontier the unexplored side is shaded, in tiles
/// ([`mark_edge`]).
const EDGE: usize = 12;

pub struct FogPlugin;

impl Plugin for FogPlugin {
    fn build(&self, app: &mut App) {
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .init_resource::<FogPatches>()
                .add_systems(ExtractSchedule, take_patches)
                .add_systems(Render, upload_patches.in_set(RenderSystems::Queue));
        }
        app.init_resource::<FogPatches>()
            .add_plugins(Material2dPlugin::<FogMaterial>::default())
            .add_systems(
                Update,
                update_fog
                    .after(crate::session::drive_sim)
                    .before(crate::presentation::sync_presentation)
                    .run_if(in_state(GameState::InGame).or_else(in_state(GameState::Paused))),
            );
    }
}

/// The parts of the fog's texture that changed, on their way to the graphics
/// card. Marking the image changed instead would make the whole texture anew,
/// twenty times a second.
#[derive(Resource, Default)]
pub(crate) struct FogPatches {
    image: AssetId<Image>,
    parts: Vec<Patch>,
}

struct Patch {
    at: UVec2,
    size: UVec2,
    pixels: Vec<u8>,
}

impl Patch {
    /// What `image`, `side` tiles across, shows in `area`.
    fn cut(image: &Image, side: usize, (c0, r0, c1, r1): Area) -> Option<Self> {
        let data = image.data.as_ref()?;
        let size = UVec2::new((c1 - c0 + 1) as u32, (r1 - r0 + 1) as u32);
        let mut pixels = Vec::with_capacity((size.x * size.y * 4) as usize);
        for row in r0..=r1 {
            let from = (row * side + c0) * 4;
            pixels.extend_from_slice(&data[from..from + size.x as usize * 4]);
        }
        Some(Self {
            at: UVec2::new(c0 as u32, r0 as u32),
            size,
            pixels,
        })
    }
}

fn take_patches(mut main: ResMut<MainWorld>, mut patches: ResMut<FogPatches>) {
    let mut new = main.resource_mut::<FogPatches>();
    if new.parts.is_empty() {
        return;
    }
    if patches.image != new.image {
        // Another match's fog.
        patches.image = new.image;
        patches.parts.clear();
    }
    patches.parts.append(&mut new.parts);
}

fn upload_patches(
    mut patches: ResMut<FogPatches>,
    images: Res<RenderAssets<GpuImage>>,
    queue: Res<RenderQueue>,
) {
    let Some(image) = images.get(patches.image) else {
        return;
    };
    for patch in patches.parts.drain(..) {
        queue.write_texture(
            TexelCopyTextureInfo {
                origin: Origin3d {
                    x: patch.at.x,
                    y: patch.at.y,
                    z: 0,
                },
                ..image.texture.as_image_copy()
            },
            &patch.pixels,
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(patch.size.x * 4),
                rows_per_image: None,
            },
            Extent3d {
                width: patch.size.x,
                height: patch.size.y,
                depth_or_array_layers: 1,
            },
        );
    }
}

/// What the local player knows about one spot on the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Knowledge {
    Unexplored,
    /// Seen before, not in sight now.
    Explored,
    InSight,
}

/// Marker for the fog overlay mesh.
#[derive(Component)]
pub struct FogLayer;

/// What the fog overlay is drawn with (`assets/shaders/fog.wesl`).
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct FogMaterial {
    /// Map side in tiles, style, match time in seconds, unused.
    #[uniform(0)]
    pub params: Vec4,
    /// [`FogOfWar::image`].
    #[texture(1)]
    #[sampler(2)]
    pub fog: Handle<Image>,
    #[texture(3)]
    #[sampler(4)]
    pub weather: Handle<Image>,
}

impl Material2d for FogMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/fog.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

#[derive(Resource)]
pub struct FogOfWar {
    half: i32,
    side: usize,
    /// How far each tile has ever been seen, 0..=1: explored from 0.5, and
    /// softer values around the edges of what was seen.
    explored: Vec<f32>,
    /// How much each tile is in sight this tick, 0..=1 (soft at the edges).
    sight: Vec<f32>,
    /// Who saw what at the last update, as grid position and sight radius.
    viewers: Vec<(Vec2, f32)>,
    last_tick: Option<u64>,
    image: Handle<Image>,
    /// The overlay's material. Touched whenever the image changes: a 2D
    /// material keeps its texture binding until the material itself changes.
    material: Handle<FogMaterial>,
    /// Debug: show everything.
    pub reveal_all: bool,
    /// The local player holds the Cosmodrome: they see the whole map, and
    /// it stays explored once the wonder is gone, as the sim's exploration
    /// has it. Worked out from their modifiers each snapshot.
    pub reveals_map: bool,
    /// What [`FogOfWar::revealed`] was when the fog was last painted.
    shown_revealed: bool,
    /// The borders last marked explored (see [`FogOfWar::explore_territory`]).
    explored_claims: Vec<shared::Claim>,
}

impl FogOfWar {
    pub(crate) fn new(half: i32, image: Handle<Image>, material: Handle<FogMaterial>) -> Self {
        let side = (half * 2 + 1) as usize;
        Self {
            half,
            side,
            explored: vec![0.0; side * side],
            sight: vec![0.0; side * side],
            viewers: Vec::new(),
            last_tick: None,
            image,
            material,
            reveal_all: false,
            reveals_map: false,
            shown_revealed: false,
            explored_claims: Vec::new(),
        }
    }

    /// The fog texture: one texel per tile, alpha is how deep the fog is.
    /// The minimap draws it too, so it is uploaded once and always current.
    pub fn image(&self) -> &Handle<Image> {
        &self.image
    }

    fn index(&self, x: i32, z: i32) -> Option<usize> {
        let (col, row) = (x + self.half, z + self.half);
        let side = self.side as i32;
        (col >= 0 && row >= 0 && col < side && row < side)
            .then(|| row as usize * self.side + col as usize)
    }

    /// Whether the whole map is shown: by the debug checkbox, or because
    /// the local player holds the Cosmodrome. Code that asks whether a thing
    /// may be seen asks this, never `reveal_all`.
    pub fn revealed(&self) -> bool {
        self.reveal_all || self.reveals_map
    }

    /// Start from what the player had explored when a match was saved:
    /// every tile `seen` says they had seen, as the sim keeps it (by the
    /// rule this fog explores by). The soft edges are not kept: they come
    /// back wherever the player looks again.
    fn remember(&mut self, seen: impl Fn(i32, i32) -> bool) {
        for z in -self.half..=self.half {
            for x in -self.half..=self.half {
                if let Some(i) = self.index(x, z).filter(|_| seen(x, z)) {
                    self.explored[i] = 1.0;
                }
            }
        }
    }

    /// Forget everything explored and in sight: the fog is drawn again from
    /// what the sim says the local player has seen (a replay seen through
    /// another player's eyes, or jumped ahead).
    pub fn forget(&mut self) {
        self.explored.fill(0.0);
        self.sight.fill(0.0);
        self.viewers.clear();
        self.last_tick = None;
        self.explored_claims.clear();
    }

    /// While the Cosmodrome holds, every tile is explored, so that once it
    /// is lost the map stays explored, as the sim's exploration keeps it,
    /// and live sight is the player's own again. Returns true if anything
    /// changed.
    fn explore_everything(&mut self) -> bool {
        if self.explored.iter().all(|&e| e >= 1.0) {
            return false;
        }
        self.explored.fill(1.0);
        true
    }

    /// What the player knows about grid tile (x, z).
    pub fn tile(&self, x: i32, z: i32) -> Knowledge {
        if self.revealed() {
            return Knowledge::InSight;
        }
        match self.index(x, z) {
            Some(i) if self.sight[i] >= 0.5 => Knowledge::InSight,
            Some(i) if self.explored[i] >= 0.5 => Knowledge::Explored,
            _ => Knowledge::Unexplored,
        }
    }

    /// What the player knows about grid position (x, z).
    pub fn at(&self, x: f32, z: f32) -> Knowledge {
        self.tile((x + 0.5).floor() as i32, (z + 0.5).floor() as i32)
    }

    /// Whether the player may see an entity: their own always; neutral ones
    /// (resources) once explored; other players' only while in sight.
    /// Snapshots give resources the neutral player as their owner.
    pub fn shows(&self, viewer: PlayerId, owner: Option<PlayerId>, x: f32, z: f32) -> bool {
        if self.revealed() {
            return true;
        }
        match owner {
            Some(owner) if owner == viewer => true,
            None => self.at(x, z) != Knowledge::Unexplored,
            Some(owner) if owner.is_neutral() => self.at(x, z) != Knowledge::Unexplored,
            Some(_) => self.at(x, z) == Knowledge::InSight,
        }
    }

    /// Whether any tile within `margin` tiles of grid position (x, z) has
    /// been explored (or the whole map is revealed): something there is
    /// about to come into view.
    pub fn explored_near(&self, x: f32, z: f32, margin: i32) -> bool {
        if self.revealed() {
            return true;
        }
        let (cx, cz) = ((x + 0.5).floor() as i32, (z + 0.5).floor() as i32);
        (cz - margin..=cz + margin).any(|tz| {
            (cx - margin..=cx + margin).any(|tx| {
                self.index(tx, tz)
                    .is_some_and(|i| self.explored[i] >= 0.5 || self.sight[i] >= 0.5)
            })
        })
    }

    /// Whether the player may see `owner`'s border at grid position (x, z):
    /// all of their own, and anyone else's where they have explored. A rival
    /// across the sea is not given away before it is found.
    pub fn shows_border(&self, viewer: PlayerId, owner: PlayerId, x: f32, z: f32) -> bool {
        owner == viewer || self.at(x, z) != Knowledge::Unexplored
    }

    /// Mark everything inside `player`'s borders explored: you know your own
    /// land. Its edge fades out like the edge of sight. Returns true if
    /// anything changed. Cheap when the borders haven't changed since the last
    /// call.
    fn explore_territory(&mut self, territory: &shared::Territory, player: PlayerId) -> bool {
        if territory.claims() == self.explored_claims.as_slice() {
            return false;
        }
        self.explored_claims = territory.claims().to_vec();
        let claims = territory.claims();
        let mut changed = false;
        for own in claims.iter().filter(|c| c.owner == player) {
            let reach = (own.radius + FADE / 2.0).ceil() as i32 + 1;
            let (cx, cz) = (own.x.round() as i32, own.z.round() as i32);
            for z in (cz - reach).max(-self.half)..=(cz + reach).min(self.half) {
                for x in (cx - reach).max(-self.half)..=(cx + reach).min(self.half) {
                    let amount = fade(inside_territory(
                        claims,
                        player,
                        Vec2::new(x as f32, z as f32),
                    ));
                    let i = self.index(x, z).expect("on the map");
                    if amount > self.explored[i] {
                        self.explored[i] = amount;
                        changed = true;
                    }
                }
            }
        }
        changed
    }

    /// Fog opacity of one tile, 0 (clear) ..= 1 (black).
    pub fn shade(&self, index: usize) -> f32 {
        if self.revealed() {
            return 0.0;
        }
        // Black where never seen, dimmed where explored, clear in sight,
        // with the in-between values blending across the edges.
        let base = 1.0 - self.explored[index] * (1.0 - EXPLORED_SHADE);
        base * (1.0 - self.sight[index])
    }

    /// The tiles that a viewer sees anything of.
    fn reach(&self, (at, radius): (Vec2, f32)) -> Area {
        let reach = (radius + FADE / 2.0).ceil() as i32 + 1;
        let on = |tile: i32| (tile + self.half).clamp(0, self.side as i32 - 1) as usize;
        let (x, z) = (at.x.round() as i32, at.y.round() as i32);
        (on(x - reach), on(z - reach), on(x + reach), on(z + reach))
    }

    /// Bring sight up to date with `viewers` (grid position, sight radius in
    /// tiles). It is worked out again only in the blocks that one who came,
    /// went or moved can see into. Returns those, the ones side by side in
    /// one area.
    pub(crate) fn restamp(&mut self, viewers: &[(Vec2, f32)]) -> Vec<Area> {
        let key = |&(at, radius): &(Vec2, f32)| [at.x, at.y, radius].map(f32::to_bits);
        let before: HashSet<_> = self.viewers.iter().map(key).collect();
        let now: HashSet<_> = viewers.iter().map(key).collect();
        let gone = self.viewers.iter().filter(|v| !now.contains(&key(v)));
        let new = viewers.iter().filter(|v| !before.contains(&key(v)));
        let across = self.side.div_ceil(BLOCK);
        let mut stale = vec![false; across * across];
        for &viewer in gone.chain(new) {
            let (c0, r0, c1, r1) = self.reach(viewer);
            for row in r0 / BLOCK..=r1 / BLOCK {
                stale[row * across..][c0 / BLOCK..=c1 / BLOCK].fill(true);
            }
        }
        self.viewers = viewers.to_vec();

        let mut areas = Vec::new();
        let last = |block: usize| ((block + 1) * BLOCK).min(self.side) - 1;
        for (row, blocks) in stale.chunks_exact(across).enumerate() {
            let mut col = 0;
            for run in blocks.chunk_by(|a, b| a == b) {
                if run[0] {
                    let end = col + run.len() - 1;
                    areas.push((col * BLOCK, row * BLOCK, last(end), last(row)));
                }
                col += run.len();
            }
        }
        let reaches: Vec<_> = viewers.iter().map(|&v| (v, self.reach(v))).collect();
        for &(a0, b0, a1, b1) in &areas {
            for row in b0..=b1 {
                self.sight[row * self.side + a0..=row * self.side + a1].fill(0.0);
            }
            for &((at, radius), (c0, r0, c1, r1)) in &reaches {
                for row in r0.max(b0)..=r1.min(b1) {
                    for col in c0.max(a0)..=c1.min(a1) {
                        let tile = IVec2::new(col as i32, row as i32) - self.half;
                        let amount = sight_amount(radius, tile.as_vec2().distance(at));
                        if amount > 0.0 {
                            let i = row * self.side + col;
                            self.sight[i] = self.sight[i].max(amount);
                            self.explored[i] = self.explored[i].max(amount);
                        }
                    }
                }
            }
        }
        areas
    }

    /// Red and green keep memory separate from live sight. Alpha is the
    /// minimap's original dimming. Blue shades the opaque side of the edge.
    fn paint(&self, image: &mut Image, area: Area, reset: bool) {
        let Some(data) = image.data.as_mut() else {
            return;
        };
        // On a replay seek or player switch the previous player's coast
        // must disappear, including where the new player has no viewers.
        if reset {
            data.fill(0);
        }
        let (c0, r0, c1, r1) = area;
        for row in r0..=r1 {
            for col in c0..=c1 {
                let i = row * self.side + col;
                let known = (self.explored[i] * 255.0).round() as u8;
                // Exploration only grows between resets. Stamp each new
                // frontier tile once, even if it leaves sight immediately.
                if known >= 128 && data[i * 4] < 128 && self.on_frontier(i, col) {
                    mark_edge(data, self.side, col, row);
                }
                data[i * 4] = known;
                data[i * 4 + 1] = (self.sight[i] * 255.0).round() as u8;
                data[i * 4 + 3] = (self.shade(i) * 255.0).round() as u8;
            }
        }
    }

    /// Every tile that painting `area` may change: a frontier in it shades the
    /// ground beyond.
    fn shaded_from(&self, (c0, r0, c1, r1): Area) -> Area {
        let last = self.side - 1;
        (
            c0.saturating_sub(EDGE),
            r0.saturating_sub(EDGE),
            (c1 + EDGE).min(last),
            (r1 + EDGE).min(last),
        )
    }

    fn on_frontier(&self, i: usize, col: usize) -> bool {
        (col > 0 && self.explored[i - 1] < 0.5)
            || (col + 1 < self.side && self.explored[i + 1] < 0.5)
            || (i >= self.side && self.explored[i - self.side] < 0.5)
            || (i + self.side < self.explored.len() && self.explored[i + self.side] < 0.5)
    }
}

/// Distance to the nearest known tile, fading to zero over [`EDGE`] tiles.
/// It never affects opacity, the minimap or knowledge. No map-wide blur.
fn mark_edge(data: &mut [u8], side: usize, x: usize, y: usize) {
    for row in y.saturating_sub(EDGE)..=(y + EDGE).min(side - 1) {
        for col in x.saturating_sub(EDGE)..=(x + EDGE).min(side - 1) {
            let d2 = row.abs_diff(y).pow(2) + col.abs_diff(x).pow(2);
            if d2 < EDGE * EDGE {
                let proximity = (255.0 * (1.0 - (d2 as f32).sqrt() / EDGE as f32)).round() as u8;
                let channel = &mut data[(row * side + col) * 4 + 2];
                *channel = (*channel).max(proximity);
            }
        }
    }
}

/// One small seamless tile per match. Reuse the road texture generator so
/// rolling clouds and engraved lines need no per-pixel fractal noise loop.
fn weather_tile() -> Image {
    const N: usize = 256;
    let mut texels = Vec::with_capacity(N * N * 4);
    for y in 0..N {
        for x in 0..N {
            let u = x as f32;
            let v = y as f32;
            let noise = |cells, octaves, seed| {
                (fractal(u, v, N, cells, octaves, seed) * 255.0).round() as u8
            };
            texels.extend([
                noise(5, 5, 923),
                noise(7, 4, 237),
                ((1.0 - features(u, v, N, 7, 401).0).clamp(0.0, 1.0) * 255.0).round() as u8,
                noise(95, 2, 83),
            ]);
        }
    }
    let mut tile = Image::new(
        Extent3d {
            width: N as u32,
            height: N as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        texels,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    tile.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
    tile
}

/// Create the fog resource and its overlay mesh for a map of `half` tiles.
pub fn spawn_fog(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<FogMaterial>,
    images: &mut Assets<Image>,
    half: i32,
) {
    let side = (half * 2 + 1) as u32;
    // One linearly filtered texel per tile. Start completely obscured.
    let mut image = Image::new_fill(
        Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0, 0, 0, 255],
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    let image = images.add(image);

    // One quad over the whole map. Texel (col, row) is grid tile
    // (col - half, row - half); the quad's corners are the map's outer edges.
    let edge = half as f32 + 0.5;
    let corners = [(-edge, -edge), (edge, -edge), (edge, edge), (-edge, edge)];
    let positions: Vec<[f32; 3]> = corners
        .iter()
        .map(|&(x, z)| grid_to_screen(x, z).extend(0.0).to_array())
        .collect();
    let uvs = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
    let material = materials.add(FogMaterial {
        params: Vec4::new(side as f32, 0.0, 0.0, 0.0),
        fog: image.clone(),
        weather: images.add(weather_tile()),
    });
    commands.spawn((
        FogLayer,
        Mesh2d(meshes.add(mesh)),
        MeshMaterial2d(material.clone()),
        Transform::from_xyz(0.0, 0.0, layers::FOG),
    ));
    commands.insert_resource(FogOfWar::new(half, image, material));
}

/// What the player's own units and buildings see, and what everyone sees
/// of every finished wonder (the wonder and the land right around it, as
/// the sim's exploration has it): (grid position, sight).
fn viewers(snapshot: &WorldSnapshot, session: &SimSession, player: PlayerId) -> Vec<(Vec2, f32)> {
    let info = session.info.as_ref();
    snapshot
        .entities
        .iter()
        .filter_map(|entity| {
            let at = Vec2::new(entity.position[0], entity.position[2]);
            if entity.owner != Some(player) {
                let EntityType::Building(building) = entity.entity_type else {
                    return None;
                };
                if entity.construction.is_some() {
                    return None;
                }
                return Some((at, info?.building_def(building)?.revealed_radius()?));
            }
            let sight = match entity.entity_type {
                EntityType::Unit(unit) => info?.unit_def_of(entity.owner, unit)?.sight,
                EntityType::Building(building) => info?.building_def(building)?.sight,
                EntityType::ResourceNode(_) => return None,
            };
            Some((at, sight))
        })
        .collect()
}

pub(crate) fn update_fog(
    fog: Option<ResMut<FogOfWar>>,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    settings: Res<Settings>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<FogMaterial>>,
    mut patches: ResMut<FogPatches>,
) {
    let Some(mut fog) = fog else {
        return;
    };
    let Some(snapshot) = session.current.as_ref() else {
        return;
    };
    let new_tick = fog.last_tick != Some(snapshot.tick);
    if new_tick {
        // The Cosmodrome's holder sees everything.
        fog.reveals_map = session.info.as_ref().is_some_and(|info| {
            snapshot
                .players
                .iter()
                .find(|p| p.id == selection.active_player)
                .is_some_and(|player| info.modifiers(player, snapshot).reveals_map)
        });
    }
    let toggled = fog.revealed() != fog.shown_revealed;
    // Mutating the material also rebinds the image when its contents
    // change. A style change must work even while the match is paused.
    if new_tick || toggled || settings.is_changed() {
        if let Some(mut mat) = materials.get_mut(&fog.material) {
            mat.params.y = match settings.fog_style {
                FogStyle::Clouds => 0.0,
                FogStyle::Atlas => 1.0,
                FogStyle::Shroud => 2.0,
            };
            mat.params.z = snapshot.tick as f32 / session.tick_rate.max(1) as f32;
        }
    }
    if !new_tick && !toggled {
        return;
    }
    // A saved match carried on, or one played on before it was shown: the
    // map the player had explored is still explored. Asked of the sim once,
    // when the fog is new; after that the fog goes by the snapshots, as in
    // any match.
    let reset = fog.last_tick.is_none();
    let remembered = reset && (session.loaded || session.prepared || session.watching());
    if remembered {
        if let Some(runtime) = session.runtime.as_ref() {
            let player = selection.active_player;
            fog.remember(|x, z| runtime.has_seen(player, x, z));
        }
    }
    fog.last_tick = Some(snapshot.tick);

    let viewers = viewers(snapshot, &session, selection.active_player);
    let areas = fog.restamp(&viewers);
    let borders_explored = session
        .info
        .as_ref()
        .is_some_and(|info| fog.explore_territory(info.territory(), selection.active_player));
    let everything_explored = fog.reveals_map && fog.explore_everything();
    if toggled || reset || borders_explored || everything_explored {
        fog.shown_revealed = fog.revealed();
        // All of it, in a texture made anew. (The material was touched above,
        // so it takes that one up.)
        if let Some(mut image) = images.get_mut(&fog.image) {
            fog.paint(&mut image, (0, 0, fog.side - 1, fog.side - 1), reset);
        }
        return;
    }
    let Some(image) = images.get_mut_untracked(&fog.image) else {
        return;
    };
    patches.image = fog.image.id();
    for area in areas {
        fog.paint(image, area, false);
        let part = Patch::cut(image, fog.side, fog.shaded_from(area));
        patches.parts.extend(part);
    }
}

/// Remove the fog when a match ends.
pub fn teardown_fog(mut commands: Commands, layers: Query<Entity, With<FogLayer>>) {
    for entity in &layers {
        commands.entity(entity).despawn();
    }
    commands.remove_resource::<FogOfWar>();
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{AiDifficulty, BuildingType, EntityId, SkirmishSetup};

    #[test]
    fn everyone_sees_a_finished_wonder_and_no_one_a_rivals_foundation() {
        let mut session = SimSession::default();
        let setup = SkirmishSetup::against_ai(1, AiDifficulty::Easy);
        session.start_skirmish(
            crate::session::DEFAULT_TICK_RATE,
            crate::session::DEFAULT_SEED,
            &setup,
        );
        let mut snapshot = session.current.clone().unwrap();
        let rival = PlayerId(2);
        let mut wonder = snapshot
            .entities
            .iter()
            .find(|e| e.owner == Some(rival))
            .cloned()
            .unwrap();
        wonder.id = EntityId::new(9_000);
        wonder.entity_type = EntityType::Building(BuildingType::GreatPyramid);
        wonder.position = [40.0, 0.0, -30.0];
        wonder.construction = None;
        snapshot.entities.push(wonder.clone());
        let def = session
            .info
            .as_ref()
            .unwrap()
            .building_def(BuildingType::GreatPyramid)
            .unwrap()
            .clone();
        let at = Vec2::new(40.0, -30.0);
        let reach = def.revealed_radius().unwrap();
        assert_eq!(reach, 6.0 / 2.0 + shared::WONDER_REVEAL_MARGIN);

        // Player 1 sees the rival's wonder and the land right round it, but
        // with no more reach than that.
        let seen = viewers(&snapshot, &session, PlayerId::PLAYER_1);
        assert!(seen.contains(&(at, reach)));
        // Its owner sees it as any building of theirs, by its sight.
        assert!(viewers(&snapshot, &session, rival).contains(&(at, def.sight)));

        // A foundation is seen only by its owner.
        snapshot.entities.last_mut().unwrap().construction = Some(0.5);
        let seen = viewers(&snapshot, &session, PlayerId::PLAYER_1);
        assert!(!seen.iter().any(|&(p, _)| p == at));
    }

    fn fog(half: i32) -> FogOfWar {
        FogOfWar::new(half, Handle::default(), Handle::default())
    }

    #[test]
    fn live_sight_and_memory_share_one_mask_without_exposing_the_frontier() {
        let mut fog = fog(20);
        let all = (0, 0, 40, 40);
        let mut image = Image::new_fill(
            Extent3d {
                width: 41,
                height: 41,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            &[0, 0, 0, 255],
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::MAIN_WORLD,
        );
        let pixel = |image: &Image, x: usize| -> [u8; 4] {
            let offset = (20 * 41 + x) * 4;
            image.data.as_ref().unwrap()[offset..offset + 4]
                .try_into()
                .unwrap()
        };
        fog.restamp(&[(Vec2::ZERO, 4.0)]);
        fog.paint(&mut image, all, true);
        let [known, live, _, alpha] = pixel(&image, 20);
        assert_eq!((known, live, alpha), (255, 255, 0));
        let [known, live, near, alpha] = pixel(&image, 28);
        assert!(near > 0);
        assert_eq!((known, live, alpha), (0, 0, 255));
        assert_eq!(pixel(&image, 40), [0, 0, 0, 255]);

        for changed in fog.restamp(&[(Vec2::new(-20., 0.), 4.)]) {
            fog.paint(&mut image, changed, false);
        }
        let [known, live, _, alpha] = pixel(&image, 20);
        assert_eq!((known, live, alpha), (255, 0, 128));
        assert_eq!(pixel(&image, 0)[3], 0);
        assert_eq!(pixel(&image, 28), [0, 0, near, 255]);

        fog.reveal_all = true;
        fog.paint(&mut image, all, false);
        assert_eq!(pixel(&image, 28), [0, 0, near, 0]);
        fog.reveal_all = false;
        fog.forget();
        fog.paint(&mut image, all, true);
        assert!(image
            .data
            .unwrap()
            .chunks_exact(4)
            .all(|p| p == [0, 0, 0, 255]));
    }

    #[test]
    fn the_cosmodrome_shows_everything_and_leaves_it_explored() {
        let mut fog = fog(16);
        fog.restamp(&[(Vec2::new(0.0, 0.0), 3.0)]);
        // Held: every tile in sight, nothing shaded, all of it explored.
        fog.reveals_map = true;
        assert!(fog.revealed());
        assert!(fog.explore_everything());
        assert!(!fog.explore_everything());
        assert_eq!(fog.tile(14, -14), Knowledge::InSight);
        assert_eq!(fog.shade(fog.index(14, -14).unwrap()), 0.0);
        assert!(fog.explored_near(14.0, 14.0, 0));
        // Lost: the map stays explored, and only the player's own see.
        fog.reveals_map = false;
        fog.restamp(&[(Vec2::new(0.0, 0.0), 3.0)]);
        assert_eq!(fog.tile(14, -14), Knowledge::Explored);
        assert_eq!(fog.tile(0, 0), Knowledge::InSight);
        // The debug checkbox is a reveal of its own, and leaves no memory.
        let mut other = super::tests::fog(16);
        other.reveal_all = true;
        assert!(other.revealed());
        other.reveal_all = false;
        assert_eq!(other.tile(14, -14), Knowledge::Unexplored);
    }

    #[test]
    fn a_saved_match_starts_from_what_was_explored() {
        let mut fog = fog(10);
        fog.remember(|x, _| x >= 4);
        assert_eq!(fog.tile(3, 0), Knowledge::Unexplored);
        assert_eq!(fog.tile(4, -10), Knowledge::Explored);
        assert_eq!(fog.tile(10, 10), Knowledge::Explored);
        // And what is in sight now is, as ever.
        fog.restamp(&[(Vec2::new(-5.0, 0.0), 2.0)]);
        assert_eq!(fog.tile(-5, 0), Knowledge::InSight);
        assert_eq!(fog.tile(6, 0), Knowledge::Explored);
    }

    #[test]
    fn map_starts_unexplored() {
        let fog = fog(16);
        assert_eq!(fog.tile(0, 0), Knowledge::Unexplored);
        assert_eq!(fog.shade(fog.index(0, 0).unwrap()), 1.0);
    }

    #[test]
    fn sight_reveals_and_memory_stays_explored() {
        let mut fog = fog(16);
        fog.restamp(&[(Vec2::new(0.0, 0.0), 4.0)]);
        assert_eq!(fog.tile(0, 0), Knowledge::InSight);
        assert_eq!(fog.tile(4, 0), Knowledge::InSight);
        assert_eq!(fog.tile(6, 0), Knowledge::Unexplored);
        assert_eq!(fog.shade(fog.index(0, 0).unwrap()), 0.0);

        // The viewer walks away: the old spot stays explored, dimmed.
        fog.restamp(&[(Vec2::new(12.0, 0.0), 4.0)]);
        assert_eq!(fog.tile(0, 0), Knowledge::Explored);
        assert_eq!(fog.shade(fog.index(0, 0).unwrap()), EXPLORED_SHADE);
        assert_eq!(fog.tile(12, 0), Knowledge::InSight);
    }

    #[test]
    fn what_is_near_explored_ground_is_about_to_be_seen() {
        let mut fog = fog(30);
        assert!(!fog.explored_near(0.0, 0.0, 6));
        fog.restamp(&[(Vec2::new(0.0, 0.0), 4.0)]);
        // Sight reaches 4 tiles out; 6 more from there is 10.
        assert!(fog.explored_near(9.0, 0.0, 6));
        assert!(!fog.explored_near(12.0, 0.0, 6));
        assert!(!fog.explored_near(0.0, 20.0, 6));
        fog.reveal_all = true;
        assert!(fog.explored_near(0.0, 20.0, 6));
    }

    #[test]
    fn your_own_borders_count_as_explored() {
        let mut fog = fog(30);
        let territory =
            shared::Territory::compute(30, &[shared::Claim::new(1, PlayerId::PLAYER_1, 0.0, 0.0)]);
        assert!(fog.explore_territory(&territory, PlayerId::PLAYER_1));
        let edge = shared::BORDER_RADIUS as i32;
        assert_eq!(fog.tile(edge - 2, 0), Knowledge::Explored);
        assert_eq!(fog.tile(edge + 3, 0), Knowledge::Unexplored);
        // Unchanged borders: nothing to do.
        assert!(!fog.explore_territory(&territory, PlayerId::PLAYER_1));
    }

    #[test]
    fn who_is_shown_where() {
        let mut fog = fog(16);
        fog.restamp(&[(Vec2::new(0.0, 0.0), 4.0)]);
        fog.restamp(&[(Vec2::new(12.0, 0.0), 4.0)]);
        let me = PlayerId::PLAYER_1;
        let enemy = Some(PlayerId::PLAYER_2);
        // Own entities always; resources once explored; enemies only in sight.
        assert!(fog.shows(me, Some(me), -14.0, -14.0));
        assert!(fog.shows(me, None, 0.0, 0.0));
        assert!(!fog.shows(me, None, -14.0, -14.0));
        // As snapshots send them: owned by the neutral player.
        let neutral = Some(PlayerId::NEUTRAL);
        assert!(fog.shows(me, neutral, 0.0, 0.0));
        assert!(!fog.shows(me, neutral, -14.0, -14.0));
        assert!(!fog.shows(me, enemy, 0.0, 0.0));
        assert!(fog.shows(me, enemy, 12.0, 0.0));

        fog.reveal_all = true;
        assert!(fog.shows(me, enemy, -14.0, -14.0));
    }

    #[test]
    fn rival_borders_stay_hidden_until_explored() {
        let mut fog = fog(16);
        fog.restamp(&[(Vec2::new(0.0, 0.0), 4.0)]);
        fog.restamp(&[(Vec2::new(12.0, 0.0), 4.0)]);
        let (me, rival) = (PlayerId::PLAYER_1, PlayerId::PLAYER_2);
        // Unexplored: only my own border. Explored or in sight: anyone's.
        assert!(fog.shows_border(me, me, -14.0, -14.0));
        assert!(!fog.shows_border(me, rival, -14.0, -14.0));
        assert!(fog.shows_border(me, rival, 0.0, 0.0));
        assert!(fog.shows_border(me, rival, 12.0, 0.0));

        fog.reveal_all = true;
        assert!(fog.shows_border(me, rival, -14.0, -14.0));
    }

    /// Fog opacity along the +x axis from the centre, one value per tile.
    fn shades_along_x(fog: &FogOfWar, to: i32) -> Vec<f32> {
        (0..=to)
            .map(|x| fog.shade(fog.index(x, 0).unwrap()))
            .collect()
    }

    /// How many values are part way between `low` and `high`: the width of
    /// a gradient, in tiles.
    fn in_between(values: &[f32], low: f32, high: f32) -> usize {
        values.iter().filter(|&&v| v > low && v < high).count()
    }

    #[test]
    fn sight_fades_out_over_a_few_tiles_around_its_radius() {
        let mut fog = fog(32);
        fog.restamp(&[(Vec2::new(0.0, 0.0), 8.0)]);
        // In sight up to the radius, as before; out of it just beyond.
        assert_eq!(fog.tile(8, 0), Knowledge::InSight);
        assert_eq!(fog.tile(9, 0), Knowledge::Unexplored);
        let shades = shades_along_x(&fog, 16);
        // Clear in the middle, black well outside, and a gradient between.
        assert_eq!(shades[0], 0.0);
        assert_eq!(shades[12], 1.0);
        assert!(shades.windows(2).all(|w| w[0] <= w[1]), "{shades:?}");
        assert!(in_between(&shades, 0.02, 0.98) >= 2, "{shades:?}");
    }

    #[test]
    fn explored_memory_keeps_the_soft_edge() {
        let mut fog = fog(32);
        fog.restamp(&[(Vec2::new(0.0, 0.0), 8.0)]);
        fog.restamp(&[]);
        let shades = shades_along_x(&fog, 16);
        assert_eq!(shades[0], EXPLORED_SHADE);
        assert_eq!(shades[12], 1.0);
        assert!(
            in_between(&shades, EXPLORED_SHADE + 0.02, 0.98) >= 2,
            "{shades:?}"
        );
    }

    #[test]
    fn your_own_border_fades_out_instead_of_stepping() {
        let mut fog = fog(30);
        let territory =
            shared::Territory::compute(30, &[shared::Claim::new(1, PlayerId::PLAYER_1, 0.0, 0.0)]);
        fog.explore_territory(&territory, PlayerId::PLAYER_1);
        let shades = shades_along_x(&fog, 26);
        assert_eq!(shades[0], EXPLORED_SHADE);
        assert_eq!(shades[26], 1.0);
        assert!(shades.windows(2).all(|w| w[0] <= w[1]), "{shades:?}");
        assert!(
            in_between(&shades, EXPLORED_SHADE + 0.02, 0.98) >= 2,
            "{shades:?}"
        );
        // The same distance out in every direction, so no staircase: along a
        // diagonal the fade lands where it does along an axis.
        let radial = |x: i32, z: i32| {
            let d = ((x * x + z * z) as f32).sqrt();
            (d, fog.explored[fog.index(x, z).unwrap()])
        };
        let half_way = |points: Vec<(f32, f32)>| {
            points
                .windows(2)
                .find(|w| w[0].1 >= 0.5 && w[1].1 < 0.5)
                .map(|w| w[0].0 + (w[0].1 - 0.5) / (w[0].1 - w[1].1) * (w[1].0 - w[0].0))
                .expect("an edge")
        };
        let axis = half_way((0..=26).map(|x| radial(x, 0)).collect());
        let diagonal = half_way((0..=19).map(|i| radial(i, i)).collect());
        assert!((axis - diagonal).abs() < 0.75, "{axis} {diagonal}");
    }

    #[test]
    fn frontier_exploration_respects_existing_claims() {
        let me = PlayerId::PLAYER_1;
        let rival = PlayerId::PLAYER_2;
        let cities = [
            shared::Claim::new(1, me, 0.0, 0.0),
            shared::Claim::new(2, rival, 46.0, 0.0),
        ];
        let first = shared::Claim::frontier(&cities, 3, me, 19.0, 0.0).unwrap();
        let second = shared::Claim::frontier(&cities, 4, rival, 27.0, 0.0).unwrap();
        let claims = [cities[0], cities[1], first, second];
        let at = |player, x| inside_territory(&claims, player, Vec2::new(x, 0.0));
        assert!(at(me, 23.0) > 0.0 && at(rival, 23.0) < 0.0);
        assert!(at(me, 24.5) < 0.0 && at(rival, 24.5) > 0.0);
    }

    #[test]
    fn a_neighbour_s_nearer_claim_is_not_your_land() {
        // Two town centers 24 tiles apart, each reaching further than
        // that: the land between is split half way, at x = 12.
        let claims = [
            shared::Claim::new(1, PlayerId::PLAYER_1, 0.0, 0.0),
            shared::Claim::new(2, PlayerId::PLAYER_2, 24.0, 0.0),
        ];
        let inside = |x: f32| inside_territory(&claims, PlayerId::PLAYER_1, Vec2::new(x, 0.0));
        assert!((inside(10.0) - 2.0).abs() < 1e-4);
        assert!((inside(14.0) + 2.0).abs() < 1e-4);
        // Away from the other claim, the plain border.
        assert!((inside(-15.0) - (shared::BORDER_RADIUS - 15.0)).abs() < 1e-4);
        // The same as the sim's territory, tile by tile.
        let territory = shared::Territory::compute(40, &claims);
        for x in -20..=30 {
            for z in [-10, 0, 7] {
                let p = Vec2::new(x as f32, z as f32);
                let ours = territory.owner(x, z) == Some(PlayerId::PLAYER_1);
                let margin = inside_territory(&claims, PlayerId::PLAYER_1, p);
                if margin.abs() > 1e-3 {
                    assert_eq!(ours, margin > 0.0, "({x}, {z}): {margin}");
                }
            }
        }
    }

    #[test]
    fn restamp_reports_where_a_viewer_was_and_where_it_is() {
        let mut fog = fog(100);
        let covers = |areas: &[Area], x: usize, z: usize| {
            areas
                .iter()
                .any(|&(c0, r0, c1, r1)| (c0..=c1).contains(&x) && (r0..=r1).contains(&z))
        };
        let still = (Vec2::new(-80.0, 80.0), 5.0);
        fog.restamp(&[still, (Vec2::ZERO, 2.0)]);
        let moved = fog.restamp(&[still, (Vec2::new(60.0, 0.0), 2.0)]);
        assert!(covers(&moved, 100, 100) && covers(&moved, 160, 100));
        // One that stands still is left alone, wherever it is in the list.
        assert!(!covers(&moved, 20, 180));
        assert_eq!(fog.tile(-80, 80), Knowledge::InSight);
        assert!(fog
            .restamp(&[(Vec2::new(60.0, 0.0), 2.0), still])
            .is_empty());
        assert!(covers(&fog.restamp(&[still]), 160, 100));
        assert!(!fog.restamp(&[]).is_empty());
        assert!(fog.restamp(&[]).is_empty());
    }

    /// Sight and memory worked out from nothing but who sees what now.
    fn stamp_afresh(fog: &mut FogOfWar, viewers: &[(Vec2, f32)]) {
        fog.sight.fill(0.0);
        for z in -fog.half..=fog.half {
            for x in -fog.half..=fog.half {
                let tile = Vec2::new(x as f32, z as f32);
                let i = fog.index(x, z).unwrap();
                for &(at, radius) in viewers {
                    let amount = sight_amount(radius, tile.distance(at));
                    fog.sight[i] = fog.sight[i].max(amount);
                    fog.explored[i] = fog.explored[i].max(amount);
                }
            }
        }
    }

    #[test]
    fn a_long_match_looks_the_same_as_if_all_of_it_were_drawn_each_tick() {
        const HALF: i32 = 60;
        const SIDE: usize = HALF as usize * 2 + 1;
        const ALL: Area = (0, 0, SIDE - 1, SIDE - 1);
        let blank = || {
            Image::new_fill(
                Extent3d {
                    width: SIDE as u32,
                    height: SIDE as u32,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                &[0, 0, 0, 255],
                TextureFormat::Rgba8Unorm,
                RenderAssetUsages::MAIN_WORLD,
            )
        };
        let (mut fog, mut fog_afresh) = (fog(HALF), super::tests::fog(HALF));
        let (mut image, mut afresh) = (blank(), blank());
        // Buildings that stand, soldiers that march, a ship at the map's edge.
        let mut dice = 7u32;
        let mut roll = |sides: u32| {
            dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (dice >> 16) % sides
        };
        let mut army: Vec<(Vec2, f32, Vec2)> = (0..40)
            .map(|i| {
                let at = Vec2::new(roll(110) as f32 - 55.0, roll(110) as f32 - 55.0);
                let step = Vec2::new(roll(9) as f32 - 4.0, roll(9) as f32 - 4.0) * 0.06;
                let step = if i % 3 == 0 { Vec2::ZERO } else { step };
                (at, 3.0 + roll(6) as f32, step)
            })
            .collect();
        army.push((Vec2::new(60.0, -60.0), 9.0, Vec2::new(-0.2, 0.0)));
        let viewers = |army: &[(Vec2, f32, Vec2)]| -> Vec<(Vec2, f32)> {
            army.iter().map(|&(at, radius, _)| (at, radius)).collect()
        };
        fog.restamp(&viewers(&army));
        fog.paint(&mut image, ALL, true);
        stamp_afresh(&mut fog_afresh, &viewers(&army));
        fog_afresh.paint(&mut afresh, ALL, true);
        // What the graphics card has: only ever sent the parts that changed.
        let mut card = image.data.clone().unwrap();
        for tick in 0..400 {
            for (at, _, step) in &mut army {
                // They halt now and then, as an army does.
                if roll(4) > 0 {
                    *at = (*at + *step).clamp(Vec2::splat(-60.0), Vec2::splat(60.0));
                }
            }
            match tick % 40 {
                // One falls, another is trained, a third learns to see further.
                11 => drop(army.swap_remove(roll(army.len() as u32) as usize)),
                23 => army.push((Vec2::new(roll(90) as f32 - 45.0, 5.0), 6.0, Vec2::Y * 0.1)),
                31 => army[0].1 += 1.0,
                _ => {}
            }
            for area in fog.restamp(&viewers(&army)) {
                fog.paint(&mut image, area, false);
                let patch = Patch::cut(&image, SIDE, fog.shaded_from(area)).unwrap();
                let width = patch.size.x as usize * 4;
                for (row, pixels) in patch.pixels.chunks_exact(width).enumerate() {
                    let from = ((patch.at.y as usize + row) * SIDE + patch.at.x as usize) * 4;
                    card[from..from + width].copy_from_slice(pixels);
                }
            }
            stamp_afresh(&mut fog_afresh, &viewers(&army));
            fog_afresh.paint(&mut afresh, ALL, false);
            assert!(fog.sight == fog_afresh.sight, "sight at {tick}");
            assert!(fog.explored == fog_afresh.explored, "memory at {tick}");
            assert!(image.data == afresh.data, "texture at {tick}");
            assert!(Some(&card) == afresh.data.as_ref(), "on the card at {tick}");
        }
    }
}
