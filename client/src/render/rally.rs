//! Rally points: where a selected building sends the units it trains, drawn
//! as a dashed line from the building to a small team-coloured flag. A
//! selected soldier's patrol is drawn the same way, from the end it set out
//! from to the one it was sent to. Active trade links are solid red, with
//! no flag, and stay in place as caravans make the return trip.

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::NonSend;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::sprite_render::AlphaMode2d;
use shared::{
    BuildingType, EntityId, EntityType, PlayerId, RallyPoint, Territory, UnitType, WorldSnapshot,
};

use super::borders::border_color;
use super::layers;
use super::lines::{ribbon, LineMaterial};
use crate::input::SelectionState;
use crate::iso::grid_to_screen;
use crate::session::SimSession;

/// Length of each dash, and of each gap, in tiles.
const DASH: f32 = 0.45;

#[derive(Component)]
pub struct RallyMarker;

/// One drawn rally line: from the building to the rally point (grid), and
/// its owner.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RallyLine {
    pub from: Vec2,
    pub to: Vec2,
    pub owner: PlayerId,
}

/// The lines the current markers were built from.
#[derive(Resource, Default, PartialEq)]
pub struct DrawnRally {
    orders: Vec<RallyLine>,
    trade: TradeLines,
}

#[derive(Debug, Default, PartialEq)]
struct TradeLines {
    selected: Vec<[Vec2; 2]>,
    other: Vec<[Vec2; 2]>,
}

/// A caravan reveals the network. A market narrows it to that post, a
/// town to its whole city. Roads can outlive a route, so use live orders.
fn trade_lines(
    snapshot: &WorldSnapshot,
    territory: &Territory,
    selected: &[EntityId],
    player: PlayerId,
) -> TradeLines {
    let own = |id| {
        let index = snapshot.entities.binary_search_by_key(&id, |e| e.id).ok()?;
        let e = &snapshot.entities[index];
        (e.owner == Some(player)).then_some(e)
    };
    let mut network = false;
    let mut posts = false;
    for &id in selected {
        match own(id).map(|e| e.entity_type) {
            Some(EntityType::Unit(UnitType::Caravan)) => {
                network = true;
                break;
            }
            Some(EntityType::Building(BuildingType::Market | BuildingType::TownCenter)) => {
                posts = true
            }
            _ => {}
        }
    }
    let mut lines = TradeLines::default();
    if !network && !posts {
        return lines;
    }
    // Collapse shared routes, including caravans assigned in reverse.
    let mut links = std::collections::BTreeMap::new();
    for unit in &snapshot.entities {
        let Some(route) = unit.trade else { continue };
        if unit.owner != Some(player) {
            continue;
        }
        let pair = (route.home.min(route.away), route.home.max(route.away));
        *links.entry(pair).or_insert(false) |= selected.contains(&unit.id);
    }
    let post = |id| {
        let e = own(id)?;
        if e.construction.is_some() || e.assimilating.is_some() {
            return None;
        }
        let p = Vec2::new(e.position[0], e.position[2]);
        let connected = posts
            && (selected.contains(&id)
                || territory
                    .city_at(player, p.x, p.y)
                    .is_some_and(|city| selected.contains(&EntityId(city.id))));
        Some((p, connected))
    };
    for ((a, b), direct) in links {
        let (Some((start, from)), Some((end, to))) = (post(a), post(b)) else {
            continue;
        };
        if direct || from || to {
            lines.selected.push([start, end]);
        } else if network {
            lines.other.push([start, end]);
        }
    }
    lines
}

/// The patrols of `player`'s own selected soldiers that are on one: each
/// from where it set out to where it was sent. Nobody is shown a rival's.
pub fn patrol_lines(
    snapshot: &WorldSnapshot,
    selected: &[shared::EntityId],
    player: PlayerId,
) -> Vec<RallyLine> {
    selected
        .iter()
        .filter_map(|id| snapshot.entities.iter().find(|e| e.id == *id))
        .filter(|soldier| soldier.owner == Some(player))
        .filter_map(|soldier| {
            let [from, to] = soldier.standing?.patrol?;
            Some(RallyLine {
                from: Vec2::from(from),
                to: Vec2::from(to),
                owner: player,
            })
        })
        .collect()
}

/// Rally lines for the selected buildings that have a rally point.
pub fn rally_lines(snapshot: &WorldSnapshot, selected: &[shared::EntityId]) -> Vec<RallyLine> {
    let position = |id| {
        snapshot
            .entities
            .iter()
            .find(|e| e.id == id)
            .map(|e| Vec2::new(e.position[0], e.position[2]))
    };
    selected
        .iter()
        .filter_map(|&id| {
            let building = snapshot.entities.iter().find(|e| e.id == id)?;
            let rally = building.production_queue.as_ref()?.rally?;
            let to = match rally {
                RallyPoint::Ground { x, z } => Vec2::new(x, z),
                RallyPoint::Building(target) => position(target)?,
            };
            Some(RallyLine {
                from: Vec2::new(building.position[0], building.position[2]),
                to,
                owner: building.owner?,
            })
        })
        .collect()
}

/// Dashes (pairs of grid points) along a straight line.
pub fn dashes(from: Vec2, to: Vec2) -> Vec<[Vec2; 2]> {
    let length = from.distance(to);
    if length < 0.01 {
        return Vec::new();
    }
    let step = (to - from) / length;
    let mut out = Vec::new();
    let mut t = 0.0;
    while t < length {
        let end = (t + DASH).min(length);
        out.push([from + step * t, from + step * end]);
        t += 2.0 * DASH;
    }
    out
}

/// A small flag on a pole, standing at `base` (screen space).
fn flag(base: Vec2, color: Color) -> Mesh {
    let pole = [
        base + Vec2::new(-1.2, 0.0),
        base + Vec2::new(1.2, 0.0),
        base + Vec2::new(1.2, 30.0),
        base + Vec2::new(-1.2, 30.0),
    ];
    let pennant = [
        base + Vec2::new(1.2, 30.0),
        base + Vec2::new(17.0, 24.0),
        base + Vec2::new(1.2, 18.0),
    ];
    let dark = Color::srgb(0.16, 0.12, 0.08).to_linear().to_f32_array();
    let team = color.to_linear().to_f32_array();
    let positions: Vec<[f32; 3]> = pole
        .iter()
        .chain(pennant.iter())
        .map(|p| [p.x, p.y, 0.0])
        .collect();
    let colors = vec![dark, dark, dark, dark, team, team, team];
    let count = positions.len();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; count])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; count])
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3, 4, 6, 5]))
}

/// Rebuild the rally markers whenever the selection or its rally points change.
pub fn update_rally_markers(
    mut commands: Commands,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    mut drawn: ResMut<DrawnRally>,
    markers: Query<Entity, With<RallyMarker>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut line_materials: ResMut<Assets<LineMaterial>>,
) {
    let lines = session
        .current
        .as_ref()
        .map(|snapshot| {
            let mut lines = rally_lines(snapshot, &selection.selected);
            lines.extend(patrol_lines(
                snapshot,
                &selection.selected,
                selection.active_player,
            ));
            let trade = session
                .info
                .as_ref()
                .map(|info| {
                    trade_lines(
                        snapshot,
                        info.territory(),
                        &selection.selected,
                        selection.active_player,
                    )
                })
                .unwrap_or_default();
            DrawnRally {
                orders: lines,
                trade,
            }
        })
        .unwrap_or_default();
    if lines == *drawn {
        return;
    }
    for marker in &markers {
        commands.entity(marker).despawn();
    }
    *drawn = lines;
    if drawn.orders.is_empty() && drawn.trade == TradeLines::default() {
        return;
    }
    let stroke = line_materials.add(LineMaterial::default());
    // A darker keyline keeps red readable against pale paving and snow.
    for (segments, width, color, depth) in [
        (
            &drawn.trade.other,
            2.4,
            Color::srgba(0.90, 0.16, 0.12, 0.80),
            0.01,
        ),
        (
            &drawn.trade.selected,
            3.8,
            Color::srgb(1.0, 0.27, 0.19),
            0.03,
        ),
    ] {
        if segments.is_empty() {
            continue;
        }
        for (w, tint, z) in [
            (width + 2.2, Color::srgba(0.20, 0.025, 0.02, 0.65), depth),
            (width, color, depth + 0.01),
        ] {
            commands.spawn((
                RallyMarker,
                Mesh2d(meshes.add(ribbon(segments, w, tint))),
                MeshMaterial2d(stroke.clone()),
                Transform::from_xyz(0.0, 0.0, layers::GROUND_DECAL + z),
            ));
        }
    }
    if drawn.orders.is_empty() {
        return;
    }
    let material = materials.add(ColorMaterial {
        alpha_mode: AlphaMode2d::Blend,
        ..default()
    });
    for line in &drawn.orders {
        let color = border_color(line.owner).mix(&Color::WHITE, 0.3);
        let dashes = dashes(line.from, line.to);
        if !dashes.is_empty() {
            commands.spawn((
                RallyMarker,
                Mesh2d(meshes.add(ribbon(&dashes, 2.5, color.with_alpha(0.85)))),
                MeshMaterial2d(stroke.clone()),
                Transform::from_xyz(0.0, 0.0, layers::GROUND_DECAL + 0.05),
            ));
        }
        let base = grid_to_screen(line.to.x, line.to.y);
        commands.spawn((
            RallyMarker,
            Mesh2d(meshes.add(flag(base, border_color(line.owner)))),
            MeshMaterial2d(material.clone()),
            Transform::from_xyz(0.0, 0.0, layers::OVERLAY - 0.1),
        ));
    }
}

/// Remove rally markers when a match ends.
pub fn teardown_rally_markers(
    mut commands: Commands,
    mut drawn: ResMut<DrawnRally>,
    markers: Query<Entity, With<RallyMarker>>,
) {
    for marker in &markers {
        commands.entity(marker).despawn();
    }
    *drawn = DrawnRally::default();
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{EntityId, EntitySnapshot, EntityType, ProductionQueueState};

    fn building(id: u64, x: f32, rally: Option<RallyPoint>) -> EntitySnapshot {
        EntitySnapshot {
            id: EntityId::new(id),
            entity_type: EntityType::Building(shared::BuildingType::TownCenter),
            position: [x, 0.0, 0.0],
            owner: Some(shared::PlayerId::PLAYER_1),
            health: None,
            selected_by: Vec::new(),
            citizen: None,
            production_queue: Some(ProductionQueueState {
                items: Vec::new(),
                rally,
            }),
            construction: None,
            workplace: None,
            fishing: None,
            inside: None,
            exploring: false,
            combat: None,
            assimilating: None,
            trade: None,
            facing: None,
            vocation: None,
            standing: None,
            merchant: None,
            gate_upgrades: Vec::new(),
            air: None,
            air_base: None,
        }
    }

    #[test]
    fn selecting_a_caravan_highlights_its_route_and_shows_other_active_links_once() {
        use shared::{Claim, TradeState};
        let me = PlayerId::PLAYER_1;
        let territory = Territory::compute(
            48,
            &[
                Claim::new(1, me, -30., 0.),
                Claim::new(2, me, 0., 0.),
                Claim::new(3, me, 30., 0.),
            ],
        );
        let trader = |id, a, b| EntitySnapshot {
            trade: Some(TradeState {
                home: EntityId(a),
                away: EntityId(b),
                heading_away: true,
            }),
            production_queue: None,
            entity_type: EntityType::Unit(UnitType::Caravan),
            ..building(id, 0., None)
        };
        let mut snapshot = WorldSnapshot::new(1);
        snapshot.entities = vec![
            building(1, -30., None),
            building(2, 0., None),
            building(3, 30., None),
            EntitySnapshot {
                entity_type: EntityType::Building(BuildingType::Market),
                ..building(4, -25., None)
            },
            trader(5, 4, 2),
            trader(6, 2, 4),
            trader(7, 2, 3),
            EntitySnapshot {
                owner: Some(PlayerId::PLAYER_2),
                ..trader(8, 1, 3)
            },
            trader(9, 1, 99),
            EntitySnapshot {
                trade: None,
                ..trader(10, 1, 3)
            },
            EntitySnapshot {
                owner: Some(PlayerId::PLAYER_2),
                ..building(11, -12., None)
            },
            trader(12, 1, 11),
        ];
        let lines = |id| trade_lines(&snapshot, &territory, &[EntityId(id)], me);
        let first = [Vec2::ZERO, Vec2::new(-25., 0.)];
        let second = [Vec2::ZERO, Vec2::new(30., 0.)];
        assert_eq!(lines(5).selected, vec![first]);
        assert_eq!(lines(5).other, vec![second]);
        assert_eq!(lines(6), lines(5));
        assert_eq!(lines(10).other, vec![second, first]);
        assert_eq!(lines(1), lines(4)); // town includes its market
        assert_eq!(lines(1).selected, vec![first]);
        assert!(lines(1).other.is_empty());
        assert_eq!(lines(2).selected, vec![second, first]);
        assert_eq!(lines(8), TradeLines::default());
        assert_eq!(
            trade_lines(&snapshot, &territory, &[], me),
            TradeLines::default()
        );
    }

    #[test]
    fn lines_go_to_the_ground_or_the_rally_building() {
        let mut snapshot = WorldSnapshot::new(1);
        snapshot.entities = vec![
            building(1, 0.0, Some(RallyPoint::Ground { x: 3.0, z: 4.0 })),
            building(2, 10.0, Some(RallyPoint::Building(EntityId::new(3)))),
            building(3, 20.0, None),
        ];
        let ids = [1, 2, 3].map(EntityId::new);
        let lines = rally_lines(&snapshot, &ids);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].to, Vec2::new(3.0, 4.0));
        assert_eq!(
            (lines[1].from, lines[1].to),
            (Vec2::new(10.0, 0.0), Vec2::new(20.0, 0.0))
        );
        // Unselected buildings draw nothing.
        assert!(rally_lines(&snapshot, &ids[2..]).is_empty());
    }

    #[test]
    fn a_patrol_is_drawn_for_the_players_own_selected_soldiers() {
        let soldier = |id: u64, owner: PlayerId, patrol| EntitySnapshot {
            entity_type: EntityType::Unit(shared::UnitType::Infantry),
            owner: Some(owner),
            production_queue: None,
            standing: Some(shared::StandingOrders {
                stance: shared::Stance::Defensive,
                patrol,
            }),
            ..building(id, 0.0, None)
        };
        let route = Some([[1.0, 2.0], [7.0, 2.0]]);
        let mut snapshot = WorldSnapshot::new(1);
        snapshot.entities = vec![
            soldier(1, PlayerId::PLAYER_1, route),
            soldier(2, PlayerId::PLAYER_1, None),
            soldier(3, PlayerId::PLAYER_2, route),
        ];
        let ids = [1, 2, 3].map(EntityId::new);
        let lines = patrol_lines(&snapshot, &ids, PlayerId::PLAYER_1);
        assert_eq!(
            lines,
            vec![RallyLine {
                from: Vec2::new(1.0, 2.0),
                to: Vec2::new(7.0, 2.0),
                owner: PlayerId::PLAYER_1,
            }]
        );
        // Not unless it is selected.
        assert!(patrol_lines(&snapshot, &ids[1..], PlayerId::PLAYER_1).is_empty());
    }

    #[test]
    fn dashes_cover_half_the_line() {
        let segments = dashes(Vec2::ZERO, Vec2::new(4.5, 0.0));
        assert_eq!(segments.len(), 5);
        let drawn: f32 = segments.iter().map(|[a, b]| a.distance(*b)).sum();
        assert!((drawn - 2.25).abs() < 1e-4);
        assert!(dashes(Vec2::ONE, Vec2::ONE).is_empty());
    }
}
