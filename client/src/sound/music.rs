//! Each era's pieces take turns. In the first two eras, brief skirmishes
//! add an accent to the town music. A full battle takes over gradually
//! and leaves the town piece running beneath it, ready to resume.
use super::{Output, Settings, Voice};

/// Hearth opens the menu. The first settlement picks up at the next piece.
const ERAS: [&[&str]; 4] = [
    &["hearth", "river_market", "terrace"],
    &["cloister", "last_ferry", "pilgrim"],
    &["foundry", "gaslight"],
    &["meridian", "skyline"],
];
pub(super) const SKIRMISHES: [&str; 2] = ["skirmish_a", "skirmish_b"];
/// Battle with blades and bows, and with powder and steel.
pub(super) const BATTLE: &str = "standards";
const GUNS: &str = "barrage";
const VICTORY: &str = "laurel";
const DEFEAT: &str = "embers";
pub(super) const TRACKS: [&str; 16] = [
    ERAS[0][0],
    ERAS[0][1],
    ERAS[0][2],
    ERAS[1][0],
    ERAS[1][1],
    ERAS[1][2],
    ERAS[2][0],
    ERAS[2][1],
    ERAS[3][0],
    ERAS[3][1],
    SKIRMISHES[0],
    SKIRMISHES[1],
    BATTLE,
    GUNS,
    VICTORY,
    DEFEAT,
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
    in_match: bool,
    era: u8,
    contact: Option<Contact>,
    short: Option<Accent>,
    next_short: usize,
    cooldown: f32,
    battle_left: f32,
    intensity: f32,
    rest: f32,
    /// Which piece is next in each era, counting the menu as the first.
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

/// Time since the first visible strike, reset on warning, and time
/// since the most recent strike. A volley counts as one.
#[derive(Default)]
struct Contact {
    age: f32,
    quiet: f32,
    warned: bool,
}

struct Accent {
    key: &'static str,
    age: f32,
    voice: Option<Voice>,
}

impl Score {
    pub(super) fn silence(&self) {
        for part in &self.playing {
            part.voice.set_volume(0.0);
        }
    }

    /// Keep the menu music until the first playable frame. A pause or
    /// replay seek within a match should never restart the playlist.
    pub(super) fn location(&mut self, in_game: bool, playable: bool) {
        if self.in_match != in_game && (!in_game || playable) {
            self.in_match = in_game;
            self.turns[0] = usize::from(in_game);
            self.cooldown = 0.0;
            self.rest = 0.0;
        }
    }

    fn battle(&mut self) {
        self.contact = None;
        self.battle_left = 12.0;
    }

    pub(super) fn calm(&mut self) {
        self.battle_left = 0.0;
        self.contact = None;
        self.short = None;
    }

    pub(super) fn in_battle(&self) -> bool {
        self.battle_left > 0.0 || self.intensity > 0.0 || self.short.is_some()
    }

    /// A new warning is enough by itself. Otherwise wait for fighting
    /// at least a second apart, with no gap longer than four seconds.
    /// Only fresh fighting can escalate a skirmish to the full score.
    pub(super) fn observe(&mut self, elapsed: f32, era: u8, strike: bool, warning: bool) {
        self.cooldown = (self.cooldown - elapsed).max(0.0);
        if let Some(short) = &mut self.short {
            short.age += elapsed;
            if short.age >= 12.0 || (short.voice.is_none() && short.age >= 1.0) || era >= 3 {
                self.short = None;
            }
        }
        if let Some(contact) = &mut self.contact {
            contact.age += elapsed;
            contact.quiet += elapsed;
            if contact.quiet > 4.0 || era >= 3 {
                self.contact = None;
            }
        }
        if !strike && !warning {
            return;
        }
        if era >= 3 || self.battle_left > 0.0 || self.intensity > 0.0 {
            self.battle();
            return;
        }
        let contact = self.contact.get_or_insert_default();
        contact.quiet = 0.0;
        if !contact.warned && (warning || contact.age >= 1.0) {
            contact.warned = true;
            contact.age = 0.0;
            if self.cooldown == 0.0 {
                self.short = Some(Accent {
                    key: SKIRMISHES[self.next_short],
                    age: 0.0,
                    voice: None,
                });
            }
        } else if contact.warned && contact.age >= 8.0 {
            self.battle();
        }
    }

    /// If it looks like a prolonged fight, give the loader a head start.
    pub(super) fn building(&self) -> bool {
        self.contact
            .as_ref()
            .is_some_and(|c| c.warned && c.age >= 4.0 && c.quiet < 1.0)
    }

    pub(super) fn accent(&self) -> Option<&'static str> {
        self.short.as_ref().map(|s| s.key)
    }

    pub(super) fn full_battle(&self) -> bool {
        self.battle_left > 0.0
    }

    /// The short cue and the town share the same headroom. Don't turn
    /// the town down until there's a voice to play over it.
    fn play_accent(&mut self, out: &mut Output, level: f32) -> f32 {
        let Some(short) = &mut self.short else {
            return 1.0;
        };
        if short.voice.is_none() && level > 0.0 {
            let Some(voice) = out.play(short.key, 0.0, 0.0, 1.0) else {
                return 1.0;
            };
            short.voice = Some(voice);
            self.next_short = (self.next_short + 1) % SKIRMISHES.len();
            self.cooldown = 30.0;
        }
        let Some(voice) = &short.voice else {
            return 1.0;
        };
        let amount = (short.age / 0.25)
            .min((12.0 - short.age) / 3.0)
            .clamp(0.0, 1.0);
        voice.set_volume(level * 0.35 * amount);
        1.0 - 0.37 * amount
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

    /// A fight that outlasts an age keeps the piece it began with.
    pub(super) fn fight(&self, era: u8) -> &'static str {
        let now = self.playing.iter().find(|part| part.battle);
        now.map_or(battle_piece(era), |part| part.key)
    }

    fn rested(&mut self) -> f32 {
        self.dice = self.dice.wrapping_mul(1664525).wrapping_add(1013904223);
        REST.0 + (REST.1 - REST.0) * (self.dice >> 8) as f32 / (1 << 24) as f32
    }

    pub(super) fn update(&mut self, out: &mut Output, dt: f32, era: u8, level: f32) {
        if level == 0.0 {
            self.short = None;
        }
        if self.era != era {
            self.rest = self.rest.min(5.0);
        }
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
            if self.in_match {
                self.turns[(era.clamp(1, 4) - 1) as usize] += 1;
            }
            self.rest = self.rested();
        }
        let (theme, fight) = (self.piece(era), self.fight(era));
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
        let town = self.play_accent(out, level * (1.0 - self.intensity));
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
                part.gain * (1.0 - self.intensity) * town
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
    fn the_menu_crossfades_to_a_playable_town_once_the_music_arrives() {
        let (mut output, _samples) = Output::offline();
        let mut score = Score::default();
        output.prepare_fixture("hearth");
        score.location(true, false);
        score.update(&mut output, 3., 1, 1.);
        assert_eq!(heard(&score), ["hearth"]);
        score.rest = 30.;
        score.location(true, true);
        score.update(&mut output, 1., 1, 1.);
        assert_eq!(score.piece(1), "river_market");
        assert_eq!(score.playing[0].gain, 1.);
        output.prepare_fixture("river_market");
        score.update(&mut output, 1.2, 1, 1.);
        assert_eq!(heard(&score), ["hearth", "river_market"]);
        assert!(score.playing.iter().all(|p| p.gain == 0.5));
        score.location(true, false);
        score.update(&mut output, 1.2, 1, 1.);
        assert_eq!(heard(&score), ["river_market"]);
        score.location(false, false);
        assert_eq!(score.piece(1), "hearth");
    }

    #[test]
    fn an_eras_pieces_take_turns_with_a_rest_between_them() {
        let (mut output, mut samples, mut score) = ready();
        score.location(true, true);
        let mut rests = Vec::new();
        for key in ["river_market", "terrace", "hearth"] {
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
        assert_eq!(score.piece(1), "river_market");
        score.rest = 30.;
        score.update(&mut output, 5., 2, 1.);
        assert_eq!(heard(&score), ["cloister"]);
        run_out(&mut samples, &score);
        score.update(&mut output, 0.1, 2, 1.);
        assert_eq!(score.piece(2), "last_ferry");
        score.update(&mut output, REST.1 + 1., 2, 1.);
        assert_eq!(heard(&score), ["last_ferry"]);
    }

    #[test]
    fn a_stray_shot_is_quiet_and_brief_fights_alternate_with_time_between() {
        let (mut output, _samples, mut score) = ready();
        score.observe(0., 1, true, false);
        score.observe(0.5, 1, true, false);
        assert!(!score.in_battle(), "one volley");
        score.observe(4.1, 1, true, false);
        assert!(!score.in_battle(), "too far apart");
        score.observe(1., 1, true, false);
        score.update(&mut output, 0.1, 1, 1.);
        assert_eq!(score.accent(), Some("skirmish_a"));
        score.observe(1., 1, false, false);
        assert_eq!(score.play_accent(&mut output, 1.), 0.63);
        score.observe(11., 1, false, false);
        assert!(!score.in_battle());
        assert_eq!(score.play_accent(&mut output, 1.), 1.);
        score.observe(1., 2, false, true);
        assert!(!score.in_battle(), "a fresh warning during cooldown");
        score.observe(17., 2, false, true);
        assert_eq!(score.accent(), Some("skirmish_b"));
        score.calm();
        assert!(!score.in_battle());
    }

    #[test]
    fn a_late_accent_expires_and_a_sustained_battle_waits_for_its_own_track() {
        let (mut output, _samples) = Output::offline();
        let mut score = Score::default();
        output.prepare_fixture("cloister");
        score.observe(0., 2, false, true);
        assert_eq!(score.accent(), Some("skirmish_a"));
        assert_eq!(score.play_accent(&mut output, 1.), 1.);
        output.prepare_fixture("skirmish_a");
        for second in 1..=8 {
            score.observe(1., 2, true, false);
            score.update(&mut output, 1., 2, 1.);
            assert_eq!(score.accent(), None);
            assert_eq!(score.building(), (4..8).contains(&second));
            assert_eq!(score.full_battle(), second == 8);
            assert_eq!(score.intensity, 0.);
        }
        output.prepare_fixture(BATTLE);
        for _ in 0..120 {
            score.observe(1., 2, true, false);
            score.update(&mut output, 1., 2, 1.);
            assert_eq!(heard(&score), ["cloister", BATTLE]);
        }
        assert_eq!(score.intensity, 1.);
        for _ in 0..16 {
            score.observe(1., 2, false, false);
            score.update(&mut output, 1., 2, 1.);
        }
        assert_eq!(heard(&score), ["cloister"]);
        score.observe(0., 3, true, false);
        assert!(score.full_battle());
        assert_eq!(score.accent(), None);
    }

    #[test]
    fn guns_have_a_battle_piece_and_a_fight_keeps_the_one_it_began_with() {
        let (mut output, _samples, mut score) = ready();
        score.battle();
        score.update(&mut output, 0.1, 2, 1.);
        assert_eq!(score.fight(2), BATTLE);
        score.battle();
        score.update(&mut output, 0.1, 3, 1.);
        assert_eq!(score.fight(3), BATTLE);
        assert!(!heard(&score).contains(&GUNS));
        for _ in 0..20 {
            score.update(&mut output, 1., 3, 1.);
        }
        assert_eq!(score.fight(3), GUNS);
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
