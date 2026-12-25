//! The sun follows match ticks. Pauses, replay seeks and joining a running
//! game need no additional saved state.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;

use crate::session::SimSession;
use crate::settings::Settings;

const DAY: u64 = 7 * 60;
const TWILIGHT: u64 = 60;
const NIGHT: u64 = 60;
const PERIOD: u64 = DAY + TWILIGHT + NIGHT + TWILIGHT;
const AFTERNOON: f32 = 16.8;

fn hour_at(tick: u64, tick_rate: u32) -> f32 {
    // Reduce whole ticks first to keep precision through long matches.
    let rate = u64::from(tick_rate.max(1));
    let second = (tick % (PERIOD * rate)) as f32 / rate as f32;
    // Give sunrise and sunset time for the lamps to fade and shadows to turn.
    let dusk = DAY as f32;
    let night = (DAY + TWILIGHT) as f32;
    let dawn = (DAY + TWILIGHT + NIGHT) as f32;
    if second < dusk {
        7.5 + 9.0 * second / DAY as f32
    } else if second < night {
        16.5 + 3.0 * (second - dusk) / TWILIGHT as f32
    } else if second < dawn {
        (19.5 + 9.0 * (second - night) / NIGHT as f32).rem_euclid(24.0)
    } else {
        4.5 + 3.0 * (second - dawn) / TWILIGHT as f32
    }
}

#[derive(Resource, Default, PartialEq, Debug)]
pub struct Sunlight {
    pub enabled: bool,
    pub(in crate::render) hour: f32,
    pub(super) lamps: bool,
}

impl Sunlight {
    /// The time of day over the map, in hours.
    pub(crate) fn hour(&self) -> f32 {
        self.hour
    }

    pub(crate) fn for_match(settings: &Settings, tick: u64, rate: u32) -> Self {
        Self {
            // Keep the direct, ungraded render path available with both off.
            enabled: settings.day_night_cycle || settings.scenery,
            hour: if settings.day_night_cycle {
                hour_at(tick, rate)
            } else {
                AFTERNOON
            },
            lamps: true,
        }
    }
}

pub(super) fn set_hour(
    session: NonSend<SimSession>,
    settings: Res<Settings>,
    mut sun: ResMut<Sunlight>,
    #[cfg(all(debug_assertions, not(target_arch = "wasm32")))] (mut preview, keys, time, capture): (
        Local<Preview>,
        Res<ButtonInput<KeyCode>>,
        Res<Time>,
        Option<Res<crate::dev_capture::DevCapture>>,
    ),
) {
    let next = Sunlight::for_match(&settings, session.tick(), session.tick_rate);
    #[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
    let next = preview.apply(next, &keys, time.delta_secs(), capture.is_some());
    let next = match crate::measure::hour() {
        Some(hour) => Sunlight {
            hour,
            enabled: true,
            ..next
        },
        None => next,
    };
    sun.set_if_neq(next);
}

// These inspection controls never change the player's saved preferences.
#[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
pub(super) struct Preview {
    hour: Option<f32>,
    fast: bool,
    hidden: bool,
    lamps: bool,
}

#[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
impl Default for Preview {
    fn default() -> Self {
        Self {
            hour: std::env::var("ROE_HOUR")
                .ok()
                .and_then(|s| s.parse::<f32>().ok())
                .filter(|x| x.is_finite())
                .map(|x| x.rem_euclid(24.)),
            fast: false,
            hidden: false,
            lamps: std::env::var_os("ROE_NO_LAMPS").is_none(),
        }
    }
}

#[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
impl Preview {
    fn apply(
        &mut self,
        mut sun: Sunlight,
        keys: &ButtonInput<KeyCode>,
        dt: f32,
        capture: bool,
    ) -> Sunlight {
        if keys.just_pressed(KeyCode::F6) {
            self.hidden = !self.hidden;
            self.hour = None;
            self.fast = false;
        }
        if keys.just_pressed(KeyCode::F7) {
            self.hidden = false;
            self.fast = false;
            self.hour = Some((self.hour.unwrap_or(sun.hour) + 1.).rem_euclid(24.));
        }
        if keys.just_pressed(KeyCode::F8) {
            self.hidden = false;
            self.fast = !self.fast;
            self.hour.get_or_insert(sun.hour);
        }
        if keys.just_pressed(KeyCode::F9) {
            self.lamps = !self.lamps;
        }
        if let Some(hour) = &mut self.hour {
            if self.fast {
                *hour = (*hour + dt * 0.4).rem_euclid(24.);
            }
            sun.hour = *hour;
            sun.enabled = true;
        } else if capture || self.hidden {
            sun.enabled = false;
        }
        sun.lamps = self.lamps;
        sun
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_and_twilight_get_their_full_share_at_any_tick_rate() {
        for rate in [1, 20, 60] {
            for (seconds, hour) in [
                (0, 7.5),
                (210, 12.),
                (420, 16.5),
                (450, 18.),
                (480, 19.5),
                (510, 0.),
                (540, 4.5),
                (570, 6.),
                (600, 7.5),
            ] {
                let ticks = seconds * u64::from(rate);
                assert_eq!(hour_at(ticks, rate), hour);
                assert_eq!(
                    hour_at(ticks + 9_000_000 * PERIOD * u64::from(rate), rate),
                    hour
                );
            }
        }
    }

    #[test]
    fn there_is_no_snap_through_midnight_or_at_cycle_boundaries() {
        let mut last = hour_at(0, 20);
        for i in 1..=PERIOD * 20 {
            let now = hour_at(i, 20);
            let delta = (now - last).rem_euclid(24.);
            assert!(
                (0.0008..0.008).contains(&delta),
                "tick {i} moves {last} to {now}"
            );
            last = now;
        }
    }

    #[test]
    fn switching_off_returns_to_afternoon_and_on_rejoins_the_match_clock() {
        let mut settings = Settings::default();
        let at = |s: &Settings, seconds: u64| Sunlight::for_match(s, seconds * 20, 20);
        assert!(at(&settings, 0).enabled);
        assert_eq!(at(&settings, 510).hour, 0.);
        settings.day_night_cycle = false;
        assert_eq!(at(&settings, 510).hour, AFTERNOON);
        assert_eq!(at(&settings, 0), at(&settings, 515));
        settings.scenery = false;
        assert!(!at(&settings, 515).enabled);
        settings.day_night_cycle = true;
        assert!(at(&settings, 515).enabled);
        assert_eq!(at(&settings, 515).hour, 0.75);
        assert_eq!(at(&settings, 120), at(&settings, 720));
    }
}
