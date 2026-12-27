//! Coast and river geometry shared by both map generations.

/// Approximate signed distance in tiles to the nearest inlet or island.
/// Negative inside any of the overlapping ellipses.
pub(super) fn shore(x: f32, z: f32, shapes: &[(f32, f32, f32, f32)]) -> f32 {
    let mut d = f32::MAX;
    for &(cx, cz, rx, rz) in shapes {
        let (u, v) = ((x - cx) / rx, (z - cz) / rz);
        d = d.min(((u * u + v * v).sqrt() - 1.0) * rx.min(rz));
    }
    d
}

type Point = (f32, f32);

fn mix(a: Point, b: Point, t: f32) -> Point {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

fn direction(a: Point, b: Point) -> Point {
    let (dx, dz) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dz * dz).sqrt();
    (dx / len, dz / len)
}

/// Trace the channel at sub-tile intervals to avoid gaps at tight bends.
pub(super) fn sample(path: &[Point], scale: f32, mut stamp: impl FnMut(f32, f32, [i8; 2])) {
    for (i, &b) in path.iter().enumerate() {
        // Join adjacent midpoints with a quadratic Bezier. The two
        // arcs at every midpoint share a tangent.
        let a = mix(path[i.saturating_sub(1)], b, 0.5);
        let c = mix(b, path[(i + 1).min(path.len() - 1)], 0.5);
        let steps = (160.0 * scale) as usize + 1;
        for j in 0..steps {
            let t = (j as f32 + 0.5) / steps as f32;
            let (start, end) = (mix(a, b, t), mix(b, c, t));
            let (x, z) = mix(start, end, t);
            let (dx, dz) = direction(start, end);
            let flow = [(dx * 127.) as i8, (dz * 127.) as i8];
            stamp(x, z, flow);
        }
    }
}
