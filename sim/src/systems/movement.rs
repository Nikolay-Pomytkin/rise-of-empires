//! Movement system
//!
//! Handles unit movement with naive steering, keeps units from standing on
//! top of each other, and spreads groups into a formation.
//! Paths around buildings and water come from `pathfinding`. Land units walk
//! faster on roads (see `roads`).

use std::f32::consts::FRAC_1_SQRT_2;

use bevy_ecs::prelude::*;
use shared::{Domain, EntityId, PlayerId, UnitType};

use crate::components::*;
use crate::data::PlayerModifiers;
use crate::systems::pathfinding::{
    cell_centre, cell_of, clear_line, nearest_free_cell, step_free, Obstacles, Walker,
};
use crate::systems::roads::{road_speed_factor, Roads};
use crate::world::WorldMap;
use crate::TickScheduler;

/// Units whose centres are closer than this push apart, in tiles.
pub const UNIT_SPACING: f32 = 0.6;
/// Share of an overlap removed each tick, so crowds ease apart over a few
/// ticks instead of jittering.
// Keep the sidestep proportional to travel. At the slower march pace
// the old push could cancel a whole step near a crowded wall or shore.
const SEPARATION_RATE: f32 = 0.375;
/// Cap the total correction from the whole line at roughly one foot
/// soldier's step per tick, even when several ranks arrive together.
const MAX_CONTACT_PUSH: f32 = 0.125;
/// How far ahead a unit that is pushed about looks whether it still gets on,
/// in tiles.
const LOOKS_AHEAD: f32 = 2.0;
/// How far units who hold their spot push a walker back at most, in its own
/// steps.
const HELD_BACK: f32 = 0.5;
/// Distance between neighbours in a group's formation, in tiles.
pub const FORMATION_SPACING: f32 = 0.8;

/// Which way to push two units standing on exactly the same spot. Constants,
/// so no platform's trigonometry can change a result.
const PUSH_DIRECTIONS: [(f32, f32); 8] = [
    (1.0, 0.0),
    (FRAC_1_SQRT_2, FRAC_1_SQRT_2),
    (0.0, 1.0),
    (-FRAC_1_SQRT_2, FRAC_1_SQRT_2),
    (-1.0, 0.0),
    (-FRAC_1_SQRT_2, -FRAC_1_SQRT_2),
    (0.0, -1.0),
    (FRAC_1_SQRT_2, -FRAC_1_SQRT_2),
];

type MovementQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Unit,
        &'static mut SimPosition,
        &'static MoveTarget,
        Option<&'static mut Path>,
        Option<&'static CitizenTask>,
        Option<&'static mut Velocity>,
        Option<&'static Mobility>,
        &'static Owner,
        // One waiting for its path heads straight for its target meanwhile.
        Has<PathDue>,
        Option<(&'static Combatant, &'static CombatStats)>,
    ),
>;

/// Keep marching at full speed until the chase brings a soldier within
/// this many tiles of its firing range. This also covers skirmish retreats.
const APPROACH_TILES: f32 = 4.0;

/// Close pursuit and skirmishing use four fifths of marching speed. The AI
/// uses the same pace to estimate how long the approach takes.
pub(crate) fn combat_speed_factor(unit: UnitType) -> f32 {
    if unit.is_military() && unit != UnitType::Squadron {
        0.8
    } else {
        1.0
    }
}

/// Walk units along their [`Path`] (if they have one) and then straight to
/// their target.
///
/// Distance per tick comes from the sim tick duration, not render time,
/// so `SimRuntime::step` advances movement by exactly one fixed tick. A land
/// unit starting the tick on a road goes [`ROAD_SPEED_PERCENT`] as far;
/// ships sail at their own speed.
///
/// A unit with a waypoint ahead is on a way that gets somewhere, so nothing
/// it meets ends its order. Other units push it about, and from where they
/// leave it the straight line to the waypoint can cut across water: it goes
/// along the shore until that line is dry ([`along_the_shore`]). Where it
/// can't, or where a building went up after the path was planned, it asks
/// for a new path. Past its last waypoint a unit is heading for somewhere no
/// path gets to, and the water ends its order.
///
/// A unit that waits for its path (`PathDue`) goes on by its last one, if
/// `pathfinding_system` left it that, and otherwise heads straight for its
/// target. Water or a building in its way only holds it where it is: it
/// keeps its order, and the path it is waiting for is the way round.
///
/// [`ROAD_SPEED_PERCENT`]: crate::systems::ROAD_SPEED_PERCENT
pub fn movement_system(
    mut commands: Commands,
    mut units: MovementQuery,
    tick: Res<TickScheduler>,
    map: Res<WorldMap>,
    obstacles: Res<Obstacles>,
    roads: Res<Roads>,
    modifiers: Res<PlayerModifiers>,
) {
    let dt = tick.tick_duration;
    const ARRIVAL_THRESHOLD: f32 = 0.1;

    for (
        entity,
        unit,
        mut pos,
        target,
        mut path,
        task,
        mut velocity,
        mobility,
        owner,
        waits,
        fighter,
    ) in units.iter_mut()
    {
        let domain = mobility.map_or(Domain::Land, |m| m.0);
        // The next waypoint, or the target itself.
        let waypoint = path.as_ref().and_then(|p| p.waypoints.first().copied());
        let (goal_x, goal_z) = waypoint.unwrap_or((target.x, target.z));
        let dx = goal_x - pos.x;
        let dz = goal_z - pos.z;
        let distance = (dx * dx + dz * dz).sqrt();

        if distance < ARRIVAL_THRESHOLD {
            if let Some(path) = path.as_mut().filter(|_| waypoint.is_some()) {
                path.waypoints.remove(0);
                // The last waypoint of a path that gets there is the target.
                if !path.waypoints.is_empty() || (goal_x, goal_z) != (target.x, target.z) {
                    continue;
                }
            }
            // Arrived at target
            if target.stop_on_arrival {
                commands.entity(entity).remove::<(MoveTarget, Path)>();
                if let Some(vel) = velocity.as_mut() {
                    **vel = Velocity::zero();
                }
            }
            continue;
        }

        // How much faster their owner's units of a type move (a leader's
        // bonus).
        let mods = modifiers.get(owner.player_id);
        // A land unit rows faster while it is on the water (a leader's
        // bonus). On land, roads still count; ships are not land units.
        let on_water = domain == Domain::Amphibious && !map.0.is_land(pos.x, pos.z);
        let own = if on_water {
            mods.speed_on_water(unit.unit_type, unit.move_speed)
        } else {
            mods.speed(unit.unit_type, unit.move_speed)
        };
        let speed = match domain {
            Domain::Sea | Domain::Air => own,
            Domain::Land | Domain::Amphibious if on_water => own,
            Domain::Land | Domain::Amphibious => own * road_speed_factor(&roads, pos.x, pos.z),
        };
        // A march, including an attack-move between fights, keeps its
        // normal pace. Only a live pursuit or skirmish changes the step.
        let speed = if !on_water
            && fighter.is_some_and(|(f, stats)| {
                f.target.is_some()
                    && f.chase.is_some_and(|(x, z)| {
                        let (dx, dz) = (x - pos.x, z - pos.z);
                        let limit = stats.attack_range + APPROACH_TILES;
                        dx * dx + dz * dz <= limit * limit
                    })
            }) {
            speed * combat_speed_factor(unit.unit_type)
        } else {
            speed
        };
        let move_distance = speed * dt;
        let arrives = move_distance >= distance;
        let (next_x, next_z) = if arrives {
            (goal_x, goal_z)
        } else {
            (
                pos.x + dx / distance * move_distance,
                pos.z + dz / distance * move_distance,
            )
        };

        let dry = |x: f32, z: f32| domain.allows(&map.0, x, z);
        let ahead = if dry(next_x, next_z) {
            Some((next_x, next_z, dx / distance * speed, dz / distance * speed))
        } else {
            waypoint
                .and_then(|to| along_the_shore((pos.x, pos.z), to, move_distance, dry))
                .map(|(x, z)| (x, z, (x - pos.x) / dt, (z - pos.z) / dt))
        };
        let Some((next_x, next_z, vx, vz)) = ahead else {
            // One that waits for its path keeps its order: the way round
            // the water is still to be planned.
            if waypoint.is_some() {
                commands.entity(entity).insert(Repath);
            } else if !waits {
                commands.entity(entity).remove::<(MoveTarget, Path)>();
            }
            if let Some(vel) = velocity.as_mut() {
                **vel = Velocity::zero();
            }
            continue;
        };
        let mut walker = Walker::new(&obstacles, task.and_then(|t| t.building()), pos.x, pos.z)
            .on(domain)
            .of(owner.player_id);
        // On a path planned to get it out of where it was hemmed in.
        walker.escape = path.as_ref().and_then(|p| p.escape);
        if !step_free(&map.0, &obstacles, &walker, pos.x, pos.z, next_x, next_z) {
            // (One that waits for its path is to be planned as it is.)
            if !waits {
                commands.entity(entity).insert(Repath);
            }
            if let Some(vel) = velocity.as_mut() {
                **vel = Velocity::zero();
            }
            continue;
        }

        pos.x = next_x;
        pos.z = next_z;
        if arrives {
            if waypoint.is_some() {
                if let Some(path) = path.as_mut() {
                    path.waypoints.remove(0);
                }
            }
        } else if let Some(vel) = velocity.as_mut() {
            // Velocity for interpolation.
            vel.x = vx;
            vel.z = vz;
        }
    }
}

/// The step a unit at `from` takes towards `to`, with `distance` to go this
/// tick, when the straight one ends in water: along one axis, the one with
/// further to go if that is `dry`. `None` when neither is.
///
/// Every such step brings it nearer on that axis and no further off on the
/// other, so a unit can't go back and forth between two of them.
fn along_the_shore(
    from: (f32, f32),
    to: (f32, f32),
    distance: f32,
    dry: impl Fn(f32, f32) -> bool,
) -> Option<(f32, f32)> {
    let (dx, dz) = (to.0 - from.0, to.1 - from.1);
    // As far as the waypoint on that axis at most, and then exactly.
    let towards = |from: f32, to: f32, by: f32| {
        if by.abs() <= distance {
            to
        } else {
            from + distance.copysign(by)
        }
    };
    let by_x = (dx != 0.0).then(|| (towards(from.0, to.0, dx), from.1));
    let by_z = (dz != 0.0).then(|| (from.0, towards(from.1, to.1, dz)));
    let (first, second) = if dx.abs() >= dz.abs() {
        (by_x, by_z)
    } else {
        (by_z, by_x)
    };
    let dry = |&(x, z): &(f32, f32)| dry(x, z);
    first.filter(dry).or(second.filter(dry))
}

type SeparationQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static SimEntity,
        &'static mut SimPosition,
        Option<&'static MoveTarget>,
        Option<&'static mut CitizenTask>,
        Option<&'static mut Velocity>,
        Option<&'static Mobility>,
        Option<&'static Fisher>,
        Option<&'static mut Path>,
        // Gates let their owner's units through; a camped merchant holds
        // its spot.
        (&'static Owner, Option<&'static Merchant>),
        &'static Unit,
        Option<&'static Combatant>,
    ),
    (Without<Inside>, Without<Airborne>),
>;

/// Ground troops open up when they engage. Their normal formation and the
/// space a worker needs to pass a building stay independent of combat.
#[derive(Clone, Copy, Debug)]
struct Soldier {
    owner: PlayerId,
    fighting: bool,
    diameter: f32,
    melee: bool,
}

impl Soldier {
    fn new(unit: &Unit, owner: PlayerId, fighter: Option<&Combatant>) -> Option<Self> {
        use UnitType::*;
        let (diameter, melee) = match unit.unit_type {
            Infantry => (1.2, true),
            Archer => (1.3, false),
            Cavalry if unit.tier >= 4 => (2.25, false),
            Cavalry => (1.65, true),
            MountedArcher => (1.7, false),
            Catapult | Trebuchet => (1.9, false),
            _ => return None,
        };
        Some(Self {
            owner,
            fighting: fighter.is_some_and(|f| f.target.is_some()),
            diameter,
            melee,
        })
    }
}

/// A unit as separation sees it.
#[derive(Clone, Copy, Debug)]
struct Body {
    id: EntityId,
    x: f32,
    z: f32,
    /// A citizen at work: it keeps its spot and others go around it.
    holds: bool,
    /// A citizen on the way to their own job. Workers at their spots let
    /// them through, so a crew can reach trees deep in a forest.
    commuting: bool,
    /// Unit direction of travel, while walking.
    heading: Option<(f32, f32)>,
    soldier: Option<Soldier>,
}

impl Body {
    fn spacing(&self, other: &Self) -> f32 {
        let (Some(a), Some(b)) = (self.soldier, other.soldier) else {
            return UNIT_SPACING;
        };
        if !a.fighting && !b.fighting {
            return UNIT_SPACING;
        }
        // A melee blow reaches 0.5 tiles beyond two 0.3-tile radii.
        // Leave a little slack so opposing lines can make contact.
        if a.owner != b.owner && (a.melee || b.melee) {
            return 1.0;
        }
        (a.diameter + b.diameter) * 0.5
    }
}

/// Push apart units standing closer than their pair spacing.
///
/// - Citizens at work hold their spot; others go around them, except
///   citizens on their way to their own job, who pass. They slow a walker
///   down, but never stop it: it gets through between two of them.
/// - Idle units step aside, sideways, for a unit walking into them.
/// - Otherwise both give way equally.
///
/// A walking unit that is pushed within [`UNIT_SPACING`] of where it is
/// going has arrived: the spot is taken, so it stops beside it instead of
/// shoving forever. In the same way, one pushed about that near to the next
/// waypoint of its path has passed it, if it can walk on to the one after
/// from there: a worker standing on it won't move, and two engines who want
/// the same corner would push each other off it for good. Nobody is pushed to
/// where it can't walk on (somebody works in the only gap between two trees),
/// so there it squeezes past. Pushes into water are skipped.
///
/// Deterministic: units are visited in sim-id order and only sums and square
/// roots are used.
pub fn separation_system(
    mut commands: Commands,
    mut units: SeparationQuery,
    world: Res<crate::SimWorld>,
    buildings: Query<&Building>,
    tick: Res<TickScheduler>,
    map: Res<WorldMap>,
    obstacles: Res<Obstacles>,
) {
    eject_from_buildings(&mut units, &map.0, &obstacles);

    // Several swords must fit along one tile to cut a breach. Use normal
    // marching clearance while pressing a wall, even before the gap opens.
    let breaching = |id| {
        world
            .get_bevy_entity(id)
            .and_then(|entity| buildings.get(entity).ok())
            .is_some_and(|b| b.building_type.is_wall())
    };
    let mut bodies: Vec<Body> = units
        .iter()
        .map(
            |(_, sim, pos, target, task, _, _, fisher, _, (owner, merchant), unit, fighter)| {
                // Working citizens, boats casting their nets and merchants
                // camped at a rare hold their spot.
                let holds = task.is_some_and(|t| t.arrived && matches!(t.task, Task::Work { .. }))
                    || fisher.is_some_and(|f| f.casting)
                    || merchant.is_some_and(|m| m.deployed || m.setting_up > 0);
                let commuting = task.is_some_and(|t| !t.arrived && t.building().is_some());
                let heading = target.and_then(|t| unit_vector(t.x - pos.x, t.z - pos.z));
                Body {
                    id: sim.id,
                    x: pos.x,
                    z: pos.z,
                    holds,
                    commuting,
                    heading,
                    soldier: Soldier::new(unit, owner.player_id, fighter).filter(|s| {
                        !(s.melee && fighter.and_then(|f| f.target).is_some_and(breaching))
                    }),
                }
            },
        )
        .collect();
    bodies.sort_by_key(|body| body.id);

    let pushes = separation_pushes(&bodies);
    // Still in id order.
    let pushed: Vec<(EntityId, Push)> = bodies
        .iter()
        .zip(pushes)
        .filter(|(_, push)| push.by != (0.0, 0.0) || push.held_off)
        .map(|(body, push)| (body.id, push))
        .collect();
    if pushed.is_empty() {
        return;
    }

    for (entity, sim, mut pos, target, task, velocity, mobility, _, path, (owner, _), ..) in
        units.iter_mut()
    {
        let Ok(at) = pushed.binary_search_by_key(&sim.id, |(id, _)| *id) else {
            continue;
        };
        let push = &pushed[at].1;
        let walker = Walker::new(
            &obstacles,
            task.as_ref().and_then(|t| t.building()),
            pos.x,
            pos.z,
        )
        .on(mobility.map_or(Domain::Land, |m| m.0))
        .of(owner.player_id);
        let (mut px, mut pz) = push.by;
        // Two citizens at work side by side: what they push it aside cancels
        // out, and what they push it back can be more than a slow engine's
        // step.
        if let Some(velocity) = velocity.as_ref().filter(|_| push.held_off) {
            let step = (
                velocity.x * tick.tick_duration,
                velocity.z * tick.tick_duration,
            );
            let long = step.0 * step.0 + step.1 * step.1;
            // In steps, and forwards.
            let along = (px * step.0 + pz * step.1) / long.max(f32::MIN_POSITIVE);
            let too_far = (-along - HELD_BACK).max(0.0);
            px += step.0 * too_far;
            pz += step.1 * too_far;
        }
        if let (Some(target), Some(mut path)) = (target, path) {
            let here = (pos.x, pos.z);
            let pushed = (here.0 + px, here.1 + pz);
            let gets_on = |to: (f32, f32)| {
                let part = LOOKS_AHEAD / shared::distance(pushed.0, pushed.1, to.0, to.1);
                let to = if part < 1.0 {
                    (
                        pushed.0 + (to.0 - pushed.0) * part,
                        pushed.1 + (to.1 - pushed.1) * part,
                    )
                } else {
                    to
                };
                clear_line(&map.0, &obstacles, &walker, pushed, to)
            };
            let mut ahead = path.waypoints.iter().copied();
            let (next, after) = (ahead.next(), ahead.next());
            let near = |(x, z): (f32, f32)| shared::distance(here.0, here.1, x, z) < UNIT_SPACING;
            let goes_on = match next {
                // As near to its next waypoint as it will ever get.
                Some(next) if near(next) => {
                    let goes_on = gets_on(after.unwrap_or((target.x, target.z)));
                    if goes_on {
                        path.waypoints.remove(0);
                    }
                    goes_on
                }
                Some(next) => gets_on(next),
                None => true,
            };
            if !goes_on {
                (px, pz) = (0.0, 0.0);
            }
        }
        let (x, z) = (pos.x + px, pos.z + pz);
        if !step_free(&map.0, &obstacles, &walker, pos.x, pos.z, x, z) {
            continue;
        }
        pos.x = x;
        pos.z = z;

        // Two workers rounding the same city corner can brush past
        // each other just short of their separate work spots. Let the
        // normal arrival check settle them there. Commuters can already
        // pass stationary workers (see separation_pushes).
        if task
            .as_ref()
            .is_some_and(|t| matches!(t.task, Task::Work { .. }))
        {
            continue;
        }
        // Crowded out of its destination: close enough.
        let Some(target) = target.filter(|t| t.stop_on_arrival) else {
            continue;
        };
        if shared::distance(x, z, target.x, target.z) >= UNIT_SPACING {
            continue;
        }
        commands.entity(entity).remove::<MoveTarget>();
        if let Some(mut velocity) = velocity {
            *velocity = Velocity::zero();
        }
        if let Some(mut task) = task {
            if task.building().is_some() && !task.arrived {
                task.arrived = true;
            }
        }
    }
}

/// Units standing still inside a building that isn't theirs (it went up
/// around them, or they finished building it and have no work there) step
/// out to the nearest free cell.
fn eject_from_buildings(units: &mut SeparationQuery, map: &shared::GameMap, obstacles: &Obstacles) {
    for (_, _, mut pos, target, task, _, mobility, _, _, (owner, _), ..) in units.iter_mut() {
        if target.is_some() {
            continue;
        }
        let own = task.as_ref().and_then(|t| t.building());
        let Some(building) = obstacles.building_at(cell_of(pos.x, pos.z)) else {
            continue;
        };
        // Standing in its own gate is no trouble.
        if Some(building) == own || obstacles.opens_for(building, Some(owner.player_id)) {
            continue;
        }
        let walker = Walker {
            own,
            domain: mobility.map_or(Domain::Land, |m| m.0),
            player: Some(owner.player_id),
            ..Walker::default()
        };
        if let Some(cell) = nearest_free_cell(map, obstacles, &walker, cell_of(pos.x, pos.z)) {
            let (x, z) = cell_centre(cell);
            pos.x = x;
            pos.z = z;
        }
    }
}

fn unit_vector(x: f32, z: f32) -> Option<(f32, f32)> {
    let length = (x * x + z * z).sqrt();
    (length > 1e-4).then(|| (x / length, z / length))
}

/// The perpendicular of `heading` on the side `away` points to (the left
/// one when `away` is straight along it).
fn sideways(heading: (f32, f32), away: (f32, f32)) -> (f32, f32) {
    let left = (-heading.1, heading.0);
    if left.0 * away.0 + left.1 * away.1 >= 0.0 {
        left
    } else {
        (-left.0, -left.1)
    }
}

/// Which way a unit is pushed, given the way `away` from the other unit. A
/// walker pushed back against its heading slides around instead.
fn give_way(body: &Body, away: (f32, f32)) -> (f32, f32) {
    match body.heading {
        Some(h) if h.0 * away.0 + h.1 * away.1 < 0.0 => {
            let side = sideways(h, (-away.0, -away.1));
            let (side_x, side_z) = (-side.0, -side.1);
            unit_vector(away.0 + side_x, away.1 + side_z).unwrap_or(away)
        }
        _ => away,
    }
}

/// What separation does to one unit.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Push {
    /// How far it is moved.
    by: (f32, f32),
    /// Whether a unit that holds its spot is among those pushing it.
    held_off: bool,
}

/// Every two of `bodies` that stand closer than their spacing, as places
/// among them, the lower first. In the order of the first, then row by row
/// of a grid sized for the widest contact, cell by cell, and by place.
fn close_pairs(bodies: &[Body]) -> Vec<(usize, usize)> {
    // A cell and who is in it as one number, so that a sort puts the three
    // cells next to each other in a row in one run.
    const PLACE_BITS: u32 = 24;
    const CELL_BITS: u32 = 20;
    const FAR: i32 = 1 << (CELL_BITS - 1);
    // A fighting foot soldier can also meet a tank still on the march.
    let soldiers = bodies.iter().filter_map(|body| body.soldier);
    let width = if soldiers.clone().any(|s| s.fighting) {
        soldiers.map(|s| s.diameter).fold(UNIT_SPACING, f32::max)
    } else {
        UNIT_SPACING
    };
    // Nobody is that far out. If they were, they would share the last cells.
    let cell = |v: f32| (v / width).floor() as i32;
    let cell = |v: f32| (cell(v).clamp(2 - FAR, FAR - 2) + FAR) as u64;
    let mut grid: Vec<u64> = bodies
        .iter()
        .zip(0..)
        .map(|(body, place): (_, u64)| {
            let row = cell(body.z) << CELL_BITS | cell(body.x);
            row << PLACE_BITS | place
        })
        .collect();
    grid.sort_unstable();

    // Looked for from each to those after it in the grid: in its own cell and
    // the next, and in the three next to it in the row after.
    let mut pairs: Vec<(usize, usize, usize)> = Vec::new();
    let who = |key: u64| (key & ((1 << PLACE_BITS) - 1)) as usize;
    let begins = |cell: u64| cell << PLACE_BITS;
    let mut row_after = 0;
    for (at, &key) in grid.iter().enumerate() {
        let (cell, one) = (key >> PLACE_BITS, who(key));
        let after = cell + (1 << CELL_BITS);
        while row_after < grid.len() && grid[row_after] < begins(after - 1) {
            row_after += 1;
        }
        let run = |from: usize, last: u64| {
            let run = grid[from..].iter().enumerate();
            run.take_while(move |&(_, &key)| key < begins(last + 1))
                .map(move |(n, &key)| (from + n, who(key)))
        };
        for (other_at, other) in run(at + 1, cell + 1).chain(run(row_after, after + 1)) {
            let (a, b) = (&bodies[one], &bodies[other]);
            let (dx, dz) = (b.x - a.x, b.z - a.z);
            let spacing = a.spacing(b);
            if dx * dx + dz * dz < spacing * spacing {
                pairs.push(if one < other {
                    (one, other_at, other)
                } else {
                    (other, at, one)
                });
            }
        }
    }
    pairs.sort_unstable();
    pairs.into_iter().map(|(a, _, b)| (a, b)).collect()
}

/// How far to move each of `bodies` (sorted by id) so that no two stand
/// closer than their spacing. What pushes a unit is added up in the order
/// of [`close_pairs`]: in another the sum could differ in its last digit.
fn separation_pushes(bodies: &[Body]) -> Vec<Push> {
    let mut pushes = vec![Push::default(); bodies.len()];
    let mut contacts = Vec::new();
    for (i, j) in close_pairs(bodies) {
        let (a, b) = (&bodies[i], &bodies[j]);
        let spacing = a.spacing(b);
        if spacing > UNIT_SPACING {
            contacts.push((i, j, spacing));
            continue;
        }
        let passes = (a.holds && (b.holds || b.commuting)) || (b.holds && a.commuting);
        if passes {
            continue;
        }
        let (dx, dz) = (b.x - a.x, b.z - a.z);
        let d = (dx * dx + dz * dz).sqrt();
        // From a towards b.
        let u = unit_vector(dx, dz).unwrap_or(PUSH_DIRECTIONS[((a.id.0 ^ b.id.0) % 8) as usize]);
        let amount = (UNIT_SPACING - d) * SEPARATION_RATE;
        let toward_a = (-u.0, -u.1);
        // (a's push, b's push) as direction and share.
        let (push_a, push_b) = match (a.holds, b.holds, a.heading, b.heading) {
            (true, ..) => ((0.0, 0.0), give_way(b, u)),
            (_, true, ..) => (give_way(a, toward_a), (0.0, 0.0)),
            // An idle unit steps aside for a walker coming at it.
            (false, false, Some(h), None) if h.0 * u.0 + h.1 * u.1 > 0.0 => {
                ((0.0, 0.0), sideways(h, u))
            }
            (false, false, None, Some(h)) if h.0 * toward_a.0 + h.1 * toward_a.1 > 0.0 => {
                (sideways(h, toward_a), (0.0, 0.0))
            }
            _ => {
                let a_dir = give_way(a, toward_a);
                let b_dir = give_way(b, u);
                (
                    (a_dir.0 * 0.5, a_dir.1 * 0.5),
                    (b_dir.0 * 0.5, b_dir.1 * 0.5),
                )
            }
        };
        pushes[i].by.0 += push_a.0 * amount;
        pushes[i].by.1 += push_a.1 * amount;
        pushes[j].by.0 += push_b.0 * amount;
        pushes[j].by.1 += push_b.1 * amount;
        pushes[i].held_off |= b.holds && !a.holds;
        pushes[j].held_off |= a.holds && !b.holds;
    }
    // Resolve a line as a chain of contacts. Include the displacement
    // already assigned by earlier neighbours, so pushes from either side
    // cannot simply cancel out and leave a pile of units on one spot.
    for _ in 0..2 {
        for &(i, j, spacing) in &contacts {
            let (a, b) = (&bodies[i], &bodies[j]);
            let dx = b.x - a.x + pushes[j].by.0 - pushes[i].by.0;
            let dz = b.z - a.z + pushes[j].by.1 - pushes[i].by.1;
            let gap = (dx * dx + dz * dz).sqrt();
            if gap >= spacing {
                continue;
            }
            let u =
                unit_vector(dx, dz).unwrap_or(PUSH_DIRECTIONS[((a.id.0 ^ b.id.0) % 8) as usize]);
            // Push along the line between centres. Picking a side from
            // a heading could flip the push every tick in a head-on clash.
            // The arriving unit gives way first.
            const ARRIVING_SHARE: f32 = 0.8;
            let share = match (a.heading, b.heading) {
                (Some(_), None) => ARRIVING_SHARE,
                (None, Some(_)) => 1.0 - ARRIVING_SHARE,
                _ => 0.5,
            };
            for (index, dir, part) in [(i, (-u.0, -u.1), share), (j, u, 1.0 - share)] {
                let by = &mut pushes[index].by;
                let amount = (spacing - gap) * part * 0.35;
                by.0 += dir.0 * amount;
                by.1 += dir.1 * amount;
                // Ease out of a dense group without jumping through walls.
                let len = (by.0 * by.0 + by.1 * by.1).sqrt();
                if len > MAX_CONTACT_PUSH {
                    by.0 *= MAX_CONTACT_PUSH / len;
                    by.1 *= MAX_CONTACT_PUSH / len;
                }
            }
        }
    }
    pushes
}

/// Where each unit of a group sent to `target` stands: the target itself,
/// then points of a square grid [`FORMATION_SPACING`] apart, nearest first,
/// skipping terrain `domain` can't go on. `units` are positions in command
/// order; the unit nearest the target gets the nearest spot (ties by order).
/// Returns one spot per unit, in the same order.
pub fn formation_spots(
    map: &shared::GameMap,
    domain: shared::Domain,
    target: (f32, f32),
    units: &[(f32, f32)],
) -> Vec<(f32, f32)> {
    if units.len() <= 1 {
        return vec![target; units.len()];
    }
    // Enough rings for every unit, with room to skip water.
    let reach = (units.len() as f32).sqrt().ceil() as i32 + 2;
    let mut offsets: Vec<(i32, i32)> = (-reach..=reach)
        .flat_map(|dz| (-reach..=reach).map(move |dx| (dx, dz)))
        .collect();
    offsets.sort_by_key(|&(dx, dz)| (dx * dx + dz * dz, dz, dx));
    let mut spots: Vec<(f32, f32)> = offsets
        .into_iter()
        .map(|(dx, dz)| {
            (
                target.0 + dx as f32 * FORMATION_SPACING,
                target.1 + dz as f32 * FORMATION_SPACING,
            )
        })
        .filter(|&(x, z)| domain.allows(map, x, z))
        .take(units.len())
        .collect();
    // Hemmed in by water: the rest share the target and push apart there.
    spots.resize(units.len(), target);

    let mut order: Vec<usize> = (0..units.len()).collect();
    let far = |i: &usize| {
        let (x, z) = units[*i];
        let (dx, dz) = (x - target.0, z - target.1);
        dx * dx + dz * dz
    };
    // Stable, so equal distances keep command order.
    order.sort_by(|a, b| far(a).total_cmp(&far(b)));
    let mut assigned = vec![target; units.len()];
    for (spot, unit) in spots.into_iter().zip(order) {
        assigned[unit] = spot;
    }
    assigned
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(id: u64, x: f32, z: f32) -> Body {
        Body {
            id: EntityId(id),
            x,
            z,
            holds: false,
            commuting: false,
            heading: None,
            soldier: None,
        }
    }

    #[test]
    fn a_neighbour_is_found_on_every_side() {
        // Around a unit in the middle of its cell and one in a corner of it.
        for (x, z) in [(0.5, 0.5), (0.01, 0.01), (-0.01, 0.99)] {
            let (x, z) = (x * UNIT_SPACING, z * UNIT_SPACING);
            for turn in 0..16 {
                let (dz, dx) = (turn as f32 * std::f32::consts::FRAC_PI_8).sin_cos();
                let away = |by: f32| (x + dx * by * UNIT_SPACING, z + dz * by * UNIT_SPACING);
                let (near, far) = (away(0.95), away(1.05));
                let pushes = separation_pushes(&[body(1, x, z), body(2, near.0, near.1)]);
                assert!(pushes[0].by != (0.0, 0.0) && pushes[1].by != (0.0, 0.0));
                let pushes = separation_pushes(&[body(1, x, z), body(2, far.0, far.1)]);
                assert_eq!(pushes, [Push::default(); 2]);
            }
        }
    }

    #[test]
    fn close_pairs_are_all_of_them_in_a_fixed_order() {
        let mut seed = 3u32;
        let mut next = |bound: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % bound
        };
        // Crowds of every density, about the middle of the map and in a
        // corner of it, some on the very same spot.
        for (many, wide) in [(2, 1), (40, 3), (150, 8), (300, 20)] {
            for middle in [0.0, -250.0] {
                let mut at = || middle + next(wide * 20) as f32 * 0.05 - wide as f32 * 0.5;
                let bodies: Vec<Body> = (0..many).map(|id| body(id, at(), at())).collect();
                // Row by row and cell by cell, as a grid would find them.
                let cell = |v: f32| (v / UNIT_SPACING).floor() as i32;
                let mut pairs: Vec<(usize, i32, i32, usize)> = Vec::new();
                for (i, a) in bodies.iter().enumerate() {
                    for (j, b) in bodies.iter().enumerate().skip(i + 1) {
                        let (dx, dz) = (b.x - a.x, b.z - a.z);
                        if dx * dx + dz * dz < UNIT_SPACING * UNIT_SPACING {
                            pairs.push((i, cell(b.z), cell(b.x), j));
                        }
                    }
                }
                pairs.sort_unstable();
                let pairs: Vec<_> = pairs.into_iter().map(|(i, _, _, j)| (i, j)).collect();
                assert!(many < 100 || pairs.len() > 50, "{}", pairs.len());
                assert_eq!(close_pairs(&bodies), pairs);
            }
        }
    }

    #[test]
    fn overlapping_units_push_apart_equally() {
        let pushes = separation_pushes(&[body(1, 0.0, 0.0), body(2, 0.2, 0.0)]);
        assert!(pushes[0].by.0 < 0.0 && pushes[1].by.0 > 0.0);
        assert_eq!(pushes[0].by.0, -pushes[1].by.0);
        assert_eq!((pushes[0].by.1, pushes[1].by.1), (0.0, 0.0));
        // Far enough apart: nothing.
        let apart = separation_pushes(&[body(1, 0.0, 0.0), body(2, UNIT_SPACING, 0.0)]);
        assert_eq!(apart, vec![Push::default(); 2]);
    }

    #[test]
    fn units_on_one_spot_still_separate() {
        let pushes = separation_pushes(&[body(1, 3.0, 3.0), body(2, 3.0, 3.0)]);
        assert_ne!(pushes[0].by, (0.0, 0.0));
        assert_eq!(pushes[0].by.0, -pushes[1].by.0);
        assert_eq!(pushes[0].by.1, -pushes[1].by.1);
    }

    #[test]
    fn a_mixed_line_opens_up_only_in_combat_and_keeps_melee_in_reach() {
        let make = |id, x, unit_type, tier, player, fighting: bool| {
            let unit = Unit {
                unit_type,
                tier,
                move_speed: 3.2,
            };
            let fighter = Combatant {
                target: fighting.then_some(EntityId(9)),
                ..Default::default()
            };
            Body {
                soldier: Soldier::new(&unit, PlayerId(player), Some(&fighter)),
                ..body(id, x, 0.)
            }
        };
        let tank = make(1, -0.9, UnitType::Cavalry, 4, 1, false);
        let foot = make(2, 0.3, UnitType::Infantry, 1, 1, false);
        let ally = make(3, 0.3, UnitType::Infantry, 1, 1, true);
        let enemy = make(4, 0.3, UnitType::Infantry, 1, 2, true);
        let firing = make(5, 0.9, UnitType::Cavalry, 4, 2, true);
        assert!(close_pairs(&[tank, foot]).is_empty());
        assert_eq!(close_pairs(&[tank, ally]), [(0, 1)]);
        assert_eq!(close_pairs(&[tank, firing]), [(0, 1)]);
        assert!(tank.spacing(&enemy) <= UNIT_SPACING + 0.5);
        assert_eq!(firing.spacing(&body(6, 0., 0.)), UNIT_SPACING);
    }

    #[test]
    fn combat_contact_is_bounded_and_does_not_flip_sides_head_on() {
        let soldier = Some(Soldier {
            owner: PlayerId(1),
            fighting: true,
            diameter: 1.2,
            melee: true,
        });
        let front = Body {
            soldier,
            ..body(1, 0., 0.)
        };
        for turn in [-0.001, 0.001] {
            let rear = Body {
                soldier,
                heading: Some((1., turn)),
                ..body(2, -0.5, 0.)
            };
            let push = separation_pushes(&[front, rear]);
            assert!(push[0].by.0 > 0. && push[1].by.0 < 0.);
            assert!(push[0].by.0 < -push[1].by.0);
            for p in push {
                assert_eq!(p.by.1, 0., "a head-on contact should not sidestep");
                assert!(p.by.0.abs() <= 0.125 + f32::EPSILON);
            }
        }
    }

    #[test]
    fn workers_hold_their_spot_and_idlers_make_way() {
        let mut worker = body(1, 0.0, 0.0);
        worker.holds = true;
        let mut walker = body(2, -0.3, 0.0);
        walker.heading = Some((1.0, 0.0));
        let pushes = separation_pushes(&[worker, walker]);
        assert_eq!(pushes[0], Push::default());
        // Pushed back against its heading, the walker slides around, and
        // knows it was a unit holding its spot that pushed it.
        assert!(pushes[1].by.0 < 0.0 && pushes[1].by.1 != 0.0);
        assert!(pushes[1].held_off);

        // An idle unit in a walker's path steps sideways; the walker doesn't
        // slow down.
        let idle = body(1, 0.0, 0.0);
        let pushes = separation_pushes(&[idle, walker]);
        assert_eq!(pushes[1], Push::default());
        assert!(!pushes[0].held_off);
        assert_eq!(pushes[0].by.0, 0.0);
        assert_ne!(pushes[0].by.1, 0.0);
    }

    #[test]
    fn groups_spread_into_a_formation() {
        let map = shared::GameMap::generate(shared::MapKind::Open, 1, 64);
        let target = (2.0, 2.0);
        // One unit goes exactly where it was sent.
        assert_eq!(
            formation_spots(&map, Domain::Land, target, &[(9.0, 9.0)]),
            vec![target]
        );

        let units = [(10.0, 0.0), (2.5, 2.0), (-6.0, 4.0), (0.0, 9.0)];
        let spots = formation_spots(&map, Domain::Land, target, &units);
        // The nearest unit takes the centre; every spot is its own.
        assert_eq!(spots[1], target);
        for (i, a) in spots.iter().enumerate() {
            for b in &spots[..i] {
                assert!(shared::distance(a.0, a.1, b.0, b.1) >= FORMATION_SPACING - 1e-4);
            }
            assert!(shared::distance(a.0, a.1, target.0, target.1) <= 2.0 * FORMATION_SPACING);
        }
    }
}
