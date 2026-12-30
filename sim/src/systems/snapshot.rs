//! Snapshot generation system

use bevy_ecs::{prelude::*, query::QueryData};
use std::collections::BTreeMap;

use shared::{
    AirBaseState, AirPhase, AirState, CitizenActivity, CitizenState, CombatState, EntityId,
    EntitySnapshot, EntityType, FishingState, PlayerId, PlayerSnapshot, ProductionQueueState,
    QueueItem, ResourceType, StandingOrders, StateHasher, TradeState, UnitType, WaitingOrders,
    WorkplaceState, WorldSnapshot,
};

use crate::{
    components::*,
    data::{GameData, PlayerModifiers},
    rng::SimRng,
    systems::{AiPlayers, Exploration, PathWork, Roads},
    world::{EntityIdGenerator, MapNodes, MapRares, SimWorld, WorldMap},
    SnapshotEvent, TickScheduler,
};

/// What the snapshot and both parts of its hidden state need from an
/// entity. They all go in id order, even when only some of them apply.
#[derive(QueryData)]
pub struct SnapshotRow {
    sim_entity: &'static SimEntity,
    pos: Option<&'static SimPosition>,
    owner: Option<&'static Owner>,
    health: Option<&'static Health>,
    selected: Option<&'static Selected>,
    unit: Option<&'static Unit>,
    building: Option<&'static Building>,
    task: Option<&'static CitizenTask>,
    queue: Option<&'static ProductionQueue>,
    site: Option<&'static UnderConstruction>,
    workplace: Option<&'static Workplace>,
    fisher: Option<&'static Fisher>,
    inside: Option<&'static Inside>,
    explorer: Option<&'static Explorer>,
    combatant: Option<&'static Combatant>,
    assimilating: Option<&'static Assimilating>,
    tower: Option<&'static Tower>,
    trader: Option<&'static Trader>,
    facing: Option<&'static Facing>,
    vocation: Option<&'static Vocation>,
    merchant: Option<&'static Merchant>,
    waiting: Option<&'static OrderQueue>,
    squadron: Option<&'static Squadron>,
    base: Option<&'static AirBase>,
    airborne: Has<Airborne>,
    move_target: Option<&'static MoveTarget>,
    velocity: Option<&'static Velocity>,
    combat: Option<&'static CombatStats>,
    path: Option<&'static Path>,
    repath: Has<Repath>,
    mobility: Option<&'static Mobility>,
    idle: Option<&'static IdleTicks>,
    path_due: Option<&'static PathDue>,
    unreached: Has<Unreached>,
    last_hit: Option<&'static LastHit>,
    levy: Option<&'static Levy>,
    garrisoning: Option<&'static Garrisoning>,
}

impl SnapshotRowItem<'_, '_> {
    fn has_fight_state(&self) -> bool {
        self.combatant.is_some()
            || self.last_hit.is_some()
            || self.assimilating.is_some()
            || self.levy.is_some()
            || self.tower.is_some()
            || self.garrisoning.is_some()
            || self.facing.is_some()
            || self.squadron.is_some()
            || self.base.is_some()
    }
}

/// Hash the authoritative state that [`WorldSnapshot`] does not carry.
///
/// When a component or resource gains state that affects later ticks, add it
/// here (or to the snapshot) so a divergence is caught by checkpoint hashes.
#[allow(clippy::too_many_arguments)]
fn hidden_state_digest(
    rows: &[(EntityId, &SnapshotRowItem)],
    nodes: &MapNodes,
    rares: &MapRares,
    sim_world: &SimWorld,
    rng: &SimRng,
    id_gen: &EntityIdGenerator,
    modifiers: &PlayerModifiers,
    map: &WorldMap,
    ai: &AiPlayers,
    exploration: &Exploration,
    roads: &Roads,
    path_work: &PathWork,
    encounter: Option<&crate::conquest::encounter::Encounter>,
) -> u64 {
    let mut h = StateHasher::new();
    h.u64(map.0.digest());
    // The nodes never change, so their digest is worked out as they are
    // placed and not again.
    h.u64(nodes.digest());
    h.u64(rares.digest());
    // Roads speed units up and steer their paths.
    h.u64(roads.network().digest());

    h.len(rows.len());
    for &(_, row) in rows {
        let SnapshotRowItem {
            sim_entity,
            move_target,
            velocity,
            unit,
            task,
            combat,
            site,
            workplace,
            queue,
            path,
            repath,
            mobility,
            fisher,
            idle,
            explorer,
            trader,
            merchant,
            path_due,
            unreached,
            waiting,
            ..
        } = *row;
        h.option(merchant, |h, merchant| {
            h.option(merchant.site, |h, id| h.u64(id.0));
            h.u8(merchant.spot);
            h.u32(merchant.setting_up);
            h.bool(merchant.deployed);
            h.u32(merchant.milli);
        });
        h.option(trader, |h, trader| {
            h.option(trader.home, |h, id| h.u64(id.0));
            h.option(trader.away, |h, id| h.u64(id.0));
            h.bool(trader.heading_away);
            h.u32(trader.route_tiles);
            h.option(trader.paid_at, |h, id| h.u64(id.0));
        });
        h.option(idle, |h, idle| h.u32(idle.0));
        h.option(explorer, |h, explorer| {
            let tile = |h: &mut StateHasher, (x, z): (i32, i32)| {
                h.i32(x);
                h.i32(z);
            };
            h.bool(explorer.exploring);
            h.option(explorer.goal, tile);
            h.option(explorer.leg, tile);
            h.u32(explorer.steps);
            h.u8(explorer.stalls);
            h.len(explorer.skipped.len());
            for &cell in &explorer.skipped {
                tile(h, cell);
            }
            h.bool(explorer.retried);
        });
        h.option(mobility, |h, mobility| h.u8(mobility.0 as u8));
        h.option(fisher, |h, fisher| {
            h.u32(fisher.food_milli);
            h.u32(fisher.gold_milli);
        });
        h.u64(sim_entity.id.0);
        h.option(move_target, |h, target| {
            h.f32(target.x);
            h.f32(target.z);
            h.bool(target.stop_on_arrival);
        });
        h.option(velocity, |h, velocity| {
            h.f32(velocity.x);
            h.f32(velocity.z);
        });
        h.option(unit, |h, unit| {
            h.u8(unit.tier);
            h.f32(unit.move_speed);
        });
        h.option(task, |h, task| {
            match task.task {
                Task::Idle => h.u8(0),
                Task::Build(site) => {
                    h.u8(1);
                    h.u64(site.0);
                }
                Task::Work { building, slot } => {
                    h.u8(2);
                    h.u64(building.0);
                    h.u32(slot);
                }
                Task::Repair(building) => {
                    h.u8(3);
                    h.u64(building.0);
                }
                Task::Shelter { city, work, until } => {
                    h.u8(4);
                    h.u64(city.0);
                    h.option(work, |h, id| h.u64(id.0));
                    h.u64(until);
                }
            }
            h.f32(task.goal.0);
            h.f32(task.goal.1);
            h.f32(task.facing.0);
            h.f32(task.facing.1);
            h.bool(task.arrived);
        });
        h.option(combat, |h, combat| {
            h.u32(combat.attack_damage);
            h.f32(combat.attack_range);
            h.u32(combat.attack_cooldown);
            h.u32(combat.cooldown_remaining);
            h.u32(combat.armor);
        });
        h.option(site, |h, site| {
            h.u32(site.progress);
            h.u32(site.total);
        });
        h.option(workplace, |h, workplace| {
            h.u32(workplace.milli_per_tick);
            h.u32(workplace.accumulator);
            // Where each claimed node's worker stands (the nodes themselves
            // are in the snapshot).
            h.len(workplace.nodes.len());
            for claim in &workplace.nodes {
                h.f32(claim.stand.0);
                h.f32(claim.stand.1);
                h.option(claim.second, |h, (x, z)| {
                    h.f32(x);
                    h.f32(z);
                });
            }
        });
        h.option(path, |h, path| {
            h.len(path.waypoints.len());
            for &(x, z) in &path.waypoints {
                h.f32(x);
                h.f32(z);
            }
            h.option(path.escape, |h, (x, z)| {
                h.i32(x);
                h.i32(z);
            });
        });
        h.bool(repath);
        h.option(path_due, |h, due| h.u64(due.since));
        h.bool(unreached);
        // The orders waiting are in the snapshot; the unit's own place in
        // each is not. A unit with none adds nothing.
        if let Some(waiting) = waiting {
            h.u8(0xB3);
            for waiting in &waiting.0 {
                h.option(waiting.spot, |h, (x, z)| {
                    h.f32(x);
                    h.f32(z);
                });
            }
        }
        h.option(queue, |h, queue| {
            h.len(queue.max_size);
            for item in &queue.items {
                for resource in ResourceType::ALL {
                    h.u32(item.cost.get(resource));
                }
                h.u32(item.population);
                h.u32(item.bonus_carry);
            }
        });
    }

    // Who is fighting whom and under what orders, who last struck each
    // building, whom each captured building was taken from, when each
    // wonder that raises soldiers sends out the next, whom each castle is
    // shooting at and when it next shoots, and which castle each soldier on
    // its way to a garrison is making for.
    let fighting = rows.iter().filter(|(_, row)| row.has_fight_state());
    h.len(fighting.clone().count());
    for &(_, row) in fighting {
        let SnapshotRowItem {
            sim_entity,
            combatant,
            last_hit,
            assimilating,
            levy,
            tower,
            garrisoning,
            facing,
            squadron,
            base,
            airborne,
            ..
        } = *row;
        h.u64(sim_entity.id.0);
        h.option(combatant, |h, c| {
            match c.order {
                CombatOrder::None => h.u8(0),
                CombatOrder::Attack(target) => {
                    h.u8(1);
                    h.u64(target.0);
                }
                CombatOrder::AttackMove { x, z } => {
                    h.u8(2);
                    h.f32(x);
                    h.f32(z);
                }
                CombatOrder::Patrol { from, to, outbound } => {
                    h.u8(3);
                    for (x, z) in [from, to] {
                        h.f32(x);
                        h.f32(z);
                    }
                    h.bool(outbound);
                }
            }
            h.u8(c.stance as u8);
            h.option(c.target, |h, target| h.u64(target.0));
            let point = |h: &mut StateHasher, (x, z): (f32, f32)| {
                h.f32(x);
                h.f32(z);
            };
            h.option(c.anchor, point);
            h.option(c.chase, point);
            h.u32(c.strikes);
            h.bool(c.in_range);
            h.option(c.provoked_by, |h, unit| h.u64(unit.0));
            h.option(c.flak, |h, unit| h.u64(unit.0));
            h.u32(c.flak_cooldown);
        });
        h.option(last_hit, |h, hit| h.u8(hit.0 .0));
        h.option(assimilating, |h, a| h.u8(a.from.0));
        h.option(levy, |h, levy| {
            h.u32(levy.every);
            h.u32(levy.ticks_left);
        });
        h.option(tower, |h, tower| {
            h.option(tower.target, |h, target| h.u64(target.0));
            h.u32(tower.cooldown);
            h.u32(tower.strikes);
        });
        h.option(garrisoning, |h, garrisoning| h.u64(garrisoning.0 .0));
        h.option(facing, |h, facing| {
            for value in [
                facing.spot.0,
                facing.spot.1,
                facing.toward.0,
                facing.toward.1,
            ] {
                h.f32(value);
            }
        });
        h.option(squadron, |h, squadron| {
            let point = |h: &mut StateHasher, (x, z): (f32, f32)| {
                h.f32(x);
                h.f32(z);
            };
            h.option(squadron.base, |h, base| h.u64(base.0));
            match squadron.mission {
                Mission::None => h.u8(0),
                Mission::Raid { place, target } => {
                    h.u8(1);
                    point(h, place);
                    h.option(target, |h, target| h.u64(target.0));
                }
                Mission::Cover { place } => {
                    h.u8(2);
                    point(h, place);
                }
                Mission::Intercept => h.u8(3),
                Mission::Return => h.u8(4),
            }
            h.u32(squadron.rearm);
            h.u32(squadron.hold);
            point(h, squadron.heading);
            h.bool(squadron.laden);
            h.option(squadron.foe, |h, foe| h.u64(foe.0));
            h.u32(squadron.fuel);
            h.u32(squadron.strikes);
            h.option(squadron.struck, |h, struck| h.u64(struck.0));
            h.bool(airborne);
        });
        h.option(base, |h, base| {
            h.option(base.cover, |h, (x, z)| {
                h.f32(x);
                h.f32(z);
            });
        });
    }

    for value in rng.fingerprint() {
        h.u64(value);
    }
    h.u64(id_gen.current_id());

    // `players` is ordered by id.
    for player in sim_world.players.values() {
        let mods = modifiers.get(PlayerId(player.id.0));
        h.u8(player.id.0);
        for resource in ResourceType::ALL {
            h.i32(mods.gather_rate_bonus.get(&resource).copied().unwrap_or(0));
        }
        h.i32(mods.build_speed_bonus);
        h.i32(mods.production_speed_bonus);
        h.i32(mods.unit_hp_bonus);
        h.i32(mods.unit_attack_bonus);
        for resource in ResourceType::ALL {
            h.u32(mods.boost_bonus(resource));
        }
        h.u32(mods.city_limit_bonus);
        h.u32(mods.border_bonus);
        h.u32(mods.storage_bonus);
        h.u32(mods.research_discount);
        for resource in ResourceType::ALL {
            h.u32(mods.tribute.get(resource));
        }
        h.u32(mods.attrition_bonus);
        for unit in UnitType::ALL {
            h.u8(mods.tier(unit));
        }
        h.u32(mods.city_border_bonus);
        h.u32(mods.city_range_bonus);
        h.u32(mods.city_hp_bonus);
        h.u32(mods.tax_percent);
        h.u32(mods.trade_bonus);
        h.u32(mods.healing);
        h.bool(mods.no_attrition);
        h.bool(mods.reveals_map);
        for unit in UnitType::ALL {
            h.u32(mods.attack_percent.get(&unit).copied().unwrap_or(0));
            h.u32(mods.armor(unit));
            h.u32(mods.speed_percent.get(&unit).copied().unwrap_or(0));
        }
        h.u32(mods.water_speed_percent);
        // Preserve earlier replay checkpoints until a project is finished.
        if mods.library_projects != 0 {
            h.u8(0xB3);
            h.u8(mods.library_projects);
        }
        // Persists even when there is no gate in the snapshot.
        if !player.gate_upgrades.is_empty() {
            h.u8(0xB2);
            h.len(player.gate_upgrades.len());
            for kind in &player.gate_upgrades {
                h.u8(*kind as u8);
            }
        }
    }
    // Matches won and lost are in the snapshot's player list.

    // Which players the computer controls, how far each has got through its
    // command sequence, and when and how it will next decide.
    for controller in ai.fingerprint() {
        for value in controller {
            h.u64(value);
        }
    }

    // What each player has seen of the map: exploring scouts go by it.
    for player in exploration.fingerprint() {
        for value in player {
            h.u64(value);
        }
    }

    // How much path searching each player's units are behind by: a unit
    // waits for its path while that is too much.
    let behind = path_work.saved();
    h.len(behind.len());
    for (player, cells) in behind {
        h.u8(player.0);
        h.u32(cells);
    }

    if let Some(encounter) = encounter {
        encounter.hash_into(&mut h);
    }
    h.finish()
}

/// A squadron as the snapshot shows it.
fn air_state(squadron: &Squadron, airborne: bool) -> AirState {
    let phase = match squadron.mission {
        _ if !airborne && squadron.rearm > 0 => AirPhase::Rearming,
        _ if !airborne => AirPhase::Ready,
        Mission::Raid { .. } => AirPhase::Raiding,
        Mission::Cover { .. } => AirPhase::Covering,
        Mission::Intercept => AirPhase::Intercepting,
        Mission::Return | Mission::None => AirPhase::Returning,
    };
    AirState {
        base: squadron.base,
        phase,
        target: match squadron.mission {
            Mission::Raid { target, .. } if airborne => target,
            _ => squadron.foe,
        },
        place: match squadron.mission {
            Mission::Raid { place, .. } | Mission::Cover { place } if airborne => {
                Some([place.0, place.1])
            }
            _ => None,
        },
        heading: [squadron.heading.0, squadron.heading.1],
        ticks_left: match phase {
            AirPhase::Rearming => squadron.rearm,
            AirPhase::Covering => squadron.fuel,
            AirPhase::Returning if squadron.base.is_none() => squadron.fuel,
            _ => 0,
        },
        laden: squadron.laden,
    }
}

/// Generate a world snapshot for rendering
#[allow(deprecated)]
pub fn generate_snapshot(
    tick: Res<TickScheduler>,
    setup: Option<Res<crate::world::Setup>>,
    sim_world: Res<SimWorld>,
    // Resource nodes are part of the map (`MapNodes`), not of the snapshot:
    // the query skips them.
    entities: Query<SnapshotRow, Without<ResourceNode>>,
    nodes: Res<MapNodes>,
    (rares, ruins): (Res<MapRares>, Res<crate::Ruins>),
    rng: Res<SimRng>,
    id_gen: Res<EntityIdGenerator>,
    modifiers: Res<PlayerModifiers>,
    map: Res<WorldMap>,
    ai: Res<AiPlayers>,
    exploration: Res<Exploration>,
    (roads, path_work, game_data): (Res<Roads>, Res<PathWork>, Res<GameData>),
    encounter: Option<Res<crate::conquest::encounter::Encounter>>,
    mut snapshot_events: bevy_ecs::message::MessageWriter<SnapshotEvent>,
) {
    let mut snapshot = WorldSnapshot::new(tick.tick());
    snapshot.market = sim_world.market;
    snapshot.ruins.clone_from(&ruins.0);
    snapshot.missiles = sim_world.missiles.clone();
    snapshot.naval_fire.clone_from(&sim_world.naval_fire);
    // Read the components once. Sort just the ids and references, so no
    // wide row or finished entity snapshot has to move.
    let rows: Vec<_> = entities.iter().collect();
    let mut ordered: Vec<_> = rows.iter().map(|row| (row.sim_entity.id, row)).collect();
    ordered.sort_unstable_by_key(|&(id, _)| id);
    snapshot.entities.reserve(rows.len());

    // Citizens assigned to each workplace, working or on their way.
    let mut workers: BTreeMap<EntityId, u32> = BTreeMap::new();
    for row in &rows {
        if row.pos.is_none() {
            continue;
        }
        if let Some(CitizenTask {
            task: Task::Work { building, .. },
            ..
        }) = row.task
        {
            *workers.entry(*building).or_default() += 1;
        }
        // Scholars inside their university work there.
        if let Some(inside) = row.inside {
            *workers.entry(inside.0).or_default() += 1;
        }
    }

    // Collect entity snapshots and waiting orders in id order.
    for &(_, row) in &ordered {
        let SnapshotRowItem {
            sim_entity,
            pos: Some(pos),
            owner,
            health,
            selected,
            unit,
            building,
            task,
            queue,
            site,
            workplace,
            fisher,
            inside,
            explorer,
            combatant,
            assimilating,
            tower,
            trader,
            facing,
            vocation,
            merchant,
            waiting,
            squadron,
            base,
            airborne,
            ..
        } = *row
        else {
            // A position is needed to draw an entity, but not to hash it.
            continue;
        };
        if let Some(waiting) = waiting.filter(|waiting| !waiting.0.is_empty()) {
            snapshot.waiting.push(WaitingOrders {
                unit: sim_entity.id,
                orders: waiting.0.iter().map(|waiting| waiting.order).collect(),
            });
        }
        let entity_type = if let Some(u) = unit {
            EntityType::Unit(u.unit_type)
        } else if let Some(b) = building {
            EntityType::Building(b.building_type)
        } else {
            continue;
        };

        let entity_snapshot = EntitySnapshot {
            id: sim_entity.id,
            entity_type,
            position: pos.to_array(),
            owner: owner.map(|o| o.player_id),
            health: health.map(|h| (h.current, h.max)),
            selected_by: selected.map(|s| s.by_players.clone()).unwrap_or_default(),
            citizen: task.map(|task| CitizenState {
                activity: match (task.task, task.arrived) {
                    (Task::Idle, _) => CitizenActivity::Idle,
                    (Task::Build(_), false) => CitizenActivity::ToSite,
                    (Task::Build(_), true) => CitizenActivity::Building,
                    (Task::Work { .. }, false) => CitizenActivity::ToWork,
                    (Task::Work { .. }, true) => CitizenActivity::Working,
                    // Mending looks like building.
                    (Task::Repair(_), false) => CitizenActivity::ToSite,
                    (Task::Repair(_), true) => CitizenActivity::Building,
                    (Task::Shelter { .. }, false) => CitizenActivity::ToShelter,
                    (Task::Shelter { .. }, true) => CitizenActivity::Sheltered,
                },
                building: task.building(),
                facing: (inside.is_none() && task.arrived && task.building().is_some())
                    .then_some([task.facing.0, task.facing.1]),
            }),
            production_queue: queue.map(|q| ProductionQueueState {
                rally: q.rally,
                items: q
                    .items
                    .iter()
                    .map(|item| QueueItem {
                        kind: item.kind.clone(),
                        ticks_remaining: item.ticks_remaining,
                        total_ticks: item.total_ticks,
                    })
                    .collect(),
            }),
            construction: site.map(|site| site.fraction()),
            workplace: workplace.map(|workplace| WorkplaceState {
                resource: workplace.resource,
                workers: workers.get(&sim_entity.id).copied().unwrap_or(0),
                slots: workplace.slots,
                city_boost: workplace.city_boost,
                nodes: workplace.nodes.iter().map(|claim| claim.node).collect(),
            }),
            fishing: fisher.and_then(|fisher| {
                fisher.node.map(|node| FishingState {
                    node,
                    casting: fisher.casting,
                })
            }),
            inside: inside.map(|inside| inside.0),
            exploring: explorer.is_some_and(|explorer| explorer.exploring),
            combat: combatant
                .and_then(|c| {
                    // The aircraft it shoots at (a ship meanwhile, soldiers
                    // while nobody else is in their reach), or else whom it
                    // is fighting or after.
                    let (target, in_range) = match (c.flak, c.target) {
                        (Some(flak), _) => (flak, true),
                        (None, Some(target)) => (target, c.in_range),
                        (None, None) => return None,
                    };
                    Some(CombatState {
                        target,
                        strikes: c.strikes,
                        in_range,
                    })
                })
                // A castle shoots only what is in its reach.
                .or_else(|| {
                    tower.and_then(|t| {
                        t.target.map(|target| CombatState {
                            target,
                            strikes: t.strikes,
                            in_range: true,
                        })
                    })
                })
                // What a squadron last let go at.
                .or_else(|| {
                    let squadron = squadron.filter(|_| airborne)?;
                    squadron.struck.map(|target| CombatState {
                        target,
                        strikes: squadron.strikes,
                        in_range: true,
                    })
                }),
            assimilating: assimilating.map(|a| a.ticks_left),
            trade: trader.and_then(|trader| {
                Some(TradeState {
                    home: trader.home?,
                    away: trader.away?,
                    heading_away: trader.heading_away,
                })
            }),
            // Standing on its spot in a formation, and not fighting.
            facing: facing
                .filter(|facing| {
                    let (dx, dz) = (pos.x - facing.spot.0, pos.z - facing.spot.1);
                    dx * dx + dz * dz <= ON_SPOT * ON_SPOT
                        && combatant.is_none_or(|c| c.target.is_none())
                })
                .map(|facing| [facing.toward.0, facing.toward.1]),
            vocation: vocation.map(|was| was.0),
            // A soldier's: a citizen takes neither a stance nor a patrol.
            standing: combatant
                .filter(|_| unit.is_some() && task.is_none())
                .map(|c| StandingOrders {
                    stance: c.stance,
                    patrol: c.patrol().map(|ends| ends.map(|(x, z)| [x, z])),
                }),
            merchant: merchant.and_then(|m| {
                m.site.map(|site| shared::MerchantState {
                    site,
                    deployed: m.deployed,
                })
            }),
            gate_upgrades: if entity_type == EntityType::Building(shared::BuildingType::Gate)
                && site.is_none()
            {
                owner
                    .and_then(|o| sim_world.get_player(o.player_id))
                    .map_or_else(Vec::new, |player| player.gate_upgrades.clone())
            } else {
                Vec::new()
            },
            air: squadron.map(|squadron| air_state(squadron, airborne)),
            air_base: base.filter(|_| site.is_none()).map(|base| AirBaseState {
                squadrons: crate::systems::berths(&game_data, building),
                cover: base.cover.map(|(x, z)| [x, z]),
            }),
        };

        snapshot.entities.push(entity_snapshot);
    }

    // Collect player snapshots
    for (_, player) in sim_world.players.iter() {
        let player_snapshot = PlayerSnapshot {
            id: player.id,
            resources: player.resources,
            population: player.population,
            population_cap: player.population_cap,
            current_age: player.current_age.clone(),
            researched_techs: player.researched_techs.clone(),
            storage: player.storage,
            income: player.income,
            ordered: player
                .ordered
                .iter()
                .map(|(unit, count)| (*unit, *count))
                .collect(),
            status: player.status,
            capital: player.capital,
            land_share: player.land_share,
            settled_share: player.settled_share,
            wins_at: player.wins_at,
            classic: player.classic,
            trade_roads: player.trade_roads.iter().copied().collect(),
            ruler: player.ruler.clone(),
            rares: player.rares.clone(),
            looted: player.looted,
            goals: player.goals.clone(),
            resigned: player.resigned,
        };
        snapshot.players.push(player_snapshot);
    }

    snapshot.players.sort_by_key(|p| p.id.0);

    snapshot.sim_digest = hidden_state_digest(
        &ordered,
        &nodes,
        &rares,
        &sim_world,
        &rng,
        &id_gen,
        &modifiers,
        &map,
        &ai,
        &exploration,
        &roads,
        &path_work,
        encounter.as_deref(),
    );

    // Preserve the checkpoint hashes of every pre-rules match. Even at
    // tick zero, different clocks, ceilings and rates must be detectable.
    if let Some(setup) = setup {
        let rules = setup.0.rules;
        let classic = setup.0.victory == shared::VictoryCondition::Classic;
        if classic || rules != shared::MatchRules::default() {
            let mut h = StateHasher::new();
            h.u64(snapshot.sim_digest);
            h.u8(setup.0.victory as u8);
            h.u8(rules.start_age);
            h.u8(rules.final_age);
            h.u8(rules.stock as u8);
            h.u8(rules.peace as u8);
            h.bool(rules.fast_economy);
            snapshot.sim_digest = h.finish();
        }
    }
    snapshot_events.write(SnapshotEvent { snapshot });
}
