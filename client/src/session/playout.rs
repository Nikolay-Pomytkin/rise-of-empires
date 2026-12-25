//! When to show what a server has sent.
//!
//! The server plays twenty ticks a second, evenly. What it says of them
//! arrives less evenly: a line keeps one update longer than the next, and
//! hands over several at once after it has faltered. Shown the moment they
//! arrive, everything on the map stands still and leaps, over and over. So
//! updates wait here, and the picture runs by a clock of its own, as far
//! behind the server as nearly all of the latest updates have needed: no
//! further than before on a line that keeps time, and a little further on
//! one that doesn't.
//!
//! An update later than that makes the picture stand. It goes on from there
//! when the update comes, and makes up the time by running a little faster.
//! Only when it is a whole second behind does it leap: after a break in the
//! line, or a while in a browser's background tab, where nothing is drawn.

use std::collections::VecDeque;

use protocol::SnapshotDelta;

/// Frames that brought something, by which a line is judged: the last five
/// seconds or so.
const REMEMBERED: usize = 100;
/// How many of those may have come too late for the picture. One pause makes
/// one of them, however much it held up, and is no reason to lag behind for
/// the next five seconds.
const TOO_LATE: usize = 5;
/// Seconds the picture keeps back beyond what the line asks for.
const SPARE: f64 = 0.004;
/// Seconds the newest update may be ahead of the picture before it leaps
/// there.
const LEAP: f64 = 1.0;
/// How much faster and slower than the match the picture may run to come to
/// where it should be, and how much of the way it makes in a second.
const FASTER: f64 = 1.0;
const SLOWER: f64 = 0.3;
const PULL: f64 = 2.0;

/// The updates that have arrived and are not shown yet, and the clock the
/// picture runs by.
#[derive(Default)]
pub struct Playout {
    /// In the order of their ticks.
    waiting: VecDeque<SnapshotDelta>,
    /// Seconds, as the frames count them.
    clock: f64,
    /// How late the line has been: for each of the last frames that brought
    /// something, the moment of the frame before, which still had to do
    /// without, less when its tick was due, by a clock that began with tick
    /// 0. Only differences between them mean anything.
    late: VecDeque<f64>,
    /// How late the oldest update of this frame is, and the newest.
    arrived: Option<(f64, f64)>,
    /// The picture shows the match as it was this long ago, by that same
    /// clock.
    behind: Option<f64>,
}

/// What a frame is to show.
pub struct Due {
    /// The updates that take the world to the later of the two ticks the
    /// picture is between.
    pub updates: Vec<SnapshotDelta>,
    /// The moment to show, in ticks.
    pub moment: f64,
}

impl Playout {
    /// Forget everything: the whole world has arrived.
    pub fn restart(&mut self) {
        *self = Self::default();
    }

    /// An update has arrived, since the last frame. `step` is how many
    /// seconds a tick takes.
    pub fn arrived(&mut self, update: SnapshotDelta, step: f64) {
        let late = self.clock - update.tick as f64 * step;
        let first = self.arrived.map_or(late, |(first, _)| first);
        self.arrived = Some((first, late));
        self.waiting.push_back(update);
    }

    /// Let `seconds` pass, and say what to show then. `shown` is the newest
    /// tick the world has been brought to.
    pub fn advance(&mut self, seconds: f64, step: f64, shown: u64) -> Due {
        self.clock += seconds;
        if let Some((first, newest)) = self.arrived.take() {
            self.late.push_back(first);
            if self.late.len() > REMEMBERED {
                self.late.pop_front();
            }
            // Far ahead of the picture: go there, and judge the line anew.
            let ahead = self.waiting.back().map_or(0.0, |update| update.tick as f64)
                - self.moment(step).unwrap_or(f64::NEG_INFINITY);
            if ahead * step > LEAP {
                self.late = VecDeque::from([newest]);
                self.behind = None;
            }
        }
        let Some(wanted) = self.wanted(step) else {
            return Due {
                updates: Vec::new(),
                moment: shown as f64,
            };
        };
        let behind = match self.behind {
            None => wanted - SPARE,
            Some(behind) => {
                let pull = (behind - wanted) * PULL;
                behind - pull.clamp(-SLOWER, FASTER) * seconds
            }
        };
        self.behind = Some(behind);

        // Everything up to the tick after that moment.
        let mut moment = (self.clock - behind) / step;
        let mut updates = Vec::new();
        let mut last = shown;
        while let Some(update) = self
            .waiting
            .pop_front_if(|update| update.tick as f64 <= moment + 1.0 + 1e-6)
        {
            last = last.max(update.tick);
            updates.push(update);
        }
        moment = moment.max(last.saturating_sub(1) as f64);
        // Nothing to go on to: stand, and go on from here when it comes.
        if moment > last as f64 {
            moment = last as f64;
            self.behind = Some(self.clock - moment * step);
        }
        Due { updates, moment }
    }

    /// The moment the picture shows, in ticks.
    fn moment(&self, step: f64) -> Option<f64> {
        Some((self.clock - self.behind?) / step)
    }

    /// How far behind the picture should be: a tick, to have one to move on
    /// to, and as late as all but a few of the latest updates were.
    fn wanted(&self, step: f64) -> Option<f64> {
        let mut late: Vec<f64> = self.late.iter().copied().collect();
        late.sort_unstable_by(f64::total_cmp);
        // Of the first few, the latest: nothing is known of the line yet.
        let spare = TOO_LATE * late.len() / REMEMBERED;
        let late = late.len().checked_sub(1 + spare).map(|at| late[at])?;
        Some(late + step + SPARE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: f64 = 0.05;

    fn update(tick: u64) -> SnapshotDelta {
        let mut before = shared::WorldSnapshot::new(tick - 1);
        before.tick = tick - 1;
        let mut after = before.clone();
        after.tick = tick;
        protocol::diff(&before, &after)
    }

    /// Plays `seconds` of a match at `fps`, each update arriving `late(tick)`
    /// seconds after its tick. The picture's moment at every frame.
    fn play(fps: f64, seconds: f64, late: impl Fn(u64) -> f64) -> Vec<f64> {
        let mut playout = Playout::default();
        let mut shown = 0;
        let mut next = 1;
        // Nothing overtakes anything.
        let mut last = 0.0f64;
        let mut moments = Vec::new();
        for frame in 1..(seconds * fps) as u64 {
            let now = frame as f64 / fps;
            loop {
                last = last.max(next as f64 * STEP + late(next));
                if last > now {
                    break;
                }
                playout.arrived(update(next), STEP);
                next += 1;
            }
            let due = playout.advance(1.0 / fps, STEP, shown);
            for update in &due.updates {
                assert_eq!(update.tick, shown + 1, "one after the other");
                shown = update.tick;
            }
            assert!(due.moment <= shown as f64 + 1e-9);
            assert!(
                due.moment >= shown as f64 - 1.0 - 1e-9,
                "{} {shown}",
                due.moment
            );
            moments.push(due.moment);
        }
        moments
    }

    /// The least and the most the picture moves in a frame, once it has seen
    /// the line for a while, as a share of what it should.
    fn pace(moments: &[f64], fps: f64) -> (f64, f64) {
        let settled = &moments[moments.len() / 3..];
        let paces = settled.windows(2).map(|two| (two[1] - two[0]) * STEP * fps);
        paces.fold((f64::MAX, f64::MIN), |(least, most), pace| {
            (least.min(pace), most.max(pace))
        })
    }

    /// Up to `most` seconds, by chance.
    fn jitter(tick: u64, most: f64) -> f64 {
        let chance = tick
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        most * ((chance >> 40) % 1000) as f64 / 1000.0
    }

    #[test]
    fn a_line_that_keeps_time_is_shown_as_evenly_and_no_later() {
        for fps in [30.0, 60.0, 144.0] {
            let moments = play(fps, 20.0, |_| 0.08);
            let (least, most) = pace(&moments, fps);
            assert!(least > 0.97 && most < 1.03, "{fps}: {least} to {most}");
            // A tick behind the newest, what the line takes, and a frame.
            let end = (moments.len() as f64) / fps;
            let behind = end - moments.last().unwrap() * STEP;
            assert!(behind < 0.08 + STEP + 1.0 / fps + 0.01, "{fps}: {behind}");
        }
    }

    #[test]
    fn a_line_that_doesnt_is_shown_evenly_and_a_little_later() {
        for most in [0.02, 0.06, 0.15] {
            let moments = play(60.0, 60.0, |tick| 0.05 + jitter(tick, most));
            let (slowest, fastest) = pace(&moments, 60.0);
            assert!(slowest > 0.65, "{most}: {slowest}");
            assert!(fastest < 1.6, "{most}: {fastest}");
            let behind = 60.0 - moments.last().unwrap() * STEP;
            assert!(behind < 0.05 + most + STEP + 0.04, "{most}: {behind}");
        }
    }

    #[test]
    fn a_short_pause_is_made_up_without_a_leap() {
        // Nothing arrives between 20 and 20.7 seconds.
        let pause = |tick: u64| (20.7 - tick as f64 * STEP).max(0.05) * f64::from(tick >= 400);
        let moments = play(60.0, 40.0, |tick| pause(tick).max(0.05));
        let most = moments.windows(2).map(|two| two[1] - two[0]);
        let most = most.fold(0.0, f64::max);
        assert!(most < 2.2 * (1.0 / 60.0) / STEP, "{most} ticks in a frame");
        // Three seconds later it is where it was before.
        let behind = |at: f64| at - moments[(at * 60.0) as usize - 1] * STEP;
        assert!(
            (behind(23.7) - behind(19.0)).abs() < 0.02,
            "{}",
            behind(23.7)
        );
    }

    #[test]
    fn after_a_long_one_the_picture_leaps_to_now() {
        let moments = play(60.0, 40.0, |tick| {
            let at = tick as f64 * STEP;
            if (20.0..30.0).contains(&at) {
                30.0 - at
            } else {
                0.05
            }
        });
        let behind = |at: f64| at - moments[(at * 60.0) as usize - 1] * STEP;
        assert!(behind(29.9) > 9.0);
        assert!(behind(30.2) < 0.2, "{}", behind(30.2));
    }

    #[test]
    fn frames_that_were_not_drawn_are_leapt_over() {
        let mut playout = Playout::default();
        let mut shown = 0;
        for tick in 1..=100 {
            playout.arrived(update(tick), STEP);
            for due in playout.advance(STEP, STEP, shown).updates {
                shown = due.tick;
            }
        }
        // A minute in a background tab: the frames' clock hardly moved.
        for tick in 101..=1300 {
            playout.arrived(update(tick), STEP);
        }
        let due = playout.advance(0.25, STEP, shown);
        assert_eq!(due.updates.len(), 1300 - shown as usize);
        assert!(due.moment > 1298.0, "{}", due.moment);
        // And on from there, evenly.
        playout.arrived(update(1301), STEP);
        let on = playout.advance(STEP, STEP, 1300);
        assert!((on.moment - due.moment - 1.0).abs() < 0.1, "{}", on.moment);
    }

    #[test]
    fn the_whole_world_starts_it_over() {
        let mut playout = Playout::default();
        playout.arrived(update(7), STEP);
        playout.restart();
        let due = playout.advance(0.016, STEP, 900);
        assert!(due.updates.is_empty());
        assert_eq!(due.moment, 900.0);
        playout.arrived(update(901), STEP);
        let due = playout.advance(0.016, STEP, 900);
        assert_eq!(due.updates.len(), 1);
        assert!((due.moment - 900.0).abs() < 0.4, "{}", due.moment);
    }
}
