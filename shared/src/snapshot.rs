//! World snapshots for rendering and replay validation
//!
//! Snapshots capture the complete state of the simulation at a point in time.
//! Used for:
//! - Rendering interpolation
//! - Replay validation (hash comparison)
//! - State synchronization in netcode

use crate::{
    AgeId, BuildingType, EntityId, PlayerId, ResourceBundle, ResourceType, StateHasher, UnitType,
};
use serde::{Deserialize, Serialize};

/// Types of entities in the game
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntityType {
    Unit(UnitType),
    Building(BuildingType),
    ResourceNode(ResourceType),
}

/// What a gatherer is doing this tick.
///
/// `Idle` must stay first: it hashes as 0, the same byte the old
/// `is_returning: false` flag produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GatherActivity {
    #[default]
    Idle,
    MovingToNode,
    Gathering,
    Returning,
    Depositing,
}

/// State of a gatherer unit
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GathererState {
    pub target_node: Option<EntityId>,
    pub carrying: ResourceType,
    pub carry_amount: u32,
    pub carry_capacity: u32,
    pub activity: GatherActivity,
}

/// An item in a production queue
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueueItem {
    pub unit_type: UnitType,
    pub ticks_remaining: u32,
    pub total_ticks: u32,
}

/// State of a production queue
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductionQueueState {
    pub items: Vec<QueueItem>,
}

/// Snapshot of a single entity
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntitySnapshot {
    pub id: EntityId,
    pub entity_type: EntityType,
    pub position: [f32; 3],
    pub owner: Option<PlayerId>,
    pub health: Option<(u32, u32)>, // (current, max)
    pub selected_by: Vec<PlayerId>,
    pub gatherer_state: Option<GathererState>,
    pub production_queue: Option<ProductionQueueState>,
    pub resource_remaining: Option<u32>, // For resource nodes
}

/// Snapshot of a player's state
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerSnapshot {
    pub id: PlayerId,
    pub resources: ResourceBundle,
    pub population: u32,
    pub population_cap: u32,
    pub current_age: AgeId,
    pub researched_techs: Vec<String>,
}

/// Complete snapshot of the world state
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldSnapshot {
    pub tick: u64,
    pub entities: Vec<EntitySnapshot>,
    pub players: Vec<PlayerSnapshot>,
    /// Hash of authoritative sim state that renderers do not need and the
    /// fields above do not carry: move targets, gatherer state machines,
    /// cooldowns, RNG state, the id counter, and tech modifiers.
    ///
    /// Folded into [`WorldSnapshot::compute_hash`] so a divergence in hidden
    /// state fails a checkpoint on the tick it happens.
    #[serde(default)]
    pub sim_digest: u64,
}

impl WorldSnapshot {
    pub fn new(tick: u64) -> Self {
        Self {
            tick,
            entities: Vec::new(),
            players: Vec::new(),
            sim_digest: 0,
        }
    }

    /// Compute a deterministic hash of this snapshot for replay validation.
    ///
    /// Covers every field, plus [`Self::sim_digest`]. Floats are hashed by
    /// exact bit pattern. When a field is added to a snapshot type, add it here.
    pub fn compute_hash(&self) -> u64 {
        let mut h = StateHasher::new();

        h.u64(self.tick);

        h.len(self.entities.len());
        for entity in &self.entities {
            h.u64(entity.id.0);
            match entity.entity_type {
                EntityType::Unit(unit) => {
                    h.u8(0);
                    h.u8(unit as u8);
                }
                EntityType::Building(building) => {
                    h.u8(1);
                    h.u8(building as u8);
                }
                EntityType::ResourceNode(resource) => {
                    h.u8(2);
                    h.u8(resource as u8);
                }
            }
            for coordinate in entity.position {
                h.f32(coordinate);
            }
            h.option(entity.owner, |h, owner| h.u8(owner.0));
            h.option(entity.health, |h, (current, max)| {
                h.u32(current);
                h.u32(max);
            });
            h.len(entity.selected_by.len());
            for player in &entity.selected_by {
                h.u8(player.0);
            }
            h.option(entity.gatherer_state.as_ref(), |h, gatherer| {
                h.option(gatherer.target_node, |h, node| h.u64(node.0));
                h.u8(gatherer.carrying as u8);
                h.u32(gatherer.carry_amount);
                h.u32(gatherer.carry_capacity);
                h.u8(gatherer.activity as u8);
            });
            h.option(entity.production_queue.as_ref(), |h, queue| {
                h.len(queue.items.len());
                for item in &queue.items {
                    h.u8(item.unit_type as u8);
                    h.u32(item.ticks_remaining);
                    h.u32(item.total_ticks);
                }
            });
            h.option(entity.resource_remaining, |h, remaining| h.u32(remaining));
        }

        h.len(self.players.len());
        for player in &self.players {
            h.u8(player.id.0);
            h.u32(player.resources.food);
            h.u32(player.resources.wood);
            h.u32(player.resources.gold);
            h.u32(player.resources.stone);
            h.u32(player.population);
            h.u32(player.population_cap);
            h.str(&player.current_age.0);
            h.len(player.researched_techs.len());
            for tech in &player.researched_techs {
                h.str(tech);
            }
        }

        h.u64(self.sim_digest);

        h.finish()
    }
}
