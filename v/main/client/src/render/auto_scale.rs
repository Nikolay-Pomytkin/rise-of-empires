//! The map's resolution chosen by how the frames come (`RenderScale::Auto`).
//!
//! Drawing the map with fewer pixels helps only a machine held back by
//! filling them, and nothing says whether this one is: a browser gives no
//! account of where a frame's time went, only how long frames take. So
//! [`AutoScale`] finds out by trying.
//!
//! It wants thirty frames a second and no more: sharpness is given up for
//! a match that is not smooth enough to play, never for frames beyond that.
//! While a match draws clearly fewer, it takes pixels away a step at a time
//! until the frames come on time. One step that is no
//! faster says little: a display shows whole frames, so a frame that takes
//! a little less may still miss the same one. Two in a row that are no
//! faster say that pixels are not what holds the frames back (the match's
//! own work is). Then it goes back to the sharpest step that was nearly as
//! fast as the fastest, and asks no more than that pace until it tries
//! again, a good while later: a match changes, so what held it back may
//! too. Each try that gains nothing doubles the wait.
//!
//! Going back up is the same guess the other way. Frames that come on time
//! don't say how many more pixels there is time for: after a minute of them
//! it tries more, and takes them away again the moment the frames fall
//! short, waiting twice as long before each next try.
//!
//! Every change is a change in how sharp the map looks, so they are few:
//! a handful of steps, and seconds between them at the least.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use super::MatchArtLoading;
use crate::game_state::GameState;
use crate::settings::{RenderScale, Settings};

/// The pixels to a point the map may be drawn with, below the display's
/// own. Each is a little over half the pixels of the next.
const RUNGS: [f32; 5] = [0.75, 1.0, 1.25, 1.5, 2.0];
/// Where it starts until it has learnt what the machine can do: the
/// Balanced choice's, so a display with more pixels than that opens on a
/// frame it is likely to manage, and earns the rest.
const START: f32 = 1.5;
/// The frames a second it wants of a match: enough to play by. Past
/// these, pixels are worth more than frames.
const WANTED_FPS: f64 = 30.0;
/// The share of the frames wanted under which a window of them is slow:
/// clearly short, not a frame or two missed in a second.
const SLOW: f64 = 0.9;
/// The same while the player's frame limit is the pace it wants
/// (`FrameLimit::Thirty`): the limiter's waits end on the display's beat,
/// so now and then a frame waits a beat more, and a machine with time to
/// spare can average under [`SLOW`] of thirty without being slow. Under
/// this share (about one frame in three a beat late at sixty a second) it
/// is.
const LIMITED_SLOW: f64 = 0.75;
/// How much faster fewer pixels must bring the frames to count as faster.
/// (No more than one over [`SLOW`], or the step it goes back to could be
/// slow at once.)
const HELPED: f64 = 1.1;
/// The share of the frames it drew (of those wanted, at most) that more
/// pixels must leave it to be kept. Fewer are kept for a tenth more frames
/// and more only for nearly as many, so a step that is worth about that
/// much is not taken one way and then the other.
const KEPT: f64 = 0.95;
/// Steps down in a row that are no faster before the rest are left
/// untried.
const GIVE_UP_AFTER: u32 = 2;
/// The seconds of frames judged together, and the fewest frames, so that a
/// machine drawing two a second is judged on more than two.
const WINDOW_SECONDS: f64 = 1.0;
const WINDOW_FRAMES: usize = 5;
/// A frame this many times its window's middle one is a stall (a long
/// tick, an image arriving), not the pace, and is left out of it.
const STALL: f32 = 3.0;
/// A frame longer than this, in seconds, is a break in the match rather
/// than a frame of it: a tab that was put away.
const LONGEST_FRAME: f64 = 1.0;
/// Slow windows in a row before fewer pixels are tried.
const SLOW_WINDOWS: u32 = 2;
/// Windows a try is judged on.
const TRIAL_WINDOWS: u32 = 2;
/// Seconds that say nothing: after a break (a menu, a pause, the window in
/// the background, art still arriving) and after the resolution changed.
const AFTER_BREAK_SECONDS: f64 = 3.0;
const AFTER_CHANGE_SECONDS: f64 = 0.5;
/// Seconds of frames on time before more pixels are tried, at first. It
/// doubles each time that fails.
const TRY_MORE_AFTER: f64 = 60.0;
/// Seconds before fewer pixels are tried again after they did not help, at
/// first. It doubles each time too.
const TRY_FEWER_AFTER: f64 = 120.0;
/// The longest either wait grows to.
const LONGEST_WAIT: f64 = 960.0;

/// Whether a display with `display` pixels to a point is drawn with all of
/// them under `cap`.
fn whole(cap: f32, display: f32) -> bool {
    cap + 0.01 >= display
}

/// The next cap below `cap` on a display with `display` pixels to a point,
/// if there is one.
fn fewer(cap: f32, display: f32) -> Option<f32> {
    let from = cap.min(display);
    RUNGS.iter().rev().copied().find(|rung| *rung < from - 0.01)
}

/// The next cap above `cap`, if the display has more pixels than `cap`
/// draws: the display's own when no rung lies between.
fn more(cap: f32, display: f32) -> Option<f32> {
    if whole(cap, display) {
        return None;
    }
    let next = RUNGS.iter().copied().find(|rung| *rung > cap + 0.01);
    Some(
        next.filter(|next| !whole(*next, display))
            .unwrap_or(display),
    )
}

/// The frames a second `frames` (seconds each) came at, leaving out the
/// stalls among them.
fn pace(frames: &mut [f32]) -> f64 {
    frames.sort_unstable_by(f32::total_cmp);
    let Some(middle) = frames.get(frames.len() / 2).copied() else {
        return 0.0;
    };
    let (count, seconds) = frames
        .iter()
        .filter(|frame| **frame <= middle * STALL)
        .fold((0u32, 0.0f64), |(count, seconds), frame| {
            (count + 1, seconds + f64::from(*frame))
        });
    if seconds > 0.0 {
        f64::from(count) / seconds
    } else {
        0.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    /// Watching, at a resolution that stands.
    Steady,
    /// Fewer pixels are being tried (`AutoScale::tried` has the steps
    /// before this one).
    Fewer { windows: u32, fps: f64 },
    /// More pixels are being tried, after `from`, where frames came at
    /// `before` a second.
    More {
        from: f32,
        before: f64,
        windows: u32,
    },
}

/// A change [`AutoScale`] made, for the log.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScaleChange {
    pub from: f32,
    pub to: f32,
    pub why: &'static str,
    /// The frames a second of the window that settled it.
    pub fps: f64,
}

/// Picks the map's resolution from how long frames take. See the module's
/// notes.
#[derive(Resource, Debug, Clone)]
pub struct AutoScale {
    /// The most pixels to a point the map is drawn with. A display with no
    /// more than this is drawn with its own.
    cap: f32,
    /// The cap it last came to rest on, to start from next time.
    settled: Option<f32>,
    phase: Phase,
    /// The frames of the window being filled, and how long they took.
    window: Vec<f32>,
    window_seconds: f64,
    /// Seconds of frames still to let pass unjudged.
    quiet: f64,
    /// Slow windows in a row, and the pace of the last one before this.
    slow_windows: u32,
    last_fps: Option<f64>,
    /// Seconds of windows on time since the last slow one, or a change.
    good_seconds: f64,
    /// How long frames must come on time before more pixels are tried.
    try_more_after: f64,
    /// Seconds since more pixels were last kept.
    since_more: f64,
    /// How long fewer pixels are left untried the next time they don't
    /// help, and the seconds still to go of the last such wait.
    try_fewer_after: f64,
    no_fewer_for: f64,
    /// The caps of the way down it is on, sharpest first, and the frames a
    /// second each drew: the first is where it set out from.
    tried: Vec<(f32, f64)>,
    /// How many of the last of them were no faster than the best before.
    stale: u32,
    /// The pace it drew when fewer pixels last did no better: all that is
    /// asked of it until they are tried again (while `no_fewer_for` runs).
    reach: f64,
    /// The player's frame limit holds the pace to the one it wants, so the
    /// frames are judged by [`LIMITED_SLOW`].
    limited: bool,
}

impl Default for AutoScale {
    fn default() -> Self {
        Self::new(None)
    }
}

impl AutoScale {
    /// Whether the player's frame limit holds frames to the pace wanted.
    pub fn set_limited(&mut self, limited: bool) {
        self.limited = limited;
    }

    /// Starting from the cap `remembered` from an earlier run, if there is
    /// one.
    pub fn new(remembered: Option<f32>) -> Self {
        let remembered = remembered
            .filter(|cap| cap.is_finite() && *cap > 0.0)
            .map(|cap| cap.max(RUNGS[0]));
        Self {
            cap: remembered.unwrap_or(START),
            settled: remembered,
            phase: Phase::Steady,
            window: Vec::new(),
            window_seconds: 0.0,
            quiet: AFTER_BREAK_SECONDS,
            slow_windows: 0,
            last_fps: None,
            good_seconds: 0.0,
            try_more_after: TRY_MORE_AFTER,
            since_more: f64::INFINITY,
            try_fewer_after: TRY_FEWER_AFTER,
            no_fewer_for: 0.0,
            tried: Vec::new(),
            stale: 0,
            reach: f64::INFINITY,
            limited: false,
        }
    }

    /// The most pixels to a point to draw the map with now.
    pub fn cap(&self) -> f32 {
        self.cap
    }

    /// [`Self::cap`] as hundredths of a pixel to a point: 150 is 1.5.
    pub fn scale_x100(&self) -> u16 {
        scale_x100(self.cap)
    }

    /// The cap it last came to rest on, once it has tried anything: what to
    /// remember for the next run.
    pub fn settled(&self) -> Option<f32> {
        self.settled
    }

    /// The frames that follow say nothing of the match's pace (a menu, a
    /// pause, the window in the background), until [`AutoScale::frame`] is
    /// called again.
    pub fn pause(&mut self) {
        self.window.clear();
        self.window_seconds = 0.0;
        self.quiet = AFTER_BREAK_SECONDS;
        self.slow_windows = 0;
        self.last_fps = None;
        // A try begins again when the match does.
        match &mut self.phase {
            Phase::Steady => {}
            Phase::Fewer { windows, fps } => (*windows, *fps) = (0, 0.0),
            Phase::More { windows, .. } => *windows = 0,
        }
    }

    /// Take in a frame of a match that took `seconds`, on a display with
    /// `display` pixels to a point. Returns the change it made, if it made
    /// one.
    pub fn frame(&mut self, seconds: f64, display: f32) -> Option<ScaleChange> {
        let sound = seconds.is_finite() && seconds > 0.0 && display.is_finite() && display > 0.0;
        if !sound {
            return None;
        }
        if seconds > LONGEST_FRAME {
            self.pause();
            return None;
        }
        if self.quiet > 0.0 {
            self.quiet -= seconds;
            return None;
        }
        self.window.push(seconds as f32);
        self.window_seconds += seconds;
        if self.window_seconds < WINDOW_SECONDS || self.window.len() < WINDOW_FRAMES {
            return None;
        }
        let fps = pace(&mut self.window);
        let elapsed = self.window_seconds;
        self.window.clear();
        self.window_seconds = 0.0;
        let before = self.cap;
        let why = self.judge(fps, elapsed, display)?;
        Some(ScaleChange {
            from: before,
            to: self.cap,
            why,
            fps,
        })
    }

    /// Look at a window of frames that came at `fps` a second over
    /// `elapsed` seconds. Returns why the cap changed, if it did.
    fn judge(&mut self, fps: f64, elapsed: f64, display: f32) -> Option<&'static str> {
        self.no_fewer_for = (self.no_fewer_for - elapsed).max(0.0);
        self.since_more += elapsed;
        // While fewer pixels are left untried, the pace they did not better
        // is all that is asked: more pixels that keep it are kept.
        let asked = if self.no_fewer_for > 0.0 {
            WANTED_FPS.min(self.reach)
        } else {
            WANTED_FPS
        };
        let slow = if self.limited { LIMITED_SLOW } else { SLOW };
        let enough = slow * asked;
        let last = self.last_fps.replace(fps);

        match self.phase {
            Phase::Steady if fps < enough => {
                self.good_seconds = 0.0;
                self.slow_windows += 1;
                if self.slow_windows < SLOW_WINDOWS || self.no_fewer_for > 0.0 {
                    return None;
                }
                let to = fewer(self.cap, display)?;
                // More pixels that are taken away again this soon were
                // never there to spare.
                if self.since_more < self.try_more_after {
                    self.try_more_after = (self.try_more_after * 2.0).min(LONGEST_WAIT);
                }
                self.since_more = f64::INFINITY;
                let before = last.map_or(fps, |last| (last + fps) / 2.0);
                self.tried.clear();
                self.tried.push((self.cap, before));
                self.stale = 0;
                self.try_fewer(to);
                Some("frames are short: trying fewer pixels")
            }
            Phase::Steady => {
                self.slow_windows = 0;
                self.good_seconds += elapsed;
                if self.good_seconds < self.try_more_after {
                    return None;
                }
                let to = more(self.cap, display)?;
                self.phase = Phase::More {
                    from: self.cap,
                    before: last.map_or(fps, |last| (last + fps) / 2.0),
                    windows: 0,
                };
                self.change_to(to);
                Some("frames are on time: trying more pixels")
            }
            Phase::Fewer { windows, fps: sum } => {
                let (windows, sum) = (windows + 1, sum + fps);
                if windows < TRIAL_WINDOWS {
                    self.phase = Phase::Fewer { windows, fps: sum };
                    return None;
                }
                self.fewer_tried(sum / f64::from(windows), enough, display)
            }
            Phase::More { from, before, .. } if fps < enough.max(KEPT * before.min(WANTED_FPS)) => {
                self.try_more_after = (self.try_more_after * 2.0).min(LONGEST_WAIT);
                self.change_to(from);
                self.rest();
                Some("more pixels were too many: back")
            }
            Phase::More {
                from,
                before,
                windows,
            } => {
                if windows + 1 < TRIAL_WINDOWS {
                    self.phase = Phase::More {
                        from,
                        before,
                        windows: windows + 1,
                    };
                } else {
                    self.since_more = 0.0;
                    self.rest();
                }
                None
            }
        }
    }

    /// The step down being tried drew `fps` frames a second, where `enough`
    /// would do: stay, go on down, or go back.
    fn fewer_tried(&mut self, fps: f64, enough: f64, display: f32) -> Option<&'static str> {
        if fps >= enough {
            self.try_fewer_after = TRY_FEWER_AFTER;
            self.rest();
            return None;
        }
        let fastest = |tried: &[(f32, f64)]| tried.iter().map(|(_, fps)| *fps).fold(0.0, f64::max);
        if fps >= fastest(&self.tried) * HELPED {
            self.stale = 0;
        } else {
            self.stale += 1;
        }
        self.tried.push((self.cap, fps));
        if self.stale < GIVE_UP_AFTER {
            if let Some(to) = fewer(self.cap, display) {
                self.try_fewer(to);
                return Some("still short: trying fewer pixels yet");
            }
        }
        // As far down as it goes, and still short. The sharpest that was
        // nearly as fast as the fastest is the one worth having, and its
        // pace all that is asked for now.
        let fastest = fastest(&self.tried);
        let (keep, pace) = self
            .tried
            .iter()
            .copied()
            .find(|(_, fps)| *fps * HELPED >= fastest)?;
        let gained = self.tried.first().is_some_and(|(start, _)| *start != keep);
        self.reach = pace;
        self.no_fewer_for = self.try_fewer_after;
        self.try_fewer_after = if gained {
            TRY_FEWER_AFTER
        } else {
            (self.try_fewer_after * 2.0).min(LONGEST_WAIT)
        };
        let moved = keep != self.cap;
        if moved {
            self.change_to(keep);
        }
        self.rest();
        match (moved, gained) {
            (false, _) => None,
            (true, true) => Some("no faster below this: back to the sharpest as fast"),
            (true, false) => Some("fewer pixels were no faster: back"),
        }
    }

    /// Draw with at most `to` pixels to a point from now on, and judge
    /// nothing until the change has gone through.
    fn change_to(&mut self, to: f32) {
        self.cap = to;
        self.quiet = AFTER_CHANGE_SECONDS;
        self.good_seconds = 0.0;
        self.slow_windows = 0;
        self.last_fps = None;
    }

    /// Try the map with at most `to` pixels to a point.
    fn try_fewer(&mut self, to: f32) {
        self.phase = Phase::Fewer {
            windows: 0,
            fps: 0.0,
        };
        self.change_to(to);
    }

    /// The cap stands.
    fn rest(&mut self) {
        self.phase = Phase::Steady;
        self.settled = Some(self.cap);
        self.tried.clear();
        self.good_seconds = 0.0;
        self.slow_windows = 0;
    }

    /// A line for the debug window, on a display with `display` pixels to
    /// a point.
    pub fn readout(&self, display: f32) -> String {
        let drawn = if whole(self.cap, display) {
            "every pixel".to_owned()
        } else {
            format!("{} px a point", self.cap)
        };
        let pace = self
            .last_fps
            .map_or(String::new(), |fps| format!(", {fps:.0} fps"));
        let doing = match self.phase {
            Phase::Steady if self.quiet > 0.0 => " (waiting)",
            Phase::Steady => "",
            Phase::Fewer { .. } => " (trying fewer)",
            Phase::More { .. } => " (trying more)",
        };
        format!("Auto resolution: {drawn}{pace}{doing}")
    }
}

/// `scale` pixels to a point as hundredths: 150 is 1.5, 100 is 1.0.
pub fn scale_x100(scale: f32) -> u16 {
    if !scale.is_finite() || scale <= 0.0 {
        return 0;
    }
    (scale * 100.0).round().clamp(0.0, 1000.0) as u16
}

/// The pixels to a point the map is drawn with now, as hundredths, from the
/// player's choice and (when it is Auto) what [`AutoScale`] has settled on.
pub fn active_scale_x100(settings: &Settings, auto: &AutoScale, display: f32) -> u16 {
    let scale = settings
        .render_scale
        .reduced(display, auto.cap())
        .unwrap_or(if display.is_finite() && display > 0.0 {
            display
        } else {
            return auto.scale_x100();
        });
    scale_x100(scale)
}

/// Feed [`AutoScale`] the frames of a match, while the map's resolution is
/// left to it, and have `Settings` remember where it comes to rest.
pub fn watch_frames(
    mut auto: ResMut<AutoScale>,
    mut settings: ResMut<Settings>,
    state: Res<State<GameState>>,
    time: Res<Time<Real>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    seen: Res<crate::pacing::Seen>,
    art_loading: Res<MatchArtLoading>,
    tips: Res<crate::ui::Tips>,
) {
    let window = windows.single().ok();
    let window = window.filter(|window| window.focused && seen.0);
    // A match being played, in front, with its art in and its tips away:
    // anything else draws at another pace, or for another reason.
    let playing = settings.render_scale == RenderScale::Auto
        && *state.get() == GameState::InGame
        && !art_loading.waiting()
        && !tips.holds();
    let (Some(window), true) = (window, playing) else {
        auto.pause();
        return;
    };
    auto.set_limited(settings.frame_limit == crate::settings::FrameLimit::Thirty);
    if let Some(change) = auto.frame(time.delta_secs_f64(), window.scale_factor()) {
        info!(
            "Map resolution: at most {} pixels a point, from {}, at {:.0} frames a second ({})",
            change.to, change.from, change.fps, change.why
        );
    }
    if auto.settled() != settings.auto_scale {
        settings.auto_scale = auto.settled();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A machine whose frames take `fixed` seconds of work whatever the
    /// resolution, plus `per_pixel` for every pixel to a point squared, on
    /// a display that shows `hz` whole frames a second with `display`
    /// pixels to a point.
    #[derive(Clone, Copy)]
    struct Machine {
        fixed: f64,
        per_pixel: f64,
        hz: f64,
        display: f32,
    }

    impl Machine {
        /// How long a frame takes with the map drawn under `cap`: the
        /// work, held to the display's next frame.
        fn frame(&self, cap: f32) -> f64 {
            let density = f64::from(cap.min(self.display));
            let work = self.fixed + self.per_pixel * density * density;
            let shown = 1.0 / self.hz;
            (work / shown - 1e-9).ceil().max(1.0) * shown
        }

        fn fps(&self, cap: f32) -> f64 {
            (1.0 / self.frame(cap)).round()
        }
    }

    /// Play `seconds` of a match on `machine`, and return the caps it
    /// changed to.
    fn play(auto: &mut AutoScale, machine: Machine, seconds: f64) -> Vec<f32> {
        let mut caps = Vec::new();
        let mut played = 0.0;
        while played < seconds {
            let frame = machine.frame(auto.cap());
            played += frame;
            if let Some(change) = auto.frame(frame, machine.display) {
                assert_eq!(change.to, auto.cap());
                assert_ne!(change.from, change.to);
                caps.push(change.to);
            }
        }
        caps
    }

    /// A laptop with a dense display and a weak graphics chip: thirty
    /// frames a second only at one pixel to a point or below.
    const WEAK_AND_DENSE: Machine = Machine {
        fixed: 0.006,
        per_pixel: 0.018,
        hz: 60.0,
        display: 2.0,
    };
    /// One that draws every pixel with time to spare.
    const STRONG: Machine = Machine {
        fixed: 0.003,
        per_pixel: 0.001,
        hz: 60.0,
        display: 2.0,
    };
    /// One held back by the match's own work, not by pixels: twenty frames
    /// a second whatever is drawn.
    const BUSY: Machine = Machine {
        fixed: 0.045,
        per_pixel: 0.0001,
        hz: 60.0,
        display: 2.0,
    };

    #[test]
    fn scale_as_hundredths_is_the_rung_times_a_hundred() {
        assert_eq!(scale_x100(1.5), 150);
        assert_eq!(scale_x100(1.0), 100);
        assert_eq!(scale_x100(0.75), 75);
        assert_eq!(AutoScale::new(None).scale_x100(), 150);
        let settings = Settings {
            render_scale: RenderScale::Fast,
            ..Settings::default()
        };
        let auto = AutoScale::new(None);
        assert_eq!(active_scale_x100(&settings, &auto, 2.0), 100);
        let sharp = Settings {
            render_scale: RenderScale::Sharp,
            ..Settings::default()
        };
        assert_eq!(active_scale_x100(&sharp, &auto, 2.0), 200);
        assert_eq!(
            RenderScale::ALL.map(|scale| scale.label().to_ascii_lowercase()),
            ["auto", "sharp", "balanced", "fast"]
        );
    }

    #[test]
    fn rungs_run_from_the_displays_own_down_to_three_quarters() {
        let ladder = |display: f32| {
            let mut caps = vec![display];
            while let Some(next) = fewer(*caps.last().unwrap(), display) {
                caps.push(next);
            }
            caps
        };
        assert_eq!(ladder(1.0), [1.0, 0.75]);
        assert_eq!(ladder(1.25), [1.25, 1.0, 0.75]);
        assert_eq!(ladder(2.0), [2.0, 1.5, 1.25, 1.0, 0.75]);
        assert_eq!(ladder(3.0), [3.0, 2.0, 1.5, 1.25, 1.0, 0.75]);
        // And back up the same way, to the display's own and no further.
        for display in [1.0, 1.25, 1.5, 2.0, 2.625, 3.0] {
            let down = ladder(display);
            let mut up = vec![0.75];
            while let Some(next) = more(*up.last().unwrap(), display) {
                up.push(next);
            }
            up.reverse();
            assert_eq!(up, down, "{display}");
            assert_eq!(more(display, display), None);
            // A cap above the display is the display's own.
            assert_eq!(more(display + 1.0, display), None);
            assert_eq!(fewer(display + 1.0, display), down.get(1).copied());
        }
        assert_eq!(fewer(0.75, 2.0), None);
        // A browser zoomed out has fewer pixels to a point than any rung.
        assert_eq!(fewer(1.5, 0.5), None);
        assert_eq!(more(1.5, 0.5), None);
    }

    #[test]
    fn a_stall_is_left_out_of_the_pace() {
        let mut frames = vec![1.0 / 60.0; 60];
        assert!((pace(&mut frames) - 60.0).abs() < 0.01);
        // A long tick or two in a second of frames on time.
        frames.extend([0.12, 0.2]);
        assert!((pace(&mut frames) - 60.0).abs() < 0.01);
        // But every other frame missed is the pace.
        let mut missed: Vec<f32> = (0..40)
            .map(|frame| {
                if frame % 2 == 0 {
                    1.0 / 60.0
                } else {
                    2.0 / 60.0
                }
            })
            .collect();
        assert!((pace(&mut missed) - 40.0).abs() < 0.01);
        assert_eq!(pace(&mut []), 0.0);
    }

    #[test]
    fn a_step_it_goes_back_to_is_never_slow_at_once() {
        // The sharpest step nearly as fast as the fastest becomes all that
        // is asked: it must pass for enough.
        assert!(HELPED * SLOW <= 1.0);
    }

    #[test]
    fn a_dense_display_starts_at_the_balanced_cap_and_an_ordinary_one_whole() {
        let auto = AutoScale::new(None);
        assert_eq!(auto.cap(), RenderScale::Balanced.cap(0.0).unwrap());
        assert!(whole(auto.cap(), 1.0) && whole(auto.cap(), 1.5));
        assert!(!whole(auto.cap(), 2.0));
        // Nothing is remembered until something has been tried.
        assert_eq!(auto.settled(), None);
        // What an earlier run came to is where the next starts.
        assert_eq!(AutoScale::new(Some(1.0)).cap(), 1.0);
        assert_eq!(AutoScale::new(Some(1.0)).settled(), Some(1.0));
        // Nonsense in a settings file is no start at all.
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(AutoScale::new(Some(bad)).cap(), START, "{bad}");
        }
        assert_eq!(AutoScale::new(Some(0.1)).cap(), 0.75);
    }

    #[test]
    fn a_weak_machine_steps_down_until_it_draws_thirty() {
        let machine = WEAK_AND_DENSE;
        // A display shows whole frames: one step down is no faster, and
        // the second is.
        assert_eq!(
            [1.5, 1.25, 1.0, 0.75].map(|cap| machine.fps(cap)),
            [20.0, 20.0, 30.0, 60.0]
        );
        let mut auto = AutoScale::new(None);
        // Down to thirty, and not on to sixty.
        assert_eq!(play(&mut auto, machine, 20.0), [1.25, 1.0]);
        assert_eq!(auto.settled(), Some(1.0));
        assert_eq!(auto.phase, Phase::Steady);
    }

    #[test]
    fn under_a_limit_of_thirty_a_late_beat_now_and_then_is_not_slow() {
        // Frames held to thirty a second on a sixty a second display: one
        // in four waits a beat more (50 ms), 26.7 frames a second, under
        // the usual bar but drawn with time to spare.
        let frames = [1.0 / 30.0, 1.0 / 30.0, 1.0 / 30.0, 0.05];
        let fps = 4.0 / frames.iter().sum::<f64>();
        assert!(fps < SLOW * WANTED_FPS && fps > LIMITED_SLOW * WANTED_FPS);
        let feed = |auto: &mut AutoScale| {
            let mut changes = Vec::new();
            for frame in frames.iter().cycle().take(4 * 30 * 60) {
                if let Some(change) = auto.frame(*frame, 2.0) {
                    changes.push(change.to);
                }
            }
            changes
        };
        // Never fewer pixels (it may try more, as frames on time do).
        let mut limited = AutoScale::new(None);
        limited.set_limited(true);
        assert!(feed(&mut limited).iter().all(|&cap| cap >= START));
        // Without the limit the same frames would be slow.
        let mut free = AutoScale::new(None);
        assert!(feed(&mut free).iter().any(|&cap| cap < START));
    }

    #[test]
    fn thirty_frames_are_enough_whatever_fewer_pixels_would_draw() {
        // Sixty at one pixel to a point, thirty at the cap it starts on.
        let machine = Machine {
            fixed: 0.004,
            per_pixel: 0.011,
            hz: 60.0,
            display: 2.0,
        };
        assert_eq!(
            [2.0, 1.5, 1.0].map(|cap| machine.fps(cap)),
            [20.0, 30.0, 60.0]
        );
        let mut auto = AutoScale::new(None);
        assert_eq!(play(&mut auto, machine, 55.0), [0.0_f32; 0]);
        // All it ever tries is more.
        let tries = play(&mut auto, machine, 600.0);
        assert!(!tries.is_empty());
        for pair in tries.chunks(2) {
            assert_eq!(pair, [2.0, 1.5]);
        }
    }

    #[test]
    fn more_pixels_are_kept_only_if_they_cost_next_to_nothing() {
        // Thirty frames a second at the cap it starts on and twenty-eight
        // with every pixel: not slow, and not worth it either.
        let machine = Machine {
            fixed: 0.0295,
            per_pixel: 0.0015,
            hz: 1000.0,
            display: 2.0,
        };
        assert_eq!([1.5, 2.0].map(|cap| machine.fps(cap)), [30.0, 28.0]);
        assert!(28.0 >= SLOW * WANTED_FPS && 28.0 < KEPT * WANTED_FPS);
        let mut auto = AutoScale::new(None);
        assert_eq!(play(&mut auto, machine, 55.0), [0.0_f32; 0]);
        assert_eq!(play(&mut auto, machine, 30.0), [2.0, 1.5]);
        // Had it started with every pixel, it would have kept them.
        let mut auto = AutoScale::new(Some(2.0));
        assert_eq!(play(&mut auto, machine, 600.0), [0.0_f32; 0]);
    }

    #[test]
    fn more_pixels_are_tried_seldom_and_given_back_at_once() {
        let machine = WEAK_AND_DENSE;
        let mut auto = AutoScale::new(Some(1.0));
        // Half an hour of a match. The wait doubles from a minute, so it
        // tries after 1, 3, 7 and 15 minutes: four times, not thirty.
        let caps = play(&mut auto, machine, 1800.0);
        assert_eq!(caps, [1.25, 1.0].repeat(4));
        assert_eq!(auto.try_more_after, TRY_MORE_AFTER * 16.0);
        assert_eq!(auto.settled(), Some(1.0));
        // And never waits longer than the longest wait.
        play(&mut auto, machine, 7200.0);
        assert_eq!(auto.try_more_after, LONGEST_WAIT);
    }

    #[test]
    fn a_strong_machine_earns_every_pixel_and_keeps_them() {
        let mut auto = AutoScale::new(None);
        // Nothing in the first minute: the frames are on time.
        assert_eq!(play(&mut auto, STRONG, 55.0), [0.0_f32; 0]);
        assert_eq!(play(&mut auto, STRONG, 600.0), [2.0]);
        assert_eq!(auto.settled(), Some(2.0));
        // On a denser display, a step at a time.
        let phone = Machine {
            display: 3.0,
            ..STRONG
        };
        let mut auto = AutoScale::new(None);
        assert_eq!(play(&mut auto, phone, 600.0), [2.0, 3.0]);
        // One that shows thirty frames a second (a phone saving power) is
        // on time too.
        let saving = Machine { hz: 30.0, ..phone };
        let mut auto = AutoScale::new(None);
        assert_eq!(play(&mut auto, saving, 600.0), [2.0, 3.0]);
        // And on a display that is not dense there is nothing to do.
        let ordinary = Machine {
            display: 1.0,
            ..STRONG
        };
        let mut auto = AutoScale::new(None);
        assert_eq!(play(&mut auto, ordinary, 600.0), [0.0_f32; 0]);
        assert_eq!(auto.settled(), None);
    }

    #[test]
    fn fewer_pixels_that_are_no_faster_are_put_back_and_left_alone() {
        let machine = BUSY;
        assert_eq!([2.0, 0.75].map(|cap| machine.fps(cap)), [20.0, 20.0]);

        let mut auto = AutoScale::new(None);
        // Two steps that are no faster, and back.
        assert_eq!(play(&mut auto, machine, 30.0), [1.25, 1.0, 1.5]);
        assert_eq!(auto.settled(), Some(1.5));
        // Twenty frames a second is all that is asked of it for now: in a
        // minute the map has every pixel, since here they cost nothing.
        assert_eq!(play(&mut auto, machine, 80.0), [2.0]);
        assert_eq!(auto.settled(), Some(2.0));
        // A match changes, so fewer are tried again: after two minutes,
        // then four, then eight, and never more often than every sixteen.
        let again = [1.5, 1.25, 2.0];
        assert_eq!(play(&mut auto, machine, 1700.0), again.repeat(3));
        assert_eq!(auto.try_fewer_after, LONGEST_WAIT);
        assert_eq!(play(&mut auto, machine, 3600.0), again.repeat(4));
    }

    #[test]
    fn a_match_that_grows_heavier_is_tried_again_only_after_a_wait() {
        let mut auto = AutoScale::new(None);
        play(&mut auto, BUSY, 30.0);
        assert_eq!(auto.cap(), 1.5);
        // The match's own work grows, and the frames fall to twelve.
        let heavier = Machine {
            fixed: 0.070,
            ..BUSY
        };
        assert_eq!(heavier.fps(1.5), 12.0);
        // Not within the two minutes since fewer pixels last failed.
        assert_eq!(play(&mut auto, heavier, 60.0), [0.0_f32; 0]);
        // After them, once: and the next wait is twice as long again.
        assert_eq!(play(&mut auto, heavier, 100.0), [1.25, 1.0, 1.5]);
        assert_eq!(auto.try_fewer_after, TRY_FEWER_AFTER * 4.0);
    }

    #[test]
    fn partly_held_back_by_pixels_it_keeps_the_sharpest_that_is_as_fast() {
        // Fewer pixels take it from fifteen frames a second to twenty, at
        // one pixel to a point, and no further.
        let machine = Machine {
            fixed: 0.030,
            per_pixel: 0.014,
            hz: 60.0,
            display: 2.0,
        };
        assert_eq!(
            [1.5, 1.25, 1.0, 0.75].map(|cap| machine.fps(cap)),
            [15.0, 15.0, 20.0, 20.0]
        );
        let mut auto = AutoScale::new(None);
        // All the way down, and back up one.
        assert_eq!(play(&mut auto, machine, 30.0), [1.25, 1.0, 0.75, 1.0]);
        assert_eq!(auto.settled(), Some(1.0));
        // Twenty is all that is asked for now, and more pixels (fifteen
        // again) are given back.
        assert_eq!(play(&mut auto, machine, 80.0), [1.25, 1.0]);
        // Tried again later, the step below is still no faster.
        assert_eq!(play(&mut auto, machine, 60.0), [0.75, 1.0]);
        assert_eq!(auto.try_fewer_after, TRY_FEWER_AFTER * 2.0);
    }

    #[test]
    fn a_display_that_shows_every_frame_is_judged_the_same() {
        // No whole frames to wait for: each step is a little faster.
        let machine = Machine {
            fixed: 0.010,
            per_pixel: 0.016,
            hz: 1000.0,
            display: 2.0,
        };
        assert_eq!(
            [1.5, 1.25, 1.0].map(|cap| machine.fps(cap)),
            [22.0, 29.0, 38.0]
        );
        let mut auto = AutoScale::new(None);
        // Twenty-nine is as good as thirty.
        assert_eq!(play(&mut auto, machine, 30.0), [1.25]);
        assert_eq!(auto.settled(), Some(1.25));
    }

    #[test]
    fn breaks_and_stalls_are_not_the_pace() {
        let mut auto = AutoScale::new(Some(1.5));
        // The first seconds of a match say nothing, however slow.
        for _ in 0..25 {
            assert_eq!(auto.frame(0.1, 2.0), None);
        }
        // Nor do slow frames with breaks between them: each break begins
        // the wait again.
        for _ in 0..20 {
            auto.pause();
            for _ in 0..45 {
                assert_eq!(auto.frame(0.1, 2.0), None);
            }
        }
        assert_eq!(auto.cap(), 1.5);
        // A tab put away for a minute comes back as one long frame.
        auto.pause();
        play(&mut auto, STRONG, 10.0);
        assert_eq!(auto.frame(60.0, 2.0), None);
        assert!(auto.quiet > 0.0 && auto.window.is_empty());
        // Frames that are no frames change nothing.
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(auto.frame(bad, 2.0), None);
        }
        assert_eq!(auto.frame(0.016, f32::NAN), None);
        assert_eq!(auto.frame(0.016, 0.0), None);
        assert_eq!(auto.cap(), 1.5);
    }

    #[test]
    fn a_break_in_a_try_begins_the_try_again() {
        let mut auto = AutoScale::new(None);
        // Into the first try.
        assert_eq!(play(&mut auto, WEAK_AND_DENSE, 5.6), [1.25]);
        assert!(matches!(auto.phase, Phase::Fewer { windows: 0, .. }));
        play(&mut auto, WEAK_AND_DENSE, 1.6);
        assert!(matches!(auto.phase, Phase::Fewer { windows: 1, .. }));
        auto.pause();
        assert!(matches!(auto.phase, Phase::Fewer { windows: 0, fps } if fps == 0.0));
        assert_eq!(auto.cap(), 1.25);
        // And it goes on from there once the match does.
        assert_eq!(play(&mut auto, WEAK_AND_DENSE, 20.0), [1.0]);
        assert_eq!(auto.settled(), Some(1.0));
    }

    #[test]
    fn the_readout_says_what_is_drawn_and_what_is_tried() {
        let mut auto = AutoScale::new(None);
        assert_eq!(auto.readout(1.0), "Auto resolution: every pixel (waiting)");
        assert_eq!(
            auto.readout(2.0),
            "Auto resolution: 1.5 px a point (waiting)"
        );
        play(&mut auto, WEAK_AND_DENSE, 5.6);
        assert_eq!(
            auto.readout(2.0),
            "Auto resolution: 1.25 px a point (trying fewer)"
        );
        play(&mut auto, WEAK_AND_DENSE, 20.0);
        assert_eq!(auto.readout(2.0), "Auto resolution: 1 px a point, 30 fps");
    }
}
