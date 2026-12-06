//! Feedback for a move order: a red ring appears on the ground round the
//! clicked spot, and four red arrows, starting raised and further out on
//! each side, swoop down to land on its edge, pointing in. Then ring and
//! arrows fade together.
//!
//! Presentation only. The arrow and ring textures are drawn at startup.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::layers;
use crate::iso::grid_to_screen;

/// Seconds from click to the arrows landing.
const LAND: f32 = 0.45;
/// Seconds the whole marker shows.
const DURATION: f32 = 0.95;
/// When ring and arrows start to fade, in seconds.
const FADE_FROM: f32 = 0.6;
/// The ring's radius on the ground, in tiles.
const RING_RADIUS: f32 = 0.6;
/// How far out the arrows start, in tiles.
const START_RADIUS: f32 = 2.1;
/// How high above the ground they start, in world px.
const START_LIFT: f32 = 42.0;
/// Arrow sprite size, in world px.
const ARROW_SIZE: Vec2 = Vec2::new(38.0, 18.0);
/// The arrowhead's length, in world px: the rest of the arrow is shaft.
const HEAD_LENGTH: f32 = 14.0;
/// How big an arrow is once landed.
const LANDED_SCALE: f32 = 0.8;
/// Texture pixels per world pixel, for smooth edges.
const SUPERSAMPLE: u32 = 4;
/// Side of the ring texture, in pixels (squashed to the ground's
/// perspective when drawn).
const RING_TEXTURE: u32 = 128;
/// Where the ring's band runs in its texture, as a share of the side from
/// the middle.
const RING_BAND: f32 = 0.42;
const COLOR: Color = Color::srgb(0.93, 0.2, 0.16);

/// Grid points clicked this frame; [`update_move_markers`] turns each into
/// a marker.
#[derive(Resource, Default)]
pub struct MoveMarkerQueue(pub Vec<Vec2>);

#[derive(Resource)]
pub struct MoveMarkerArt {
    arrow: Handle<Image>,
    ring: Handle<Image>,
}

impl FromWorld for MoveMarkerArt {
    fn from_world(world: &mut World) -> Self {
        let mut images = world.resource_mut::<Assets<Image>>();
        Self {
            arrow: images.add(arrow_image()),
            ring: images.add(ring_image()),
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

/// A marker's ring on the ground.
#[derive(Component)]
pub struct MarkerRing;

/// The four sides the arrows come in from, in grid space.
const SIDES: [Vec2; 4] = [
    Vec2::new(1.0, 0.0),
    Vec2::new(-1.0, 0.0),
    Vec2::new(0.0, 1.0),
    Vec2::new(0.0, -1.0),
];

/// How far from the centre, in tiles, a landed arrow's middle sits so that
/// its tip just touches the ring (an arrow is about 1.07 tiles long along a
/// grid axis).
fn landed_radius() -> f32 {
    let along_axis = (grid_to_screen(1.0, 0.0) - grid_to_screen(0.0, 0.0)).length();
    RING_RADIUS + ARROW_SIZE.x * LANDED_SCALE / 2.0 / along_axis
}

/// Where an arrow from `side` is, `t` (0..1) of the way to landing,
/// relative to the marker's ground point, in world px. It closes in fast
/// and drops faster still, so it swoops, and comes to rest on the ring's
/// edge.
fn arrow_offset(side: Vec2, t: f32) -> Vec2 {
    let t = t.clamp(0.0, 1.0);
    let closing = 1.0 - (1.0 - t) * (1.0 - t); // ease out
    let radius = START_RADIUS + (landed_radius() - START_RADIUS) * closing;
    let ground = grid_to_screen(side.x * radius, side.y * radius) - grid_to_screen(0.0, 0.0);
    let falling = 1.0 - t * t * (3.0 - 2.0 * t); // smoothstep down
    ground + Vec2::new(0.0, START_LIFT * falling * falling)
}

/// How opaque the marker is at `age` seconds: in quickly, held, then out.
fn marker_alpha(age: f32) -> f32 {
    let fade_in = (age / 0.08).min(1.0);
    let fade_out = (1.0 - (age - FADE_FROM) / (DURATION - FADE_FROM)).clamp(0.0, 1.0);
    fade_in * fade_out
}

/// The ring's size on screen: a circle `RING_RADIUS` tiles across on the
/// ground, drawn a little larger while the arrows come in.
fn ring_size(age: f32) -> Vec2 {
    let t = (age / LAND).clamp(0.0, 1.0);
    let grow = 1.0 + 0.25 * (1.0 - t) * (1.0 - t);
    // A ground circle reaches furthest across the screen along a grid
    // diagonal: from (r, -r) / sqrt(2) to its opposite, and up and down
    // along the other diagonal. The ellipse is half as tall as wide.
    let across = (grid_to_screen(RING_RADIUS, -RING_RADIUS) - grid_to_screen(0.0, 0.0)).x;
    let up = (grid_to_screen(RING_RADIUS, RING_RADIUS) - grid_to_screen(0.0, 0.0)).y;
    let ellipse = Vec2::new(across, up) * std::f32::consts::SQRT_2;
    // The band sits inside the texture's edge.
    ellipse / (2.0 * RING_BAND) * grow
}

pub fn update_move_markers(
    mut commands: Commands,
    time: Res<Time>,
    art: Res<MoveMarkerArt>,
    mut queue: ResMut<MoveMarkerQueue>,
    mut markers: Query<(Entity, &mut MoveMarker, &Children)>,
    mut arrows: Query<(&MarkerArrow, &mut Transform, &mut Sprite), Without<MarkerRing>>,
    mut rings: Query<&mut Sprite, (With<MarkerRing>, Without<MarkerArrow>)>,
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
                // The ring lies on the ground, under units and buildings.
                parent.spawn((
                    MarkerRing,
                    Sprite {
                        image: art.ring.clone(),
                        custom_size: Some(ring_size(0.0)),
                        color: COLOR.with_alpha(0.0),
                        ..default()
                    },
                    Transform::from_xyz(0.0, 0.0, layers::GROUND_DECAL - layers::OVERLAY),
                ));
                for side in SIDES {
                    parent.spawn((
                        MarkerArrow { side },
                        Sprite {
                            image: art.arrow.clone(),
                            custom_size: Some(ARROW_SIZE),
                            color: COLOR.with_alpha(0.0),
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
        if marker.age >= DURATION {
            commands.entity(entity).despawn();
            continue;
        }
        let t = marker.age / LAND;
        let alpha = marker_alpha(marker.age);
        for child in children.iter() {
            if let Ok(mut sprite) = rings.get_mut(child) {
                sprite.custom_size = Some(ring_size(marker.age));
                sprite.color = COLOR.with_alpha(alpha);
                continue;
            }
            let Ok((arrow, mut transform, mut sprite)) = arrows.get_mut(child) else {
                continue;
            };
            let here = arrow_offset(arrow.side, t);
            // Point the way it's travelling (in and down), and once landed,
            // in toward the middle of the ring.
            let ahead = arrow_offset(arrow.side, (t + 0.05).min(1.0));
            let heading = if t < 0.95 && (ahead - here).length_squared() > 1e-6 {
                ahead - here
            } else {
                -here
            };
            transform.translation = here.extend(0.0);
            transform.rotation = Quat::from_rotation_z(heading.y.atan2(heading.x));
            let landing = t.clamp(0.0, 1.0);
            transform.scale = Vec3::splat(1.0 + (LANDED_SCALE - 1.0) * landing);
            sprite.color = COLOR.with_alpha(alpha);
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

/// A ring: a white band (tinted by the sprite colour) with a dark rim on
/// both sides, in a square texture; drawn squashed, it lies on the ground.
fn ring_image() -> Image {
    let side = RING_TEXTURE;
    let mut rgba = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let (inside, rim) = ring_coverage(x as f32 + 0.5, y as f32 + 0.5, side as f32);
            let value = (255.0 * inside / (inside + rim).max(1e-3)) as u8;
            let alpha = ((inside + rim).min(1.0) * 255.0) as u8;
            rgba.extend_from_slice(&[value, value, value, alpha]);
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: side,
            height: side,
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

/// (fill, rim) coverage of pixel (x, y) in a `side`-square ring texture:
/// a band round the middle of the square, just inside its edge.
fn ring_coverage(x: f32, y: f32, side: f32) -> (f32, f32) {
    let r = Vec2::new(x - side / 2.0, y - side / 2.0).length();
    let middle = side * RING_BAND;
    let band = side * 0.02;
    let rim = side * 0.016;
    let d = band - (r - middle).abs();
    let fill = d.clamp(0.0, 1.0);
    let outline = (d + rim).clamp(0.0, 1.0) - fill;
    (fill, outline)
}

/// (fill, rim) coverage of pixel (x, y) in a `w` x `h` arrow texture.
fn arrow_coverage(x: f32, y: f32, w: f32, h: f32) -> (f32, f32) {
    let rim = 1.6 * SUPERSAMPLE as f32 / 2.0;
    // Signed distance (negative inside) to the arrow: a head HEAD_LENGTH
    // long ending in the tip at w, full height at its base; a shaft 0.3h
    // tall behind it.
    let cy = h / 2.0;
    let dy = (y - cy).abs();
    let head_base = w - HEAD_LENGTH * SUPERSAMPLE as f32;
    let head = if x >= head_base {
        // Distance inside the triangle, measured across.
        let half = cy * (w - x) / (w - head_base);
        half - dy
    } else {
        -1.0
    };
    let shaft = if (0.05 * w..head_base + 1.0).contains(&x) {
        (0.15 * h - dy).min(x - 0.05 * w)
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
    fn arrows_land_on_the_rings_edge_not_on_one_spot() {
        let mut landed = Vec::new();
        for side in SIDES {
            let end = arrow_offset(side, 1.0);
            // On the ground, on its own side of the ring: never all at the
            // middle.
            let ground = grid_to_screen(side.x * landed_radius(), side.y * landed_radius())
                - grid_to_screen(0.0, 0.0);
            assert!((end - ground).length() < 1e-3);
            assert!(end.length() > 20.0, "{end:?}");
            landed.push(end);
            // They start further out and up in the air, and close in.
            let start = arrow_offset(side, 0.0);
            let out = grid_to_screen(side.x * START_RADIUS, side.y * START_RADIUS)
                - grid_to_screen(0.0, 0.0);
            assert!((start - out - Vec2::new(0.0, START_LIFT)).length() < 1e-3);
            assert!(arrow_offset(side, 0.5).length() < start.length());
        }
        // Four different landing points.
        for (i, a) in landed.iter().enumerate() {
            for b in &landed[i + 1..] {
                assert!(a.distance(*b) > 20.0);
            }
        }
        // A landed arrow's tip reaches the ring: its middle is half a
        // landed arrow's length outside it.
        assert!(landed_radius() > RING_RADIUS && landed_radius() < RING_RADIUS + 0.5);
    }

    #[test]
    fn the_marker_fades_in_holds_and_fades_out() {
        assert_eq!(marker_alpha(0.0), 0.0);
        assert_eq!(marker_alpha(0.3), 1.0);
        assert_eq!(marker_alpha(FADE_FROM), 1.0);
        assert!(marker_alpha((FADE_FROM + DURATION) / 2.0) < 0.6);
        assert_eq!(marker_alpha(DURATION), 0.0);
        // The ring lies on the ground: twice as wide as tall, and settles to
        // its size as the arrows land.
        let size = ring_size(LAND);
        assert!((size.x / size.y - 2.0).abs() < 1e-3, "{size:?}");
        // Its band runs RING_RADIUS out along the ground, which on screen is
        // RING_RADIUS * sqrt(2) half-tiles wide either way.
        let band = size.x * RING_BAND;
        let expected = RING_RADIUS * std::f32::consts::SQRT_2 * crate::iso::TILE_W / 2.0;
        assert!((band - expected).abs() < 0.01, "{band} vs {expected}");
        assert!(ring_size(0.0).x > size.x);
    }

    #[test]
    fn the_ring_is_a_band_with_a_rim() {
        let side = RING_TEXTURE as f32;
        let middle = side / 2.0 + side * RING_BAND;
        assert!(ring_coverage(middle, side / 2.0, side).0 > 0.9);
        assert_eq!(ring_coverage(side / 2.0, side / 2.0, side), (0.0, 0.0));
        assert_eq!(ring_coverage(1.0, 1.0, side), (0.0, 0.0));
        let (fill, rim) = ring_coverage(middle + side * 0.02 + 1.0, side / 2.0, side);
        assert!(rim > 0.0 && fill < 1.0);
    }

    #[test]
    fn the_arrow_has_a_head_shaft_and_rim() {
        let (w, h) = (
            ARROW_SIZE.x * SUPERSAMPLE as f32,
            ARROW_SIZE.y * SUPERSAMPLE as f32,
        );
        let head = HEAD_LENGTH * SUPERSAMPLE as f32;
        // Middle of the head, and of the long shaft: filled.
        let head_middle = w - head / 2.0;
        assert!(arrow_coverage(head_middle, h / 2.0, w, h).0 > 0.9);
        assert!(arrow_coverage((w - head) / 2.0, h / 2.0, w, h).0 > 0.9);
        // Corner of the texture: empty.
        assert_eq!(arrow_coverage(1.0, 1.0, w, h), (0.0, 0.0));
        // Just inside the head's slanted edge: rim.
        let (fill, rim) = arrow_coverage(head_middle, h / 2.0 - h / 4.0 + 1.0, w, h);
        assert!(rim > 0.0 && fill < 1.0);
    }
}
