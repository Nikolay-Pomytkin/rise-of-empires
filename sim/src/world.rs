//! Simulation world state and entity management

use bevy_ecs::prelude::*;
use shared::{AgeId, EntityId, PlayerId, ResourceBundle};
use std::collections::{BTreeMap, HashMap};

/// Half-extent of the playable area, in tiles. Positions stay within
/// `-WORLD_HALF_EXTENT..=WORLD_HALF_EXTENT` on both axes.
pub const WORLD_HALF_EXTENT: f32 = 256.0;

/// The match's terrain, generated from the seed at startup. It never changes
/// during a match.
#[derive(Resource)]
pub struct WorldMap(pub shared::GameMap);

/// Whether this match honours developer cheats
/// (`GameCommand::GrantResources`). Off unless the match was started for a
/// single human (`SkirmishSetup::allows_cheats`), so a server running a
/// match between several ignores a grant whatever a client sends.
///
/// Fixed for the whole match, like the tick rate, and so not part of the
/// state hash.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cheats(pub bool);

/// How this match is won (`SkirmishSetup::victory`). Fixed for the whole
/// match, so not part of the state hash.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Victory(pub shared::VictoryCondition);

/// Whether buildings' requirements apply in this match (`requires` in
/// buildings.roe, `SkirmishSetup::requirements`): on unless the match was
/// set up without them. Fixed for the whole match, so not part of the state
/// hash.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Requirements(pub bool);

/// Whether this match is played with goals (`assets/data/goals.roe`,
/// `SkirmishSetup::goals`). Fixed for the whole match, so not part of the
/// state hash.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Goals(pub bool);

impl Default for Goals {
    fn default() -> Self {
        Self(true)
    }
}

impl Default for Requirements {
    fn default() -> Self {
        Self(true)
    }
}

/// How the match was set up, kept so it can be saved
/// ([`crate::SimRuntime::save`]): with the seed it gives the map, what is
/// placed on it and the opponents again. Absent in a world set up any other
/// way than [`crate::SimRuntime::start_match`].
#[derive(Resource, Clone, Debug)]
pub struct Setup(pub shared::SkirmishSetup);

/// Generator for unique entity IDs
#[derive(Resource, Default)]
pub struct EntityIdGenerator {
    next_id: u64,
}

impl EntityIdGenerator {
    pub fn next(&mut self) -> EntityId {
        self.next_id += 1;
        EntityId::new(self.next_id)
    }

    /// Get the current ID counter (for saving)
    pub fn current_id(&self) -> u64 {
        self.next_id
    }

    /// Set the ID counter (for loading)
    pub fn set_id(&mut self, id: u64) {
        self.next_id = id;
    }
}

/// The resource nodes on the map, in id order: everything
/// `scenario::spawn_resource` has placed. Nodes never move, change or go, so
/// they are kept here once and left out of the snapshots
/// ([`shared::MapNode`]); their digest is part of the state hash.
#[derive(Resource)]
pub struct MapNodes {
    nodes: Vec<shared::MapNode>,
    hasher: shared::StateHasher,
}

impl Default for MapNodes {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            hasher: shared::StateHasher::new(),
        }
    }
}

impl MapNodes {
    /// Record a node just placed. Ids only grow, so the list stays in order.
    pub(crate) fn add(&mut self, node: shared::MapNode) {
        debug_assert!(self.nodes.last().is_none_or(|last| last.id < node.id));
        node.hash_into(&mut self.hasher);
        self.nodes.push(node);
    }

    pub fn all(&self) -> &[shared::MapNode] {
        &self.nodes
    }

    /// A digest of every node, in order.
    pub fn digest(&self) -> u64 {
        self.hasher.finish()
    }
}

/// Small enough to snapshot whole. Sites are never removed or reordered.
#[derive(Resource, Default)]
pub struct Ruins(pub Vec<shared::Ruin>);

/// The rare resource sites on the map, in id order: everything
/// `scenario::scatter_rares` placed. Like [`MapNodes`], they never change,
/// so they are kept here once and left out of the snapshots
/// ([`shared::MapRare`]); their digest is part of the state hash.
#[derive(Resource)]
pub struct MapRares {
    sites: Vec<shared::MapRare>,
    hasher: shared::StateHasher,
}

impl Default for MapRares {
    fn default() -> Self {
        Self {
            sites: Vec::new(),
            hasher: shared::StateHasher::new(),
        }
    }
}

impl MapRares {
    /// Record a site just placed. Ids only grow, so the list stays in order.
    pub(crate) fn add(&mut self, site: shared::MapRare) {
        debug_assert!(self.sites.last().is_none_or(|last| last.id < site.id));
        site.hash_into(&mut self.hasher);
        self.sites.push(site);
    }

    pub fn all(&self) -> &[shared::MapRare] {
        &self.sites
    }

    /// The site with this id.
    pub fn get(&self, id: EntityId) -> Option<&shared::MapRare> {
        self.sites
            .binary_search_by_key(&id, |site| site.id)
            .ok()
            .map(|at| &self.sites[at])
    }

    /// A digest of every site, in order.
    pub fn digest(&self) -> u64 {
        self.hasher.finish()
    }
}

/// Player state in the simulation
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct PlayerState {
    pub id: PlayerId,
    pub resources: ResourceBundle,
    pub population: u32,
    pub population_cap: u32,
    pub current_age: AgeId,
    pub researched_techs: Vec<String>,
    /// Bought once per empire, even if it later loses every gate.
    #[serde(default)]
    pub gate_upgrades: Vec<shared::GateUpgrade>,
    #[serde(skip)]
    pub tech_modifiers: TechModifiers,
    /// The most of each resource the player can hold, from their finished
    /// buildings. Recounted every tick by `work_system`.
    pub storage: ResourceBundle,
    /// What their workers produce per minute, as of the last tick.
    pub income: ResourceBundle,
    /// Units ordered (queued and not cancelled), by type. Prices that rise
    /// with each one (`UnitDef::cost_step`) read it.
    pub ordered: BTreeMap<shared::UnitType, u32>,
    /// The town center the player started the match with. Players without
    /// one (an empty seat) take no part in winning and losing.
    pub capital: Option<EntityId>,
    pub status: shared::PlayerStatus,
    /// Share of the map's land, in thousandths, as of the last whole second.
    pub land_share: u32,
    /// In Territory and Classic, share of the settled land, in thousandths, as
    /// of the last whole second (`victory_system`).
    #[serde(default)]
    pub settled_share: u32,
    /// In Territory and Classic, the tick at which they win unless a rival stops
    /// them: set while they hold enough of the settled land, and kept by a
    /// player who has won by it.
    #[serde(default)]
    pub wins_at: Option<u64>,
    /// Progress in each Classic race, even when its leader changes.
    #[serde(default)]
    pub classic: shared::ClassicClocks,
    /// Pairs of trade posts (the lower id first) a caravan of theirs has
    /// walked between: a road is laid between each (`trade_system`).
    pub trade_roads: std::collections::BTreeSet<(EntityId, EntityId)>,
    /// The empire and leader the player leads, whose bonuses count in their
    /// modifiers; `None` for one who leads none.
    pub ruler: Option<shared::Ruler>,
    /// The rare resources they hold: those with a merchant of theirs camped
    /// at one of their sites, as of the last tick (`merchant_system`),
    /// sorted.
    pub rares: Vec<shared::Rare>,
    /// Everything they have taken as loot this match, as it reached their
    /// stores (`death_system`): the client tells new loot from its rise.
    pub looted: ResourceBundle,
    /// The goals they have reached (`goals_system`), by id, in the order
    /// reached.
    #[serde(default)]
    pub goals: Vec<String>,
    /// They gave the match up (`GameCommand::Resign`): defeated by their
    /// own hand, not conquered.
    #[serde(default)]
    pub resigned: bool,
}

impl PlayerState {
    /// What their state says, as requirements count it.
    pub fn standing(&self) -> shared::Standing {
        shared::Standing {
            population: self.population,
            trade_roads: self.trade_roads.len() as u32,
            rares: self.rares.len() as u32,
        }
    }

    /// A player as they join, in the starting age `start`.
    pub fn new(id: PlayerId, start: AgeId) -> Self {
        Self {
            id,
            resources: ResourceBundle::new(200, 300, 0), // Starting resources
            population: 0,
            // Set from the starting age's cap as the player joins.
            population_cap: 0,
            current_age: start,
            researched_techs: Vec::new(),
            gate_upgrades: Vec::new(),
            tech_modifiers: TechModifiers::default(),
            storage: ResourceBundle::ZERO,
            income: ResourceBundle::ZERO,
            ordered: BTreeMap::new(),
            capital: None,
            status: shared::PlayerStatus::Playing,
            land_share: 0,
            settled_share: 0,
            wins_at: None,
            classic: Default::default(),
            trade_roads: Default::default(),
            ruler: None,
            rares: Vec::new(),
            looted: ResourceBundle::ZERO,
            goals: Vec::new(),
            resigned: false,
        }
    }

    /// Whether the player is still in the match: they may give orders.
    pub fn playing(&self) -> bool {
        matches!(
            self.status,
            shared::PlayerStatus::Playing | shared::PlayerStatus::Won
        )
    }

    /// A player put out by any means leaves both Classic races immediately.
    pub(crate) fn mark_defeated(&mut self) {
        self.status = shared::PlayerStatus::Defeated;
        if self.classic != shared::ClassicClocks::default() {
            self.classic = Default::default();
            self.wins_at = None;
        }
    }

    /// How many `unit_type` this player has ordered.
    pub fn ordered(&self, unit_type: shared::UnitType) -> u32 {
        self.ordered.get(&unit_type).copied().unwrap_or(0)
    }

    pub fn can_afford(&self, cost: &ResourceBundle) -> bool {
        self.resources.can_afford(cost)
    }

    pub fn spend(&mut self, cost: &ResourceBundle) -> bool {
        self.resources.subtract(cost)
    }

    /// Add resources regardless of storage, as for a refund or a
    /// developer's grant.
    pub fn add_resources(&mut self, amount: &ResourceBundle) {
        self.resources.add(amount);
    }

    /// Add gathered resources up to the storage limit; the rest is lost.
    /// A stock already over the limit (from refunds, or a storehouse lost)
    /// is kept but does not grow.
    pub fn gather(&mut self, amount: &ResourceBundle) {
        for resource in shared::ResourceType::ALL {
            let have = self.resources.get(resource);
            let limit = self.storage.get(resource).max(have);
            let total = have.saturating_add(amount.get(resource)).min(limit);
            self.resources.set(resource, total);
        }
    }
}

/// Accumulated tech modifiers for a player
#[derive(Clone, Debug, Default)]
pub struct TechModifiers {
    /// Gather rate bonus (percentage, e.g., 10 = +10%)
    pub gather_rate_bonus: HashMap<shared::ResourceType, i32>,
    /// Build speed bonus (percentage)
    pub build_speed_bonus: i32,
    /// Unit production speed bonus (percentage)
    pub production_speed_bonus: i32,
    /// Unit HP bonus (percentage)
    pub unit_hp_bonus: i32,
    /// Unit attack bonus (flat)
    pub unit_attack_bonus: i32,
}

/// Main simulation world resource
#[derive(Resource, Default)]
pub struct SimWorld {
    /// Player states indexed by PlayerId. Ordered so iteration is deterministic.
    pub players: BTreeMap<u8, PlayerState>,
    /// Mapping from our EntityId to Bevy Entity
    pub entity_map: HashMap<EntityId, Entity>,
    /// Reverse mapping
    pub reverse_entity_map: HashMap<Entity, EntityId>,
    /// The market's prices, the same for every player
    /// ([`GameCommand::Exchange`](shared::GameCommand::Exchange)).
    pub market: shared::MarketPrices,
    pub missiles: shared::Missiles,
    pub naval_fire: Vec<shared::NavalShot>,
}

impl SimWorld {
    /// Seat a player, in the starting age `start`.
    pub fn add_player(&mut self, player_id: PlayerId, start: AgeId) {
        self.players
            .insert(player_id.0, PlayerState::new(player_id, start));
    }

    pub fn get_player(&self, player_id: PlayerId) -> Option<&PlayerState> {
        self.players.get(&player_id.0)
    }

    pub fn get_player_mut(&mut self, player_id: PlayerId) -> Option<&mut PlayerState> {
        self.players.get_mut(&player_id.0)
    }

    pub fn register_entity(&mut self, sim_id: EntityId, bevy_entity: Entity) {
        self.entity_map.insert(sim_id, bevy_entity);
        self.reverse_entity_map.insert(bevy_entity, sim_id);
    }

    pub fn unregister_entity(&mut self, sim_id: EntityId) {
        if let Some(bevy_entity) = self.entity_map.remove(&sim_id) {
            self.reverse_entity_map.remove(&bevy_entity);
        }
    }

    pub fn get_bevy_entity(&self, sim_id: EntityId) -> Option<Entity> {
        self.entity_map.get(&sim_id).copied()
    }

    pub fn get_sim_id(&self, bevy_entity: Entity) -> Option<EntityId> {
        self.reverse_entity_map.get(&bevy_entity).copied()
    }
}

/// Buffer for incoming commands
#[derive(Resource, Default)]
pub struct CommandBuffer {
    commands: Vec<shared::StampedCommand>,
    command_sequence: u64,
    dropped_late: u64,
}

/// Canonical text of a command, used only to break ordering ties.
fn payload_key(command: &shared::GameCommand) -> String {
    ron::ser::to_string(command).unwrap_or_default()
}

impl CommandBuffer {
    /// Add a stamped command, preserving tick, player, sequence, and payload.
    pub fn push(&mut self, command: shared::StampedCommand) {
        let next = command.sequence.saturating_add(1);
        if next > self.command_sequence {
            self.command_sequence = next;
        }
        self.commands.push(command);
    }

    /// Create and push a command for the current tick
    pub fn push_command(&mut self, tick: u64, player_id: PlayerId, command: shared::GameCommand) {
        let stamped = shared::StampedCommand::new(tick, player_id, self.command_sequence, command);
        self.command_sequence += 1;
        self.commands.push(stamped);
    }

    /// Take the commands stamped for exactly `tick`, in deterministic order.
    ///
    /// Commands stamped for an earlier tick arrived too late and are dropped:
    /// running them now would execute them on a different tick than a peer or
    /// a replay does. Commands for later ticks stay queued.
    pub fn drain_for_tick(&mut self, tick: u64) -> Vec<shared::StampedCommand> {
        let mut for_tick = Vec::new();
        let mut remaining = Vec::new();
        for command in self.commands.drain(..) {
            match command.tick.cmp(&tick) {
                std::cmp::Ordering::Less => {
                    self.dropped_late += 1;
                    bevy_log::warn!(
                        "dropped late command from player {} (stamped tick {}, now {})",
                        command.player_id.0,
                        command.tick,
                        tick
                    );
                }
                std::cmp::Ordering::Equal => for_tick.push(command),
                std::cmp::Ordering::Greater => remaining.push(command),
            }
        }
        self.commands = remaining;

        // (tick, player, sequence) first. Two commands that collide on all
        // three are ordered by payload, so arrival order never decides.
        for_tick.sort_by(|a, b| {
            a.cmp(b)
                .then_with(|| payload_key(&a.command).cmp(&payload_key(&b.command)))
        });

        for_tick
    }

    /// Number of commands dropped because their tick had already run.
    pub fn dropped_late(&self) -> u64 {
        self.dropped_late
    }

    /// Check if there are any pending commands
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    /// Get the number of pending commands
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    /// What a saved match keeps of the buffer: the commands waiting for
    /// their tick, the next sequence number, and how many came too late.
    pub(crate) fn saved(&self) -> (Vec<shared::StampedCommand>, u64, u64) {
        (
            self.commands.clone(),
            self.command_sequence,
            self.dropped_late,
        )
    }

    /// The buffer as [`Self::saved`] gave it.
    pub(crate) fn restore(
        &mut self,
        commands: Vec<shared::StampedCommand>,
        command_sequence: u64,
        dropped_late: u64,
    ) {
        *self = Self {
            commands,
            command_sequence,
            dropped_late,
        };
    }
}
