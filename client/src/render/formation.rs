//! The formation being dragged out with the right button
//! (`InputState::formation_drag`): a ring in the player's colour on the
//! ground at every spot a selected unit will stand on, worked out with the
//! sim's own `shared::formation::layout`, and a line with an arrowhead from
//! just past where the press began to the pointer, for the way they will
//! face.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use shared::formation::{layout, Member};
use shared::{Domain, EntityType, FormationRank};

use super::borders::border_color;
use super::layers;
use super::lines::{ribbon, LineMaterial};
use crate::input::{InputState, SelectionState};
use crate::session::SimSession;

/// A ring's radius for a unit of each rank, as a share of its spacing.
const RING: f32 = 0.36;
/// Sides drawn to make a ring.
const RING_SIDES: usize = 20;
/// How far past the press the facing line starts, in tiles.
const LINE_GAP: f32 = 0.6;
/// The arrowhead's sides, in tiles.
const HEAD: f32 = 0.55;

#[derive(Component)]
pub struct FormationPreview;

/// What the drawn preview shows: its spots with each one's ring radius, and
/// the facing line.
#[derive(Resource, Default, PartialEq)]
pub struct DrawnFormation(Vec<(Vec2, f32)>, Option<[Vec2; 2]>);

/// The selected units a formation places (the player's own, on land:
/// ships spread out as usual, and aircraft take no such orders), as layout
/// members. With none, a right-button
/// drag is a plain move.
pub fn formation_members(session: &SimSession, selected: &[shared::EntityId]) -> Vec<Member> {
    let (Some(snapshot), Some(info)) = (session.current.as_ref(), session.info.as_ref()) else {
        return Vec::new();
    };
    selected
        .iter()
        .filter_map(|id| {
            let entity = snapshot.entities.iter().find(|e| e.id == *id)?;
            let EntityType::Unit(unit) = entity.entity_type else {
                return None;
            };
            if entity.owner != Some(session.player) || entity.inside.is_some() {
                return None;
            }
            let def = info.unit_def(unit)?;
            (!matches!(def.domain, Domain::Sea | Domain::Air)).then_some(Member {
                position: (entity.position[0], entity.position[2]),
                rank: def.rank,
            })
        })
        .collect()
}

/// Points around a ring on the grid, as segments.
fn ring(center: Vec2, radius: f32) -> Vec<[Vec2; 2]> {
    let point = |i: usize| {
        let angle = i as f32 / RING_SIDES as f32 * std::f32::consts::TAU;
        center + Vec2::new(angle.cos(), angle.sin()) * radius
    };
    (0..RING_SIDES).map(|i| [point(i), point(i + 1)]).collect()
}

pub fn update_formation_preview(
    mut commands: Commands,
    session: NonSend<SimSession>,
    input: Res<InputState>,
    selection: Res<SelectionState>,
    mut drawn: ResMut<DrawnFormation>,
    previews: Query<Entity, With<FormationPreview>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<LineMaterial>>,
) {
    let mut wanted = DrawnFormation::default();
    if let Some((center, facing)) = input.formation_drag() {
        let members = formation_members(&session, &selection.selected);
        if !members.is_empty() {
            let spots = layout((center.x, center.y), (facing.x, facing.y), &members);
            wanted.0 = spots
                .into_iter()
                .zip(&members)
                .map(|((x, z), member)| (Vec2::new(x, z), ring_radius(member.rank)))
                .collect();
            let to = input.formation_to.unwrap_or(center);
            let from = center + facing * LINE_GAP;
            if (to - center).length() > LINE_GAP + 0.1 {
                wanted.1 = Some([from, to]);
            }
        }
    }
    if wanted == *drawn {
        return;
    }
    for preview in &previews {
        commands.entity(preview).despawn();
    }
    *drawn = wanted;
    if drawn.0.is_empty() {
        return;
    }
    let color = border_color(session.player).mix(&Color::WHITE, 0.2);
    let material = materials.add(LineMaterial::default());
    let mut segments: Vec<[Vec2; 2]> = drawn
        .0
        .iter()
        .flat_map(|&(spot, radius)| ring(spot, radius))
        .collect();
    let rings = ribbon(&segments, 2.5, color.with_alpha(0.9));
    commands.spawn((
        FormationPreview,
        Mesh2d(meshes.add(rings)),
        MeshMaterial2d(material.clone()),
        Transform::from_xyz(0.0, 0.0, layers::GROUND_DECAL + 0.06),
    ));
    if let Some([from, to]) = drawn.1 {
        segments.clear();
        segments.push([from, to]);
        let back = (from - to).normalize_or_zero() * HEAD;
        for turn in [0.5_f32, -0.5] {
            let (sin, cos) = turn.sin_cos();
            let side = Vec2::new(back.x * cos - back.y * sin, back.x * sin + back.y * cos);
            segments.push([to, to + side]);
        }
        commands.spawn((
            FormationPreview,
            Mesh2d(meshes.add(ribbon(&segments, 3.0, color.with_alpha(0.95)))),
            MeshMaterial2d(material),
            Transform::from_xyz(0.0, 0.0, layers::GROUND_DECAL + 0.07),
        ));
    }
}

/// A ring's radius for a unit of `rank`, in tiles.
fn ring_radius(rank: FormationRank) -> f32 {
    rank.spacing() * RING
}

/// Remove the preview when a match ends.
pub fn teardown_formation_preview(
    mut commands: Commands,
    mut drawn: ResMut<DrawnFormation>,
    previews: Query<Entity, With<FormationPreview>>,
) {
    for preview in &previews {
        commands.entity(preview).despawn();
    }
    *drawn = DrawnFormation::default();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ring_closes_on_itself() {
        let segments = ring(Vec2::new(2.0, 3.0), 0.5);
        assert_eq!(segments.len(), RING_SIDES);
        assert!(segments[0][0].distance(segments[RING_SIDES - 1][1]) < 1e-5);
        assert!(segments
            .iter()
            .all(|[a, _]| (a.distance(Vec2::new(2.0, 3.0)) - 0.5).abs() < 1e-5));
    }
}
