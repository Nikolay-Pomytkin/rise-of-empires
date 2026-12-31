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
pub mod conquest;
pub mod data;
pub mod rng;
pub mod runtime;
pub mod save;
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
pub use save::{RestoreError, SavedEntity, SavedMatch};
pub use scenario::SkirmishLayout;
pub use tick::*;
pub use world::*;

/// Immutable for the match. Restored from the saved setup.
#[derive(Resource, Default)]
pub struct CustomRules(pub shared::MatchRules);

fn fighting_allowed(tick: Res<TickScheduler>, rules: Res<CustomRules>) -> bool {
    tick.tick() > rules.0.peace.ticks(tick.tick_rate)
}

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
    pub opening: shared::Opening,
    /// Start positions the map is generated with (at least two).
    pub players: u8,
    /// See [`shared::SkirmishSetup::fair_starts`].
    pub fair_starts: bool,
    pub geography: shared::Geography,
}

impl Default for SimPlugin {
    fn default() -> Self {
        Self {
            tick_rate: 20,
            rng_seed: 12345,
            map: shared::MapKind::default(),
            opening: shared::Opening::default(),
            players: 2,
            fair_starts: false,
            geography: shared::Geography::CURRENT,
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
            .insert_resource(Cheats::default())
            .init_resource::<CustomRules>()
            .insert_resource(Victory::default())
            .insert_resource(Requirements::default())
            .insert_resource(WorldMap(shared::GameMap::with_geography(
                self.map,
                self.rng_seed,
                WORLD_HALF_EXTENT as i32,
                usize::from(self.players),
                self.opening,
                self.fair_starts,
                self.geography,
            )))
            .insert_resource(EntityIdGenerator::default())
            .insert_resource(world::MapNodes::default())
            .insert_resource(world::MapRares::default())
            .insert_resource(Ruins::default())
            .insert_resource(GameData::default())
            .insert_resource(world::Goals::default())
            .insert_resource(PlayerModifiers::default())
            .insert_resource(systems::AiPlayers::default())
            .insert_resource(systems::TerritoryMap::default())
            .insert_resource(systems::Roads::default())
            .insert_resource(systems::Obstacles::default())
            .insert_resource(systems::PathWork::default())
            .insert_resource(systems::Exploration::default())
            .insert_resource(systems::DueOrders::default())
            .insert_resource(save::Noticed::default())
            .add_message::<SnapshotEvent>()
            // One fixed order per tick. Deferred commands apply between
            // steps, so each system sees what the previous one spawned.
            .add_systems(
                FixedUpdate,
                (
                    // Modifiers first: borders reach as far as they say.
                    (systems::modifiers_system, systems::territory_system).chain(),
                    systems::road_system,
                    // Units that are done get their next order, and then
                    // the players' new orders are carried out.
                    (systems::next_orders_system, systems::process_commands).chain(),
                    systems::claim_nodes_system,
                    systems::dispatch_citizens,
                    (systems::sailing_system, systems::obstacle_system),
                    systems::pathfinding_system,
                    systems::movement_system,
                    // Then the air, where nobody is in anyone's way.
                    (systems::separation_system, systems::flight_system).chain(),
                    // Citizens, boats and soldiers that got where they
                    // were going start work, cast their nets or garrison.
                    (
                        systems::citizen_system,
                        systems::fishing_system,
                        systems::merchant_system,
                        systems::garrison_system,
                    )
                        .chain(),
                    systems::construction_system,
                    // What workers bring in, then caravans paid on arrival
                    // (trade adds to the income work just counted), and the
                    // market's prices settle back a little.
                    (
                        systems::work_system,
                        systems::trade_system,
                        systems::market_system,
                    )
                        .chain(),
                    // Research waiting in one building goes to an idle
                    // one of its kind; then training and research, then
                    // every unit at its owner's tier and every town center
                    // at its owner's religion.
                    (
                        systems::research_sharing_system,
                        systems::production_system,
                        systems::promotion_system,
                        systems::town_hit_points_system,
                    )
                        .chain(),
                    systems::rally_system,
                    systems::find_work_system,
                    // What everyone sees from where they now stand, then
                    // where the exploring scouts go next.
                    (
                        systems::visit_ruins,
                        systems::exploration_system,
                        systems::explore_system,
                    )
                        .chain(),
                    // Blows land, a fallen city changes hands, foundations of
                    // wonders finished elsewhere fall, the dead are removed,
                    // and then who is out of the match is settled.
                    // (Grouped only because a list holds twenty at most.)
                    (
                        // All damage (including missiles, towers and raids) and
                        // captures wait. Resignation and victory still run.
                        (
                            systems::attrition_system,
                            systems::combat_system,
                            systems::air_combat_system,
                            systems::missile_system,
                            systems::capture_system,
                        )
                            .chain()
                            .run_if(fighting_allowed),
                        systems::wonder_system,
                        systems::death_system,
                        systems::town_bell_system,
                        systems::victory_system,
                        systems::silo_system,
                        // Then goals reached by those still playing pay.
                        systems::goals_system,
                    )
                        .chain(),
                    // Computer players decide on the settled world and queue
                    // their commands for the next tick.
                    systems::ai_system,
                    systems::generate_snapshot,
                )
                    .chain(),
            );
    }
}

/// Event emitted when a new snapshot is generated
#[derive(bevy_ecs::message::Message, Clone)]
pub struct SnapshotEvent {
    pub snapshot: shared::WorldSnapshot,
}
