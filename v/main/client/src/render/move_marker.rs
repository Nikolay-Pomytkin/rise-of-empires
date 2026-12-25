//! Move confirmation at the exact ground point, including orders into fog.
//! An ivory lozenge pins the click while a gold ripple opens or four compass
//! points settle inward. Both play once on the local clock, independent of sim speed.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::layers;
use crate::camera::{CameraState, MainCamera};
use crate::iso::grid_to_screen;
use crate::settings::{MarkerStyle, Settings};

const DURATION: f32 = 0.55;

#[derive(Resource, Default)]
pub struct MoveMarkerQueue(pub Vec<Vec2>);

#[derive(Resource)]
pub struct MoveMarkerArt {
    pin: Handle<Image>,
    ripple: Handle<Image>,
    compass: Handle<Image>,
}

impl FromWorld for MoveMarkerArt {
    fn from_world(world: &mut World) -> Self {
        let mut images = world.resource_mut::<Assets<Image>>();
        Self {
            pin: images.add(stamp(|x, y| 0.66 - x - y, 0.16)),
            ripple: images.add(stamp(|x, y| 0.045 - (x.hypot(y) - 0.78).abs(), 0.046)),
            // Mirror one open chevron around the centre and the diagonals.
            compass: images.add(stamp(
                |x, y| {
                    let (u, v) = (x.max(y), x.min(y));
                    (0.095 - (u - 0.5 - v * 0.87).abs()).min(0.28 - v)
                },
                0.05,
            )),
        }
    }
}

/// A signed inset from a mirrored shape, with an ink keyline to separate
/// the light centre from sand and snow. Only three small shared textures.
fn stamp(inset: impl Fn(f32, f32) -> f32, rim: f32) -> Image {
    const N: u32 = 128;
    let mut pixels = Vec::with_capacity((N * N * 4) as usize);
    let coord = |i: u32| (2. * (i as f32 + 0.5) / N as f32 - 1.).abs();
    for row in 0..N {
        for col in 0..N {
            let d = inset(coord(col), coord(row));
            let aa = |v: f32| (0.5 + v * N as f32 / 2.).clamp(0., 1.);
            let light = aa(d);
            let ink = aa(d + rim) * 0.82 * (1. - light);
            let a = light + ink;
            let gold = (0.34 + 0.77 * row as f32 / N as f32).clamp(0., 1.);
            let body = Vec3::new(255., 255. - 46. * gold, 244. - 130. * gold);
            let rgb = (body * light + Vec3::new(40., 23., 9.) * ink) / a.max(0.001);
            pixels.extend([
                rgb.x as u8,
                rgb.y as u8,
                rgb.z as u8,
                (255. * a).round() as u8,
            ]);
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: N,
            height: N,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image
}

#[derive(Component)]
pub struct MoveMarker {
    age: f32,
    part: Option<MarkerStyle>,
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl MoveMarker {
    fn pose(&self, zoom: f32) -> (Vec2, f32) {
        // Keep the projected decal legible at strategic zoom and small
        // enough to leave a citizen's feet visible at maximum magnification.
        let span = (56.0 / zoom).clamp(33.0, 64.0) * zoom;
        let fade = |start: f32| 1. - smooth((self.age - start) / (DURATION - start));
        match self.part {
            None => {
                let pin = 0.31 - 0.10 * smooth(self.age / 0.16);
                (Vec2::splat(span * pin), fade(0.22))
            }
            Some(style) => {
                let (scale, alpha) = match style {
                    MarkerStyle::Ripple => (
                        1.24 - 0.88 * (1. - (self.age / 0.5).min(1.)).powi(3),
                        fade(0.09),
                    ),
                    MarkerStyle::Compass => (1.20 - 0.50 * smooth(self.age / 0.20), fade(0.25)),
                };
                (Vec2::new(1., 0.5) * span * scale, alpha)
            }
        }
    }

    fn draw(&self, sprite: &mut Sprite, zoom: f32) {
        let (size, alpha) = self.pose(zoom);
        sprite.custom_size = Some(size);
        sprite.color = Color::WHITE.with_alpha(alpha);
    }
}

pub fn update_move_markers(
    mut commands: Commands,
    time: Res<Time>,
    settings: Res<Settings>,
    camera: Single<&CameraState, With<MainCamera>>,
    art: Res<MoveMarkerArt>,
    mut queue: ResMut<MoveMarkerQueue>,
    mut markers: Query<(Entity, &mut MoveMarker, &mut Sprite)>,
) {
    for (entity, mut marker, mut sprite) in &mut markers {
        marker.age += time.delta_secs();
        if marker.age >= DURATION {
            commands.entity(entity).despawn();
        } else {
            marker.draw(&mut sprite, camera.zoom);
        }
    }
    for grid in queue.0.drain(..) {
        let at = grid_to_screen(grid.x, grid.y);
        let outer = match settings.move_marker {
            MarkerStyle::Ripple => &art.ripple,
            MarkerStyle::Compass => &art.compass,
        };
        // Start at full opacity on the click frame. Keep both sprites above
        // fog so an order into uncharted land also receives feedback.
        for (part, image, z) in [
            (Some(settings.move_marker), outer, layers::OVERLAY),
            (None, &art.pin, layers::OVERLAY + 0.01),
        ] {
            let marker = MoveMarker { age: 0., part };
            let mut sprite = Sprite::from_image(image.clone());
            marker.draw(&mut sprite, camera.zoom);
            commands.spawn((marker, sprite, Transform::from_translation(at.extend(z))));
        }
    }
}

pub fn teardown_move_markers(
    mut commands: Commands,
    markers: Query<Entity, With<MoveMarker>>,
    mut queue: ResMut<MoveMarkerQueue>,
) {
    queue.0.clear();
    for entity in &markers {
        commands.entity(entity).despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn immediate_one_shot_at_every_zoom() {
        for zoom in [0.45, 1., 5.] {
            for part in [None, Some(MarkerStyle::Ripple), Some(MarkerStyle::Compass)] {
                let pose = |age| MoveMarker { part, age }.pose(zoom);
                assert_eq!(pose(0.).1, 1.);
                assert_eq!(pose(DURATION).1, 0.);
                let mut previous = pose(0.);
                for i in 1..=60 {
                    let (size, opacity) = pose(i as f32 * DURATION / 60.);
                    assert!(opacity <= previous.1 && opacity >= 0.);
                    assert!((6.0..=80.0).contains(&(size.x / zoom)));
                    assert_eq!(size.x, if part.is_some() { size.y * 2. } else { size.y });
                    if part == Some(MarkerStyle::Ripple) {
                        assert!(size.x >= previous.0.x);
                    } else {
                        assert!(size.x <= previous.0.x);
                    }
                    previous = (size, opacity);
                }
            }
        }
    }
}
