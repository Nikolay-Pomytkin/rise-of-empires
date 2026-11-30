//! Authoritative starting layout shared by the client, headless runner, and tests.
//!
//! Spawning happens inside the sim world. Renderers only see the resulting snapshot.

use bevy_ecs::prelude::*;
use shared::{EntityId, PlayerId, UnitType};

use crate::components::*;
use crate::data::GameData;
use crate::systems::spawn_unit;
use crate::world::{EntityIdGenerator, SimWorld};

/// Entity ids created by [`spawn_skirmish`].
#[derive(Clone, Debug)]
pub struct SkirmishLayout {
    pub town_center: EntityId,
    pub villagers: Vec<EntityId>,
    pub food: EntityId,
    pub wood: Vec<EntityId>,
    pub gold: EntityId,
    pub stone: EntityId,
}

/// Spawn the standard two-player skirmish.
///
/// Players must already exist on [`SimWorld`].
pub fn spawn_skirmish(world: &mut World) -> SkirmishLayout {
    let town_center = spawn_town_center(world, PlayerId::PLAYER_1, 0.0, 0.0);

    let mut villagers = Vec::with_capacity(3);
    for i in 0..3 {
        villagers.push(spawn_villager(
            world,
            PlayerId::PLAYER_1,
            -3.0 + i as f32 * 2.0,
            4.0,
        ));
    }

    let food = spawn_resource(world, shared::ResourceType::Food, 8.0, 0.0);

    let mut wood = Vec::with_capacity(5);
    for i in 0..5 {
        wood.push(spawn_resource(
            world,
            shared::ResourceType::Wood,
            -10.0 + i as f32 * 1.5,
            -8.0,
        ));
    }

    let gold = spawn_resource(world, shared::ResourceType::Gold, -12.0, 5.0);
    let stone = spawn_resource(world, shared::ResourceType::Stone, 12.0, 8.0);

    SkirmishLayout {
        town_center,
        villagers,
        food,
        wood,
        gold,
        stone,
    }
}

fn spawn_town_center(world: &mut World, player_id: PlayerId, x: f32, z: f32) -> EntityId {
    let sim_id = world.resource_mut::<EntityIdGenerator>().next();
    let entity = world
        .spawn((
            SimEntity::new(sim_id),
            SimPosition::new(x, z),
            Owner::new(player_id),
            Building::town_center(),
            TownCenter,
            DropOffPoint,
            ProductionQueue::new(5),
            SpawnPoint::default(),
            Health::new(2400),
            Selected::default(),
        ))
        .id();

    world
        .resource_mut::<SimWorld>()
        .register_entity(sim_id, entity);
    if let Some(player) = world.resource_mut::<SimWorld>().get_player_mut(player_id) {
        player.population_cap += 5;
    }
    sim_id
}

fn spawn_villager(world: &mut World, player_id: PlayerId, x: f32, z: f32) -> EntityId {
    let def = world
        .resource::<GameData>()
        .unit_defs
        .for_type(UnitType::Villager)
        .cloned()
        .expect("validated game data defines every unit type");

    let sim_id = world.resource_scope(|world, mut sim_world: Mut<SimWorld>| {
        world.resource_scope(|world, mut id_gen: Mut<EntityIdGenerator>| {
            spawn_unit(
                &mut world.commands(),
                &mut sim_world,
                &mut id_gen,
                &def,
                player_id,
                x,
                z,
            )
        })
    });
    world.flush();
    sim_id
}

fn spawn_resource(
    world: &mut World,
    resource_type: shared::ResourceType,
    x: f32,
    z: f32,
) -> EntityId {
    let sim_id = world.resource_mut::<EntityIdGenerator>().next();
    let node = match resource_type {
        shared::ResourceType::Food => ResourceNode::food(),
        shared::ResourceType::Wood => ResourceNode::wood(),
        shared::ResourceType::Gold => ResourceNode::gold(),
        shared::ResourceType::Stone => ResourceNode::stone(),
    };
    let entity = world
        .spawn((
            SimEntity::new(sim_id),
            SimPosition::new(x, z),
            Owner::neutral(),
            node,
        ))
        .id();
    world
        .resource_mut::<SimWorld>()
        .register_entity(sim_id, entity);
    sim_id
}
