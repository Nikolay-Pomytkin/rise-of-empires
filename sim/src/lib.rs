//! Deterministic simulation core for Rise RTS
//!
//! This crate contains all authoritative game logic that runs on fixed ticks.
//! It is designed to be deterministic for replay and lockstep networking.
//!
//! # Architecture
//!
//! - Fixed tick rate (configurable, default 20 Hz)
//! - Commands are processed in deterministic order (tick -> player_id -> sequence)
//! - All random operations use a seeded deterministic RNG
//! - Computer opponents (`systems::ai`) play through the same stamped commands
//! - No I/O or windowing - pure simulation
//!
//! # Usage
//!
//! ```ignore
//! use sim::SimPlugin;
//! use bevy_app::prelude::*;
//!
//! App::new()
//!     .add_plugins(SimPlugin::default())
//!     .run();
//! ```

pub mod components;
pub mod data;
pub mod rng;
pub mod runtime;
pub mod scenario;
pub mod systems;
pub mod tick;
#[cfg(feature = "wasm_api")]
pub mod wasm_api;
pub mod world;

#[cfg(test)]
mod tests;

// Re-export bevy_ecs types for client convenience
pub use bevy_app::prelude::*;
pub use bevy_ecs::prelude::*;

pub use components::*;
pub use data::*;
pub use rng::*;
pub use runtime::*;
pub use scenario::SkirmishLayout;
pub use tick::*;
pub use world::*;

/// Main simulation plugin
///
/// Configurable tick rate and RNG seed.
#[derive(Clone)]
pub struct SimPlugin {
    /// Ticks per second (default: 20)
    pub tick_rate: u32,
    /// RNG seed for determinism (default: 12345). Also seeds the map.
    pub rng_seed: u64,
    /// Map layout to generate.
    pub map: shared::MapKind,
    /// Start positions the map is generated with (at least two).
    pub players: u8,
}

impl Default for SimPlugin {
    fn default() -> Self {
        Self {
            tick_rate: 20,
            rng_seed: 12345,
            map: shared::MapKind::default(),
            players: 2,
        }
    }
}

impl bevy_app::Plugin for SimPlugin {
    fn build(&self, app: &mut bevy_app::App) {
        use bevy_app::FixedUpdate;

        // Initialize tick scheduler
        let tick_config = TickConfig {
            tick_rate: self.tick_rate,
        };

        app.insert_resource(tick_config)
            .insert_resource(TickScheduler::new(self.tick_rate))
            .insert_resource(SimRng::new(self.rng_seed))
            .insert_resource(CommandBuffer::default())
            .insert_resource(SimWorld::default())
            .insert_resource(WorldMap(shared::GameMap::generate_for_players(
                self.map,
                self.rng_seed,
                WORLD_HALF_EXTENT as i32,
                usize::from(self.players),
            )))
            .insert_resource(EntityIdGenerator::default())
            .insert_resource(GameData::default())
            .insert_resource(PlayerModifiers::default())
            .insert_resource(systems::AiPlayers::default())
            .add_message::<SnapshotEvent>()
            .add_systems(FixedUpdate, systems::process_commands)
            .add_systems(
                FixedUpdate,
                systems::movement_system.after(systems::process_commands),
            )
            .add_systems(
                FixedUpdate,
                systems::gather_system.after(systems::movement_system),
            )
            .add_systems(
                FixedUpdate,
                systems::production_system.after(systems::gather_system),
            )
            .add_systems(
                FixedUpdate,
                systems::combat_system.after(systems::production_system),
            )
            // Computer players decide on the settled world and queue their
            // commands for the next tick.
            .add_systems(
                FixedUpdate,
                systems::ai_system.after(systems::combat_system),
            )
            .add_systems(
                FixedUpdate,
                systems::generate_snapshot.after(systems::ai_system),
            );
    }
}

/// Event emitted when a new snapshot is generated
#[derive(bevy_ecs::message::Message, Clone)]
pub struct SnapshotEvent {
    pub snapshot: shared::WorldSnapshot,
}
