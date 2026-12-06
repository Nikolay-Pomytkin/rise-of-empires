//! Feedback for a move order: a red ring appears on the ground round the
//! clicked spot, and four red arrows drop from straight above it, pointing
//! down, one over each side of the ring. Each is drawn into the ring as it
//! arrives: it shrinks toward its tip and fades, gone the moment its tip
//! touches the ring, which swells a little as it takes them in and then
//! fades.
//!
//! Presentation only. The arrow and ring textures are drawn at startup.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::layers;
use crate::iso::grid_to_screen;

/// Seconds from click to the arrows reaching the ring.
const LAND: f32 = 0.4;
/// Seconds the whole marker shows.
const DURATION: f32 = 0.9;
/// When the ring starts to fade, in seconds.
const FADE_FROM: f32 = 0.6;
/// The ring's radius on the ground, in tiles.
const RING_RADIUS: f32 = 0.6;
/// How high above the ring an arrow's tip starts, in world px.
const START_LIFT: f32 = 64.0;
/// The share of the drop over which an arrow is drawn into the ring:
/// shrinking toward its tip and fading.
const EVAPORATE: f32 = 0.4;
/// How far an arrow leans in toward the ring's middle from straight down
/// (the horizontal part of its heading against a vertical part of 1), for
/// the arrows over the back of the ring and over the front. A back and a
/// front point share a column on screen, so the front arrows come from
/// further outside: the four fan out above the ring like a crown.
const LEAN: (f32, f32) = (0.15, 0.75);
/// How much the ring swells as it takes the arrows in, at most.
const SWELL: f32 = 0.18;
/// Seconds the swell takes, from the arrows arriving.
const SWELL_SECONDS: f32 = 0.25;
/// Arrow sprite size, in world px.
const ARROW_SIZE: Vec2 = Vec2::new(40.0, 26.0);
/// The arrowhead's length, in world px: the rest of the arrow is shaft.
const HEAD_LENGTH: f32 = 17.0;
/// Half the shaft's thickness, as a share of the arrow's height.
const SHAFT_HALF: f32 = 0.2;
/// Side of the shadow texture, in pixels.
const SHADOW_TEXTURE: u32 = 64;
/// A shadow's width on the ground, in world px, under an arrow at its
/// highest and as it arrives.
const SHADOW_WIDTH: (f32, f32) = (10.0, 22.0);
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
    shadow: Handle<Image>,
}

impl FromWorld for MoveMarkerArt {
    fn from_world(world: &mut World) -> Self {
        let mut images = world.resource_mut::<Assets<Image>>();
        Self {
            arrow: images.add(arrow_image()),
            ring: images.add(ring_image()),
            shadow: images.add(shadow_image()),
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

/// The soft shadow an arrow over `side` casts on the ground.
#[derive(Component)]
pub struct MarkerShadow {
    side: Vec2,
}

/// The four sides the arrows come in from, in grid space.
const SIDES: [Vec2; 4] = [
    Vec2::new(1.0, 0.0),
    Vec2::new(-1.0, 0.0),
    Vec2::new(0.0, 1.0),
    Vec2::new(0.0, -1.0),
];

/// Where an arrow over `side` aims: the point of the ring's edge on that
/// side, relative to the marker's ground point, in world px.
fn ring_point(side: Vec2) -> Vec2 {
    grid_to_screen(side.x * RING_RADIUS, side.y * RING_RADIUS) - grid_to_screen(0.0, 0.0)
}

/// The way an arrow over `side` points, on screen: down, leaning in
/// toward the ring's middle, the front ones more.
fn arrow_heading(side: Vec2) -> Vec2 {
    let point = ring_point(side);
    let lean = if point.y > 0.0 { LEAN.0 } else { LEAN.1 };
    (Vec2::new(-point.x.signum() * lean, -1.0)).normalize()
}

/// An arrow over `side`, `t` (0..1) of the way down. Its tip falls along
/// its heading onto the ring point, gathering speed; over the last
/// [`EVAPORATE`] of the way it shrinks toward its tip and fades, gone as
/// the tip arrives.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ArrowPose {
    /// Where the sprite's middle is, relative to the marker, in world px.
    centre: Vec2,
    /// Where its tip is.
    tip: Vec2,
    /// Its length, as a share of the drawn arrow's.
    length: f32,
    /// How much of the marker's opacity it has.
    alpha: f32,
}

/// The shadow under an arrow over `side`, `t` of the way down: where it
/// lies on the ground (under the tip, between it and the ring point), how
/// wide, and how dark (a share of the marker's opacity). It gathers and
/// darkens as the arrow nears, and goes with it.
fn shadow_pose(side: Vec2, t: f32) -> (Vec2, f32, f32) {
    let pose = arrow_pose(side, t);
    let t = t.clamp(0.0, 1.0);
    let at = Vec2::new(pose.tip.x, ring_point(side).y);
    let width = SHADOW_WIDTH.0 + (SHADOW_WIDTH.1 - SHADOW_WIDTH.0) * t;
    (at, width, pose.alpha * (0.2 + 0.25 * t))
}

fn arrow_pose(side: Vec2, t: f32) -> ArrowPose {
    let t = t.clamp(0.0, 1.0);
    let heading = arrow_heading(side);
    // Ease in: it falls faster as it nears the ring.
    let left = START_LIFT * (1.0 - t * t);
    let tip = ring_point(side) - heading * left;
    let gone = ((t - (1.0 - EVAPORATE)) / EVAPORATE).clamp(0.0, 1.0);
    let length = 1.0 - gone * gone * 0.85;
    // Mostly there until the very end, so it reads as reaching the ring.
    let alpha = (1.0 - gone * gone) * (t / 0.12).min(1.0);
    ArrowPose {
        centre: tip - heading * (ARROW_SIZE.x * length / 2.0),
        tip,
        length,
        alpha,
    }
}

/// How opaque the marker is at `age` seconds: in quickly, held, then out.
fn marker_alpha(age: f32) -> f32 {
    let fade_in = (age / 0.08).min(1.0);
    let fade_out = (1.0 - (age - FADE_FROM) / (DURATION - FADE_FROM)).clamp(0.0, 1.0);
    fade_in * fade_out
}

/// The ring's size on screen: a circle `RING_RADIUS` tiles across on the
/// ground, swelling a little and settling back as the arrows arrive.
fn ring_size(age: f32) -> Vec2 {
    let k = ((age - LAND) / SWELL_SECONDS).clamp(0.0, 1.0);
    let grow = 1.0 + SWELL * (k * std::f32::consts::PI).sin();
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
    mut arrows: Query<
        (&MarkerArrow, &mut Transform, &mut Sprite),
        (Without<MarkerRing>, Without<MarkerShadow>),
    >,
    mut rings: Query<
        &mut Sprite,
        (
            With<MarkerRing>,
            Without<MarkerArrow>,
            Without<MarkerShadow>,
        ),
    >,
    mut shadows: Query<
        (&MarkerShadow, &mut Transform, &mut Sprite),
        (Without<MarkerRing>, Without<MarkerArrow>),
    >,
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
                    // Its shadow on the ground, over the ring.
                    parent.spawn((
                        MarkerShadow { side },
                        Sprite {
                            image: art.shadow.clone(),
                            custom_size: Some(Vec2::new(SHADOW_WIDTH.0, SHADOW_WIDTH.0 / 2.0)),
                            color: Color::BLACK.with_alpha(0.0),
                            ..default()
                        },
                        Transform::from_xyz(
                            0.0,
                            0.0,
                            layers::GROUND_DECAL - layers::OVERLAY + 0.01,
                        ),
                    ));
                    parent.spawn((
                        MarkerArrow { side },
                        Sprite {
                            image: art.arrow.clone(),
                            custom_size: Some(ARROW_SIZE),
                            color: COLOR.with_alpha(0.0),
                            ..default()
                        },
                        Transform::from_translation(arrow_pose(side, 0.0).centre.extend(0.0)),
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
            if let Ok((shadow, mut transform, mut sprite)) = shadows.get_mut(child) {
                let (at, width, dark) = shadow_pose(shadow.side, t);
                transform.translation.x = at.x;
                transform.translation.y = at.y;
                sprite.custom_size = Some(Vec2::new(width, width / 2.0));
                sprite.color = Color::BLACK.with_alpha(alpha * dark);
                continue;
            }
            let Ok((arrow, mut transform, mut sprite)) = arrows.get_mut(child) else {
                continue;
            };
            let pose = arrow_pose(arrow.side, t);
            let heading = arrow_heading(arrow.side);
            transform.translation = pose.centre.extend(0.0);
            transform.rotation = Quat::from_rotation_z(heading.y.atan2(heading.x));
            // Shorter along its length, a little thinner too.
            transform.scale = Vec3::new(pose.length, 0.6 + 0.4 * pose.length, 1.0);
            sprite.color = COLOR.with_alpha(alpha * pose.alpha);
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
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let (inside, rim) = arrow_coverage(px, py, w as f32, h as f32);
            // Shaded like a rounded solid (tinted by the sprite colour),
            // inside a near-black rim.
            let lit = arrow_light(px, py, w as f32, h as f32);
            let value = (255.0 * lit * inside / (inside + rim).max(1e-3)) as u8;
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

/// How lit the arrow is at pixel (x, y) of a `w` x `h` arrow texture, 0..1:
/// lit from its upper edge, a bright ridge just above its middle line, and
/// shading into its lower edge, so it reads as a solid, rounded arrow
/// rather than a flat cut-out.
fn arrow_light(x: f32, y: f32, w: f32, h: f32) -> f32 {
    let cy = h / 2.0;
    // How far across the arrow (-1 at its upper edge, 1 at its lower), by
    // the half-thickness of the part it is in: the head's narrows to its
    // tip, the shaft's is fixed.
    let head_base = w - HEAD_LENGTH * SUPERSAMPLE as f32;
    let half = if x >= head_base {
        (cy * (w - x) / (w - head_base)).max(1.0)
    } else {
        SHAFT_HALF * h
    };
    let across = ((y - cy) / half).clamp(-1.0, 1.0);
    let ridge = (-((across + 0.3) / 0.28).powi(2)).exp();
    (0.82 - 0.38 * across + 0.3 * ridge).clamp(0.3, 1.0)
}

/// A soft round shadow: black, densest in the middle and fading to nothing
/// at the edge; drawn squashed, it lies on the ground.
fn shadow_image() -> Image {
    let side = SHADOW_TEXTURE;
    let mut rgba = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let r = Vec2::new(x as f32 + 0.5, y as f32 + 0.5)
                .distance(Vec2::splat(side as f32 / 2.0))
                / (side as f32 / 2.0);
            let a = (1.0 - r).clamp(0.0, 1.0);
            rgba.extend_from_slice(&[0, 0, 0, (a * a * 255.0) as u8]);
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
    let rim = 2.0 * SUPERSAMPLE as f32 / 2.0;
    // Signed distance (negative inside) to the arrow: a head HEAD_LENGTH
    // long ending in the tip at w, full height at its base; a shaft
    // 2 * SHAFT_HALF * h thick behind it.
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
        (SHAFT_HALF * h - dy).min(x - 0.05 * w)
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
    fn arrows_drop_from_above_onto_the_rings_edge_and_vanish_there() {
        let mut aims = Vec::new();
        for side in SIDES {
            let start = arrow_pose(side, 0.0);
            let end = arrow_pose(side, 1.0);
            // The tip ends on the ring's edge, on its own side.
            assert!((end.tip - ring_point(side)).length() < 1e-3);
            aims.push(end.tip);
            // It starts well above that point, not off to the side: it
            // comes down, mostly straight.
            let drop = start.tip - end.tip;
            assert!(drop.y > 0.75 * START_LIFT, "{drop:?}");
            assert!(drop.x.abs() < drop.y, "{drop:?}");
            // From outside its point, leaning in.
            assert!(drop.x * ring_point(side).x > 0.0, "{drop:?}");
            // It points down.
            assert!(arrow_heading(side).y < -0.75);
            // Its shadow gathers under it, darker as it nears, and goes
            // with it.
            let (_, far_width, far_dark) = shadow_pose(side, 0.2);
            let (near_at, near_width, near_dark) = shadow_pose(side, 0.6);
            assert!(near_width > far_width && near_dark > far_dark);
            assert!((near_at.y - ring_point(side).y).abs() < 1e-3);
            assert!(shadow_pose(side, 1.0).2 < 1e-6);
            // Whole and visible on the way, gone on arrival, shrunk
            // toward its tip.
            let mid = arrow_pose(side, 0.4);
            assert_eq!(mid.length, 1.0);
            assert!(mid.alpha > 0.99);
            assert!(end.alpha < 1e-6);
            assert!(end.length < 0.3);
            assert!(arrow_pose(side, 0.85).alpha < 1.0);
            // Always falling.
            let mut last = start.tip.y;
            for k in 1..=10 {
                let y = arrow_pose(side, k as f32 / 10.0).tip.y;
                assert!(y < last);
                last = y;
            }
        }
        // Fanned out: no two arrows start in one column.
        for (i, a) in SIDES.iter().enumerate() {
            for b in &SIDES[i + 1..] {
                let (a, b) = (arrow_pose(*a, 0.0).tip, arrow_pose(*b, 0.0).tip);
                assert!((a.x - b.x).abs() > 20.0, "{a:?} {b:?}");
            }
        }
        // Four different points round the ring.
        for (i, a) in aims.iter().enumerate() {
            for b in &aims[i + 1..] {
                assert!(a.distance(*b) > 15.0);
            }
        }
    }

    #[test]
    fn the_arrow_is_shaded_like_a_solid() {
        let (w, h) = (
            ARROW_SIZE.x * SUPERSAMPLE as f32,
            ARROW_SIZE.y * SUPERSAMPLE as f32,
        );
        let x = w / 3.0;
        let half = SHAFT_HALF * h;
        let upper = arrow_light(x, h / 2.0 - half * 0.3, w, h);
        let lower = arrow_light(x, h / 2.0 + half * 0.8, w, h);
        assert!(upper > 0.95 && lower < 0.65, "{upper} {lower}");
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
        // It swells as the arrows arrive, then settles back.
        let swollen = ring_size(LAND + SWELL_SECONDS / 2.0);
        assert!(swollen.x > size.x * 1.1);
        assert!((ring_size(LAND + SWELL_SECONDS).x - size.x).abs() < 1e-3);
        assert!((ring_size(0.0).x - size.x).abs() < 1e-3);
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
