//! Garrisons: soldiers going into a castle, and coming out again.
//!
//! - `GameCommand::Garrison` gives each soldier a [`Garrisoning`] and walks
//!   it to the building's wall. [`garrison_system`] lets it in once it gets
//!   there, while there is room: it is then [`Inside`] the building, at its
//!   centre, out of sight and out of the fighting, and every soldier inside
//!   adds an arrow to the building's volleys (`combat_system`).
//! - `GameCommand::Ungarrison`, the building falling (`death_system`) or
//!   being taken (`capture_system`) puts them all outside it again
//!   ([`garrison_exits`]), alive and still their owner's.
//!
//! The same walk takes a citizen who was let out of a building it worked
//! inside (a scholar, out of a university: [`Vocation`]) back into one. Once
//! inside it is the unit it was, at work again.
//!
//! Everything goes in id order.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use shared::{Domain, EntityId, GameMap, QueueKind};

use crate::components::*;
use crate::data::{GameData, PlayerModifiers, UnitDef};
use crate::systems::{become_unit, cell_of, Obstacles};
use crate::world::SimWorld;

/// A soldier this close to a building's walls, in tiles, has got there.
const AT_THE_WALL: f32 = 1.0;
/// Rings of ground round a building that garrison exits look on.
const EXIT_RINGS: i32 = 5;

/// Where `count` units let out of a building centred on `at`, `footprint`
/// tiles across, stand: one tile apart, on rings just outside its walls,
/// those nearest its front corner (grid -x, -z, toward the camera) first,
/// on dry land not taken by a building. If there are not enough such spots,
/// the rest share the first clear spot.
pub fn garrison_exits(
    map: &GameMap,
    obstacles: &Obstacles,
    at: (f32, f32),
    footprint: u32,
    count: usize,
) -> Vec<(f32, f32)> {
    if count == 0 {
        return Vec::new();
    }
    let clear = footprint as f32 / 2.0 + 0.6;
    let first = clear.ceil() as i32;
    let reach = first + EXIT_RINGS;
    let mut offsets: Vec<(i32, i32)> = (-reach..=reach)
        .flat_map(|dz| (-reach..=reach).map(move |dx| (dx, dz)))
        .filter(|&(dx, dz)| dx.abs().max(dz.abs()) >= first)
        .collect();
    // Nearest the front corner first; ties by row, then column.
    offsets.sort_by_key(|&(dx, dz)| ((dx + first).pow(2) + (dz + first).pow(2), dz, dx));
    let mut spots: Vec<(f32, f32)> = offsets
        .into_iter()
        .map(|(dx, dz)| (at.0 + dx as f32, at.1 + dz as f32))
        .filter(|&(x, z)| {
            Domain::Land.allows(map, x, z) && obstacles.building_at(cell_of(x, z)).is_none()
        })
        .take(count)
        .collect();
    // If other buildings now surround it, keep looking outwards. Never
    // use an unchecked corner in water or inside another building.
    let spare = spots.first().copied().or_else(|| {
        (reach + 1..=2 * map.half()).find_map(|r| {
            (-r..=r)
                .flat_map(|i| [(i, -r), (-r, i), (r, i), (i, r)])
                .map(|(dx, dz)| (at.0 + dx as f32, at.1 + dz as f32))
                .find(|&(x, z)| {
                    Domain::Land.allows(map, x, z) && obstacles.building_at(cell_of(x, z)).is_none()
                })
        })
    });
    spots.resize(count, spare.unwrap_or(at));
    spots
}

/// Let soldiers walking to a garrison in, in id order: once at the walls,
/// while there is room, a soldier goes inside. One whose building is gone
/// or no longer its owner's, that finds it full, or that stopped short of
/// it (the way blocked) gives up and stays where it is.
///
/// A citizen going back to work inside (a scholar let out of a university)
/// is let in the same way, while there is a place nobody is being trained
/// for, and becomes the unit it was.
#[allow(clippy::type_complexity)]
pub fn garrison_system(
    mut commands: Commands,
    mut sim_world: ResMut<SimWorld>,
    game_data: Res<GameData>,
    modifiers: Res<PlayerModifiers>,
    walkers: Query<
        (
            Entity,
            &SimEntity,
            &Owner,
            &SimPosition,
            &Garrisoning,
            Has<MoveTarget>,
            (&Unit, &Health, Option<&Vocation>),
        ),
        Without<Inside>,
    >,
    inside: Query<&Inside, With<Unit>>,
    buildings: Query<
        (&Owner, &SimPosition, &Building, Option<&ProductionQueue>),
        (Without<UnderConstruction>, Without<Assimilating>),
    >,
) {
    if walkers.is_empty() {
        return;
    }
    let mut order: Vec<(EntityId, Entity)> = walkers
        .iter()
        .map(|(entity, sim, ..)| (sim.id, entity))
        .collect();
    order.sort_by_key(|(id, _)| *id);
    let mut held: BTreeMap<EntityId, u32> = BTreeMap::new();
    for within in inside.iter() {
        *held.entry(within.0).or_default() += 1;
    }
    for (_, entity) in order {
        let Ok((_, _, owner, pos, garrisoning, moving, (unit, health, vocation))) =
            walkers.get(entity)
        else {
            continue;
        };
        let player = owner.player_id;
        let target = garrisoning.0;
        // Where it is, how many it holds, and what whoever goes in becomes.
        let place = sim_world
            .get_bevy_entity(target)
            .and_then(|e| buildings.get(e).ok())
            .filter(|(o, ..)| o.player_id == player)
            .and_then(|(_, at, building, queue)| {
                let def = game_data.building_defs.for_type(building.building_type)?;
                let (capacity, becomes): (u32, Option<&UnitDef>) = match &def.garrison {
                    Some(garrison) => (garrison.capacity, None),
                    None => {
                        // Back to work inside, as what it was. The places of
                        // those in training are theirs.
                        let work = def.work_inside()?;
                        let was = vocation.filter(|was| was.0 == work.workers)?;
                        let tier = modifiers.get(player).tier(was.0);
                        let coming = queue.map_or(0, |queue| {
                            queue
                                .items
                                .iter()
                                .filter(|item| item.kind == QueueKind::Unit(was.0))
                                .count() as u32
                        });
                        (
                            work.slots.saturating_sub(coming),
                            Some(game_data.unit_defs.for_tier(was.0, tier)?),
                        )
                    }
                };
                Some((
                    (at.x, at.z),
                    building.footprint as f32 / 2.0,
                    capacity,
                    becomes,
                ))
            });
        let Some((at, half, capacity, becomes)) = place else {
            commands.entity(entity).remove::<Garrisoning>();
            continue;
        };
        let dx = ((pos.x - at.0).abs() - half).max(0.0);
        let dz = ((pos.z - at.1).abs() - half).max(0.0);
        let there = (dx * dx + dz * dz).sqrt() <= AT_THE_WALL;
        if !there {
            if !moving {
                // It stopped short: the way is blocked.
                commands.entity(entity).remove::<Garrisoning>();
            }
            continue;
        }
        let count = held.entry(target).or_default();
        if *count >= capacity {
            // Full: it stays outside.
            commands
                .entity(entity)
                .remove::<(Garrisoning, MoveTarget, Path)>();
            continue;
        }
        *count += 1;
        commands
            .entity(entity)
            .remove::<(Garrisoning, MoveTarget, Path, Repath, PathDue)>()
            .insert((
                Inside(target),
                Velocity::zero(),
                SimPosition::new(at.0, at.1),
            ));
        if let Some(def) = becomes {
            become_unit(
                &mut commands,
                &mut sim_world,
                &game_data,
                (entity, player),
                (unit, health),
                def,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::MapKind;

    #[test]
    fn a_bell_uses_clear_ground_even_when_the_usual_exits_are_all_blocked() {
        let map = GameMap::generate(MapKind::Open, 1, 64);
        let mut obstacles = Obstacles::default();
        obstacles.set(vec![(EntityId(1), 0.0, 0.0, 10.0)]);
        let spots = garrison_exits(&map, &obstacles, (0.0, 0.0), 5, 8);
        assert_eq!(spots.len(), 8);
        for (x, z) in spots {
            assert!(map.is_land(x, z));
            assert!(obstacles.building_at(cell_of(x, z)).is_none());
        }
    }

    #[test]
    fn exits_are_outside_the_walls_and_apart() {
        let map = GameMap::generate(MapKind::Open, 1, 64);
        let obstacles = Obstacles::default();
        let at = map.starts()[0];
        let spots = garrison_exits(&map, &obstacles, at, 4, 10);
        assert_eq!(spots.len(), 10);
        for (i, &(x, z)) in spots.iter().enumerate() {
            assert!((x - at.0).abs().max((z - at.1).abs()) > 2.5, "{x}, {z}");
            assert!(map.is_land(x, z));
            for &(ox, oz) in &spots[..i] {
                assert!(shared::distance(x, z, ox, oz) >= 1.0);
            }
        }
        // The first is at the front corner.
        assert_eq!(spots[0], (at.0 - 3.0, at.1 - 3.0));
        assert_eq!(spots, garrison_exits(&map, &obstacles, at, 4, 10));
    }
}
