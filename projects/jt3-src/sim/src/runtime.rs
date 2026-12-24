use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use shared::{AgeId, GameCommand, PlayerId, ResourceBundle, StampedCommand, WorldSnapshot};

use crate::scenario::SkirmishLayout;
use crate::{
    CommandBuffer, SimPlugin, SimWorld, SnapshotEvent, TickConfig, TickScheduler, WorldMap,
};
use shared::{AiDifficulty, GameMap, MapKind, SkirmishSetup, UnitType};

use crate::data::{GameData, UnitDef};
use crate::systems::AiPlayers;

/// Thin runtime wrapper intended for web clients.
///
/// API surface maps to the proposed WASM bridge:
/// - `init`
/// - `enqueue_commands`
/// - `step`
/// - `get_snapshot`
pub struct SimRuntime {
    pub(crate) app: App,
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
    /// ([`MapKind::Islands`]), generated from `rng_seed`.
    pub fn init(tick_rate: u32, rng_seed: u64) -> Self {
        Self::init_with_map(tick_rate, rng_seed, MapKind::default())
    }

    /// Initialize the runtime on a specific kind of map.
    pub fn init_with_map(tick_rate: u32, rng_seed: u64, map: MapKind) -> Self {
        let opening = shared::Opening::Waterside;
        Self::init_for_players(tick_rate, rng_seed, map, 2, opening, false)
    }

    /// Initialize the runtime on a map with a start position for each of
    /// `players` players.
    fn init_for_players(
        tick_rate: u32,
        rng_seed: u64,
        map: MapKind,
        players: u8,
        opening: shared::Opening,
        fair_starts: bool,
    ) -> Self {
        let mut app = App::new();
        app.add_plugins(SimPlugin {
            tick_rate,
            rng_seed,
            map,
            players,
            opening,
            fair_starts,
        });

        Self {
            app,
            latest_snapshot: None,
        }
    }

    /// Start playback and check the recorded opening state. Queue capacity
    /// contributes to the hash even when the starting cities are idle.
    /// Only replay an old match with five slots if its entire hash matches.
    pub fn start_replay(
        tick_rate: u32,
        seed: u64,
        setup: &SkirmishSetup,
        initial_hash: Option<u64>,
    ) -> (Self, bool) {
        use crate::components::ProductionQueue;

        let (mut runtime, _) = Self::start_match(tick_rate, seed, setup);
        runtime.capture_snapshot();
        let Some(expected) = initial_hash else {
            return (runtime, true);
        };
        let matches = |sim: &Self| {
            sim.get_snapshot()
                .is_some_and(|s| s.compute_hash() == expected)
        };
        if matches(&runtime) {
            return (runtime, true);
        }

        // The old rule applies both to starting cities and buildings placed
        // later. Keep it local to this replay, including after a rewind.
        const OLD_CAPACITY: usize = 5;
        let world = runtime.app.world_mut();
        for mut queue in world.query::<&mut ProductionQueue>().iter_mut(world) {
            queue.max_size = OLD_CAPACITY;
        }
        runtime.capture_snapshot();
        if !matches(&runtime) {
            return (runtime, false);
        }
        runtime.app.world_mut().add_observer(
            |added: On<Add<ProductionQueue>>, mut queues: Query<&mut ProductionQueue>| {
                if let Ok(mut queue) = queues.get_mut(added.entity) {
                    queue.max_size = OLD_CAPACITY;
                }
            },
        );
        (runtime, true)
    }

    /// Initialize the runtime and spawn a skirmish from `setup`: the human
    /// as player 1, then one computer opponent per extra player, each with a
    /// base at their own start position.
    ///
    /// Returns the runtime and player 1's base. With no computer opponents
    /// this is [`Self::init_with_map`] followed by
    /// [`Self::bootstrap_skirmish`]. See [`Self::start_match`] for every
    /// player's base.
    pub fn start_skirmish(
        tick_rate: u32,
        rng_seed: u64,
        setup: &SkirmishSetup,
    ) -> (Self, SkirmishLayout) {
        let (runtime, mut bases) = Self::start_match(tick_rate, rng_seed, setup);
        (runtime, bases.swap_remove(0))
    }

    /// Initialize the runtime and spawn a match from `setup`: the humans as
    /// players 1 and up, then the computer opponents, each with a base at
    /// their own start position.
    ///
    /// Returns the runtime and every player's base, in player order.
    pub fn start_match(
        tick_rate: u32,
        rng_seed: u64,
        setup: &SkirmishSetup,
    ) -> (Self, Vec<SkirmishLayout>) {
        Self::begin(tick_rate, rng_seed, setup, None)
    }

    /// [`Self::start_match`], with everyone leading who `led` says, in
    /// player order, if it is given: a saved match carried on begins with
    /// the rulers it was saved with, whoever they would be dealt today.
    pub(crate) fn begin(
        tick_rate: u32,
        rng_seed: u64,
        setup: &SkirmishSetup,
        led: Option<Vec<Option<shared::Ruler>>>,
    ) -> (Self, Vec<SkirmishLayout>) {
        let players = setup.player_count();
        let humans = usize::from(setup.human_count());
        let mut runtime = Self::init_for_players(
            tick_rate,
            rng_seed,
            setup.map,
            players,
            setup.opening,
            setup.fair_starts,
        );

        // A match always seats two players, even when the second has no
        // base, so commands stamped for player 2 have somewhere to land.
        let seats: Vec<PlayerId> = (1..=players.max(2)).map(PlayerId).collect();
        for seat in &seats {
            runtime.add_player(*seat);
        }
        runtime.seat_rulers(setup, rng_seed, led);
        let bases =
            crate::scenario::spawn_bases(runtime.app.world_mut(), &seats[..usize::from(players)]);
        runtime.compute_borders();
        {
            let mut ai = runtime.app.world_mut().resource_mut::<AiPlayers>();
            for opponent in &seats[humans..usize::from(players)] {
                let seat = usize::from(opponent.0) - 1 - humans;
                let level = std::env::var("LEVELS").ok().and_then(|l| l.split(',').nth(seat).and_then(shared::AiDifficulty::parse)).unwrap_or(setup.difficulty);
                ai.add(*opponent, level, rng_seed);
            }
        }
        if let Some(level) = std::env::var("SEAT1").ok().and_then(|l| shared::AiDifficulty::parse(&l)) {
            runtime.app.world_mut().resource_mut::<AiPlayers>().add(seats[0], level, rng_seed);
        }
        runtime
            .app
            .insert_resource(crate::Cheats(setup.allows_cheats()));
        runtime
            .app
            .insert_resource(crate::world::Victory(setup.victory));
        runtime
            .app
            .insert_resource(crate::world::Requirements(setup.requirements));
        runtime
            .app
            .insert_resource(crate::world::Goals(setup.goals));
        runtime
            .app
            .insert_resource(crate::world::Setup(setup.clone()));
        runtime.give_styles(rng_seed);
        (runtime, bases)
    }

    /// Have every computer opponent play in the style that suits who it
    /// leads ([`crate::systems::Strategy::of_opponents`]).
    fn give_styles(&mut self, seed: u64) {
        let world = self.app.world_mut();
        world.resource_scope(|world, mut ai: Mut<AiPlayers>| {
            let players = world.resource::<SimWorld>();
            let empires = &world.resource::<GameData>().empires;
            let led = |player| players.get_player(player)?.ruler.as_ref();
            ai.take_styles(seed, led, empires);
        });
    }

    /// Give every player the empire and leader they lead (`led`, or else as
    /// [`crate::data::rulers_of`] deals them), and what their empire adds to
    /// their starting stock.
    fn seat_rulers(
        &mut self,
        setup: &SkirmishSetup,
        seed: u64,
        led: Option<Vec<Option<shared::Ruler>>>,
    ) {
        let world = self.app.world_mut();
        let data = world.resource::<crate::data::GameData>();
        let rulers = lab_rulers(crate::data::rulers_of(setup, seed, &data.empires));
        let rulers = led.unwrap_or(rulers);
        let extras: Vec<(Option<shared::Ruler>, ResourceBundle)> = rulers
            .into_iter()
            .map(|ruler| {
                let extra = ruler
                    .as_ref()
                    .and_then(|ruler| data.empires.get_empire(&ruler.empire))
                    .map_or(ResourceBundle::ZERO, |empire| empire.starting_resources);
                (ruler, extra)
            })
            .collect();
        let mut sim_world = world.resource_mut::<SimWorld>();
        for (index, (ruler, extra)) in extras.into_iter().enumerate() {
            let Some(state) = u8::try_from(index + 1)
                .ok()
                .and_then(|id| sim_world.get_player_mut(PlayerId(id)))
            else {
                continue;
            };
            state.resources.add(&extra);
            state.ruler = ruler;
        }
    }

    /// Borders, and the roads round the town centers, exist from the start,
    /// before the first tick: as wide as each player's empire and leader
    /// make them, so the modifiers are worked out first, as at the start of
    /// every tick.
    pub(crate) fn compute_borders(&mut self) {
        let world = self.app.world_mut();
        if let Err(err) = world.run_system_cached(crate::systems::modifiers_system) {
            bevy_log::error!("could not work out the starting modifiers: {err}");
        }
        if let Err(err) = world.run_system_cached(crate::systems::territory_system) {
            bevy_log::error!("could not compute starting borders: {err}");
        }
        if let Err(err) = world.run_system_cached(crate::systems::road_system) {
            bevy_log::error!("could not lay the starting roads: {err}");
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

    /// Add a player to sim world state, with the starting age's population
    /// cap.
    pub fn add_player(&mut self, player_id: PlayerId) {
        let world = self.app.world_mut();
        let (start, cap) = {
            let first = world
                .resource::<crate::data::GameData>()
                .tech_tree
                .first_age();
            (AgeId::new(&first.id), first.population_cap)
        };
        let mut sim_world = world.resource_mut::<SimWorld>();
        sim_world.add_player(player_id, start);
        if let Some(state) = sim_world.get_player_mut(player_id) {
            state.population_cap = cap;
        }
    }

    /// Queue commands for future execution.
    pub fn enqueue_commands(&mut self, commands: Vec<StampedCommand>) {
        let mut buffer = self.app.world_mut().resource_mut::<CommandBuffer>();
        for command in commands {
            buffer.push(command);
        }
    }

    /// How a computer-controlled player plays: its difficulty's profile
    /// with its own temperament. `None` for a human player.
    pub fn ai_profile(&self, player: PlayerId) -> Option<crate::systems::AiProfile> {
        self.app.world().resource::<AiPlayers>().profile(player)
    }

    /// The computer-controlled players and their difficulty, in player order.
    pub fn ai_players(&self) -> Vec<(PlayerId, AiDifficulty)> {
        self.app.world().resource::<AiPlayers>().players().collect()
    }

    /// Spawn the standard skirmish inside this runtime, with no computer
    /// opponents. See [`Self::start_skirmish`] to play against some.
    ///
    /// Adds both players, then the town center, citizens, and resource nodes
    /// for player 1.
    pub fn bootstrap_skirmish(&mut self) -> SkirmishLayout {
        self.add_player(PlayerId::PLAYER_1);
        self.add_player(PlayerId::PLAYER_2);
        let layout = crate::scenario::spawn_skirmish(self.app.world_mut());
        self.compute_borders();
        // One human and nobody else.
        self.app.insert_resource(crate::Cheats(true));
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

    /// Every road on the map, as of the last tick.
    pub fn roads(&self) -> &shared::RoadNetwork {
        self.app
            .world()
            .resource::<crate::systems::Roads>()
            .network()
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
            self.latest_snapshot = Some(event.snapshot);
        }
    }

    /// The resource nodes on the map (trees, peaks, fish sites, oil seeps),
    /// in id order. They are placed when the match starts and never move,
    /// change or go, so no snapshot carries them: read them once per match.
    pub fn nodes(&self) -> &[shared::MapNode] {
        self.app.world().resource::<crate::world::MapNodes>().all()
    }

    /// The rare resource sites on the map, in id order. Like the nodes, they
    /// never change, so no snapshot carries them: read them once per match.
    pub fn rares(&self) -> &[shared::MapRare] {
        self.app.world().resource::<crate::world::MapRares>().all()
    }

    /// Whether `player` has ever seen tile (x, z), as the sim keeps it
    /// (`systems::Exploration`). The client's fog is its own, built from
    /// snapshots; it asks this only to start from when a saved match is
    /// carried on.
    pub fn has_seen(&self, player: PlayerId, x: i32, z: i32) -> bool {
        self.app
            .world()
            .resource::<crate::systems::Exploration>()
            .of(player)
            .is_some_and(|seen| seen.has((x, z)))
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

/// For the lab: who leads whom, from RULERS=empire:leader,... in seat order.
fn lab_rulers(usual: Vec<Option<shared::Ruler>>) -> Vec<Option<shared::Ruler>> {
    let Ok(wanted) = std::env::var("RULERS") else { return usual };
    let mut rulers: Vec<Option<shared::Ruler>> = wanted.split(',').map(|r| { let (empire, leader) = r.split_once(':')?; Some(shared::Ruler { empire: shared::EmpireId(empire.into()), leader: shared::LeaderId(leader.into()) }) }).collect();
    let more = rulers.len(); rulers.extend(usual.into_iter().skip(more)); rulers
}

impl SimRuntime {
    /// For the lab: what one more of unit `id` costs, as it is now.
    pub fn lab_price(&self, id: shared::EntityId) -> u32 {
        let world = self.app.world();
        let Some(entity) = world.resource::<SimWorld>().get_bevy_entity(id) else { return 0 };
        let Some(unit) = world.get::<crate::components::Unit>(entity) else { return 0 };
        world.resource::<GameData>().unit_defs.for_tier(unit.unit_type, unit.tier).map_or(0, |def| def.cost.total())
    }
}

impl SimRuntime {
    /// For the lab: nobody plays for `player` any more (town.rs saves the match as a person's).
    pub fn lab_leave(&mut self, player: shared::PlayerId) { self.app.world_mut().resource_mut::<AiPlayers>().lab_leave(player); }

    /// For the lab: tell the computer that runs `player`'s town how to play from now on (its profile: citizens, soldiers, how far up the ages).
    pub fn lab_steward(&mut self, player: shared::PlayerId, change: impl FnOnce(&mut crate::systems::AiProfile)) {
        if let Some(profile) = self.app.world_mut().resource_mut::<AiPlayers>().lab_profile(player) { change(profile) }
    }

    /// For the lab: for which city `player`'s expedition is out, and how many are in it.
    pub fn lab_sortie(&self, player: shared::PlayerId) -> Option<(u64, u32)> { self.app.world().resource::<AiPlayers>().lab_sortie(player) }

    /// For the lab: `player`'s expedition in a few words.
    pub fn lab_says(&self, player: shared::PlayerId) -> String { self.app.world().resource::<AiPlayers>().lab_says(player) }

    /// For the lab: a finished `building` of `player`'s at `at`.
    pub fn lab_build(&mut self, player: shared::PlayerId, building: shared::BuildingType, at: (f32, f32)) {
        let Some(def) = self.building_def(building).cloned() else { return };
        let world = self.app.world_mut();
        world.resource_scope(|world, mut sim_world: Mut<SimWorld>| world.resource_scope(|world, mut id_gen: Mut<crate::world::EntityIdGenerator>| crate::systems::spawn_building(&mut world.commands(), &mut sim_world, &mut id_gen, &def, 20, player, at, true)));
        world.flush();
    }

    /// For the lab: who wants to go somewhere at the moment, and where to.
    pub fn lab_under_way(&mut self) -> std::collections::BTreeMap<shared::EntityId, (f32, f32)> {
        let world = self.app.world_mut();
        let mut all = world.query::<(&crate::components::SimEntity, &crate::components::MoveTarget)>();
        all.iter(world).map(|(sim, to)| (sim.id, (to.x, to.z))).collect()
    }

    /// For the lab: from now on `player` has so much food in store.
    pub fn lab_food(&mut self, player: shared::PlayerId, food: u32) {
        if let Some(player) = self.app.world_mut().resource_mut::<SimWorld>().get_player_mut(player) { player.resources.food = food; }
    }

    /// For the lab: `id` is gone at the next step.
    pub fn lab_kill(&mut self, id: shared::EntityId) {
        let world = self.app.world_mut();
        let Some(entity) = world.resource::<SimWorld>().get_bevy_entity(id) else { return };
        if let Some(mut health) = world.get_mut::<crate::components::Health>(entity) { health.current = 0; }
    }

    /// For the lab: what one more `unit` costs `player`, and what `tech` (an age too) does: with what makes research cheaper.
    pub fn lab_cost(&self, player: shared::PlayerId, unit: UnitType) -> ResourceBundle {
        let world = self.app.world();
        let tier = world.resource::<crate::data::PlayerModifiers>().get(player).tier(unit);
        let ordered = world.resource::<SimWorld>().get_player(player).map_or(0, |state| state.ordered(unit));
        world.resource::<GameData>().unit_defs.for_tier(unit, tier).map_or(ResourceBundle::ZERO, |def| def.cost_for(ordered))
    }
    pub fn lab_research(&self, player: shared::PlayerId, tech: &str) -> Option<ResourceBundle> {
        let world = self.app.world();
        let discount = world.resource::<crate::data::PlayerModifiers>().get(player).research_discount();
        world.resource::<GameData>().tech_tree.research_price(tech, discount).map(|(cost, _)| cost)
    }
}

impl SimRuntime {
    /// For the lab: from now on `player` defends by `rule` (patch_fork.py).
    pub fn lab_play_by(&mut self, player: shared::PlayerId, rule: &str) {
        let measured = crate::systems::lab_rule(rule);
        self.lab_steward(player, |p| { let _ = (&p, measured);  });
    }

    /// For the lab: puts a `unit` of `player`'s at `at`, as good as those of `like` are.
    pub fn lab_put(&mut self, player: shared::PlayerId, like: shared::PlayerId, unit: UnitType, (x, z): (f32, f32)) -> shared::EntityId {
        let world = self.app.world_mut();
        let tier = world.resource::<crate::data::PlayerModifiers>().get(like).tier(unit);
        let defs = &world.resource::<GameData>().unit_defs;
        let def = defs.for_tier(unit, tier).or_else(|| defs.for_type(unit)).expect("a unit").clone();
        let id = world.resource_scope(|world, mut sim_world: Mut<SimWorld>| world.resource_scope(|world, mut id_gen: Mut<crate::world::EntityIdGenerator>| crate::systems::spawn_unit(&mut world.commands(), &mut sim_world, &mut id_gen, &def, player, x, z)));
        world.flush();
        id
    }
}
