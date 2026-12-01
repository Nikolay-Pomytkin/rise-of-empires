//! National borders on the map: a team-coloured line around each player's
//! territory (see `shared::territory`).
//!
//! Territory is a union of discs around town centers, so its outline is made
//! of circular arcs. Each disc's circle is drawn except where it runs inside
//! another of the same player's discs. The line sits on the ground, under
//! units, buildings and the fog of war.

use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::NonSend;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::sprite_render::AlphaMode2d;
use shared::{Claim, PlayerId, Territory, BORDER_RADIUS};

use super::layers;
use crate::iso::grid_to_screen;
use crate::session::SimSession;

/// Points per border circle.
const SEGMENTS: usize = 128;
/// The territory edge: tiles are claimed out to `BORDER_RADIUS`, and a tile
/// reaches half a tile beyond its centre.
const EDGE: f32 = BORDER_RADIUS + 0.5;

/// Team colours for the first two players' borders, a little brighter than
/// their minimap dots.
pub const BORDER_COLORS: [Color; 2] = [Color::srgb(0.42, 0.62, 1.0), Color::srgb(1.0, 0.42, 0.34)];

/// The colour of a player's border. Players past the second use their team
/// colour as it is.
fn border_color(player: PlayerId) -> Color {
    let team = super::team_index(Some(player));
    BORDER_COLORS.get(team).copied().unwrap_or_else(|| {
        let [r, g, b] = super::team_rgb(Some(player));
        Color::srgb_u8(r, g, b)
    })
}

/// Marker for border meshes, so a match teardown can remove them.
#[derive(Component)]
pub struct BorderLine;

/// The claims the current border meshes were built from.
#[derive(Resource, Default)]
pub struct DrawnBorders(Vec<Claim>);

/// Border outline segments (pairs of grid points), per player.
pub fn border_segments(territory: &Territory) -> Vec<(PlayerId, Vec<[Vec2; 2]>)> {
    let claims = territory.claims();
    let mut players: Vec<PlayerId> = claims.iter().map(|c| c.owner).collect();
    players.sort_by_key(|p| p.0);
    players.dedup();
    players
        .into_iter()
        .map(|player| {
            let mine: Vec<&Claim> = claims.iter().filter(|c| c.owner == player).collect();
            let mut segments = Vec::new();
            for claim in &mine {
                let center = Vec2::new(claim.x, claim.z);
                let point =
                    |i: usize| center + Vec2::from_angle(TAU * i as f32 / SEGMENTS as f32) * EDGE;
                for i in 0..SEGMENTS {
                    let (a, b) = (point(i), point(i + 1));
                    let mid = (a + b) * 0.5;
                    let inside_another = mine.iter().any(|other| {
                        other.id != claim.id
                            && Vec2::new(other.x, other.z).distance(mid) < EDGE - 0.01
                    });
                    if !inside_another {
                        segments.push([a, b]);
                    }
                }
            }
            (player, segments)
        })
        .collect()
}

/// A ribbon of quads along `segments`, `width` world pixels wide.
fn ribbon(segments: &[[Vec2; 2]], width: f32, color: Color) -> Mesh {
    let mut positions = Vec::with_capacity(segments.len() * 4);
    let mut indices = Vec::with_capacity(segments.len() * 6);
    let rgba = color.to_linear().to_f32_array();
    for [a, b] in segments {
        let (a, b) = (grid_to_screen(a.x, a.y), grid_to_screen(b.x, b.y));
        let normal = (b - a).perp().normalize_or_zero() * width * 0.5;
        // Stretch each quad a little along the line so joints don't gap.
        let along = (b - a).normalize_or_zero() * width * 0.25;
        let base = positions.len() as u32;
        for p in [
            a - along + normal,
            b + along + normal,
            b + along - normal,
            a - along - normal,
        ] {
            positions.push([p.x, p.y, 0.0]);
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    let count = positions.len();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; count])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; count])
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![rgba; count])
    .with_inserted_indices(Indices::U32(indices))
}

/// Rebuild the border lines whenever the borders change.
pub fn update_borders(
    mut commands: Commands,
    session: NonSend<SimSession>,
    mut drawn: ResMut<DrawnBorders>,
    lines: Query<Entity, With<BorderLine>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let Some(runtime) = session.runtime.as_ref() else {
        return;
    };
    let territory = runtime.territory();
    if territory.claims() == drawn.0.as_slice() {
        return;
    }
    drawn.0 = territory.claims().to_vec();
    for line in &lines {
        commands.entity(line).despawn();
    }
    let material = materials.add(ColorMaterial {
        alpha_mode: AlphaMode2d::Blend,
        ..default()
    });
    for (player, segments) in border_segments(territory) {
        let color = border_color(player);
        // A soft wide glow under a crisp line.
        for (width, alpha, z) in [(10.0, 0.18, 0.0), (3.0, 0.85, 0.01)] {
            commands.spawn((
                BorderLine,
                Mesh2d(meshes.add(ribbon(&segments, width, color.with_alpha(alpha)))),
                MeshMaterial2d(material.clone()),
                Transform::from_xyz(0.0, 0.0, layers::GROUND_DECAL - 0.2 + z),
            ));
        }
    }
}

/// Remove border lines when a match ends.
pub fn teardown_borders(
    mut commands: Commands,
    mut drawn: ResMut<DrawnBorders>,
    lines: Query<Entity, With<BorderLine>>,
) {
    for line in &lines {
        commands.entity(line).despawn();
    }
    drawn.0.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claim(id: u64, owner: u8, x: f32) -> Claim {
        Claim {
            id,
            owner: PlayerId(owner),
            x,
            z: 0.0,
        }
    }

    #[test]
    fn one_town_center_draws_a_full_circle() {
        let territory = Territory::compute(60, &[claim(1, 1, 0.0)]);
        let borders = border_segments(&territory);
        assert_eq!(borders.len(), 1);
        assert_eq!(borders[0].1.len(), SEGMENTS);
    }

    #[test]
    fn overlapping_claims_skip_the_shared_inside() {
        let territory = Territory::compute(60, &[claim(1, 1, 0.0), claim(2, 1, 10.0)]);
        let segments = &border_segments(&territory)[0].1;
        assert!(segments.len() < 2 * SEGMENTS);
        // Nothing drawn inside the other disc.
        for [a, b] in segments {
            let mid = (*a + *b) * 0.5;
            let inside_both = mid.distance(Vec2::ZERO) < EDGE - 0.1
                && mid.distance(Vec2::new(10.0, 0.0)) < EDGE - 0.1;
            assert!(!inside_both, "{mid:?}");
        }
    }
}
