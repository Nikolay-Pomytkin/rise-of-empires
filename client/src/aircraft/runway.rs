//! A stand represents one whole squadron. Follow its leader off the apron,
//! then feed the wingmen into the formation behind it. Only an actual
//! transition from parked to airborne starts a launch. Flying back across
//! the base on patrol has no effect on the height of the formation.

use super::{
    ease, find, place_of, AirPhase, AirState, EntityId, Vec2, WorldSnapshot, ALTITUDE, FORMATION,
    STANDS,
};

/// Seconds to clear the field. Measured in simulation time so launch and
/// replay have the same path, even with interpolation or a pause.
const CLIMB: f32 = 0.8;
/// Begin the final approach eight tiles out. Reach the stand just before
/// the simulation parks the squadron (within one tile, plus interpolation).
const APPROACH: [f32; 2] = [1.6, 8.0];

#[derive(Default)]
pub(super) struct Runway {
    launch: Option<u64>,
    stand: Option<(EntityId, Route)>,
}

/// The common part of the taxi and climb for this frame. Zero is on the
/// stand and one is at cruising height, in either direction.
#[derive(Clone, Copy)]
pub(super) struct Route {
    stand: Vec2,
    angle: f32,
    turn: f32,
    progress: f32,
}

impl Route {
    fn follow(&mut self, heading: Vec2) {
        // Follow the unwrapped course. A small change across the direction
        // opposite the stand must not reverse a half-completed turn.
        let previous = Vec2::from_angle(self.angle + self.turn);
        self.turn += previous.angle_to(heading);
    }
}

pub(super) fn approach(world: &WorldSnapshot, air: &AirState, grid: Vec2) -> Option<f32> {
    let base = find(world, air.base?)?;
    let distance = place_of(base).distance(grid);
    Some((distance - APPROACH[0]) / (APPROACH[1] - APPROACH[0]))
}

pub(super) fn altitude(progress: f32) -> f32 {
    ease([0.05, 0.76], progress)
}

impl Runway {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn route(
        &mut self,
        world: &WorldSnapshot,
        id: EntityId,
        air: &AirState,
        grid: Vec2,
        launch: Option<u64>,
        lag: f32,
        rate: u32,
    ) -> Option<Route> {
        if launch.is_some() {
            self.launch = launch;
        }
        let progress = if air.phase == AirPhase::Returning {
            self.launch = None;
            approach(world, air, grid)?
        } else {
            let ticks = world.tick.checked_sub(self.launch?)? as f32 - lag;
            ticks / (rate.max(1) as f32 * CLIMB)
        };
        if progress >= 1.0 {
            *self = Self::default();
            return None;
        }
        let home = air.base?;
        // Match Homes::look's entity order. Walk the list only on entry
        // to the runway, never for every squadron or every render frame.
        if self.stand.is_none_or(|(base, ..)| base != home) {
            let index = world
                .entities
                .iter()
                .take_while(|e| e.id < id)
                .filter(|e| e.air.and_then(|a| a.base) == Some(home))
                .count();
            let &(offset, degrees) = STANDS.get(index)?;
            self.stand = Some((
                home,
                Route {
                    stand: place_of(find(world, home)?) + offset,
                    angle: degrees.to_radians(),
                    turn: 0.,
                    progress: 0.,
                },
            ));
        }
        let (_, route) = self.stand.as_mut()?;
        route.follow(Vec2::from(air.heading));
        route.progress = progress.max(0.);
        Some(*route)
    }
}

/// Height of the parked plane's pivot in world pixels, from the WHEELS
/// measurement in tools/art/blender/aircraft.py and the camera elevation.
pub(super) fn wheel_height(era: u8) -> f32 {
    let wheel = if era >= 4 { 0.33 } else { 0.415 };
    wheel * super::FLATTEN.x * 0.866_025_4
}

#[derive(Clone, Copy)]
pub(super) struct Station {
    pub grid: Vec2,
    pub lift: f32,
    pub nose: Vec2,
    pub opacity: f32,
}

impl Station {
    pub(super) fn new(
        route: Option<Route>,
        grid: Vec2,
        heading: Vec2,
        bank: f32,
        plane: usize,
        drift: Vec2,
        wheels: f32,
    ) -> Self {
        // On the way back the leader is the last one visible, just as
        // it is the first one to roll out. Only it occupies the stand.
        let t = route.map_or(1.0, |r| r.progress) - plane as f32 * 0.12;
        let up = altitude(t);
        let mut station = FORMATION[plane];
        // The inside wing tucks in a little on the turn.
        station.x -= station.y * bank.to_radians().sin() * 0.25;
        let offset = heading.rotate(station * (0.45 + 0.55 * up) + drift * up);
        let mut at = Self {
            grid: grid + offset,
            lift: ALTITUDE * up + wheels * (1.0 - up),
            nose: heading,
            opacity: if plane == 0 { 1.0 } else { ease([0.0, 0.2], t) },
        };
        if let Some(route) = route {
            let course = Vec2::from_angle(route.angle + route.turn);
            let swing = ease([0.0, 0.42], t);
            at.nose =
                Vec2::from_angle(route.angle + (route.turn + course.angle_to(heading)) * swing);
            at.grid = route.stand.lerp(at.grid, ease([0.0, 0.55], t));
        }
        at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turning_across_the_tail_keeps_the_taxi_turn_continuous() {
        let mut route = Route {
            stand: Vec2::ZERO,
            angle: 0.,
            turn: 179f32.to_radians(),
            progress: 0.21,
        };
        let mut nose = |degrees: f32| {
            let heading = Vec2::from_angle(degrees.to_radians());
            route.follow(heading);
            Station::new(
                Some(route),
                Vec2::X,
                heading,
                0.,
                0,
                Vec2::ZERO,
                wheel_height(3),
            )
            .nose
        };
        let a = nose(179.);
        let b = nose(-179.);
        assert!(a.angle_to(b).abs() < 2f32.to_radians());
    }
}
