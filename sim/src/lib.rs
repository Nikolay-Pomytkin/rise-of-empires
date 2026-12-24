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

/// The lab's: whether PLANT names this mistake.
pub(crate) fn planted(name: &str) -> bool {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| std::env::var("PLANT").unwrap_or_default()) == name
}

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

#[cfg(test)]
mod planted_mistakes {
    use std::process::{Command, Stdio};

    /// The tests named `what` that fail with mistake `name` planted.
    fn failing(name: &str, what: &str) -> Vec<String> {
        let at = std::env::temp_dir().join(format!("planted-{name}-{}.txt", what.replace(':', "-")));
        let file = std::fs::File::create(&at).unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([what, "--test-threads=2"])
            .env("PLANT", name)
            .stdout(Stdio::from(file))
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let began = std::time::Instant::now();
        let ended = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break Some(status);
            }
            if began.elapsed().as_secs() > 240 {
                child.kill().unwrap();
                child.wait().unwrap();
                break None;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        let text = std::fs::read_to_string(&at).unwrap_or_default();
        let mut failed: Vec<String> = text
            .lines()
            .filter(|l| l.starts_with("test ") && l.ends_with("FAILED"))
            .map(|l| l.split(' ').nth(1).unwrap().rsplit("::").next().unwrap().to_owned())
            .collect();
        match ended {
            None => failed.push("(goes on for ever)".into()),
            Some(status) if !status.success() && failed.is_empty() => failed.push("(crashes)".into()),
            _ => {}
        }
        failed
    }

    #[test]
    fn which_are_caught() {
        if std::env::var("PLANT").is_ok() {
            return;
        }
        let names: Vec<&str> = "margin flak-on-the-way flak-over-it flak-fighters own-guns no-ships ships-in-sight-only ships-long-gone own-ships any-ship ships-reach-nothing ships-harmless too-far none-short free-oil tired one-raid same-reach two-in-one-city more-with-more-fields dry no-age squadrons-anyway second-soon second-before-the-army no-better better-first waits-for-room berths queued-ones on-the-seep crowded short-guns always-ready all-guns-at-once first-post-only never-tight better-with-soldiers grounded unguarded guns-first-of-all air-first no-scramble no-air-arm medium-more hard-fewer easy-flies medium-two-fields any-room worthless unexplored same-again told-from-afar told-on-the-way-home blind-squadrons rivals-eyes dim-eyes told-of-others never-told sees-into-hangars sees-everyone-fly told-from-where own-unknown knows-the-tier never-home home-at-once ready-in-the-air never-ready all-guns no-guns unhashed-base unsaved-squadrons foundations soldiers-too too-few flak-tired burns-oil-it-has-not own-bases unfinished-bases bases-of-the-first-tier only-found-bases guards-farms guns-anyway whatever-it-takes everywhere lone-guns far-spots hears-of-others squadrons-for-ever any-city worth-nothing-there counts-guns two-wells-will-do captured-city no-squeeze bombs-cities bombs-wonders nobody-inside guards-captured guns-by-castles no-foundations chases-planes".split(' ').collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let lines = std::sync::Mutex::new(Vec::new());
        // Whatever fails with nothing planted says nothing.
        let known: Vec<String> = ["systems::ai", "tests::ai_air"].iter().flat_map(|what| failing("nothing", what)).collect();
        println!("FAILS ANYWAY: {known:?}");
        let failing = |name: &str, what: &str| -> Vec<String> { failing(name, what).into_iter().filter(|t| !known.contains(t)).collect() };
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(name) = names.get(i) else { return };
                    let mut by = failing(name, "systems::ai::tests::air");
                    if by.is_empty() {
                        by = failing(name, "tests::ai_air");
                    }
                    if by.is_empty() {
                        by = failing(name, "systems::ai").into_iter().map(|t| format!("{t} (older)")).collect();
                    }
                    let said = if by.is_empty() { "NOT CAUGHT".into() } else { format!("caught by {}", by.join(", ")) };
                    lines.lock().unwrap().push((i, format!("PLANTED {name}: {said}")));
                });
            }
        });
        let mut lines = lines.into_inner().unwrap();
        lines.sort();
        for (_, line) in &lines {
            println!("{line}");
        }
        panic!("{} of {} caught", lines.iter().filter(|l| !l.1.ends_with("NOT CAUGHT")).count(), lines.len());
    }
}
