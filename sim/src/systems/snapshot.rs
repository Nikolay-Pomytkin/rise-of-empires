//! Snapshot generation system

use bevy_ecs::prelude::*;
use shared::{
    EntitySnapshot, EntityType, PlayerId, PlayerSnapshot, ProductionQueueState, QueueItem,
    ResourceType, StateHasher, WorldSnapshot,
};

use crate::{
    components::*,
    data::PlayerModifiers,
    rng::SimRng,
    systems::AiPlayers,
    world::{EntityIdGenerator, SimWorld, WorldMap},
    SnapshotEvent, TickScheduler,
};

/// Sim components that never reach the renderer but still decide the future.
type HiddenState<'a> = (
    &'a SimEntity,
    Option<&'a MoveTarget>,
    Option<&'a Velocity>,
    Option<&'a Unit>,
    Option<&'a Gatherer>,
    Option<&'a CombatStats>,
    Option<&'a ResourceNode>,
    Option<&'a ProductionQueue>,
);

/// Hash the authoritative state that [`WorldSnapshot`] does not carry.
///
/// When a component or resource gains state that affects later ticks, add it
/// here (or to the snapshot) so a divergence is caught by checkpoint hashes.
fn hidden_state_digest(
    hidden: &Query<HiddenState>,
    sim_world: &SimWorld,
    rng: &SimRng,
    id_gen: &EntityIdGenerator,
    modifiers: &PlayerModifiers,
    map: &WorldMap,
    ai: &AiPlayers,
) -> u64 {
    let mut h = StateHasher::new();
    h.u64(map.0.digest());

    let mut rows: Vec<_> = hidden.iter().collect();
    rows.sort_by_key(|row| row.0.id);

    h.len(rows.len());
    for (sim_entity, move_target, velocity, unit, gatherer, combat, node, queue) in rows {
        h.u64(sim_entity.id.0);
        h.option(move_target, |h, target| {
            h.f32(target.x);
            h.f32(target.z);
            h.bool(target.stop_on_arrival);
        });
        h.option(velocity, |h, velocity| {
            h.f32(velocity.x);
            h.f32(velocity.z);
        });
        h.option(unit, |h, unit| h.f32(unit.move_speed));
        h.option(gatherer, |h, gatherer| {
            h.u8(gatherer.state as u8);
            h.option(gatherer.drop_off_target, |h, id| h.u64(id.0));
            h.f32(gatherer.gather_rate);
            h.f32(gatherer.gather_accumulator);
        });
        h.option(combat, |h, combat| {
            h.u32(combat.attack_damage);
            h.f32(combat.attack_range);
            h.u32(combat.attack_cooldown);
            h.u32(combat.cooldown_remaining);
            h.u32(combat.armor);
        });
        h.option(node, |h, node| {
            h.u32(node.max_amount);
            h.u32(node.max_gatherers);
            h.u32(node.current_gatherers);
        });
        h.option(queue, |h, queue| {
            h.len(queue.max_size);
            for item in &queue.items {
                h.u32(item.cost.food);
                h.u32(item.cost.wood);
                h.u32(item.cost.gold);
                h.u32(item.cost.stone);
                h.u32(item.population);
            }
        });
    }

    for value in rng.fingerprint() {
        h.u64(value);
    }
    h.u64(id_gen.current_id());

    // `players` is ordered by id.
    for player in sim_world.players.values() {
        let mods = modifiers.get(PlayerId(player.id.0));
        h.u8(player.id.0);
        for resource in ResourceType::ALL {
            h.i32(mods.gather_rate_bonus.get(&resource).copied().unwrap_or(0));
        }
        h.i32(mods.carry_capacity_bonus);
        h.i32(mods.build_speed_bonus);
        h.i32(mods.production_speed_bonus);
        h.i32(mods.unit_hp_bonus);
        h.i32(mods.unit_attack_bonus);
    }

    // Which players the computer controls, and how far each has got through
    // its command sequence.
    for (player, difficulty, next_sequence) in ai.fingerprint() {
        h.u8(player);
        h.u8(difficulty);
        h.u64(next_sequence);
    }

    h.finish()
}

/// Generate a world snapshot for rendering
#[allow(deprecated)]
pub fn generate_snapshot(
    tick: Res<TickScheduler>,
    sim_world: Res<SimWorld>,
    entities: Query<(
        &SimEntity,
        &SimPosition,
        Option<&Owner>,
        Option<&Health>,
        Option<&Selected>,
        Option<&Unit>,
        Option<&Building>,
        Option<&ResourceNode>,
        Option<&Gatherer>,
        Option<&ProductionQueue>,
    )>,
    hidden: Query<HiddenState>,
    rng: Res<SimRng>,
    id_gen: Res<EntityIdGenerator>,
    modifiers: Res<PlayerModifiers>,
    map: Res<WorldMap>,
    ai: Res<AiPlayers>,
    mut snapshot_events: bevy_ecs::message::MessageWriter<SnapshotEvent>,
) {
    let mut snapshot = WorldSnapshot::new(tick.tick());

    // Collect entity snapshots
    for (
        sim_entity,
        pos,
        owner,
        health,
        selected,
        unit,
        building,
        resource_node,
        gatherer,
        queue,
    ) in entities.iter()
    {
        let entity_type = if let Some(u) = unit {
            EntityType::Unit(u.unit_type)
        } else if let Some(b) = building {
            EntityType::Building(b.building_type)
        } else if let Some(r) = resource_node {
            EntityType::ResourceNode(r.resource_type)
        } else {
            continue;
        };

        let entity_snapshot = EntitySnapshot {
            id: sim_entity.id,
            entity_type,
            position: pos.to_array(),
            owner: owner.map(|o| o.player_id),
            health: health.map(|h| (h.current, h.max)),
            selected_by: selected.map(|s| s.by_players.clone()).unwrap_or_default(),
            gatherer_state: gatherer.map(|g| shared::GathererState {
                target_node: g.target_node,
                carrying: g.carrying_type,
                carry_amount: g.carry_amount,
                carry_capacity: g.carry_capacity,
                activity: match g.state {
                    GathererState::Idle => shared::GatherActivity::Idle,
                    GathererState::MovingToNode => shared::GatherActivity::MovingToNode,
                    GathererState::Gathering => shared::GatherActivity::Gathering,
                    GathererState::ReturningToDropOff => shared::GatherActivity::Returning,
                    GathererState::Depositing => shared::GatherActivity::Depositing,
                },
            }),
            production_queue: queue.map(|q| ProductionQueueState {
                items: q
                    .items
                    .iter()
                    .map(|item| QueueItem {
                        unit_type: item.unit_type,
                        ticks_remaining: item.ticks_remaining,
                        total_ticks: item.total_ticks,
                    })
                    .collect(),
            }),
            resource_remaining: resource_node.map(|r| r.remaining),
        };

        snapshot.entities.push(entity_snapshot);
    }

    // Collect player snapshots
    for (_, player) in sim_world.players.iter() {
        let player_snapshot = PlayerSnapshot {
            id: player.id,
            resources: player.resources,
            population: player.population,
            population_cap: player.population_cap,
            current_age: player.current_age.clone(),
            researched_techs: player.researched_techs.clone(),
        };
        snapshot.players.push(player_snapshot);
    }

    // Sort for determinism
    snapshot.entities.sort_by_key(|e| e.id.0);
    snapshot.players.sort_by_key(|p| p.id.0);

    snapshot.sim_digest =
        hidden_state_digest(&hidden, &sim_world, &rng, &id_gen, &modifiers, &map, &ai);

    snapshot_events.write(SnapshotEvent { snapshot });
}
