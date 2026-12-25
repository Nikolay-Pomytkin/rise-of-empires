//! National borders on the map: a team-coloured line around each player's
//! territory (see `shared::territory`).
//!
//! The world and minimap share a smoothed outline of the resolved territory.
//! It sits on the ground under units, buildings and the fog of war.
//!
//! City borders (a smaller dashed circle around each town center) show only
//! for a selected town center, and for all your cities while you place a
//! building that must stand in a city.

mod contours;

pub(crate) use contours::{contours, Contour};
use std::f32::consts::TAU;

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use shared::{Claim, PlayerId, CITY_RADIUS};

use super::layers;
use super::lines::{border_ribbon, ribbon, LineMaterial};
use crate::input::{BuildingPlacementState, SelectionState};
use crate::session::SimSession;

/// Include the outer half tile of the city district.
const CITY_EDGE: f32 = CITY_RADIUS + 0.5;
/// Segments drawn, then skipped, along a city border's dashes.
const DASH: usize = 2;

/// Marker for city border meshes.
#[derive(Component)]
pub struct CityLine;

/// The cities the current city border meshes were built for.
#[derive(Resource, Default)]
pub struct DrawnCities(Vec<Claim>);

/// Points per dashed city circle.
const SEGMENTS: usize = 128;

/// The colour of a player's border, rally lines and flags: their team
/// colour, a little brighter so it reads against the grass.
pub fn border_color(player: PlayerId) -> Color {
    let [r, g, b] = super::team_rgb(Some(player));
    Color::srgb_u8(r, g, b).mix(&Color::WHITE, 0.12)
}

/// Marker for border meshes, so a match teardown can remove them.
#[derive(Component)]
pub struct BorderLine;

/// Reuse the world geometry for the minimap, including disputed edges.
#[derive(Resource, Default)]
pub struct DrawnBorders {
    claims: Vec<Claim>,
    pub paths: Vec<Contour>,
}

/// Rebuild the border lines whenever the borders change.
pub fn update_borders(
    mut commands: Commands,
    session: NonSend<SimSession>,
    mut drawn: ResMut<DrawnBorders>,
    lines: Query<Entity, With<BorderLine>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<LineMaterial>>,
) {
    let Some(info) = session.info.as_ref() else {
        return;
    };
    let territory = info.territory();
    if territory.claims() == drawn.claims.as_slice() {
        return;
    }
    drawn.claims = territory.claims().to_vec();
    drawn.paths = contours(territory);
    for line in &lines {
        commands.entity(line).despawn();
    }
    if drawn.paths.is_empty() {
        return;
    }
    let material = materials.add(LineMaterial::default());
    for (width, alpha, z) in [(8.0, 0.14, 0.0), (2.0, 0.8, 0.01)] {
        let mesh = border_ribbon(
            drawn.paths.iter().map(|path| {
                let color = |id| border_color(id).with_alpha(alpha);
                let right = (!path.right.is_neutral()).then(|| color(path.right));
                (path.points.as_slice(), color(path.left), right)
            }),
            width,
        );
        commands.spawn((
            BorderLine,
            Mesh2d(meshes.add(mesh)),
            MeshMaterial2d(material.clone()),
            Transform::from_xyz(0.0, 0.0, layers::GROUND_DECAL - 0.2 + z),
        ));
    }
}

/// Dashed circle segments (pairs of grid points) around a city.
pub fn city_segments(city: &Claim) -> Vec<[Vec2; 2]> {
    let center = Vec2::new(city.x, city.z);
    let point = |i: usize| center + Vec2::from_angle(TAU * i as f32 / SEGMENTS as f32) * CITY_EDGE;
    (0..SEGMENTS)
        .filter(|i| (i / DASH) % 2 == 0)
        .map(|i| [point(i), point(i + 1)])
        .collect()
}

/// The cities whose borders should show: the selected town centers, or all of
/// the player's cities while they place a building that belongs in a city.
fn shown_cities(
    session: &SimSession,
    selection: &SelectionState,
    placement: &BuildingPlacementState,
) -> Vec<Claim> {
    let Some(info) = session.info.as_ref() else {
        return Vec::new();
    };
    let cities = info.territory().cities();
    let placing_city_building = placement
        .placing
        .and_then(|building| info.building_def(building))
        .is_some_and(|def| def.city_only || def.per_city.is_some());
    if placing_city_building {
        return cities
            .filter(|c| c.owner == selection.active_player)
            .copied()
            .collect();
    }
    cities
        .filter(|claim| selection.selected.iter().any(|id| id.0 == claim.id))
        .copied()
        .collect()
}

/// Rebuild the city border lines whenever the cities to show change.
#[allow(clippy::too_many_arguments)]
pub fn update_city_borders(
    mut commands: Commands,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    placement: Res<BuildingPlacementState>,
    mut drawn: ResMut<DrawnCities>,
    lines: Query<Entity, With<CityLine>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<LineMaterial>>,
) {
    let cities = shown_cities(&session, &selection, &placement);
    if cities == drawn.0 {
        return;
    }
    for line in &lines {
        commands.entity(line).despawn();
    }
    drawn.0 = cities;
    if drawn.0.is_empty() {
        return;
    }
    let material = materials.add(LineMaterial::default());
    for city in &drawn.0 {
        let team = border_color(city.owner);
        // Paler than the national border, so the two read apart.
        let color = team.mix(&Color::WHITE, 0.45);
        let segments = city_segments(city);
        for (width, alpha, z) in [(8.0, 0.16, 0.02), (2.5, 0.9, 0.03)] {
            commands.spawn((
                CityLine,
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
    mut drawn_cities: ResMut<DrawnCities>,
    lines: Query<Entity, Or<(With<BorderLine>, With<CityLine>)>>,
) {
    for line in &lines {
        commands.entity(line).despawn();
    }
    *drawn = DrawnBorders::default();
    drawn_cities.0.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claim(id: u64, owner: u8, x: f32) -> Claim {
        Claim::new(id, PlayerId(owner), x, 0.0)
    }

    #[test]
    fn city_borders_are_dashed_circles_inside_the_national_border() {
        let segments = city_segments(&claim(1, 1, 5.0));
        assert_eq!(segments.len(), SEGMENTS / 2);
        for [a, b] in &segments {
            for p in [a, b] {
                let r = p.distance(Vec2::new(5.0, 0.0));
                assert!((r - CITY_EDGE).abs() < 0.01 && r < shared::BORDER_RADIUS);
            }
        }
    }
}
