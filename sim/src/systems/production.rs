//! Production system
//!
//! Handles unit production from buildings.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use shared::{
    AgeId, BuildingDef, BuildingType, Domain, EntityId, PlayerId, QueueKind, RallyPoint, UnitType,
};

use crate::{
    components::*,
    data::{GameData, PlayerModifiers, TechEffect, UnitDef},
    world::{EntityIdGenerator, PlayerState, SimWorld, WorldMap},
};

/// How far, in tiles, a finished unit may be moved to find dry land.
const SPAWN_SEARCH_RINGS: i32 = 8;

/// Research is its player's, not the building's it waits in: a finished,
/// settled building with nothing to do takes the first research waiting
/// behind something else in another of its owner's buildings of the same
/// kind, so two libraries always research two things while two are queued.
/// (A new order already goes to the shortest queue: `research` in
/// `command_processor.rs`.) What is under way stays where it is. Among
/// several with research waiting, it comes from the longest queue, the
/// lowest id on a tie. Runs right before `production_system`, which then
/// works on it this same tick.
#[allow(clippy::type_complexity)]
pub fn research_sharing_system(
    mut buildings: Query<
        (Entity, &SimEntity, &Owner, &Building, &mut ProductionQueue),
        (
            With<Researcher>,
            Without<UnderConstruction>,
            Without<Assimilating>,
        ),
    >,
) {
    /// A building's queue, as far as sharing goes.
    struct Seat {
        id: EntityId,
        entity: Entity,
        queued: usize,
        /// Where the first research behind the item under way is.
        waiting: Option<usize>,
    }
    let seat = |id: EntityId, entity: Entity, queue: &ProductionQueue| Seat {
        id,
        entity,
        queued: queue.items.len(),
        waiting: waiting_research(queue),
    };

    // Each player's buildings of each kind, in id order.
    let mut kinds: BTreeMap<(PlayerId, BuildingType), Vec<Seat>> = BTreeMap::new();
    for (entity, sim_entity, owner, building, queue) in buildings.iter() {
        kinds
            .entry((owner.player_id, building.building_type))
            .or_default()
            .push(seat(sim_entity.id, entity, queue));
    }
    for seats in kinds.values_mut() {
        seats.sort_by_key(|seat| seat.id);
        while let Some(idle) = seats.iter().position(|seat| seat.queued == 0) {
            let from = seats
                .iter()
                .enumerate()
                .filter(|(_, seat)| seat.waiting.is_some())
                .max_by_key(|(_, seat)| (seat.queued, std::cmp::Reverse(seat.id)))
                .map(|(index, _)| index);
            let Some(from) = from else {
                break;
            };
            let Some(index) = seats[from].waiting else {
                break;
            };
            let Ok((.., mut queue)) = buildings.get_mut(seats[from].entity) else {
                break;
            };
            let item = queue.items.remove(index);
            seats[from] = seat(seats[from].id, seats[from].entity, &queue);
            let Ok((.., mut queue)) = buildings.get_mut(seats[idle].entity) else {
                break;
            };
            queue.items.push(item);
            seats[idle] = seat(seats[idle].id, seats[idle].entity, &queue);
        }
    }
}

/// Where in `queue` the first research is that waits behind the item under
/// way, if any does.
fn waiting_research(queue: &ProductionQueue) -> Option<usize> {
    queue
        .items
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, item)| matches!(item.kind, QueueKind::Research(_)))
        .map(|(index, _)| index)
}

/// Production system: advances training and research queues in finished
/// buildings, spawns trained units and applies finished research.
#[allow(clippy::type_complexity)]
pub fn production_system(
    rules: Res<crate::CustomRules>,
    mut commands: Commands,
    mut sim_world: ResMut<SimWorld>,
    mut id_gen: ResMut<EntityIdGenerator>,
    mut modifiers: ResMut<PlayerModifiers>,
    game_data: Res<GameData>,
    map: Res<WorldMap>,
    mut buildings: Query<
        (
            &SimEntity,
            &Owner,
            &SimPosition,
            &Building,
            &mut ProductionQueue,
            Option<&SpawnPoint>,
        ),
        Without<UnderConstruction>,
    >,
    inside: Query<&Inside>,
    squadrons: Query<&Squadron>,
    caravan_room: super::CaravanRoom,
    mut levies: Query<
        (&SimEntity, &Owner, &SimPosition, &Building, &mut Levy),
        (Without<UnderConstruction>, Without<Assimilating>),
    >,
) {
    // (building, owner, unit, x, z, rally, the building it goes inside)
    type Spawn = (
        EntityId,
        PlayerId,
        UnitType,
        f32,
        f32,
        Option<RallyPoint>,
        Option<EntityId>,
    );
    let mut spawns: Vec<Spawn> = Vec::new();
    let mut caravans = Vec::new();
    let mut research: Vec<(EntityId, PlayerId, String)> = Vec::new();

    for (sim_entity, owner, pos, building, mut queue, spawn_point) in buildings.iter_mut() {
        let player = owner.player_id;
        let bonus = modifiers.get(player).production_speed_bonus.max(0) as u32;
        let completed = queue.current_mut().is_some_and(|item| {
            let bonus = if matches!(item.kind, QueueKind::Unit(_)) {
                bonus
            } else {
                0
            };
            item.advance(bonus)
        });
        if !completed {
            continue;
        }

        let item = queue.items.remove(0);
        match item.kind {
            QueueKind::Research(id) => research.push((sim_entity.id, player, id)),
            QueueKind::Unit(unit_type) => {
                let def = game_data.unit_defs.for_type(unit_type);
                // A unit that works inside the building that trains it (a
                // scholar) goes straight in, while there is room.
                let works_inside = game_data
                    .building_defs
                    .for_type(building.building_type)
                    .and_then(|b| b.work)
                    .filter(|work| work.workers == unit_type);
                if let Some(work) = works_inside {
                    let already = inside.iter().filter(|i| i.0 == sim_entity.id).count() as u32
                        + spawns.iter().filter(|s| s.6 == Some(sim_entity.id)).count() as u32;
                    if already >= work.slots {
                        queue.items.insert(
                            0,
                            ProductionItem {
                                kind: QueueKind::Unit(unit_type),
                                ..item
                            },
                        );
                        continue;
                    }
                    spawns.push((
                        sim_entity.id,
                        player,
                        unit_type,
                        pos.x,
                        pos.z,
                        None,
                        Some(sim_entity.id),
                    ));
                    continue;
                }
                // A squadron lives in the base that trains it. It waits
                // there, trained, while every berth is somebody's, at home
                // or in the air.
                if def.is_some_and(|def| def.flight.is_some()) {
                    let housed = squadrons
                        .iter()
                        .filter(|s| s.base == Some(sim_entity.id))
                        .count()
                        + spawns.iter().filter(|s| s.6 == Some(sim_entity.id)).count();
                    if housed as u32 >= super::berths(&game_data, Some(building)) {
                        queue.items.insert(
                            0,
                            ProductionItem {
                                kind: QueueKind::Unit(unit_type),
                                ..item
                            },
                        );
                        continue;
                    }
                    let home = Some(sim_entity.id);
                    spawns.push((sim_entity.id, player, unit_type, pos.x, pos.z, None, home));
                    continue;
                }
                let (offset_x, offset_z) = spawn_point
                    .map(|sp| (sp.offset_x, sp.offset_z))
                    .unwrap_or((0.0, 2.5));
                // A building by the shore may have its spawn point over
                // water: step ashore (or, for a ship, onto the water nearest
                // the building). If there is nowhere nearby, keep the unit
                // in the queue.
                let domain = def.map_or(Domain::Land, |d| d.domain);
                let spot = match domain {
                    Domain::Sea => map
                        .0
                        .nearest_for(Domain::Sea, pos.x, pos.z, SPAWN_SEARCH_RINGS),
                    _ => map
                        .0
                        .nearest_land(pos.x + offset_x, pos.z + offset_z, SPAWN_SEARCH_RINGS),
                };
                let Some((x, z)) = spot else {
                    queue.items.insert(
                        0,
                        ProductionItem {
                            kind: QueueKind::Unit(unit_type),
                            ..item
                        },
                    );
                    continue;
                };
                let spawn = (sim_entity.id, player, unit_type, x, z, queue.rally, None);
                if unit_type == UnitType::Caravan {
                    caravans.push((spawn, queue, item));
                } else {
                    spawns.push(spawn);
                }
            }
        }
    }

    // A city may have fallen since the order, or an older save may have
    // more orders than places. Give the last place to the lowest market
    // id, regardless of query order. The rest wait, still cancellable.
    caravans.sort_unstable_by_key(|((market, ..), ..)| *market);
    let mut room = BTreeMap::new();
    for (spawn, mut queue, item) in caravans {
        let player = spawn.1;
        let left = room
            .entry(player)
            .or_insert_with(|| caravan_room.available(&sim_world, player));
        if *left == 0 {
            queue.items.insert(0, item);
        } else {
            *left -= 1;
            spawns.push(spawn);
        }
    }

    // Wonders that send out units (the Terracotta Army): one when its
    // countdown runs out, if its owner has room for it after everything
    // queued and spawning now; otherwise it waits at zero.
    let mut committed: BTreeMap<PlayerId, u32> = BTreeMap::new();
    for (_, owner, .., queue, _) in buildings.iter() {
        let queued: u32 = queue.items.iter().map(|item| item.population).sum();
        *committed.entry(owner.player_id).or_default() += queued;
    }
    for (_, player, unit, ..) in &spawns {
        let population = game_data
            .unit_defs
            .for_type(*unit)
            .map_or(1, |def| def.population);
        *committed.entry(*player).or_default() += population;
    }
    // Every levy counts down; those due are then seen in building-id order,
    // so which of a player's levies gets the last room under the cap never
    // depends on query order.
    let mut due: Vec<_> = levies
        .iter_mut()
        .filter_map(|(sim_entity, owner, pos, building, mut levy)| {
            levy.ticks_left = levy.ticks_left.saturating_sub(1);
            (levy.ticks_left == 0).then_some((sim_entity.id, owner.player_id, pos, building, levy))
        })
        .collect();
    due.sort_by_key(|(building, ..)| *building);
    let mut levied: Vec<(EntityId, PlayerId, UnitType, f32, f32)> = Vec::new();
    for (id, player, pos, building, mut levy) in due {
        let Some(population) = game_data
            .unit_defs
            .for_type(levy.unit)
            .map(|def| def.population)
        else {
            continue;
        };
        let Some(state) = sim_world.get_player(player) else {
            continue;
        };
        let committed = committed.entry(player).or_default();
        if state.population + *committed + population > state.population_cap {
            continue;
        }
        let front = SpawnPoint::in_front(building.footprint);
        let Some((x, z)) = map.0.nearest_land(
            pos.x + front.offset_x,
            pos.z + front.offset_z,
            SPAWN_SEARCH_RINGS,
        ) else {
            continue;
        };
        *committed += population;
        levy.ticks_left = levy.every;
        levied.push((id, player, levy.unit, x, z));
    }
    spawns.extend(
        levied
            .into_iter()
            .map(|(building, player, unit, x, z)| (building, player, unit, x, z, None, None)),
    );

    // New entity ids are handed out in building-id order, not query order.
    spawns.sort_by_key(|(building, ..)| *building);
    research.sort_by_key(|(building, ..)| *building);

    for (from, player_id, unit_type, x, z, rally, into) in spawns {
        // At its owner's tier (`promotion_system` moves it on if research
        // finishing this tick raises it).
        let tier = modifiers.get(player_id).tier(unit_type);
        let Some(def) = game_data.unit_defs.for_tier(unit_type, tier) else {
            bevy_log::warn!("no unit definition for {unit_type:?}; nothing spawned");
            continue;
        };
        let unit = spawn_unit(
            &mut commands,
            &mut sim_world,
            &mut id_gen,
            def,
            player_id,
            x,
            z,
        );
        if let (Some(building), Some(entity)) = (into, sim_world.get_bevy_entity(unit)) {
            commands.entity(entity).insert(Inside(building));
            if def.flight.is_some() {
                commands.entity(entity).insert(Squadron::at_home(building));
            }
        }
        // A caravan waits at its market for a city to trade with
        // (`trade_system` sends it off to the farthest).
        if let (true, Some(entity)) = (def.trades, sim_world.get_bevy_entity(unit)) {
            commands.entity(entity).insert(Trader::waiting_at(from));
        }
        // `rally_system` sends it on its way once it exists.
        if let (Some(rally), Some(entity)) = (rally, sim_world.get_bevy_entity(unit)) {
            commands.entity(entity).insert(Rallying(rally));
        }
    }

    for (_, player_id, id) in research {
        // A restored or inherited queue cannot bypass the ceiling.
        if game_data
            .tech_tree
            .get_age(&id)
            .is_some_and(|age| age.order > u32::from(rules.0.final_age))
        {
            continue;
        }
        if let Some(state) = sim_world.get_player_mut(player_id) {
            complete_research(state, &id, &game_data, &mut modifiers);
        }
    }
}

/// Give each empire the discoveries of every earlier age, including
/// unit upgrades and the prerequisites for the new age's Library lines.
/// Research of the starting age itself still has to be earned.
pub(crate) fn starting_research(
    rules: Res<crate::CustomRules>,
    data: Res<GameData>,
    mut world: ResMut<SimWorld>,
    mut modifiers: ResMut<PlayerModifiers>,
) {
    let tree = &data.tech_tree;
    let start = u32::from(rules.0.start_age);
    let Some(age) = tree.ages.iter().find(|a| a.order == start) else {
        return;
    };
    for state in world.players.values_mut().filter(|p| p.capital.is_some()) {
        complete_research(state, &age.id, &data, &mut modifiers);
        for tech in tree
            .techs
            .iter()
            .filter(|tech| tree.age_of_tech(tech).order < start)
        {
            complete_research(state, &tech.id, &data, &mut modifiers);
        }
    }
}

/// Apply research `id` that `state`'s player has finished: a technology, or
/// the next age. Research already done, and an age not after the player's
/// own, change nothing.
pub(crate) fn complete_research(
    state: &mut PlayerState,
    id: &str,
    game_data: &GameData,
    modifiers: &mut PlayerModifiers,
) {
    let tree = &game_data.tech_tree;
    let player_id = state.id;
    if let Some(age) = tree.get_age(id) {
        let before = tree.get_age(&state.current_age.0);
        if before.is_some_and(|old| old.order >= age.order) {
            return;
        }
        // A new age raises the cap by the difference between the ages'
        // caps (keeping anything else that raised it).
        let before = before.map_or(0, |old| old.population_cap);
        state.population_cap = (state.population_cap + age.population_cap).saturating_sub(before);
        state.current_age = AgeId::new(id);
        // The age's own effects (storage) count from this tick.
        modifiers.recalculate(
            player_id,
            &state.researched_techs,
            id,
            &state.rares,
            state.ruler.as_ref(),
            game_data,
        );
    } else if !state.researched_techs.iter().any(|done| done == id) {
        if let Some(tech) = tree.get_tech(id) {
            for effect in &tech.effects {
                if let TechEffect::PopulationCapBonus { amount } = effect {
                    state.population_cap += amount;
                }
            }
        }
        state.researched_techs.push(id.to_owned());
        modifiers.recalculate(
            player_id,
            &state.researched_techs,
            &state.current_age.0,
            &state.rares,
            state.ruler.as_ref(),
            game_data,
        );
    }
}

/// Spawn a building from its definition. With `complete` false it is a
/// foundation that citizens must construct; a finished town center also
/// raises its owner's population cap.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_building(
    commands: &mut Commands,
    sim_world: &mut SimWorld,
    id_gen: &mut EntityIdGenerator,
    def: &BuildingDef,
    tick_rate: u32,
    player_id: PlayerId,
    (x, z): (f32, f32),
    complete: bool,
) -> EntityId {
    let sim_id = id_gen.next();
    let mut health = Health::new(def.hp);
    if !complete {
        health.current = (def.hp / 10).max(1);
    }
    let mut entity_commands = commands.spawn((
        SimEntity::new(sim_id),
        SimPosition::new(x, z),
        Owner::new(player_id),
        Building::new(def),
        health,
        Selected::default(),
    ));
    if !complete {
        entity_commands.insert(UnderConstruction::new(def.build_ticks));
    }
    if let Some(capacity) = def.queue_capacity() {
        entity_commands.insert((
            ProductionQueue::new(capacity),
            SpawnPoint::in_front(def.footprint),
        ));
    }
    if def.researches {
        entity_commands.insert(Researcher);
    }
    if let Some(work) = def.work {
        let mut workplace = Workplace::new(work.resource, work.slots, work.per_minute, tick_rate);
        workplace.claim_pending = work.per_node;
        entity_commands.insert(workplace);
    }
    match def.building_type {
        BuildingType::TownCenter => {
            entity_commands.insert(TownCenter);
        }
        BuildingType::Barracks => {
            entity_commands.insert(Barracks);
        }
        _ => {}
    }
    if def.is_wonder() {
        entity_commands.insert(Wonder);
    }
    // It shoots only once finished (`combat_system` skips foundations). A
    // town center shoots only while a temple in its city arms it, and a
    // gate only once its owner has bought arrow slits.
    if def.attack.is_some()
        || matches!(
            def.building_type,
            BuildingType::TownCenter | BuildingType::Gate
        )
    {
        entity_commands.insert(Tower::default());
    }
    if !def.anti_air.is_empty() {
        entity_commands.insert(Tower::default());
    }
    if def.squadrons > 0 {
        entity_commands.insert(AirBase::default());
    }
    if def.arms_city.is_some() {
        entity_commands.insert(ArmsCity);
    }
    if let Some((unit, every_seconds)) = def.free_unit() {
        let every = every_seconds * tick_rate.max(1);
        entity_commands.insert(Levy {
            unit,
            every,
            ticks_left: every,
        });
    }
    sim_world.register_entity(sim_id, entity_commands.id());
    if complete && def.population > 0 {
        if let Some(player) = sim_world.get_player_mut(player_id) {
            player.population_cap += def.population;
        }
    }
    sim_id
}

/// The components for what a unit of `def` does: fish, explore, trade,
/// fly, fight, work as a citizen.
fn insert_role(entity_commands: &mut EntityCommands, def: &UnitDef) {
    if def.fishing.is_some() {
        entity_commands.insert(Fisher::default());
    }
    if def.explores {
        entity_commands.insert(Explorer::default());
    }
    if def.attrition_immune {
        entity_commands.insert(AttritionImmune);
    }
    if def.trades {
        entity_commands.insert(Trader::default());
    }
    if def.exploits {
        entity_commands.insert(Merchant::default());
    }
    // Aircraft fight by their own rules (`air`), not a soldier's.
    if def.flight.is_some() {
        entity_commands.insert(Squadron::default());
    } else if def.fights() {
        entity_commands.insert(Combatant::default());
    }
    if def.unit_type == UnitType::Citizen {
        entity_commands.insert((Citizen, CitizenTask::idle(), IdleTicks::default()));
    }
}

/// Make a unit of `player`'s, now a `was`, into a unit of `def` (a scholar
/// let out of its university becomes a citizen, and a scholar again when it
/// goes back in), keeping its id, place and owner. It takes the new type's
/// numbers, its hit points keeping their share of the new most, and starts
/// idle: whatever it was doing as the old type is dropped, and what it was
/// before that ([`Vocation`]) forgotten. Its population counts as the new
/// type's.
pub(crate) fn become_unit(
    commands: &mut Commands,
    sim_world: &mut SimWorld,
    game_data: &GameData,
    (entity, player): (Entity, PlayerId),
    (was, health): (&Unit, &Health),
    def: &UnitDef,
) {
    let mut health = health.clone();
    if health.current > 0 && health.max > 0 {
        let share = u64::from(health.current) * u64::from(def.hp) / u64::from(health.max);
        health.current = (share as u32).clamp(1, def.hp);
    }
    health.max = def.hp;
    let mut entity_commands = commands.entity(entity);
    entity_commands
        .remove::<(
            Fisher,
            Explorer,
            AttritionImmune,
            Trader,
            Merchant,
            Combatant,
        )>()
        .remove::<(Citizen, CitizenTask, IdleTicks, CombatStats)>()
        .remove::<(MoveTarget, Path, Repath, PathDue, Garrisoning, Vocation)>()
        .insert((
            Unit::from_def(def),
            health,
            CombatStats::from_def(def),
            Velocity::zero(),
        ));
    insert_role(&mut entity_commands, def);
    let before = game_data
        .unit_defs
        .for_tier(was.unit_type, was.tier)
        .map_or(1, |old| old.population);
    if let Some(state) = sim_world.get_player_mut(player) {
        state.population = state.population.saturating_sub(before) + def.population;
    }
}

/// Spawn a unit from its data definition and count it against the owner's population.
pub(crate) fn spawn_unit(
    commands: &mut Commands,
    sim_world: &mut SimWorld,
    id_gen: &mut EntityIdGenerator,
    def: &UnitDef,
    player_id: PlayerId,
    x: f32,
    z: f32,
) -> EntityId {
    let sim_id = id_gen.next();

    let mut entity_commands = commands.spawn((
        SimEntity::new(sim_id),
        SimPosition::new(x, z),
        Owner::new(player_id),
        Unit::from_def(def),
        Health::new(def.hp),
        CombatStats::from_def(def),
        Selected::default(),
        Velocity::zero(),
        Mobility(def.domain),
    ));
    insert_role(&mut entity_commands, def);

    let bevy_entity = entity_commands.id();
    sim_world.register_entity(sim_id, bevy_entity);

    if let Some(player) = sim_world.get_player_mut(player_id) {
        player.population += def.population;
    }

    sim_id
}
