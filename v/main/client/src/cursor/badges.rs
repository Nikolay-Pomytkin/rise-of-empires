//! Emblems for the order pointers, painted in the arrow's lower right.
//!
//! No files and no font: each mark is a few stamps (disks, bars, a ring, a
//! polygon) around [`AT`]. Later stamps cover earlier ones. Light comes from
//! the upper left, the same way as the arrow and the hammer, and each mark
//! gets the same dark edge and soft shadow.

use bevy::prelude::*;

use super::{raster, OrderCursor};

/// Where the emblem sits, in cursor pixels (x right, y down): tucked into
/// the arrow's lower right, clear of the tip.
const AT: Vec2 = Vec2::new(23.8, 22.6);
/// Stamps are drawn in a small frame, then grown so the mark is readable
/// beside the arrow. The edge stays a fraction of a pixel.
const SCALE: f32 = 1.42;
/// Fill inside this distance; the dark edge runs out to [`EDGE`].
const FILL: f32 = -0.04;
const EDGE: f32 = 0.51;
const OUTLINE: [f32; 3] = [0.07, 0.06, 0.05];

const STEEL: [f32; 3] = [0.78, 0.80, 0.86];
const GOLD: [f32; 3] = [0.93, 0.70, 0.26];
const GOLD_BRIGHT: [f32; 3] = [1.0, 0.86, 0.42];
const WOOD: [f32; 3] = [0.66, 0.42, 0.22];
const WHEAT: [f32; 3] = [0.95, 0.76, 0.22];
const STRAW: [f32; 3] = [0.72, 0.55, 0.20];
const TIE: [f32; 3] = [0.46, 0.28, 0.13];
const FISH: [f32; 3] = [0.30, 0.62, 0.70];
const FISH_PALE: [f32; 3] = [0.78, 0.90, 0.88];
const FISH_DEEP: [f32; 3] = [0.20, 0.46, 0.54];
const RED: [f32; 3] = [0.90, 0.16, 0.12];
const RED_BRIGHT: [f32; 3] = [0.98, 0.32, 0.20];
const GLOVE: [f32; 3] = [0.80, 0.58, 0.38];
const CUFF: [f32; 3] = [0.46, 0.30, 0.18];
const INK: [f32; 3] = [0.10, 0.12, 0.14];

struct Stamp {
    shape: Shape,
    rgb: [f32; 3],
}

enum Shape {
    Disk { c: Vec2, r: f32 },
    Bar { a: Vec2, b: Vec2, r: f32 },
    Ring { r: f32, half: f32 },
    Poly { n: u8, pts: [Vec2; 8] },
}

/// The pointer for `order`, as sRGB RGBA bytes. The hammer is the placing
/// hammer. Every other order is the arrow, plus its emblem when it has one.
pub(super) fn pixels(order: OrderCursor) -> Vec<u8> {
    match order {
        OrderCursor::Arrow => super::cursor_pixels(),
        OrderCursor::Hammer => super::hammer_pixels(),
        order => {
            let mut image = super::cursor_pixels();
            over(&mut image, &emblem_pixels(&stamps(order)));
            image
        }
    }
}

fn stamps(order: OrderCursor) -> Vec<Stamp> {
    match order {
        OrderCursor::Attack => swords(),
        OrderCursor::Wheat => wheat(),
        OrderCursor::Pickaxe => pickaxe(),
        OrderCursor::Axe => axe(),
        OrderCursor::Shield => shield(),
        OrderCursor::Fish => fish(),
        OrderCursor::Trade => trade(),
        OrderCursor::Work => hand(),
        OrderCursor::Blocked => blocked(),
        OrderCursor::Arrow | OrderCursor::Hammer => Vec::new(),
    }
}

fn swords() -> Vec<Stamp> {
    let mut stamps = Vec::new();
    // The sword from the upper right lies under the one from the upper left.
    stamps.extend(sword(Vec2::new(4.2, -4.6), Vec2::new(-3.4, 4.0)));
    stamps.extend(sword(Vec2::new(-4.2, -4.6), Vec2::new(3.4, 4.0)));
    stamps
}

/// A sword from its point to its pommel: blade, gold guard, wooden grip.
fn sword(tip: Vec2, pommel: Vec2) -> [Stamp; 4] {
    let along = |t: f32| tip.lerp(pommel, t);
    let dir = (pommel - tip).normalize();
    let side = Vec2::new(-dir.y, dir.x);
    let guard = along(0.58);
    [
        bar(tip, along(0.64), 1.0, STEEL),
        bar(guard - side * 1.55, guard + side * 1.55, 0.62, GOLD),
        bar(along(0.66), along(0.90), 0.74, WOOD),
        disk(pommel.x, pommel.y, 0.98, GOLD),
    ]
}

fn wheat() -> Vec<Stamp> {
    let mut stamps = vec![
        bar(Vec2::new(0.0, 3.7), Vec2::new(0.0, -0.7), 0.46, STRAW),
        bar(Vec2::new(-0.1, 3.4), Vec2::new(-2.35, 0.1), 0.4, STRAW),
        bar(Vec2::new(0.1, 3.4), Vec2::new(2.35, 0.1), 0.4, STRAW),
    ];
    // Three ears, parted so they don't collapse into one lump.
    for (centre, axis) in [
        (Vec2::new(0.0, -2.85), Vec2::new(0.05, -1.0)),
        (Vec2::new(-2.55, -2.15), Vec2::new(-0.72, -0.7)),
        (Vec2::new(2.55, -2.15), Vec2::new(0.72, -0.7)),
    ] {
        stamps.push(poly(diamond(centre, axis, 2.15, 0.92), WHEAT));
    }
    stamps.push(bar(
        Vec2::new(0.15, -4.7),
        Vec2::new(0.45, -5.7),
        0.14,
        STRAW,
    ));
    stamps.push(bar(
        Vec2::new(-3.7, -3.3),
        Vec2::new(-4.35, -4.15),
        0.12,
        STRAW,
    ));
    stamps.push(bar(
        Vec2::new(3.7, -3.3),
        Vec2::new(4.45, -4.15),
        0.12,
        STRAW,
    ));
    stamps.push(bar(
        Vec2::new(-2.15, 1.85),
        Vec2::new(2.15, 1.85),
        0.62,
        TIE,
    ));
    stamps.push(disk(0.0, 1.85, 0.78, TIE));
    stamps
}

fn pickaxe() -> Vec<Stamp> {
    vec![
        // Short handle: the head, pointed at both ends, is the whole idea.
        bar(Vec2::new(0.2, 0.15), Vec2::new(2.15, 4.05), 0.92, WOOD),
        poly(
            [
                Vec2::new(-5.35, -1.55),
                Vec2::new(-1.7, -2.85),
                Vec2::new(1.9, -2.45),
                Vec2::new(5.2, -1.05),
                Vec2::new(1.75, -0.15),
                Vec2::new(-1.75, -0.45),
            ],
            STEEL,
        ),
    ]
}

fn axe() -> Vec<Stamp> {
    vec![
        bar(Vec2::new(1.65, -1.35), Vec2::new(2.05, 4.2), 0.9, WOOD),
        // A tall cutting edge on the left. The pick's head is the long one.
        poly(
            [
                Vec2::new(-4.85, -4.15),
                Vec2::new(-5.05, 0.15),
                Vec2::new(-1.15, -0.55),
                Vec2::new(1.45, -1.85),
                Vec2::new(-0.55, -3.45),
            ],
            STEEL,
        ),
    ]
}

fn shield() -> Vec<Stamp> {
    const OUTER: [Vec2; 7] = [
        Vec2::new(0.0, 5.15),
        Vec2::new(-3.85, 1.7),
        Vec2::new(-4.15, -1.7),
        Vec2::new(-2.2, -4.7),
        Vec2::new(2.2, -4.7),
        Vec2::new(4.15, -1.7),
        Vec2::new(3.85, 1.7),
    ];
    const INNER: [Vec2; 7] = [
        Vec2::new(0.0, 3.7),
        Vec2::new(-2.7, 1.15),
        Vec2::new(-2.95, -1.25),
        Vec2::new(-1.5, -3.35),
        Vec2::new(1.5, -3.35),
        Vec2::new(2.95, -1.25),
        Vec2::new(2.7, 1.15),
    ];
    vec![
        poly(OUTER, GOLD),
        poly(INNER, STEEL),
        disk(0.0, -0.15, 1.15, GOLD_BRIGHT),
    ]
}

fn fish() -> Vec<Stamp> {
    vec![
        poly(
            [
                Vec2::new(1.7, 0.15),
                Vec2::new(5.45, -2.15),
                Vec2::new(4.35, 0.25),
                Vec2::new(5.45, 2.35),
            ],
            FISH_DEEP,
        ),
        bar(Vec2::new(-3.15, 0.2), Vec2::new(1.9, 0.15), 1.72, FISH),
        bar(
            Vec2::new(-2.1, 0.85),
            Vec2::new(1.05, 0.95),
            0.82,
            FISH_PALE,
        ),
        poly(
            [
                Vec2::new(-0.5, -1.25),
                Vec2::new(1.35, -1.15),
                Vec2::new(0.55, -3.25),
            ],
            FISH_DEEP,
        ),
        disk(-2.25, -0.15, 0.58, INK),
        disk(-2.42, -0.38, 0.22, [0.92, 0.96, 0.98]),
    ]
}

fn trade() -> Vec<Stamp> {
    // The upper coin sits behind; the nearer one overlaps it.
    vec![
        disk(1.35, -1.45, 2.45, GOLD),
        disk(1.35, -1.45, 1.35, GOLD_BRIGHT),
        disk(-1.05, 0.95, 2.75, GOLD),
        disk(-1.05, 0.95, 1.55, GOLD_BRIGHT),
        disk(-1.75, 0.25, 0.42, [1.0, 0.95, 0.75]),
    ]
}

/// A raised leather glove. Paint the palm over the bases of the
/// fingers so the knuckles read as one shape at native size.
fn hand() -> Vec<Stamp> {
    let mut glove = vec![];
    for (x, tip) in [(-1.7, -3.8), (-0.1, -4.7), (1.5, -4.1), (3.1, -3.0)] {
        glove.push(bar(Vec2::new(x, 0.4), Vec2::new(x, tip), 0.78, GLOVE));
    }
    glove.extend([
        bar(Vec2::new(-0.7, 2.0), Vec2::new(-4.0, -0.8), 1.05, GLOVE),
        bar(Vec2::new(-0.65, 0.95), Vec2::new(1.6, 0.95), 2.25, GLOVE),
        bar(Vec2::new(-1.25, 3.55), Vec2::new(2.4, 3.55), 0.89, CUFF),
    ]);
    glove
}

fn blocked() -> Vec<Stamp> {
    vec![
        Stamp {
            shape: Shape::Ring {
                r: 3.85,
                half: 1.05,
            },
            rgb: RED,
        },
        // Upper left to lower right, the usual "no".
        bar(
            Vec2::new(-2.85, -2.85),
            Vec2::new(2.85, 2.85),
            0.92,
            RED_BRIGHT,
        ),
    ]
}

fn disk(x: f32, y: f32, r: f32, rgb: [f32; 3]) -> Stamp {
    Stamp {
        shape: Shape::Disk {
            c: Vec2::new(x, y),
            r,
        },
        rgb,
    }
}

fn bar(a: Vec2, b: Vec2, r: f32, rgb: [f32; 3]) -> Stamp {
    Stamp {
        shape: Shape::Bar { a, b, r },
        rgb,
    }
}

fn poly<const N: usize>(pts: [Vec2; N], rgb: [f32; 3]) -> Stamp {
    assert!(N <= 8, "emblem polygon has too many corners");
    let mut stored = [Vec2::ZERO; 8];
    for (i, point) in pts.into_iter().enumerate() {
        stored[i] = point;
    }
    Stamp {
        shape: Shape::Poly {
            n: N as u8,
            pts: stored,
        },
        rgb,
    }
}

/// A grain of wheat: long along `axis`, narrower across it.
fn diamond(centre: Vec2, axis: Vec2, half_long: f32, half_wide: f32) -> [Vec2; 4] {
    let axis = axis.normalize();
    let side = Vec2::new(-axis.y, axis.x);
    [
        centre + axis * half_long,
        centre + side * half_wide,
        centre - axis * half_long * 0.82,
        centre - side * half_wide,
    ]
}

fn emblem_pixels(stamps: &[Stamp]) -> Vec<u8> {
    raster(|p| sample(stamps, p))
}

fn sample(stamps: &[Stamp], p: Vec2) -> ([f32; 3], f32) {
    for stamp in stamps.iter().rev() {
        let d = stamp.distance(p);
        if d < FILL {
            return (tone(stamp.rgb, p, stamp.anchor(), -d), 1.0);
        }
        if d < EDGE {
            return (OUTLINE, 1.0);
        }
    }
    let shifted = p - Vec2::new(1.2, 1.5);
    let shadow = stamps
        .iter()
        .map(|stamp| stamp.distance(shifted))
        .fold(f32::MAX, f32::min);
    if shadow < 0.5 {
        ([0.0; 3], 0.34)
    } else {
        ([0.0; 3], 0.0)
    }
}

/// Brighter toward the upper left, with a thin glint just inside that edge.
fn tone(rgb: [f32; 3], p: Vec2, anchor: Vec2, depth: f32) -> [f32; 3] {
    let light = Vec2::new(-0.55, -0.84).normalize();
    let lit = (p - anchor).normalize_or_zero().dot(light);
    let body = 0.9 + 0.18 * (lit * 0.5 + 0.5);
    let mut colour = rgb.map(|channel| (channel * body).min(1.0));
    if depth < 0.85 && lit > 0.2 {
        let glint = (1.0 - depth / 0.85) * (lit - 0.2) * 0.38;
        colour = colour.map(|channel| (channel + glint).min(1.0));
    }
    colour
}

impl Stamp {
    fn distance(&self, world: Vec2) -> f32 {
        let p = (world - AT) / SCALE;
        let local = match self.shape {
            Shape::Disk { c, r } => p.distance(c) - r,
            Shape::Bar { a, b, r } => {
                let ab = b - a;
                let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
                p.distance(a + ab * t) - r
            }
            Shape::Ring { r, half } => (p.length() - r).abs() - half,
            Shape::Poly { n, pts } => poly_distance(p, &pts[..n as usize]),
        };
        local * SCALE
    }

    fn anchor(&self) -> Vec2 {
        let local = match self.shape {
            Shape::Disk { c, .. } => c,
            Shape::Bar { a, b, .. } => (a + b) * 0.5,
            Shape::Ring { .. } => Vec2::ZERO,
            Shape::Poly { n, pts } => {
                pts[..n as usize].iter().copied().sum::<Vec2>() / f32::from(n)
            }
        };
        AT + local * SCALE
    }
}

/// Signed distance to a polygon: negative inside. Concave outlines are fine;
/// the wheat ears and the shield are convex, the fish tail is not.
fn poly_distance(p: Vec2, pts: &[Vec2]) -> f32 {
    let mut inside = false;
    let mut nearest = f32::MAX;
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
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

/// `src` over `dst`. Both are straight (not premultiplied) RGBA. A soft
/// shadow does not darken the arrow; the emblem's own pixels do cover it.
fn over(dst: &mut [u8], src: &[u8]) {
    for (destination, source) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
        let source_a = f32::from(source[3]) / 255.0;
        if source_a == 0.0 {
            continue;
        }
        let shadow = source_a < 0.55 && source[0] < 16 && destination[3] > 0;
        if shadow {
            continue;
        }
        let dest_a = f32::from(destination[3]) / 255.0;
        let out_a = source_a + dest_a * (1.0 - source_a);
        for channel in 0..3 {
            let s = f32::from(source[channel]) / 255.0;
            let d = f32::from(destination[channel]) / 255.0;
            let out = (s * source_a + d * dest_a * (1.0 - source_a)) / out_a;
            destination[channel] = (out.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
        destination[3] = (out_a.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
}
