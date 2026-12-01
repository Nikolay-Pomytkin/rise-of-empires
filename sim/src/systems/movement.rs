//! Movement system
//!
//! Handles unit movement with naive steering, keeps units from standing on
//! top of each other, and spreads groups into a formation.
//! TODO: A* pathfinding implementation

use std::collections::BTreeMap;
use std::f32::consts::FRAC_1_SQRT_2;

use bevy_ecs::prelude::*;
use shared::EntityId;

use crate::components::*;
use crate::world::WorldMap;
use crate::TickScheduler;

/// Units whose centres are closer than this push apart, in tiles.
pub const UNIT_SPACING: f32 = 0.6;
/// Share of an overlap removed each tick, so crowds ease apart over a few
/// ticks instead of jittering.
const SEPARATION_RATE: f32 = 0.5;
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

/// Naive movement system - direct steering toward target.
///
/// Distance per tick comes from the sim tick duration, not render time,
/// so `SimRuntime::step` advances movement by exactly one fixed tick.
pub fn movement_system(
    mut commands: Commands,
    mut units: Query<(
        Entity,
        &Unit,
        &mut SimPosition,
        &MoveTarget,
        Option<&mut Velocity>,
    )>,
    tick: Res<TickScheduler>,
    map: Res<WorldMap>,
) {
    let dt = tick.tick_duration;

    for (entity, unit, mut pos, target, velocity) in units.iter_mut() {
        let dx = target.x - pos.x;
        let dz = target.z - pos.z;
        let distance = (dx * dx + dz * dz).sqrt();

        const ARRIVAL_THRESHOLD: f32 = 0.1;

        if distance < ARRIVAL_THRESHOLD {
            // Arrived at target
            if target.stop_on_arrival {
                commands.entity(entity).remove::<MoveTarget>();
                if let Some(mut vel) = velocity {
                    *vel = Velocity::zero();
                }
            }
        } else {
            // Move toward target
            let speed = unit.move_speed;
            let move_distance = speed * dt;
            let (next_x, next_z) = if move_distance >= distance {
                (target.x, target.z)
            } else {
                (
                    pos.x + dx / distance * move_distance,
                    pos.z + dz / distance * move_distance,
                )
            };

            // Units walk on land only. With no pathfinding yet, a unit
            // ordered across water stops at the shore.
            if !map.0.is_land(next_x, next_z) {
                commands.entity(entity).remove::<MoveTarget>();
                if let Some(mut vel) = velocity {
                    *vel = Velocity::zero();
                }
                continue;
            }

            if move_distance >= distance {
                // Will arrive this tick
                pos.x = target.x;
                pos.z = target.z;
            } else {
                // Normalize direction and move
                let nx = dx / distance;
                let nz = dz / distance;
                pos.x = next_x;
                pos.z = next_z;

                // Update velocity for interpolation
                if let Some(mut vel) = velocity {
                    vel.x = nx * speed;
                    vel.z = nz * speed;
                }
            }
        }
    }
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
    ),
    With<Unit>,
>;

/// A unit as separation sees it.
#[derive(Clone, Copy, Debug)]
struct Body {
    id: EntityId,
    x: f32,
    z: f32,
    /// A citizen at work: it keeps its spot and others go around it.
    holds: bool,
    /// Unit direction of travel, while walking.
    heading: Option<(f32, f32)>,
}

/// Push apart units standing closer than [`UNIT_SPACING`].
///
/// - Citizens at work hold their spot; others go around them.
/// - Idle units step aside, sideways, for a unit walking into them.
/// - Otherwise both give way equally.
///
/// A walking unit that is pushed within [`UNIT_SPACING`] of where it is
/// going has arrived: the spot is taken, so it stops beside it instead of
/// shoving forever. Pushes into water are skipped.
///
/// Deterministic: units are visited in sim-id order and only sums and square
/// roots are used.
pub fn separation_system(mut commands: Commands, mut units: SeparationQuery, map: Res<WorldMap>) {
    let mut bodies: Vec<Body> = units
        .iter()
        .map(|(_, sim, pos, target, task, _)| {
            let holds = task.is_some_and(|t| t.arrived && matches!(t.task, Task::Work { .. }));
            let heading = target.and_then(|t| unit_vector(t.x - pos.x, t.z - pos.z));
            Body {
                id: sim.id,
                x: pos.x,
                z: pos.z,
                holds,
                heading,
            }
        })
        .collect();
    bodies.sort_by_key(|body| body.id);

    let pushes = separation_pushes(&bodies);
    let pushed: BTreeMap<EntityId, (f32, f32)> = bodies
        .iter()
        .zip(pushes)
        .filter(|(_, push)| *push != (0.0, 0.0))
        .map(|(body, push)| (body.id, push))
        .collect();
    if pushed.is_empty() {
        return;
    }

    for (entity, sim, mut pos, target, task, velocity) in units.iter_mut() {
        let Some(&(px, pz)) = pushed.get(&sim.id) else {
            continue;
        };
        let (x, z) = (pos.x + px, pos.z + pz);
        if !map.0.is_land(x, z) {
            continue;
        }
        pos.x = x;
        pos.z = z;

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

/// How far to move each of `bodies` (sorted by id) so that no two stand
/// closer than [`UNIT_SPACING`]. Neighbours are found through a grid of
/// [`UNIT_SPACING`]-sized cells.
fn separation_pushes(bodies: &[Body]) -> Vec<(f32, f32)> {
    let cell = |v: f32| (v / UNIT_SPACING).floor() as i32;
    let mut grid: BTreeMap<(i32, i32), Vec<usize>> = BTreeMap::new();
    for (i, body) in bodies.iter().enumerate() {
        grid.entry((cell(body.x), cell(body.z)))
            .or_default()
            .push(i);
    }

    let mut pushes = vec![(0.0f32, 0.0f32); bodies.len()];
    for (i, a) in bodies.iter().enumerate() {
        let (cx, cz) = (cell(a.x), cell(a.z));
        for nz in cz - 1..=cz + 1 {
            for nx in cx - 1..=cx + 1 {
                let Some(others) = grid.get(&(nx, nz)) else {
                    continue;
                };
                for &j in others.iter().filter(|&&j| j > i) {
                    let b = &bodies[j];
                    let (dx, dz) = (b.x - a.x, b.z - a.z);
                    let d2 = dx * dx + dz * dz;
                    if d2 >= UNIT_SPACING * UNIT_SPACING || (a.holds && b.holds) {
                        continue;
                    }
                    let d = d2.sqrt();
                    // From a towards b.
                    let u = unit_vector(dx, dz)
                        .unwrap_or(PUSH_DIRECTIONS[((a.id.0 ^ b.id.0) % 8) as usize]);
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
                        (false, false, None, Some(h))
                            if h.0 * toward_a.0 + h.1 * toward_a.1 > 0.0 =>
                        {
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
                    pushes[i].0 += push_a.0 * amount;
                    pushes[i].1 += push_a.1 * amount;
                    pushes[j].0 += push_b.0 * amount;
                    pushes[j].1 += push_b.1 * amount;
                }
            }
        }
    }
    pushes
}

/// Where each unit of a group sent to `target` stands: the target itself,
/// then points of a square grid [`FORMATION_SPACING`] apart, nearest first,
/// skipping water. `units` are positions in command order; the unit nearest
/// the target gets the nearest spot (ties by order). Returns one spot per
/// unit, in the same order.
pub fn formation_spots(
    map: &shared::GameMap,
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
        .filter(|&(x, z)| map.is_land(x, z))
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

// =============================================================================
// A* Pathfinding Stub
// =============================================================================

/// Pathfinding request for async computation
/// TODO: A* pathfinding implementation
#[allow(dead_code)]
pub struct PathRequest {
    pub entity: Entity,
    pub start: (f32, f32),
    pub goal: (f32, f32),
}

/// Computed path
/// TODO: A* pathfinding implementation
#[allow(dead_code)]
pub struct Path {
    pub waypoints: Vec<(f32, f32)>,
    pub current_index: usize,
}

/// Pathfinding grid
/// TODO: A* pathfinding implementation
#[allow(dead_code)]
pub struct PathfindingGrid {
    pub width: u32,
    pub height: u32,
    pub tile_size: f32,
    pub blocked: Vec<bool>,
}

#[allow(dead_code)]
impl PathfindingGrid {
    pub fn new(width: u32, height: u32, tile_size: f32) -> Self {
        Self {
            width,
            height,
            tile_size,
            blocked: vec![false; (width * height) as usize],
        }
    }

    pub fn is_blocked(&self, x: u32, y: u32) -> bool {
        if x >= self.width || y >= self.height {
            return true;
        }
        self.blocked[(y * self.width + x) as usize]
    }

    pub fn set_blocked(&mut self, x: u32, y: u32, blocked: bool) {
        if x < self.width && y < self.height {
            self.blocked[(y * self.width + x) as usize] = blocked;
        }
    }

    /// Find path using A*
    /// TODO: A* pathfinding implementation
    pub fn find_path(&self, _start: (u32, u32), _goal: (u32, u32)) -> Option<Vec<(u32, u32)>> {
        // TODO: Implement A* algorithm
        // For now, return direct path
        None
    }
}

// =============================================================================
// Formation Stub
// =============================================================================

/// Formation types
/// TODO: Formation movement
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum FormationType {
    Line,
    Box,
    Wedge,
    Circle,
}

/// Formation component for groups of units
/// TODO: Formation movement
#[derive(Component, Clone, Debug)]
#[allow(dead_code)]
pub struct Formation {
    pub formation_type: FormationType,
    pub members: Vec<Entity>,
    pub spacing: f32,
}

#[allow(dead_code)]
impl Formation {
    pub fn new(formation_type: FormationType) -> Self {
        Self {
            formation_type,
            members: Vec::new(),
            spacing: 1.5,
        }
    }

    /// Calculate positions for formation members
    /// TODO: Formation movement
    pub fn calculate_positions(&self, _center: (f32, f32), _facing: f32) -> Vec<(f32, f32)> {
        // TODO: Implement formation position calculation
        Vec::new()
    }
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
            heading: None,
        }
    }

    #[test]
    fn overlapping_units_push_apart_equally() {
        let pushes = separation_pushes(&[body(1, 0.0, 0.0), body(2, 0.2, 0.0)]);
        assert!(pushes[0].0 < 0.0 && pushes[1].0 > 0.0);
        assert_eq!(pushes[0].0, -pushes[1].0);
        assert_eq!((pushes[0].1, pushes[1].1), (0.0, 0.0));
        // Far enough apart: nothing.
        let apart = separation_pushes(&[body(1, 0.0, 0.0), body(2, UNIT_SPACING, 0.0)]);
        assert_eq!(apart, vec![(0.0, 0.0); 2]);
    }

    #[test]
    fn units_on_one_spot_still_separate() {
        let pushes = separation_pushes(&[body(1, 3.0, 3.0), body(2, 3.0, 3.0)]);
        assert_ne!(pushes[0], (0.0, 0.0));
        assert_eq!(pushes[0].0, -pushes[1].0);
        assert_eq!(pushes[0].1, -pushes[1].1);
    }

    #[test]
    fn workers_hold_their_spot_and_idlers_make_way() {
        let mut worker = body(1, 0.0, 0.0);
        worker.holds = true;
        let mut walker = body(2, -0.3, 0.0);
        walker.heading = Some((1.0, 0.0));
        let pushes = separation_pushes(&[worker, walker]);
        assert_eq!(pushes[0], (0.0, 0.0));
        // Pushed back against its heading, the walker slides around.
        assert!(pushes[1].0 < 0.0 && pushes[1].1 != 0.0);

        // An idle unit in a walker's path steps sideways; the walker doesn't
        // slow down.
        let idle = body(1, 0.0, 0.0);
        let pushes = separation_pushes(&[idle, walker]);
        assert_eq!(pushes[1], (0.0, 0.0));
        assert_eq!(pushes[0].0, 0.0);
        assert_ne!(pushes[0].1, 0.0);
    }

    #[test]
    fn groups_spread_into_a_formation() {
        let map = shared::GameMap::generate(shared::MapKind::Open, 1, 64);
        let target = (2.0, 2.0);
        // One unit goes exactly where it was sent.
        assert_eq!(formation_spots(&map, target, &[(9.0, 9.0)]), vec![target]);

        let units = [(10.0, 0.0), (2.5, 2.0), (-6.0, 4.0), (0.0, 9.0)];
        let spots = formation_spots(&map, target, &units);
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
