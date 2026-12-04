//! Tests module

mod ai;
mod castle;
mod combat;
mod command_ordering;
mod determinism;
mod economy;
mod idle;
mod naval;
mod oil;
mod roads;
mod runtime_flow;
mod scout;
mod tiers;
mod trade;
mod wonders;

use crate::*;
use shared::{BuildingDef, EntityId, PlayerId, UnitType};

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
