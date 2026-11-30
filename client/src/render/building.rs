//! Building placement ghost. The ghost is visual only; the sim ignores Build today.

use bevy::prelude::*;

use super::layers;
use crate::input::{BuildingPlacementState, InputState};
use crate::iso::grid_to_screen;

/// Marker component for placement ghost.
#[derive(Component)]
pub struct PlacementGhost;

/// Update placement ghost position and visibility.
pub fn update_placement_ghost(
    mut commands: Commands,
    placement: Res<BuildingPlacementState>,
    input_state: Res<InputState>,
    mut ghost: Query<(Entity, &mut Transform, &mut Sprite), With<PlacementGhost>>,
) {
    let snapped = input_state.mouse_grid.map(|grid| {
        let screen = grid_to_screen(grid.x.round(), grid.y.round());
        Vec3::new(screen.x, screen.y, layers::PLACEMENT_GHOST)
    });

    match (placement.placing, ghost.single_mut()) {
        (Some(_), Ok((_, mut transform, _))) => {
            if let Some(position) = snapped {
                transform.translation = position;
            }
        }
        (Some(building_type), Err(_)) => {
            let size = match building_type {
                shared::BuildingType::TownCenter => Vec2::new(120.0, 96.0),
                shared::BuildingType::Barracks => Vec2::new(90.0, 72.0),
            };
            let position = snapped.unwrap_or(Vec3::new(0.0, 0.0, layers::PLACEMENT_GHOST));
            commands.spawn((
                Sprite {
                    color: Color::srgba(0.2, 0.85, 0.25, 0.45),
                    custom_size: Some(size),
                    ..default()
                },
                Transform::from_translation(position),
                PlacementGhost,
            ));
        }
        (None, Ok((entity, _, _))) => {
            commands.entity(entity).despawn();
        }
        (None, Err(_)) => {}
    }
}
