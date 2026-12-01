//! Authoritative starting layout shared by the client, headless runner, and tests.
//!
//! Spawning happens inside the sim world. Renderers only see the resulting snapshot.

use bevy_ecs::prelude::*;
use shared::{BuildingType, EntityId, PlayerId, UnitType};

use crate::components::*;
use crate::data::GameData;
use crate::systems::{spawn_building, spawn_unit};
use crate::world::{EntityIdGenerator, SimWorld, WorldMap};

/// One player's starting base: the entity ids created for it.
#[derive(Clone, Debug)]
pub struct SkirmishLayout {
    pub player: PlayerId,
    /// The player's start position (grid x, z): the town center's tile.
    pub start: (f32, f32),
    pub town_center: EntityId,
    pub citizens: Vec<EntityId>,
    pub food: EntityId,
    pub wood: Vec<EntityId>,
    pub gold: EntityId,
    pub stone: EntityId,
}

/// Spawn the standard skirmish: a base for player 1 at the map's first start.
///
/// Players must already exist on [`SimWorld`]. The map keeps dry land around
/// every start, so the whole layout lands on the same continent.
pub fn spawn_skirmish(world: &mut World) -> SkirmishLayout {
    spawn_bases(world, &[PlayerId::PLAYER_1])
        .pop()
        .expect("one base per player")
}

/// Spawn a base for each of `players`, in order: the first at the map's
/// first start position, the second at its second, and so on.
///
/// Every base is the same: a town center, three citizens, and food, wood,
/// gold and stone within reach. Players must already exist on [`SimWorld`],
/// and the map should have a start for each of them
/// ([`shared::GameMap::generate_for_players`]).
pub fn spawn_bases(world: &mut World, players: &[PlayerId]) -> Vec<SkirmishLayout> {
    let starts = world.resource::<WorldMap>().0.starts().to_vec();
    players
        .iter()
        .enumerate()
        .map(|(seat, player)| {
            let start = starts.get(seat).copied().unwrap_or((0.0, 0.0));
            spawn_base(world, *player, start)
        })
        .collect()
}

fn spawn_base(world: &mut World, player: PlayerId, start: (f32, f32)) -> SkirmishLayout {
    let (sx, sz) = start;
    let town_center = spawn_town_center(world, player, sx, sz);

    let mut citizens = Vec::with_capacity(3);
    for i in 0..3 {
        citizens.push(spawn_citizen(
            world,
            player,
            sx - 3.0 + i as f32 * 2.0,
            sz + 4.0,
        ));
    }

    let food = spawn_resource(world, shared::ResourceType::Food, sx + 8.0, sz);

    let mut wood = Vec::with_capacity(5);
    for i in 0..5 {
        wood.push(spawn_resource(
            world,
            shared::ResourceType::Wood,
            sx - 10.0 + i as f32 * 1.5,
            sz - 8.0,
        ));
    }

    let gold = spawn_resource(world, shared::ResourceType::Gold, sx - 12.0, sz + 5.0);
    let stone = spawn_resource(world, shared::ResourceType::Stone, sx + 12.0, sz + 8.0);

    SkirmishLayout {
        player,
        start,
        town_center,
        citizens,
        food,
        wood,
        gold,
        stone,
    }
}

fn spawn_town_center(world: &mut World, player_id: PlayerId, x: f32, z: f32) -> EntityId {
    let sim_id = world.resource_scope(|world, mut sim_world: Mut<SimWorld>| {
        world.resource_scope(|world, mut id_gen: Mut<EntityIdGenerator>| {
            spawn_building(
                &mut world.commands(),
                &mut sim_world,
                &mut id_gen,
                BuildingType::TownCenter,
                player_id,
                x,
                z,
            )
        })
    });
    world.flush();
    sim_id
}

fn spawn_citizen(world: &mut World, player_id: PlayerId, x: f32, z: f32) -> EntityId {
    let def = world
        .resource::<GameData>()
        .unit_defs
        .for_type(UnitType::Citizen)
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
