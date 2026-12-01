//! Feedback for a move order: four arrows start a little way out on each
//! side of the clicked spot, raised off the ground, and swoop down onto it,
//! fading as they land.
//!
//! Presentation only. The arrow texture is drawn at startup.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::layers;
use crate::iso::grid_to_screen;

/// Seconds from click to landing.
const DURATION: f32 = 0.5;
/// How far out the arrows start, in tiles.
const START_RADIUS: f32 = 1.4;
/// How high above the ground they start, in world px.
const START_LIFT: f32 = 42.0;
/// Arrow sprite size, in world px.
const ARROW_SIZE: Vec2 = Vec2::new(26.0, 18.0);
/// Texture pixels per world pixel, for smooth edges.
const SUPERSAMPLE: u32 = 4;
const COLOR: Color = Color::srgb(0.55, 0.95, 0.55);

/// Grid points clicked this frame; [`update_move_markers`] turns each into
/// a marker.
#[derive(Resource, Default)]
pub struct MoveMarkerQueue(pub Vec<Vec2>);

#[derive(Resource)]
pub struct MoveMarkerArt {
    arrow: Handle<Image>,
}

impl FromWorld for MoveMarkerArt {
    fn from_world(world: &mut World) -> Self {
        let mut images = world.resource_mut::<Assets<Image>>();
        Self {
            arrow: images.add(arrow_image()),
        }
    }
}

/// One marker, with how long it has played. It sits at the clicked ground
/// point in world space, so it stays put as the camera moves.
#[derive(Component)]
pub struct MoveMarker {
    age: f32,
}

/// One of a marker's four arrows, coming in from `side` (a grid direction).
#[derive(Component)]
pub struct MarkerArrow {
    side: Vec2,
}

/// The four sides the arrows come in from, in grid space.
const SIDES: [Vec2; 4] = [
    Vec2::new(1.0, 0.0),
    Vec2::new(-1.0, 0.0),
    Vec2::new(0.0, 1.0),
    Vec2::new(0.0, -1.0),
];

/// Where an arrow from `side` is, `t` (0..1) into the animation, relative to
/// the marker's ground point, in world px. It eases in and drops faster
/// than it closes in, so it swoops.
fn arrow_offset(side: Vec2, t: f32) -> Vec2 {
    let t = t.clamp(0.0, 1.0);
    let closing = 1.0 - (1.0 - t) * (1.0 - t); // ease out
    let radius = START_RADIUS * (1.0 - closing);
    let ground = grid_to_screen(side.x * radius, side.y * radius) - grid_to_screen(0.0, 0.0);
    let falling = 1.0 - t * t * (3.0 - 2.0 * t); // smoothstep down
    ground + Vec2::new(0.0, START_LIFT * falling * falling)
}

pub fn update_move_markers(
    mut commands: Commands,
    time: Res<Time>,
    art: Res<MoveMarkerArt>,
    mut queue: ResMut<MoveMarkerQueue>,
    mut markers: Query<(Entity, &mut MoveMarker, &Children)>,
    mut arrows: Query<(&MarkerArrow, &mut Transform, &mut Sprite)>,
) {
    for grid in queue.0.drain(..) {
        let at = grid_to_screen(grid.x, grid.y);
        commands
            .spawn((
                MoveMarker { age: 0.0 },
                Transform::from_translation(at.extend(layers::OVERLAY)),
                Visibility::Visible,
            ))
            .with_children(|parent| {
                for side in SIDES {
                    parent.spawn((
                        MarkerArrow { side },
                        Sprite {
                            image: art.arrow.clone(),
                            custom_size: Some(ARROW_SIZE),
                            color: COLOR,
                            ..default()
                        },
                        Transform::from_translation(arrow_offset(side, 0.0).extend(0.0)),
                    ));
                }
            });
    }

    let dt = time.delta_secs();
    for (entity, mut marker, children) in &mut markers {
        marker.age += dt;
        let t = marker.age / DURATION;
        if t >= 1.0 {
            commands.entity(entity).despawn();
            continue;
        }
        for child in children.iter() {
            let Ok((arrow, mut transform, mut sprite)) = arrows.get_mut(child) else {
                continue;
            };
            let here = arrow_offset(arrow.side, t);
            // Point the way it's travelling: toward the centre and down.
            let ahead = arrow_offset(arrow.side, (t + 0.05).min(1.0));
            let heading = if (ahead - here).length_squared() > 1e-6 {
                ahead - here
            } else {
                -here
            };
            transform.translation = here.extend(0.0);
            transform.rotation = Quat::from_rotation_z(heading.y.atan2(heading.x));
            // Fade over the last third, shrinking a touch as it lands.
            let fade = ((1.0 - t) * 3.0).min(1.0);
            transform.scale = Vec3::splat(0.75 + 0.25 * fade);
            sprite.color = COLOR.with_alpha(fade);
        }
    }
}

pub fn teardown_move_markers(mut commands: Commands, markers: Query<Entity, With<MoveMarker>>) {
    for entity in &markers {
        commands.entity(entity).despawn();
    }
}

/// An arrow pointing along +x: a triangular head on a short shaft, with a
/// dark rim so it reads on grass and on dirt.
fn arrow_image() -> Image {
    let (w, h) = (
        ARROW_SIZE.x as u32 * SUPERSAMPLE,
        ARROW_SIZE.y as u32 * SUPERSAMPLE,
    );
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (inside, rim) = arrow_coverage(x as f32 + 0.5, y as f32 + 0.5, w as f32, h as f32);
            // White inside (tinted by the sprite colour), near-black rim.
            let value = (255.0 * inside / (inside + rim).max(1e-3)) as u8;
            let alpha = ((inside + rim).min(1.0) * 255.0) as u8;
            rgba.extend_from_slice(&[value, value, value, alpha]);
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image
}

/// (fill, rim) coverage of pixel (x, y) in a `w` x `h` arrow texture.
fn arrow_coverage(x: f32, y: f32, w: f32, h: f32) -> (f32, f32) {
    let rim = 1.6 * SUPERSAMPLE as f32 / 2.0;
    // Signed distance (negative inside) to the arrow: head from x = 0.45w to
    // the tip at w, full height at its base; shaft 0.35h tall behind it.
    let cy = h / 2.0;
    let dy = (y - cy).abs();
    let head_base = 0.45 * w;
    let head = if x >= head_base {
        // Distance inside the triangle, measured across.
        let half = cy * (w - x) / (w - head_base);
        half - dy
    } else {
        -1.0
    };
    let shaft = if (0.05 * w..head_base + 1.0).contains(&x) {
        (0.175 * h - dy).min(x - 0.05 * w)
    } else {
        -1.0
    };
    let d = head.max(shaft);
    let fill = (d - rim + 0.5).clamp(0.0, 1.0);
    let outline = (d + 0.5).clamp(0.0, 1.0) - fill;
    (fill, outline)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_land_on_the_spot() {
        for side in SIDES {
            assert!(arrow_offset(side, 1.0).length() < 1e-3);
            // They start out to the side and up in the air.
            let start = arrow_offset(side, 0.0);
            let ground = grid_to_screen(side.x * START_RADIUS, side.y * START_RADIUS)
                - grid_to_screen(0.0, 0.0);
            assert!((start - ground - Vec2::new(0.0, START_LIFT)).length() < 1e-3);
            // Always closing in.
            let mid = arrow_offset(side, 0.5);
            assert!(mid.length() < start.length());
        }
    }

    #[test]
    fn the_arrow_has_a_head_shaft_and_rim() {
        let (w, h) = (72.0, 48.0);
        // Middle of the head: filled.
        assert!(arrow_coverage(0.6 * w, h / 2.0, w, h).0 > 0.9);
        // Corner of the texture: empty.
        assert_eq!(arrow_coverage(1.0, 1.0, w, h), (0.0, 0.0));
        // Just inside the head's slanted edge: rim.
        let (fill, rim) = arrow_coverage(0.6 * w, h / 2.0 - 0.72 * h / 2.0 + 1.0, w, h);
        assert!(rim > 0.0 && fill < 1.0);
    }
}
