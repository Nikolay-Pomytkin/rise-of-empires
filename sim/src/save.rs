//! A match's whole state, to keep in a file and carry on from.
//!
//! What follows from how the match was set up is made again, not kept: the
//! map, the resource nodes and rare sites on it, the definitions and each
//! opponent's temperament all come from the seed and the setup, as when the
//! match began ([`SimRuntime::start_match`]), and each opponent's style from
//! who the save says they lead. Everything else is kept: every
//! unit and building with all its components, the players, the market, the
//! commands waiting, what everyone has seen and where each opponent's mind
//! is. What the sim works out afresh every tick (modifiers, borders, roads,
//! obstacles) is worked out again.
//!
//! A restored match runs on exactly as the one saved would have, tick for
//! tick: `tests/save.rs` compares the two. So whatever decides the future
//! has to be here. A new component goes in the list under [`SavedEntity`]
//! (a test fails while one is in neither that list nor [`PLACED`]), and a
//! resource that keeps something from one tick to the next in
//! [`SavedMatch`].

use std::any::TypeId;

use bevy_ecs::change_detection::Tick;
use bevy_ecs::prelude::*;
use bevy_ecs::world::{EntityRef, EntityWorldMut};
use serde::{Deserialize, Serialize};
use shared::{
    BuildingType, EntityId, MarketPrices, PlayerId, SkirmishSetup, StampedCommand, StateHasher,
};

use crate::components::*;
use crate::conquest::encounter::Encounter;
use crate::systems::{AiPlayers, Exploration, PathWork, SavedOpponent, SavedSeen};
use crate::world::{MapNodes, MapRares, PlayerState, Setup};
use crate::{CommandBuffer, EntityIdGenerator, SimRng, SimRuntime, SimWorld, TickConfig};
use crate::{TickScheduler, WorldMap};

/// When the two systems that act on a change last looked: citizens whose
/// task changed are sent walking ([`crate::systems::dispatch_citizens`]) and
/// units whose destination changed get a path
/// ([`crate::systems::pathfinding_system`]). A change made later in a tick
/// than they ran waits for the next tick, so it is part of the match's
/// state, and a saved match keeps it for each unit
/// ([`SavedEntity::new_task`], [`SavedEntity::new_target`]).
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct Noticed {
    pub(crate) tasks: Option<Tick>,
    pub(crate) targets: Option<Tick>,
}

/// Whether a change made at `changed` is one a system that last looked at
/// `looked` has yet to see. One that has never looked has everything to see.
fn unseen(changed: Tick, looked: Option<Tick>, now: Tick) -> bool {
    looked.is_none_or(|looked| changed.is_newer_than(looked, now))
}

fn is_false(flag: &bool) -> bool {
    !flag
}

/// The per-gate newtype written by older versions. New games save upgrades
/// only in `PlayerState`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GateUpgrades(pub Vec<shared::GateUpgrade>);

macro_rules! saved_entity {
    ($($field:ident: $component:ty,)*) => {
        /// One unit or building of a saved match: its id and every
        /// component it has.
        #[derive(Clone, Debug, Default, Serialize, Deserialize)]
        #[serde(default)]
        pub struct SavedEntity {
            pub id: u64,
            #[serde(skip_serializing_if = "Option::is_none")]
            pub gate_upgrades: Option<GateUpgrades>,
            $(
                #[serde(skip_serializing_if = "Option::is_none")]
                pub $field: Option<$component>,
            )*
            /// Its task changed after citizens were last sent walking
            /// ([`Noticed`]).
            #[serde(skip_serializing_if = "is_false")]
            pub new_task: bool,
            /// Its destination changed after paths were last planned.
            #[serde(skip_serializing_if = "is_false")]
            pub new_target: bool,
        }

        impl SavedEntity {
            fn of(entity: EntityRef, id: EntityId, noticed: Noticed, now: Tick) -> Self {
                Self {
                    id: id.0,
                    gate_upgrades: None,
                    $($field: entity.get::<$component>().cloned(),)*
                    new_task: entity
                        .get_ref::<CitizenTask>()
                        .is_some_and(|task| unseen(task.last_changed(), noticed.tasks, now)),
                    new_target: entity
                        .get_ref::<MoveTarget>()
                        .is_some_and(|target| unseen(target.last_changed(), noticed.targets, now)),
                }
            }

            fn insert_into(self, entity: &mut EntityWorldMut) {
                $(
                    if let Some(component) = self.$field {
                        entity.insert(component);
                    }
                )*
            }
        }

        /// The components a saved entity keeps.
        fn kept() -> Vec<TypeId> {
            vec![$(TypeId::of::<$component>(),)*]
        }
    };
}

saved_entity! {
    position: SimPosition,
    owner: Owner,
    health: Health,
    combat_stats: CombatStats,
    unit: Unit,
    citizen: Citizen,
    mobility: Mobility,
    fisher: Fisher,
    merchant: Merchant,
    inside: Inside,
    facing: Facing,
    garrisoning: Garrisoning,
    vocation: Vocation,
    attrition_immune: AttritionImmune,
    explorer: Explorer,
    trader: Trader,
    building: Building,
    under_construction: UnderConstruction,
    workplace: Workplace,
    town_center: TownCenter,
    arms_city: ArmsCity,
    barracks: Barracks,
    wonder: Wonder,
    levy: Levy,
    researcher: Researcher,
    queue: ProductionQueue,
    spawn_point: SpawnPoint,
    combatant: Combatant,
    last_hit: LastHit,
    assimilating: Assimilating,
    tower: Tower,
    velocity: Velocity,
    move_target: MoveTarget,
    path: Path,
    repath: Repath,
    path_due: PathDue,
    unreached: Unreached,
    selected: Selected,
    task: CitizenTask,
    idle: IdleTicks,
    rallying: Rallying,
    orders: OrderQueue,
    squadron: Squadron,
    airborne: Airborne,
    air_base: AirBase,
}

/// The components that mark what is placed on the map when the match
/// starts and never changes (resource nodes, rare sites): an entity with
/// one is made again from the seed, not saved. [`SimEntity`] is a saved
/// entity's `id`.
fn placed() -> Vec<TypeId> {
    vec![
        TypeId::of::<ResourceNode>(),
        TypeId::of::<RareSite>(),
        TypeId::of::<SimEntity>(),
    ]
}

/// Every component the sim knows what to do with when saving: kept, or
/// made again. A test checks no entity in a match has any other.
pub fn accounted_for() -> Vec<TypeId> {
    let mut all = kept();
    all.extend(placed());
    all
}

/// A match's whole state ([module docs](self)).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedMatch {
    pub tick_rate: u32,
    /// The match's seed and setup: the map, what is placed on it and the
    /// opponents' temperaments are made again from them.
    pub seed: u64,
    pub setup: SkirmishSetup,
    /// What the map and everything placed on it came to. A version of the
    /// game that makes them differently can't carry this match on.
    pub world: u64,
    pub tick: u64,
    /// The last entity id given out.
    pub next_id: u64,
    pub players: Vec<PlayerState>,
    pub market: MarketPrices,
    #[serde(default)]
    pub missiles: shared::Missiles,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub naval_fire: Vec<shared::NavalShot>,
    /// Commands waiting for their tick, the next sequence number, and how
    /// many came too late.
    pub commands: Vec<StampedCommand>,
    pub command_sequence: u64,
    pub dropped_late: u64,
    pub seen: SavedSeen,
    /// Older matches had no caches. Do not introduce any under a town.
    #[serde(default)]
    pub ruins: Vec<shared::Ruin>,
    pub opponents: Vec<SavedOpponent>,
    /// How much path searching each player's units are behind by
    /// ([`PathWork`]). A match saved before there was such a thing has none.
    #[serde(default)]
    pub path_work: Vec<(PlayerId, u32)>,
    /// Every unit and building, in id order.
    pub entities: Vec<SavedEntity>,
    /// Campaign battles alone have a strategic identity, objective and age cap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encounter: Option<Encounter>,
}

/// Why a saved match can't be carried on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RestoreError {
    /// This version of the game makes another map from the seed, or places
    /// other things on it: the match was saved by a different version.
    OtherWorld,
    /// The save doesn't hold together (what, for the log).
    Damaged(String),
}

impl std::fmt::Display for RestoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OtherWorld => write!(
                f,
                "the map this version of the game makes is not the one the match was saved on"
            ),
            Self::Damaged(what) => write!(f, "the saved match is damaged: {what}"),
        }
    }
}

impl std::error::Error for RestoreError {}

/// What the map and everything placed on it come to.
fn world_digest(world: &World) -> u64 {
    let mut h = StateHasher::new();
    h.u64(world.resource::<WorldMap>().0.digest());
    h.u64(world.resource::<MapNodes>().digest());
    h.u64(world.resource::<MapRares>().digest());
    h.finish()
}

/// An older city can grow in place only if the extra half tile on each
/// side is free. Never silently move or destroy a neighbouring building,
/// or let the server and presentation disagree on the city's walls.
fn upgrade_city(
    world: &World,
    saved: &SavedMatch,
    city: &mut SavedEntity,
) -> Result<(), RestoreError> {
    let Some(building) = city
        .building
        .as_mut()
        .filter(|b| b.building_type == BuildingType::TownCenter)
    else {
        return Ok(());
    };
    let defs = &world.resource::<crate::GameData>().building_defs;
    let size = defs
        .for_type(BuildingType::TownCenter)
        .expect("city definition")
        .footprint;
    if building.footprint == size {
        return Ok(());
    }
    let pos = city
        .position
        .as_ref()
        .ok_or_else(|| RestoreError::Damaged("city without a position".to_owned()))?;
    let map = &world.resource::<WorldMap>().0;
    let overlaps = |x, z, side| shared::squares_overlap(pos.x, pos.z, size, x, z, side);
    if shared::footprint_tiles(size, pos.x, pos.z).any(|(x, z)| !map.is_land(x as f32, z as f32))
        || saved
            .entities
            .iter()
            .filter(|other| other.id != city.id)
            .any(|other| {
                let (Some(b), Some(at)) = (&other.building, &other.position) else {
                    return false;
                };
                overlaps(
                    at.x,
                    at.z,
                    if b.building_type == BuildingType::TownCenter {
                        size
                    } else {
                        b.footprint
                    },
                )
            })
        || world.resource::<MapNodes>().all().iter().any(|node| {
            overlaps(
                node.position[0],
                node.position[2],
                node.resource.footprint(),
            )
        })
        || world
            .resource::<MapRares>()
            .all()
            .iter()
            .any(|site| overlaps(site.position[0], site.position[2], shared::SITE_SIZE))
    {
        return Err(RestoreError::OtherWorld);
    }
    building.footprint = size;
    if city.spawn_point.is_some() {
        city.spawn_point = Some(SpawnPoint::in_front(size));
    }
    Ok(())
}

/// The units and buildings: everything with an id that isn't placed with
/// the map.
type Dynamic = (With<SimEntity>, Without<ResourceNode>, Without<RareSite>);

impl SimRuntime {
    /// The match's whole state, as of the last tick. `None` for a world
    /// that wasn't started with [`Self::start_match`] (or restored): there
    /// is no setup to make it again from.
    pub fn save(&mut self) -> Option<SavedMatch> {
        let world = self.app.world_mut();
        let setup = world.get_resource::<Setup>()?.0.clone();
        let noticed = *world.resource::<Noticed>();
        let now = world.change_tick();

        let mut query = world.query_filtered::<EntityRef, Dynamic>();
        let mut entities: Vec<SavedEntity> = query
            .iter(world)
            .filter_map(|entity| {
                let id = entity.get::<SimEntity>()?.id;
                Some(SavedEntity::of(entity, id, noticed, now))
            })
            .collect();
        entities.sort_by_key(|entity| entity.id);

        let sim_world = world.resource::<SimWorld>();
        let (commands, command_sequence, dropped_late) = world.resource::<CommandBuffer>().saved();
        Some(SavedMatch {
            tick_rate: world.resource::<TickConfig>().tick_rate,
            seed: world.resource::<SimRng>().seed(),
            setup,
            world: world_digest(world),
            tick: world.resource::<TickScheduler>().tick(),
            next_id: world.resource::<EntityIdGenerator>().current_id(),
            players: sim_world.players.values().cloned().collect(),
            market: sim_world.market,
            missiles: sim_world.missiles.clone(),
            naval_fire: sim_world.naval_fire.clone(),
            commands,
            command_sequence,
            dropped_late,
            seen: world.resource::<Exploration>().saved(),
            ruins: world.resource::<crate::Ruins>().0.clone(),
            opponents: world.resource::<AiPlayers>().saved(),
            path_work: world.resource::<PathWork>().saved(),
            entities,
            encounter: world.get_resource::<Encounter>().cloned(),
        })
    }

    /// A match carried on from `saved`: it runs on exactly as the one
    /// saved would have.
    pub fn restore(saved: &SavedMatch) -> Result<Self, RestoreError> {
        let damaged = |what: &str| RestoreError::Damaged(what.to_owned());
        saved
            .setup
            .rules
            .validate(saved.setup.victory)
            .map_err(damaged)?;
        if saved.tick_rate == 0 {
            return Err(damaged("no tick rate"));
        }
        // The map, what is placed on it, the players and the opponents, as
        // the match began. Who leads whom is the save's to say, whatever
        // this version of the game would deal: the opponents play in the
        // style of whom they lead.
        let led = |id: u8| saved.players.iter().find(|player| player.id.0 == id);
        let led = (1..=saved.setup.player_count()).map(|id| led(id)?.ruler.clone());
        let (mut runtime, _) = Self::begin(
            saved.tick_rate,
            saved.seed,
            &saved.setup,
            Some(led.collect()),
        );
        let world = runtime.app.world_mut();
        if world_digest(world) != saved.world {
            return Err(RestoreError::OtherWorld);
        }
        if let Some(encounter) = &saved.encounter {
            encounter
                .validate_save(saved, world.resource::<crate::GameData>())
                .map_err(RestoreError::Damaged)?;
            world.insert_resource(encounter.clone());
        }

        let mut ruins = world.resource_mut::<crate::Ruins>();
        if !saved.ruins.is_empty()
            && !ruins
                .0
                .iter()
                .map(|r| r.tile)
                .eq(saved.ruins.iter().map(|r| r.tile))
        {
            return Err(RestoreError::OtherWorld);
        }
        ruins.0.clone_from(&saved.ruins);

        // Neither a queued level nor another building's upgrade can unlock
        // a project. Each project may appear only once across all Libraries.
        let tree = &world.resource::<crate::GameData>().tech_tree;
        let mut projects = std::collections::BTreeSet::new();
        for player in &saved.players {
            for id in &player.researched_techs {
                if let Some(project) = tree.get_tech(id).and_then(crate::TechDef::project) {
                    if !tree.projects_unlocked(&player.current_age.0, &player.researched_techs)
                        || !projects.insert((player.id, project))
                    {
                        return Err(damaged("invalid completed Library project"));
                    }
                }
            }
        }
        for entity in &saved.entities {
            for item in entity.queue.iter().flat_map(|q| &q.items) {
                let shared::QueueKind::Research(id) = &item.kind else {
                    continue;
                };
                let Some(project) = tree.get_tech(id).and_then(crate::TechDef::project) else {
                    continue;
                };
                let owner = entity.owner.as_ref().map(|o| o.player_id);
                let Some(player) = saved.players.iter().find(|p| Some(p.id) == owner) else {
                    return Err(damaged("Library project without an owner"));
                };
                if entity
                    .building
                    .as_ref()
                    .is_none_or(|b| b.building_type != BuildingType::Library)
                    || entity.under_construction.is_some()
                    || entity.assimilating.is_some()
                    || !tree.can_research(id, &player.current_age.0, &player.researched_techs)
                    || !projects.insert((player.id, project))
                {
                    return Err(damaged("invalid queued Library project"));
                }
            }
        }

        // Ids are counted up from 1, and what stands where is kept by 32
        // bits of them (`Obstacles`). No match gets anywhere near that many.
        let no_id = saved.entities.iter().any(|entity| entity.id == 0);
        if no_id || saved.next_id > u64::from(u32::MAX / 2) {
            return Err(damaged("an id no match comes to"));
        }

        // Out with the units and buildings it began with, and in with the
        // saved ones.
        let mut began = world.query_filtered::<(Entity, &SimEntity), Dynamic>();
        let gone: Vec<(Entity, EntityId)> = began
            .iter(world)
            .map(|(entity, sim)| (entity, sim.id))
            .collect();
        for (entity, id) in gone {
            world.despawn(entity);
            world.resource_mut::<SimWorld>().unregister_entity(id);
        }
        // A change every system has seen: one made longer ago than change
        // detection looks back, which even a system on its first run takes
        // for old. Whatever is spawned now is new to them all.
        let now = world.change_tick();
        let long_ago = Tick::new(now.get().wrapping_sub(Tick::MAX.get()));
        for saved_entity in &saved.entities {
            let id = EntityId::new(saved_entity.id);
            if saved_entity.id > saved.next_id
                || world.resource::<SimWorld>().get_bevy_entity(id).is_some()
            {
                return Err(damaged("two things with one id"));
            }
            let (new_task, new_target) = (saved_entity.new_task, saved_entity.new_target);
            let mut restored = saved_entity.clone();
            upgrade_city(world, saved, &mut restored)?;
            // Older saves cached five slots even at unit trainers. Keep
            // the current order, waiting items and rally point intact.
            if let (Some(building), Some(queue)) = (&restored.building, &mut restored.queue) {
                let defs = &world.resource::<crate::GameData>().building_defs;
                if let Some(def) = defs.for_type(building.building_type) {
                    if let Some(capacity) = def.queue_capacity() {
                        queue.max_size = capacity;
                    }
                    // Cities in older saves could train citizens but lacked
                    // the marker needed to accept city improvements.
                    restored.researcher = def.researches.then_some(Researcher);
                }
            }
            // Base speed is cached in saves. Use the current tier's value
            // so existing units travel at the same pace as new recruits.
            if let (Some(unit), Some(owner)) = (&mut restored.unit, &restored.owner) {
                let defs = &world.resource::<crate::GameData>().unit_defs;
                if let Some(def) = defs.for_player(owner.player_id, unit.unit_type, unit.tier) {
                    unit.move_speed = def.speed;
                    // Older saves have this line's ordinary combat numbers.
                    // Orders already paid for keep their actual cost and time.
                    if let Some(hp) = restored.health.as_mut().filter(|_| def.signature.is_some()) {
                        crate::systems::apply_tier(unit, hp, restored.combat_stats.as_mut(), def);
                    }
                }
            }
            let mut entity = world.spawn(SimEntity::new(id));
            restored.insert_into(&mut entity);
            // Gates from before the first upgrade system lacked a tower.
            if entity
                .get::<Building>()
                .is_some_and(|building| building.building_type == BuildingType::Gate)
                && entity.get::<Tower>().is_none()
            {
                entity.insert(Tower::default());
            }
            if !new_task {
                if let Some(mut task) = entity.get_mut::<CitizenTask>() {
                    task.set_last_changed(long_ago);
                }
            }
            if !new_target {
                if let Some(mut target) = entity.get_mut::<MoveTarget>() {
                    target.set_last_changed(long_ago);
                }
            }
            let entity = entity.id();
            world.resource_mut::<SimWorld>().register_entity(id, entity);
        }
        // Saved again before its first tick, the match gives the same
        // answer: what was spawned just now is newer than this, the rest
        // older.
        let just_before = Some(Tick::new(now.get().wrapping_sub(1)));
        *world.resource_mut::<Noticed>() = Noticed {
            tasks: just_before,
            targets: just_before,
        };

        world.resource_mut::<TickScheduler>().current_tick = saved.tick;
        world
            .resource_mut::<EntityIdGenerator>()
            .set_id(saved.next_id);
        {
            let mut sim_world = world.resource_mut::<SimWorld>();
            if saved.players.len() != sim_world.players.len()
                || saved
                    .players
                    .iter()
                    .any(|player| !sim_world.players.contains_key(&player.id.0))
            {
                return Err(damaged("other players than the match has"));
            }
            for player in &saved.players {
                sim_world.players.insert(player.id.0, player.clone());
            }
            // Older saves can have different levels on different gates.
            // Keep the best complete ladder for each owner, never sum costs.
            for gate in &saved.entities {
                let (Some(old), Some(owner), Some(building)) =
                    (&gate.gate_upgrades, &gate.owner, &gate.building)
                else {
                    continue;
                };
                if building.building_type == BuildingType::Gate {
                    if let Some(player) = sim_world.get_player_mut(owner.player_id) {
                        if old.0.len() > player.gate_upgrades.len() {
                            player.gate_upgrades.clone_from(&old.0);
                        }
                    }
                }
            }
            sim_world.market = saved.market;
            sim_world.missiles = saved.missiles.clone();
            sim_world.naval_fire.clone_from(&saved.naval_fire);
        }
        world.resource_mut::<CommandBuffer>().restore(
            saved.commands.clone(),
            saved.command_sequence,
            saved.dropped_late,
        );
        let half = world.resource::<WorldMap>().0.half();
        let seen = Exploration::restored(&saved.seen)
            .filter(|_| saved.seen.half == half)
            .ok_or_else(|| damaged("what was seen is of another map"))?;
        *world.resource_mut::<Exploration>() = seen;
        if !world.resource_mut::<AiPlayers>().restore(&saved.opponents) {
            return Err(damaged("other opponents than the match has"));
        }
        *world.resource_mut::<PathWork>() = PathWork::restored(&saved.path_work);

        // Borders, roads and modifiers as they now stand, and a snapshot to
        // show.
        runtime.compute_borders();
        runtime.capture_snapshot();
        Ok(runtime)
    }
}
