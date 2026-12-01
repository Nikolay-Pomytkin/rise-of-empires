//! Production system
//!
//! Handles unit production from buildings.

use bevy_ecs::prelude::*;
use shared::{BuildingType, EntityId, PlayerId, UnitType};

use crate::{
    components::*,
    data::{GameData, UnitDef},
    world::{EntityIdGenerator, SimWorld, WorldMap},
};

/// How far, in tiles, a finished unit may be moved to find dry land.
const SPAWN_SEARCH_RINGS: i32 = 8;

/// Production system - ticks queues and spawns completed units
pub fn production_system(
    mut commands: Commands,
    mut sim_world: ResMut<SimWorld>,
    mut id_gen: ResMut<EntityIdGenerator>,
    game_data: Res<GameData>,
    map: Res<WorldMap>,
    mut buildings: Query<(
        &SimEntity,
        &Owner,
        &SimPosition,
        &mut ProductionQueue,
        Option<&SpawnPoint>,
    )>,
) {
    let mut spawns: Vec<(EntityId, PlayerId, UnitType, f32, f32)> = Vec::new();

    for (sim_entity, owner, pos, mut queue, spawn_point) in buildings.iter_mut() {
        let completed = queue.current_mut().is_some_and(|item| item.tick());
        if !completed {
            continue;
        }

        let item = queue.items.remove(0);
        let (offset_x, offset_z) = spawn_point
            .map(|sp| (sp.offset_x, sp.offset_z))
            .unwrap_or((0.0, 2.5));
        // A building by the shore may have its spawn point over water: step
        // ashore. If there is no land nearby, keep the unit in the queue.
        let Some((x, z)) =
            map.0
                .nearest_land(pos.x + offset_x, pos.z + offset_z, SPAWN_SEARCH_RINGS)
        else {
            queue.items.insert(0, item);
            continue;
        };
        spawns.push((sim_entity.id, owner.player_id, item.unit_type, x, z));
    }

    // New entity ids are handed out in building-id order, not query order.
    spawns.sort_by_key(|(building, ..)| *building);

    for (_, player_id, unit_type, x, z) in spawns {
        let Some(def) = game_data.unit_defs.for_type(unit_type) else {
            bevy_log::warn!("no unit definition for {unit_type:?}; nothing spawned");
            continue;
        };
        spawn_unit(
            &mut commands,
            &mut sim_world,
            &mut id_gen,
            def,
            player_id,
            x,
            z,
        );
    }
}

/// Spawn a finished building. A town center raises its owner's population
/// cap, takes resource drop-offs, and trains citizens.
pub(crate) fn spawn_building(
    commands: &mut Commands,
    sim_world: &mut SimWorld,
    id_gen: &mut EntityIdGenerator,
    building_type: BuildingType,
    player_id: PlayerId,
    x: f32,
    z: f32,
) -> EntityId {
    let sim_id = id_gen.next();
    let mut entity_commands = commands.spawn((
        SimEntity::new(sim_id),
        SimPosition::new(x, z),
        Owner::new(player_id),
        Building::new(building_type),
        ProductionQueue::new(5),
        SpawnPoint::default(),
        Selected::default(),
    ));
    match building_type {
        BuildingType::TownCenter => {
            entity_commands.insert((TownCenter, DropOffPoint, Health::new(2400)));
            if let Some(player) = sim_world.get_player_mut(player_id) {
                player.population_cap += 5;
            }
        }
        BuildingType::Barracks => {
            entity_commands.insert((Barracks, Health::new(1500)));
        }
    }
    sim_world.register_entity(sim_id, entity_commands.id());
    sim_id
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
    ));

    match def.unit_type {
        UnitType::Citizen => {
            entity_commands.insert((Citizen, Gatherer::new()));
        }
        UnitType::Soldier => {
            entity_commands.insert(Soldier);
        }
    }

    let bevy_entity = entity_commands.id();
    sim_world.register_entity(sim_id, bevy_entity);

    if let Some(player) = sim_world.get_player_mut(player_id) {
        player.population += def.population;
    }

    sim_id
}
