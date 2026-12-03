//! The game's own pointer: a steel arrowhead in two facets, lit from the
//! upper left, with a dark edge and a soft shadow. It is painted here at
//! startup, so it needs no file, and set on the window; egui is told not to
//! swap it for the system's cursors (a pointing hand over buttons, a text
//! bar over text).

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::window::{CursorIcon, CustomCursor, CustomCursorImage, PrimaryWindow};
use bevy_egui::EguiGlobalSettings;

/// Side of the cursor image, in pixels.
const SIZE: usize = 32;
/// The pixel the pointer points with: the arrow's tip.
const HOTSPOT: (u16, u16) = (2, 2);

/// The arrow's outline, in pixels (x right, y down): the tip, down the left
/// edge, in to the tail, down and out to its end, back up, and out to the
/// right wing.
const ARROW: [(f32, f32); 7] = [
    (2.0, 2.0),
    (2.0, 24.5),
    (7.6, 19.4),
    (11.6, 28.2),
    (15.6, 26.4),
    (11.8, 17.9),
    (19.2, 17.9),
];
/// Where the two facets meet: from the tip to the middle of the tail.
const RIDGE: ((f32, f32), (f32, f32)) = ((2.0, 2.0), (13.6, 27.3));

pub struct CursorPlugin;

impl Plugin for CursorPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, set_cursor);
    }
}

fn set_cursor(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut egui: ResMut<EguiGlobalSettings>,
    windows: Query<Entity, With<PrimaryWindow>>,
) {
    egui.enable_cursor_icon_updates = false;
    let image = Image::new(
        Extent3d {
            width: SIZE as u32,
            height: SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        cursor_pixels(),
        TextureFormat::Rgba8UnormSrgb,
        // The window reads the pixels on the CPU.
        RenderAssetUsages::all(),
    );
    let cursor = CursorIcon::Custom(CustomCursor::Image(CustomCursorImage {
        handle: images.add(image),
        hotspot: HOTSPOT,
        ..default()
    }));
    for window in &windows {
        commands.entity(window).insert(cursor.clone());
    }
}

/// Signed distance from `p` to the arrow's outline: negative inside.
fn arrow_distance(p: Vec2) -> f32 {
    let mut inside = false;
    let mut nearest = f32::MAX;
    for i in 0..ARROW.len() {
        let a = Vec2::from(ARROW[i]);
        let b = Vec2::from(ARROW[(i + 1) % ARROW.len()]);
        let ab = b - a;
        let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
        nearest = nearest.min(p.distance(a + ab * t));
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    if inside {
        -nearest
    } else {
        nearest
    }
}

/// The steel at `p`: the left facet catches the light, the right is in
/// shade, both darkening toward the tail; brightest just inside the left
/// edge, where the bevel turns to the light.
fn steel(p: Vec2, depth: f32) -> [f32; 3] {
    let (r0, r1) = (Vec2::from(RIDGE.0), Vec2::from(RIDGE.1));
    let left = (r1 - r0).perp_dot(p - r0) > 0.0;
    let down = ((p.y - 2.0) / 26.0).clamp(0.0, 1.0);
    let (top, bottom) = if left {
        ([0.93, 0.94, 0.96], [0.7, 0.72, 0.76])
    } else {
        ([0.66, 0.68, 0.72], [0.42, 0.44, 0.49])
    };
    let mut colour: [f32; 3] = std::array::from_fn(|c| top[c] + (bottom[c] - top[c]) * down);
    if left && depth < 1.6 {
        colour = colour.map(|v| (v + 0.12).min(1.0));
    }
    colour
}

/// The cursor, `SIZE` pixels square, as sRGB RGBA bytes.
pub fn cursor_pixels() -> Vec<u8> {
    const SAMPLES: usize = 4;
    const EDGE: f32 = 1.15;
    let outline = [0.07, 0.06, 0.05];
    let shadow_offset = Vec2::new(1.4, 1.8);
    let mut pixels = Vec::with_capacity(SIZE * SIZE * 4);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let mut rgb = [0.0f32; 3];
            let mut alpha = 0.0f32;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let p = Vec2::new(
                        x as f32 + (sx as f32 + 0.5) / SAMPLES as f32,
                        y as f32 + (sy as f32 + 0.5) / SAMPLES as f32,
                    );
                    let d = arrow_distance(p);
                    let (colour, a) = if d < -0.55 {
                        (steel(p, -d), 1.0)
                    } else if d < EDGE {
                        (outline, 1.0)
                    } else if arrow_distance(p - shadow_offset) < 0.8 {
                        ([0.0; 3], 0.32)
                    } else {
                        ([0.0; 3], 0.0)
                    };
                    for c in 0..3 {
                        rgb[c] += colour[c] * a;
                    }
                    alpha += a;
                }
            }
            let n = (SAMPLES * SAMPLES) as f32;
            let a = alpha / n;
            for value in rgb {
                // Premultiplied sums back to straight colour.
                let straight = if alpha > 0.0 { value / alpha } else { 0.0 };
                pixels.push((straight.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
            pixels.push((a.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
        let i = (y * SIZE + x) * 4;
        [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
    }

    #[test]
    fn the_arrow_points_from_its_hotspot() {
        let pixels = cursor_pixels();
        assert_eq!(pixels.len(), SIZE * SIZE * 4);
        // The tip is drawn, right at the hotspot.
        let (hx, hy) = (HOTSPOT.0 as usize, HOTSPOT.1 as usize);
        assert!(pixel(&pixels, hx, hy)[3] > 100);
        // Inside, light steel on the left facet, darker on the right.
        let left = pixel(&pixels, 5, 12);
        let right = pixel(&pixels, 12, 15);
        assert_eq!(left[3], 255);
        assert_eq!(right[3], 255);
        assert!(left[0] > right[0] && left[0] > 150, "{left:?} {right:?}");
        // The edge is dark, and well away from the arrow it is clear.
        assert!(pixel(&pixels, 1, 10)[0] < 60);
        assert_eq!(pixel(&pixels, 28, 4)[3], 0);
        assert_eq!(pixel(&pixels, 2, 30)[3], 0);
    }
}
