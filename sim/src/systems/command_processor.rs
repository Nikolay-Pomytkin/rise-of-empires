//! Command processor system
//!
//! Processes incoming commands in deterministic order.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use shared::{
    check_site, BuildingType, Domain, EntityId, GameCommand, LandRegions, Member, Occupant,
    OccupantKind, PlayerId, QueueKind, RallyPoint, ResourceBundle, ResourceType, StampedCommand,
    Stance, UnitOrder, UnitType,
};

use crate::{
    components::*,
    data::{GameData, PlayerModifiers},
    systems::{
        assign_build, become_unit, formation_spots, foundation::cancel_foundations, free_slot,
        free_spot, garrison_exits, nearest_other, occupied_slots, order_queue, reaches,
        remove_unit, revealed, route_tiles_of, spawn_building, spots_taken, trade_posts, work_spot,
        DueOrders, Obstacles, Post, Roads, TerritoryMap, PATROL_MIN,
    },
    world::{
        Cheats, CommandBuffer, EntityIdGenerator, MapRares, Requirements, SimWorld, WorldMap,
        WORLD_HALF_EXTENT,
    },
    TickConfig, TickScheduler,
};

/// Clamp a commanded position into the world. `None` if it is not a number.
///
/// Targets come straight from clients, and a NaN or infinite target would
/// spread into unit positions and every later hash.
fn sanitize_target(x: f32, z: f32) -> Option<(f32, f32)> {
    if !x.is_finite() || !z.is_finite() {
        return None;
    }
    Some((
        x.clamp(-WORLD_HALF_EXTENT, WORLD_HALF_EXTENT),
        z.clamp(-WORLD_HALF_EXTENT, WORLD_HALF_EXTENT),
    ))
}

pub(super) type Units<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static SimEntity,
        &'static Owner,
        &'static SimPosition,
        Option<&'static mut CitizenTask>,
    ),
    // A unit inside a building (a scholar at work) takes no orders, nor does
    // a squadron in the air: its base does (`AirOrders`).
    (With<Unit>, Without<Inside>, Without<Airborne>),
>;

/// How far from the fish site a player clicked the other boats sent with
/// the first look for free fish sites of their own, in tiles.
const FISH_SPREAD: f32 = 10.0;

pub(super) type Buildings<'w, 's> = Query<
    'w,
    's,
    (
        &'static SimEntity,
        &'static Owner,
        &'static Building,
        &'static SimPosition,
        Option<&'static mut ProductionQueue>,
        Option<&'static UnderConstruction>,
        Option<&'static Researcher>,
        Option<&'static Workplace>,
        (&'static Health, Has<Assimilating>),
    ),
>;

/// Process all commands for the current tick
#[allow(clippy::too_many_arguments)]
pub fn process_commands(
    mut commands: Commands,
    mut buffer: ResMut<CommandBuffer>,
    mut tick_scheduler: ResMut<TickScheduler>,
    tick_config: Res<TickConfig>,
    cheats: Res<Cheats>,
    mut sim_world: ResMut<SimWorld>,
    game_data: Res<GameData>,
    map: Res<WorldMap>,
    territory: Res<TerritoryMap>,
    mut modifiers: ResMut<PlayerModifiers>,
    mut id_gen: ResMut<EntityIdGenerator>,
    mut units: Units,
    mut buildings: Buildings,
    nodes: Query<(&SimEntity, &SimPosition, &ResourceNode)>,
    (
        domains,
        mut fishers,
        inside,
        mut explorers,
        mut fighters,
        targets,
        kinds,
        obstacles,
        mut traders,
        mut regions,
        mut campers,
        (map_rares, mut ruins),
        roads,
        requirements,
        everyone,
        (queues, mut due),
    ): (
        Query<&Mobility>,
        Query<&mut Fisher>,
        Query<(Entity, &SimEntity, &Owner, &Inside, &Unit, &Health)>,
        Query<&mut Explorer>,
        Query<&mut Combatant>,
        Query<
            (
                &Owner,
                Has<Unit>,
                Has<Building>,
                Has<Wonder>,
                Has<UnderConstruction>,
            ),
            // Nobody on the ground can be sent after aircraft in flight.
            (Without<Inside>, Without<Airborne>),
        >,
        Query<(&Unit, Option<&Vocation>)>,
        Res<Obstacles>,
        Query<&mut Trader>,
        // Derived from the map alone, so not part of the state.
        Local<Option<LandRegions>>,
        Query<(&SimEntity, &Owner, &mut Merchant)>,
        (Res<MapRares>, ResMut<crate::Ruins>),
        Res<Roads>,
        Res<Requirements>,
        // Every unit alive, wherever it is, for what a building requires.
        Query<(&Unit, &Owner)>,
        // The orders units have waiting, and those whose turn has come.
        (Query<&OrderQueue>, ResMut<DueOrders>),
    ),
    (mut air, caravan_room, rules, exploration): (
        crate::systems::AirOrders,
        crate::systems::CaravanRoom,
        Res<crate::CustomRules>,
        Res<crate::systems::Exploration>,
    ),
) {
    // Advance tick
    tick_scheduler.advance();
    let current_tick = tick_scheduler.tick();
    let tick_commands = buffer.drain_for_tick(current_tick);
    if tick_commands.is_empty() && due.0.is_empty() {
        return;
    }
    // Units' next orders first (`next_orders_system`), then what the players
    // ordered: that has the last word.
    let in_turn = std::mem::take(&mut due.0)
        .into_iter()
        .map(|(player, order)| (true, StampedCommand::new(current_tick, player, 0, order)));
    let tick_commands = in_turn.chain(tick_commands.into_iter().map(|given| (false, given)));
    let mut book = order_queue::OrderBook::default();

    // Nodes a workplace already claimed, which placement rules skip.
    let mut claimed = claimed_nodes(&sim_world, &buildings);
    // Buildings laid this tick are spawned through deferred commands, so the
    // building query can't see them yet.
    let mut laid_this_tick: Vec<PlacedBuilding> = Vec::new();

    for (in_turn, stamped) in tick_commands {
        let player = stamped.player_id;
        // A player out of the match gives no more orders.
        if sim_world
            .get_player(player)
            .is_some_and(|state| !state.playing())
        {
            continue;
        }
        // Check both when an order is given and when it comes due. Ignore
        // it before it can clear an existing task, pay oil or reserve a slot.
        if current_tick <= rules.0.peace.ticks(tick_scheduler.tick_rate)
            && matches!(
                stamped.command,
                GameCommand::Attack { .. }
                    | GameCommand::AttackMove { .. }
                    | GameCommand::Raid { .. }
                    | GameCommand::Cover { .. }
                    | GameCommand::LaunchMissile { .. }
                    | GameCommand::Queue {
                        order: UnitOrder::Attack(_) | UnitOrder::AttackMove { .. },
                        ..
                    }
            )
        {
            continue;
        }
        // Any order to a unit other than to fight ends the fight it is in.
        let fight_ends = match &stamped.command {
            GameCommand::Move { entities, .. }
            | GameCommand::Stop { entities }
            | GameCommand::Work { entities, .. }
            | GameCommand::Garrison { entities, .. } => Some(entities.as_slice()),
            GameCommand::Build { builders, .. } | GameCommand::BuildWall { builders, .. } => {
                Some(builders.as_slice())
            }
            GameCommand::Fish { boats, .. } => Some(boats.as_slice()),
            GameCommand::Explore { scouts } => Some(scouts.as_slice()),
            _ => None,
        };
        if let Some(ids) = fight_ends {
            for_each_unit(&sim_world, &mut units, ids, player, |entity, _, _| {
                if let Ok(mut fighter) = fighters.get_mut(entity) {
                    fighter.stand_down();
                }
            });
        }
        // And any order to a unit calls off its way into a garrison (a new
        // order of the kind gives it a new one).
        let ordered = match &stamped.command {
            GameCommand::Attack { entities, .. } | GameCommand::AttackMove { entities, .. } => {
                Some(entities.as_slice())
            }
            _ => fight_ends,
        };
        if let Some(ids) = ordered {
            for_each_unit(&sim_world, &mut units, ids, player, |entity, _, _| {
                // A formation's facing too (a new one is given below).
                commands.entity(entity).remove::<(Garrisoning, Facing)>();
            });
        }
        // And any order to a caravan other than to trade ends its trading.
        let trade_ends = match &stamped.command {
            GameCommand::Move { entities, .. }
            | GameCommand::Stop { entities }
            | GameCommand::Work { entities, .. }
            | GameCommand::Attack { entities, .. }
            | GameCommand::AttackMove { entities, .. } => Some(entities.as_slice()),
            GameCommand::Build { builders, .. } => Some(builders.as_slice()),
            GameCommand::Fish { boats, .. } => Some(boats.as_slice()),
            GameCommand::Explore { scouts } => Some(scouts.as_slice()),
            _ => None,
        };
        if let Some(ids) = trade_ends {
            for_each_unit(&sim_world, &mut units, ids, player, |entity, _, _| {
                if let Ok(mut trader) = traders.get_mut(entity) {
                    trader.stop();
                }
            });
        }
        // And any order to a merchant but to camp packs its camp up.
        if let Some(ids) = ordered {
            for_each_unit(&sim_world, &mut units, ids, player, |entity, _, _| {
                if let Ok((_, _, mut merchant)) = campers.get_mut(entity) {
                    merchant.stop();
                }
            });
        }
        // And an order that doesn't wait replaces those that do.
        // Only the one merchant given a spot below drops its queue.
        let camp = matches!(stamped.command, GameCommand::Exploit { .. });
        if let Some(ids) = stamped.command.redirects().filter(|_| !in_turn && !camp) {
            for_each_unit(&sim_world, &mut units, ids, player, |entity, _, _| {
                book.clear(entity, &queues);
            });
        }
        // A building or a wall is laid as it is ordered. With `waits`, only
        // its builders get to it later.
        let (command, waits) = laid_now(stamped.command);
        if waits {
            // Not without anyone to build it who can remember one more.
            let builders = command.redirects().unwrap_or_default();
            let mut anyone = false;
            for_each_unit(
                &sim_world,
                &mut units,
                builders,
                player,
                |entity, _, task| {
                    anyone |= task.is_some() && book.has_room(entity, &queues);
                },
            );
            if !anyone {
                continue;
            }
        }
        match command {
            GameCommand::Move {
                entities,
                target_x,
                target_z,
                facing,
            } => {
                let Some((x, z)) = sanitize_target(target_x, target_z) else {
                    bevy_log::warn!(
                        "ignored move with a non-finite target from player {}",
                        player.0
                    );
                    continue;
                };
                // A group spreads into a formation around the target, so
                // its units don't all try to stand on one spot. Ships and
                // land units each take spots they can stand on.
                let mut group: Vec<(Entity, (f32, f32), Domain)> = Vec::new();
                for_each_unit(
                    &sim_world,
                    &mut units,
                    &entities,
                    player,
                    |entity, pos, _| {
                        if !group.iter().any(|(e, ..)| *e == entity) {
                            let domain = domains.get(entity).map_or(Domain::Land, |m| m.0);
                            group.push((entity, pos, domain));
                        }
                    },
                );
                // Looked up, never iterated.
                let mut spot_of: HashMap<Entity, (f32, f32)> = HashMap::new();
                // Dragged out with a facing: the units on land line up in
                // ranks (`shared::formation`); ships spread as usual.
                let facing = facing.and_then(|[fx, fz]| shared::formation::unit_facing((fx, fz)));
                let mut domains_spread = vec![Domain::Sea];
                if let Some(toward) = facing {
                    let ashore: Vec<&(Entity, (f32, f32), Domain)> =
                        group.iter().filter(|(.., d)| *d != Domain::Sea).collect();
                    let members: Vec<shared::Member> = ashore
                        .iter()
                        .map(|(entity, pos, _)| shared::Member {
                            position: *pos,
                            rank: kinds
                                .get(*entity)
                                .ok()
                                .and_then(|(unit, _)| game_data.unit_defs.for_type(unit.unit_type))
                                .map(|def| def.rank)
                                .unwrap_or_default(),
                        })
                        .collect();
                    // Kept inside the world; one on water or a building is
                    // moved to the nearest clear ground by pathfinding (and
                    // its `Facing` with it).
                    let spots = shared::formation::layout((x, z), toward, &members)
                        .into_iter()
                        .map(|(sx, sz)| sanitize_target(sx, sz).unwrap_or((x, z)));
                    for ((entity, ..), spot) in ashore.iter().zip(spots) {
                        spot_of.insert(*entity, spot);
                        commands.entity(*entity).insert(Facing { spot, toward });
                    }
                } else {
                    domains_spread.splice(0..0, [Domain::Land, Domain::Amphibious]);
                }
                for domain in domains_spread {
                    let members: Vec<&(Entity, (f32, f32), Domain)> =
                        group.iter().filter(|(.., d)| *d == domain).collect();
                    let positions: Vec<(f32, f32)> =
                        members.iter().map(|(_, pos, _)| *pos).collect();
                    let spots = formation_spots(&map.0, domain, (x, z), &positions);
                    spot_of.extend(members.iter().map(|(entity, ..)| *entity).zip(spots));
                }
                for_each_unit(
                    &sim_world,
                    &mut units,
                    &entities,
                    player,
                    |entity, _, task| {
                        if let Some(mut task) = task {
                            *task = CitizenTask::idle();
                        }
                        if let Ok(mut fisher) = fishers.get_mut(entity) {
                            fisher.stop();
                        }
                        if let Ok(mut explorer) = explorers.get_mut(entity) {
                            explorer.stop();
                        }
                        let (sx, sz) = spot_of.get(&entity).copied().unwrap_or((x, z));
                        commands.entity(entity).insert(MoveTarget::new(sx, sz));
                    },
                );
            }

            GameCommand::Stop { entities } => {
                for_each_unit(
                    &sim_world,
                    &mut units,
                    &entities,
                    player,
                    |entity, _, task| {
                        if let Some(mut task) = task {
                            *task = CitizenTask::idle();
                        }
                        if let Ok(mut fisher) = fishers.get_mut(entity) {
                            fisher.stop();
                        }
                        if let Ok(mut explorer) = explorers.get_mut(entity) {
                            explorer.stop();
                        }
                        commands.entity(entity).remove::<MoveTarget>();
                    },
                );
                air.stand_down(&sim_world, player, &entities);
            }

            GameCommand::PrepareMissile { silo } | GameCommand::LaunchMissile { silo, .. } => {
                let Some((_, owner, building, _, _, None, _, _, (health, false))) = sim_world
                    .get_bevy_entity(silo)
                    .and_then(|entity| buildings.get(entity).ok())
                else {
                    continue;
                };
                if building.building_type != BuildingType::MissileSilo
                    || owner.player_id != player
                    || health.is_dead()
                {
                    continue;
                }
                let Some(def) = game_data.building_defs.for_type(building.building_type) else {
                    continue;
                };
                let unlocked = sim_world.get_player(player).is_some_and(|state| {
                    !state.resigned
                        && state.status == shared::PlayerStatus::Playing
                        && def.locked_for(&state.researched_techs).is_none()
                        && def.required_age.as_ref().is_none_or(|age| {
                            game_data.tech_tree.age_reached(&state.current_age.0, age)
                        })
                });
                let left = sim_world.missiles.remaining(sim_world.players.len());
                if !unlocked || left == 0 {
                    continue;
                }
                let rate = u64::from(tick_scheduler.tick_rate.max(1));
                if let GameCommand::LaunchMissile {
                    target,
                    confirm_final,
                    ..
                } = command
                {
                    let bounds = -map.0.half()..=map.0.half();
                    if (left == 1) != confirm_final
                        || !bounds.contains(&target.0)
                        || !bounds.contains(&target.1)
                        || !exploration.of(player).is_some_and(|seen| seen.has(target))
                        || !sim_world.missiles.ready(silo, current_tick)
                    {
                        continue;
                    }
                    let Some(load) = sim_world
                        .missiles
                        .silos
                        .iter_mut()
                        .find(|s| s.id == silo && s.owner == player)
                    else {
                        continue;
                    };
                    load.state = shared::SiloState::Reloading {
                        empty_at: current_tick + shared::RELOAD_SECONDS * rate,
                    };
                    sim_world.missiles.fired += 1;
                    sim_world.missiles.strikes.push(shared::Strike {
                        silo,
                        owner: player,
                        target,
                        impact: current_tick + shared::WARNING_SECONDS * rate,
                    });
                } else if sim_world.missiles.state(silo).is_none()
                    && sim_world
                        .get_player_mut(player)
                        .is_some_and(|state| state.spend(&shared::MISSILE_COST))
                {
                    sim_world.missiles.silos.push(shared::Silo {
                        id: silo,
                        owner: player,
                        state: shared::SiloState::Preparing {
                            ready_at: current_tick + shared::PREPARE_SECONDS * rate,
                        },
                    });
                }
            }

            GameCommand::Raid {
                bases,
                target_x,
                target_z,
                squadrons,
            } => {
                if let Some(place) = sanitize_target(target_x, target_z) {
                    air.raid(&sim_world, &game_data, player, &bases, place, squadrons);
                }
            }

            GameCommand::Cover {
                bases,
                target_x,
                target_z,
            } => {
                if let Some(place) = sanitize_target(target_x, target_z) {
                    let tier = modifiers.get(player).tier(UnitType::Squadron);
                    air.cover(&sim_world, &game_data, player, (&bases, tier), place);
                }
            }

            GameCommand::Fish { boats, node } => {
                // Fish sites, in id order.
                let mut fish: Vec<(EntityId, f32, f32)> = nodes
                    .iter()
                    .filter(|(.., n)| n.resource_type == ResourceType::Food)
                    .map(|(sim, pos, _)| (sim.id, pos.x, pos.z))
                    .collect();
                fish.sort_by_key(|(id, ..)| *id);
                let Some(&(_, nx, nz)) = fish.iter().find(|(id, ..)| *id == node) else {
                    continue;
                };
                let mut taken: std::collections::BTreeSet<EntityId> =
                    fishers.iter().filter_map(|f| f.node).collect();
                for_each_unit(&sim_world, &mut units, &boats, player, |entity, _, _| {
                    let Ok(mut fisher) = fishers.get_mut(entity) else {
                        return; // only fishing boats fish
                    };
                    if fisher.node == Some(node) {
                        return; // already fishing there
                    }
                    // Leaving its old site frees it for the boats after it.
                    if let Some(old) = fisher.node {
                        taken.remove(&old);
                    }
                    // The site clicked, or the nearest free one near it.
                    let site = if !taken.contains(&node) {
                        Some((node, nx, nz))
                    } else {
                        fish.iter()
                            .filter(|(id, ..)| !taken.contains(id))
                            .map(|&(id, x, z)| (shared::distance(x, z, nx, nz), id, x, z))
                            .filter(|(d, ..)| *d <= FISH_SPREAD)
                            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
                            .map(|(_, id, x, z)| (id, x, z))
                    };
                    fisher.stop();
                    let (tx, tz) = match site {
                        Some((id, x, z)) => {
                            taken.insert(id);
                            fisher.node = Some(id);
                            (x, z)
                        }
                        None => (nx, nz),
                    };
                    commands.entity(entity).insert(MoveTarget::new(tx, tz));
                });
            }

            GameCommand::Work { entities, building } => {
                let Some((pos, def, under_construction, workplace)) =
                    own_building(&sim_world, &buildings, &game_data, building, player)
                else {
                    continue;
                };
                // A damaged building is mended first. Nothing in a city
                // still assimilating is mended or built.
                let (damaged, assimilating) = sim_world
                    .get_bevy_entity(building)
                    .and_then(|entity| buildings.get(entity).ok())
                    .map_or((false, false), |(.., (health, assimilating))| {
                        (!health.is_full(), assimilating)
                    });
                if assimilating && under_construction {
                    continue;
                }
                let repairable = !under_construction && damaged && !assimilating;
                if repairable {
                    for_each_unit(&sim_world, &mut units, &entities, player, |_, at, task| {
                        if let Some(mut task) = task {
                            assign_build(&mut task, building, pos, def.footprint, at);
                            task.task = Task::Repair(building);
                        }
                    });
                    continue;
                }
                let mut used = occupied_slots(units.iter().filter_map(|(.., task)| task));
                let slots = workplace.map_or(0, |w| w.slots);
                let claims = workplace.map_or(&[][..], |w| &w.nodes[..]);
                for_each_unit(&sim_world, &mut units, &entities, player, |_, at, task| {
                    let Some(mut task) = task else {
                        return; // only citizens build and work
                    };
                    if under_construction {
                        assign_build(&mut task, building, pos, def.footprint, at);
                        return;
                    }
                    // Citizens work only where citizens work (not in a
                    // university: that is for its scholars).
                    if def.work.is_none_or(|w| w.workers != UnitType::Citizen) {
                        return;
                    }
                    if matches!(task.task, Task::Work { building: b, .. } if b == building) {
                        return; // already working here
                    }
                    let Some(slot) = free_slot(used.get(&building), slots) else {
                        return;
                    };
                    used.entry(building).or_default().push(slot);
                    let (goal, facing) = work_spot(def, pos, slot, claims, &map);
                    *task = CitizenTask {
                        task: Task::Work { building, slot },
                        goal,
                        facing,
                        arrived: false,
                    };
                });
            }

            GameCommand::Build {
                builders,
                building_type,
                grid_x,
                grid_z,
            } => {
                let Some(def) = game_data.building_defs.for_type(building_type) else {
                    continue;
                };
                // Walls are laid a line at a time, and gates come by
                // themselves (`GameCommand::BuildWall`).
                if building_type.is_wall() {
                    continue;
                }
                // Not before the research that unlocks it.
                let researched = sim_world
                    .get_player(player)
                    .map_or(&[][..], |state| state.researched_techs.as_slice());
                if let Some(tech) = def.locked_for(researched) {
                    bevy_log::debug!(
                        "player {} can't build {building_type:?} before researching {tech}",
                        player.0
                    );
                    continue;
                }
                // Some buildings (wonders) wait for an age.
                if let Some(age) = &def.required_age {
                    let reached = sim_world.get_player(player).is_some_and(|state| {
                        game_data.tech_tree.age_reached(&state.current_age.0, age)
                    });
                    if !reached {
                        continue;
                    }
                }
                // Nor before the player has what it requires of them (a
                // wonder's requirements), where the match plays with them.
                // Judged now, as the foundation is laid, and never again.
                if requirements.0 && !def.requires.is_empty() {
                    let standing = buildings
                        .iter()
                        .filter(|(sim, .., site, _, _, (_, settling))| {
                            site.is_none()
                                && !settling
                                && sim_world.get_bevy_entity(sim.id).is_some()
                        })
                        .map(|(_, owner, b, at, ..)| {
                            (b.building_type, owner.player_id, at.x, at.z)
                        });
                    let units = everyone
                        .iter()
                        .map(|(unit, owner)| (unit.unit_type, owner.player_id));
                    let holdings = shared::Holdings::of(player, &territory.0, standing, units)
                        .standing(
                            sim_world
                                .get_player(player)
                                .map(crate::PlayerState::standing)
                                .unwrap_or_default(),
                        );
                    let lacking = def.unmet(&holdings).next().copied();
                    if let Some(lacking) = lacking {
                        bevy_log::debug!(
                            "player {} can't lay {building_type:?} without {}",
                            player.0,
                            lacking.describe()
                        );
                        continue;
                    }
                }
                if def.is_wonder() {
                    let standing = buildings
                        .iter()
                        // One taken back this tick is still in the query.
                        .filter(|(sim, ..)| sim_world.get_bevy_entity(sim.id).is_some())
                        .map(|(_, owner, b, _, _, site, ..)| {
                            (b.building_type, Some(owner.player_id), site.is_none())
                        });
                    let laid = laid_this_tick.iter().map(|laid| match laid.occupant.kind {
                        OccupantKind::Building(kind) => (kind, laid.occupant.owner, false),
                        OccupantKind::Resource(_) | OccupantKind::Rare | OccupantKind::Ruin => {
                            (BuildingType::TownCenter, None, false)
                        }
                    });
                    if let Some(problem) =
                        shared::wonder_problem(building_type, player, standing.chain(laid))
                    {
                        bevy_log::debug!(
                            "player {} can't lay {building_type:?}: {problem:?}",
                            player.0
                        );
                        continue;
                    }
                }
                let occupants = occupants_now(
                    &sim_world,
                    &buildings,
                    &nodes,
                    &map_rares,
                    (&ruins, player, exploration.of(player)),
                    &claimed,
                    &laid_this_tick,
                );
                if building_type == BuildingType::TownCenter {
                    // Founded and unfinished town centers count against the
                    // city limit.
                    let towns = occupants
                        .iter()
                        .filter(|o| {
                            o.owner == Some(player)
                                && o.kind == OccupantKind::Building(BuildingType::TownCenter)
                        })
                        .count() as u32;
                    let limit = modifiers.get(player).city_limit();
                    if towns >= limit {
                        bevy_log::debug!(
                            "player {} is at its city limit ({limit}); no town center",
                            player.0
                        );
                        continue;
                    }
                }
                if let Err(problem) = check_site(
                    &map.0,
                    &territory.0,
                    player,
                    def,
                    grid_x,
                    grid_z,
                    &occupants,
                ) {
                    bevy_log::debug!(
                        "player {} can't place {building_type:?} at grid ({grid_x}, {grid_z}): {problem:?}",
                        player.0
                    );
                    continue;
                }
                let paid = sim_world
                    .get_player_mut(player)
                    .is_some_and(|state| state.spend(&def.cost));
                if !paid {
                    continue;
                }
                let pos = shared::grid_position(grid_x, grid_z);
                // Only after validation and payment. Queue removal after any
                // same-tick spawns; citizen_system releases displaced builders.
                if building_type == BuildingType::Dockyard {
                    let mut replace = |&PlacedBuilding { id, occupant }: &PlacedBuilding| {
                        if !occupant.replaced_by_dockyard(player, pos, def.footprint) {
                            return false;
                        }
                        if let Some(entity) = sim_world.get_bevy_entity(id) {
                            commands.entity(entity).despawn();
                            sim_world.unregister_entity(id);
                        }
                        true
                    };
                    for piece in standing_buildings(&buildings) {
                        replace(&piece);
                    }
                    laid_this_tick.retain(|piece| !replace(piece));
                }
                let site = spawn_building(
                    &mut commands,
                    &mut sim_world,
                    &mut id_gen,
                    def,
                    tick_config.tick_rate,
                    player,
                    pos,
                    false,
                );
                laid_this_tick.push(PlacedBuilding {
                    occupant: Occupant {
                        x: pos.0,
                        z: pos.1,
                        size: def.footprint,
                        kind: OccupantKind::Building(building_type),
                        owner: Some(player),
                        claimed: false,
                    },
                    id: site,
                });
                for_each_unit(
                    &sim_world,
                    &mut units,
                    &builders,
                    player,
                    |entity, at, task| {
                        if let Some(mut task) = task {
                            if waits {
                                let order = UnitOrder::Work(site);
                                book.add(entity, &queues, Waiting { order, spot: None });
                            } else {
                                assign_build(&mut task, site, pos, def.footprint, at);
                            }
                        }
                    },
                );
            }

            GameCommand::Exploit {
                merchants: sent,
                site,
            } => {
                let Some(rare) = map_rares.get(site).copied() else {
                    continue;
                };
                // Not before the player's age shows them the rare.
                let seen = sim_world
                    .get_player(player)
                    .is_some_and(|state| revealed(&game_data, &state.current_age.0, rare.rare));
                if !seen {
                    continue;
                }
                let Some(taken) = spots_taken(&sim_world, campers.iter(), site, player) else {
                    continue;
                };
                for id in sent {
                    let Some(entity) = sim_world.get_bevy_entity(id) else {
                        continue;
                    };
                    let Ok((_, _, owner, at, _)) = units.get(entity) else {
                        continue;
                    };
                    if owner.player_id != player {
                        continue;
                    }
                    let Ok((_, _, mut merchant)) = campers.get_mut(entity) else {
                        continue;
                    };
                    // No room there: it stays as it is, camp and all.
                    let Some(spot) = free_spot(rare.at(), &taken, (at.x, at.z)) else {
                        break;
                    };
                    if !in_turn {
                        book.clear(entity, &queues);
                    }
                    merchant.stop();
                    merchant.site = Some(site);
                    merchant.spot = spot;
                    let (x, z) = shared::spot(rare.at(), usize::from(spot));
                    commands
                        .entity(entity)
                        .remove::<(Garrisoning, Facing)>()
                        .insert(MoveTarget::new(x, z));
                    break;
                }
            }

            GameCommand::BuildWall { builders, from, to } => {
                let (Some(wall), Some(gate)) = (
                    game_data.building_defs.for_type(BuildingType::Wall),
                    game_data.building_defs.for_type(BuildingType::Gate),
                ) else {
                    continue;
                };
                let researched = sim_world
                    .get_player(player)
                    .map_or(&[][..], |state| state.researched_techs.as_slice());
                if wall.locked_for(researched).is_some() {
                    continue;
                }
                if let Some(age) = &wall.required_age {
                    let reached = sim_world.get_player(player).is_some_and(|state| {
                        game_data.tech_tree.age_reached(&state.current_age.0, age)
                    });
                    if !reached {
                        continue;
                    }
                }
                // Each end moved onto the border, as the player's ghost
                // showed it.
                let snap = |[x, z]: [i32; 2]| {
                    shared::walls::snap_to_border(&map.0, &territory.0, player, x as f32, z as f32)
                };
                let (Some(from), Some(to)) = (snap(from), snap(to)) else {
                    continue;
                };
                let mut occupants = occupants_now(
                    &sim_world,
                    &buildings,
                    &nodes,
                    &map_rares,
                    (&ruins, player, exploration.of(player)),
                    &claimed,
                    &laid_this_tick,
                );
                let ground = shared::walls::TileGround::new(&occupants);
                let Some(plan) = shared::walls::wall_plan(
                    &map.0,
                    &territory.0,
                    player,
                    from,
                    to,
                    &ground,
                    |x, z| roads.network().is_road(x, z),
                ) else {
                    continue;
                };
                // Laid in order from `from` while the player can pay.
                let mut laid: Vec<(EntityId, (f32, f32))> = Vec::new();
                for piece in plan {
                    let def = if piece.gate { gate } else { wall };
                    let (gx, gz) = (
                        shared::tile_grid_step(piece.tile.0),
                        shared::tile_grid_step(piece.tile.1),
                    );
                    if check_site(&map.0, &territory.0, player, def, gx, gz, &occupants).is_err() {
                        continue;
                    }
                    let paid = sim_world
                        .get_player_mut(player)
                        .is_some_and(|state| state.spend(&def.cost));
                    if !paid {
                        break;
                    }
                    let pos = shared::grid_position(gx, gz);
                    let id = spawn_building(
                        &mut commands,
                        &mut sim_world,
                        &mut id_gen,
                        def,
                        tick_config.tick_rate,
                        player,
                        pos,
                        false,
                    );
                    let occupant = Occupant {
                        x: pos.0,
                        z: pos.1,
                        size: def.footprint,
                        kind: OccupantKind::Building(def.building_type),
                        owner: Some(player),
                        claimed: false,
                    };
                    laid_this_tick.push(PlacedBuilding { occupant, id });
                    occupants.push(occupant);
                    laid.push((id, pos));
                }
                // Each builder starts on the piece nearest it (or nearest
                // where its orders so far leave it), and goes on to the next
                // as each is finished (`construction_system`).
                for_each_unit(
                    &sim_world,
                    &mut units,
                    &builders,
                    player,
                    |entity, at, task| {
                        let Some(mut task) = task else {
                            return;
                        };
                        let at = if waits {
                            book.ends_at(entity, &queues).unwrap_or(at)
                        } else {
                            at
                        };
                        let nearest = laid.iter().min_by(|a, b| {
                            let da = shared::distance(at.0, at.1, a.1 .0, a.1 .1);
                            let db = shared::distance(at.0, at.1, b.1 .0, b.1 .1);
                            da.total_cmp(&db).then(a.0.cmp(&b.0))
                        });
                        let Some(&(site, pos)) = nearest else {
                            return;
                        };
                        if waits {
                            let order = UnitOrder::Work(site);
                            let spot = Some(pos);
                            book.add(entity, &queues, Waiting { order, spot });
                        } else {
                            assign_build(&mut task, site, pos, wall.footprint, at);
                        }
                    },
                );
            }

            GameCommand::Queue { units: sent, order } => {
                let order = match order.place() {
                    None => order,
                    Some([x, z]) => match sanitize_target(x, z) {
                        Some(at) => order.to(at),
                        None => continue,
                    },
                };
                // What is no enemy, or no building of theirs, when ordered
                // is not worth waiting for.
                let mut admits = None;
                let mut spot = None;
                match order {
                    UnitOrder::Attack(target) => {
                        let enemy = sim_world
                            .get_bevy_entity(target)
                            .and_then(|entity| targets.get(entity).ok())
                            .is_some_and(|(owner, unit, building, wonder, site)| {
                                (unit || building)
                                    && (!wonder || site)
                                    && !owner.is_neutral()
                                    && owner.player_id != player
                            });
                        if !enemy {
                            continue;
                        }
                    }
                    UnitOrder::Work(target)
                    | UnitOrder::Garrison(target)
                    | UnitOrder::Trade(target) => {
                        let Some((at, def, ..)) =
                            own_building(&sim_world, &buildings, &game_data, target, player)
                        else {
                            continue;
                        };
                        spot = def.building_type.is_wall().then_some(at);
                        admits = Some(def);
                    }
                    _ => {}
                }
                // Those of the player's it suits, with room for one more,
                // each where the orders before this one leave it.
                let mut group: Vec<(Entity, (Domain, Member))> = Vec::new();
                for_each_unit(&sim_world, &mut units, &sent, player, |entity, at, task| {
                    let citizen = task.is_some();
                    let Ok((unit, vocation)) = kinds.get(entity) else {
                        return;
                    };
                    let suits = match order {
                        UnitOrder::Move { .. } | UnitOrder::AttackMove { .. } => true,
                        UnitOrder::Patrol { .. } => !citizen && fighters.contains(entity),
                        UnitOrder::Attack(_) => fighters.contains(entity),
                        UnitOrder::Work(_) => citizen,
                        UnitOrder::Garrison(_) => admits.is_some_and(|def| {
                            let workers = def.work_inside().map(|work| work.workers);
                            match &def.garrison {
                                Some(garrison) => garrison.admits(unit.unit_type),
                                None => vocation.is_some_and(|was| Some(was.0) == workers),
                            }
                        }),
                        UnitOrder::Fish(_) => fishers.contains(entity),
                        UnitOrder::Trade(_) => traders.contains(entity),
                        UnitOrder::Exploit(_) => group.is_empty() && campers.contains(entity),
                        UnitOrder::Explore => explorers.contains(entity),
                        // Laid above.
                        UnitOrder::Build { .. } | UnitOrder::BuildWall { .. } => false,
                    };
                    if !suits
                        || !book.has_room(entity, &queues)
                        || group.iter().any(|(other, _)| *other == entity)
                    {
                        return;
                    }
                    let member = Member {
                        position: book.ends_at(entity, &queues).unwrap_or(at),
                        rank: game_data
                            .unit_defs
                            .for_type(unit.unit_type)
                            .map(|def| def.rank)
                            .unwrap_or_default(),
                    };
                    let domain = domains.get(entity).map_or(Domain::Land, |m| m.0);
                    group.push((entity, (domain, member)));
                });
                let (who, members): (Vec<Entity>, Vec<(Domain, Member)>) =
                    group.into_iter().unzip();
                let places = order.place().map(|[x, z]| {
                    let facing = match order {
                        UnitOrder::Move { facing, .. } => facing,
                        _ => None,
                    };
                    order_queue::spots(&map.0, (x, z), facing, &members)
                });
                for (index, entity) in who.into_iter().enumerate() {
                    let spot = match &places {
                        // Kept inside the world, as a formation at its edge
                        // may not be.
                        Some(places) => {
                            let (x, z) = places[index];
                            sanitize_target(x, z)
                        }
                        None => spot,
                    };
                    book.add(entity, &queues, Waiting { order, spot });
                }
            }

            GameCommand::UpgradeGate { gate, upgrade } => {
                // A finished, settled gate authorizes the order. The empire
                // owns the upgrade, so orders through other gates see it too.
                let Some(entity) = sim_world.get_bevy_entity(gate) else {
                    continue;
                };
                let Some(def) = buildings
                    .get(entity)
                    .ok()
                    .filter(
                        |(_, owner, building, _, _, site, _, _, (_, assimilating))| {
                            owner.player_id == player
                                && site.is_none()
                                && !assimilating
                                && building.building_type == BuildingType::Gate
                        },
                    )
                    .and_then(|(_, _, building, ..)| {
                        game_data.building_defs.for_type(building.building_type)
                    })
                else {
                    continue;
                };
                let Some(fitting) = def.gate_upgrade(upgrade) else {
                    continue;
                };
                let Some(state) = sim_world.get_player_mut(player) else {
                    continue;
                };
                if state.gate_upgrades.contains(&upgrade)
                    || fitting
                        .requires
                        .is_some_and(|req| !state.gate_upgrades.contains(&req))
                    || fitting.required_age.as_ref().is_some_and(|age| {
                        !game_data.tech_tree.age_reached(&state.current_age.0, age)
                    })
                {
                    continue;
                }
                if state.spend(&fitting.cost) {
                    state.gate_upgrades.push(upgrade);
                }
            }

            GameCommand::TownBell { city } | GameCommand::AllClear { city } => {
                let Some((entity, at, _)) = super::bell::town(&sim_world, &buildings, city, player)
                else {
                    continue;
                };
                if matches!(command, GameCommand::AllClear { .. }) {
                    commands.entity(entity).insert(super::bell::AllClear);
                    continue;
                }
                commands.entity(entity).remove::<super::bell::AllClear>();
                let held = inside.iter().filter(|(_, _, _, i, ..)| i.0 == city).count();
                for citizen in super::bell::call(
                    &sim_world,
                    &game_data,
                    &territory,
                    regions.get_or_insert_with(|| map.0.land_regions()),
                    &buildings,
                    &mut units,
                    player,
                    city,
                    &at,
                    held,
                    &tick_scheduler,
                ) {
                    if let Ok(mut fighter) = fighters.get_mut(citizen) {
                        fighter.stand_down();
                    }
                    commands.entity(citizen).remove::<(Garrisoning, Facing)>();
                    book.clear(citizen, &queues);
                }
            }

            GameCommand::Garrison { entities, building } => {
                // Only into the player's own finished, settled building that
                // holds a garrison, or that units work inside (a university:
                // for the scholars let out of one).
                let Some(((bx, bz), def, false, _)) =
                    own_building(&sim_world, &buildings, &game_data, building, player)
                else {
                    continue;
                };
                let settled = sim_world
                    .get_bevy_entity(building)
                    .and_then(|entity| buildings.get(entity).ok())
                    .is_some_and(|(.., (_, assimilating))| !assimilating);
                let workers = def.work_inside().map(|work| work.workers);
                if !settled || (def.garrison.is_none() && workers.is_none()) {
                    continue;
                }
                let half = def.footprint as f32 / 2.0;
                for_each_unit(
                    &sim_world,
                    &mut units,
                    &entities,
                    player,
                    |entity, at, task| {
                        let admitted =
                            kinds
                                .get(entity)
                                .is_ok_and(|(unit, vocation)| match &def.garrison {
                                    Some(garrison) => garrison.admits(unit.unit_type),
                                    // Back to work inside: only those who
                                    // were let out of such a building.
                                    None => vocation.is_some_and(|was| Some(was.0) == workers),
                                });
                        if !admitted {
                            return;
                        }
                        if let Some(mut task) = task {
                            *task = CitizenTask::idle();
                        }
                        if let Ok(mut fisher) = fishers.get_mut(entity) {
                            fisher.stop();
                        }
                        if let Ok(mut explorer) = explorers.get_mut(entity) {
                            explorer.stop();
                        }
                        // To the nearest point of its walls (pathfinding
                        // stops it just outside).
                        let goal = (
                            at.0.clamp(bx - half, bx + half),
                            at.1.clamp(bz - half, bz + half),
                        );
                        commands
                            .entity(entity)
                            .insert((Garrisoning(building), MoveTarget::new(goal.0, goal.1)));
                    },
                );
            }

            GameCommand::Ungarrison { building } => {
                let Some((at, def, ..)) =
                    own_building(&sim_world, &buildings, &game_data, building, player)
                else {
                    continue;
                };
                let mut within: Vec<(EntityId, Entity)> = inside
                    .iter()
                    .filter(|(_, _, owner, i, ..)| i.0 == building && owner.player_id == player)
                    .map(|(entity, sim, ..)| (sim.id, entity))
                    .collect();
                // A garrison comes out as it went in. Units that work inside
                // (a university's scholars) come out as citizens, who keep
                // what they were (`Vocation`) and may be sent back in.
                let workers_inside = def.work_inside().is_some();
                let citizen = game_data
                    .unit_defs
                    .for_tier(
                        UnitType::Citizen,
                        modifiers.get(player).tier(UnitType::Citizen),
                    )
                    .filter(|_| workers_inside);
                if (def.garrison.is_none() && citizen.is_none()) || within.is_empty() {
                    continue;
                }
                within.sort_by_key(|(id, _)| *id);
                let spots = garrison_exits(&map.0, &obstacles, at, def.footprint, within.len());
                for ((_, entity), (x, z)) in within.into_iter().zip(spots) {
                    commands
                        .entity(entity)
                        .remove::<Inside>()
                        .insert(SimPosition::new(x, z));
                    let (Some(citizen), Ok((.., unit, health))) = (citizen, inside.get(entity))
                    else {
                        continue;
                    };
                    become_unit(
                        &mut commands,
                        &mut sim_world,
                        &game_data,
                        (entity, player),
                        (unit, health),
                        citizen,
                    );
                    commands.entity(entity).insert(Vocation(unit.unit_type));
                }
            }

            GameCommand::QueueUnit {
                building,
                unit_type,
            } => {
                if unit_type == UnitType::Caravan {
                    // Earlier orders this tick already occupy places, even at
                    // other markets. A cancelled order frees its place at once.
                    let queued = buildings
                        .iter()
                        .filter(|(_, owner, ..)| owner.player_id == player)
                        .filter_map(|(_, _, _, _, queue, ..)| queue)
                        .flat_map(|queue| &queue.items)
                        .filter(|item| item.kind == QueueKind::Unit(UnitType::Caravan))
                        .count();
                    if queued >= caravan_room.available(&sim_world, player) {
                        continue;
                    }
                }
                let inside_now = inside
                    .iter()
                    .filter(|(_, _, _, i, ..)| i.0 == building)
                    .count() as u32;
                let tier = modifiers.get(player).tier(unit_type);
                queue_unit(
                    &mut sim_world,
                    &game_data,
                    &mut buildings,
                    building,
                    player,
                    (unit_type, tier),
                    (inside_now, air.housed(building)),
                )
            }

            GameCommand::ResearchTech { building, tech_id } => research(
                &mut sim_world,
                &game_data,
                &mut buildings,
                building,
                player,
                &tech_id.0,
                modifiers.get(player).research_discount(),
                rules.0,
            ),

            GameCommand::SetRally { building, rally } => {
                let rally = match rally {
                    Some(RallyPoint::Ground { x, z }) => match sanitize_target(x, z) {
                        Some((x, z)) => Some(RallyPoint::Ground { x, z }),
                        None => continue,
                    },
                    // Only to the player's own buildings.
                    Some(RallyPoint::Building(target)) => {
                        if own_building(&sim_world, &buildings, &game_data, target, player)
                            .is_none()
                        {
                            continue;
                        }
                        Some(RallyPoint::Building(target))
                    }
                    None => None,
                };
                // Only buildings whose units come out have somewhere to send
                // them (not a university: its scholars stay inside).
                let trains = own_building(&sim_world, &buildings, &game_data, building, player)
                    .is_some_and(|(_, def, ..)| def.sends_units_out());
                let Some(entity) = sim_world.get_bevy_entity(building).filter(|_| trains) else {
                    continue;
                };
                if let Ok((.., Some(mut queue), _, _, _, _)) = buildings.get_mut(entity) {
                    queue.rally = rally;
                }
            }

            GameCommand::Explore { scouts } => {
                for_each_unit(&sim_world, &mut units, &scouts, player, |entity, _, _| {
                    // Only units that can explore do. `explore_system` gives
                    // it somewhere to go this same tick.
                    if let Ok(mut explorer) = explorers.get_mut(entity) {
                        explorer.start();
                    }
                });
            }

            GameCommand::Attack { entities, target } => {
                // Only an enemy's unit or building, not something inside one
                // nor a finished wonder.
                let enemy = sim_world
                    .get_bevy_entity(target)
                    .and_then(|entity| targets.get(entity).ok())
                    .is_some_and(|(owner, unit, building, wonder, site)| {
                        (unit || building)
                            && (!wonder || site)
                            && !owner.is_neutral()
                            && owner.player_id != player
                    });
                if !enemy {
                    continue;
                }
                for_each_unit(
                    &sim_world,
                    &mut units,
                    &entities,
                    player,
                    |entity, _, task| {
                        let Ok(mut fighter) = fighters.get_mut(entity) else {
                            return; // it can't fight
                        };
                        if let Some(mut task) = task {
                            *task = CitizenTask::idle();
                        }
                        if let Ok(mut fisher) = fishers.get_mut(entity) {
                            fisher.stop();
                        }
                        if let Ok(mut explorer) = explorers.get_mut(entity) {
                            explorer.stop();
                        }
                        fighter.stand_down();
                        fighter.order = CombatOrder::Attack(target);
                        fighter.target = Some(target);
                    },
                );
            }

            GameCommand::AttackMove {
                entities,
                target_x,
                target_z,
            } => {
                let Some((x, z)) = sanitize_target(target_x, target_z) else {
                    continue;
                };
                // A formation, as for a move.
                let mut group: Vec<(Entity, (f32, f32), Domain)> = Vec::new();
                for_each_unit(
                    &sim_world,
                    &mut units,
                    &entities,
                    player,
                    |entity, pos, _| {
                        if !group.iter().any(|(e, ..)| *e == entity) {
                            let domain = domains.get(entity).map_or(Domain::Land, |m| m.0);
                            group.push((entity, pos, domain));
                        }
                    },
                );
                let mut spot_of: HashMap<Entity, (f32, f32)> = HashMap::new();
                for domain in [Domain::Land, Domain::Amphibious, Domain::Sea] {
                    let members: Vec<&(Entity, (f32, f32), Domain)> =
                        group.iter().filter(|(.., d)| *d == domain).collect();
                    let positions: Vec<(f32, f32)> =
                        members.iter().map(|(_, pos, _)| *pos).collect();
                    let spots = formation_spots(&map.0, domain, (x, z), &positions);
                    spot_of.extend(members.iter().map(|(entity, ..)| *entity).zip(spots));
                }
                for_each_unit(
                    &sim_world,
                    &mut units,
                    &entities,
                    player,
                    |entity, _, task| {
                        if let Some(mut task) = task {
                            *task = CitizenTask::idle();
                        }
                        if let Ok(mut fisher) = fishers.get_mut(entity) {
                            fisher.stop();
                        }
                        if let Ok(mut explorer) = explorers.get_mut(entity) {
                            explorer.stop();
                        }
                        let (sx, sz) = spot_of.get(&entity).copied().unwrap_or((x, z));
                        // Units that can't fight just go there.
                        if let Ok(mut fighter) = fighters.get_mut(entity) {
                            fighter.stand_down();
                            fighter.order = CombatOrder::AttackMove { x: sx, z: sz };
                        }
                        commands.entity(entity).insert(MoveTarget::new(sx, sz));
                    },
                );
            }

            GameCommand::SetStance { entities, stance } => {
                for_each_unit(
                    &sim_world,
                    &mut units,
                    &entities,
                    player,
                    |entity, _, task| {
                        // Soldiers only: a citizen has its work to go back to.
                        if task.is_some() {
                            return;
                        }
                        let Ok(mut fighter) = fighters.get_mut(entity) else {
                            return;
                        };
                        if fighter.stance == stance {
                            return;
                        }
                        fighter.stance = stance;
                        if stance == Stance::Defensive {
                            return;
                        }
                        // It no longer goes back to where it stood when
                        // the fight is over. One already walking back there
                        // from a patrol goes on with its patrol instead
                        // (left walking there, it would take that place
                        // for the patrol's end).
                        let walking_back =
                            fighter.anchor.take().is_some() && fighter.target.is_none();
                        if let (true, CombatOrder::Patrol { from, to, outbound }) =
                            (walking_back, fighter.order)
                        {
                            let (x, z) = if outbound { to } else { from };
                            commands.entity(entity).insert(MoveTarget::new(x, z));
                        }
                    },
                );
            }

            GameCommand::Patrol {
                entities,
                target_x,
                target_z,
            } => {
                let Some((x, z)) = sanitize_target(target_x, target_z) else {
                    continue;
                };
                // Soldiers only, each to its own spot in a formation, as
                // for an attack-move.
                let mut group: Vec<(Entity, (f32, f32), Domain)> = Vec::new();
                for_each_unit(
                    &sim_world,
                    &mut units,
                    &entities,
                    player,
                    |entity, pos, task| {
                        if task.is_none()
                            && fighters.contains(entity)
                            && !group.iter().any(|(e, ..)| *e == entity)
                        {
                            let domain = domains.get(entity).map_or(Domain::Land, |m| m.0);
                            group.push((entity, pos, domain));
                        }
                    },
                );
                for domain in [Domain::Land, Domain::Amphibious, Domain::Sea] {
                    let members: Vec<&(Entity, (f32, f32), Domain)> =
                        group.iter().filter(|(.., d)| *d == domain).collect();
                    let positions: Vec<(f32, f32)> =
                        members.iter().map(|(_, pos, _)| *pos).collect();
                    let spots = formation_spots(&map.0, domain, (x, z), &positions);
                    for (&&(entity, from, _), to) in members.iter().zip(spots) {
                        // Somewhere to walk to and back from.
                        if shared::distance(from.0, from.1, to.0, to.1) < PATROL_MIN {
                            continue;
                        }
                        let Ok(mut fighter) = fighters.get_mut(entity) else {
                            continue;
                        };
                        if let Ok(mut explorer) = explorers.get_mut(entity) {
                            explorer.stop();
                        }
                        fighter.stand_down();
                        fighter.order = CombatOrder::Patrol {
                            from,
                            to,
                            outbound: true,
                        };
                        commands
                            .entity(entity)
                            .remove::<(Garrisoning, Facing)>()
                            .insert(MoveTarget::new(to.0, to.1));
                    }
                }
            }

            GameCommand::Trade { caravans, to } => {
                // Only to one of the player's own finished trade posts in a
                // city, settled in (not still assimilating).
                let posts = trade_posts(
                    &game_data,
                    &territory.0,
                    buildings
                        .iter()
                        .filter(|(.., site, _, _, (_, assimilating))| {
                            site.is_none() && !assimilating
                        })
                        .map(|(sim, owner, building, pos, ..)| {
                            (
                                sim.id,
                                owner.player_id,
                                (pos.x, pos.z),
                                building.building_type,
                            )
                        }),
                );
                let Some(destination) = posts
                    .iter()
                    .find(|post| post.id == to && post.owner == player)
                    .copied()
                else {
                    continue;
                };
                if regions.is_none() || map.is_changed() {
                    *regions = Some(map.0.land_regions());
                }
                let regions = regions.as_ref().expect("worked out above");
                for_each_unit(
                    &sim_world,
                    &mut units,
                    &caravans,
                    player,
                    |entity, at, _| {
                        let Ok(mut trader) = traders.get_mut(entity) else {
                            return; // only caravans trade
                        };
                        // Not across water it can't cross (no dockyard).
                        let domain = domains.get(entity).map_or(Domain::Land, |m| m.0);
                        let reach = |post: &Post| reaches(regions, domain, at, post);
                        if !reach(&destination) {
                            return;
                        }
                        // Its other end: the post nearest it in another city.
                        let Some(home) = nearest_other(&posts, player, destination.city, at, reach)
                        else {
                            return;
                        };
                        // Where it was last paid stays: sent back there, it
                        // is paid nothing until it has been to the other end.
                        *trader = Trader {
                            home: Some(home.id),
                            away: Some(destination.id),
                            heading_away: true,
                            route_tiles: route_tiles_of(home, &destination),
                            paid_at: trader.paid_at,
                        };
                        let (x, z) = destination.approach(at);
                        commands.entity(entity).insert(MoveTarget::new(x, z));
                    },
                );
            }

            GameCommand::GrantResources { resources } => {
                if !cheats.0 {
                    bevy_log::warn!(
                        "ignored a resource grant from player {}: cheats are off in this match",
                        player.0
                    );
                    continue;
                }
                if let Some(state) = sim_world.get_player_mut(player) {
                    state.add_resources(&resources);
                }
            }

            GameCommand::Delete { entities } => {
                // In the order given; an id given twice is gone the second
                // time.
                for id in &entities {
                    let Some(entity) = sim_world.get_bevy_entity(*id) else {
                        continue;
                    };
                    let unit_type = match (units.get(entity), kinds.get(entity)) {
                        (Ok((_, _, owner, ..)), Ok((unit, _))) if owner.player_id == player => {
                            unit.unit_type
                        }
                        _ => continue,
                    };
                    remove_unit(
                        &mut commands,
                        &mut sim_world,
                        &game_data,
                        (*id, entity),
                        player,
                        unit_type,
                    );
                }
            }

            GameCommand::CancelFoundation { sites } => {
                let any = cancel_foundations(
                    &mut commands,
                    &mut sim_world,
                    &game_data,
                    &mut units,
                    &fighters,
                    &buildings,
                    player,
                    &sites,
                );
                if any {
                    // Their nodes are free for whatever is laid next.
                    claimed = claimed_nodes(&sim_world, &buildings);
                }
            }

            GameCommand::Exchange {
                market,
                resource,
                deal,
            } => {
                // At one of the player's own finished markets, settled in.
                let at_market = sim_world
                    .get_bevy_entity(market)
                    .and_then(|entity| buildings.get(entity).ok())
                    .is_some_and(|(_, owner, building, _, _, site, .., (_, assimilating))| {
                        owner.player_id == player
                            && site.is_none()
                            && !assimilating
                            && game_data
                                .building_defs
                                .for_type(building.building_type)
                                .is_some_and(|def| def.exchange)
                    });
                if !at_market {
                    continue;
                }
                exchange(&mut sim_world, &game_data, player, resource, deal);
            }

            GameCommand::ReachAge { age } => {
                if game_data
                    .tech_tree
                    .get_age(&age.0)
                    .is_some_and(|age| age.order > u32::from(rules.0.final_age))
                {
                    continue;
                }
                if !cheats.0 {
                    bevy_log::warn!(
                        "ignored an age cheat from player {}: cheats are off in this match",
                        player.0
                    );
                    continue;
                }
                reach_age(
                    &mut sim_world,
                    &game_data,
                    &mut modifiers,
                    &mut buildings,
                    player,
                    &age.0,
                );
            }

            // Only marked here: `victory_system` takes the empire off the
            // map later this tick (`combat::resign`), as it puts out the
            // conquered.
            GameCommand::Resign => {
                if let Some(state) = sim_world.get_player_mut(player) {
                    state.resigned = true;
                }
            }

            GameCommand::CancelProduction {
                building,
                queue_index,
            } => {
                for (entity, owner, _, _, queue, ..) in buildings.iter_mut() {
                    if entity.id != building || owner.player_id != player {
                        continue;
                    }
                    if let Some(item) = queue.and_then(|mut queue| queue.cancel(queue_index)) {
                        if let Some(state) = sim_world.get_player_mut(player) {
                            state.add_resources(&item.cost);
                            // Never ordered after all: the price comes down.
                            if let QueueKind::Unit(unit) = item.kind {
                                if let Some(count) = state.ordered.get_mut(&unit) {
                                    *count = count.saturating_sub(1);
                                }
                            }
                        }
                    }
                    break;
                }
            }
        }
    }
    for laid in laid_this_tick {
        ruins.clear_under(laid.occupant, current_tick);
    }
    book.write_back(&mut commands);
}

/// A building or wall ordered to wait its turn (`GameCommand::Queue`) as the
/// command that lays it now, and whether its builders are to come to it
/// after what they are doing. Any other command as it is.
fn laid_now(command: GameCommand) -> (GameCommand, bool) {
    match command {
        GameCommand::Queue {
            units: builders,
            order:
                UnitOrder::Build {
                    building_type,
                    grid_x,
                    grid_z,
                },
        } => (
            GameCommand::Build {
                builders,
                building_type,
                grid_x,
                grid_z,
            },
            true,
        ),
        GameCommand::Queue {
            units: builders,
            order: UnitOrder::BuildWall { from, to },
        } => (GameCommand::BuildWall { builders, from, to }, true),
        other => (other, false),
    }
}

/// Keep the id alongside the footprint so a dockyard can replace even
/// wall pieces laid earlier this tick, before their spawns are visible.
struct PlacedBuilding {
    occupant: Occupant,
    id: EntityId,
}

fn standing_buildings<'a>(buildings: &'a Buildings) -> impl Iterator<Item = PlacedBuilding> + 'a {
    buildings
        .iter()
        .map(|(sim, owner, b, pos, ..)| PlacedBuilding {
            id: sim.id,
            occupant: Occupant {
                x: pos.x,
                z: pos.z,
                size: b.footprint,
                kind: OccupantKind::Building(b.building_type),
                owner: Some(owner.player_id),
                claimed: false,
            },
        })
}

/// The resource nodes that workplaces have claimed.
fn claimed_nodes(
    sim_world: &SimWorld,
    buildings: &Buildings,
) -> std::collections::BTreeSet<EntityId> {
    buildings
        .iter()
        // One removed earlier this tick is still in the query.
        .filter(|(sim, ..)| sim_world.get_bevy_entity(sim.id).is_some())
        .filter_map(|(.., workplace, _)| workplace)
        .flat_map(|workplace| workplace.nodes.iter().map(|claim| claim.node))
        .collect()
}

/// Everything a new building may not overlap: every building, resource
/// node and rare resource site, and the buildings laid earlier this tick
/// (spawned through deferred commands, so the queries can't see them yet).
/// Nodes a workplace already claimed are marked, so placement rules skip
/// them.
fn occupants_now(
    sim_world: &SimWorld,
    buildings: &Buildings,
    nodes: &Query<(&SimEntity, &SimPosition, &ResourceNode)>,
    rares: &MapRares,
    (ruins, player, seen): (&crate::Ruins, PlayerId, Option<&super::Seen>),
    claimed: &std::collections::BTreeSet<EntityId>,
    laid_this_tick: &[PlacedBuilding],
) -> Vec<Occupant> {
    let mut occupants: Vec<Occupant> = standing_buildings(buildings)
        // A dockyard may already have removed pieces the query still sees.
        .filter(|b| sim_world.get_bevy_entity(b.id).is_some())
        .map(|b| b.occupant)
        .chain(nodes.iter().map(|(sim, pos, node)| Occupant {
            x: pos.x,
            z: pos.z,
            size: node.resource_type.footprint(),
            kind: OccupantKind::Resource(node.resource_type),
            owner: None,
            claimed: claimed.contains(&sim.id),
        }))
        .chain(rares.all().iter().map(|site| Occupant {
            x: site.position[0],
            z: site.position[2],
            size: shared::SITE_SIZE,
            kind: OccupantKind::Rare,
            owner: None,
            claimed: false,
        }))
        .collect();
    // Even a wall's route must not disclose an unexplored cache.
    occupants.extend(
        ruins
            .0
            .iter()
            .filter(|site| seen.is_some_and(|seen| seen.has(site.tile)))
            .filter_map(|site| site.ground(player)),
    );
    occupants.extend(laid_this_tick.iter().map(|laid| laid.occupant));
    occupants
}

/// Run `f` for each of `ids` that is a unit owned by `player`, with its
/// entity, position and citizen task (if it is a citizen).
fn for_each_unit(
    sim_world: &SimWorld,
    units: &mut Units,
    ids: &[EntityId],
    player: PlayerId,
    mut f: impl FnMut(Entity, (f32, f32), Option<Mut<CitizenTask>>),
) {
    for id in ids {
        let Some(entity) = sim_world.get_bevy_entity(*id) else {
            continue;
        };
        if let Ok((entity, _, owner, pos, task)) = units.get_mut(entity) {
            if owner.player_id == player {
                f(entity, (pos.x, pos.z), task);
            }
        }
    }
}

/// A building owned by `player`: its position, definition, whether it is
/// still under construction, and its workplace if it has one.
fn own_building<'a, 'b>(
    sim_world: &SimWorld,
    buildings: &'b Buildings,
    game_data: &'a GameData,
    id: EntityId,
    player: PlayerId,
) -> Option<(
    (f32, f32),
    &'a shared::BuildingDef,
    bool,
    Option<&'b Workplace>,
)> {
    let entity = sim_world.get_bevy_entity(id)?;
    let (_, owner, building, pos, _, site, _, workplace, _) = buildings.get(entity).ok()?;
    if owner.player_id != player {
        return None;
    }
    let def = game_data.building_defs.for_type(building.building_type)?;
    Some(((pos.x, pos.z), def, site.is_some(), workplace))
}

/// Queue `unit_type` at a building that trains it, if the player can pay
/// and has room. A unit that works inside the building that trains it (a
/// scholar) also needs room there: `inside_now` are already in it. So does a
/// squadron, whose home it will be: it is home to `housed` already.
fn queue_unit(
    sim_world: &mut SimWorld,
    game_data: &GameData,
    buildings: &mut Buildings,
    building_id: EntityId,
    player: PlayerId,
    (unit_type, tier): (UnitType, u8),
    (inside_now, housed): (u32, u32),
) {
    // At the player's tier: its price and training time.
    let Some(def) = game_data.unit_defs.for_player(player, unit_type, tier) else {
        return;
    };

    // Population already committed to this player's production queues.
    let queued_population: u32 = buildings
        .iter()
        .filter(|(_, owner, ..)| owner.player_id == player)
        .filter_map(|(_, _, _, _, queue, ..)| queue)
        .flat_map(|queue| queue.items.iter())
        .map(|item| item.population)
        .sum();

    for (entity, owner, building, _, queue, site, _, _, (_, assimilating)) in buildings.iter_mut() {
        if entity.id != building_id || assimilating {
            continue;
        }
        let trains = game_data
            .building_defs
            .for_type(building.building_type)
            .is_some_and(|b| b.trains.contains(&unit_type));
        let Some(mut queue) = queue else {
            return;
        };
        if owner.player_id != player || site.is_some() || !trains || !queue.can_queue() {
            return;
        }
        let room_inside = game_data
            .building_defs
            .for_type(building.building_type)
            .and_then(|b| b.work)
            .filter(|work| work.workers == unit_type)
            .is_none_or(|work| {
                let queued = queue
                    .items
                    .iter()
                    .filter(|item| item.kind == QueueKind::Unit(unit_type))
                    .count() as u32;
                inside_now + queued < work.slots
            });
        let berth = def.flight.is_none() || {
            let queued = queue
                .items
                .iter()
                .filter(|item| item.kind == QueueKind::Unit(unit_type))
                .count() as u32;
            housed + queued < crate::systems::berths(game_data, Some(building))
        };
        if !room_inside || !berth {
            return;
        }
        let room = sim_world.get_player(player).is_some_and(|state| {
            state.population + queued_population + def.population <= state.population_cap
        });
        if !room {
            return;
        }
        let Some(state) = sim_world.get_player_mut(player) else {
            return;
        };
        let item = ProductionItem::unit(def, def.cost_for(state.ordered(unit_type)));
        if state.spend(&item.cost) {
            *state.ordered.entry(unit_type).or_default() += 1;
            queue.queue(item);
        }
        return;
    }
}

/// The age cheat ([`GameCommand::ReachAge`]): take `player` through every
/// age up to `age`, researching its Library levels on the way,
/// as if each advance and each technology had just finished. Research queued
/// for any of it is cancelled and refunded, so it never finishes a second
/// time. An unknown age, or one before the player's own, changes nothing.
fn reach_age(
    sim_world: &mut SimWorld,
    game_data: &GameData,
    modifiers: &mut PlayerModifiers,
    buildings: &mut Buildings,
    player: PlayerId,
    age: &str,
) {
    let tree = &game_data.tech_tree;
    let (Some(target), Some(state)) = (tree.get_age(age), sim_world.get_player_mut(player)) else {
        return;
    };
    if !tree.age_reached(age, &state.current_age.0) {
        return;
    }
    let mut ages: Vec<_> = tree
        .ages
        .iter()
        .filter(|a| a.order <= target.order)
        .collect();
    ages.sort_by_key(|a| a.order);
    for step in ages {
        // Into the age (a no-op for one already reached), then its research,
        // in file order, which puts each line's levels in order.
        super::production::complete_research(state, &step.id, game_data, modifiers);
        for tech in tree
            .techs
            .iter()
            .filter(|tech| tech.library_level())
            .filter(|tech| tree.age_of_tech(tech).id == step.id)
        {
            super::production::complete_research(state, &tech.id, game_data, modifiers);
        }
    }

    // Queued research that is now done: refunded and taken off.
    let done = |id: &str| {
        tree.get_age(id).map_or_else(
            || state.researched_techs.iter().any(|t| t == id),
            |queued| queued.order <= target.order,
        )
    };
    let mut refund = ResourceBundle::ZERO;
    for (_, owner, _, _, queue, ..) in buildings.iter_mut() {
        let Some(mut queue) = queue.filter(|_| owner.player_id == player) else {
            continue;
        };
        let moot =
            |item: &ProductionItem| matches!(&item.kind, QueueKind::Research(id) if done(id));
        if !queue.items.iter().any(moot) {
            continue;
        }
        queue.items.retain(|item| {
            if moot(item) {
                refund += item.cost;
            }
            !moot(item)
        });
    }
    state.add_resources(&refund);
}

/// Queue a technology, or the next age, at the player's discounted price.
/// `building_id` names a finished building of the kind it is researched at
/// (ages and the library lines at a library, a granary's upgrades at a
/// granary), but research is the player's, not that building's: it goes to
/// whichever of their buildings of the kind has the shortest queue (the one
/// named on a tie, then the lowest id), so two libraries research two
/// things at once. `research_sharing_system` hands on what still waits.
fn research(
    sim_world: &mut SimWorld,
    game_data: &GameData,
    buildings: &mut Buildings,
    building_id: EntityId,
    player: PlayerId,
    id: &str,
    discount: u32,
    rules: shared::MatchRules,
) {
    let Some(state) = sim_world.get_player(player) else {
        return;
    };
    // Nothing may be researched twice, including while already queued.
    let queued = buildings
        .iter()
        .filter(|(_, owner, ..)| owner.player_id == player)
        .filter_map(|(_, _, _, _, queue, ..)| queue)
        .flat_map(|queue| queue.items.iter())
        .any(|item| item.kind == QueueKind::Research(id.to_owned()));
    if queued {
        return;
    }
    let tree = &game_data.tech_tree;
    if let Some(age) = tree.get_age(id) {
        let current = tree.get_age(&state.current_age.0).map_or(0, |a| a.order);
        // One age at a time, once enough of this age's Library research is done.
        let short = tree.advance_needs(&state.current_age.0, age, &state.researched_techs);
        if age.order > u32::from(rules.final_age) || age.order != current + 1 || short.is_some() {
            return;
        }
    } else if !tree.can_research(id, &state.current_age.0, &state.researched_techs) {
        return;
    }
    let (Some(place), Some((cost, ticks))) =
        (tree.researched_at(id), tree.research_price(id, discount))
    else {
        return;
    };
    let item = ProductionItem::research(id, cost, rules.research_ticks(ticks));

    // The player's finished, settled buildings that research it, each with
    // how much waits there and whether it has room for more.
    let mut named = false;
    let mut seat: Option<(usize, bool, EntityId)> = None;
    for (entity, owner, building, _, queue, site, researcher, _, (_, assimilating)) in
        buildings.iter()
    {
        let Some(queue) = queue else {
            continue;
        };
        if owner.player_id != player
            || site.is_some()
            || researcher.is_none()
            || building.building_type != place
            || assimilating
        {
            continue;
        }
        let here = entity.id == building_id;
        named |= here;
        if queue.can_queue() {
            let key = (queue.items.len(), !here, entity.id);
            if seat.is_none_or(|best| key < best) {
                seat = Some(key);
            }
        }
    }
    // The order must name one of them, and one of them must have room.
    let (true, Some((.., seat))) = (named, seat) else {
        return;
    };
    for (entity, _, _, _, queue, ..) in buildings.iter_mut() {
        if entity.id != seat {
            continue;
        }
        let Some(mut queue) = queue else {
            return;
        };
        let paid = sim_world
            .get_player_mut(player)
            .is_some_and(|state| state.spend(&item.cost));
        if paid {
            queue.queue(item);
        }
        return;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_finite_targets_are_rejected() {
        assert_eq!(sanitize_target(f32::NAN, 0.0), None);
        assert_eq!(
            sanitize_target(1.0e9, -1.0e9),
            Some((WORLD_HALF_EXTENT, -WORLD_HALF_EXTENT))
        );
    }
}

/// A trade at the market ([`GameCommand::Exchange`]): a lot of `resource`
/// bought or sold for gold, moving its price for everyone. Refused, changing
/// nothing, if the player can't pay or has no room for what they get.
pub(crate) fn exchange(
    sim_world: &mut SimWorld,
    game_data: &GameData,
    player: PlayerId,
    resource: shared::ResourceType,
    deal: shared::Deal,
) -> bool {
    let market = sim_world.market;
    let Some(state) = sim_world.get_player_mut(player) else {
        return false;
    };
    if !game_data.market_trades(&state.current_age, resource) {
        return false;
    }
    let Some(gold) = market.gold_for(resource, deal) else {
        return false;
    };
    let mut goods = shared::ResourceBundle::ZERO;
    goods.set(resource, shared::LOT);
    let mut money = shared::ResourceBundle::ZERO;
    money.set(shared::ResourceType::Gold, gold);
    let (pay, get) = match deal {
        shared::Deal::Buy => (money, goods),
        shared::Deal::Sell => (goods, money),
    };
    // All of it must fit: nothing is bought only to be thrown away.
    let room = shared::ResourceType::ALL
        .iter()
        .all(|&r| get.get(r) == 0 || state.resources.get(r) + get.get(r) <= state.storage.get(r));
    if !room || !state.spend(&pay) {
        return false;
    }
    state.add_resources(&get);
    sim_world.market.trade(resource, deal);
    true
}
