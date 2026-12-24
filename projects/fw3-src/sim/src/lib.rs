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
            .insert_resource(Victory::default())
            .insert_resource(Requirements::default())
            .insert_resource(WorldMap(shared::GameMap::lay_out(
                self.map,
                self.rng_seed,
                WORLD_HALF_EXTENT as i32,
                usize::from(self.players),
                self.opening,
                self.fair_starts,
            )))
            .insert_resource(EntityIdGenerator::default())
            .insert_resource(world::MapNodes::default())
            .insert_resource(world::MapRares::default())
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
                    (systems::exploration_system, systems::explore_system).chain(),
                    // Blows land, a fallen city changes hands, foundations of
                    // wonders finished elsewhere fall, the dead are removed,
                    // and then who is out of the match is settled.
                    // (Grouped only because a list holds twenty at most.)
                    (
                        systems::attrition_system,
                        systems::combat_system,
                        systems::air_combat_system,
                        systems::capture_system,
                        systems::wonder_system,
                        systems::death_system,
                        systems::victory_system,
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

/// For the lab: which parts are off, and for whom (0: everyone).
struct LabOff { parts: Vec<String>, who: Vec<u8> }
static LAB_OFF: std::sync::OnceLock<std::sync::RwLock<LabOff>> = std::sync::OnceLock::new();
static LAB_TURN: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
fn lab_parts() -> &'static std::sync::RwLock<LabOff> {
    LAB_OFF.get_or_init(|| {
        let parts = std::env::var("PARTS").unwrap_or_default(); let who = std::env::var("PARTS_OF").unwrap_or_default();
        std::sync::RwLock::new(LabOff { parts: parts.split('+').filter(|p| !p.is_empty()).map(str::to_owned).collect(), who: who.split(',').filter_map(|p| p.parse().ok()).collect() })
    })
}
/// For the lab: turn the parts named in `names` ("a+b", or "none") off for the players `who`, or for everyone if that is empty, and all others on.
pub fn lab_switch(names: &str, who: &[u8]) {
    *lab_parts().write().unwrap() = LabOff { parts: names.split('+').filter(|p| !p.is_empty() && *p != "none").map(str::to_owned).collect(), who: who.to_vec() };
}
/// For the lab: at every decision of an opponent whose army closes in on a city that its squadrons reach, who, which city and when.
static LAB_ASSAULTS: std::sync::Mutex<Vec<(u8, u64, u64)>> = std::sync::Mutex::new(Vec::new());
pub(crate) fn lab_assault(player: u8, city: u64, now: u64) { LAB_ASSAULTS.lock().unwrap().push((player, city, now)); }
/// Those since it was last asked.
pub fn lab_assaults() -> Vec<(u8, u64, u64)> { std::mem::take(&mut *LAB_ASSAULTS.lock().unwrap()) }
pub(crate) fn lab_turn_of(player: u8) { LAB_TURN.store(player, std::sync::atomic::Ordering::Relaxed); }
pub(crate) fn lab_off(name: &str) -> bool {
    let off = lab_parts().read().unwrap();
    !off.parts.is_empty() && off.parts.iter().any(|p| p == name) && (off.who.is_empty() || off.who.contains(&LAB_TURN.load(std::sync::atomic::Ordering::Relaxed)))
}
