//! Rendering helpers that do not own simulation state.
//!
//! Snapshot sprites live in `presentation`. This module loads the generated
//! art (see `tools/art/`), builds the terrain meshes, and draws the
//! placement ghost.

mod art;
mod building;
mod grid;
mod terrain;

pub use art::*;
pub use building::*;
pub use grid::*;
pub use terrain::*;

use bevy::prelude::*;

use crate::game_state::GameState;

pub struct RenderPlugin;

impl Plugin for RenderPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load_art_assets).add_systems(
            Update,
            update_placement_ghost.run_if(in_state(GameState::InGame)),
        );
    }
}
