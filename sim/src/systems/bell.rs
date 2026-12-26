//! A town bell reserves places for nearby citizens. The walk and the stay
//! are both citizen tasks, so a new order on the way simply replaces one.
//! Only citizens who have reached the walls are inside and protect the city.

use std::collections::{BTreeMap, BTreeSet};

use bevy_ecs::prelude::*;
use shared::{BuildingType, EntityId, LandRegions, PlayerId, UnitType};

use super::command_processor::{Buildings, Units};
use super::{free_slot, garrison_exits, occupied_slots, work_spot, Obstacles, TerritoryMap};
use crate::components::*;
use crate::data::GameData;
use crate::world::{SimWorld, WorldMap};
use crate::TickScheduler;

/// Even a route repeatedly interrupted by new walls must give up its place.
const WALK_SECONDS: u64 = 20;

/// Consumed in the same tick, after all of the player's orders. A later
/// ring in that tick takes it back.
#[derive(Component)]
pub struct AllClear;

/// Check the same conditions when ordered and when the citizen arrives.
pub(super) fn town(
    world: &SimWorld,
    buildings: &Buildings,
    city: EntityId,
    player: PlayerId,
) -> Option<(Entity, SimPosition, u32)> {
    let e = world.get_bevy_entity(city)?;
    let (_, owner, b, at, _, None, _, _, (health, false)) = buildings.get(e).ok()? else {
        return None;
    };
    (owner.player_id == player && b.building_type == BuildingType::TownCenter && !health.is_dead())
        .then_some((e, *at, b.footprint))
}

fn capacity(
    world: &SimWorld,
    data: &GameData,
    land: &TerritoryMap,
    buildings: &Buildings,
    player: PlayerId,
    city: EntityId,
) -> usize {
    let Some(state) = world.get_player(player) else {
        return 0;
    };
    let kinds: BTreeSet<_> = buildings
        .iter()
        .filter_map(|(_, owner, b, at, _, site, _, _, (_, settling))| {
            let kind = b.building_type;
            (owner.player_id == player
                && site.is_none()
                && !settling
                && kind != BuildingType::TownCenter
                && !kind.is_wall()
                && land.0.city_at(player, at.x, at.z)?.id == city.0)
                .then_some(kind)
        })
        .collect();
    shared::shelter_capacity(kinds.len(), |age| {
        data.tech_tree.age_reached(&state.current_age.0, age)
    }) as usize
}

/// Fill the places still free, nearest first. A worker on the way out of
/// town to a different city's workplace belongs to that city.
#[allow(clippy::too_many_arguments)]
pub(super) fn call(
    world: &SimWorld,
    data: &GameData,
    land: &TerritoryMap,
    regions: &LandRegions,
    buildings: &Buildings,
    units: &mut Units,
    player: PlayerId,
    city: EntityId,
    at: &SimPosition,
    mut held: usize,
    tick: &TickScheduler,
) -> Vec<Entity> {
    let places = capacity(world, data, land, buildings, player, city);
    let home = regions.at(at.x, at.z);
    let mut near = Vec::new();
    for (entity, sim, owner, pos, task) in units.iter() {
        // A citizen deleted earlier in this tick awaits deferred despawn.
        let Some(task) =
            task.filter(|_| owner.player_id == player && world.get_bevy_entity(sim.id).is_some())
        else {
            continue;
        };
        let work = match task.task {
            Task::Idle => None,
            Task::Work { building, .. } => Some(building),
            Task::Build(_) | Task::Repair(_) => continue,
            Task::Shelter { city: to, .. } => {
                held += usize::from(to == city);
                continue;
            }
        };
        if !land
            .0
            .city_at(player, pos.x, pos.z)
            .is_some_and(|c| c.id == city.0)
            || regions.at(pos.x, pos.z) != home
        {
            continue;
        }
        if work
            .and_then(|id| world.get_bevy_entity(id))
            .and_then(|e| buildings.get(e).ok())
            .and_then(|(_, _, _, job, ..)| land.0.nearest_claim(player, job.x, job.z))
            .is_some_and(|other| other.id != city.0)
        {
            continue;
        }
        let distance = shared::distance(at.x, at.z, pos.x, pos.z);
        near.push((distance, sim.id, entity, work));
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let until = tick.tick() + WALK_SECONDS * u64::from(tick.tick_rate);
    let mut called = Vec::new();
    for (_, _, entity, work) in near.into_iter().take(places.saturating_sub(held)) {
        if let Ok((.., Some(mut task))) = units.get_mut(entity) {
            *task = CitizenTask {
                task: Task::Shelter { city, work, until },
                goal: (at.x, at.z),
                ..Default::default()
            };
            called.push(entity);
        }
    }
    called
}

/// Recheck the workplace and claim a slot only now, after other orders,
/// construction and changes of ownership have settled.
fn resume(
    world: &SimWorld,
    data: &GameData,
    map: &WorldMap,
    buildings: &Buildings,
    used: &mut BTreeMap<EntityId, Vec<u32>>,
    player: PlayerId,
    building: EntityId,
) -> Option<CitizenTask> {
    let e = world.get_bevy_entity(building)?;
    let (_, owner, b, at, _, None, _, Some(job), (health, false)) = buildings.get(e).ok()? else {
        return None;
    };
    let def = data.building_defs.for_type(b.building_type)?;
    if owner.player_id != player || health.is_dead() || def.work?.workers != UnitType::Citizen {
        return None;
    }
    let slot = free_slot(used.get(&building), job.slots)?;
    used.entry(building).or_default().push(slot);
    let (goal, facing) = work_spot(def, (at.x, at.z), slot, &job.nodes, map);
    Some(CitizenTask {
        task: Task::Work { building, slot },
        goal,
        facing,
        arrived: false,
    })
}

/// Admit citizens only at the walls. After a capture, loss of a building
/// that helped the city grow, or an all clear, put everyone who no longer
/// has a place safely outside. Those already inside have first claim.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn town_bell_system(
    mut commands: Commands,
    world: Res<SimWorld>,
    data: Res<GameData>,
    tick: Res<TickScheduler>,
    map: Res<WorldMap>,
    obstacles: Res<Obstacles>,
    land: Res<TerritoryMap>,
    buildings: Buildings,
    cleared: Query<Entity, With<AllClear>>,
    mut citizens: Query<(
        Entity,
        &SimEntity,
        &Owner,
        &SimPosition,
        &mut CitizenTask,
        Has<Inside>,
        Has<MoveTarget>,
    )>,
) {
    for entity in &cleared {
        commands.entity(entity).remove::<AllClear>();
    }
    let mut groups = BTreeMap::new();
    for (e, sim, owner, _, task, inside, _) in &citizens {
        if let Task::Shelter { city, .. } = task.task {
            groups
                .entry((city, owner.player_id))
                .or_insert_with(Vec::new)
                .push((!inside, sim.id, e));
        }
    }
    let mut used = None;
    for ((city, player), mut called) in groups {
        let open = town(&world, &buildings, city, player).filter(|(e, ..)| !cleared.contains(*e));
        let places = if open.is_some() {
            capacity(&world, &data, &land, &buildings, player, city)
        } else {
            0
        };
        called.sort_by_key(|&(walking, id, _)| (walking, id));
        let leaving = called
            .iter()
            .take_while(|row| !row.0)
            .count()
            .saturating_sub(places);
        let mut exits = Vec::new().into_iter();
        if leaving > 0 {
            // A finished city normally changes hands. If it is gone, the
            // people inside are still standing at its former centre.
            let (_, _, _, at, ..) = citizens.get(called[0].2).unwrap();
            let footprint = data
                .building_defs
                .for_type(BuildingType::TownCenter)
                .expect("town center")
                .footprint;
            exits =
                garrison_exits(&map.0, &obstacles, (at.x, at.z), footprint, leaving).into_iter();
        }
        for (index, (_, _, entity)) in called.into_iter().enumerate() {
            let (_, _, _, at, task, inside, moving) = citizens.get(entity).unwrap();
            let Task::Shelter { work, until, .. } = task.task else {
                continue;
            };
            if index < places {
                if inside {
                    continue;
                }
                let (_, centre, footprint) = open.expect("open city");
                let half = footprint as f32 / 2.0;
                let distance = (at.x - centre.x).abs().max((at.z - centre.z).abs());
                if distance <= half + shared::UNIT_RADIUS {
                    commands
                        .entity(entity)
                        .remove::<(MoveTarget, Path, PathDue, Repath, Unreached, OrderQueue)>()
                        .insert((Inside(city), centre, Velocity::zero()));
                    citizens.get_mut(entity).unwrap().4.arrived = true;
                    continue;
                }
                if moving && tick.tick() < until {
                    continue;
                }
            }
            let mut unit = commands.entity(entity);
            unit.remove::<(MoveTarget, Path, PathDue, Repath, Unreached)>()
                .insert(Velocity::zero());
            if let Some((x, z)) = exits.next() {
                unit.remove::<Inside>().insert(SimPosition::new(x, z));
            }
            let next = work.and_then(|building| {
                let used =
                    used.get_or_insert_with(|| occupied_slots(citizens.iter().map(|row| row.4)));
                resume(&world, &data, &map, &buildings, used, player, building)
            });
            *citizens.get_mut(entity).unwrap().4 = next.unwrap_or_default();
        }
    }
}
