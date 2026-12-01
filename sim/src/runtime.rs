use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use shared::{GameCommand, PlayerId, StampedCommand, WorldSnapshot};

use crate::scenario::SkirmishLayout;
use crate::{
    CommandBuffer, SimPlugin, SimWorld, SnapshotEvent, TickConfig, TickScheduler, WorldMap,
};
use shared::{GameMap, MapKind, UnitType};

use crate::data::{GameData, UnitDef};

/// Thin runtime wrapper intended for web clients.
///
/// API surface maps to the proposed WASM bridge:
/// - `init`
/// - `enqueue_commands`
/// - `step`
/// - `get_snapshot`
pub struct SimRuntime {
    app: App,
    latest_snapshot: Option<WorldSnapshot>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{GameCommand, PlayerId, StampedCommand};

    #[test]
    fn step_emits_snapshot() {
        let mut runtime = SimRuntime::init(20, 12345);
        runtime.add_player(PlayerId::PLAYER_1);

        runtime.step();

        let snapshot = runtime
            .get_snapshot()
            .expect("a snapshot should be emitted every step");
        assert_eq!(snapshot.tick, 1);
    }

    #[test]
    fn queued_commands_are_accepted_and_step_advances() {
        let mut runtime = SimRuntime::init(20, 12345);
        runtime.add_player(PlayerId::PLAYER_1);

        runtime.enqueue_commands(vec![StampedCommand::new(
            1,
            PlayerId::PLAYER_1,
            0,
            GameCommand::Stop {
                entities: Vec::new(),
            },
        )]);

        runtime.step();

        let snapshot = runtime
            .get_snapshot()
            .expect("a snapshot should still be emitted after processing commands");
        assert_eq!(snapshot.tick, 1);
    }
}

impl SimRuntime {
    /// Initialize the deterministic sim runtime on the default map
    /// ([`MapKind::Continents`]), generated from `rng_seed`.
    pub fn init(tick_rate: u32, rng_seed: u64) -> Self {
        Self::init_with_map(tick_rate, rng_seed, MapKind::default())
    }

    /// Initialize the runtime on a specific kind of map.
    pub fn init_with_map(tick_rate: u32, rng_seed: u64, map: MapKind) -> Self {
        let mut app = App::new();
        app.add_plugins(SimPlugin {
            tick_rate,
            rng_seed,
            map,
        });

        Self {
            app,
            latest_snapshot: None,
        }
    }

    /// Mutable access to sim world state, for test setup only.
    #[cfg(test)]
    pub(crate) fn sim_world_mut(&mut self) -> Mut<'_, SimWorld> {
        self.app.world_mut().resource_mut::<SimWorld>()
    }

    /// The ECS world, for test setup and inspection only.
    #[cfg(test)]
    pub(crate) fn world_mut(&mut self) -> &mut World {
        self.app.world_mut()
    }

    /// Add a player to sim world state.
    pub fn add_player(&mut self, player_id: PlayerId) {
        self.app
            .world_mut()
            .resource_mut::<SimWorld>()
            .add_player(player_id);
    }

    /// Queue commands for future execution.
    pub fn enqueue_commands(&mut self, commands: Vec<StampedCommand>) {
        let mut buffer = self.app.world_mut().resource_mut::<CommandBuffer>();
        for command in commands {
            buffer.push(command);
        }
    }

    /// Spawn the standard skirmish inside this runtime.
    ///
    /// Adds both players, then the town center, citizens, and resource nodes.
    pub fn bootstrap_skirmish(&mut self) -> SkirmishLayout {
        self.add_player(PlayerId::PLAYER_1);
        self.add_player(PlayerId::PLAYER_2);
        let layout = crate::scenario::spawn_skirmish(self.app.world_mut());
        // Borders exist from the start, before the first tick.
        if let Err(err) = self
            .app
            .world_mut()
            .run_system_cached(crate::systems::territory_system)
        {
            bevy_log::error!("could not compute starting borders: {err}");
        }
        layout
    }

    /// The match's terrain. It is fixed for the whole match, so renderers
    /// read it once instead of receiving it in every snapshot.
    pub fn map(&self) -> &GameMap {
        &self.app.world().resource::<WorldMap>().0
    }

    /// The loaded definition for a building type (from `buildings.roe`).
    pub fn building_def(
        &self,
        building_type: shared::BuildingType,
    ) -> Option<&shared::BuildingDef> {
        self.app
            .world()
            .resource::<GameData>()
            .building_defs
            .for_type(building_type)
    }

    /// Ages and technologies (from `techs.roe`).
    pub fn tech_tree(&self) -> &crate::data::TechTree {
        &self.app.world().resource::<GameData>().tech_tree
    }

    /// Every player's borders, as of the last tick.
    pub fn territory(&self) -> &shared::Territory {
        &self
            .app
            .world()
            .resource::<crate::systems::TerritoryMap>()
            .0
    }

    /// The loaded definition for a unit type (stats from `units.roe`).
    pub fn unit_def(&self, unit_type: UnitType) -> Option<&UnitDef> {
        self.app
            .world()
            .resource::<GameData>()
            .unit_defs
            .for_type(unit_type)
    }

    /// Current simulation tick (0 before the first [`Self::step`]).
    pub fn current_tick(&self) -> u64 {
        self.app.world().resource::<TickScheduler>().tick()
    }

    /// Configured ticks per second.
    pub fn tick_rate(&self) -> u32 {
        self.app.world().resource::<TickConfig>().tick_rate
    }

    /// Seconds represented by one call to [`Self::step`].
    pub fn tick_duration(&self) -> f32 {
        self.app.world().resource::<TickScheduler>().tick_duration
    }

    /// Publish a snapshot of the current world without advancing the tick.
    pub fn capture_snapshot(&mut self) {
        use bevy_ecs::system::RunSystemOnce;
        if let Err(err) = self
            .app
            .world_mut()
            .run_system_once(crate::systems::generate_snapshot)
        {
            bevy_log::warn!("capture_snapshot failed: {err}");
        }
        self.collect_latest_snapshot();
    }

    /// Advance the simulation by one fixed tick.
    pub fn step(&mut self) {
        self.app.world_mut().run_schedule(FixedUpdate);
        self.collect_latest_snapshot();
    }

    fn collect_latest_snapshot(&mut self) {
        let mut events = self
            .app
            .world_mut()
            .resource_mut::<Messages<SnapshotEvent>>();

        for event in events.drain() {
            self.latest_snapshot = Some(event.snapshot.clone());
        }
    }

    /// Read the latest generated snapshot.
    pub fn get_snapshot(&self) -> Option<&WorldSnapshot> {
        self.latest_snapshot.as_ref()
    }

    /// Convenience helper to queue commands for current tick + input delay.
    pub fn enqueue_for_next_tick(
        &mut self,
        player_id: PlayerId,
        input_delay_ticks: u64,
        commands: Vec<GameCommand>,
    ) {
        let current_tick = self.app.world().resource::<TickScheduler>().tick();
        let target_tick = current_tick + input_delay_ticks + 1;

        let stamped: Vec<StampedCommand> = commands
            .into_iter()
            .enumerate()
            .map(|(idx, command)| StampedCommand::new(target_tick, player_id, idx as u64, command))
            .collect();

        self.enqueue_commands(stamped);
    }
}
