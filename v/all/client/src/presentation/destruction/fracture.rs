//! Small independent pieces of the actual sprite. Shared corners give a
//! seamless first frame. Each piece rotates around its own centre and lands
//! inside the projected footprint. The base and team pass share one mesh.

use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;
use bevy::sprite::Anchor;

pub(super) const DURATION: f32 = 0.74;

#[derive(Component)]
pub(crate) struct Fracture(Vec<Piece>);

struct Piece {
    corners: [Vec2; 4],
    center: Vec2,
    shift: Vec2,
    delay: f32,
    spin: f32,
    flight: f32,
}

impl Fracture {
    pub(super) fn new(size: Vec2, anchor: Anchor, width: f32, seed: u64) -> (Self, Mesh) {
        let mut state = (seed as u32).wrapping_mul(0x935b_891f);
        let mut random = || {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) as f32 / 16777216.
        };
        let cols = (width / 40.).round().clamp(3., 8.) as usize;
        let rows = (size.y / 34.).round().clamp(3., 8.) as usize;
        let mut grid = Vec::new();
        for j in 0..=rows {
            for i in 0..=cols {
                let mut fraction = |n: usize, total: usize| {
                    let jitter = if n == 0 || n == total {
                        0.
                    } else {
                        0.54 * (random() - 0.5)
                    };
                    (n as f32 + jitter) / total as f32
                };
                grid.push(Vec2::new(fraction(i, cols), fraction(j, rows)));
            }
        }
        let mut pieces = Vec::new();
        let mut uvs = Vec::new();
        let mut indices = Vec::new();
        // Work from the roof down. The lowest courses give way first and
        // the ridge hangs for a moment before following the walls.
        for j in 0..rows {
            for i in 0..cols {
                let row = j * (cols + 1) + i;
                let uv = [row, row + cols + 1, row + cols + 2, row + 1].map(|k| grid[k]);
                let corners =
                    uv.map(|v| (Vec2::new(v.x, 1. - v.y) - Vec2::splat(0.5) - anchor.0) * size);
                let center = corners.iter().sum::<Vec2>() / 4.;
                let edge = (width * 0.5 - center.x.abs()).max(0.);
                let floor = -edge * (0.11 + 0.18 * random());
                let drop = (center.y - floor).max(0.);
                let delay = 0.012 + 0.079 * random() + 0.063 * (drop / size.y);
                let flight = (2. * drop / 1420.).sqrt().clamp(0.12, 0.49);
                let shift = Vec2::new((random() - 0.5) * width * 0.13 - center.x * 0.16, -drop);
                pieces.push(Piece {
                    corners,
                    center,
                    shift,
                    delay,
                    flight,
                    spin: (random() - 0.5) * 1.1,
                });
                let k = uvs.len() as u32;
                uvs.extend(uv.map(|v| v.to_array()));
                indices.extend([k, k + 1, k + 2, k, k + 2, k + 3]);
            }
        }
        let n = uvs.len();
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.; 3]; n])
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; n])
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.; 4]; n])
            .with_inserted_indices(Indices::U32(indices));
        let this = Self(pieces);
        this.at(0., &mut mesh);
        (this, mesh)
    }

    pub(super) fn at(&self, t: f32, mesh: &mut Mesh) {
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
        else {
            return;
        };
        for (piece, positions) in self.0.iter().zip(positions.chunks_exact_mut(4)) {
            let p = ((t - piece.delay) / piece.flight).clamp(0., 1.);
            let rotation = Rot2::radians(piece.spin * p);
            let offset = piece.shift * Vec2::new(p, p * p);
            for (vertex, original) in positions.iter_mut().zip(piece.corners) {
                let point = piece.center + offset + rotation * (original - piece.center);
                *vertex = [point.x, point.y, 0.];
            }
        }
        let Some(VertexAttributeValues::Float32x4(colors)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
        else {
            return;
        };
        for (piece, colors) in self.0.iter().zip(colors.chunks_exact_mut(4)) {
            let age = t - piece.delay;
            let alpha = ((piece.flight + 0.07 - age) / 0.16).clamp(0., 1.);
            let light = 0.34 + 0.66 * alpha;
            colors.fill([light, light, light, alpha]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_start_flush_stay_rigid_and_clear() {
        let size = Vec2::new(254., 197.);
        let anchor = Anchor(Vec2::new(0.03, -0.18));
        let (parts, mut mesh) = Fracture::new(size, anchor, 256., 7);
        let positions = |m: &Mesh| {
            let Some(VertexAttributeValues::Float32x3(p)) = m.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!()
            };
            p.iter().copied().map(Vec3::from).collect::<Vec<_>>()
        };
        let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!()
        };
        let initial = positions(&mesh);
        for (&[u, v], &p) in uv.iter().zip(&initial) {
            assert!(
                p.truncate()
                    .distance((Vec2::new(u, 1. - v) - anchor.0 - Vec2::splat(0.5)) * size)
                    < 0.001
            );
        }
        parts.at(0.27, &mut mesh);
        let moving = positions(&mesh);
        assert_ne!(initial, moving);
        for (start, now) in initial.chunks_exact(4).zip(moving.chunks_exact(4)) {
            for j in 1..4 {
                assert!((start[0].distance(start[j]) - now[0].distance(now[j])).abs() < 0.001);
            }
        }
        parts.at(DURATION, &mut mesh);
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!()
        };
        assert!(colors.iter().all(|v| v[3] == 0.));
    }
}
