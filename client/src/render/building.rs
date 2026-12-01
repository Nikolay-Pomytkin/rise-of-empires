//! Building placement ghost. It previews the sim's placement rules: green
//! where the building may go, red (with the reason in the HUD) where the sim
//! would refuse it.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use shared::{
    check_site, grid_position, nearest_grid_step, BuildingType, EntityType, Occupant, OccupantKind,
    PlayerId,
};

use super::{layers, team_index, ArtAssets};
use crate::input::{BuildingPlacementState, InputState, SelectionState};
use crate::iso::grid_to_screen;
use crate::session::SimSession;

const GHOST_OK: Color = Color::srgba(0.75, 1.0, 0.75, 0.6);
const GHOST_BLOCKED: Color = Color::srgba(1.0, 0.4, 0.35, 0.6);

/// Everything on the map a new building must keep clear of, or (forests,
/// deposits, mines) may need nearby, from the latest snapshot.
pub fn occupants(session: &SimSession) -> Vec<Occupant> {
    let (Some(runtime), Some(snapshot)) = (session.runtime.as_ref(), session.current.as_ref())
    else {
        return Vec::new();
    };
    snapshot
        .entities
        .iter()
        .filter_map(|entity| {
            let (size, kind) = match entity.entity_type {
                EntityType::Building(b) => (
                    runtime.building_def(b)?.footprint,
                    OccupantKind::Building(b),
                ),
                EntityType::ResourceNode(r) => (1, OccupantKind::Resource(r)),
                EntityType::Unit(_) => return None,
            };
            Some(Occupant {
                x: entity.position[0],
                z: entity.position[2],
                size,
                kind,
                owner: entity.owner,
            })
        })
        .collect()
}

/// The placement grid step (half tiles) nearest a point on the map.
pub fn placement_step(grid: Vec2) -> IVec2 {
    IVec2::new(nearest_grid_step(grid.x), nearest_grid_step(grid.y))
}

/// Why `building` can't go centred on grid step `step` (see
/// [`placement_step`]), judged with the same rules the sim applies to the
/// Build command. `None` means it can.
pub fn placement_problem(
    session: &SimSession,
    player: PlayerId,
    building: BuildingType,
    step: IVec2,
) -> Option<String> {
    let runtime = session.runtime.as_ref()?;
    let snapshot = session.current.as_ref()?;
    let def = runtime.building_def(building)?;
    if let Err(problem) = check_site(
        runtime.map(),
        runtime.territory(),
        player,
        def,
        step.x,
        step.y,
        &occupants(session),
    ) {
        return Some(problem.describe());
    }
    let affordable = snapshot
        .players
        .iter()
        .find(|p| p.id == player)
        .is_some_and(|p| p.resources.can_afford(&def.cost));
    (!affordable).then(|| "Not enough resources".to_owned())
}

/// Marker component for placement ghost.
#[derive(Component)]
pub struct PlacementGhost(pub shared::BuildingType);

/// Update placement ghost position and visibility.
pub fn update_placement_ghost(
    mut commands: Commands,
    mut placement: ResMut<BuildingPlacementState>,
    input_state: Res<InputState>,
    selection: Res<SelectionState>,
    session: NonSend<SimSession>,
    art: Option<Res<ArtAssets>>,
    cultures: Res<crate::game_state::PlayerCultures>,
    mut ghost: Query<(Entity, &PlacementGhost, &mut Transform, &mut Sprite)>,
) {
    let step = input_state.mouse_grid.map(placement_step);
    let snapped = step.map(|step| {
        let (x, z) = grid_position(step.x, step.y);
        let screen = grid_to_screen(x, z);
        Vec3::new(screen.x, screen.y, layers::PLACEMENT_GHOST)
    });
    placement.blocked = match (placement.placing, step) {
        (Some(building), Some(step)) => {
            placement_problem(&session, selection.active_player, building, step)
        }
        _ => None,
    };
    let tint = if placement.blocked.is_some() {
        GHOST_BLOCKED
    } else {
        GHOST_OK
    };

    // Rebuild the ghost when the chosen building changes.
    if let Ok((entity, current, ..)) = ghost.single() {
        if placement.placing != Some(current.0) {
            commands.entity(entity).despawn();
        }
    }

    match (placement.placing, ghost.single_mut()) {
        (Some(building), Ok((_, current, mut transform, mut sprite))) if current.0 == building => {
            if let Some(position) = snapped {
                transform.translation = position;
            }
            sprite.color = tint;
        }
        (Some(building), _) => {
            let position = snapped.unwrap_or(Vec3::new(0.0, 0.0, layers::PLACEMENT_GHOST));
            let kind = shared::EntityType::Building(building);
            // A translucent copy of the real building, or a block if art is missing.
            let (sprite, anchor) = match art.as_deref().and_then(|art| {
                art.for_entity(
                    kind,
                    shared::EntityId(0),
                    cultures.of(Some(selection.active_player)),
                )
            }) {
                Some(art_sprite) => (
                    Sprite {
                        image: art_sprite.image(team_index(Some(selection.active_player))),
                        color: tint,
                        custom_size: Some(art_sprite.size),
                        ..default()
                    },
                    art_sprite.anchor,
                ),
                None => (
                    Sprite {
                        color: tint,
                        custom_size: Some(Vec2::new(120.0, 96.0)),
                        ..default()
                    },
                    bevy::sprite::Anchor::BOTTOM_CENTER,
                ),
            };
            commands.spawn((
                sprite,
                anchor,
                Transform::from_translation(position),
                PlacementGhost(building),
            ));
        }
        (None, _) => {}
    }
}
