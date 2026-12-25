//! Measuring only, never shipped. `localStorage["rise-rts.measure"]` holds
//! words and `name=value` pairs:
//!
//! - `freeze`: a match stands still until the page says `window.__go = N`,
//!   and then until that many frames of a sixtieth of a second have passed. It
//!   can be told to go on.
//! - `untie`: every unit stands at a depth of its own. Those side by side
//!   share one otherwise, and which of them is in front is chance.
//! - `hour=H`: the sun stands at H.
//! - `off=a+b`: without these changes.

use std::sync::OnceLock;
use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;

use crate::game_state::GameState;

#[derive(Debug, Default)]
struct Measure {
    freeze: bool,
    untie: bool,
    hour: Option<f32>,
    off: Vec<String>,
}

fn on() -> &'static Measure {
    static MEASURE: OnceLock<Measure> = OnceLock::new();
    MEASURE.get_or_init(|| {
        let text = words();
        let value = |name: &str| {
            text.split(',')
                .find_map(|word| word.trim().strip_prefix(name)?.strip_prefix('='))
        };
        let has = |name: &str| text.split(',').any(|word| word.trim() == name);
        Measure {
            freeze: has("freeze"),
            untie: has("untie"),
            hour: value("hour").and_then(|hour| hour.parse().ok()),
            off: value("off")
                .map(|names| names.split('+').map(str::to_owned).collect())
                .unwrap_or_default(),
        }
    })
}

/// Whether this one of the changes is switched off.
#[allow(dead_code)]
pub fn off(name: &str) -> bool {
    on().off.iter().any(|off| off == name)
}

pub fn hour() -> Option<f32> {
    on().hour
}

/// How far a thing is drawn before its depth.
pub fn nudge(id: shared::EntityId) -> f32 {
    if on().untie {
        (id.0 % 211) as f32 * 1e-6
    } else {
        0.0
    }
}

#[cfg(target_arch = "wasm32")]
fn words() -> String {
    web_sys::window()
        .and_then(|window| window.local_storage().ok().flatten())
        .and_then(|storage| storage.get_item("rise-rts.measure").ok().flatten())
        .unwrap_or_default()
}

#[cfg(not(target_arch = "wasm32"))]
fn words() -> String {
    std::env::var("ROE_MEASURE").unwrap_or_default()
}

#[cfg(target_arch = "wasm32")]
fn go() -> u32 {
    js_sys::Reflect::get(&js_sys::global(), &"__go".into())
        .ok()
        .and_then(|value| value.as_f64())
        .map_or(0, |value| value as u32)
}

#[cfg(not(target_arch = "wasm32"))]
fn go() -> u32 {
    0
}

pub struct MeasurePlugin;

impl Plugin for MeasurePlugin {
    fn build(&self, app: &mut App) {
        info!("MEASURE {:?}", on());
        app.add_systems(First, stand_still.before(bevy::time::TimeSystems))
            .add_systems(First, same_start.after(bevy::time::TimeSystems));
    }
}

fn stand_still(
    state: Res<State<GameState>>,
    mut strategy: ResMut<TimeUpdateStrategy>,
    mut frames: Local<u32>,
    mut said: Local<bool>,
) {
    if !on().freeze {
        return;
    }
    let most = go();
    let step = Duration::from_secs_f64(1.0 / 60.0);
    if !matches!(state.get(), GameState::InGame | GameState::Paused) {
        // Not the time by the clock: the frame that opens the match hands its
        // own on to the simulation.
        *strategy = TimeUpdateStrategy::ManualDuration(step);
        (*frames, *said) = (0, false);
        return;
    }
    let step = if *frames < most {
        (*frames, *said) = (*frames + 1, false);
        step
    } else {
        Duration::ZERO
    };
    *strategy = TimeUpdateStrategy::ManualDuration(step);
    if most > 0 && step.is_zero() && !*said {
        *said = true;
        info!("MEASURE held at {most}");
    }
}

/// The page's time as a match opens is the same however long the menu was up:
/// water and wind go by it.
fn same_start(
    state: Res<State<GameState>>,
    fog: Option<Res<crate::fog::FogOfWar>>,
    mut virt: ResMut<Time<Virtual>>,
    mut time: ResMut<Time>,
    mut started: Local<bool>,
) {
    if !on().freeze {
        return;
    }
    let playing = matches!(state.get(), GameState::InGame | GameState::Paused);
    let another = fog.is_some_and(|fog| fog.is_added());
    if playing && (another || !*started) {
        let now = virt.elapsed().as_secs();
        // The next full hour, where the wrapped time starts over.
        virt.advance_to(Duration::from_secs((now / 3600 + 1) * 3600));
        virt.advance_by(Duration::ZERO);
        *time = virt.as_generic();
    }
    *started = playing;
}
