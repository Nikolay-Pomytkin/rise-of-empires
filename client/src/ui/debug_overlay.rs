//! Small debug readout: how fast the match is drawn, sim tick versus render
//! interpolation, and how much texture memory the loaded art takes.

use std::collections::VecDeque;

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::{egui, EguiContexts};

use crate::camera::{CameraState, MainCamera};
use crate::fog::FogOfWar;
use crate::game_state::GameState;
use crate::presentation::SimVisual;
use crate::render::{ArtAssets, AutoScale};
use crate::session::SimSession;
use crate::settings::{RenderScale, Settings};

/// How far back the frames the readout speaks of go, in seconds.
const WINDOW_SECONDS: f64 = 1.0;
/// How often its figures change, in seconds: often enough to follow, seldom
/// enough to read.
const REFRESH_SECONDS: f64 = 0.5;

/// What a stretch of frames came to.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pace {
    /// Frames a second.
    fps: f64,
    /// The time from one frame to the next in milliseconds: on average,
    /// and the longest.
    mean_ms: f64,
    longest_ms: f64,
}

impl Pace {
    /// What `frames` (seconds each) came to, if there are any.
    fn of(frames: impl Iterator<Item = f32>) -> Option<Pace> {
        let (count, seconds, longest) = frames.fold(
            (0u32, 0.0f64, 0.0f64),
            |(count, seconds, longest), frame| {
                let frame = f64::from(frame);
                (count + 1, seconds + frame, longest.max(frame))
            },
        );
        (seconds > 0.0).then(|| Pace {
            fps: f64::from(count) / seconds,
            mean_ms: 1000.0 * seconds / f64::from(count),
            longest_ms: 1000.0 * longest,
        })
    }
}

/// How long each frame of a match's last second took, for the debug window.
///
/// It is the time from one frame to the next, so a display the game keeps
/// up with reads as that display's own pace, however little work a frame
/// was.
#[derive(Resource, Default)]
pub struct FrameTimes {
    /// Seconds each, oldest first: the newest frames that between them
    /// cover [`WINDOW_SECONDS`].
    recent: VecDeque<f32>,
    /// What the window shows, and how long ago that was worked out.
    shown: Option<Pace>,
    since_shown: f64,
    /// No match is being drawn, so there is no pace to speak of.
    resting: bool,
}

impl FrameTimes {
    /// Take in a frame of a match, which came `seconds` after the last.
    /// The first after a rest is left out: it came after the wait of a
    /// menu (a pause), not a frame of the match.
    fn frame(&mut self, seconds: f32) {
        if std::mem::take(&mut self.resting) {
            return;
        }
        self.recent.push_back(seconds);
        let mut covered: f64 = self.recent.iter().copied().map(f64::from).sum();
        while let Some(oldest) = self.recent.front().copied().map(f64::from) {
            if covered - oldest < WINDOW_SECONDS {
                break;
            }
            covered -= oldest;
            self.recent.pop_front();
        }
        self.since_shown += f64::from(seconds);
        if self.since_shown >= REFRESH_SECONDS {
            self.since_shown = 0.0;
            self.shown = Pace::of(self.recent.iter().copied());
        }
    }

    /// No match is being drawn this frame: forget the frames, which a menu
    /// draws only as it needs them.
    fn rest(&mut self) {
        if !self.resting {
            *self = FrameTimes {
                resting: true,
                ..default()
            };
        }
    }

    /// The readout's line.
    fn line(&self) -> String {
        match self.shown {
            _ if self.resting => "Frames only as needed (paused)".to_owned(),
            None => "Counting frames".to_owned(),
            Some(pace) => format!(
                "{:.0} fps, {:.1} ms a frame (longest {:.0})",
                pace.fps, pace.mean_ms, pace.longest_ms
            ),
        }
    }
}

/// Keep [`FrameTimes`]: every frame of a match counts, and nothing else.
pub fn note_frame(
    mut frames: ResMut<FrameTimes>,
    time: Res<Time<Real>>,
    state: Res<State<GameState>>,
    session: NonSend<SimSession>,
) {
    if crate::pacing::match_runs(state.get(), session.remote) {
        frames.frame(time.delta_secs());
    } else {
        frames.rest();
    }
}

pub fn ui_debug_overlay(
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    frames: Res<FrameTimes>,
    camera: Query<(&Transform, &CameraState), With<MainCamera>>,
    map_camera: Query<&Camera, With<crate::render::MapCamera>>,
    (settings, auto, windows): (
        Res<Settings>,
        Res<AutoScale>,
        Query<&Window, With<PrimaryWindow>>,
    ),
    visuals: Query<Entity, With<SimVisual>>,
    fog: Option<ResMut<FogOfWar>>,
    (art, images): (Option<Res<ArtAssets>>, Res<Assets<Image>>),
) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };

    // Under the limits panel, which is in the corner.
    let top = ctx
        .data(|data| data.get_temp::<f32>(egui::Id::new(super::limits::PANEL_BOTTOM)))
        .unwrap_or(42.0)
        + 8.0;
    egui::Window::new("Debug")
        .anchor(egui::Align2::RIGHT_TOP, [-10.0, top])
        .default_open(false)
        .show(ctx, |ui| {
            ui.label(frames.line());
            // With the map and opponent settings, the seed is enough to
            // play this match again.
            ui.label(format!("Seed {}", session.seed));
            ui.label(format!(
                "Tick {} / {} Hz",
                session.tick(),
                session.tick_rate
            ));
            ui.label(format!("Interp alpha {:.2}", session.alpha));
            ui.label(format!(
                "Snapshot entities {}",
                session
                    .current
                    .as_ref()
                    .map(|snapshot| snapshot.entities.len())
                    .unwrap_or(0)
            ));
            ui.label(format!("Visuals {}", visuals.iter().count()));
            if let Some(mut fog) = fog {
                let mut reveal = fog.reveal_all;
                if ui.checkbox(&mut reveal, "Reveal map (no fog)").changed() {
                    fog.reveal_all = reveal;
                }
            }
            if let Ok((transform, state)) = camera.single() {
                ui.label(format!(
                    "Camera ({:.0}, {:.0}) zoom {:.2}",
                    transform.translation.x, transform.translation.y, state.zoom
                ));
            }
            // Only while the map is drawn with fewer pixels than the
            // window has (`Settings::render_scale`).
            let picture = map_camera.single().ok();
            if let Some(size) = picture.and_then(Camera::physical_target_size) {
                ui.label(format!("Map drawn at {} x {}", size.x, size.y));
            }
            if settings.render_scale == RenderScale::Auto {
                if let Ok(window) = windows.single() {
                    ui.label(auto.readout(window.scale_factor()));
                }
            }
            if let Some(art) = art {
                art_memory(ui, &art, &images);
            }
        });
}

/// Texture memory of the art loaded, by kind: what the loading rules in
/// `render::ArtAssets` are measured by.
fn art_memory(ui: &mut egui::Ui, art: &ArtAssets, images: &Assets<Image>) {
    const MB: f64 = 1024.0 * 1024.0;
    let rows = art.memory(images);
    let total: u64 = rows.iter().map(|row| row.bytes).sum();
    egui::CollapsingHeader::new(format!("Textures {:.0} MB", total as f64 / MB))
        .id_salt("art_memory")
        .show(ui, |ui| {
            for row in rows.iter().filter(|row| row.images > 0) {
                ui.label(format!(
                    "{} {:.0} MB ({} images)",
                    row.label,
                    row.bytes as f64 / MB,
                    row.images
                ));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIXTIETH: f32 = 1.0 / 60.0;

    fn after(frames: impl IntoIterator<Item = f32>) -> FrameTimes {
        let mut times = FrameTimes::default();
        for frame in frames {
            times.frame(frame);
        }
        times
    }

    #[test]
    fn the_wait_of_a_pause_is_not_a_frame() {
        let mut times = after([SIXTIETH; 120]);
        times.rest();
        // Back in the match after four seconds paused.
        times.frame(4.0);
        for _ in 0..120 {
            times.frame(SIXTIETH);
        }
        let pace = times.shown.unwrap();
        assert!((pace.longest_ms - 16.67).abs() < 0.01, "{pace:?}");
    }

    #[test]
    fn even_frames_read_as_their_rate() {
        let times = after([SIXTIETH; 120]);
        let pace = times.shown.unwrap();
        assert!((pace.fps - 60.0).abs() < 0.01, "{pace:?}");
        assert!((pace.mean_ms - 16.67).abs() < 0.01, "{pace:?}");
        assert!((pace.longest_ms - 16.67).abs() < 0.01, "{pace:?}");
        assert_eq!(times.line(), "60 fps, 16.7 ms a frame (longest 17)");
    }

    #[test]
    fn only_the_last_second_is_kept() {
        // Two seconds at 30 a second, then two at 120: the first are gone.
        let times = after([1.0 / 30.0; 60].into_iter().chain([1.0 / 120.0; 240]));
        assert!((times.shown.unwrap().fps - 120.0).abs() < 0.01);
        // A second of frames, and no more than the one that completes it.
        let covered: f64 = times.recent.iter().copied().map(f64::from).sum();
        assert!(
            (1.0..1.0 + 1.0 / 120.0 + 1e-6).contains(&covered),
            "{covered}"
        );
    }

    #[test]
    fn a_stall_is_the_longest_frame_until_a_second_has_passed() {
        let mut times = after([SIXTIETH; 120]);
        times.frame(0.25);
        for _ in 0..30 {
            times.frame(SIXTIETH);
        }
        let pace = times.shown.unwrap();
        assert!((pace.longest_ms - 250.0).abs() < 0.01, "{pace:?}");
        assert!(pace.fps < 60.0, "{pace:?}");
        // Shown at least once whenever it happens: the figures change twice
        // in the second a frame stays.
        for _ in 0..90 {
            times.frame(SIXTIETH);
        }
        let pace = times.shown.unwrap();
        assert!((pace.longest_ms - 16.67).abs() < 0.01, "{pace:?}");
        assert!((pace.fps - 60.0).abs() < 0.01, "{pace:?}");
    }

    #[test]
    fn the_figures_wait_for_half_a_second_of_frames_and_change_twice_a_second() {
        let mut times = after([SIXTIETH; 29]);
        assert_eq!(times.shown, None);
        assert_eq!(times.line(), "Counting frames");
        times.frame(SIXTIETH);
        times.frame(SIXTIETH);
        let first = times.shown.unwrap();
        // Slower frames change nothing on screen until the next half second.
        for _ in 0..10 {
            times.frame(1.0 / 30.0);
        }
        assert_eq!(times.shown, Some(first));
        for _ in 0..10 {
            times.frame(1.0 / 30.0);
        }
        assert!(times.shown.unwrap().fps < first.fps);
    }

    #[test]
    fn a_pause_forgets_the_frames_and_says_so() {
        let mut times = after([SIXTIETH; 120]);
        times.rest();
        assert_eq!(times.line(), "Frames only as needed (paused)");
        assert!(times.recent.is_empty());
        // Back in the match, it counts afresh.
        times.frame(SIXTIETH);
        assert_eq!(times.line(), "Counting frames");
        for _ in 0..60 {
            times.frame(1.0 / 30.0);
        }
        assert!((times.shown.unwrap().fps - 30.0).abs() < 0.5);
    }

    #[test]
    fn no_frames_come_to_nothing() {
        assert_eq!(Pace::of(std::iter::empty()), None);
        assert_eq!(Pace::of([0.0].into_iter()), None);
    }
}
