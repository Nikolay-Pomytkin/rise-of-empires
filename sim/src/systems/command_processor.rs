//! Command processor system
//!
//! Processes incoming commands in deterministic order.

use bevy_ecs::prelude::*;
use shared::{check_site, BuildingType, EntityId, GameCommand, Obstacle, PlayerId, UnitType};

use crate::{
    components::*,
    data::GameData,
    systems::spawn_building,
    world::{CommandBuffer, EntityIdGenerator, SimWorld, WorldMap, WORLD_HALF_EXTENT},
    TickScheduler,
};

/// Buildings and resource nodes, which new buildings may not overlap.
type Obstacles<'w, 's> = Query<
    'w,
    's,
    (&'static SimPosition, Option<&'static Building>),
    Or<(With<Building>, With<ResourceNode>)>,
>;

/// Clamp a commanded position into the world. `None` if it is not a number.
///
/// Targets come straight from clients, and a NaN or infinite target would
/// spread into unit positions and every later hash.
fn sanitize_target(x: f32, z: f32) -> Option<(f32, f32)> {
    if !x.is_finite() || !z.is_finite() {
        return None;
    }
    Some((
        x.clamp(-WORLD_HALF_EXTENT, WORLD_HALF_EXTENT),
        z.clamp(-WORLD_HALF_EXTENT, WORLD_HALF_EXTENT),
    ))
}

/// Process all commands for the current tick
pub fn process_commands(
    mut commands: Commands,
    mut buffer: ResMut<CommandBuffer>,
    mut tick_scheduler: ResMut<TickScheduler>,
    mut sim_world: ResMut<SimWorld>,
    game_data: Res<GameData>,
    mut units: Query<(
        Entity,
        &SimEntity,
        &Owner,
        Option<&mut MoveTarget>,
        Option<&mut Gatherer>,
    )>,
    mut buildings: Query<(Entity, &SimEntity, &Owner, &mut ProductionQueue), With<Building>>,
    resource_nodes: Query<(Entity, &SimEntity, &ResourceNode)>,
    obstacles: Obstacles,
    map: Res<WorldMap>,
    mut id_gen: ResMut<EntityIdGenerator>,
) {
    // Buildings placed earlier this tick are spawned through deferred
    // commands, so the obstacle query can't see them yet.
    let mut placed_this_tick: Vec<Obstacle> = Vec::new();
    // Advance tick
    tick_scheduler.advance();
    let current_tick = tick_scheduler.tick();

    // Drain and process commands
    let tick_commands = buffer.drain_for_tick(current_tick);

    for stamped in tick_commands {
        match stamped.command {
            GameCommand::Move {
                entities,
                target_x,
                target_z,
            } => {
                let Some((target_x, target_z)) = sanitize_target(target_x, target_z) else {
                    bevy_log::warn!(
                        "ignored move with a non-finite target from player {}",
                        stamped.player_id.0
                    );
                    continue;
                };
                handle_move_command(
                    &mut commands,
                    &sim_world,
                    &entities,
                    stamped.player_id,
                    target_x,
                    target_z,
                    &mut units,
                );
            }

            GameCommand::Gather { entities, node } => {
                handle_gather_command(
                    &mut commands,
                    &sim_world,
                    &entities,
                    stamped.player_id,
                    node,
                    &mut units,
                    &resource_nodes,
                );
            }

            GameCommand::QueueUnit {
                building,
                unit_type,
            } => {
                handle_queue_unit_command(
                    &mut sim_world,
                    &game_data,
                    building,
                    stamped.player_id,
                    unit_type,
                    &mut buildings,
                );
            }

            GameCommand::CancelProduction {
                building,
                queue_index,
            } => {
                handle_cancel_production(
                    &mut sim_world,
                    building,
                    stamped.player_id,
                    queue_index,
                    &mut buildings,
                );
            }

            GameCommand::Stop { entities } => {
                handle_stop_command(
                    &mut commands,
                    &sim_world,
                    &entities,
                    stamped.player_id,
                    &mut units,
                );
            }

            GameCommand::Build {
                builder: _,
                building_type,
                tile_x,
                tile_z,
            } => {
                handle_build_command(
                    &mut commands,
                    &mut sim_world,
                    &mut id_gen,
                    &map,
                    stamped.player_id,
                    building_type,
                    (tile_x, tile_z),
                    &obstacles,
                    &mut placed_this_tick,
                );
            }

            GameCommand::ResearchTech { .. } => {
                // TODO: Implement tech research
            }
        }
    }
}

fn handle_move_command(
    commands: &mut Commands,
    sim_world: &SimWorld,
    entities: &[EntityId],
    player_id: PlayerId,
    target_x: f32,
    target_z: f32,
    units: &mut Query<(
        Entity,
        &SimEntity,
        &Owner,
        Option<&mut MoveTarget>,
        Option<&mut Gatherer>,
    )>,
) {
    for entity_id in entities {
        if let Some(bevy_entity) = sim_world.get_bevy_entity(*entity_id) {
            if let Ok((entity, _, owner, move_target, gatherer)) = units.get_mut(bevy_entity) {
                // Verify ownership
                if owner.player_id != player_id {
                    continue;
                }

                // Clear gatherer state if any
                if let Some(mut gatherer) = gatherer {
                    gatherer.target_node = None;
                    gatherer.state = GathererState::Idle;
                }

                // Set or update move target
                if move_target.is_some() {
                    // Update existing
                    if let Ok((_, _, _, Some(mut mt), _)) = units.get_mut(entity) {
                        mt.x = target_x;
                        mt.z = target_z;
                    }
                } else {
                    // Insert new
                    commands
                        .entity(entity)
                        .insert(MoveTarget::new(target_x, target_z));
                }
            }
        }
    }
}

fn handle_gather_command(
    commands: &mut Commands,
    sim_world: &SimWorld,
    entities: &[EntityId],
    player_id: PlayerId,
    node_id: EntityId,
    units: &mut Query<(
        Entity,
        &SimEntity,
        &Owner,
        Option<&mut MoveTarget>,
        Option<&mut Gatherer>,
    )>,
    resource_nodes: &Query<(Entity, &SimEntity, &ResourceNode)>,
) {
    // Find the resource node
    let node_info = resource_nodes
        .iter()
        .find(|(_, sim_entity, _)| sim_entity.id == node_id);

    let Some((_, _, resource_node)) = node_info else {
        return;
    };

    let resource_type = resource_node.resource_type;

    for entity_id in entities {
        if let Some(bevy_entity) = sim_world.get_bevy_entity(*entity_id) {
            if let Ok((entity, _, owner, _, gatherer)) = units.get_mut(bevy_entity) {
                // Verify ownership
                if owner.player_id != player_id {
                    continue;
                }

                // Only citizens can gather
                if let Some(mut gatherer) = gatherer {
                    gatherer.set_target(node_id, resource_type);
                } else {
                    // Not a gatherer, just move to the node
                    // (Would need node position here)
                }
            }
        }
    }
}

/// Place a building if the site is clear dry land and the player can pay.
///
/// Buildings go up instantly for now; the builder is not yet sent to the
/// site, and construction time is still to come.
#[allow(clippy::too_many_arguments)]
fn handle_build_command(
    commands: &mut Commands,
    sim_world: &mut SimWorld,
    id_gen: &mut EntityIdGenerator,
    map: &WorldMap,
    player_id: PlayerId,
    building_type: BuildingType,
    (tile_x, tile_z): (i32, i32),
    obstacles: &Obstacles,
    placed_this_tick: &mut Vec<Obstacle>,
) {
    let existing = obstacles.iter().map(|(pos, building)| Obstacle {
        x: pos.x,
        z: pos.z,
        size: building.map_or(1, |b| b.building_type.footprint()),
    });
    let all = existing.chain(placed_this_tick.iter().copied());
    if let Err(problem) = check_site(&map.0, building_type, tile_x, tile_z, all) {
        bevy_log::debug!(
            "player {} can't place {building_type:?} at ({tile_x}, {tile_z}): {problem:?}",
            player_id.0
        );
        return;
    }

    let paid = sim_world
        .get_player_mut(player_id)
        .is_some_and(|player| player.spend(&building_type.cost()));
    if !paid {
        return;
    }

    let (x, z) = (tile_x as f32, tile_z as f32);
    spawn_building(commands, sim_world, id_gen, building_type, player_id, x, z);
    placed_this_tick.push(Obstacle {
        x,
        z,
        size: building_type.footprint(),
    });
}

fn handle_queue_unit_command(
    sim_world: &mut SimWorld,
    game_data: &GameData,
    building_id: EntityId,
    player_id: PlayerId,
    unit_type: UnitType,
    buildings: &mut Query<(Entity, &SimEntity, &Owner, &mut ProductionQueue), With<Building>>,
) {
    let Some(def) = game_data.unit_defs.for_type(unit_type) else {
        return;
    };

    // Population already committed to this player's production queues.
    let queued_population: u32 = buildings
        .iter()
        .filter(|(_, _, owner, _)| owner.player_id == player_id)
        .flat_map(|(_, _, _, queue)| queue.items.iter())
        .map(|item| item.population)
        .sum();

    for (_, sim_entity, owner, mut queue) in buildings.iter_mut() {
        if sim_entity.id != building_id {
            continue;
        }

        // Verify ownership
        if owner.player_id != player_id {
            return;
        }

        // Check population room, counting units already queued
        match sim_world.get_player_mut(player_id) {
            Some(player)
                if player.population + queued_population + def.population
                    <= player.population_cap => {}
            _ => return,
        }

        // Check queue capacity
        if !queue.can_queue() {
            return;
        }

        // Get production item
        let item = ProductionItem::from_def(def);

        // Check if player can afford
        if let Some(player) = sim_world.get_player_mut(player_id) {
            if !player.spend(&item.cost) {
                return;
            }
        } else {
            return;
        }

        // Add to queue
        queue.queue(item);
        return;
    }
}

fn handle_cancel_production(
    sim_world: &mut SimWorld,
    building_id: EntityId,
    player_id: PlayerId,
    queue_index: usize,
    buildings: &mut Query<(Entity, &SimEntity, &Owner, &mut ProductionQueue), With<Building>>,
) {
    for (_, sim_entity, owner, mut queue) in buildings.iter_mut() {
        if sim_entity.id != building_id {
            continue;
        }

        // Verify ownership
        if owner.player_id != player_id {
            return;
        }

        // Cancel and refund
        if let Some(item) = queue.cancel(queue_index) {
            if let Some(player) = sim_world.get_player_mut(player_id) {
                player.add_resources(&item.cost);
            }
        }
        return;
    }
}

fn handle_stop_command(
    commands: &mut Commands,
    sim_world: &SimWorld,
    entities: &[EntityId],
    player_id: PlayerId,
    units: &mut Query<(
        Entity,
        &SimEntity,
        &Owner,
        Option<&mut MoveTarget>,
        Option<&mut Gatherer>,
    )>,
) {
    for entity_id in entities {
        if let Some(bevy_entity) = sim_world.get_bevy_entity(*entity_id) {
            if let Ok((entity, _, owner, _, gatherer)) = units.get_mut(bevy_entity) {
                // Verify ownership
                if owner.player_id != player_id {
                    continue;
                }

                // Clear move target
                commands.entity(entity).remove::<MoveTarget>();

                // Clear gatherer state
                if let Some(mut gatherer) = gatherer {
                    gatherer.target_node = None;
                    gatherer.state = GathererState::Idle;
                }
            }
        }
    }
}
