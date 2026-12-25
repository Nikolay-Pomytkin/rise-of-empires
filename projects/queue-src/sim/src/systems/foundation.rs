//! Taking back a foundation (`GameCommand::CancelFoundation`): a building
//! laid in the wrong place, or one its owner thinks better of.
//!
//! - Only a foundation. Once a building is finished, no order of its
//!   owner's removes it, however little is left of it.
//! - What is not built yet is paid back (`shared::foundation_refund`), less
//!   what enemies have knocked off, and only as far as there is room in
//!   store: the player is left as if they had never laid it, so foundations
//!   can't be used to keep more than the storehouses hold.
//! - One in a city that was just captured waits until the city has settled
//!   in, like everything else there.
//! - Its builders stop where they are. Those of a piece of wall go on to the
//!   next, as when they finish one.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use shared::{EntityId, PlayerId};

use super::command_processor::{Buildings, Units};
use super::{assign_build, WALL_HOP};
use crate::components::{CitizenTask, Combatant, MoveTarget, Task};
use crate::data::GameData;
use crate::world::SimWorld;

/// Take back whichever of `sites` are `player`'s foundations. Reports
/// whether there were any.
#[allow(clippy::too_many_arguments)]
pub(super) fn cancel_foundations(
    commands: &mut Commands,
    sim_world: &mut SimWorld,
    game_data: &GameData,
    units: &mut Units,
    fighters: &Query<&mut Combatant>,
    buildings: &Buildings,
    player: PlayerId,
    sites: &[EntityId],
) -> bool {
    // Each one gone, with where it stood if it was a piece of wall. An id
    // given twice is gone the second time.
    let mut gone: BTreeMap<EntityId, Option<(f32, f32)>> = BTreeMap::new();
    for &id in sites {
        let Some(entity) = sim_world.get_bevy_entity(id) else {
            continue;
        };
        let Ok((_, owner, building, pos, _, Some(site), _, _, (health, assimilating))) =
            buildings.get(entity)
        else {
            continue;
        };
        if owner.player_id != player || assimilating || health.is_dead() {
            continue;
        }
        let kind = building.building_type;
        let (Some(def), Some(state)) = (
            game_data.building_defs.for_type(kind),
            sim_world.get_player_mut(player),
        ) else {
            continue;
        };
        state.gather(&shared::foundation_refund(
            &def.cost,
            (site.progress, site.total),
            (health.current, health.max),
        ));
        commands.entity(entity).despawn();
        sim_world.unregister_entity(id);
        gone.insert(id, kind.is_wall().then_some((pos.x, pos.z)));
    }
    if gone.is_empty() {
        return false;
    }

    // The player's pieces of wall still to be built, in id order.
    let mut walls: Vec<(EntityId, (f32, f32), u32)> = buildings
        .iter()
        .filter(
            |(sim, owner, building, _, _, site, _, _, (_, assimilating))| {
                owner.player_id == player
                    && site.is_some()
                    && !assimilating
                    && building.building_type.is_wall()
                    && !gone.contains_key(&sim.id)
            },
        )
        .map(|(sim, _, building, pos, ..)| (sim.id, (pos.x, pos.z), building.footprint))
        .collect();
    walls.sort_by_key(|(id, ..)| *id);
    for (entity, _, _, at, task) in units.iter_mut() {
        let Some(mut task) = task else {
            continue;
        };
        let Task::Build(site) = task.task else {
            continue;
        };
        let Some(wall) = gone.get(&site) else {
            continue;
        };
        let next = wall.and_then(|(x, z)| {
            walls
                .iter()
                .map(|piece| (shared::distance(x, z, piece.1 .0, piece.1 .1), piece))
                .filter(|(away, _)| *away <= WALL_HOP)
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1 .0.cmp(&b.1 .0)))
                .map(|(_, piece)| *piece)
        });
        if let Some((piece, spot, footprint)) = next {
            assign_build(&mut task, piece, spot, footprint, (at.x, at.z));
            continue;
        }
        *task = CitizenTask::idle();
        // One fighting is walked by its fight (`combat_system`).
        if fighters.get(entity).is_ok_and(|f| f.target.is_none()) {
            commands.entity(entity).remove::<MoveTarget>();
        }
    }
    true
}
