//! Tests module

mod ai;
mod castle;
mod combat;
mod command_ordering;
mod counters;
mod determinism;
mod diagonal_walls;
mod dockyard_shore;
mod economy;
mod empires;
mod formation;
mod foundations;
mod goals;
mod idle;
mod market;
mod naval;
mod oil;
mod orders;
mod own_fights;
mod passing;
mod paths;
mod peaceful;
mod rares;
mod roads;
mod runtime_flow;
mod save;
mod scout;
mod stances;
mod temple;
mod territory;
mod tiers;
mod trade;
mod walls;
mod wonders;

use crate::*;
use shared::{BuildingDef, EntityId, PlayerId, UnitType};

/// Everything on the map as snapshot entries, in id order: the latest
/// snapshot's units and buildings, and the resource nodes, which no snapshot
/// carries.
fn everything(runtime: &SimRuntime) -> Vec<shared::EntitySnapshot> {
    let mut all: Vec<shared::EntitySnapshot> = runtime
        .get_snapshot()
        .expect("snapshot")
        .entities
        .iter()
        .cloned()
        .chain(runtime.nodes().iter().map(shared::MapNode::entity))
        .collect();
    all.sort_by_key(|entity| entity.id);
    all
}

/// Spawn a finished building directly, outside the command flow.
fn spawn_finished(
    runtime: &mut SimRuntime,
    def: &BuildingDef,
    player: PlayerId,
    pos: (f32, f32),
) -> EntityId {
    spawn_placed(runtime, def, player, pos, true)
}

/// Lay a construction site directly, with nobody building it.
fn spawn_site(
    runtime: &mut SimRuntime,
    def: &BuildingDef,
    player: PlayerId,
    pos: (f32, f32),
) -> EntityId {
    spawn_placed(runtime, def, player, pos, false)
}

fn spawn_placed(
    runtime: &mut SimRuntime,
    def: &BuildingDef,
    player: PlayerId,
    pos: (f32, f32),
    complete: bool,
) -> EntityId {
    let world = runtime.world_mut();
    let id = world.resource_scope(|world, mut sim_world: Mut<SimWorld>| {
        world.resource_scope(|world, mut id_gen: Mut<EntityIdGenerator>| {
            crate::systems::spawn_building(
                &mut world.commands(),
                &mut sim_world,
                &mut id_gen,
                def,
                20,
                player,
                pos,
                complete,
            )
        })
    });
    world.flush();
    id
}

/// Spawn a unit directly, outside the command flow.
fn spawn_unit_at(
    runtime: &mut SimRuntime,
    unit_type: UnitType,
    player: PlayerId,
    (x, z): (f32, f32),
) -> EntityId {
    let def = runtime.unit_def(unit_type).expect("a definition").clone();
    let world = runtime.world_mut();
    let id = world.resource_scope(|world, mut sim_world: Mut<SimWorld>| {
        world.resource_scope(|world, mut id_gen: Mut<EntityIdGenerator>| {
            crate::systems::spawn_unit(
                &mut world.commands(),
                &mut sim_world,
                &mut id_gen,
                &def,
                player,
                x,
                z,
            )
        })
    });
    world.flush();
    id
}

/// Play `runtime`'s match without goals, for a test that counts resources
/// exactly (a goal reached would pay into them).
pub(super) fn without_goals(runtime: &mut crate::SimRuntime) {
    runtime
        .world_mut()
        .insert_resource(crate::world::Goals(false));
}
