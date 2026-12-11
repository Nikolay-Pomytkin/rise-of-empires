//! Water: who may cross it, transports, and fishing.
//!
//! - A player with a finished dockyard can take their citizens, scouts and
//!   caravans across water, each rowing a little boat of its own
//!   ([`sailing_system`]).
//! - Every other land unit crosses aboard a transport ([`ferry_system`]):
//!   `GameCommand::Board` walks it to the shore beside the ship and takes
//!   it aboard while there is room, and `GameCommand::Unload` sails the
//!   ship to a shore and puts everyone ashore there. Those aboard are
//!   [`Inside`] the ship, carried along with it, and go down with it
//!   (`death_system`).
//! - Fishing boats sent to a fish site sail there and cast their nets
//!   ([`fishing_system`]); `work_system` counts their catch.

use std::collections::{BTreeMap, BTreeSet};

use bevy_ecs::prelude::*;
use shared::{BuildingType, Domain, EntityId, GameMap};

use crate::components::*;
use crate::systems::{cell_of, Obstacles};
use crate::world::{SimWorld, WorldMap};
use crate::GameData;

/// A unit this close to a transport, in tiles from its middle, can step
/// aboard.
pub const BOARD_REACH: f32 = 3.0;
/// Those aboard are put ashore on land this close to the ship, in tiles.
pub const UNLOAD_REACH: f32 = 3.5;
/// How far from the ship a unit looks for the shore to board it from, in
/// tiles.
pub const SHORE_RINGS: i32 = 12;
/// How far from a point given to unload at the land nearest it is looked
/// for, and from that land the water a ship can put in at, in tiles.
pub const LANDING_RINGS: i32 = 48;

/// How near its fish site a boat casts its nets, in tiles.
pub const CASTING_REACH: f32 = 1.0;

/// Citizens, scouts and caravans (`crosses_water` in units.roe) may cross
/// water while their owner has a finished dockyard; other land units stay
/// on land, and cross aboard a transport. Ships are always at sea.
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
        let rows = game_data
            .unit_defs
            .for_type(unit.unit_type)
            .is_some_and(|def| def.crosses_water);
        let want = match mobility.0 {
            Domain::Sea => continue,
            _ if rows && seafarers.contains(&owner.player_id.0) => Domain::Amphibious,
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

/// Where a land unit at `from` walks to board a ship at `ship`: the land
/// nearest the ship on the unit's own stretch of land (`same_land`), within
/// [`SHORE_RINGS`] of it. `None` if there is none.
pub fn shore_beside(
    map: &GameMap,
    ship: (f32, f32),
    same_land: impl Fn(f32, f32) -> bool,
) -> Option<(f32, f32)> {
    let (cx, cz) = ((ship.0 + 0.5).floor() as i32, (ship.1 + 0.5).floor() as i32);
    for ring in 0..=SHORE_RINGS {
        let mut best: Option<(i32, i32, i32)> = None;
        for dz in -ring..=ring {
            for dx in -ring..=ring {
                if dx.abs().max(dz.abs()) != ring {
                    continue;
                }
                let (x, z) = ((cx + dx) as f32, (cz + dz) as f32);
                if !map.is_land(x, z) || !same_land(x, z) {
                    continue;
                }
                let d = dx * dx + dz * dz;
                if best.is_none_or(|(best_d, ..)| d < best_d) {
                    best = Some((d, dx, dz));
                }
            }
        }
        if let Some((_, dx, dz)) = best {
            return Some(((cx + dx) as f32, (cz + dz) as f32));
        }
    }
    None
}

/// Where `count` units put ashore from a ship at `ship` stand: on dry land
/// not taken by a building, within [`UNLOAD_REACH`] of it, a tile apart,
/// nearest `land` (the shore it was sent to) first. Fewer than `count` if
/// there is not room for everyone (the rest share them); none if there is
/// no land in reach.
pub fn landing_spots(
    map: &GameMap,
    obstacles: &Obstacles,
    ship: (f32, f32),
    land: (f32, f32),
    count: usize,
) -> Vec<(f32, f32)> {
    let reach = UNLOAD_REACH.ceil() as i32;
    let mut spots: Vec<(i64, i32, i32, (f32, f32))> = (-reach..=reach)
        .flat_map(|dz| (-reach..=reach).map(move |dx| (dx, dz)))
        .map(|(dx, dz)| (dx, dz, (ship.0 + dx as f32, ship.1 + dz as f32)))
        .filter(|&(_, _, (x, z))| {
            shared::distance(x, z, ship.0, ship.1) <= UNLOAD_REACH
                && map.is_land(x, z)
                && obstacles.building_at(cell_of(x, z)).is_none()
        })
        .map(|(dx, dz, at)| {
            // Hundredths of a tile, so the order needs no float compare.
            let far = (shared::distance(at.0, at.1, land.0, land.1) * 100.0) as i64;
            (far, dz, dx, at)
        })
        .collect();
    spots.sort_by_key(|&(far, dz, dx, _)| (far, dz, dx));
    spots.into_iter().take(count).map(|(.., at)| at).collect()
}

/// A transport: where it is, how much it may carry and has aboard.
struct Ship {
    owner: shared::PlayerId,
    at: (f32, f32),
    capacity: u32,
    load: u32,
    /// Under way (coming in to fetch those boarding, say).
    moving: bool,
}

/// Transports and those making for one, in id order:
///
/// - those aboard are carried along with their ship;
/// - a land unit beside the ship it is making for goes aboard while there
///   is room; one that finds it full, or whose ship is gone, gives up, as
///   does one that stopped out of the ship's reach while the ship lies
///   still;
/// - a transport sent to unload that has stopped puts everyone aboard
///   ashore on the land beside it ([`landing_spots`]), or keeps them if
///   there is none in reach.
#[allow(clippy::type_complexity)]
pub fn ferry_system(
    mut commands: Commands,
    game_data: Res<GameData>,
    map: Res<WorldMap>,
    obstacles: Res<Obstacles>,
    ships: Query<
        (
            Entity,
            &SimEntity,
            &Owner,
            &SimPosition,
            &Unit,
            Option<&Unloading>,
            Has<MoveTarget>,
        ),
        Without<Inside>,
    >,
    boarders: Query<
        (
            Entity,
            &SimEntity,
            &Owner,
            &SimPosition,
            &Unit,
            &Boarding,
            Has<MoveTarget>,
        ),
        Without<Inside>,
    >,
    mut aboard: Query<(Entity, &SimEntity, &Inside, &Unit, &mut SimPosition)>,
) {
    let population = |unit: &Unit| {
        game_data
            .unit_defs
            .for_type(unit.unit_type)
            .map_or(1, |def| def.population)
    };
    let mut fleet: BTreeMap<EntityId, Ship> = ships
        .iter()
        .filter_map(|(_, sim, owner, pos, unit, _, moving)| {
            let def = game_data.unit_defs.for_type(unit.unit_type)?;
            def.is_transport().then_some((
                sim.id,
                Ship {
                    owner: owner.player_id,
                    at: (pos.x, pos.z),
                    capacity: def.carries,
                    load: 0,
                    moving,
                },
            ))
        })
        .collect();
    // With no transport left, those still making for one give up below.
    if fleet.is_empty() && boarders.is_empty() {
        return;
    }

    // Those aboard go where their ship goes.
    let mut passengers: BTreeMap<EntityId, Vec<(EntityId, Entity)>> = BTreeMap::new();
    for (entity, sim, inside, unit, mut pos) in aboard.iter_mut() {
        let Some(ship) = fleet.get_mut(&inside.0) else {
            continue;
        };
        ship.load += population(unit);
        if (pos.x, pos.z) != ship.at {
            *pos = SimPosition::new(ship.at.0, ship.at.1);
        }
        passengers
            .entry(inside.0)
            .or_default()
            .push((sim.id, entity));
    }

    // Aboard, in id order, while there is room.
    let mut order: Vec<(EntityId, Entity)> = boarders
        .iter()
        .map(|(entity, sim, ..)| (sim.id, entity))
        .collect();
    order.sort_by_key(|(id, _)| *id);
    for (_, entity) in order {
        let Ok((_, _, owner, pos, unit, boarding, moving)) = boarders.get(entity) else {
            continue;
        };
        let Some(ship) = fleet
            .get_mut(&boarding.0)
            .filter(|ship| ship.owner == owner.player_id)
        else {
            commands.entity(entity).remove::<Boarding>();
            continue;
        };
        if shared::distance(pos.x, pos.z, ship.at.0, ship.at.1) > BOARD_REACH {
            if !moving && !ship.moving {
                // It stopped short (the way is blocked), or the ship lies
                // out of its reach. While the ship is under way (coming in
                // for it), it waits.
                commands.entity(entity).remove::<Boarding>();
            }
            continue;
        }
        let room = population(unit);
        if ship.load + room > ship.capacity {
            commands
                .entity(entity)
                .remove::<(Boarding, MoveTarget, Path)>();
            continue;
        }
        ship.load += room;
        commands
            .entity(entity)
            .remove::<(Boarding, MoveTarget, Path, Repath, PathDue, Facing)>()
            .insert((
                Inside(boarding.0),
                Velocity::zero(),
                SimPosition::new(ship.at.0, ship.at.1),
            ));
    }

    // Ashore, once a ship sent to unload has stopped.
    let mut unloading: Vec<(EntityId, Entity, (f32, f32), (f32, f32))> = ships
        .iter()
        .filter(|(.., unloading, moving)| unloading.is_some() && !moving)
        .filter_map(|(entity, sim, _, pos, _, unloading, _)| {
            Some((sim.id, entity, (pos.x, pos.z), unloading?.land))
        })
        .collect();
    unloading.sort_by_key(|(id, ..)| *id);
    for (id, entity, at, land) in unloading {
        commands.entity(entity).remove::<Unloading>();
        let Some(mut aboard) = passengers.remove(&id) else {
            continue;
        };
        aboard.sort_by_key(|(id, _)| *id);
        let spots = landing_spots(&map.0, &obstacles, at, land, aboard.len());
        if spots.is_empty() {
            // No land in reach: they stay aboard.
            continue;
        }
        for (index, (_, passenger)) in aboard.into_iter().enumerate() {
            let (x, z) = spots[index % spots.len()];
            commands
                .entity(passenger)
                .remove::<Inside>()
                .insert((SimPosition::new(x, z), Velocity::zero()));
        }
    }
}
