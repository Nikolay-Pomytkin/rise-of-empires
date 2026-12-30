//! The hull turns toward the course without slowing travel. A passenger
//! rests on the same sheet used for the crossing.
use std::f32::consts::TAU;

use super::locomotion::{angle_delta, beat_offset, SECTOR_HYSTERESIS};
use super::{strikes, CitizenAnim, CitizenVisual};
use crate::render::SheetAnim;
use bevy::prelude::Vec2;
use shared::EntityId;

#[cfg(test)]
mod tests;

/// The Churruca's attack sheet includes the bow flash. A passing plane
/// must never turn the ship, fire that gun or interrupt its recoil.
pub(super) fn broadside(
    ship: &CitizenVisual,
    attack: &SheetAnim,
    battle: &strikes::View<'_>,
    id: EntityId,
    shown: Vec2,
    live: bool,
) -> strikes::Pose {
    let surface = battle
        .session
        .naval_fire
        .0
        .iter()
        .find(|shot| shot.ship.id == id && !shot.flak);
    let struck = live && surface.is_some();
    let recovering =
        ship.anim == CitizenAnim::Attack && ship.clock * attack.fps < attack.frames as f32;
    let foe = (live && attack.here && (struck || recovering)).then(|| {
        // A zero vector keeps the displayed heading when the target is hidden.
        surface.map_or(shown, |shot| {
            let [x, _, z] = shot.target.position;
            if battle
                .fog
                .is_none_or(|fog| fog.shows(battle.viewer, shot.target.owner, x, z))
            {
                Vec2::new(x, z)
            } else {
                shown
            }
        })
    });
    strikes::Pose {
        foe,
        struck,
        frame: struck.then_some(0),
    }
}

/// A right angle in 200 ms. Even on a slow frame, leave room for the
/// sector's hysteresis so we don't skip the intervening row of artwork.
pub(super) fn turn(hull: f32, course: f32, directions: usize, dt: f32) -> f32 {
    if hull == course || dt <= 0. {
        return hull;
    }
    let sector = TAU / directions as f32;
    let limit = (1.25 * TAU * dt).min(sector - SECTOR_HYSTERESIS);
    let delta = angle_delta(hull, course);
    if delta.abs() <= limit {
        course
    } else {
        (hull + limit.copysign(delta)).rem_euclid(TAU)
    }
}

const SETTLED: f32 = 0.4;

/// The passenger stays on the boat sheet. At three quarters of a stroke
/// the blades are feathered above the water and the blade splashes gone.
/// The siege transport's sail uses the same clock, at its own frame rate.
pub(super) fn stroke(clock: &mut f32, sheet: &SheetAnim, still_for: f32, dt: f32) -> usize {
    let period = sheet.frames as f32 / sheet.fps;
    let lifted = period * 0.75;
    if still_for == 0. {
        *clock = (*clock + dt) % period;
    } else if *clock >= period {
        // A borrowed land clip can run for several cycles before the boat
        // arrives. Start a stationary passenger with the oars lifted.
        *clock = lifted;
    } else if *clock < lifted {
        // Coast through brief gaps between snapshots, then finish the
        // pull forwards. Never begin a fresh stroke after the oars lift.
        if still_for >= SETTLED {
            *clock = lifted;
        } else if still_for < 0.1 {
            *clock = (*clock + dt).min(lifted);
        } else {
            let remaining = SETTLED - still_for + dt;
            *clock += dt * ((lifted - *clock) / remaining).max(1.);
            *clock = clock.min(lifted);
        }
    }
    ((*clock * sheet.fps) as usize).min(sheet.frames - 1)
}

/// Lift only the artwork. Moving the root would drive the wake and shift
/// selection. Five heights keep the sprite atlas cache shared at rest.
pub(super) fn lift(still_for: f32, id: u64) -> f32 {
    if still_for <= SETTLED {
        return 0.;
    }
    let t = still_for - SETTLED;
    let swell = (2.6 * t + beat_offset(id, TAU)).sin();
    (2. * swell * (t * 3.).min(1.)).round() * 0.3
}
