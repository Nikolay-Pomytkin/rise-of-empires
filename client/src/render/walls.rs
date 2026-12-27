//! Wall placement preview (curved ribbon ghost while dragging along a border)
//! and shared tile helpers used by [`super::curved_walls`].

use std::collections::HashMap;

use bevy::prelude::*;
use shared::walls::{snap_to_border, wall_plan, TileGround, WallPiece};
use shared::{BuildingType, EntitySnapshot, PlayerId};

use super::curved_walls::{
    assign_arc_lengths, build_ghost_piece_meshes, build_wall_curves, curved_gate_tower_kind,
    CurvedWallArt, GateTowerKind, PieceInput,
};
use super::{gate_tower_art, layers, ArtAssets};
use crate::game_state::PlayerCultures;
use crate::input::{BuildingPlacementState, InputState, SelectionState};
use crate::iso::grid_to_screen;
use crate::session::SimSession;

/// A wall piece's tile in the grid.
pub fn tile_of(entity: &EntitySnapshot) -> (i32, i32) {
    (
        entity.position[0].round() as i32,
        entity.position[2].round() as i32,
    )
}

/// True when `a` and `b` touch only at a corner (`|dx| == 1 && |dz| == 1`)
/// and neither orthogonal bridge tile `(b.0, a.1)` nor `(a.0, b.1)` has a
/// wall/gate piece of the same owner.
pub fn diagonal_step_unbridged(
    a: (i32, i32),
    b: (i32, i32),
    has_tile: impl Fn(i32, i32) -> bool,
) -> bool {
    (a.0 - b.0).abs() == 1 && (a.1 - b.1).abs() == 1 && !has_tile(b.0, a.1) && !has_tile(a.0, b.1)
}

/// Tint for pieces the player can pay for, and pieces past their stock.
const GHOST_OK: Color = Color::srgba(0.45, 1.0, 0.55, 0.62);
const GHOST_SHORT: Color = Color::srgba(1.0, 0.35, 0.35, 0.55);
const GHOST_MESH_OK: [f32; 4] = [0.55, 1.0, 0.62, 0.62];
const GHOST_MESH_SHORT: [f32; 4] = [1.0, 0.42, 0.42, 0.55];

/// What laying a wall from `from` to `pointer` would do right now: the
/// pieces it would lay, how many the player can pay for, and why it can't
/// be laid at all if it can't.
#[derive(Default, PartialEq, Eq)]
pub struct WallPreview {
    pub plan: Vec<WallPiece>,
    pub affordable: usize,
    pub problem: Option<String>,
}

/// Plan the wall from `from` (or from `pointer` itself, for a single piece
/// before the first click) to `pointer`, as the sim will lay it.
pub fn wall_preview(
    session: &SimSession,
    player: PlayerId,
    from: Option<(i32, i32)>,
    pointer: Vec2,
    fog: Option<&crate::fog::FogOfWar>,
) -> WallPreview {
    let (Some(info), Some(snapshot)) = (session.info.as_ref(), session.current.as_ref()) else {
        return WallPreview::default();
    };
    let problem = |text: &str| WallPreview {
        problem: Some(text.to_owned()),
        ..WallPreview::default()
    };
    let (Some(wall), Some(gate)) = (
        info.building_def(BuildingType::Wall),
        info.building_def(BuildingType::Gate),
    ) else {
        return WallPreview::default();
    };
    let Some(me) = snapshot.players.iter().find(|p| p.id == player) else {
        return WallPreview::default();
    };
    if let Some(reason) = info.locked_because(BuildingType::Wall, &me.researched_techs) {
        return problem(&reason);
    }
    if let Some(age) = &wall.required_age {
        let tree = info.tech_tree();
        if !tree.age_reached(&me.current_age.0, age) {
            let name = tree
                .get_age(age)
                .map_or(age.as_str(), |age| age.name.as_str());
            return problem(&format!("Needs the {name}"));
        }
    }
    let Some(to) = snap_to_border(info.map(), info.territory(), player, pointer.x, pointer.y)
    else {
        return problem("Walls follow your border or a beach in your territory");
    };
    let from = from.unwrap_or(to);
    let occupants = super::occupants(session, player, fog);
    let ground = TileGround::new(&occupants);
    let Some(plan) = wall_plan(
        info.map(),
        info.territory(),
        player,
        from,
        to,
        &ground,
        |x, z| info.roads().is_road(x, z),
    ) else {
        return problem("No route along your border or shore between these points");
    };
    // Paid for in order while the stock lasts.
    let mut left = me.resources;
    let affordable = plan
        .iter()
        .take_while(|piece| {
            let cost = if piece.gate { gate.cost } else { wall.cost };
            left.subtract(&cost)
        })
        .count();
    WallPreview {
        problem: (affordable == 0 && !plan.is_empty()).then(|| "Not enough resources".to_owned()),
        plan,
        affordable,
    }
}

/// A piece of the wall being placed.
#[derive(Component)]
pub struct WallGhost;

/// The wall being placed, as drawn.
#[derive(Resource, Default)]
pub struct WallGhosts {
    shown: WallPreview,
    entities: Vec<Entity>,
}

/// Draw the wall being placed in the curved style (smooth ribbon meshes plus
/// end posts and one-tile gate towers) and say what it is and why it can't be
/// laid (`BuildingPlacementState::blocked`, `wall_note`).
#[allow(clippy::too_many_arguments)]
pub fn update_wall_ghost(
    mut commands: Commands,
    mut placement: ResMut<BuildingPlacementState>,
    input: Res<InputState>,
    selection: Res<SelectionState>,
    session: NonSend<SimSession>,
    fog: Option<Res<crate::fog::FogOfWar>>,
    cultures: Res<PlayerCultures>,
    art: Option<Res<ArtAssets>>,
    curved_art: Option<Res<CurvedWallArt>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut ghosts: ResMut<WallGhosts>,
) {
    let placing = placement.placing == Some(BuildingType::Wall);
    if !placing {
        if placement.wall_from.is_some() {
            placement.wall_from = None;
        }
        if !ghosts.entities.is_empty() {
            for entity in ghosts.entities.drain(..) {
                commands.entity(entity).try_despawn();
            }
            ghosts.shown = WallPreview::default();
        }
        return;
    }
    let preview = input
        .mouse_grid
        .map_or_else(WallPreview::default, |pointer| {
            wall_preview(
                &session,
                selection.active_player,
                placement.wall_from,
                pointer,
                fog.as_deref(),
            )
        });
    placement.blocked = preview.problem.clone();
    let gates = preview.plan.iter().filter(|p| p.gate).count();
    let note = (!preview.plan.is_empty()).then(|| {
        let pieces = preview.plan.len();
        let short = pieces - preview.affordable;
        let mut note = match (pieces, gates) {
            (1, 0) => "A piece of wall".to_string(),
            (1, _) => "A gate".to_string(),
            (_, 0) => format!("{pieces} pieces of wall"),
            (_, 1) => format!("{pieces} pieces of wall, a gate among them"),
            _ => format!("{pieces} pieces of wall, {gates} gates among them"),
        };
        if short > 0 && preview.affordable > 0 {
            note.push_str(&format!(" · {short} more than you can pay for"));
        }
        note
    });
    if placement.wall_note != note {
        placement.wall_note = note;
    }
    if ghosts.shown == preview && !ghosts.entities.is_empty() {
        return;
    }
    for entity in ghosts.entities.drain(..) {
        commands.entity(entity).try_despawn();
    }

    let player = selection.active_player;
    let culture = cultures.of(Some(player));
    let era = session
        .info
        .as_ref()
        .map_or(1, |info| info.era_of(Some(player)));
    let territory = session.info.as_ref().map(|info| info.territory());

    let inputs: Vec<PieceInput> = preview
        .plan
        .iter()
        .map(|p| PieceInput {
            tile: p.tile,
            owner: player.0,
            is_gate: p.gate,
        })
        .collect();
    let geoms = build_wall_curves(&inputs);
    let arc_us = assign_arc_lengths(&geoms);
    let gate_kinds: HashMap<(i32, i32), GateTowerKind> = geoms
        .iter()
        .filter(|(_, g)| g.is_gate)
        .map(|(&tile, g)| {
            let kind = curved_gate_tower_kind(tile, g.tower_dir, |x, z| {
                territory.is_none_or(|t| t.owner(x, z) != Some(player))
            });
            (tile, kind)
        })
        .collect();

    for (index, piece) in preview.plan.iter().enumerate() {
        let tile = piece.tile;
        let Some(geom) = geoms.get(&tile) else {
            continue;
        };
        let ok = index < preview.affordable;
        let sprite_tint = if ok { GHOST_OK } else { GHOST_SHORT };
        let mesh_tint = if ok { GHOST_MESH_OK } else { GHOST_MESH_SHORT };
        let pos = geom.tower_pos;
        let base_z = layers::PLACEMENT_GHOST - (pos.x + pos.y) * layers::DEPTH_PER_TILE;
        let screen = grid_to_screen(pos.x, pos.y);

        // Curved ribbon mesh for every piece with links.
        if let Some(curved_art) = curved_art.as_deref() {
            let own_kind = gate_kinds.get(&tile).copied();
            let nb_gates: Vec<(Vec2, GateTowerKind)> = geom
                .links
                .iter()
                .filter_map(|nb| Some((geoms.get(nb)?.tower_pos, *gate_kinds.get(nb)?)))
                .collect();
            let (side, top) =
                build_ghost_piece_meshes(geom, &arc_us[&tile], own_kind, &nb_gates, mesh_tint);
            let era_key = art.as_deref().and_then(|a| a.era_key(era));
            let era_art = curved_art.for_era_key(era_key);
            if let Some(mesh) = side {
                ghosts.entities.push(
                    commands
                        .spawn((
                            WallGhost,
                            Mesh2d(meshes.add(mesh)),
                            MeshMaterial2d(era_art.side.clone()),
                            Transform::from_translation(
                                screen.extend(base_z - 0.12 * layers::DEPTH_PER_TILE),
                            ),
                        ))
                        .id(),
                );
            }
            if let Some(mesh) = top {
                ghosts.entities.push(
                    commands
                        .spawn((
                            WallGhost,
                            Mesh2d(meshes.add(mesh)),
                            MeshMaterial2d(era_art.top.clone()),
                            Transform::from_translation(
                                screen.extend(base_z - 0.115 * layers::DEPTH_PER_TILE),
                            ),
                        ))
                        .id(),
                );
            }
        }

        // Gate towers, free ends, junctions, and 2-tile-thick corners keep their sprite ghost.
        let show_sprite = piece.gate
            || !(geom.parts.len() == 1
                && matches!(
                    geom.parts[0],
                    super::curved_walls::CurvePart::Quadratic { .. }
                ));
        if !show_sprite {
            continue;
        }
        let name = if piece.gate {
            let kind = gate_kinds.get(&tile).copied().unwrap_or(GateTowerKind::X);
            gate_tower_art(kind, 1, false)
        } else {
            "wall_post"
        };
        let look = art
            .as_deref()
            .and_then(|art| art.cultured_sprite(name, culture, era));
        let (sprite, anchor) = match look {
            Some(look) => (
                Sprite {
                    image: look.layers.base.clone(),
                    color: sprite_tint,
                    custom_size: Some(look.size),
                    ..default()
                },
                look.anchor,
            ),
            None => (
                Sprite {
                    color: sprite_tint,
                    custom_size: Some(Vec2::new(20.0, 36.0)),
                    ..default()
                },
                bevy::sprite::Anchor::BOTTOM_CENTER,
            ),
        };
        ghosts.entities.push(
            commands
                .spawn((
                    WallGhost,
                    sprite,
                    anchor,
                    Transform::from_translation(screen.extend(base_z)),
                ))
                .id(),
        );
    }
    ghosts.shown = preview;
}

/// Forget the wall placement ghosts when a match ends.
pub fn teardown_walls(
    mut commands: Commands,
    mut ghosts: ResMut<WallGhosts>,
    sprites: Query<Entity, With<WallGhost>>,
) {
    for sprite in &sprites {
        commands.entity(sprite).try_despawn();
    }
    *ghosts = WallGhosts::default();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagonal_step_unbridged_detects_corner_only_steps() {
        let tiles = [(0, 0), (1, 1)];
        let has = |x, z| tiles.contains(&(x, z));
        assert!(diagonal_step_unbridged((0, 0), (1, 1), has));
        assert!(!diagonal_step_unbridged((0, 0), (1, 0), has));

        let bridged = [(0, 0), (1, 0), (1, 1)];
        assert!(!diagonal_step_unbridged((0, 0), (1, 1), |x, z| {
            bridged.contains(&(x, z))
        }));
    }
}
