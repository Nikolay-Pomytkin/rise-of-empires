//! The last interpolated footfall can outlive the travel order. Finish it
//! before turning on two feet and picking up the first stroke.

use super::{locomotion, CitizenAnim, UnitLook, AXE_POSES};
use crate::render::CitizenArt;
use bevy::prelude::Vec2;
use shared::{CitizenActivity, CitizenState, EntityId};

/// Ease out of the planted stance over the first stride. Apply the same
/// offset to the sprite and its stride distance, never to the simulation.
pub(super) fn release(stance: Vec2, dt: f32) -> Vec2 {
    stance.move_towards(Vec2::ZERO, 2.5 * dt)
}

#[derive(Default)]
pub(super) struct Entry {
    seen: bool,
    turn: Option<Turn>,
}

pub(super) struct Turn {
    job: CitizenAnim,
    site: Option<EntityId>,
    elapsed: f32,
}

impl Entry {
    pub(super) fn job(&self) -> Option<CitizenAnim> {
        self.turn.as_ref().map(|turn| turn.job)
    }

    /// A newly loaded match, a seek or a reveal shows work already under
    /// way. Only play a transition if we saw the pose it would start from.
    pub(super) fn observe(&mut self, visible: bool) -> bool {
        let seen = self.seen;
        self.seen = visible;
        if !visible {
            self.turn = None;
        }
        visible && seen
    }

    /// Only a change from free feet to work. A new order or crop stage
    /// wins immediately, even while the worker is still turning.
    pub(super) fn approach(
        &mut self,
        previous: CitizenAnim,
        job: CitizenAnim,
        state: Option<&CitizenState>,
    ) -> Option<&mut Turn> {
        let eligible = matches!(previous, CitizenAnim::Walk | CitizenAnim::Idle)
            && state.is_some_and(|s| {
                matches!(
                    s.activity,
                    CitizenActivity::Working | CitizenActivity::Building
                )
            });
        let site = state.and_then(|s| s.building);
        if !eligible
            || self
                .turn
                .as_ref()
                .is_some_and(|t| t.site != site || t.job != job)
        {
            self.turn = None;
            return None;
        }
        Some(self.turn.get_or_insert(Turn {
            job,
            site,
            elapsed: 0.,
        }))
    }
}

impl Turn {
    /// The walk continues to face along its path until the foot lands.
    /// Pivot on the standing sheet. Keep a short beat to set the tool,
    /// varied by worker even for neighbours arriving side by side.
    pub(super) fn face(
        &mut self,
        id: EntityId,
        from: f32,
        target: &mut f32,
        gait: locomotion::Gait,
        dt: f32,
    ) -> bool {
        use locomotion::Gait;
        if gait != Gait::Rest {
            *target = from;
            return false;
        }
        let delta = locomotion::angle_delta(from, *target);
        let step = dt * std::f32::consts::TAU * 1.8;
        if delta.abs() > step {
            *target = from + step.copysign(delta);
            return false;
        }
        self.elapsed += dt;
        self.elapsed >= 0.055 + locomotion::beat_offset(id.0, 0.105)
    }
}

/// The shoulder chop, pick and hammer start on *contact*. Join on the
/// lift, after the baked debris clears. The power tools have other poses.
/// A kneel, if available, takes precedence and ends on frame zero.
pub(super) fn ready(
    job: CitizenAnim,
    id: EntityId,
    look: UnitLook,
    art: &CitizenArt,
) -> Option<(CitizenAnim, f32)> {
    let sheet = art.anim(job);
    if !art.has(job) || !sheet.here {
        return None;
    }
    // Use a different phase from the pause above. Otherwise the worker who
    // waited longer would also start further into the lift and catch up.
    let variation = locomotion::beat_offset(id.0.wrapping_mul(17), 2.);
    let frame = match job {
        CitizenAnim::Chop if sheet.frames == AXE_POSES => 6. + variation,
        CitizenAnim::Mine if matches!(look, UnitLook::Era(1 | 2)) => 6. + variation,
        CitizenAnim::Hammer => 4. + variation,
        // Hand in the seed bag; the scythe and bow saw start drawn back.
        CitizenAnim::Sow => 2.,
        _ => 0.,
    };
    Some((job, frame / sheet.fps))
}
