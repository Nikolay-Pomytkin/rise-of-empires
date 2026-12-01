//! Health bar look: a dark rounded track with a hairline rim, and a rounded
//! fill inside it tinted by health.
//!
//! Both are small textures drawn at startup and nine-sliced, so the rounded
//! ends keep their shape at any bar width.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::sprite::{BorderRect, SliceScaleMode, SpriteImageMode, TextureSlicer};

/// Height of the track, in world px.
pub const BAR_HEIGHT: f32 = 6.0;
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

#[derive(Resource)]
pub struct HealthBarArt {
    track: Handle<Image>,
    fill: Handle<Image>,
}

impl FromWorld for HealthBarArt {
    fn from_world(world: &mut World) -> Self {
        let mut images = world.resource_mut::<Assets<Image>>();
        let track_size = (BAR_HEIGHT * SUPERSAMPLE) as u32;
        let fill_size = (FILL_HEIGHT * SUPERSAMPLE) as u32;
        Self {
            track: images.add(image(pill(track_size, RIM, TRACK_COLOR, RIM_COLOR))),
            fill: images.add(image(pill(fill_size, 0.0, [255; 4], [255; 4]))),
        }
    }
}

/// The bar above an entity; its fill is a child.
#[derive(Component)]
pub struct HealthBar {
    /// Width of the track, in world px.
    pub width: f32,
    pub fill: Entity,
}

#[derive(Component)]
pub struct HealthFill;

impl HealthBarArt {
    /// Spawn a track `width` world px wide at `translation`, with its fill.
    pub fn spawn(
        &self,
        commands: &mut Commands,
        width: f32,
        ratio: f32,
        color: Color,
        translation: Vec3,
    ) -> Entity {
        let fill = commands
            .spawn((
                HealthFill,
                self.fill_sprite(width, ratio, color),
                fill_transform(width, ratio),
            ))
            .id();
        commands
            .spawn((
                HealthBar { width, fill },
                self.track_sprite(width),
                Transform::from_translation(translation),
            ))
            .add_child(fill)
            .id()
    }

    fn track_sprite(&self, width: f32) -> Sprite {
        sliced(self.track.clone(), Vec2::new(width, BAR_HEIGHT), BAR_HEIGHT)
    }

    fn fill_sprite(&self, width: f32, ratio: f32, color: Color) -> Sprite {
        let mut sprite = sliced(
            self.fill.clone(),
            Vec2::new(fill_width(width, ratio), FILL_HEIGHT),
            FILL_HEIGHT,
        );
        sprite.color = color;
        sprite
    }
}

/// Resize and recolour a fill for `ratio` health.
pub fn update_fill(
    sprite: &mut Sprite,
    transform: &mut Transform,
    width: f32,
    ratio: f32,
    color: Color,
) {
    let size = Vec2::new(fill_width(width, ratio), FILL_HEIGHT);
    if sprite.custom_size != Some(size) {
        sprite.custom_size = Some(size);
    }
    if sprite.color != color {
        sprite.color = color;
    }
    let target = fill_transform(width, ratio);
    if transform.translation != target.translation {
        *transform = target;
    }
}

/// The fill's width: never narrower than it is tall, so it stays round.
fn fill_width(width: f32, ratio: f32) -> f32 {
    ((width - 2.0 * INSET) * ratio.clamp(0.0, 1.0)).max(FILL_HEIGHT)
}

/// Left-aligned inside the track, just in front of it.
fn fill_transform(width: f32, ratio: f32) -> Transform {
    let inner = width - 2.0 * INSET;
    Transform::from_xyz(-(inner - fill_width(width, ratio)) * 0.5, 0.0, 0.0001)
}

/// A nine-sliced sprite from a square pill texture drawn `height` tall.
fn sliced(image: Handle<Image>, size: Vec2, height: f32) -> Sprite {
    let texture = height * SUPERSAMPLE;
    // Just under half the texture: slices must leave a middle.
    let edge = texture / 2.0 - 1.0;
    Sprite {
        image,
        custom_size: Some(size),
        image_mode: SpriteImageMode::Sliced(TextureSlicer {
            border: BorderRect::all(edge),
            center_scale_mode: SliceScaleMode::Stretch,
            sides_scale_mode: SliceScaleMode::Stretch,
            max_corner_scale: 1.0,
        }),
        ..default()
    }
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
        // Full health: centred. Half: shifted left by half the gap.
        assert_eq!(fill_transform(40.0, 1.0).translation.x, 0.0);
        assert_eq!(fill_transform(40.0, 0.5).translation.x, -9.5);
    }
}
