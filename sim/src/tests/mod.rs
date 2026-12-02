//! Tests module

mod ai;
mod command_ordering;
mod determinism;
mod economy;
mod naval;
mod runtime_flow;

use crate::*;
use shared::{BuildingDef, EntityId, PlayerId};

/// Spawn a finished building directly, outside the command flow.
fn spawn_finished(
    runtime: &mut SimRuntime,
    def: &BuildingDef,
    player: PlayerId,
    pos: (f32, f32),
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
                true,
            )
        })
    });
    world.flush();
    id
}
