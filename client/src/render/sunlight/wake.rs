//! Drives the existing waterline quad from the displayed hull's travel.
//! Each mesh carries a compact velocity, so boats share one material.
use bevy::mesh::MeshTag;
use bevy::prelude::*;

use super::{SimVisual, StudySun};
use crate::iso::screen_to_grid;
use crate::presentation::locomotion::{classify_travel, Travel};

#[derive(Component, Default)]
pub(super) struct Wake {
    last: Option<Vec2>,
    velocity: Vec2,
}

impl Wake {
    fn sample(&mut self, grid: Vec2, dt: f32) -> u32 {
        let Some(last) = self.last.replace(grid) else {
            return 0;
        };
        let step = grid - last;
        let target = match classify_travel(step, dt) {
            Travel::Discontinuity => {
                self.velocity = Vec2::ZERO;
                return 0;
            }
            Travel::Moved { .. } => step / dt,
            _ => Vec2::ZERO,
        };
        if dt > 0. && dt.is_finite() {
            self.velocity = self.velocity.lerp(target, 1. - (-9. * dt).exp());
        }
        let speed = (self.velocity.length() / 3.2).min(1.);
        if speed < 0.025 {
            self.velocity = Vec2::ZERO;
            return 0;
        }
        // Rotate into the plane of the isometric sprite. UV y points down.
        // Both components span 0..254, with 127 as zero. The length sets
        // the strength of the bow and stern waves.
        let v = self.velocity.normalize() * (speed * std::f32::consts::FRAC_1_SQRT_2);
        let byte = |x: f32| (127. + 127. * x).round() as u32;
        byte(v.x - v.y) | (byte(-v.x - v.y) << 8)
    }
}

pub(super) fn update(
    sun: Res<StudySun>,
    time: Res<Time>,
    units: Query<(&SimVisual, &Transform)>,
    mut marks: Query<(&ChildOf, &mut Wake, &mut MeshTag)>,
) {
    for (parent, mut wake, mut tag) in &mut marks {
        let Ok((visual, body)) = units.get(parent.parent()) else {
            continue;
        };
        if !sun.enabled || !visual.revealed {
            if wake.last.is_some() {
                *wake = Wake::default();
                tag.value = 0;
            }
            continue;
        }
        let pos = screen_to_grid(body.translation.truncate());
        if tag.value == 0 && wake.last == Some(pos) {
            continue;
        }
        let value = wake.sample(pos, time.delta_secs());
        if tag.value != value {
            tag.value = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wake_tracks_the_screen_heading_and_decays_at_rest() {
        let mut wake = Wake::default();
        assert_eq!(wake.sample(Vec2::ZERO, 0.05), 0);
        let tag = wake.sample(Vec2::new(0.1, -0.1), 0.05);
        assert!(tag & 255 > 127);
        assert_eq!(tag >> 8, 127);
        for _ in 0..12 {
            wake.sample(Vec2::new(0.1, -0.1), 0.05);
        }
        assert_eq!(wake.sample(Vec2::new(0.1, -0.1), 0.05), 0);
    }

    #[test]
    fn speed_is_frame_independent_and_a_jump_leaves_no_trail() {
        for fps in [30, 60, 120] {
            let mut wake = Wake::default();
            for frame in 0..fps {
                let p = Vec2::splat(2. * frame as f32 / fps as f32);
                wake.sample(p, 1. / fps as f32);
            }
            let tag = wake.sample(Vec2::splat(2.), 1. / fps as f32);
            assert_eq!(tag & 255, 127);
            assert_eq!(tag >> 8, 15);
            assert_eq!(wake.sample(Vec2::splat(-20.), 0.05), 0);
        }
    }
}
