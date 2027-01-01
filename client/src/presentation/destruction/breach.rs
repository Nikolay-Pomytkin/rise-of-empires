//! A wall opens on the frame it falls. Only the two broken edges remain.
//! The grid is the floor here, with Z up until the last projection.

use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;
use std::f32::consts::PI;

use super::CLEAR;
use crate::iso::grid_to_screen;
use crate::render::curved_walls::{WALL_HEIGHT, WORLD_PX_PER_HEIGHT};

const BOUNCE: f32 = 0.14;
const SETTLED: f32 = 0.8;

#[derive(Component)]
pub(crate) struct Breach(Vec<Block>);

struct Block {
    start: Vec3,
    end: Vec3,
    half: Vec3,
    yaw: f32,
    turn: f32,
    flight: f32,
}

impl Block {
    fn pose(&self, t: f32) -> (Vec3, Quat) {
        let p = (t / self.flight).clamp(0., 1.);
        let bounce = ((t - self.flight) / BOUNCE).clamp(0., 1.);
        let travel = p * 0.91 + bounce * 0.09;
        let mut center = self.start.lerp(self.end, travel);
        let drop = self.start.z - self.end.z;
        center.z =
            self.end.z + drop * (1. - p * p + 0.44 * p * (1. - p) + 0.24 * bounce * (1. - bounce));
        let rotation = Quat::from_rotation_z(self.yaw + 0.65 * travel)
            * Quat::from_rotation_y(self.turn * travel);
        (center, rotation)
    }
}

fn project(v: Vec3) -> Vec2 {
    grid_to_screen(v.x, v.y) + Vec2::Y * (v.z * WORLD_PX_PER_HEIGHT)
}

impl Breach {
    pub(super) fn new(axis: Vec2, gate: bool, seed: u64) -> (Self, Mesh) {
        let mut state = seed as u32;
        let mut random = || {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) as f32 / 16777216.
        };
        let mut blocks = Vec::new();
        let mut uvs = Vec::new();
        let mut indices = Vec::new();
        // A diagonal runs further through the tile. Seen end-on, send
        // some chips past the shoulders of the two surviving posts.
        let span = axis / axis.abs().max_element();
        let end_on = (1. - (axis.x - axis.y).abs()).max(0.);
        let courses = if gate { 15 } else { 13 };
        for sign in [-1., 1.] {
            let out = sign * span;
            for i in 0..courses {
                let level = (i as f32 + random()) / courses as f32;
                let h = 0.14 + level * if gate { 1.15 } else { WALL_HEIGHT - 0.14 };
                let size = if i % 2 == 0 {
                    0.073 + 0.049 * random()
                } else {
                    0.025 + 0.031 * random()
                };
                let half = Vec3::new(size, size * 0.77, size * 0.63);
                let side = if i % 4 < 2 { -1. } else { 1. };
                let start = out * (0.18 + size + 0.17 * random())
                    + axis.perp() * side * (0.22 * random() + 0.19 * end_on);
                let end = out * (0.48 + 0.32 * random())
                    + axis.perp() * side * (0.45 * random() + 0.36 * end_on);
                blocks.push(Block {
                    start: start.extend(h),
                    end: end.extend(half.z),
                    half,
                    yaw: axis.to_angle() + random() - 0.5,
                    turn: sign * PI * if random() < 0.6 { 1. } else { 2. },
                    flight: 0.43 * h.sqrt() + 0.14 * random(),
                });
                // One contact shadow and three visible faces. Each samples
                // a small patch of the original wall texture.
                for _ in 0..4 {
                    let k = uvs.len() as u32;
                    let (u, v) = (random() * 0.85, 0.08 + random() * 0.65);
                    uvs.extend([[u, v], [u + size, v], [u + size, v + size], [u, v + size]]);
                    indices.extend([k, k + 1, k + 2, k, k + 2, k + 3]);
                }
            }
        }
        let n = uvs.len();
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.; 3]; n])
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; n])
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.; 4]; n])
            .with_inserted_indices(Indices::U32(indices));
        let motion = Self(blocks);
        motion.at(0., &mut mesh);
        (motion, mesh)
    }

    pub(super) fn moving(t: f32, dt: f32) -> bool {
        dt > 0. && (t - dt < SETTLED || t > CLEAR - 2.)
    }

    pub(super) fn at(&self, t: f32, mesh: &mut Mesh) {
        let mut positions = None;
        let mut colors = None;
        for (attr, values) in mesh.attributes_mut() {
            match values {
                VertexAttributeValues::Float32x3(p) if attr.id == Mesh::ATTRIBUTE_POSITION.id => {
                    positions = Some(p)
                }
                VertexAttributeValues::Float32x4(c) => colors = Some(c),
                _ => {}
            }
        }
        let (Some(positions), Some(colors)) = (positions, colors) else {
            return;
        };
        let alpha = ((CLEAR - t) / 2.).clamp(0., 1.);
        let mut offset = 0;
        let mut quad = |center: Vec2, a: Vec2, b: Vec2, tint: [f32; 4]| {
            for p in [
                center - a - b,
                center + a - b,
                center + a + b,
                center - a + b,
            ] {
                positions[offset] = [p.x, p.y, 0.];
                colors[offset] = tint;
                offset += 1;
            }
        };
        for block in &self.0 {
            let (at, rotation) = block.pose(t);
            let ground = grid_to_screen(at.x, at.y);
            let r = 53. * block.half.x;
            quad(
                ground,
                Vec2::X * r,
                Vec2::Y * (0.48 * r),
                [0.06, 0.04, 0.03, alpha * 0.75 / (1. + at.z * 6.)],
            );
            let shade = 0.9 - 0.44 * (t / block.flight).min(1.).powi(2);
            let axes = Vec3::AXES.map(|a| rotation * a);
            let edges = axes.map(project);
            for i in 0..3 {
                let (j, k) = ((i + 1) % 3, (i + 2) % 3);
                // The winding after projection tells which of the two
                // opposite faces is towards the camera as the block turns.
                let sign = edges[j].perp_dot(edges[k]).signum();
                let normal = axes[i] * sign;
                let light =
                    shade * (0.26 + 0.98 * normal.dot(Vec3::new(-0.55, 0.10, 0.83)).max(0.));
                quad(
                    project(at + normal * block.half[i]),
                    edges[j] * (sign * block.half[j]),
                    edges[k] * block.half[k],
                    [light, light * 0.95, light * 0.91, alpha],
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_edges_tumble_bounce_and_leave_the_lane_clear() {
        for axis in [
            Vec2::X,
            Vec2::Y,
            Vec2::ONE.normalize(),
            Vec2::new(2., -1.).normalize(),
        ] {
            for seed in 0..12 {
                let (fall, mut mesh) = Breach::new(axis, seed % 2 == 0, seed);
                let mut sides = [false; 2];
                for block in &fall.0 {
                    let along = |p: Vec3| p.truncate().dot(axis);
                    let start = along(block.start);
                    sides[usize::from(start > 0.)] = true;
                    let (mid, turn) = block.pose(block.flight * 0.5);
                    assert!(along(mid).abs() > start.abs());
                    assert!(turn.dot(block.pose(0.).1).abs() < 0.9);
                    let (impact, _) = block.pose(block.flight);
                    assert!(block.pose(block.flight + BOUNCE * 0.5).0.z > impact.z);
                    assert!(block.flight + BOUNCE <= SETTLED);
                    let (end, _) = block.pose(SETTLED);
                    assert!(end.distance(block.end) < 1e-5 && end.z < 0.1);
                    assert!(along(end) * start.signum() - block.half.length() > 0.28);
                }
                assert_eq!(sides, [true; 2]);
                fall.at(CLEAR, &mut mesh);
                let Some(VertexAttributeValues::Float32x4(colors)) =
                    mesh.attribute(Mesh::ATTRIBUTE_COLOR)
                else {
                    panic!()
                };
                assert!(colors.iter().all(|c| c[3] == 0.));
            }
        }
    }
}
