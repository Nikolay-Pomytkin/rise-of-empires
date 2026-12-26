//! How often the game draws a frame.
//!
//! A match draws every frame the display shows, as a game does, or as many
//! a second as `Settings::frame_limit` allows, and so does the wait while a
//! town is built for the tutorial, a slice of each frame. A menu has nothing
//! moving in it, so it draws when something happens (the pointer moves, a key is
//! pressed, the window changes) and otherwise a few times a second, and
//! fewer still while its window is in the background: a laptop left on the
//! main menu need not run its fans.
//!
//! While nobody can see the window at all ([`Seen`]), nothing is drawn: a
//! match only takes its steps, with their sounds and news.

use std::time::Duration;

use bevy::ecs::message::MessageWriter;
use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy::window::{PrimaryWindow, RequestRedraw, WindowFocused, WindowOccluded};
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
/// Updates a second of a match nobody can see: a few more than the steps it
/// takes ([`crate::session::DEFAULT_TICK_RATE`]), so that each is taken in an
/// update of its own and what it brings is heard at once.
const HIDDEN_MATCH_FPS: f64 = 25.0;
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
        | GameState::Conquest
        | GameState::Profile => false,
    }
}

/// How the player has the game's window before them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    /// They are at it.
    Front,
    /// They are at another one, and may still see this one.
    Behind,
    /// Nobody can see it.
    Hidden,
}

/// Whether anybody can see the window. Nobody can while it is minimized,
/// covered all over or on another desktop, or while the display sleeps.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Seen(pub bool);

impl Default for Seen {
    fn default() -> Self {
        Self(true)
    }
}

/// How the app should update in `state` (`remote`: a server runs the
/// match), with its window in `view`, under the player's `limit`.
pub fn update_mode(state: &GameState, remote: bool, view: View, limit: FrameLimit) -> UpdateMode {
    let runs = match_runs(state, remote);
    let steady = runs || *state == GameState::Preparing;
    match (steady, view) {
        (true, View::Front) => match limit.fps() {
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
        (true, View::Hidden) if runs => UpdateMode::reactive_low_power(every(HIDDEN_MATCH_FPS)),
        // As before, but never more often than the limit. (A town is built
        // at the same pace whoever looks.)
        (true, View::Behind | View::Hidden) => {
            let fps = limit.fps().map_or(BACKGROUND_MATCH_FPS, |fps| {
                f64::from(fps).min(BACKGROUND_MATCH_FPS)
            });
            UpdateMode::reactive_low_power(every(fps))
        }
        (false, View::Front) => UpdateMode::reactive(every(MENU_FPS)),
        (false, View::Behind | View::Hidden) => {
            UpdateMode::reactive_low_power(every(BACKGROUND_MENU_FPS))
        }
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

/// Keep [`Seen`] to what the system says of the window: whether others cover
/// it, where the system tells (macOS does), and that it has no size, which is
/// how Windows minimizes one. (A page nobody can see gets no frames from its
/// browser, so there is nothing to watch for there.)
pub fn watch_window(
    mut seen: ResMut<Seen>,
    mut covers: MessageReader<WindowOccluded>,
    mut focus: MessageReader<WindowFocused>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut covered: Local<bool>,
) {
    if cfg!(target_arch = "wasm32") {
        return;
    }
    if let Some(news) = covers.read().last() {
        *covered = news.occluded;
    }
    // A player who comes to it has it before them, whatever was said of it.
    if focus.read().any(|focus| focus.focused) {
        *covered = false;
    }
    let sized = windows
        .iter()
        .any(|window| window.physical_width() > 0 && window.physical_height() > 0);
    seen.set_if_neq(Seen(sized && !*covered));
}

/// Draw nothing nobody can see.
pub fn rest_cameras(seen: Res<Seen>, mut cameras: Query<&mut Camera>) {
    for mut camera in &mut cameras {
        if camera.is_active != seen.0 {
            camera.is_active = seen.0;
        }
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
    seen: Res<Seen>,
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
    let mode = |view, limit| {
        // A window can be the one the player is at and out of sight, as when
        // the display sleeps.
        let view = if seen.0 { view } else { View::Hidden };
        update_mode(state.get(), session.remote, view, limit)
    };
    let focused = mode(View::Front, if held { limit } else { FrameLimit::Display });
    let unfocused = mode(View::Behind, limit);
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
                    update_mode(&state, remote, View::Front, FrameLimit::Display),
                    UpdateMode::Continuous
                );
            }
        }
        for (limit, fps) in [(FrameLimit::Sixty, 60.0), (FrameLimit::Thirty, 30.0)] {
            let mode = update_mode(&GameState::InGame, false, View::Front, limit);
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
                        update_mode(state, remote, View::Front, limit),
                        UpdateMode::reactive(every(MENU_FPS)),
                        "{state:?}"
                    );
                    // In the background, seldom, and not for a pointer
                    // moving somewhere else on the screen.
                    for view in [View::Behind, View::Hidden] {
                        assert_eq!(
                            update_mode(state, remote, view, limit),
                            UpdateMode::reactive_low_power(every(BACKGROUND_MENU_FPS)),
                            "{state:?}"
                        );
                    }
                }
            }
        }
        assert!(!clock_only(update_mode(
            &GameState::MainMenu,
            false,
            View::Front,
            FrameLimit::Thirty
        )));
    }

    #[test]
    fn a_pause_is_a_menu_unless_a_server_runs_the_match() {
        assert_eq!(
            update_mode(&GameState::Paused, false, View::Front, FrameLimit::Display),
            UpdateMode::reactive(every(MENU_FPS))
        );
        assert_eq!(
            update_mode(&GameState::Paused, false, View::Behind, FrameLimit::Display),
            UpdateMode::reactive_low_power(every(BACKGROUND_MENU_FPS))
        );
        // A server's match goes on under the pause menu.
        assert_eq!(
            update_mode(&GameState::Paused, true, View::Front, FrameLimit::Display),
            UpdateMode::Continuous
        );
        assert_eq!(
            update_mode(&GameState::Paused, true, View::Front, FrameLimit::Thirty),
            update_mode(&GameState::InGame, true, View::Front, FrameLimit::Thirty)
        );
    }

    #[test]
    fn a_match_in_the_background_is_as_before_but_within_the_limit() {
        // What Bevy does for a game by default.
        assert_eq!(
            update_mode(&GameState::InGame, false, View::Behind, FrameLimit::Display),
            WinitSettings::game().unfocused_mode
        );
        assert_eq!(
            update_mode(&GameState::InGame, false, View::Behind, FrameLimit::Sixty),
            WinitSettings::game().unfocused_mode
        );
        assert_eq!(
            update_mode(&GameState::InGame, false, View::Behind, FrameLimit::Thirty),
            UpdateMode::reactive_low_power(every(30.0))
        );
    }

    #[test]
    fn a_match_nobody_sees_takes_each_step_as_it_comes_and_no_more() {
        for limit in FrameLimit::ALL {
            for (state, remote) in [
                (GameState::InGame, false),
                (GameState::InGame, true),
                // A server's match goes on under the pause menu.
                (GameState::Paused, true),
            ] {
                let mode = update_mode(&state, remote, View::Hidden, limit);
                assert_eq!(
                    mode,
                    UpdateMode::reactive_low_power(every(HIDDEN_MATCH_FPS))
                );
            }
            // Whoever waits for a town to be built may well look elsewhere.
            assert_eq!(
                update_mode(&GameState::Preparing, false, View::Hidden, limit),
                update_mode(&GameState::Preparing, false, View::Behind, limit)
            );
        }
        // No two steps in one update, even when that comes a little late.
        let step = 1.0 / f64::from(crate::session::DEFAULT_TICK_RATE);
        assert!(1.0 / HIDDEN_MATCH_FPS <= 0.8 * step);
        assert!(HIDDEN_MATCH_FPS < BACKGROUND_MATCH_FPS / 2.0);
    }

    /// The game's window and its cameras, and the systems that watch them.
    fn window() -> (App, Entity, Entity) {
        let mut app = App::new();
        app.add_message::<WindowOccluded>()
            .add_message::<WindowFocused>()
            .add_message::<RequestRedraw>()
            .init_resource::<Seen>()
            .init_resource::<Settings>()
            .init_resource::<Time<Real>>()
            .init_resource::<WinitSettings>()
            .insert_resource(State::new(GameState::InGame))
            .insert_non_send(SimSession::default())
            .add_systems(Update, (watch_window, rest_cameras, apply_pacing).chain());
        let window = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();
        let camera = app.world_mut().spawn(Camera::default()).id();
        app.update();
        (app, window, camera)
    }

    /// Whether the cameras draw, and how often the app updates with the
    /// player at the window and at another.
    fn drawn(app: &mut App) -> (bool, [UpdateMode; 2]) {
        app.update();
        let mut cameras = app.world_mut().query::<&Camera>();
        let all: Vec<bool> = cameras.iter(app.world()).map(|c| c.is_active).collect();
        assert!(all.iter().all(|&on| on == all[0]), "{all:?}");
        let winit = app.world().resource::<WinitSettings>();
        (all[0], [winit.focused_mode, winit.unfocused_mode])
    }

    #[test]
    fn nothing_is_drawn_while_the_window_is_covered_or_minimized() {
        let (mut app, window, _) = window();
        let seen = drawn(&mut app);
        let match_modes = [UpdateMode::Continuous, WinitSettings::game().unfocused_mode];
        assert_eq!(seen, (true, match_modes));
        let hidden = (
            false,
            [UpdateMode::reactive_low_power(every(HIDDEN_MATCH_FPS)); 2],
        );

        // Covered by another window, and uncovered again.
        let cover = |app: &mut App, occluded| {
            app.world_mut()
                .write_message(WindowOccluded { window, occluded });
        };
        cover(&mut app, true);
        assert_eq!(drawn(&mut app), hidden);
        // It stays so, for a camera that comes later, too.
        app.world_mut().spawn(Camera::default());
        assert_eq!(drawn(&mut app), hidden);
        cover(&mut app, false);
        assert_eq!(drawn(&mut app), seen);
        // Off and on again within one update.
        cover(&mut app, true);
        cover(&mut app, false);
        assert_eq!(drawn(&mut app), seen);

        // Whoever comes to the window sees it, whatever was said of it.
        cover(&mut app, true);
        assert_eq!(drawn(&mut app), hidden);
        app.world_mut().write_message(WindowFocused {
            window,
            focused: true,
        });
        assert_eq!(drawn(&mut app), seen);
        // Leaving it says nothing of whether it is seen.
        app.world_mut().write_message(WindowFocused {
            window,
            focused: false,
        });
        assert_eq!(drawn(&mut app), seen);

        // Minimized on Windows, it has no size.
        let resize = |app: &mut App, width, height| {
            let mut windows = app.world_mut().query::<&mut Window>();
            let mut window = windows.single_mut(app.world_mut()).unwrap();
            window.resolution.set_physical_resolution(width, height);
        };
        resize(&mut app, 0, 0);
        assert_eq!(drawn(&mut app), hidden);
        resize(&mut app, 1280, 720);
        assert_eq!(drawn(&mut app), seen);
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
