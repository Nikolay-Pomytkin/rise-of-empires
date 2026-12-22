//! Lines on the map (borders, rally lines): ribbons of quads whose edges
//! `line.wesl` smooths per pixel, since the camera takes one sample a pixel.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin};

use crate::iso::grid_to_screen;

/// How far a ribbon's mesh reaches past the line it draws, in world pixels:
/// room for the shader to fade the edge over a pixel at the farthest zoom.
const FRINGE: f32 = 2.0;

/// A line's material: the vertex colours times `tint`, with smooth edges.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct LineMaterial {
    #[uniform(0)]
    pub tint: LinearRgba,
}

impl Default for LineMaterial {
    fn default() -> Self {
        Self {
            tint: LinearRgba::WHITE,
        }
    }
}

impl Material2d for LineMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/line.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

/// Registers the line material.
pub struct LineMaterialPlugin;

impl Plugin for LineMaterialPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<LineMaterial>::default());
    }
}

/// A ribbon of quads along `segments` (pairs of grid points), `width` world
/// pixels wide, to draw with a [`LineMaterial`]. Each quad's UV runs from -1
/// to 1 across the line and along it, and the mesh goes [`FRINGE`] further.
pub(super) fn ribbon(segments: &[[Vec2; 2]], width: f32, color: Color) -> Mesh {
    let mut positions = Vec::with_capacity(segments.len() * 4);
    let mut uvs = Vec::with_capacity(segments.len() * 4);
    let mut indices = Vec::with_capacity(segments.len() * 6);
    let rgba = color.to_linear().to_f32_array();
    let half = (width * 0.5).max(0.001);
    for [a, b] in segments {
        let (a, b) = (grid_to_screen(a.x, a.y), grid_to_screen(b.x, b.y));
        let along = (b - a).normalize_or_zero();
        let across = along.perp();
        // Stretch each quad a little along the line so joints don't gap.
        let reach = a.distance(b) * 0.5 + width * 0.25;
        let middle = (a + b) * 0.5;
        let edge = Vec2::new(1.0 + FRINGE / half, 1.0 + FRINGE / reach.max(0.001));
        let base = positions.len() as u32;
        for (u, v) in [(1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)] {
            let p = middle + across * u * (half + FRINGE) + along * v * (reach + FRINGE);
            positions.push([p.x, p.y, 0.0]);
            uvs.push([u * edge.x, v * edge.y]);
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    let colors = vec![rgba; positions.len()];
    line_mesh(positions, uvs, colors, indices)
}

/// Stitch each border as a continuous strip. A shared border has a narrow
/// transition between team colours down its centre, never two overlapping
/// quads. Only the outer edges fade (the longitudinal UV stays zero).
pub(super) fn border_ribbon<'a>(
    paths: impl Iterator<Item = (&'a [Vec2], Color, Option<Color>)>,
    width: f32,
) -> Mesh {
    let mut positions = Vec::new();
    let mut colors = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();
    for (points, left, right) in paths {
        if points.len() < 2 {
            continue;
        }
        let project = |v: Vec2| grid_to_screen(v.x, v.y);
        let left = left.to_linear().to_f32_array();
        let half = if right.is_some() { width } else { width * 0.5 };
        let edge = 1. + FRINGE / half;
        let single = [(-edge, left), (edge, left)];
        let right = right.map(|c| c.to_linear().to_f32_array());
        let other = right.unwrap_or(left);
        let shared = [(-edge, other), (-0.14, other), (0.14, left), (edge, left)];
        let strip: &[_] = if right.is_some() { &shared } else { &single };
        let stride = strip.len() as u32;
        let last = points.len() - 1;
        let closed = points[0] == points[last];
        for (i, &p) in points.iter().enumerate() {
            let previous = if i == 0 && closed {
                last - 1
            } else {
                i.saturating_sub(1)
            };
            let next = if i == last && closed {
                1
            } else {
                (i + 1).min(last)
            };
            let from = project(p - points[previous]).normalize_or_zero();
            let to = project(points[next] - p).normalize_or_zero();
            // Both neighbours use this very same cross section, even at
            // the closing point. Limit the miter on very tight bends.
            let normal = (from + to).normalize_or_zero().perp();
            let miter = normal / normal.dot(to.perp()).max(normal.dot(from.perp())).max(0.7);
            let base = positions.len() as u32;
            for &(u, color) in strip {
                let at = project(p) + miter * (u * half);
                positions.push([at.x, at.y, 0.0]);
                colors.push(color);
                uvs.push([u, 0.]);
            }
            if i > 0 {
                for b in base..base + stride - 1 {
                    let a = b - stride;
                    indices.extend_from_slice(&[a, b, b + 1, a, b + 1, a + 1]);
                }
            }
        }
    }
    line_mesh(positions, uvs, colors, indices)
}

fn line_mesh(
    positions: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
) -> Mesh {
    let count = positions.len();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; count])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    #[test]
    fn borders_share_their_joins_and_only_fade_across_the_strip() {
        let points = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y, Vec2::ZERO];
        for (right, stride) in [(None, 2), (Some(Color::BLACK), 4)] {
            let mesh = border_ribbon(std::iter::once((&points[..], Color::WHITE, right)), 2.);
            let Some(VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("no positions");
            };
            let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
            else {
                panic!("no uvs");
            };
            assert_eq!(positions.len(), points.len() * stride);
            assert_eq!(&positions[..stride], &positions[positions.len() - stride..]);
            assert!(uvs.iter().all(|uv| uv[1] == 0.));
            assert_eq!(mesh.indices().unwrap().len(), 4 * (stride - 1) * 6);
        }
    }

    #[test]
    fn a_ribbons_uv_is_one_at_the_lines_edge() {
        let (from, to) = (Vec2::new(2.0, 3.0), Vec2::new(6.0, 4.0));
        let width = 3.0;
        let mesh = ribbon(&[[from, to]], width, Color::WHITE);
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("no positions");
        };
        let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!("no uvs");
        };
        assert_eq!((positions.len(), uvs.len()), (4, 4));
        let (a, b) = (grid_to_screen(from.x, from.y), grid_to_screen(to.x, to.y));
        let along = (b - a).normalize();
        let middle = (a + b) * 0.5;
        // The quad is stretched a quarter of the width past each end.
        let reach = a.distance(b) * 0.5 + width * 0.25;
        for (p, uv) in positions.iter().zip(uvs) {
            let offset = Vec2::new(p[0], p[1]) - middle;
            // UV is the distance from the line's middle, in half widths
            // across and half lengths along, so 1 is the line's own edge.
            let across = offset.dot(along.perp()) / (width * 0.5);
            let lengthwise = offset.dot(along) / reach;
            assert!((across - uv[0]).abs() < 1e-3, "{across} {uv:?}");
            assert!((lengthwise - uv[1]).abs() < 1e-3, "{lengthwise} {uv:?}");
            // And the mesh reaches the fringe past it, both ways.
            assert!((offset.dot(along.perp()).abs() - (width * 0.5 + FRINGE)).abs() < 1e-3);
            assert!((offset.dot(along).abs() - (reach + FRINGE)).abs() < 1e-3);
        }
    }
}
