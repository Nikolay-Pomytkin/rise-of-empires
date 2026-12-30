//! The two (three in Modern) recruits occupy one inset. The baker staggers
//! them by 1.2 cells each. Let the whole group plant before breaking ranks.
const FADE: u8 = 6;
pub(super) const FRAMES: u32 = 48;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Order {
    Hidden,
    Train,
    Dismiss,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Pose {
    pub frame: u32,
    pub alpha: f32,
}

#[derive(Default)]
pub(super) struct Drill {
    tick: u64,
    frame: u32,
    fade: u8,
    hold: u8,
}

impl Drill {
    /// The first request spawns a transparent child. Start its clock only
    /// once the atlas is here, even if the queue has been running for ages.
    pub fn sample(
        &mut self,
        tick: u64,
        yard: u64,
        order: Order,
        ready: impl FnOnce() -> bool,
    ) -> Option<Pose> {
        if order == Order::Hidden || tick < self.tick {
            *self = Self::default();
        }
        if self.fade == 0 {
            if order != Order::Train {
                return None;
            }
            if !ready() {
                return Some(Pose::default());
            }
            self.frame = 0;
            self.fade = 1;
            self.hold = (yard % 5) as u8;
            self.tick = tick;
        }
        // Repeated snapshots hold still. Discard excess time after a
        // long stall rather than jumping across a whole step.
        for at in tick.saturating_sub(4).max(self.tick)..tick {
            if order == Order::Dismiss && matches!(self.frame, 0..=2 | 15 | 29) {
                self.fade -= 1;
                if self.fade == 0 {
                    return None;
                }
            } else if self.fade < FADE {
                self.fade += 1;
            } else if self.hold > 0 {
                self.hold -= 1;
            } else {
                self.frame = (self.frame + 1) % FRAMES;
                // Two high steps, a short wait for the command, a salute
                // and a longer rest. Never stretch a swinging leg.
                let beat = yard.wrapping_mul(37).wrapping_add(at);
                self.hold = match self.frame {
                    15 => (yard % 3) as u8,
                    29 => 1 + (beat % 4) as u8,
                    0 => 3 + (beat % 7) as u8,
                    _ => 0,
                };
            }
        }
        self.tick = tick;
        let t = f32::from(self.fade) / f32::from(FADE);
        Some(Pose {
            frame: self.frame,
            alpha: t * t * (3. - 2. * t),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Order::*, *};

    #[test]
    fn late_arrival_pause_loss_of_sight_and_rewind() {
        let mut drill = Drill::default();
        for tick in [590, 621, 700] {
            assert_eq!(
                drill.sample(tick, 5, Train, || false),
                Some(Pose::default())
            );
        }
        let first = drill.sample(705, 5, Train, || true).unwrap();
        assert_eq!(first.frame, 0);
        assert!((0.0..0.1).contains(&first.alpha));
        assert_eq!(drill.sample(705, 5, Train, || unreachable!()), Some(first));
        for tick in 706..720 {
            drill.sample(tick, 5, Train, || unreachable!());
        }
        assert_ne!(drill.frame, 0);
        assert_eq!(drill.sample(6, 5, Train, || true), Some(first));
        assert_eq!(drill.sample(7, 5, Hidden, || true), None);
        assert_eq!(drill.sample(8, 5, Dismiss, || true), None);
        assert_eq!(drill.sample(9, 5, Train, || true), Some(first));
    }

    #[test]
    fn every_cancellation_finishes_the_step_before_fading() {
        for stop in 1..=80 {
            let mut drill = Drill::default();
            for tick in 0..stop {
                drill.sample(tick, 8, Train, || true);
            }
            let mut ended = false;
            for tick in stop..=stop + 25 {
                let Some(pose) = drill.sample(tick, 8, Dismiss, || true) else {
                    ended = true;
                    break;
                };
                if pose.alpha < 1. {
                    assert!(matches!(pose.frame, 0..=2 | 15 | 29));
                }
            }
            assert!(ended, "still drilling after cancellation at {stop}");
            let again = drill.sample(stop + 30, 8, Train, || true).unwrap();
            assert_eq!(again.frame, 0);
            assert!(again.alpha < 0.1);
        }
    }

    #[test]
    fn requeuing_during_dismissal_reverses_the_fade_in_place() {
        let mut drill = Drill::default();
        for tick in 0..=20 {
            drill.sample(tick, 5, Train, || true);
        }
        assert_eq!(drill.frame, 15);
        let held = drill.sample(21, 5, Dismiss, || true).unwrap();
        let dim = drill.sample(22, 5, Dismiss, || true).unwrap();
        assert_eq!(dim.frame, held.frame);
        assert!(dim.alpha < held.alpha);
        assert_eq!(drill.sample(23, 5, Train, || true), Some(held));
        assert_eq!(drill.sample(24, 5, Train, || true).unwrap().alpha, 1.);
    }

    #[test]
    fn neighbouring_yards_vary_the_rest_but_play_every_pose_in_order() {
        let laps = |yard| {
            let mut drill = Drill::default();
            let mut last = 0;
            let mut laps = Vec::new();
            for tick in 0..200 {
                let pose = drill.sample(tick, yard, Train, || true).unwrap();
                if pose.frame != last {
                    assert_eq!(pose.alpha, 1.);
                    assert_eq!(pose.frame, (last + 1) % FRAMES);
                    if pose.frame == 0 {
                        laps.push(tick);
                    }
                }
                last = pose.frame;
            }
            assert!(laps.len() >= 3);
            laps
        };
        assert_ne!(laps(3), laps(4));
        assert_eq!(laps(3), laps(3));
    }
}
