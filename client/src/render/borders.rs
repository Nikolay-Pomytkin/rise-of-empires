//! National borders on the map: a team-coloured line around each player's
//! territory (see `shared::territory`).
//!
//! National borders follow the arcs of town and frontier castle claims.
//! Hide interior arcs and clip frontier extensions against higher priority
//! rival claims. The line sits on the ground, under
//! units, buildings and the fog of war.
//!
//! City borders (a smaller dashed circle around each town center) show only
//! for a selected town center, and for all your cities while you place a
//! building that must stand in a city.

use std::f32::consts::TAU;

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use shared::{Claim, PlayerId, Territory, CITY_RADIUS};

use super::layers;
use super::lines::{ribbon, LineMaterial};
use crate::input::{BuildingPlacementState, SelectionState};
use crate::session::SimSession;

/// The city edge, like [`EDGE`] for the national border.
const CITY_EDGE: f32 = CITY_RADIUS + 0.5;
/// Segments drawn, then skipped, along a city border's dashes.
const DASH: usize = 2;

/// Marker for city border meshes.
#[derive(Component)]
pub struct CityLine;

/// The cities the current city border meshes were built for.
#[derive(Resource, Default)]
pub struct DrawnCities(Vec<Claim>);

/// Points per border circle.
const SEGMENTS: usize = 128;
/// The usual territory edge: tiles are claimed out to `BORDER_RADIUS`, and a
/// tile reaches half a tile beyond its centre. See [`edge`].
#[cfg(test)]
const EDGE: f32 = shared::BORDER_RADIUS + 0.5;

/// Where a claim's border is drawn: its radius (wider with Civic research)
/// plus half a tile.
fn edge(claim: &Claim) -> f32 {
    claim.radius + 0.5
}

/// The colour of a player's border, rally lines and flags: their team
/// colour, a little brighter so it reads against the grass.
pub fn border_color(player: PlayerId) -> Color {
    let [r, g, b] = super::team_rgb(Some(player));
    Color::srgb_u8(r, g, b).mix(&Color::WHITE, 0.12)
}

/// Marker for border meshes, so a match teardown can remove them.
#[derive(Component)]
pub struct BorderLine;

/// The claims the current border meshes were built from.
#[derive(Resource, Default)]
pub struct DrawnBorders(Vec<Claim>);

/// Split the regular circle at exact crossings so a small castle arc
/// meets the much wider town arc even when their sample points differ.
fn border_angles(claim: &Claim, claims: &[Claim]) -> Vec<f32> {
    let mut angles: Vec<_> = (0..=SEGMENTS)
        .map(|i| TAU * i as f32 / SEGMENTS as f32)
        .collect();
    let r = edge(claim);
    for other in claims {
        if other.id == claim.id || (claim.is_city() && other.is_city()) {
            continue;
        }
        let offset = Vec2::new(other.x - claim.x, other.z - claim.z);
        let d = offset.length();
        let s = edge(other);
        if d >= r + s || d <= (r - s).abs() {
            continue;
        }
        let direction = offset.to_angle();
        let half_arc = ((r * r + d * d - s * s) / (2.0 * r * d))
            .clamp(-1.0, 1.0)
            .acos();
        angles.push((direction - half_arc).rem_euclid(TAU));
        angles.push((direction + half_arc).rem_euclid(TAU));
    }
    if angles.len() > SEGMENTS + 1 {
        angles.sort_unstable_by(f32::total_cmp);
        angles.dedup();
    }
    angles
}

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
            // Clip only the new frontier arcs. Where they meet a rival's
            // territory, the rival's existing line is the shared boundary.
            let blocked = |claim: &Claim, point: Vec2| {
                !claim.is_city()
                    && claims.iter().any(|other| {
                        other.owner != player
                            && other.priority() < claim.priority()
                            && point.distance(Vec2::new(other.x, other.z)) < edge(other)
                    })
            };
            let mut segments = Vec::new();
            for claim in &mine {
                let center = Vec2::new(claim.x, claim.z);
                let point = |angle| center + Vec2::from_angle(angle) * edge(claim);
                for arc in border_angles(claim, claims).windows(2) {
                    let mid = point((arc[0] + arc[1]) * 0.5);
                    let inside_another = mine.iter().any(|other| {
                        other.id != claim.id
                            && Vec2::new(other.x, other.z).distance(mid) < edge(other)
                            && !blocked(other, mid)
                    });
                    if !inside_another && !blocked(claim, mid) {
                        segments.push([point(arc[0]), point(arc[1])]);
                    }
                }
            }
            (player, segments)
        })
        .collect()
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
    if territory.claims() == drawn.0.as_slice() {
        return;
    }
    drawn.0 = territory.claims().to_vec();
    for line in &lines {
        commands.entity(line).despawn();
    }
    let material = materials.add(LineMaterial::default());
    for (player, segments) in border_segments(territory) {
        let color = border_color(player);
        // A soft wide glow under a fine line.
        for (width, alpha, z) in [(8.0, 0.14, 0.0), (2.0, 0.8, 0.01)] {
            commands.spawn((
                BorderLine,
                Mesh2d(meshes.add(ribbon(&segments, width, color.with_alpha(alpha)))),
                MeshMaterial2d(material.clone()),
                Transform::from_xyz(0.0, 0.0, layers::GROUND_DECAL - 0.2 + z),
            ));
        }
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
    drawn.0.clear();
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
                assert!((r - CITY_EDGE).abs() < 0.01 && r < EDGE);
            }
        }
    }

    #[test]
    fn a_wider_border_is_drawn_wider() {
        let wide = Claim {
            radius: shared::BORDER_RADIUS + 4.0,
            ..claim(1, 1, 0.0)
        };
        let territory = Territory::compute(60, &[wide]);
        let borders = border_segments(&territory);
        for [a, _] in &borders[0].1 {
            assert!((a.length() - (EDGE + 4.0)).abs() < 0.01);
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
    fn a_castle_bends_only_the_near_edge_and_stops_at_a_rival() {
        let city = claim(1, 1, 0.0);
        let castle = Claim::frontier(&[city], 2, city.owner, 19.0, 0.0).unwrap();
        let land = Territory::compute(70, &[city, castle]);
        let borders = border_segments(&land);
        let points = borders[0].1.iter().flatten();
        assert!(points.clone().any(|p| p.x > EDGE + 2.9));
        assert!(points.clone().all(|p| p.x >= -EDGE && p.y.abs() <= EDGE));
        assert!(!points
            .clone()
            .any(|p| p.y.abs() < 1.0 && (p.x - EDGE).abs() < 0.1));

        let rival = claim(3, 2, 46.0);
        let land = Territory::compute(70, &[city, castle, rival]);
        for [a, b] in &border_segments(&land)[0].1 {
            assert!(((*a + *b) * 0.5).distance(Vec2::new(rival.x, rival.z)) >= edge(&rival));
        }
    }

    #[test]
    fn castle_arcs_join_the_city_without_gaps() {
        let city = claim(1, 1, 0.0);
        for (x, z) in [(17.0, 0.0), (19.5, 0.0), (13.0, -13.5)] {
            let castle = Claim::frontier(&[city], 2, city.owner, x, z).unwrap();
            let borders = border_segments(&Territory::compute(50, &[city, castle]));
            let segments = &borders[0].1;
            for [_, end] in segments {
                assert!(
                    segments
                        .iter()
                        .any(|[start, _]| start.distance(*end) < 0.001),
                    "gap at {end} for castle at ({x}, {z})"
                );
            }
        }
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
