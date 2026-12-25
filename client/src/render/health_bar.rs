//! Health bars: a dark rounded track with a hairline rim, and a rounded fill
//! inside it tinted by health.
//!
//! Both are small textures drawn at startup and nine-sliced, so the rounded
//! ends keep their shape at any bar width. All tracks share a material, and
//! all fills another (`bar.wesl`): a battle's hundred bars take two draws.
//!
//! Only bars that show are there at all. Most units have none most of the
//! time.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::mesh::{MeshTag, MeshVertexBufferLayoutRef};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, RenderPipelineDescriptor, SpecializedMeshPipelineError,
    TextureDimension, TextureFormat,
};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{
    AlphaMode2d, Material2d, Material2dKey, Material2dPipeline, Material2dPlugin,
};

use super::layers;
use super::sunlight::{self, Sunlight};

/// Height of the track, in world px.
const BAR_HEIGHT: f32 = 6.0;
/// Gap between the track's edge and the fill.
const INSET: f32 = 1.0;
const FILL_HEIGHT: f32 = BAR_HEIGHT - 2.0 * INSET;

/// Texture pixels per world pixel. Drawing at four times the size keeps the
/// curves and the rim smooth once scaled down.
const SUPERSAMPLE: f32 = 4.0;
/// Rim width in texture pixels: under a world pixel on screen.
const RIM: f32 = 2.5;

const TRACK_COLOR: [u8; 4] = [10, 16, 24, 205];
const RIM_COLOR: [u8; 4] = [236, 222, 190, 200];

/// What a part's texture is tinted with, by its tag: a track, a fill, and
/// the fill of one that is nearly gone.
const TINTS: [Color; 3] = [
    Color::WHITE,
    Color::srgb(0.55, 0.8, 0.5),
    Color::srgb(0.85, 0.42, 0.33),
];
/// Up to here, a bar's fill is red.
const LOW: f32 = 0.35;

pub struct HealthBarPlugin;

impl Plugin for HealthBarPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<BarMaterial>::default())
            .init_resource::<HealthBarArt>()
            .init_resource::<ShownBars>();
    }
}

/// Every track there is, or every fill (`assets/shaders/bar.wesl`). An
/// instance's scale is its size, and its tag its tint.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
#[bind_group_data(Marking)]
struct BarMaterial {
    /// Bars keep their colour after dark.
    marking: bool,
    /// Linear, one of them for each tag.
    #[uniform(0)]
    tints: [Vec4; 3],
    /// How much of the texture its ends take, across and down.
    #[uniform(0)]
    edge: f32,
    #[texture(1)]
    #[sampler(2)]
    pill: Handle<Image>,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
struct Marking(bool);

impl From<&BarMaterial> for Marking {
    fn from(bar: &BarMaterial) -> Self {
        Self(bar.marking)
    }
}

impl Material2d for BarMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/bar.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/bar.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }

    fn specialize(
        _: &Material2dPipeline,
        desc: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if key.bind_group_data.0 {
            sunlight::preserve_color(desc);
        }
        Ok(())
    }
}

/// What the parts of a bar, its track and its fill, are drawn with.
#[derive(Resource)]
pub struct HealthBarArt {
    quad: Handle<Mesh>,
    /// Without lighting over the map, and with it.
    parts: [[Handle<BarMaterial>; 2]; 2],
}

impl FromWorld for HealthBarArt {
    fn from_world(world: &mut World) -> Self {
        let quad = Rectangle::from_size(Vec2::ONE);
        let quad = world.resource_mut::<Assets<Mesh>>().add(quad);
        let mut images = world.resource_mut::<Assets<Image>>();
        let mut pill = |height: f32, rim: f32, inside: [u8; 4], edge: [u8; 4]| {
            let size = height * SUPERSAMPLE;
            let pill = images.add(image(pill(size as u32, rim, inside, edge)));
            // Just under half the texture: slices must leave a middle.
            (pill, (size / 2.0 - 1.0) / size)
        };
        let pills = [
            pill(BAR_HEIGHT, RIM, TRACK_COLOR, RIM_COLOR),
            pill(FILL_HEIGHT, 0.0, [255; 4], [255; 4]),
        ];
        let mut materials = world.resource_mut::<Assets<BarMaterial>>();
        let parts = [false, true].map(|marking| {
            pills.clone().map(|(pill, edge)| {
                materials.add(BarMaterial {
                    marking,
                    tints: TINTS.map(|tint| tint.to_linear().to_vec4()),
                    edge,
                    pill,
                })
            })
        });
        Self { quad, parts }
    }
}

/// A track or a fill.
#[derive(Component)]
pub(crate) struct BarPart;

/// A bar that is to be seen.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Bar {
    /// Its middle, in world px.
    at: Vec2,
    /// Of the track, in world px.
    width: f32,
    ratio: f32,
}

impl Bar {
    /// Where its track and its fill go, and how each is tinted.
    fn parts(&self) -> [(Transform, u32); 2] {
        let part = |x: f32, size: Vec2, z: f32| {
            Transform::from_translation(Vec3::new(self.at.x + x, self.at.y, z))
                .with_scale(size.extend(1.0))
        };
        // Left-aligned inside the track, just in front of it.
        let fill = fill_width(self.width, self.ratio);
        let left = (self.width - 2.0 * INSET - fill) * -0.5;
        let tint = if self.ratio > LOW { 1 } else { 2 };
        [
            (
                part(0.0, Vec2::new(self.width, BAR_HEIGHT), layers::OVERLAY),
                0,
            ),
            (
                part(left, Vec2::new(fill, FILL_HEIGHT), layers::OVERLAY + 0.0001),
                tint,
            ),
        ]
    }
}

/// The bars that show. Whoever knows says so every frame ([`Self::show`]),
/// and [`place_bars`] draws those and no others.
#[derive(Resource, Default)]
pub struct ShownBars {
    shown: Vec<Bar>,
    /// A track and a fill for each of the last frame's.
    drawn: Vec<[Entity; 2]>,
    /// Whether there was lighting over the map.
    lit: bool,
}

impl ShownBars {
    /// A bar `width` world px wide with its middle `at`, filled as far as
    /// `ratio`.
    pub fn show(&mut self, at: Vec2, width: f32, ratio: f32) {
        self.shown.push(Bar { at, width, ratio });
    }

    /// Take them all away.
    pub fn clear(&mut self, commands: &mut Commands) {
        self.shown.clear();
        self.keep(0, commands);
    }

    /// Where the ones shown since the last call are, and how full.
    #[cfg(test)]
    pub(crate) fn seen(&mut self) -> Vec<(Vec2, f32)> {
        self.shown
            .drain(..)
            .map(|bar| (bar.at, bar.ratio))
            .collect()
    }

    /// Take away all but the first `count`.
    fn keep(&mut self, count: usize, commands: &mut Commands) {
        for part in self.drawn.drain(count.min(self.drawn.len())..).flatten() {
            commands.entity(part).despawn();
        }
    }
}

/// Draw this frame's bars.
pub fn place_bars(
    mut commands: Commands,
    art: Res<HealthBarArt>,
    sun: Res<Sunlight>,
    mut bars: ResMut<ShownBars>,
    mut parts: Query<(&mut Transform, &mut MeshTag), With<BarPart>>,
) {
    let shown = std::mem::take(&mut bars.shown);
    if std::mem::replace(&mut bars.lit, sun.enabled) != sun.enabled {
        bars.keep(0, &mut commands);
    }
    bars.keep(shown.len(), &mut commands);
    let [track, fill] = &art.parts[usize::from(sun.enabled)];
    for (n, bar) in shown.iter().enumerate() {
        let looks = bar.parts();
        let Some(drawn) = bars.drawn.get(n) else {
            let mut spawn = |material: &Handle<BarMaterial>, (transform, tint)| {
                let part = (
                    BarPart,
                    Mesh2d(art.quad.clone()),
                    MeshMaterial2d(material.clone()),
                    MeshTag::new(tint),
                    transform,
                );
                commands.spawn(part).id()
            };
            let drawn = [spawn(track, looks[0]), spawn(fill, looks[1])];
            bars.drawn.push(drawn);
            continue;
        };
        for (&part, (transform, tint)) in drawn.iter().zip(looks) {
            if let Ok((mut at, mut tag)) = parts.get_mut(part) {
                at.set_if_neq(transform);
                if tag.value != tint {
                    tag.value = tint;
                }
            }
        }
    }
    // Their room, for the next frame's.
    bars.shown = shown;
    bars.shown.clear();
}

/// The fill's width: never narrower than it is tall, so it stays round.
fn fill_width(width: f32, ratio: f32) -> f32 {
    ((width - 2.0 * INSET) * ratio.clamp(0.0, 1.0)).max(FILL_HEIGHT)
}

fn image(pixels: Pill) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: pixels.size,
            height: pixels.size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels.rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image
}

struct Pill {
    size: u32,
    rgba: Vec<u8>,
}

/// A `size`-square texture of a fully rounded square (a circle-ended pill
/// once sliced and stretched), anti-aliased, with a `rim` pixels wide.
fn pill(size: u32, rim: f32, inside: [u8; 4], edge: [u8; 4]) -> Pill {
    let half = size as f32 / 2.0;
    let radius = half - 0.5;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (px, py) = (x as f32 + 0.5 - half, y as f32 + 0.5 - half);
            // Distance outside the circle that bounds the square.
            let d = (px * px + py * py).sqrt() - radius;
            let cover = (0.5 - d).clamp(0.0, 1.0);
            let inner = if rim > 0.0 {
                (0.5 - (d + rim)).clamp(0.0, 1.0)
            } else {
                1.0
            };
            for channel in 0..4 {
                let value = f32::from(edge[channel])
                    + (f32::from(inside[channel]) - f32::from(edge[channel])) * inner;
                let value = if channel == 3 { value * cover } else { value };
                rgba.push(value.round() as u8);
            }
        }
    }
    Pill { size, rgba }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    fn at(pill: &Pill, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * pill.size + x) * 4) as usize;
        pill.rgba[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn pills_are_round_with_a_thin_rim() {
        let pill = pill(24, RIM, TRACK_COLOR, RIM_COLOR);
        assert_eq!(pill.rgba.len(), 24 * 24 * 4);
        // Corners are clear, the middle is the track colour.
        assert_eq!(at(&pill, 0, 0)[3], 0);
        assert_eq!(at(&pill, 12, 12), TRACK_COLOR);
        // The edge, half-way down, is rim.
        assert_eq!(at(&pill, 0, 12)[..3], RIM_COLOR[..3]);
        assert!(at(&pill, 0, 12)[3] > 0);
        // A few pixels in it is track again.
        assert_eq!(at(&pill, 4, 12), TRACK_COLOR);
    }

    #[test]
    fn fills_stay_round_and_left_aligned() {
        assert_eq!(fill_width(40.0, 1.0), 38.0);
        assert_eq!(fill_width(40.0, 0.01), FILL_HEIGHT);
        let at = Vec2::new(100.0, 50.0);
        let fill = |ratio| {
            let bar = Bar {
                at,
                width: 40.0,
                ratio,
            };
            bar.parts()[1]
        };
        // Full health: centred. Half: shifted left by half the gap.
        assert_eq!(fill(1.0).0.translation.xy(), at);
        assert_eq!(fill(0.5).0.translation.xy(), at - Vec2::X * 9.5);
        // Red once little is left.
        assert_eq!([fill(0.36).1, fill(0.35).1], [1, 2]);
    }

    /// Where each part is drawn, how large, its tint, and what it is drawn
    /// with. Tracks first.
    fn drawn(app: &mut App) -> Vec<(Vec3, Vec2, u32, AssetId<BarMaterial>)> {
        let world = app.world_mut();
        let mut parts: Vec<_> = world
            .query::<(&Transform, &MeshTag, &MeshMaterial2d<BarMaterial>)>()
            .iter(world)
            .map(|(at, tag, material)| (at.translation, at.scale.xy(), tag.value, material.0.id()))
            .collect();
        parts.sort_by(|a, b| (a.0.z, a.0.x).partial_cmp(&(b.0.z, b.0.x)).unwrap());
        parts
    }

    #[test]
    fn a_bar_is_there_while_it_shows_and_all_share_two_materials() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<Mesh>()
            .init_asset::<BarMaterial>()
            .init_resource::<HealthBarArt>()
            .init_resource::<ShownBars>()
            .init_resource::<Sunlight>()
            .add_systems(Update, place_bars);
        app.world_mut().resource_mut::<Sunlight>().enabled = false;
        let show = |app: &mut App, bars: &[(f32, f32, f32)]| {
            let mut shown = app.world_mut().resource_mut::<ShownBars>();
            for &(x, width, ratio) in bars {
                shown.show(Vec2::new(x, 9.0), width, ratio);
            }
            app.update();
            drawn(app)
        };
        let army = [(0.0, 28.0, 1.0), (50.0, 90.0, 0.5), (200.0, 28.0, 0.2)];
        let parts = show(&mut app, &army);
        assert_eq!(parts.len(), 6);
        let (tracks, fills) = parts.split_at(3);
        assert!(tracks
            .iter()
            .all(|part| part.2 == 0 && part.3 == tracks[0].3));
        assert_eq!(tracks[1].1, Vec2::new(90.0, BAR_HEIGHT));
        assert!(fills.iter().all(|part| part.3 == fills[0].3));
        assert_eq!(
            fills.iter().map(|part| part.2).collect::<Vec<_>>(),
            [1, 1, 2]
        );
        assert!(fills[0].0.z > tracks[0].0.z && fills[0].3 != tracks[0].3);

        // One walks on, and the others' no longer show.
        let parts = show(&mut app, &[(3.0, 28.0, 0.3)]);
        assert_eq!(parts.len(), 2);
        assert_eq!((parts[0].0.x, parts[1].2), (3.0, 2));
        // One that stays as it is costs nothing further on.
        let written = |app: &mut App| {
            let world = app.world_mut();
            let mut parts = world.query_filtered::<(Ref<Transform>, Ref<MeshTag>), With<BarPart>>();
            let ticks = parts.iter(world);
            ticks
                .map(|(at, tag)| (at.last_changed(), tag.last_changed()))
                .collect::<Vec<_>>()
        };
        let before = written(&mut app);
        show(&mut app, &[(3.0, 28.0, 0.3)]);
        assert_eq!(written(&mut app), before);

        // By night they keep their colour.
        let day = parts[0].3;
        app.world_mut().resource_mut::<Sunlight>().enabled = true;
        let parts = show(&mut app, &[(3.0, 28.0, 0.3)]);
        let materials = app.world().resource::<Assets<BarMaterial>>();
        assert!(!materials.get(day).unwrap().marking);
        assert_eq!(parts.len(), 2);
        assert!(parts
            .iter()
            .all(|part| materials.get(part.3).unwrap().marking));
        // Nobody says anything: they are all gone.
        assert!(show(&mut app, &[]).is_empty());

        // The match is over, whatever was still to be shown.
        assert_eq!(show(&mut app, &army).len(), 6);
        let clear = |mut commands: Commands, mut bars: ResMut<ShownBars>| {
            bars.show(Vec2::ZERO, 28.0, 1.0);
            bars.clear(&mut commands);
        };
        app.world_mut().run_system_once(clear).unwrap();
        assert!(drawn(&mut app).is_empty());
        assert!(show(&mut app, &[]).is_empty());
    }
}
