//! One score for the current era. A separate battle cue takes over gradually
//! and leaves the exploration piece running beneath it, so it can resume mid-phrase.
use super::{Output, Settings, Voice};

pub(super) const TRACKS: [&str; 5] = ["hearth", "cloister", "foundry", "meridian", "standards"];
pub(super) const BATTLE: &str = TRACKS[4];

pub(super) fn theme(era: u8) -> &'static str {
    TRACKS[(era.clamp(1, 4) - 1) as usize]
}

pub(super) fn volume(settings: &Settings, paused: bool) -> f32 {
    settings.master_volume * settings.music_volume * if paused { 0.22 } else { 0.58 }
}

#[derive(Default)]
pub(super) struct Score {
    playing: Vec<Part>,
    battle_left: f32,
    intensity: f32,
    rest: f32,
}

struct Part {
    key: &'static str,
    voice: Voice,
    gain: f32,
}

impl Score {
    pub(super) fn silence(&self) {
        for part in &self.playing {
            part.voice.set_volume(0.0);
        }
    }

    pub(super) fn battle(&mut self) {
        self.battle_left = 12.0;
    }

    pub(super) fn calm(&mut self) {
        self.battle_left = 0.0;
    }

    pub(super) fn in_battle(&self) -> bool {
        self.battle_left > 0.0 || self.intensity > 0.0
    }

    pub(super) fn update(&mut self, out: &mut Output, dt: f32, era: u8, level: f32) {
        let theme = theme(era);
        self.battle_left = (self.battle_left - dt).max(0.0);
        self.rest = (self.rest - dt).max(0.0);
        self.playing.retain(|part| {
            let finished = part.voice.finished();
            if finished && part.key == theme {
                self.rest = 14.0;
            }
            !finished
        });
        for key in [theme, BATTLE] {
            if level <= 0.0
                || self.playing.iter().any(|part| part.key == key)
                || (key == theme && self.rest > 0.0)
                || (key == BATTLE && self.battle_left == 0.0)
            {
                continue;
            }
            if let Some(voice) = out.play(key, 0.0, 0.0, 1.0) {
                self.playing.push(Part {
                    key,
                    voice,
                    gain: 0.0,
                });
            }
        }
        // Never lower a playing piece for one still loading.
        let ready = self.playing.iter().any(|p| p.key == theme);
        let battle = self.battle_left > 0.0 && self.playing.iter().any(|p| p.key == BATTLE);
        self.intensity = if battle {
            (self.intensity + dt / 1.8).min(1.0)
        } else {
            (self.intensity - dt / 4.0).max(0.0)
        };
        self.playing.retain_mut(|part| {
            let gain = if part.key == BATTLE {
                self.intensity
            } else {
                let change = if part.key == theme || !ready {
                    1.0
                } else {
                    -1.0
                };
                part.gain = (part.gain + change * dt / 2.4).clamp(0.0, 1.0);
                part.gain * (1.0 - self.intensity)
            };
            part.voice.set_volume(level * gain);
            if part.key == BATTLE {
                self.intensity > 0.0 || battle
            } else {
                part.gain > 0.0 || part.key == theme
            }
        });
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn crossfade_waits_for_audio_and_releases_old_eras_and_battle() {
        let (mut output, _samples) = Output::offline();
        let mut score = Score::default();
        output.prepare_fixture(theme(1));
        score.update(&mut output, 3., 1, 1.);
        score.battle();
        score.update(&mut output, 2., 2, 1.);
        assert_eq!(score.playing.len(), 1);
        assert_eq!(score.playing[0].gain, 1.);
        assert_eq!(score.intensity, 0.);
        output.prepare_fixture(BATTLE);
        output.prepare_fixture(theme(2));
        score.update(&mut output, 1., 2, 1.);
        assert_eq!(score.playing.len(), 3);
        assert!(score.intensity > 0. && score.intensity < 1.);
        score.update(&mut output, 2., 2, 1.);
        assert_eq!(score.intensity, 1.);
        assert_eq!(score.playing.len(), 2);
        score.update(&mut output, 12., 2, 1.);
        assert_eq!(score.playing.len(), 1);
        assert_eq!(score.playing[0].key, theme(2));
        assert_eq!(score.intensity, 0.);
    }
}
