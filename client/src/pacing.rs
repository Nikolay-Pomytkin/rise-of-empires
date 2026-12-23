//! How often the game draws a frame.
//!
//! A match draws every frame the display shows, as a game does, or as many
//! a second as `Settings::frame_limit` allows, and so does the wait while a
//! town is built for the tutorial, a slice of each frame. A menu has nothing
//! moving in it, so it draws when something happens (the pointer moves, a key is
//! pressed, the window changes) and otherwise a few times a second, and
//! fewer still while its window is in the background: a laptop left on the
//! main menu need not run its fans.

use std::time::Duration;

use bevy::ecs::message::MessageWriter;
use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy::window::{PrimaryWindow, RequestRedraw};
use bevy::winit::{UpdateMode, WinitSettings};

use crate::game_state::GameState;
use crate::session::SimSession;
use crate::settings::{FrameLimit, Settings};

/// Frames a second a menu draws while nothing happens in it: enough for the
/// lobby's news to come up at once and for what little moves on a menu.
const MENU_FPS: f64 = 30.0;
/// The same, while the menu's window is in the background: often enough
/// that a lobby still hears its match begin.
const BACKGROUND_MENU_FPS: f64 = 4.0;
/// Frames a second a match draws in the background, as Bevy has a game do.
const BACKGROUND_MATCH_FPS: f64 = 60.0;
/// How long the display is watched before [`Watched`] judges it, in seconds.
const WATCHED_SECONDS: f64 = 1.0;
/// How far past the limit a display must draw to be held to it: a tenth, so
/// that one showing 60 frames a second, give or take a few miscounted, is
/// not held to 60.
const OUTRUNS_BY: f64 = 1.1;

fn every(fps: f64) -> Duration {
    Duration::from_secs_f64(1.0 / fps)
}

/// Whether a match is going on behind this state: one is in every frame of
/// `InGame`, and under the pause menu too when a server runs it, since that
/// one doesn't stop.
pub(crate) fn match_runs(state: &GameState, remote: bool) -> bool {
    match state {
        GameState::InGame => true,
        GameState::Paused => remote,
        GameState::MainMenu
        | GameState::Multiplayer
        | GameState::GameSetup
        | GameState::Preparing
        | GameState::Profile => false,
    }
}

/// How the app should update in `state` (`remote`: a server runs the
/// match), with its window `focused` or not, under the player's `limit`.
pub fn update_mode(
    state: &GameState,
    remote: bool,
    focused: bool,
    limit: FrameLimit,
) -> UpdateMode {
    let steady = match_runs(state, remote) || *state == GameState::Preparing;
    match (steady, focused) {
        (true, true) => match limit.fps() {
            None => UpdateMode::Continuous,
            // A limit, not a floor: nothing but the clock brings on the
            // next frame.
            Some(fps) => UpdateMode::Reactive {
                wait: every(f64::from(fps)),
                react_to_device_events: false,
                react_to_user_events: false,
                react_to_window_events: false,
            },
        },
        // As before, but never more often than the limit.
        (true, false) => {
            let fps = limit.fps().map_or(BACKGROUND_MATCH_FPS, |fps| {
                f64::from(fps).min(BACKGROUND_MATCH_FPS)
            });
            UpdateMode::reactive_low_power(every(fps))
        }
        (false, true) => UpdateMode::reactive(every(MENU_FPS)),
        (false, false) => UpdateMode::reactive_low_power(every(BACKGROUND_MENU_FPS)),
    }
}

/// Whether nothing but the clock brings on `mode`'s next frame.
fn clock_only(mode: UpdateMode) -> bool {
    matches!(
        mode,
        UpdateMode::Reactive {
            react_to_window_events: false,
            ..
        }
    )
}

/// Whether a display that draws `fps` frames a second, left to itself,
/// outruns `limit`.
fn outruns(limit: FrameLimit, fps: f64) -> bool {
    limit
        .fps()
        .is_some_and(|most| fps > f64::from(most) * OUTRUNS_BY)
}

/// Whether the display has been seen to outrun the player's limit.
///
/// A limit is kept by the clock, and the clock never quite agrees with the
/// display: one that shows 60 frames a second, held to 60 by the clock,
/// would show a frame twice every so often, and scrolling would stutter.
/// So a match is held to its limit only once it has drawn clearly more
/// frames than that in a second of being left to the display. Until then,
/// and for good on a display the limit asks nothing of, it draws every
/// frame the display shows, as it would with no limit.
#[derive(Default)]
pub struct Watched {
    /// The limit the display was watched under.
    limit: FrameLimit,
    outruns: bool,
    /// Frames counted since the last judgement, and how long they took.
    frames: u32,
    seconds: f64,
}

impl Watched {
    /// Take in a frame under `limit`: `unheld` is how long it took, if
    /// nothing but the display held it back. Returns whether the limit is
    /// to be kept from now on.
    fn frame(&mut self, limit: FrameLimit, unheld: Option<f64>) -> bool {
        if self.limit != limit {
            *self = Watched {
                limit,
                ..Watched::default()
            };
        }
        match unheld {
            Some(seconds) if !self.outruns => {
                self.frames += 1;
                self.seconds += seconds;
                if self.seconds >= WATCHED_SECONDS {
                    self.outruns = outruns(limit, f64::from(self.frames) / self.seconds);
                    (self.frames, self.seconds) = (0, 0.0);
                }
            }
            // A count broken off says nothing.
            _ => (self.frames, self.seconds) = (0, 0.0),
        }
        self.outruns
    }
}

/// Keep Bevy's update modes to [`update_mode`], changing them only when what
/// it is worked out from changes.
#[allow(clippy::too_many_arguments)]
pub fn apply_pacing(
    state: Res<State<GameState>>,
    session: NonSend<SimSession>,
    settings: Res<Settings>,
    time: Res<Time<Real>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut winit: ResMut<WinitSettings>,
    mut redraw: MessageWriter<RequestRedraw>,
    mut watched: Local<Watched>,
) {
    let in_front = windows.iter().any(|window| window.focused);
    // The frame just drawn was the display's own if the mode it was drawn
    // under left it to the display.
    let unheld =
        (in_front && winit.focused_mode == UpdateMode::Continuous).then(|| time.delta_secs_f64());
    let limit = settings.frame_limit;
    let held = watched.frame(limit, unheld);
    let mode = |focused, limit| update_mode(state.get(), session.remote, focused, limit);
    let focused = mode(true, if held { limit } else { FrameLimit::Display });
    let unfocused = mode(false, limit);
    if winit.focused_mode != focused || winit.unfocused_mode != unfocused {
        winit.focused_mode = focused;
        winit.unfocused_mode = unfocused;
    }
    // The window has to have asked to be drawn again before the clock's next
    // frame is run, and under a limit nothing else asks: without this every
    // other frame would go to asking, and the limit would be halved.
    if clock_only(if in_front { focused } else { unfocused }) {
        redraw.write(RequestRedraw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MENUS: [GameState; 3] = [
        GameState::MainMenu,
        GameState::Multiplayer,
        GameState::GameSetup,
    ];

    fn wait_of(mode: UpdateMode) -> Duration {
        match mode {
            UpdateMode::Reactive { wait, .. } => wait,
            UpdateMode::Continuous => panic!("continuous"),
        }
    }

    /// What a display showing `hz` frames a second is judged to be under
    /// `limit`, after `seconds` of being watched.
    fn watch(watched: &mut Watched, limit: FrameLimit, hz: u32, seconds: u32) -> bool {
        let mut held = false;
        for _ in 0..hz * seconds {
            held = watched.frame(limit, Some(1.0 / f64::from(hz)));
        }
        held
    }

    #[test]
    fn a_match_draws_every_frame_unless_limited() {
        // And so does a town being built, though no match runs yet.
        assert!(!match_runs(&GameState::Preparing, false));
        for state in [GameState::InGame, GameState::Preparing] {
            for remote in [false, true] {
                assert_eq!(
                    update_mode(&state, remote, true, FrameLimit::Display),
                    UpdateMode::Continuous
                );
            }
        }
        for (limit, fps) in [(FrameLimit::Sixty, 60.0), (FrameLimit::Thirty, 30.0)] {
            let mode = update_mode(&GameState::InGame, false, true, limit);
            assert_eq!(wait_of(mode), every(fps));
            // Moving the pointer must not bring a frame on sooner.
            assert!(clock_only(mode));
            assert_eq!(
                mode,
                UpdateMode::Reactive {
                    wait: every(fps),
                    react_to_device_events: false,
                    react_to_user_events: false,
                    react_to_window_events: false,
                }
            );
        }
    }

    #[test]
    fn a_menu_draws_on_input_and_now_and_then() {
        for state in &MENUS {
            for limit in FrameLimit::ALL {
                for remote in [false, true] {
                    assert_eq!(
                        update_mode(state, remote, true, limit),
                        UpdateMode::reactive(every(MENU_FPS)),
                        "{state:?}"
                    );
                    // In the background, seldom, and not for a pointer
                    // moving somewhere else on the screen.
                    assert_eq!(
                        update_mode(state, remote, false, limit),
                        UpdateMode::reactive_low_power(every(BACKGROUND_MENU_FPS)),
                        "{state:?}"
                    );
                }
            }
        }
        assert!(!clock_only(update_mode(
            &GameState::MainMenu,
            false,
            true,
            FrameLimit::Thirty
        )));
    }

    #[test]
    fn a_pause_is_a_menu_unless_a_server_runs_the_match() {
        assert_eq!(
            update_mode(&GameState::Paused, false, true, FrameLimit::Display),
            UpdateMode::reactive(every(MENU_FPS))
        );
        assert_eq!(
            update_mode(&GameState::Paused, false, false, FrameLimit::Display),
            UpdateMode::reactive_low_power(every(BACKGROUND_MENU_FPS))
        );
        // A server's match goes on under the pause menu.
        assert_eq!(
            update_mode(&GameState::Paused, true, true, FrameLimit::Display),
            UpdateMode::Continuous
        );
        assert_eq!(
            update_mode(&GameState::Paused, true, true, FrameLimit::Thirty),
            update_mode(&GameState::InGame, true, true, FrameLimit::Thirty)
        );
    }

    #[test]
    fn a_match_in_the_background_is_as_before_but_within_the_limit() {
        // What Bevy does for a game by default.
        assert_eq!(
            update_mode(&GameState::InGame, false, false, FrameLimit::Display),
            WinitSettings::game().unfocused_mode
        );
        assert_eq!(
            update_mode(&GameState::InGame, false, false, FrameLimit::Sixty),
            WinitSettings::game().unfocused_mode
        );
        assert_eq!(
            update_mode(&GameState::InGame, false, false, FrameLimit::Thirty),
            UpdateMode::reactive_low_power(every(30.0))
        );
    }

    #[test]
    fn only_a_display_that_outruns_the_limit_is_held_to_it() {
        // The display most players have is never put on the clock by the
        // limit they start with, however long it is watched, nor is one a
        // slow machine can't keep up with.
        for hz in [20, 50, 59, 60, 61] {
            let mut watched = Watched::default();
            assert!(!watch(&mut watched, FrameLimit::Sixty, hz, 5), "{hz}");
        }
        for hz in [75, 90, 120, 144, 240] {
            let mut watched = Watched::default();
            assert!(watch(&mut watched, FrameLimit::Sixty, hz, 2), "{hz}");
        }
        for (hz, held) in [(30, false), (60, true), (144, true)] {
            let mut watched = Watched::default();
            assert_eq!(watch(&mut watched, FrameLimit::Thirty, hz, 2), held, "{hz}");
        }
        // No limit holds nothing.
        let mut watched = Watched::default();
        assert!(!watch(&mut watched, FrameLimit::Display, 240, 5));
    }

    #[test]
    fn a_display_is_judged_after_a_whole_second_and_then_stays_judged() {
        let mut watched = Watched::default();
        let frame = 1.0 / 144.0;
        // Not on the strength of a few quick frames.
        for _ in 0..100 {
            assert!(!watched.frame(FrameLimit::Sixty, Some(frame)));
        }
        // Nor of two halves of a second with a menu between them.
        assert!(!watched.frame(FrameLimit::Sixty, None));
        for _ in 0..100 {
            assert!(!watched.frame(FrameLimit::Sixty, Some(frame)));
        }
        for _ in 0..50 {
            watched.frame(FrameLimit::Sixty, Some(frame));
        }
        assert!(watched.frame(FrameLimit::Sixty, Some(frame)));
        // Held to the limit, its frames are the clock's and say nothing
        // more; nor does a slow stretch let it go.
        assert!(watched.frame(FrameLimit::Sixty, None));
        assert!(watched.frame(FrameLimit::Sixty, Some(0.5)));
        // Another limit is another question.
        assert!(!watched.frame(FrameLimit::Thirty, Some(frame)));
        assert!(watch(&mut watched, FrameLimit::Thirty, 144, 2));
        assert!(!watched.frame(FrameLimit::Display, Some(frame)));
    }

    #[test]
    fn a_stall_never_looks_like_a_fast_display() {
        // A second that is mostly one long frame, as when a match loads.
        let mut watched = Watched::default();
        for _ in 0..20 {
            assert!(!watched.frame(FrameLimit::Sixty, Some(1.0 / 144.0)));
        }
        assert!(!watched.frame(FrameLimit::Sixty, Some(0.9)));
        // The count begins again after it.
        assert!(!watch(&mut watched, FrameLimit::Sixty, 60, 3));
    }
}
