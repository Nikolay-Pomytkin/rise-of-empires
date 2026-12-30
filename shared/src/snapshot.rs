//! World snapshots for rendering and replay validation
//!
//! Snapshots capture the complete state of the simulation at a point in time.
//! Used for:
//! - Rendering interpolation
//! - Replay validation (hash comparison)
//! - State synchronization in netcode

use crate::{
    AgeId, BuildingType, EntityId, GateUpgrade, PlayerId, RallyPoint, ResourceBundle, ResourceType,
    Stance, StateHasher, UnitType,
};
use serde::{Deserialize, Serialize};

/// Types of entities in the game
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntityType {
    Unit(UnitType),
    Building(BuildingType),
    /// A resource on the map. Never in a [`WorldSnapshot`]: nodes are part
    /// of the map ([`MapNode`]). A client uses this for a node it draws or
    /// picks like an entity ([`MapNode::entity`]).
    ResourceNode(ResourceType),
}

/// A resource on the map: a tree, a mountain peak, a fish site or an oil
/// seep. Nodes are placed when a match starts and never move, change or go,
/// so they are part of the map and not of the snapshots: the sim keeps
/// their list, in id order, and a client reads it once per match.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MapNode {
    pub id: EntityId,
    pub resource: ResourceType,
    pub position: [f32; 3],
}

impl MapNode {
    /// The node as a snapshot entry, for code that draws, picks or places
    /// around entities and nodes alike.
    pub fn entity(&self) -> EntitySnapshot {
        EntitySnapshot {
            id: self.id,
            entity_type: EntityType::ResourceNode(self.resource),
            position: self.position,
            owner: None,
            health: None,
            selected_by: Vec::new(),
            citizen: None,
            production_queue: None,
            construction: None,
            workplace: None,
            fishing: None,
            inside: None,
            exploring: false,
            combat: None,
            assimilating: None,
            trade: None,
            facing: None,
            vocation: None,
            standing: None,
            merchant: None,
            gate_upgrades: Vec::new(),
            air: None,
            air_base: None,
        }
    }

    /// Fold the node into `hasher`: a list of nodes is hashed in id order.
    pub fn hash_into(&self, hasher: &mut StateHasher) {
        hasher.u64(self.id.0);
        hasher.u8(self.resource as u8);
        for coordinate in self.position {
            hasher.f32(coordinate);
        }
    }
}

/// What a citizen is doing this tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CitizenActivity {
    #[default]
    Idle,
    /// Walking to a construction site.
    ToSite,
    /// Constructing a building.
    Building,
    /// Walking to the building they'll work in.
    ToWork,
    /// Working in a building (farming, chopping, mining).
    Working,
    /// Answering a town bell. The city is in `CitizenState::building`.
    ToShelter,
    /// Safe inside the city until the all clear.
    Sheltered,
}

/// A citizen's task, for animation and the selection panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CitizenState {
    pub activity: CitizenActivity,
    /// The construction site or workplace.
    pub building: Option<EntityId>,
    /// Grid point the citizen faces while building or working (the site, a
    /// tree, a deposit, the field).
    pub facing: Option<[f32; 2]>,
}

/// A fishing boat's catch: the fish site it was sent to, and whether it is
/// there casting its nets.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FishingState {
    pub node: EntityId,
    pub casting: bool,
}

/// A building citizens work in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkplaceState {
    pub resource: ResourceType,
    /// Citizens assigned here, working or on their way.
    pub workers: u32,
    pub slots: u32,
    /// Extra output from the city's granary or lumber mill, in percent.
    #[serde(default)]
    pub city_boost: u32,
    /// The resource nodes it claimed (a lumber camp's trees), one per slot.
    #[serde(default)]
    pub nodes: Vec<EntityId>,
}

/// What a queue entry makes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum QueueKind {
    Unit(UnitType),
    /// A technology or age, by id from `techs.roe`.
    Research(String),
}

/// An item in a production queue
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueueItem {
    pub kind: QueueKind,
    pub ticks_remaining: u32,
    pub total_ticks: u32,
}

/// State of a production queue
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ProductionQueueState {
    pub items: Vec<QueueItem>,
    /// Where trained units go.
    #[serde(default)]
    pub rally: Option<RallyPoint>,
}

/// A unit fighting: whom it is after, how many blows it has struck in its
/// life (so a renderer can tell when it strikes, and loose an arrow), and
/// whether the target is within its reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatState {
    pub target: EntityId,
    pub strikes: u32,
    pub in_range: bool,
}

/// One discharge from a ship with two independent batteries. Its combat
/// stance and lifetime count alone cannot say which gun fired at whom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavalShot {
    pub ship: EntityId,
    pub target: EntityId,
    pub flak: bool,
}

/// A soldier's standing orders: what it does until told otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StandingOrders {
    /// How far it goes after an enemy it takes on by itself.
    pub stance: Stance,
    /// The two ends of its patrol (grid x, z), while it is on one
    /// (`GameCommand::Patrol`): where it set out from, then where it was
    /// sent.
    pub patrol: Option<[[f32; 2]; 2]>,
}

/// A caravan's route: the two trade posts it walks between, and which it is
/// heading for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TradeState {
    pub home: EntityId,
    pub away: EntityId,
    /// On its way to `away` (otherwise back to `home`).
    pub heading_away: bool,
}

/// Whether a player is still in the match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PlayerStatus {
    #[default]
    Playing,
    /// Out of the match: their capital (or every city) was taken.
    Defeated,
    /// The last player standing, or the first to win outright (by holding
    /// enough land, or enough wonders).
    Won,
    /// Still playing when the final missile landed.
    Draw,
}

/// One of a Classic match's two races. A running clock only changes when
/// it pauses or resumes, so a client can count down between snapshots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum HoldClock {
    #[default]
    Idle,
    /// Tick when the required time has been held. For land, the match's
    /// minimum time may keep the player waiting beyond this tick.
    Running(u64),
    /// Ticks of the required time still to hold on regaining the lead.
    Paused(u64),
}

impl HoldClock {
    pub fn ends(self) -> Option<u64> {
        match self {
            Self::Running(tick) => Some(tick),
            _ => None,
        }
    }

    /// Time still to hold, independent of the minimum time for land.
    pub fn ticks_left(self, now: u64) -> Option<u64> {
        match self {
            Self::Idle => None,
            Self::Running(end) => Some(end.saturating_sub(now)),
            Self::Paused(left) => Some(left),
        }
    }

    fn hash_into(self, h: &mut StateHasher) {
        match self {
            Self::Idle => h.u8(0),
            Self::Running(end) => {
                h.u8(1);
                h.u64(end);
            }
            Self::Paused(left) => {
                h.u8(2);
                h.u64(left);
            }
        }
    }
}

/// Each empire keeps its own progress in both races. A player who wins
/// keeps only the winning clock, even after the other empires change hands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ClassicClocks {
    pub land: HoldClock,
    pub wonders: HoldClock,
}

/// Total orders at a unit trainer, including the active order and any upgrades.
pub const PRODUCTION_QUEUE_SIZE: usize = 10;
/// Buildings that only research keep their shorter queue.
pub const RESEARCH_QUEUE_SIZE: usize = 5;

/// Snapshot of a single entity
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntitySnapshot {
    pub id: EntityId,
    pub entity_type: EntityType,
    pub position: [f32; 3],
    pub owner: Option<PlayerId>,
    pub health: Option<(u32, u32)>, // (current, max)
    pub selected_by: Vec<PlayerId>,
    pub citizen: Option<CitizenState>,
    pub production_queue: Option<ProductionQueueState>,
    /// Construction progress, 0..1, while a building is unfinished.
    pub construction: Option<f32>,
    pub workplace: Option<WorkplaceState>,
    /// A fishing boat's catch.
    #[serde(default)]
    pub fishing: Option<FishingState>,
    /// The building a unit is inside (a scholar in its university). It is
    /// not drawn on the map.
    #[serde(default)]
    pub inside: Option<EntityId>,
    /// A scout exploring by itself (`GameCommand::Explore`).
    #[serde(default)]
    pub exploring: bool,
    /// A unit fighting someone.
    #[serde(default)]
    pub combat: Option<CombatState>,
    /// A captured building settling in under its new owner: ticks left
    /// until it can train or be repaired.
    #[serde(default)]
    pub assimilating: Option<u32>,
    /// A caravan's trade route, while it has one.
    #[serde(default)]
    pub trade: Option<TradeState>,
    /// The way a unit faces, standing on the spot a formation gave it and
    /// not fighting (a unit vector on the grid).
    #[serde(default)]
    pub facing: Option<[f32; 2]>,
    /// What a citizen was before it was let out of the building it worked
    /// inside (a scholar, out of a university). It may go back into one
    /// (`GameCommand::Garrison`), and is that unit again once inside.
    #[serde(default)]
    pub vocation: Option<UnitType>,
    /// A soldier's stance and patrol (`GameCommand::SetStance`, `Patrol`).
    /// `None` for anything that takes neither.
    #[serde(default)]
    pub standing: Option<StandingOrders>,
    /// A merchant's camp at a rare resource site (`GameCommand::Exploit`).
    #[serde(default)]
    pub merchant: Option<crate::rares::MerchantState>,
    /// The current owner's upgrades in purchase order, shown on every
    /// finished gate. Empty for other entities and unfinished gates.
    #[serde(default)]
    pub gate_upgrades: Vec<GateUpgrade>,
    /// A squadron of aircraft: where it lives and what it is about.
    #[serde(default)]
    pub air: Option<crate::air::AirState>,
    /// An air base: a finished airfield.
    #[serde(default)]
    pub air_base: Option<crate::air::AirBaseState>,
}

impl EntitySnapshot {
    /// Whether it is a squadron in flight: over the map, not on it.
    pub fn airborne(&self) -> bool {
        self.air.is_some_and(|air| air.phase.airborne())
    }
}

/// Snapshot of a player's state
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerSnapshot {
    pub id: PlayerId,
    pub resources: ResourceBundle,
    pub population: u32,
    pub population_cap: u32,
    pub current_age: AgeId,
    pub researched_techs: Vec<String>,
    /// The most of each resource the player can hold; income past it is lost.
    #[serde(default)]
    pub storage: ResourceBundle,
    /// Resources the player's workers produce per minute at the current
    /// staffing and bonuses.
    #[serde(default)]
    pub income: ResourceBundle,
    /// How many of each unit the player has ordered (and not cancelled), by
    /// unit type. A unit's price rises with it (`cost_step` in units.roe).
    #[serde(default)]
    pub ordered: Vec<(UnitType, u32)>,
    #[serde(default)]
    pub status: PlayerStatus,
    /// The town center the player started with.
    #[serde(default)]
    pub capital: Option<EntityId>,
    /// Their share of the map's land, in thousandths, as of the last whole
    /// second. The history's figures read it.
    #[serde(default)]
    pub land_share: u32,
    /// In Territory and Classic, their share of the settled land (the land
    /// inside anyone's borders), in thousandths, as of the last whole
    /// second: what the match is won by. 0 in any other match.
    #[serde(default)]
    pub settled_share: u32,
    /// In Territory and Classic, the tick at which they win if they go on
    /// holding enough of the settled land: their countdown, while it runs.
    /// It stays on a player who has won by it.
    #[serde(default)]
    pub wins_at: Option<u64>,
    #[serde(default)]
    pub classic: ClassicClocks,
    /// The trade roads the player's caravans have opened: pairs of trade
    /// posts (the lower id first, sorted) that a caravan has walked between.
    /// Roads are laid between them (`RoadInputs::with_trade_roads`).
    #[serde(default)]
    pub trade_roads: Vec<(EntityId, EntityId)>,
    /// The empire and leader the player leads, whose bonuses count in
    /// their modifiers (`sim::Modifiers`); `None` for one who leads none.
    #[serde(default)]
    pub ruler: Option<crate::empires::Ruler>,
    /// The rare resources the player holds: those with a merchant of
    /// theirs camped at one of their sites, sorted. Their bonuses count in
    /// the player's modifiers.
    #[serde(default)]
    pub rares: Vec<crate::rares::Rare>,
    /// Everything the player has taken as loot this match (bringing down
    /// their rivals' buildings: [`crate::loot`]), as it reached their stores.
    #[serde(default)]
    pub looted: ResourceBundle,
    /// The goals the player has reached ([`crate::goals`]), by id, in the
    /// order reached.
    #[serde(default)]
    pub goals: Vec<String>,
    /// They gave the match up ([`crate::GameCommand::Resign`]): their
    /// status is `Defeated`, by their own hand.
    #[serde(default)]
    pub resigned: bool,
}

impl PlayerSnapshot {
    /// In a Classic match, how this player won. Never infer it from what
    /// they own after taking over the defeated players' empires.
    pub fn classic_win(&self) -> Option<crate::VictoryCondition> {
        use crate::VictoryCondition;
        (self.status == PlayerStatus::Won).then(|| {
            if self.classic.land.ends().is_some() {
                VictoryCondition::Territory
            } else if self.classic.wonders.ends().is_some() {
                VictoryCondition::Wonders
            } else {
                VictoryCondition::Capital
            }
        })
    }

    /// How many `unit_type` the player has ordered.
    pub fn ordered(&self, unit_type: UnitType) -> u32 {
        self.ordered
            .iter()
            .find(|(kind, _)| *kind == unit_type)
            .map_or(0, |(_, count)| *count)
    }
}

/// A walkable landmark. Until a player sees the empty site they can
/// still remember the cache, even if another player has taken it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ruin {
    pub tile: (i32, i32),
    pub pickup: Option<Pickup>,
}

/// What actually fit into storage. The low eight bits of `witnesses`
/// correspond to seats 1 through 8, including anyone who came by later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pickup {
    /// Neutral when an unseen site was cleared by a foundation.
    pub player: PlayerId,
    pub tick: u64,
    pub food: u32,
    pub wood: u32,
    pub witnesses: u8,
}

impl Ruin {
    pub const SUPPLIES: ResourceBundle = ResourceBundle {
        food: 25,
        wood: 25,
        ..ResourceBundle::ZERO
    };

    pub fn at(&self) -> (f32, f32) {
        (self.tile.0 as f32, self.tile.1 as f32)
    }

    /// A cache keeps the same space as a rare resource site while it
    /// stands. Seeing it looted frees that land for the player.
    pub fn ground(&self, viewer: PlayerId) -> Option<crate::Occupant> {
        let (x, z) = self.at();
        (!self.known_empty(viewer)).then_some(crate::Occupant {
            x,
            z,
            size: crate::SITE_SIZE,
            kind: crate::OccupantKind::Ruin,
            owner: None,
            claimed: false,
        })
    }

    /// Only the player who searched the ruins sees a reward.
    pub fn collected_since(&self, player: PlayerId, tick: u64) -> Option<Pickup> {
        self.pickup
            .filter(|p| !p.player.is_neutral() && p.player == player && p.tick > tick)
    }

    pub fn known_empty(&self, viewer: PlayerId) -> bool {
        self.pickup
            .is_some_and(|p| p.witnesses & Self::seat(viewer) != 0)
    }

    pub fn seat(player: PlayerId) -> u8 {
        1u8.checked_shl(u32::from(player.0.wrapping_sub(1)))
            .unwrap_or(0)
    }
}

/// Complete snapshot of the world state
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldSnapshot {
    pub tick: u64,
    pub entities: Vec<EntitySnapshot>,
    pub players: Vec<PlayerSnapshot>,
    /// Hash of authoritative sim state that renderers do not need and the
    /// fields above do not carry: move targets, citizen tasks,
    /// cooldowns, RNG state, the id counter, and tech modifiers.
    ///
    /// Folded into [`WorldSnapshot::compute_hash`] so a divergence in hidden
    /// state fails a checkpoint on the tick it happens.
    #[serde(default)]
    pub sim_digest: u64,
    /// The market's prices, the same for every player.
    #[serde(default)]
    pub market: crate::market::MarketPrices,
    #[serde(default)]
    pub missiles: crate::Missiles,
    /// The units with orders waiting (`GameCommand::Queue`), in id order.
    /// Apart from the units themselves, which change every tick they walk
    /// and travel whole each time.
    #[serde(default)]
    pub waiting: Vec<crate::WaitingOrders>,
    /// In placement order, including those already visited.
    #[serde(default)]
    pub ruins: Vec<Ruin>,
    /// Only shots fired this tick, in ship order, surface gun first.
    #[serde(default)]
    pub naval_fire: Vec<NavalShot>,
}

impl WorldSnapshot {
    pub fn new(tick: u64) -> Self {
        Self {
            tick,
            entities: Vec::new(),
            players: Vec::new(),
            sim_digest: 0,
            market: crate::market::MarketPrices::default(),
            missiles: crate::Missiles::default(),
            waiting: Vec::new(),
            ruins: Vec::new(),
            naval_fire: Vec::new(),
        }
    }

    /// The last strike ends the match even if every player resigned in flight.
    pub fn drawn(&self) -> bool {
        self.missiles
            .final_impact(self.players.len())
            .is_some_and(|impact| impact <= self.tick)
            || self.players.iter().any(|p| p.status == PlayerStatus::Draw)
    }

    pub fn launches_left(&self) -> usize {
        self.missiles.remaining(self.players.len())
    }

    /// The orders `unit` has waiting, the next one first.
    pub fn waiting_for(&self, unit: EntityId) -> &[crate::UnitOrder] {
        self.waiting
            .binary_search_by_key(&unit, |waiting| waiting.unit)
            .map_or(&[], |at| &self.waiting[at].orders)
    }

    /// Compute a deterministic hash of this snapshot for replay validation.
    ///
    /// Covers every field, plus [`Self::sim_digest`]. Floats are hashed by
    /// exact bit pattern. When a field is added to a snapshot type, add it here.
    pub fn compute_hash(&self) -> u64 {
        let mut h = StateHasher::new();

        h.u64(self.tick);
        self.market.hash_into(&mut h);
        self.missiles.hash_into(&mut h);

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
            h.option(entity.citizen.as_ref(), |h, citizen| {
                h.u8(citizen.activity as u8);
                h.option(citizen.building, |h, building| h.u64(building.0));
                h.option(citizen.facing, |h, [x, z]| {
                    h.f32(x);
                    h.f32(z);
                });
            });
            h.option(entity.production_queue.as_ref(), |h, queue| {
                h.len(queue.items.len());
                for item in &queue.items {
                    match &item.kind {
                        QueueKind::Unit(unit) => {
                            h.u8(0);
                            h.u8(*unit as u8);
                        }
                        QueueKind::Research(id) => {
                            h.u8(1);
                            h.str(id);
                        }
                    }
                    h.u32(item.ticks_remaining);
                    h.u32(item.total_ticks);
                }
                h.option(queue.rally, |h, rally| match rally {
                    RallyPoint::Ground { x, z } => {
                        h.u8(0);
                        h.f32(x);
                        h.f32(z);
                    }
                    RallyPoint::Building(id) => {
                        h.u8(1);
                        h.u64(id.0);
                    }
                });
            });
            h.option(entity.construction, |h, progress| h.f32(progress));
            h.option(entity.workplace.as_ref(), |h, workplace| {
                h.u8(workplace.resource as u8);
                h.u32(workplace.workers);
                h.u32(workplace.slots);
                h.u32(workplace.city_boost);
                h.len(workplace.nodes.len());
                for node in &workplace.nodes {
                    h.u64(node.0);
                }
            });
            h.option(entity.fishing, |h, fishing| {
                h.u64(fishing.node.0);
                h.u8(fishing.casting as u8);
            });
            h.option(entity.inside, |h, building| h.u64(building.0));
            h.bool(entity.exploring);
            h.option(entity.combat, |h, combat| {
                h.u64(combat.target.0);
                h.u32(combat.strikes);
                h.bool(combat.in_range);
            });
            h.option(entity.assimilating, |h, ticks| h.u32(ticks));
            h.option(entity.trade, |h, trade| {
                h.u64(trade.home.0);
                h.u64(trade.away.0);
                h.bool(trade.heading_away);
            });
            h.option(entity.facing, |h, [x, z]| {
                h.f32(x);
                h.f32(z);
            });
            h.option(entity.vocation, |h, unit| h.u8(unit as u8));
            h.option(entity.standing, |h, standing| {
                h.u8(standing.stance as u8);
                h.option(standing.patrol, |h, ends| {
                    for [x, z] in ends {
                        h.f32(x);
                        h.f32(z);
                    }
                });
            });
            h.option(entity.merchant, |h, merchant| {
                h.u64(merchant.site.0);
                h.bool(merchant.deployed);
            });
            h.len(entity.gate_upgrades.len());
            for upgrade in &entity.gate_upgrades {
                h.u8(*upgrade as u8);
            }
            h.option(entity.air, |h, air| air.hash_into(h));
            h.option(entity.air_base, |h, base| base.hash_into(h));
        }

        h.len(self.players.len());
        for player in &self.players {
            h.u8(player.id.0);
            for resource in crate::ResourceType::ALL {
                h.u32(player.resources.get(resource));
            }
            h.u32(player.population);
            h.u32(player.population_cap);
            h.str(&player.current_age.0);
            h.len(player.researched_techs.len());
            for tech in &player.researched_techs {
                h.str(tech);
            }
            for bundle in [player.storage, player.income] {
                for resource in crate::ResourceType::ALL {
                    h.u32(bundle.get(resource));
                }
            }
            h.len(player.ordered.len());
            for (unit, count) in &player.ordered {
                h.u8(*unit as u8);
                h.u32(*count);
            }
            h.u8(player.status as u8);
            h.option(player.capital, |h, capital| h.u64(capital.0));
            h.u32(player.land_share);
            h.u32(player.settled_share);
            h.option(player.wins_at, |h, tick| h.u64(tick));
            // Preserve replay checkpoints for matches without these races.
            if player.classic != ClassicClocks::default() {
                h.u8(0xC1);
                player.classic.land.hash_into(&mut h);
                player.classic.wonders.hash_into(&mut h);
            }
            h.len(player.trade_roads.len());
            for (a, b) in &player.trade_roads {
                h.u64(a.0);
                h.u64(b.0);
            }
            h.option(player.ruler.as_ref(), |h, ruler| {
                h.str(&ruler.empire.0);
                h.str(&ruler.leader.0);
            });
            h.len(player.rares.len());
            for rare in &player.rares {
                h.u8(*rare as u8);
            }
            for resource in crate::ResourceType::ALL {
                h.u32(player.looted.get(resource));
            }
            h.len(player.goals.len());
            for goal in &player.goals {
                h.str(goal);
            }
            h.u8(u8::from(player.resigned));
        }

        h.u64(self.sim_digest);

        // Nothing waiting adds nothing.
        if !self.waiting.is_empty() {
            h.u8(0xB3);
            h.len(self.waiting.len());
            for unit in &self.waiting {
                h.u64(unit.unit.0);
                h.len(unit.orders.len());
                for order in &unit.orders {
                    order.hash_into(&mut h);
                }
            }
        }

        // A tutorial or a match from before caches keeps the old hash.
        if !self.ruins.is_empty() {
            h.u8(0xB4);
            h.len(self.ruins.len());
            for ruin in &self.ruins {
                h.i32(ruin.tile.0);
                h.i32(ruin.tile.1);
                h.option(ruin.pickup, |h, p| {
                    h.u8(p.player.0);
                    h.u64(p.tick);
                    h.u32(p.food);
                    h.u32(p.wood);
                    h.u8(p.witnesses);
                });
            }
        }

        // Preserve checkpoints for every tick without dual-battery fire.
        if !self.naval_fire.is_empty() {
            h.u8(0xB5);
            h.len(self.naval_fire.len());
            for shot in &self.naval_fire {
                h.u64(shot.ship.0);
                h.u64(shot.target.0);
                h.bool(shot.flak);
            }
        }

        h.finish()
    }
}
