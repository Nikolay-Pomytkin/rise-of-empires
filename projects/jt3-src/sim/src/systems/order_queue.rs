//! Orders that wait their turn (`GameCommand::Queue`).
//!
//! - `process_commands` adds an order to the end of each unit's
//!   [`OrderQueue`], and drops the queue when the unit gets an order that
//!   doesn't wait. A building or wall is laid and paid for as it is ordered,
//!   and only the work waits.
//! - [`next_orders_system`] runs before it, on the world as the last tick
//!   left it. A unit that is done gets its next order as an ordinary command
//!   for it alone ([`DueOrders`]), carried out before the players' own of
//!   that tick, so there is one way of carrying out each order. A unit that
//!   arrived last tick walks on in this one.
//! - A unit is done when what it was ordered is over. What never ends by
//!   itself (farming, fishing, trading, a camp, exploring, a patrol, a fight
//!   it picked itself) makes way as soon as something waits.
//! - An order whose target is gone or has changed hands is passed over. The
//!   builders of a wall go on to its nearest piece left.
//! - Inside a building a unit takes no orders, so its queue ends there.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use shared::{Domain, EntityId, GameCommand, Member, PlayerId, UnitOrder, MOST_WAITING};

use super::{formation_spots, WALL_HOP};
use crate::components::*;
use crate::world::SimWorld;

/// A unit this near where it is going has arrived, in tiles: movement stops
/// it there a tick later, and it shouldn't wait for that.
const THERE: f32 = 0.1;

/// The orders whose turn has come this tick, by unit. Filled by
/// [`next_orders_system`] and emptied by `process_commands` right after, so
/// it holds nothing from one tick to the next.
#[derive(Resource, Default)]
pub struct DueOrders(pub(super) Vec<(PlayerId, GameCommand)>);

/// What a unit is doing, for whether it is done. `Entering` is whether it is
/// on its way into a building: what asks for that in a query, and the answer.
type Doing<'a, Entering> = (
    Option<&'a MoveTarget>,
    Option<&'a CitizenTask>,
    Option<&'a Combatant>,
    Option<&'a Fisher>,
    Option<&'a Trader>,
    Option<&'a Merchant>,
    Option<&'a Explorer>,
    Entering,
);

type Works<'w, 's> = Query<
    'w,
    's,
    (
        &'static SimEntity,
        &'static Owner,
        &'static Building,
        &'static SimPosition,
        &'static Health,
        Has<UnderConstruction>,
    ),
>;

/// Give each unit that is done with what it was doing the next of its
/// orders, in id order.
#[allow(clippy::type_complexity)]
pub fn next_orders_system(
    mut commands: Commands,
    sim_world: Res<SimWorld>,
    mut due: ResMut<DueOrders>,
    mut units: Query<(
        Entity,
        &SimEntity,
        &Owner,
        &SimPosition,
        &mut OrderQueue,
        Has<Inside>,
        Doing<Has<Garrisoning>>,
    )>,
    buildings: Works,
    owners: Query<&Owner>,
) {
    if units.is_empty() {
        return;
    }
    let mut order: Vec<(EntityId, Entity)> = units
        .iter()
        .map(|(entity, sim, ..)| (sim.id, entity))
        .collect();
    order.sort_by_key(|(id, _)| *id);
    for (id, entity) in order {
        let Ok((_, _, owner, at, mut queue, inside, doing)) = units.get_mut(entity) else {
            continue;
        };
        if inside {
            commands.entity(entity).remove::<OrderQueue>();
            continue;
        }
        if busy((at.x, at.z), doing, &sim_world) {
            continue;
        }
        while !queue.0.is_empty() {
            let next = queue.0.remove(0);
            let player = owner.player_id;
            if let Some(command) = begin(next, id, player, &sim_world, &buildings, &owners) {
                due.0.push((player, command));
                break;
            }
        }
        if queue.0.is_empty() {
            commands.entity(entity).remove::<OrderQueue>();
        }
    }
}

/// Whether a unit at `at` has something to finish before its next order.
fn busy(
    at: (f32, f32),
    (going, task, combat, fisher, trader, merchant, explorer, entering): Doing<bool>,
    sim_world: &SimWorld,
) -> bool {
    let stands = |id: EntityId| sim_world.get_bevy_entity(id).is_some();
    if entering {
        return true;
    }
    if let Some(Task::Build(site) | Task::Repair(site)) = task.map(|task| task.task) {
        return stands(site);
    }
    let walking = going.is_some_and(|to| shared::distance(at.0, at.1, to.x, to.z) >= THERE);
    match combat.map_or((CombatOrder::None, None), |c| (c.order, c.target)) {
        (CombatOrder::Attack(target), _) => return stands(target),
        (CombatOrder::AttackMove { .. }, target) => return walking || target.is_some(),
        (CombatOrder::Patrol { .. }, _) | (CombatOrder::None, Some(_)) => return false,
        (CombatOrder::None, None) => {}
    }
    let endless = task.is_some_and(|task| matches!(task.task, Task::Work { .. }))
        || fisher.is_some_and(|fisher| fisher.node.is_some())
        || trader.is_some_and(Trader::trading)
        || merchant.is_some_and(|merchant| merchant.site.is_some())
        || explorer.is_some_and(|explorer| explorer.exploring);
    walking && !endless
}

/// The command that starts `waiting` for `unit`, or nothing if its target is
/// gone or no longer what it was.
fn begin(
    waiting: Waiting,
    unit: EntityId,
    player: PlayerId,
    sim_world: &SimWorld,
    buildings: &Works,
    owners: &Query<&Owner>,
) -> Option<GameCommand> {
    let entities = vec![unit];
    let mine = |id: EntityId| {
        let entity = sim_world.get_bevy_entity(id)?;
        let building = buildings.get(entity).ok()?;
        (building.1.player_id == player).then_some(building)
    };
    // An order to a place has a spot for every unit.
    let (x, z) = waiting.spot.unwrap_or_default();
    Some(match waiting.order {
        UnitOrder::Move { facing, .. } => GameCommand::Move {
            entities,
            target_x: x,
            target_z: z,
            facing,
        },
        UnitOrder::AttackMove { .. } => GameCommand::AttackMove {
            entities,
            target_x: x,
            target_z: z,
        },
        UnitOrder::Patrol { .. } => GameCommand::Patrol {
            entities,
            target_x: x,
            target_z: z,
        },
        UnitOrder::Attack(target) => {
            let owner = owners.get(sim_world.get_bevy_entity(target)?).ok()?;
            if owner.player_id == player {
                return None;
            }
            GameCommand::Attack { entities, target }
        }
        UnitOrder::Work(building) => {
            let there = mine(building);
            let building = match waiting.spot {
                None => {
                    there?;
                    building
                }
                // A piece of wall: done, or gone, there are others.
                Some(_) => there
                    .filter(|(.., health, site)| *site || !health.is_full())
                    .map(|_| building)
                    .or_else(|| next_piece((x, z), player, buildings))?,
            };
            GameCommand::Work { entities, building }
        }
        UnitOrder::Garrison(building) => {
            mine(building)?;
            GameCommand::Garrison { entities, building }
        }
        UnitOrder::Trade(to) => {
            mine(to)?;
            GameCommand::Trade {
                caravans: entities,
                to,
            }
        }
        UnitOrder::Fish(node) => GameCommand::Fish {
            boats: entities,
            node,
        },
        UnitOrder::Exploit(site) => GameCommand::Exploit {
            merchants: entities,
            site,
        },
        UnitOrder::Explore => GameCommand::Explore { scouts: entities },
        // Laid as they were ordered: what waits is the work.
        UnitOrder::Build { .. } | UnitOrder::BuildWall { .. } => return None,
    })
}

/// The unfinished piece of `player`'s walls nearest `from`, as near as the
/// builders of a piece look for the next (`construction_system`).
fn next_piece(from: (f32, f32), player: PlayerId, buildings: &Works) -> Option<EntityId> {
    buildings
        .iter()
        .filter(|(_, owner, building, .., site)| {
            *site && owner.player_id == player && building.building_type.is_wall()
        })
        .map(|(sim, _, _, at, ..)| (shared::distance(from.0, from.1, at.x, at.z), sim.id))
        .filter(|(away, _)| *away <= WALL_HOP)
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
        .map(|(_, id)| id)
}

/// The units' queues as this tick's commands leave them. `process_commands`
/// can't see its own changes to a unit's components until the tick's next
/// system, so it keeps them here and writes them back at the end.
#[derive(Default)]
pub(super) struct OrderBook(BTreeMap<Entity, Vec<Waiting>>);

impl OrderBook {
    fn of(&mut self, unit: Entity, queues: &Query<&OrderQueue>) -> &mut Vec<Waiting> {
        self.0.entry(unit).or_insert_with(|| {
            queues
                .get(unit)
                .map(|queue| queue.0.clone())
                .unwrap_or_default()
        })
    }

    /// A new order: nothing waits any more.
    pub fn clear(&mut self, unit: Entity, queues: &Query<&OrderQueue>) {
        if self.0.contains_key(&unit) || queues.contains(unit) {
            self.0.insert(unit, Vec::new());
        }
    }

    pub fn has_room(&mut self, unit: Entity, queues: &Query<&OrderQueue>) -> bool {
        self.of(unit, queues).len() < MOST_WAITING
    }

    /// Put `waiting` last, if there is room.
    pub fn add(&mut self, unit: Entity, queues: &Query<&OrderQueue>, waiting: Waiting) {
        let queue = self.of(unit, queues);
        if queue.len() < MOST_WAITING {
            queue.push(waiting);
        }
    }

    /// Where its orders leave the unit: the last place it is sent to.
    pub fn ends_at(&mut self, unit: Entity, queues: &Query<&OrderQueue>) -> Option<(f32, f32)> {
        self.of(unit, queues)
            .iter()
            .rev()
            .find_map(|waiting| waiting.spot)
    }

    pub fn write_back(self, commands: &mut Commands) {
        for (unit, orders) in self.0 {
            // (A unit deleted this tick is gone.)
            if orders.is_empty() {
                commands.entity(unit).try_remove::<OrderQueue>();
            } else {
                commands.entity(unit).try_insert(OrderQueue(orders));
            }
        }
    }
}

/// Where each of a group stands when it gets to `target`, just as the orders
/// that don't wait place them: in ranks facing `facing` on land, or spread
/// around the target, ships apart from the rest.
pub(super) fn spots(
    map: &shared::GameMap,
    target: (f32, f32),
    facing: Option<[f32; 2]>,
    members: &[(Domain, Member)],
) -> Vec<(f32, f32)> {
    let toward = facing.and_then(|[x, z]| shared::formation::unit_facing((x, z)));
    let mut spots = vec![target; members.len()];
    let mut give = |domains: &[Domain], place: &dyn Fn(&[Member]) -> Vec<(f32, f32)>| {
        let of_domain: Vec<usize> = (0..members.len())
            .filter(|&index| domains.contains(&members[index].0))
            .collect();
        let group: Vec<Member> = of_domain.iter().map(|&index| members[index].1).collect();
        for (index, spot) in of_domain.into_iter().zip(place(&group)) {
            spots[index] = spot;
        }
    };
    let spread = |domain: Domain| {
        move |group: &[Member]| {
            let positions: Vec<(f32, f32)> = group.iter().map(|m| m.position).collect();
            formation_spots(map, domain, target, &positions)
        }
    };
    give(&[Domain::Sea], &spread(Domain::Sea));
    match toward {
        Some(toward) => give(&[Domain::Land, Domain::Amphibious], &|group| {
            shared::formation::layout(target, toward, group)
        }),
        None => {
            give(&[Domain::Land], &spread(Domain::Land));
            give(&[Domain::Amphibious], &spread(Domain::Amphibious));
        }
    }
    spots
}
