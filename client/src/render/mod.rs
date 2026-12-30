//! Rendering helpers that do not own simulation state.
//!
//! Snapshot sprites live in `presentation`. This module loads the generated
//! art (see `tools/art/`), builds the terrain and road meshes, and draws the
//! placement ghost.

pub(crate) mod activity;
mod air_range;
mod art;
mod auto_scale;
mod batches;
mod bindings;
mod borders;
mod building;
pub mod curved_walls;
pub(crate) mod decoding;
mod doodads;
mod formation;
mod gate_range;
mod grid;
pub(crate) mod harvest;
mod health_bar;
mod lines;
mod move_marker;
mod passes;
pub(crate) mod pictures;
mod rally;
#[cfg(target_arch = "wasm32")]
mod repeats;
mod resolution;
mod roads;
mod scenery;
mod sheets;
pub mod sunlight;
mod terrain;
pub mod walls;
mod water;
mod wind;

pub use art::*;
pub use auto_scale::*;
pub use borders::*;
pub use building::*;
pub use doodads::*;
pub use formation::*;
pub use grid::*;
pub use health_bar::*;
pub use lines::*;
pub use move_marker::*;
pub use rally::*;
#[cfg(target_arch = "wasm32")]
pub use repeats::*;
pub use resolution::*;
pub use roads::*;
pub use scenery::*;
pub use terrain::*;
pub use water::*;

use bevy::prelude::*;

use crate::game_state::GameState;

pub struct RenderPlugin;

impl Plugin for RenderPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((SceneryPlugin, sunlight::SunlightPlugin, wind::WindPlugin));
        app.add_plugins(SpriteMaterialPlugin::<harvest::Harvest>::default());
        app.add_plugins(pictures::PicturePlugin);
        #[cfg(target_arch = "wasm32")]
        app.add_systems(Update, art::retire_match_art);
        app.add_plugins((decoding::DecodingPlugin, sheets::SheetPlugin));
        app.add_plugins((
            batches::BatchesPlugin,
            bindings::BindingsPlugin,
            passes::PassesPlugin,
            WaterPlugin,
            RoadMaterialPlugin,
            LineMaterialPlugin,
            curved_walls::CurvedWallMaterialPlugin,
            HealthBarPlugin,
        ))
        .init_resource::<DrawnBorders>()
        .init_resource::<gate_range::DrawnGateRange>()
        .init_resource::<MoveMarkerArt>()
        .init_resource::<MoveMarkerQueue>()
        .init_resource::<DrawnCities>()
        .init_resource::<DrawnRally>()
        .init_resource::<DrawnFormation>()
        .init_resource::<DrawnRoads>()
        .init_resource::<MatchArtLoading>()
        .init_resource::<curved_walls::CurvedWallNetwork>()
        .init_resource::<curved_walls::DrawnCurvedWalls>()
        .init_resource::<walls::WallGhosts>()
        .add_systems(Update, art::prepare_portrait_masks)
        .add_systems(
            PostUpdate,
            activity::animate
                .before(bevy::transform::TransformSystems::Propagate)
                .run_if(in_state(GameState::InGame).or_else(in_state(GameState::Paused))),
        )
        // Out of a match, nothing is waited for. Keep the city's art
        // for a quick rematch, then let it go in the browser.
        .add_systems(OnEnter(GameState::MainMenu), reset_art_loading)
        .add_systems(OnEnter(GameState::Multiplayer), reset_art_loading)
        .add_systems(OnEnter(GameState::GameSetup), reset_art_loading)
        .add_systems(
            Startup,
            (
                load_art_assets,
                setup_road_art,
                curved_walls::setup_curved_wall_art,
            ),
        )
        // Before the sim steps (it waits for the art) and before the
        // first sprites of a culture spawn.
        .add_systems(
            Update,
            load_match_cultures
                .after(crate::game_state::update_cultures)
                .before(crate::session::drive_sim)
                .run_if(in_state(GameState::InGame).or_else(in_state(GameState::Paused))),
        )
        // After the sim steps and before sprites spawn (a unit's sheets
        // must exist as it appears) and before the placement ghost.
        .add_systems(
            Update,
            curved_walls::sync_curved_wall_network
                .after(crate::session::drive_sim)
                .before(crate::presentation::sync_presentation)
                .run_if(in_state(GameState::InGame).or_else(in_state(GameState::Paused))),
        )
        .add_systems(
            Update,
            load_needed_art
                .after(crate::session::drive_sim)
                .after(crate::game_state::update_cultures)
                .before(crate::presentation::sync_presentation)
                .before(update_placement_ghost)
                .run_if(in_state(GameState::InGame).or_else(in_state(GameState::Paused))),
        )
        .add_systems(
            Update,
            (
                update_placement_ghost
                    .after(crate::input::handle_pointer)
                    .before(crate::presentation::sync_nodes),
                update_plan_marks.after(update_placement_ghost),
                walls::update_wall_ghost,
            )
                .run_if(in_state(GameState::InGame)),
        )
        // Once the pieces are drawn.
        .add_systems(
            Update,
            curved_walls::sync_curved_walls
                .after(crate::presentation::sync_presentation)
                .run_if(in_state(GameState::InGame).or_else(in_state(GameState::Paused))),
        )
        .add_systems(
            Update,
            (
                update_borders.after(crate::session::drive_sim),
                update_city_borders,
                update_roads,
                update_rally_markers,
                update_move_markers,
                update_formation_preview,
            )
                .run_if(in_state(GameState::InGame).or_else(in_state(GameState::Paused))),
        )
        .add_systems(
            Update,
            gate_range::update_gate_range
                .after(curved_walls::sync_curved_wall_network)
                .run_if(in_state(GameState::InGame).or_else(in_state(GameState::Paused))),
        )
        .add_systems(
            Update,
            air_range::update_air_rings
                .after(crate::input::handle_pointer)
                .run_if(in_state(GameState::InGame).or_else(in_state(GameState::Paused))),
        )
        .add_systems(
            OnEnter(GameState::MainMenu),
            (
                teardown_borders,
                gate_range::teardown_gate_range,
                air_range::teardown_air_rings,
                teardown_roads,
                teardown_rally_markers,
                teardown_move_markers,
                teardown_formation_preview,
                walls::teardown_walls,
                curved_walls::teardown_curved_walls,
            ),
        )
        .add_systems(
            OnEnter(GameState::Multiplayer),
            (
                teardown_borders,
                gate_range::teardown_gate_range,
                air_range::teardown_air_rings,
                teardown_roads,
                teardown_rally_markers,
                teardown_move_markers,
                teardown_formation_preview,
                walls::teardown_walls,
                curved_walls::teardown_curved_walls,
            ),
        )
        .add_systems(
            OnEnter(GameState::GameSetup),
            (
                teardown_borders,
                gate_range::teardown_gate_range,
                air_range::teardown_air_rings,
                teardown_roads,
                teardown_rally_markers,
                teardown_move_markers,
                teardown_formation_preview,
                walls::teardown_walls,
                curved_walls::teardown_curved_walls,
            ),
        );
    }
}
