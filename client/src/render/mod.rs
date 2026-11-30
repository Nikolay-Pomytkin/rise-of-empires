//! Rendering helpers that do not own simulation state.
//!
//! Snapshot sprites live in `presentation`. This module loads textures,
//! draws the placement ghost, and keeps animation types available.

mod animation;
mod building;
mod grid;
mod sprites;

pub use animation::*;
pub use building::*;
pub use grid::*;
pub use sprites::*;

use bevy::prelude::*;

use crate::game_state::GameState;

pub struct RenderPlugin;

impl Plugin for RenderPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AnimationData>()
            .add_systems(Startup, (load_sprite_assets, setup_animation_data))
            .add_systems(
                Update,
                (animate_sprites, update_placement_ghost).run_if(in_state(GameState::InGame)),
            );
    }
}

/// Advance texture-atlas frames on entities that opted into animation.
fn animate_sprites(
    time: Res<Time>,
    mut query: Query<(
        &AnimationConfig,
        &AnimationState,
        &FacingDirection,
        &mut AnimationTimer,
        &mut AnimationFrame,
        &mut Sprite,
    )>,
) {
    for (config, state, direction, mut timer, mut frame, mut sprite) in query.iter_mut() {
        timer.timer.tick(time.delta());

        if timer.timer.just_finished() {
            if config.looping {
                frame.current = (frame.current + 1) % config.frames_per_animation;
            } else if frame.current + 1 < config.frames_per_animation {
                frame.current += 1;
            }

            if let Some(atlas) = sprite.texture_atlas.as_mut() {
                atlas.index = config.get_atlas_index(state, direction, frame.current);
            }
        }
    }
}
