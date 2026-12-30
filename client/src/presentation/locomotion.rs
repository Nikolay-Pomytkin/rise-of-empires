//! Facing and stride for a unit drawn from sheets.
//!
//! A clip with a stride advances by the distance the sprite actually moved,
//! in displayed grid tiles, not by a clock. Heading is one angle shared by
//! every clip, so a 16-direction walk and an 8-direction idle keep the same
//! way of facing. Nothing here touches the simulation.

use std::f32::consts::{PI, TAU};

use bevy::prelude::Vec2;

/// Course changes smaller than this are noise, including across the seam
/// at ±180°. A larger change is taken whole: there is no blend.
pub(crate) const HEADING_DEAD_BAND: f32 = 6.0 * PI / 180.0;
/// Stay in a facing sector until the heading is this far past its boundary.
pub(crate) const SECTOR_HYSTERESIS: f32 = 3.0 * PI / 180.0;
/// Displayed movement shorter than this is the sprite sitting still.
pub(crate) const JITTER_TILES: f32 = 1.0e-3;
/// Faster than a unit on a road is drawn. A quicker step is a correction
/// or a teleport, and does not feed the gait. A scout travels at 4.125 × 1.5 tiles/s
/// on a road before leader bonuses. Allow room for an uneven frame.
pub(crate) const MAX_GROUNDED_SPEED: f32 = 12.0;
/// How long a stopped stride may spend reaching a planted frame.
pub(crate) const SETTLE_SECONDS: f32 = 0.1;

/// What one displayed step does to a stride cycle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Travel {
    /// No time passed (a pause) or the marker did not move.
    Still,
    /// Shorter than [`JITTER_TILES`].
    Jitter,
    /// Too far for the time that passed: a correction, a seek, a teleport.
    Discontinuity,
    /// Real travel. `heading` is radians, 0 along +x, counter-clockwise.
    Moved { distance: f32, heading: f32 },
}

/// Where a stride clip is in its cycle after one sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Gait {
    /// Distance advanced the cycle. Show the walk.
    Cycle,
    /// Easing onto a planted frame. Show the walk, and do not keep stepping.
    Settle,
    /// Stepping has stopped. Show idle.
    Rest,
    /// A pause or a jump. Keep the clip and the phase.
    Hold,
}

/// Phase after [`tick_stride`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stride {
    pub phase: f32,
    pub settle: f32,
    pub gait: Gait,
}

/// Classify `step` (displayed grid tiles since the last sample) over `dt`.
pub(crate) fn classify_travel(step: Vec2, dt: f32) -> Travel {
    if !dt.is_finite() || dt <= 0.0 {
        return Travel::Still;
    }
    if !step.x.is_finite() || !step.y.is_finite() {
        return Travel::Discontinuity;
    }
    let distance = step.length();
    if distance <= JITTER_TILES {
        return Travel::Jitter;
    }
    let speed = distance / dt;
    if !speed.is_finite() || speed > MAX_GROUNDED_SPEED {
        return Travel::Discontinuity;
    }
    Travel::Moved {
        distance,
        heading: step.y.atan2(step.x).rem_euclid(TAU),
    }
}

/// Signed shortest turn from `from` to `to`, in (-π, π].
pub(crate) fn angle_delta(from: f32, to: f32) -> f32 {
    let mut turn = (to - from).rem_euclid(TAU);
    if turn > PI {
        turn -= TAU;
    }
    turn
}

/// Keep `current` when `sample` only wobbles. Otherwise take `sample`.
pub(crate) fn accept_heading(current: f32, sample: f32) -> f32 {
    if !sample.is_finite() {
        return if current.is_finite() { current } else { 0.0 };
    }
    let sample = sample.rem_euclid(TAU);
    if !current.is_finite() || angle_delta(current, sample).abs() > HEADING_DEAD_BAND {
        sample
    } else {
        current
    }
}

/// Heading of a grid vector, when it has a direction.
pub(crate) fn heading_of(v: Vec2) -> Option<f32> {
    if v.length_squared() <= 1e-12 || !v.x.is_finite() || !v.y.is_finite() {
        None
    } else {
        Some(v.y.atan2(v.x).rem_euclid(TAU))
    }
}

/// Centre angle of facing `index` in a sheet of `directions` rows.
pub(crate) fn heading_from_index(index: usize, directions: usize) -> f32 {
    if directions == 0 {
        0.0
    } else {
        (index % directions) as f32 * TAU / directions as f32
    }
}

/// Facing index for a grid vector: 0 = +x, counter-clockwise toward +z,
/// in equal steps. Matches the order the art pipeline renders in.
pub(crate) fn direction_index(v: Vec2, directions: usize) -> usize {
    if directions == 0 {
        return 0;
    }
    let step = TAU / directions as f32;
    let steps = (v.y.atan2(v.x) / step).round() as i32;
    steps.rem_euclid(directions as i32) as usize
}

/// Same rounding as [`direction_index`], from a heading in radians.
pub(crate) fn direction_of(heading: f32, directions: usize) -> usize {
    if directions == 0 || !heading.is_finite() {
        return 0;
    }
    let step = TAU / directions as f32;
    // atan2's range, so the seam rounds the same way as a vector does.
    let signed = angle_delta(0.0, heading);
    let steps = (signed / step).round() as i32;
    steps.rem_euclid(directions as i32) as usize
}

/// `held`, until `heading` has crossed that sector's boundary by
/// [`SECTOR_HYSTERESIS`].
pub(crate) fn direction_held(heading: f32, directions: usize, held: usize) -> usize {
    if directions == 0 || !heading.is_finite() {
        return 0;
    }
    let held = held % directions;
    let center = heading_from_index(held, directions);
    let limit = TAU / directions as f32 * 0.5 + SECTOR_HYSTERESIS;
    if angle_delta(center, heading).abs() <= limit {
        held
    } else {
        direction_of(heading, directions)
    }
}

/// The same way of facing, in another sheet's row count. Always in range.
pub(crate) fn map_direction(index: usize, from_bins: usize, to_bins: usize) -> usize {
    direction_of(heading_from_index(index, from_bins), to_bins)
}

/// Advance a cycle by `distance` tiles. `stride` tiles is one loop.
pub(crate) fn advance_gait(phase: f32, distance: f32, stride: f32) -> f32 {
    if !(stride.is_finite() && stride > 0.0) || !distance.is_finite() || distance <= 0.0 {
        return wrap_phase(phase);
    }
    wrap_phase(phase + distance / stride)
}

fn wrap_phase(phase: f32) -> f32 {
    if phase.is_finite() {
        phase.rem_euclid(1.0)
    } else {
        0.0
    }
}

/// Sample the nearest baked pose, including across the seam. A stance
/// then straddles its authored contact instead of lagging by up to a cell.
pub(crate) fn frame_in_cycle(phase: f32, frames: usize) -> usize {
    if frames == 0 {
        return 0;
    }
    (wrap_phase(phase) * frames as f32).round() as usize % frames
}

/// Wheels turn on the very first displacement and stop at any point.
/// When backing away from a target, keep the nose opposite the motion
/// and run the same baked strip backwards.
pub(super) fn roll(phase: f32, stride: f32, travel: Travel, reverse: bool) -> Option<(f32, f32)> {
    let Travel::Moved { distance, heading } = travel else {
        return None;
    };
    let turns = distance / stride;
    Some(if reverse {
        (wrap_phase(phase - turns), (heading + PI).rem_euclid(TAU))
    } else {
        (wrap_phase(phase + turns), heading)
    })
}

/// The nearest pose keeps a contact patch within half a frame of the
/// ground in either direction, including across the end of the strip.
pub(super) fn rolling_frame(phase: f32, frames: usize) -> usize {
    (wrap_phase(phase) * frames as f32).round() as usize % frames
}

/// The nearer of the two planted poses in a two-step cycle (phase 0 and ½).
/// A tie keeps going forward to the next plant.
pub(crate) fn nearest_plant(phase: f32) -> f32 {
    let phase = wrap_phase(phase);
    if (0.25..0.75).contains(&phase) {
        0.5
    } else {
        0.0
    }
}

/// Vary the initial lead foot without starting anyone in midair.
pub(crate) fn lead_foot(entity: u64) -> f32 {
    nearest_plant(beat_offset(entity, 1.0))
}

/// The first moving sample sets the foot down, even at a low frame rate.
/// Subsequent samples advance from there by distance travelled.
pub(crate) fn start_stride(phase: f32) -> Stride {
    Stride {
        phase: nearest_plant(phase),
        settle: 0.0,
        gait: Gait::Cycle,
    }
}

/// Finish the current step, never winding the legs back to the previous
/// contact. Show the landing for one sample before switching to idle.
fn finish_step(phase: f32, settle: f32, dt: f32, frames: usize) -> Stride {
    let phase = wrap_phase(phase);
    let plant = if phase < 0.5 { 0.0 } else { 0.5 };
    if frame_in_cycle(phase, frames) == frame_in_cycle(plant, frames) {
        return Stride {
            phase: plant,
            settle: 0.0,
            gait: Gait::Rest,
        };
    }

    // Use the usual quarter-cycle pace for a short finish. Only hurry a
    // longer step enough to land within the same stopping time.
    let next = plant + 0.5;
    let remaining = SETTLE_SECONDS - settle;
    // Five 20 ms samples can add up to just under 100 ms in f32.
    let advanced = if dt + f32::EPSILON >= remaining {
        next
    } else {
        let rate = (0.25 / SETTLE_SECONDS).max((next - phase) / remaining);
        (phase + rate * dt).min(next)
    };
    Stride {
        phase: wrap_phase(advanced),
        settle: (settle + dt).min(SETTLE_SECONDS),
        gait: Gait::Settle,
    }
}

/// One sample of a stride clip. `phase` is in cycles, `settle` in seconds.
pub(crate) fn tick_stride(
    phase: f32,
    settle: f32,
    travel: Travel,
    dt: f32,
    frames: usize,
    stride: f32,
) -> Stride {
    // A pause holds the pose. A jump is matched below: not a step, not a rest.
    if !dt.is_finite() || dt <= 0.0 {
        return Stride {
            phase: wrap_phase(phase),
            settle,
            gait: Gait::Hold,
        };
    }
    match travel {
        Travel::Moved { distance, .. } => Stride {
            phase: advance_gait(phase, distance, stride),
            settle: 0.0,
            gait: Gait::Cycle,
        },
        Travel::Discontinuity => Stride {
            phase: wrap_phase(phase),
            settle,
            gait: Gait::Hold,
        },
        Travel::Still | Travel::Jitter => finish_step(phase, settle, dt, frames),
    }
}

/// A stable point in a repeating loop, from a sim entity id. The same id
/// always starts at the same place; neighbours do not.
pub(crate) fn beat_offset(entity: u64, period: f32) -> f32 {
    if !period.is_finite() || period <= 0.0 {
        return 0.0;
    }
    let mixed = entity.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let frac = ((mixed >> 40) as u32 & 0x00FF_FFFF) as f32 / (1u32 << 24) as f32;
    frac * period
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(distance: f32, dt: f32) -> Travel {
        classify_travel(Vec2::new(distance, 0.0), dt)
    }

    #[test]
    fn sixteen_directions_round_and_wrap_with_the_vector_facing() {
        let step = TAU / 16.0;
        for index in 0..16 {
            let angle = index as f32 * step;
            let v = Vec2::new(angle.cos(), angle.sin());
            assert_eq!(direction_index(v, 16), index, "bin {index}");
            assert_eq!(direction_of(angle, 16), index, "angle {index}");
            assert!(direction_index(v, 16) < 16);
        }
        // The seam is one facing, not a jump from the last bin to the first.
        assert_eq!(direction_index(Vec2::new(1.0, 0.001), 16), 0);
        assert_eq!(direction_index(Vec2::new(1.0, -0.001), 16), 0);
        assert_eq!(direction_of(TAU - 0.001, 16), 0);
        assert_eq!(direction_of(-0.001, 16), 0);
        // Just past the boundary on the clockwise side is the last bin.
        let past = -(TAU / 32.0) - 0.02;
        let v = Vec2::new(past.cos(), past.sin());
        assert_eq!(direction_index(v, 16), 15);
        assert_eq!(direction_of(past, 16), 15);
        // Inside each bin, not on the boundary: atan2 of a boundary angle
        // can fall either side of a half-step.
        for index in 0..16 {
            let center = index as f32 * step;
            for delta in [-0.08_f32, 0.08] {
                let angle = center + delta;
                let v = Vec2::new(angle.cos(), angle.sin());
                assert_eq!(direction_index(v, 16), index, "{angle}");
                assert_eq!(direction_of(angle, 16), direction_index(v, 16), "{angle}");
                assert_eq!(direction_of(angle, 8), direction_index(v, 8), "{angle}");
            }
        }
    }

    #[test]
    fn hysteresis_holds_a_boundary_and_a_real_turn_switches() {
        let boundary = TAU / 32.0;
        let wobble = boundary + SECTOR_HYSTERESIS * 0.5;
        assert_eq!(direction_held(wobble, 16, 0), 0);
        let leaving = boundary + SECTOR_HYSTERESIS + 0.02;
        assert_eq!(direction_held(leaving, 16, 0), direction_of(leaving, 16));
        assert_ne!(direction_held(leaving, 16, 0), 0);
        // Across the seam, a small wobble stays on bin 0.
        let seam = TAU - SECTOR_HYSTERESIS * 0.5;
        assert_eq!(direction_held(seam, 16, 0), 0);
        // A quarter turn leaves at once.
        let quarter = TAU / 4.0;
        assert_eq!(direction_held(quarter, 16, 0), direction_of(quarter, 16));
    }

    #[test]
    fn a_small_zigzag_across_the_seam_does_not_change_heading() {
        let held = accept_heading(0.0, TAU - 2.0_f32.to_radians());
        assert_eq!(held, 0.0);
        assert_eq!(accept_heading(0.0, 2.0_f32.to_radians()), 0.0);
        let turn = 40.0_f32.to_radians();
        let taken = accept_heading(0.0, turn);
        assert!((angle_delta(taken, turn)).abs() < 1.0e-4);
    }

    #[test]
    fn eight_and_sixteen_share_exact_headings_and_stay_in_range() {
        for index in 0..8 {
            let fine = map_direction(index, 8, 16);
            assert_eq!(fine, index * 2);
            assert_eq!(map_direction(fine, 16, 8), index);
        }
        // An odd sixteenth is the neighbour eight, then an even sixteenth.
        for index in (1..16).step_by(2) {
            let coarse = map_direction(index, 16, 8);
            assert!(coarse < 8);
            let back = map_direction(coarse, 8, 16);
            assert_eq!(back % 2, 0);
            assert!(back < 16);
        }
        for from in [8usize, 16] {
            for to in [8usize, 16] {
                for index in 0..32 {
                    let mapped = map_direction(index, from, to);
                    assert!(mapped < to, "{index} {from}->{to} = {mapped}");
                }
            }
        }
        // Stopping quantises the same heading. The odd walk row comes back.
        let heading = heading_from_index(1, 16);
        assert_eq!(direction_of(heading, 16), 1);
        let idle = direction_of(heading, 8);
        assert!(idle < 8);
        assert_eq!(direction_of(heading, 16), 1);
        let _ = idle;
    }

    #[test]
    fn wheels_follow_each_displacement_including_the_first_and_the_wrap() {
        let stride = 1.5;
        for hz in [15, 30, 60, 120] {
            let mut phase = 0.;
            let dt = 1. / hz as f32;
            for frame in 1..=hz {
                let (next, _) = roll(phase, stride, moved(3. * dt, dt), false).unwrap();
                phase = next;
                let ground = 3. * frame as f32 * dt;
                let pose = rolling_frame(phase, 12) as f32 * stride / 12.;
                let slip = (pose - ground + stride * 0.5).rem_euclid(stride) - stride * 0.5;
                assert!(slip.abs() <= stride / 24. + 1e-5, "{hz} Hz: {slip}");
            }
            assert_eq!(rolling_frame(phase, 12), 0);
        }
        for sample in [moved(0.2, 0.), moved(0.0001, 0.01), moved(8., 0.01)] {
            assert_eq!(roll(0.3, stride, sample, false), None);
        }
    }

    #[test]
    fn the_same_distance_is_one_loop_whatever_the_frame_time() {
        let mut slow = 0.0;
        let mut fast = 0.0;
        for _ in 0..45 {
            let travel = moved(0.05, 0.05);
            slow = match travel {
                Travel::Moved { distance, .. } => advance_gait(slow, distance, 2.25),
                _ => panic!("a real step"),
            };
        }
        for _ in 0..9 {
            let travel = moved(0.25, 0.1);
            fast = match travel {
                Travel::Moved { distance, .. } => advance_gait(fast, distance, 2.25),
                _ => panic!("a real step"),
            };
        }
        assert!(slow < 1.0e-4, "{slow}");
        assert!(fast < 1.0e-4, "{fast}");
        assert!((slow - fast).abs() < 1.0e-4);
        // One stride is one cycle, and the frame is back at the plant.
        let once = advance_gait(0.2, 2.25, 2.25);
        assert!((once - 0.2).abs() < 1.0e-4);
        assert_eq!(frame_in_cycle(0.0, 16), 0);
        assert_eq!(frame_in_cycle(advance_gait(0.0, 2.25, 2.25), 16), 0);
        assert_eq!(frame_in_cycle(0.5, 16), 8);
    }

    #[test]
    fn a_pause_a_jitter_and_a_jump_do_not_advance_the_gait() {
        let phase = 0.3;
        let stride = 2.25;
        let frames = 16;
        let pause = tick_stride(phase, 0.0, moved(1.0, 0.0), 0.0, frames, stride);
        assert_eq!(pause.gait, Gait::Hold);
        assert!((pause.phase - phase).abs() < 1.0e-5);

        let jitter = classify_travel(Vec2::new(1.0e-4, 0.0), 1.0 / 60.0);
        assert!(matches!(jitter, Travel::Jitter));
        let held = tick_stride(phase, 0.0, jitter, 1.0 / 60.0, frames, stride);
        assert_ne!(held.gait, Gait::Cycle);
        assert!(held.phase <= 0.5);

        let jump = classify_travel(Vec2::new(4.0, 0.0), 1.0 / 60.0);
        assert!(matches!(jump, Travel::Discontinuity));
        let skipped = tick_stride(phase, 0.0, jump, 1.0 / 60.0, frames, stride);
        assert_eq!(skipped.gait, Gait::Hold);
        assert!((skipped.phase - phase).abs() < 1.0e-5);

        // A real walk at the citizen's speed still counts.
        let step = 2.625 / 60.0;
        assert!(matches!(moved(step, 1.0 / 60.0), Travel::Moved { .. }));
    }

    #[test]
    fn departure_uses_a_planted_foot_and_keeps_it_after_an_interruption() {
        let mut feet = [false; 2];
        for id in 0..32 {
            let start = start_stride(lead_foot(id));
            assert_eq!(start.gait, Gait::Cycle);
            assert_eq!(start.settle, 0.0);
            assert!(start.phase == 0.0 || start.phase == 0.5);
            feet[frame_in_cycle(start.phase, 16) / 8] = true;
        }
        assert_eq!(feet, [true, true]);
        assert_eq!(nearest_plant(0.25), 0.5);
        assert_eq!(nearest_plant(0.75), 0.0);
        for phase in [0.0, 0.5] {
            assert_eq!(start_stride(phase).phase, phase);
        }
    }

    #[test]
    fn every_stop_displays_the_next_contact_without_reversing_or_taking_another_step() {
        for fps in [15, 24, 30, 50, 60, 90, 100, 120, 144] {
            let dt = 1.0 / fps as f32;
            let limit = (SETTLE_SECONDS * fps as f32).ceil() as usize;
            for sample in 0..1024 {
                let mut phase = sample as f32 / 1024.0;
                let mut settle = 0.0;
                let first = frame_in_cycle(phase, 16);
                let landing = (8 - first % 8) % 8;
                let mut shown = 0;
                let mut ticks = 0;
                loop {
                    let tick = tick_stride(phase, settle, Travel::Still, dt, 16, 2.25);
                    if tick.gait == Gait::Rest {
                        assert_eq!(shown, landing, "missing contact at {sample}, {fps} fps");
                        assert_eq!(tick.phase, ((first + landing) % 16) as f32 / 16.0);
                        break;
                    }
                    assert_eq!(tick.gait, Gait::Settle);
                    ticks += 1;
                    assert!(ticks <= limit, "late stop at {sample}, {fps} fps");
                    let offset = (frame_in_cycle(tick.phase, 16) + 16 - first) % 16;
                    assert!(
                        (shown..=landing).contains(&offset),
                        "step at {sample}, {fps} fps"
                    );
                    shown = offset;
                    phase = tick.phase;
                    settle = tick.settle;
                }
            }
        }
    }

    #[test]
    fn a_partial_stop_holds_through_a_pause_or_correction_then_resumes_in_place() {
        let dt = 1.0 / 60.0;
        for phase in [0.2, 0.7] {
            let stopping = tick_stride(phase, 0.0, Travel::Jitter, dt, 16, 2.25);
            assert_eq!(stopping.gait, Gait::Settle);
            assert!(stopping.phase > phase);
            for (travel, time) in [(Travel::Still, 0.0), (Travel::Discontinuity, dt)] {
                let held = tick_stride(stopping.phase, stopping.settle, travel, time, 16, 2.25);
                assert_eq!(held.gait, Gait::Hold);
                assert_eq!(held.phase, stopping.phase);
                assert_eq!(held.settle, stopping.settle);
            }
            let resumed = tick_stride(
                stopping.phase,
                stopping.settle,
                moved(0.05, dt),
                dt,
                16,
                2.25,
            );
            assert_eq!(resumed.gait, Gait::Cycle);
            assert_eq!(resumed.settle, 0.0);
            assert_eq!(resumed.phase, advance_gait(stopping.phase, 0.05, 2.25));
        }
    }

    #[test]
    fn a_stop_settles_onto_a_plant_and_does_not_keep_cycling() {
        let mut phase = 0.3;
        let mut settle = 0.0;
        let mut saw_settle = false;
        let mut rested = false;
        for _ in 0..30 {
            let tick = tick_stride(phase, settle, Travel::Still, 1.0 / 60.0, 16, 2.25);
            // Settling never walks past the plant into another step.
            assert!(tick.phase < 0.5 + 1.0e-3 || tick.phase > 0.9);
            phase = tick.phase;
            settle = tick.settle;
            match tick.gait {
                Gait::Settle => saw_settle = true,
                Gait::Rest => {
                    rested = true;
                    break;
                }
                Gait::Cycle => panic!("a stop must not keep the gait cycling"),
                Gait::Hold => panic!("a real rest is not a pause"),
            }
            assert!(settle <= SETTLE_SECONDS + 1.0 / 60.0);
        }
        assert!(saw_settle);
        assert!(rested);
        assert!((phase - 0.5).abs() < 1.0e-3, "{phase}");

        let planted = tick_stride(0.0, 0.0, Travel::Still, 1.0 / 60.0, 16, 2.25);
        assert_eq!(planted.gait, Gait::Rest);
        assert_eq!(planted.phase, 0.0);
    }

    #[test]
    fn beat_offsets_stay_put_and_differ_by_citizen() {
        let period = 8.0 / 8.0;
        let first = beat_offset(10, period);
        let second = beat_offset(11, period);
        assert_ne!(first, second);
        assert_eq!(first, beat_offset(10, period));
        assert!(first >= 0.0 && first < period);
        assert!(second >= 0.0 && second < period);
        assert_eq!(beat_offset(10, 0.0), 0.0);
    }

    #[test]
    fn an_atlas_row_and_column_stay_on_the_sheet() {
        // Column is the frame, row is the heading: index = row * frames + column.
        // The layout helper lives with the sheet; this checks the facing
        // index that multiplies it cannot address another row.
        for direction in 0..16 {
            for frame in 0..16 {
                let index = direction * 16 + frame;
                assert!(index < 16 * 16);
                assert_eq!(index / 16, direction);
                assert_eq!(index % 16, frame);
            }
        }
        assert!(map_direction(15, 16, 8) < 8);
        assert!(frame_in_cycle(0.999, 16) < 16);
        assert_eq!(frame_in_cycle(1.0, 16), 0);
    }
}
