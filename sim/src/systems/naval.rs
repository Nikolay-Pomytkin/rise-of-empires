//! Water: who may cross it, and fishing.
//!
//! - A player with a finished dockyard can take their land units across
//!   water, each rowing a little boat of its own ([`sailing_system`]).
//! - Fishing boats sent to a fish site sail there and cast their nets
//!   ([`fishing_system`]); `work_system` counts their catch.

use std::collections::BTreeSet;

use bevy_ecs::prelude::*;
use shared::{BuildingType, Domain};

use crate::components::*;
use crate::world::SimWorld;
use crate::GameData;

/// How near its fish site a boat casts its nets, in tiles.
pub const CASTING_REACH: f32 = 1.0;

/// Land units may cross water while their owner has a finished dockyard,
/// unless they don't fit in a boat (`crosses_water` in units.roe).
/// Ships are always at sea.
pub fn sailing_system(
    game_data: Res<GameData>,
    buildings: Query<(&Owner, &Building), Without<UnderConstruction>>,
    mut units: Query<(&Owner, &Unit, &mut Mobility)>,
) {
    let seafarers: BTreeSet<u8> = buildings
        .iter()
        .filter(|(_, building)| building.building_type == BuildingType::Dockyard)
        .map(|(owner, _)| owner.player_id.0)
        .collect();
    for (owner, unit, mut mobility) in units.iter_mut() {
        // Some don't fit in a boat (siege engines).
        let boards = game_data
            .unit_defs
            .for_type(unit.unit_type)
            .is_none_or(|def| def.crosses_water);
        let want = match mobility.0 {
            Domain::Sea => continue,
            _ if boards && seafarers.contains(&owner.player_id.0) => Domain::Amphibious,
            _ => Domain::Land,
        };
        if mobility.0 != want {
            mobility.0 = want;
        }
    }
}

/// A fishing boat at its fish site casts its nets and stays; one pushed
/// off it sails back. A boat whose site is gone, or that stopped short of
/// it (it couldn't get there), gives up.
pub fn fishing_system(
    mut commands: Commands,
    sim_world: Res<SimWorld>,
    nodes: Query<&SimPosition, With<ResourceNode>>,
    mut boats: Query<
        (Entity, &SimPosition, &mut Fisher, Option<&MoveTarget>),
        Without<ResourceNode>,
    >,
) {
    for (entity, pos, mut fisher, target) in boats.iter_mut() {
        let Some(node) = fisher.node else {
            continue;
        };
        let Some(site) = sim_world
            .get_bevy_entity(node)
            .and_then(|e| nodes.get(e).ok())
        else {
            fisher.stop();
            continue;
        };
        let near = shared::distance(pos.x, pos.z, site.x, site.z) <= CASTING_REACH;
        match (near, fisher.casting, target.is_some()) {
            (true, false, _) => {
                fisher.casting = true;
                commands.entity(entity).remove::<(MoveTarget, Path)>();
            }
            (false, true, _) => {
                fisher.casting = false;
                commands
                    .entity(entity)
                    .insert(MoveTarget::new(site.x, site.z));
            }
            (false, false, false) => fisher.stop(),
            _ => {}
        }
    }
}
