//! One score for the current era. Its pieces take turns, with a while of quiet
//! between them. A separate battle cue takes over gradually and leaves the
//! exploration piece running beneath it, so it can resume mid-phrase. When the
//! match is over, a last piece tells how it went.
use super::{Output, Settings, Voice};

/// The pieces of each era, in turn. An era opens with its first.
const ERAS: [[&str; 2]; 4] = [
    ["hearth", "terrace"],
    ["cloister", "pilgrim"],
    ["foundry", "gaslight"],
    ["meridian", "skyline"],
];
/// Battle with blades and bows, and with powder and steel.
pub(super) const BATTLE: &str = "standards";
const GUNS: &str = "barrage";
const VICTORY: &str = "laurel";
const DEFEAT: &str = "embers";
pub(super) const TRACKS: [&str; 12] = [
    ERAS[0][0], ERAS[0][1], ERAS[1][0], ERAS[1][1], ERAS[2][0], ERAS[2][1], ERAS[3][0], ERAS[3][1],
    BATTLE, GUNS, VICTORY, DEFEAT,
];
/// Seconds of quiet after a piece: at least, and at most.
const REST: (f32, f32) = (20.0, 50.0);
/// Seconds the field is silent before the last piece.
const HUSH: f32 = 3.0;

fn of_era<T>(all: &[T; 4], era: u8) -> &T {
    &all[(era.clamp(1, 4) - 1) as usize]
}

/// The piece an era opens with.
pub(super) fn theme(era: u8) -> &'static str {
    of_era(&ERAS, era)[0]
}

fn battle_piece(era: u8) -> &'static str {
    if era >= 3 {
        GUNS
    } else {
        BATTLE
    }
}

pub(super) fn volume(settings: &Settings, paused: bool) -> f32 {
    settings.master_volume * settings.music_volume * if paused { 0.22 } else { 0.58 }
}

#[derive(Default)]
pub(super) struct Score {
    playing: Vec<Part>,
    era: u8,
    battle_left: f32,
    intensity: f32,
    rest: f32,
    /// How many of its pieces each era has played to the end.
    turns: [usize; 4],
    /// How the match has ended, once it has, and whether that has been played.
    ending: Option<bool>,
    ended: bool,
    /// Only for how long the next rest is.
    dice: u32,
}

struct Part {
    key: &'static str,
    voice: Voice,
    gain: f32,
    battle: bool,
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

    /// The match has been won, or lost. None while it goes on.
    pub(super) fn end(&mut self, won: Option<bool>) {
        if won != self.ending {
            (self.ending, self.ended, self.rest) = (won, false, HUSH);
        }
    }

    /// What is played in peace: the piece of the era whose turn it is, or the
    /// last of the match.
    pub(super) fn piece(&self, era: u8) -> &'static str {
        match self.ending {
            Some(true) => VICTORY,
            Some(false) => DEFEAT,
            None => {
                let pieces = of_era(&ERAS, era);
                pieces[of_era(&self.turns, era) % pieces.len()]
            }
        }
    }

    /// What is played in battle, as of the last [`Self::update`]. A fight that
    /// outlasts an age keeps the piece it began with.
    pub(super) fn fight(&self) -> &'static str {
        let now = self.playing.iter().find(|part| part.battle);
        now.map_or(battle_piece(self.era), |part| part.key)
    }

    fn rested(&mut self) -> f32 {
        self.dice = self.dice.wrapping_mul(1664525).wrapping_add(1013904223);
        REST.0 + (REST.1 - REST.0) * (self.dice >> 8) as f32 / (1 << 24) as f32
    }

    pub(super) fn update(&mut self, out: &mut Output, dt: f32, era: u8, level: f32) {
        self.era = era;
        self.battle_left = (self.battle_left - dt).max(0.0);
        self.rest = (self.rest - dt).max(0.0);
        let theme = self.piece(era);
        let mut done = false;
        self.playing.retain(|part| {
            let finished = part.voice.finished();
            done |= finished && part.key == theme;
            !finished
        });
        if done && self.ending.is_some() {
            self.ended = true;
        } else if done {
            self.turns[(era.clamp(1, 4) - 1) as usize] += 1;
            self.rest = self.rested();
        }
        let (theme, fight) = (self.piece(era), self.fight());
        for (key, battle) in [(theme, false), (fight, true)] {
            if level <= 0.0
                || self.playing.iter().any(|part| part.key == key)
                || (!battle && (self.rest > 0.0 || self.ended))
                || (battle && self.battle_left == 0.0)
            {
                continue;
            }
            if let Some(voice) = out.play(key, 0.0, 0.0, 1.0) {
                self.playing.push(Part {
                    key,
                    voice,
                    // The last piece begins on its first note.
                    gain: if self.ending.is_some() { 1.0 } else { 0.0 },
                    battle,
                });
            }
        }
        // Never lower a playing piece for one still loading, unless all of
        // them are over.
        let ready = self.ending.is_some() || self.playing.iter().any(|p| p.key == theme);
        let battle = self.battle_left > 0.0 && self.playing.iter().any(|p| p.battle);
        let before = self.intensity;
        self.intensity = if battle {
            (self.intensity + dt / 1.8).min(1.0)
        } else {
            let fade = if self.ending.is_some() { 2.0 } else { 4.0 };
            (self.intensity - dt / fade).max(0.0)
        };
        if before > 0.0 && self.intensity == 0.0 {
            // No long silence straight after a battle.
            self.rest = self.rest.min(5.0);
        }
        self.playing.retain_mut(|part| {
            let gain = if part.battle {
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
            if part.battle {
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

    /// Everything a match may need, and what is playing now.
    fn ready() -> (Output, rodio::mixer::MixerSource, Score) {
        let (mut output, samples) = Output::offline();
        for key in TRACKS {
            output.prepare_fixture(key);
        }
        (output, samples, Score::default())
    }

    fn heard(score: &Score) -> Vec<&'static str> {
        score.playing.iter().map(|part| part.key).collect()
    }

    /// Let whatever plays run to its end.
    fn run_out(samples: &mut rodio::mixer::MixerSource, score: &Score) {
        while score.playing.iter().any(|part| !part.voice.finished()) {
            samples.by_ref().take(64000).for_each(drop);
        }
    }

    #[test]
    fn an_eras_pieces_take_turns_with_a_rest_between_them() {
        let (mut output, mut samples, mut score) = ready();
        let mut rests = Vec::new();
        for key in ["hearth", "terrace", "hearth"] {
            assert_eq!(score.piece(1), key);
            score.update(&mut output, 0.1, 1, 1.);
            assert_eq!(heard(&score), [key]);
            run_out(&mut samples, &score);
            score.update(&mut output, 0.1, 1, 1.);
            assert!(score.playing.is_empty());
            assert!((REST.0..=REST.1).contains(&score.rest), "{}", score.rest);
            rests.push(score.rest);
            score.update(&mut output, REST.0 - 1.0, 1, 1.);
            assert!(score.playing.is_empty(), "too soon");
            score.rest = 0.0;
        }
        assert_ne!(rests[0], rests[1]);
        // Another era has its own turns, and this one's are kept.
        assert_eq!(score.piece(2), "cloister");
        assert_eq!(score.piece(1), "terrace");
    }

    #[test]
    fn guns_have_a_battle_piece_and_a_fight_keeps_the_one_it_began_with() {
        let (mut output, _samples, mut score) = ready();
        score.battle();
        score.update(&mut output, 0.1, 2, 1.);
        assert_eq!(score.fight(), BATTLE);
        score.battle();
        score.update(&mut output, 0.1, 3, 1.);
        assert_eq!(score.fight(), BATTLE);
        assert!(!heard(&score).contains(&GUNS));
        for _ in 0..20 {
            score.update(&mut output, 1., 3, 1.);
        }
        assert_eq!(score.fight(), GUNS);
        score.battle();
        score.update(&mut output, 0.1, 3, 1.);
        assert!(heard(&score).contains(&GUNS));
    }

    #[test]
    fn a_match_ends_in_one_last_piece_and_a_game_played_on_gets_its_music_back() {
        let (mut output, mut samples, mut score) = ready();
        score.battle();
        score.update(&mut output, 3., 1, 1.);
        assert_eq!(heard(&score), ["hearth", "standards"]);
        score.calm();
        for won in [true, false] {
            score.end(Some(won));
            // Silence first, whatever was playing.
            for _ in 0..28 {
                score.end(Some(won));
                score.update(&mut output, 0.1, 1, 1.);
            }
            assert!(score.playing.is_empty());
            score.update(&mut output, 0.3, 1, 1.);
            assert_eq!(heard(&score), [if won { VICTORY } else { DEFEAT }]);
            assert_eq!(score.playing[0].gain, 1.0);
            run_out(&mut samples, &score);
            for _ in 0..60 {
                score.end(Some(won));
                score.update(&mut output, 1., 1, 1.);
                assert!(score.playing.is_empty(), "only once");
            }
        }
        score.end(None);
        score.update(&mut output, 0.1, 1, 1.);
        assert!(score.playing.is_empty());
        score.update(&mut output, HUSH, 1, 1.);
        assert_eq!(heard(&score), ["hearth"]);
    }
}
