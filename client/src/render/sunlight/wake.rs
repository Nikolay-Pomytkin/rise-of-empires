//! The waterline follows the actual sprite row, even when a boat is at
//! rest or casting a net. Displayed travel drives a separate trailing wave.
use bevy::ecs::system::NonSend;
use bevy::mesh::MeshTag;
use bevy::prelude::*;

use super::{CitizenVisual, SimVisual, Sunlight};
use crate::game_state::GameState;
use crate::iso::screen_to_grid;
use crate::presentation::locomotion::{classify_travel, Travel};
use crate::session::SimSession;

#[derive(Component, Default)]
pub(super) struct Wake {
    last: Option<Vec2>,
    velocity: Vec2,
}

impl Wake {
    fn sample(&mut self, grid: Vec2, dt: f32) {
        let Some(last) = self.last.replace(grid) else {
            return;
        };
        let step = grid - last;
        let target = match classify_travel(step, dt) {
            Travel::Discontinuity => {
                self.velocity = Vec2::ZERO;
                return;
            }
            Travel::Still => {
                // Pause holds the wave. A seek while paused moves the boat
                // discontinuously and must not leave a trail at its new berth.
                if grid != last {
                    self.velocity = Vec2::ZERO;
                }
                return;
            }
            Travel::Moved { .. } => step / dt,
            Travel::Jitter => Vec2::ZERO,
        };
        // Through a corner, let the hull turn before the trailing water.
        // Keep the quick rise and decay when starting, coasting or stopping.
        let across = self.velocity.perp_dot(target).abs();
        let along = self.velocity.dot(target).abs();
        let rate = if across > 0.5 * along { 3.5 } else { 7. };
        self.velocity = self.velocity.lerp(target, 1. - (-rate * dt).exp());
        if target == Vec2::ZERO && self.velocity.length_squared() < 0.08 * 0.08 {
            self.velocity = Vec2::ZERO;
        }
    }

    // Encode four bytes in the existing instance tag. The shader shares
    // one material per hull size, with no per-boat textures or trail mesh.
    fn tag(&self, heading: f32) -> u32 {
        let forward = Vec2::from_angle(heading);
        // The isometric quad is already half-height. Rotate the hull into
        // the texture's y-down plane, without compressing it a second time.
        let axis = Vec2::new(forward.x - forward.y, -forward.x - forward.y)
            * std::f32::consts::FRAC_1_SQRT_2;
        let speed = (self.velocity.length() / 3.2).min(1.);
        // The old travel direction lags the new heading through a turn.
        // A reflection of the grid into UVs reverses the cross product.
        let bend = -forward.perp_dot(self.velocity.normalize_or_zero());
        let signed = |x: f32| (127. + 127. * x).round() as u32;
        signed(axis.x)
            | (signed(axis.y) << 8)
            | (((255. * speed).round() as u32) << 16)
            | (signed(bend) << 24)
    }
}

pub(super) fn update(
    sun: Res<Sunlight>,
    time: Res<Time>,
    state: Res<State<GameState>>,
    session: NonSend<SimSession>,
    units: Query<(&SimVisual, &CitizenVisual, &Transform, &ViewVisibility)>,
    mut marks: Query<(&ChildOf, &mut Wake, &mut MeshTag)>,
) {
    let dt = crate::presentation::effect_step(state.get(), &session, time.delta_secs());
    for (parent, mut wake, mut tag) in &mut marks {
        let Ok((visual, sprite, body, view)) = units.get(parent.parent()) else {
            continue;
        };
        if !sun.enabled || !visual.revealed || !view.get() {
            if wake.last.is_some() {
                *wake = Wake::default();
                tag.value = 0;
            }
            continue;
        }
        let pos = screen_to_grid(body.translation.truncate());
        if wake.last != Some(pos) || wake.velocity != Vec2::ZERO {
            wake.sample(pos, dt);
        }
        let value = wake.tag(sprite.displayed_heading());
        if tag.value != value {
            tag.value = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

    fn speed(tag: u32) -> u8 {
        (tag >> 16) as u8
    }

    #[test]
    fn the_reflection_keeps_its_heading_after_the_trail_dies_away() {
        let mut wake = Wake::default();
        let heading = -FRAC_PI_4;
        let still = wake.tag(heading);
        assert_eq!(speed(still), 0);
        assert_eq!(still & 255, 254);
        assert_eq!((still >> 8) & 255, 127);
        wake.sample(Vec2::ZERO, 0.05);
        let p = Vec2::new(0.1, -0.1);
        wake.sample(p, 0.05);
        assert!(speed(wake.tag(heading)) > 0);
        for _ in 0..12 {
            wake.sample(p, 0.05);
        }
        assert_eq!(wake.tag(heading), still);
        assert_ne!(wake.tag(FRAC_PI_2), still);
    }

    #[test]
    fn speed_is_frame_independent_and_a_jump_leaves_no_trail() {
        for fps in [30, 60, 120, 300] {
            let mut wake = Wake::default();
            for frame in 0..=fps {
                let p = Vec2::splat(2. * frame as f32 / fps as f32);
                wake.sample(p, 1. / fps as f32);
            }
            let tag = wake.tag(FRAC_PI_4);
            assert_eq!(tag & 255, 127);
            assert_eq!((tag >> 8) & 255, 0);
            assert_eq!(speed(tag), 225);
            assert_eq!(tag >> 24, 127);
            wake.sample(Vec2::splat(-20.), 0.05);
            assert_eq!(speed(wake.tag(FRAC_PI_4)), 0);
        }
    }

    #[test]
    fn the_wake_bends_into_the_previous_course_then_straightens() {
        let mut wake = Wake::default();
        for i in 0..10 {
            wake.sample(i as f32 * 0.1 * Vec2::X, 0.05);
        }
        let turn = wake.tag(FRAC_PI_2);
        assert!(turn >> 24 > 127);
        assert!(wake.tag(-FRAC_PI_2) >> 24 < 127);
        for i in 1..=20 {
            wake.sample(Vec2::new(0.9, i as f32 * 0.1), 0.05);
        }
        assert_eq!(wake.tag(FRAC_PI_2) >> 24, 127);
    }

    #[test]
    fn the_trail_stays_on_the_old_side_through_a_galley_turn() {
        for side in [-1., 1.] {
            let mut wake = Wake::default();
            for i in -30..=0 {
                wake.sample(Vec2::X * i as f32 * 0.08, 1. / 30.);
            }
            // A right angle at 30 fps on the 16-heading sailing sheet.
            for (i, row) in [1, 1, 2, 3, 3, 4].into_iter().enumerate() {
                wake.sample(Vec2::Y * side * (i + 1) as f32 * 0.08, 1. / 30.);
                let heading = side * row as f32 * FRAC_PI_4 / 2.;
                let bend = (wake.tag(heading) >> 24) as f32 - 127.;
                assert!(bend * side > 0.);
            }
        }
    }

    #[test]
    fn pause_freezes_the_wake_but_seeking_clears_it() {
        let mut wake = Wake::default();
        wake.sample(Vec2::ZERO, 0.05);
        wake.sample(0.1 * Vec2::X, 0.05);
        let moving = wake.tag(0.);
        assert!(speed(moving) > 0);
        wake.sample(0.1 * Vec2::X, 0.);
        assert_eq!(wake.tag(0.), moving);
        wake.sample(0.4 * Vec2::X, 0.);
        assert_eq!(speed(wake.tag(0.)), 0);
    }
}
