//! Building placement ghost. The ghost is visual only; the sim ignores Build today.

use bevy::prelude::*;

use super::{layers, team_index, ArtAssets};
use crate::input::{BuildingPlacementState, InputState, SelectionState};
use crate::iso::grid_to_screen;

/// Marker component for placement ghost.
#[derive(Component)]
pub struct PlacementGhost(pub shared::BuildingType);

/// Update placement ghost position and visibility.
pub fn update_placement_ghost(
    mut commands: Commands,
    placement: Res<BuildingPlacementState>,
    input_state: Res<InputState>,
    selection: Res<SelectionState>,
    art: Option<Res<ArtAssets>>,
    mut ghost: Query<(Entity, &PlacementGhost, &mut Transform)>,
) {
    let snapped = input_state.mouse_grid.map(|grid| {
        let screen = grid_to_screen(grid.x.round(), grid.y.round());
        Vec3::new(screen.x, screen.y, layers::PLACEMENT_GHOST)
    });

    // Rebuild the ghost when the chosen building changes.
    if let Ok((entity, current, _)) = ghost.single() {
        if placement.placing != Some(current.0) {
            commands.entity(entity).despawn();
        }
    }

    match (placement.placing, ghost.single_mut()) {
        (Some(building), Ok((_, current, mut transform))) if current.0 == building => {
            if let Some(position) = snapped {
                transform.translation = position;
            }
        }
        (Some(building), _) => {
            let position = snapped.unwrap_or(Vec3::new(0.0, 0.0, layers::PLACEMENT_GHOST));
            let kind = shared::EntityType::Building(building);
            // A translucent copy of the real building, or a block if art is missing.
            let (sprite, anchor) = match art
                .as_deref()
                .and_then(|art| art.for_entity(kind, shared::EntityId(0)))
            {
                Some(art_sprite) => (
                    Sprite {
                        image: art_sprite.image(team_index(Some(selection.active_player))),
                        color: Color::srgba(0.75, 1.0, 0.75, 0.6),
                        custom_size: Some(art_sprite.size),
                        ..default()
                    },
                    art_sprite.anchor,
                ),
                None => (
                    Sprite {
                        color: Color::srgba(0.2, 0.85, 0.25, 0.45),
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
