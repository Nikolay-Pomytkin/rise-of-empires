//! Client-only audio. Collect a frame's cues after input and presentation,
//! then resolve distance and concurrency before touching the output device.
mod cues;
mod music;
#[cfg(not(target_arch = "wasm32"))]
mod native;
mod nature;
mod preview;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod rehearsal;
mod replies;
mod scene;
#[cfg(target_arch = "wasm32")]
mod web;

use std::collections::HashMap;

use bevy::asset::{io::Reader, AssetLoader, LoadContext};
use bevy::ecs::system::{NonSend, NonSendMut};
use bevy::prelude::*;
#[cfg(not(target_arch = "wasm32"))]
use native::{Output, Voice};
#[cfg(target_arch = "wasm32")]
use web::{Output, Voice};

use crate::camera::MainCamera;
use crate::crops::FarmStages;
use crate::fog::FogOfWar;
use crate::game_state::GameState;
use crate::input::SelectionState;
use crate::net::NetClient;
use crate::render::sunlight::Sunlight;
use crate::render::MatchArtLoading;
use crate::session::SimSession;
use crate::settings::{Settings, SettingsMenu};
use crate::ui::{BattleNews, Tips};
pub(crate) use cues::Cue;
use cues::Part;
use nature::Nature;
pub(crate) use preview::{AudioPreview, Sample};
use scene::{Listener, Scene};

pub struct SoundPlugin;

impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<WorldSound>()
            .add_message::<Told>()
            .init_resource::<AudioPreview>()
            .init_asset::<Clip>()
            .init_asset_loader::<ClipLoader>()
            .insert_non_send(Mixer::default())
            .add_systems(Last, mix.run_if(crate::dev_capture::not_capturing));
    }
}

/// Positions are on the isometric camera plane in world pixels.
#[derive(Message, Clone, Copy)]
pub(crate) struct WorldSound {
    pub cue: Cue,
    pub position: Vec2,
}

/// What the player has just been told, whatever the camera is looking at.
/// Whoever shows the notice writes it, so the two always agree.
#[derive(Message, Clone, Copy)]
pub(crate) struct Told(pub Cue);

// Bevy's asset server supplies the same versioned, compressed bytes on both
// platforms. Decoding is platform-specific and never gates match startup.
#[derive(Asset, TypePath)]
struct Clip(
    #[cfg(not(target_arch = "wasm32"))] native::Sound,
    #[cfg(target_arch = "wasm32")] Vec<u8>,
);

#[derive(Default, TypePath)]
struct ClipLoader;

impl AssetLoader for ClipLoader {
    type Asset = Clip;
    type Settings = ();
    type Error = std::io::Error;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _: &(),
        _: &mut LoadContext<'_>,
    ) -> Result<Clip, Self::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        #[cfg(not(target_arch = "wasm32"))]
        let bytes = native::Sound::load(bytes)?;
        Ok(Clip(bytes))
    }

    fn extensions(&self) -> &[&str] {
        &["mp3"]
    }
}

#[derive(Default)]
struct Bank {
    // None after handoff, so Bevy can release its copy.
    clips: HashMap<&'static str, Option<Handle<Clip>>>,
}

impl Bank {
    fn load(
        &mut self,
        server: &AssetServer,
        assets: &Assets<Clip>,
        out: &mut Output,
        key: &'static str,
    ) {
        let pending = self
            .clips
            .entry(key)
            .or_insert_with(|| Some(server.load(clip_path(key))));
        if let Some(data) = pending.as_ref().and_then(|handle| assets.get(handle)) {
            out.prepare(key, &data.0);
            *pending = None;
        }
    }

    /// Whether another may be asked for. An effect missing for a moment is
    /// no loss, and a match just begun has better things to fetch.
    fn may_ask(&self, key: &'static str) -> bool {
        self.clips.contains_key(key) || self.clips.values().flatten().count() < ASKED_AT_ONCE
    }
}

/// The clips a match begins with, for whoever fetches them before it does
/// (`shipped_assets::ahead`): the answers to the player's own hand and the
/// music first, then everything else the first era sounds like.
#[cfg(any(target_arch = "wasm32", test))]
pub fn first_files(settings: &Settings) -> Vec<String> {
    if settings.muted || settings.master_volume == 0.0 {
        return Vec::new();
    }
    let effects = || Cue::all().filter(|cue| cue.era() <= 1 && cue.volume(settings) > 0.0);
    let hand = effects().filter(|cue| cue.part() == Part::Hand);
    let music = (settings.music_volume > 0.0).then(|| music::theme(1));
    let rest = effects().filter(|cue| cue.part() != Part::Hand);
    let land = nature::BEDS.iter().map(|bed| bed.file);
    hand.flat_map(|cue| cue.files().iter().copied())
        .chain(music)
        .chain(rest.flat_map(|cue| cue.files().iter().copied()))
        .chain(land.filter(|_| settings.ambience_volume > 0.0))
        .map(clip_path)
        .collect()
}

fn clip_path(key: &str) -> String {
    format!("audio/{key}.mp3")
}

/// The most clips being fetched and decoded at a time.
const ASKED_AT_ONCE: usize = 6;

fn may_preload_music() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        use crate::shipped_assets::{line, saves_data};
        line::quiet(0) && !saves_data()
    }
    #[cfg(not(target_arch = "wasm32"))]
    true
}

#[derive(Clone, Copy)]
struct Source {
    volume: f32,
    pan: f32,
}

const CENTER: Source = Source {
    volume: 1.0,
    pan: 0.0,
};

#[derive(Default)]
struct Requests {
    best: HashMap<Cue, Source>,
}

impl Requests {
    fn offer(&mut self, cue: Cue, source: Source) {
        let old = self.best.entry(cue).or_insert(source);
        if source.volume > old.volume {
            *old = source;
        }
    }

    fn notify(&mut self, cue: Cue) {
        self.offer(cue, CENTER);
    }
}

struct Playing {
    cue: Cue,
    gain: f32,
    voice: Voice,
}

/// Seconds one piece of news has to itself before the next is told, and the
/// longest one waits for its turn.
const NEWS_TAKES: f32 = 1.3;
const NEWS_KEEPS: f32 = 5.0;
/// Aircraft may already be over their target by the time other news expires.
const SIREN_KEEPS: f32 = 0.5;
/// Seconds between one workshop, axe or herd and the next. A town of any
/// size speaks with one voice at a time.
const TURN: (f32, f32) = (2.2, 4.4);

#[derive(Default)]
struct Mixer {
    output: Option<Output>,
    bank: Bank,
    score: music::Score,
    audition: Option<preview::Audition>,
    scene: Scene,
    requests: Requests,
    voices: Vec<Playing>,
    cooldowns: HashMap<Cue, f32>,
    reply_in: f32,
    variation: u32,
    reduction: f32,
    nature: Nature,
    field: nature::Battlefield,
    /// Seconds left to announce each piece of news.
    news: HashMap<Cue, f32>,
    /// The last announcement and the seconds it still has to itself.
    telling: Option<(Cue, f32)>,
    /// Seconds until another workshop may be heard.
    turn: f32,
    /// Seconds since each kind of work was last heard, so all get a turn.
    unheard: HashMap<Cue, f32>,
    /// The take each cue played last.
    takes: HashMap<Cue, usize>,
    /// How far everything else steps back for news, and work for a battle.
    hush: f32,
    lull: f32,
    /// How the match has ended, once told.
    outcome: Option<bool>,
    /// Lines of chat already heard.
    chat: usize,
    /// Everything that has begun to sound, for tests to count.
    #[cfg(test)]
    log: Vec<Cue>,
}

impl Mixer {
    fn sync_clips(
        &mut self,
        server: &AssetServer,
        assets: &Assets<Clip>,
        era: u8,
        settings: &Settings,
        in_game: bool,
        latest: u8,
    ) {
        let Some(out) = self.output.as_mut() else {
            return;
        };
        // A fading voice owns what it still needs. Drop the short cues
        // after era two even if the player never heard both.
        let theme = self.score.piece(era);
        let fight = self.score.fight(era);
        let company = self
            .scene
            .company
            .filter(|_| in_game && settings.effects_volume > 0.0);
        let shorts = in_game && era <= 2 && settings.music_volume > 0.0;
        self.bank.clips.retain(|&key, _| {
            let keep = if key.starts_with("voice_") {
                company.is_some_and(|company| company.files.contains(&key))
            } else if key == nature::RANKS.file {
                in_game && settings.ambience_volume > 0.0
            } else {
                !music::TRACKS.contains(&key)
                    || key == theme
                    || (key == fight && in_game)
                    || (shorts && music::SKIRMISHES.contains(&key))
            };
            if !keep {
                out.forget(key);
            }
            keep
        });
        if settings.music_volume > 0.0 {
            self.bank.load(server, assets, out, theme);
            if in_game
                && (self.score.full_battle() || (self.score.building() && may_preload_music()))
            {
                self.bank.load(server, assets, out, fight);
            }
        }
        if in_game {
            let effects = |hand| {
                Cue::all()
                    .filter(move |cue| {
                        (cue.part() == Part::Hand) == hand
                            && cue.era() <= latest
                            && cue.volume(settings) > 0.0
                    })
                    .flat_map(|cue| cue.files().iter().copied())
            };
            let beds = self
                .nature
                .wants()
                .filter(|_| settings.ambience_volume > 0.0);
            let lines = company.into_iter().flat_map(|company| company.files);
            let battle = ((self.field.wants() || self.bank.clips.contains_key(nature::RANKS.file))
                && settings.ambience_volume > 0.0)
                .then_some(nature::RANKS.file);
            for key in effects(true)
                .chain(lines)
                .chain(battle)
                .chain(effects(false))
                .chain(beds)
            {
                if self.bank.may_ask(key) {
                    self.bank.load(server, assets, out, key);
                }
            }
            // A warning can always ask for its cue. Otherwise, warm both
            // only when the opening art, action sounds and network allow.
            if shorts {
                for key in music::SKIRMISHES {
                    if self.score.accent() == Some(key)
                        || self.bank.clips.contains_key(key)
                        || (self.bank.may_ask(key) && may_preload_music())
                    {
                        self.bank.load(server, assets, out, key);
                    }
                }
            }
        }
    }

    fn quiet(&mut self) {
        self.voices.clear();
        self.requests.best.clear();
        self.cooldowns.clear();
        self.reply_in = 0.0;
        self.reduction = 0.0;
        self.scene = Scene::default();
        self.score.calm();
        self.nature.quiet();
        self.field = default();
        self.news.clear();
        (self.telling, self.turn, self.hush, self.lull) = default();
    }

    /// A number from 0 to 1, for variety only.
    fn roll(&mut self) -> f32 {
        self.variation = self
            .variation
            .wrapping_mul(1664525)
            .wrapping_add(1013904223);
        // The low bits of such a generator repeat soonest.
        (self.variation >> 8) as f32 / (1 << 24) as f32
    }

    /// Try news in priority order. A siren may cut in on a less urgent
    /// announcement. Start the wait only if playback succeeds.
    fn tell(&mut self, elapsed: f32, settings: &Settings) {
        self.telling = self.telling.and_then(|(cue, left)| {
            let left = left - elapsed;
            (left > 0.0 && cue.volume(settings) > FAINT).then_some((cue, left))
        });
        self.news.retain(|_, left| {
            *left -= elapsed;
            *left >= 0.0
        });
        let mut told = false;
        for cue in Cue::all().filter(|cue| cue.part() == Part::News) {
            let fresh = self.requests.best.remove(&cue).is_some();
            if !fresh && !self.news.contains_key(&cue) {
                continue;
            }
            let volume = cue.volume(settings);
            if volume <= FAINT {
                self.news.remove(&cue);
                continue;
            }
            let ready = self
                .telling
                .is_none_or(|(last, _)| cue == Cue::Siren && (cue as u8) < last as u8);
            if !told && ready && self.start(cue, CENTER, volume) {
                self.news.remove(&cue);
                told = true;
                if cue.keeps() {
                    self.telling = Some((cue, NEWS_TAKES));
                }
            } else if fresh && cue.keeps() {
                let lifetime = if cue == Cue::Siren {
                    SIREN_KEEPS
                } else {
                    NEWS_KEEPS
                };
                self.news.entry(cue).or_insert(lifetime);
            }
        }
    }

    /// Of all the work in view, leave the one whose turn it is: near, loud,
    /// and not heard for a while.
    fn take_turns(&mut self, dt: f32, settings: &Settings) {
        self.turn = (self.turn - dt).max(0.0);
        for since in self.unheard.values_mut() {
            *since += dt;
        }
        let open = self.turn == 0.0;
        let next = Cue::all()
            .filter(|cue| cue.part() == Part::Work && !self.cooldowns.contains_key(&cue.kin()))
            .filter_map(|cue| {
                let source = self.requests.best.get(&cue).filter(|_| open)?;
                let level = source.volume * cue.volume(settings);
                let since = self.unheard.get(&cue).copied().unwrap_or(60.0);
                (level > FAINT).then_some((cue, level * since.min(60.0)))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(cue, _)| cue);
        self.requests
            .best
            .retain(|cue, _| cue.part() != Part::Work || Some(*cue) == next);
        if let Some(cue) = next {
            self.unheard.insert(cue, 0.0);
            self.turn = TURN.0 + (TURN.1 - TURN.0) * self.roll();
        }
    }

    fn start(&mut self, cue: Cue, source: Source, volume: f32) -> bool {
        // Reserve capacity for local feedback even at a crowded siege,
        // and for a siege in the middle of a busy town.
        let part = cue.part();
        let (all, own) = part.room();
        let sounding = self.voices.iter().map(|p| p.cue.part());
        let mine = sounding.clone().filter(|&other| other == part).count();
        let air = |part: Part| part == Part::Air;
        let others = sounding.filter(|&other| air(other) == air(part)).count();
        let level = source.volume * volume;
        if others >= all
            || mine >= own - cue.leaves()
            || level <= FAINT
            || self.cooldowns.contains_key(&cue.kin())
        {
            return false;
        }
        let files = if cue.spoken() {
            let Some(company) = self.scene.company else {
                return false;
            };
            if self.reply_in > 0.0
                || self.telling.is_some()
                || self.voices.iter().any(|v| v.cue.spoken())
            {
                return false;
            }
            company.lines(cue)
        } else {
            cue.files()
        };
        let roll = self.roll();
        let speed = if cue.alert() { 1.0 } else { 0.91 + 0.18 * roll };
        let mut take = 0;
        if files.len() > 1 {
            take = (self.roll() * files.len() as f32) as usize % files.len();
            if self.takes.get(&cue) == Some(&take) {
                take = (take + 1) % files.len();
            }
        }
        let initial = level * (1.0 - self.reduction);
        let Some(output) = self.output.as_mut() else {
            return false;
        };
        // Any take will do while the one picked is still on its way.
        let voice = (0..files.len()).find_map(|i| {
            let take = (take + i) % files.len();
            // The second axe hit is ten poses after the first (0.8 s).
            // Match both recordings in tools/audio/work.py to that gap.
            let rate = match files[take] {
                "chop" => 0.86 / 0.8,
                "chop_2" => 0.79 / 0.8,
                _ => speed,
            };
            let voice = output.play(files[take], initial, source.pan, rate)?;
            Some((take, voice))
        });
        let Some((take, voice)) = voice else {
            return false;
        };
        #[cfg(test)]
        self.log.push(cue);
        if cue.spoken() {
            self.reply_in = if cue == Cue::Ready { 1.5 } else { 2.5 };
        }
        self.takes.insert(cue, take);
        self.voices.push(Playing {
            cue,
            gain: source.volume,
            voice,
        });
        // Offset repeated workshop and footstep sounds from one another.
        let jitter = if cue.alert() {
            1.0
        } else {
            1.0 + (speed - 0.91) * 1.4
        };
        if cue.wait() > 0.0 {
            self.cooldowns.insert(cue.kin(), cue.wait() * jitter);
        }
        true
    }

    fn play(&mut self, elapsed: f32, settings: &Settings) {
        if self.output.is_none() {
            return;
        }
        // Cap the step for fades and effects. News must age by the full
        // time between frames, even if a frame took longer than usual.
        let dt = elapsed.min(0.25);
        self.reply_in = (self.reply_in - dt).max(0.0);
        self.cooldowns.retain(|_, wait| {
            *wait -= dt;
            *wait > 0.0
        });
        self.voices
            .retain(|p| !p.voice.finished() && p.cue.volume(settings) > 0.0);
        self.take_turns(dt, settings);
        self.tell(elapsed, settings);
        // Step back quickly for news and come forward again gently.
        let telling = self
            .voices
            .iter()
            .any(|p| p.cue.keeps() && p.cue.volume(settings) > FAINT);
        self.hush = approach(self.hush, telling, dt, 0.07, 0.6);
        self.lull = approach(self.lull, self.score.in_battle(), dt, 0.8, 3.0);
        let (hush, lull) = (self.hush, self.lull);
        let held = |cue: Cue| {
            let part = cue.part();
            let battle = match part {
                Part::Work | Part::Nature => 0.5 * lull,
                _ => 0.0,
            };
            (1.0 - part.yields() * hush) * (1.0 - battle)
        };
        let gain =
            |playing: &Playing| playing.gain * playing.cue.volume(settings) * held(playing.cue);
        for cue in Cue::all() {
            let Some(source) = self.requests.best.get(&cue).copied() else {
                continue;
            };
            self.start(cue, source, cue.volume(settings) * held(cue));
        }
        if settings.ambience_volume > 0.0 {
            self.field.observe(dt, &self.requests);
        } else {
            self.field = default();
        }
        self.requests.best.clear();

        // A volley followed by several alerts can overload a full-volume
        // mix. Sum the squared gains of independent sources. Lower them as
        // a group on this frame and ease back over the following half second.
        let power: f32 = self.voices.iter().map(|p| gain(p).powi(2)).sum();
        let needed = 1.0 - power.max(1.0).sqrt().recip();
        self.reduction = needed.max(self.reduction - dt * 2.0);
        for playing in &self.voices {
            playing
                .voice
                .set_volume(gain(playing) * (1.0 - self.reduction));
        }
        if let Some(output) = self.output.as_mut() {
            let scale =
                (1.0 - Part::Nature.yields() * hush) * (1.0 - 0.5 * lull) * (1.0 - self.reduction);
            self.nature.play(output, dt, settings, scale);
            self.field.play(
                output,
                dt,
                settings,
                (1.0 - Part::Battle.yields() * hush) * (1.0 - self.reduction),
            );
        }
    }
}

/// Quieter than this, a sound is not worth a voice.
const FAINT: f32 = 0.004;

/// `value` on its way to 1 while `on`, else to 0, most of the way there in
/// `up` or `down` seconds.
fn approach(value: f32, on: bool, dt: f32, up: f32, down: f32) -> f32 {
    let (target, seconds) = if on { (1.0, up) } else { (0.0, down) };
    let next = target + (value - target) * (-dt / seconds).exp();
    if (next - target).abs() < 0.001 {
        target
    } else {
        next
    }
}

#[allow(clippy::too_many_arguments)]
fn mix(
    mixer: NonSendMut<Mixer>,
    session: NonSend<SimSession>,
    time: Res<Time<Real>>,
    settings: Res<Settings>,
    menu: Res<SettingsMenu>,
    mut preview: ResMut<AudioPreview>,
    state: Res<State<GameState>>,
    server: Res<AssetServer>,
    clips: Res<Assets<Clip>>,
    loading: Res<MatchArtLoading>,
    selection: Res<SelectionState>,
    news: Res<BattleNews>,
    tips: Res<Tips>,
    (fog, farms, sun, net): (
        Option<Res<FogOfWar>>,
        Option<Res<FarmStages>>,
        Option<Res<Sunlight>>,
        Option<NonSend<NetClient>>,
    ),
    camera: Query<(&Transform, &Projection), With<MainCamera>>,
    (mut events, mut told): (MessageReader<WorldSound>, MessageReader<Told>),
) {
    let mixer = mixer.into_inner();
    let dt = time.delta_secs().min(0.25);
    // Install the gesture listener even for a saved mute, so clicking
    // Unmute can unlock Web Audio during that very gesture.
    #[cfg(target_arch = "wasm32")]
    mixer.output.get_or_insert_with(Output::open);
    let muted = settings.muted || settings.master_volume == 0.0;
    if let Some(sample) = preview.active() {
        if menu.open
            && !muted
            && mixer.audition(sample, &settings, time.delta_secs(), &server, &clips)
        {
            mixer.quiet();
            mixer.score.silence();
            events.clear();
            told.clear();
            return;
        }
        preview.stop();
    }
    mixer.audition = None;
    if muted {
        mixer.quiet();
        mixer.score = music::Score::default();
        events.clear();
        told.clear();
        return;
    }
    let output = mixer.output.get_or_insert_with(Output::open);
    if !output.ready() {
        mixer.quiet();
        events.clear();
        told.clear();
        return;
    }

    let in_game = matches!(state.get(), GameState::InGame | GameState::Paused);
    let paused = in_game && (*state.get() == GameState::Paused || tips.holds()) && !session.remote
        || session
            .watching
            .as_ref()
            .is_some_and(|p| p.paused || p.jump_to.is_some() || p.broken.is_some());
    mixer.score.location(
        in_game,
        !paused && !loading.waiting() && session.current.is_some(),
    );
    // A replay's end is no news, and a match may be played on after its own.
    let ended = news.outcome().filter(|_| in_game && !session.watching());
    mixer.score.end(ended);
    let era = if in_game {
        session
            .info
            .as_ref()
            .map_or(1, |info| info.era_of(Some(selection.active_player)))
    } else {
        1
    };
    let outcome = news.outcome().filter(|_| in_game && !session.watching());
    let ended = outcome.is_some() && mixer.outcome.is_none();
    mixer.outcome = outcome;
    let lines = net.as_ref().map_or(&[][..], |net| net.chat.as_slice());
    let spoken =
        lines.len() > mixer.chat && lines.last().is_some_and(|line| line.from != session.player);
    mixer.chat = lines.len();
    if !in_game || paused || loading.waiting() {
        mixer.quiet();
    } else if news.ending_shown() {
        // The field falls silent, and how it ended is the last thing heard.
        if ended {
            mixer.quiet();
            mixer.requests.notify(if outcome == Some(true) {
                Cue::Won
            } else {
                Cue::Lost
            });
        } else if outcome.is_none() {
            mixer.quiet();
        }
        mixer.play(time.delta_secs(), &settings);
    } else if let Ok((transform, Projection::Orthographic(projection))) = camera.single() {
        // A replay seek may finish within one frame. Discard both queued
        // news and notices recreated from the destination snapshot.
        if !mixer.scene.same_view(&session, selection.active_player)
            && (session.watching() || mixer.scene.last_viewed())
        {
            mixer.quiet();
            told.clear();
        }
        let listener = Listener {
            center: transform.translation.truncate(),
            half: projection.area.size() * 0.5,
            zoom: projection.scale,
        };
        let fighting = mixer.scene.collect(
            &session,
            &selection,
            &news,
            fog.as_deref(),
            farms.as_deref(),
            &listener,
            events.read(),
            &mut mixer.requests,
        );
        for Told(cue) in told.read() {
            mixer.requests.notify(*cue);
        }
        let warning = [Cue::Alarm, Cue::Siren]
            .iter()
            .any(|cue| mixer.requests.best.contains_key(cue));
        mixer
            .score
            .observe(time.delta_secs(), era, fighting, warning);
        if spoken {
            mixer.requests.notify(Cue::Chat);
        }
        if let Some(info) = session.info.as_ref() {
            mixer.nature.listen(
                dt,
                session.seed,
                info.map(),
                info.nodes(),
                fog.as_deref(),
                &listener,
                sun.map_or(12.0, |sun| sun.hour()),
                &mut mixer.requests,
            );
        }
        mixer.play(time.delta_secs(), &settings);
    } else {
        mixer.quiet();
    }
    // Discard unread events on a seek, first frame or missing camera.
    events.clear();
    told.clear();
    // Arms and engines are fetched once anyone in the match may have them.
    let latest = session
        .info
        .as_ref()
        .and_then(|info| info.eras().map(|(_, era)| era).max())
        .unwrap_or(1);
    mixer.sync_clips(
        &server,
        &clips,
        era,
        &settings,
        in_game && !loading.waiting(),
        latest,
    );
    // The score, too, leaves room for what the player must hear.
    let level = music::volume(&settings, paused) * (1.0 - 0.3 * mixer.hush);
    if let Some(output) = mixer.output.as_mut() {
        mixer.score.update(output, dt, era, level);
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    fn fixture(keys: &[&str]) -> (Mixer, rodio::mixer::MixerSource) {
        let (mut out, samples) = Output::offline();
        for key in keys {
            out.prepare_fixture(key);
        }
        (
            Mixer {
                output: Some(out),
                ..Mixer::default()
            },
            samples,
        )
    }

    fn menu() -> (App, rodio::mixer::MixerSource) {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            SoundPlugin,
        ))
        .insert_non_send(SimSession::default())
        .insert_resource(State::new(GameState::MainMenu))
        .init_resource::<Settings>()
        .init_resource::<SettingsMenu>()
        .init_resource::<MatchArtLoading>()
        .init_resource::<SelectionState>()
        .init_resource::<BattleNews>()
        .init_resource::<Tips>();
        let (output, samples) = Output::offline();
        app.world_mut().non_send_mut::<Mixer>().output = Some(output);
        (app, samples)
    }

    fn wait_for_clips(app: &mut App, keys: &[&str]) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            app.update();
            let mixer = app.world().non_send::<Mixer>();
            assert_eq!(mixer.bank.clips.len(), keys.len());
            if keys.iter().all(|&key| mixer.bank.clips[key].is_none()) {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "clips did not load: {keys:?}"
            );
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    #[test]
    fn the_menu_loads_only_its_theme_and_mute_stops_it() {
        let (mut app, mut samples) = menu();
        wait_for_clips(&mut app, &[music::theme(1)]);
        assert!(samples.by_ref().take(64000).any(|s| s != 0.0));
        app.world_mut().resource_mut::<Settings>().muted = true;
        app.update();
        assert!(samples.skip(4096).take(64000).all(|s| s == 0.0));
    }

    #[test]
    fn only_an_early_viewer_warms_short_cues_and_only_after_loading() {
        let (app, _samples) = menu();
        let (mut mixer, _out) = fixture(&[]);
        let server = app.world().resource::<AssetServer>();
        let clips = app.world().resource::<Assets<Clip>>();
        let mut sync = |music_volume, ready, era| {
            let settings = Settings {
                music_volume,
                effects_volume: 0.0,
                ambience_volume: 0.0,
                ..default()
            };
            mixer.sync_clips(server, clips, era, &settings, ready, 4);
            music::SKIRMISHES
                .iter()
                .filter(|key| mixer.bank.clips.contains_key(**key))
                .count()
        };
        assert_eq!(sync(1., false, 1), 0);
        assert_eq!(sync(0., true, 1), 0);
        assert_eq!(sync(1., true, 1), 2);
        assert_eq!(sync(1., true, 2), 2);
        assert_eq!(sync(1., true, 3), 0);
    }

    #[test]
    fn switching_from_master_to_effects_plays_one_chime_then_restores_the_score() {
        let (mut app, mut samples) = menu();
        app.world_mut().resource_mut::<SettingsMenu>().open = true;
        wait_for_clips(&mut app, &["hearth"]);
        app.world_mut()
            .resource_mut::<AudioPreview>()
            .toggle(Sample::Master);
        wait_for_clips(&mut app, &["hearth", "market", "research"]);
        app.world_mut()
            .resource_mut::<AudioPreview>()
            .toggle(Sample::Effects);
        app.update();
        assert!(samples.by_ref().skip(4096).take(64000).any(|s| s != 0.0));
        // Neither music nor the longer Market cue should be audible after
        // the chime, until the next mix detects its end and restores music.
        assert!(samples.by_ref().skip(128000).take(4096).all(|s| s == 0.0));
        app.update();
        assert_eq!(app.world().resource::<AudioPreview>().active(), None);
        assert!(samples.by_ref().take(64000).any(|s| s != 0.0));
    }

    #[test]
    fn previews_stop_on_toggle_timeout_close_mute_and_zero_gain() {
        use bevy::time::TimeUpdateStrategy;
        use std::time::Duration;

        let (mut app, _samples) = menu();
        app.world_mut().resource_mut::<SettingsMenu>().open = true;
        app.world_mut().resource_mut::<Settings>().music_volume = 0.0;
        let toggle = |app: &mut App| {
            app.world_mut()
                .resource_mut::<AudioPreview>()
                .toggle(Sample::Ambience);
            app.update();
        };
        let active = |app: &App| app.world().resource::<AudioPreview>().active();
        toggle(&mut app);
        wait_for_clips(&mut app, &["market"]);
        assert_eq!(active(&app), Some(Sample::Ambience));
        toggle(&mut app);
        assert_eq!(active(&app), None);

        toggle(&mut app);
        app.world_mut().resource_mut::<SettingsMenu>().open = false;
        app.update();
        assert_eq!(active(&app), None);
        app.world_mut().resource_mut::<SettingsMenu>().open = true;

        toggle(&mut app);
        app.world_mut().resource_mut::<Settings>().muted = true;
        app.update();
        assert_eq!(active(&app), None);
        app.world_mut().resource_mut::<Settings>().muted = false;

        toggle(&mut app);
        app.world_mut().resource_mut::<Settings>().ambience_volume = 0.0;
        app.update();
        assert_eq!(active(&app), None);

        app.world_mut().resource_mut::<Settings>().ambience_volume = 1.0;
        toggle(&mut app);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs(9)));
        app.update();
        assert_eq!(active(&app), None);
    }

    #[test]
    fn strongest_in_a_volley_plays_once_on_its_own_side() {
        let (mut mixer, mut samples) = fixture(&["bow"]);
        let settings = Settings::default();
        for i in 1..=200 {
            mixer.requests.offer(
                Cue::Bow,
                Source {
                    volume: i as f32 / 200.,
                    pan: if i == 200 { 1.0 } else { -1.0 },
                },
            );
        }
        mixer.play(0.01, &settings);
        mixer.requests.notify(Cue::Bow);
        mixer.play(0.05, &settings);
        assert_eq!(mixer.voices.len(), 1);
        assert_eq!(mixer.reduction, 0.0);
        let stereo: Vec<_> = samples.by_ref().take(10000).collect();
        assert!(stereo.iter().step_by(2).all(|s| s.abs() < 0.0001));
        assert!(stereo.iter().skip(1).step_by(2).any(|s| s.abs() > 0.04));
        mixer.play(
            0.01,
            &Settings {
                effects_volume: 0.,
                ..settings
            },
        );
        assert!(mixer.voices.is_empty());
    }

    /// Every take of every effect, ready to play.
    fn everything() -> Vec<&'static str> {
        Cue::all().flat_map(|c| c.files().iter().copied()).collect()
    }

    fn full_volume() -> Settings {
        Settings {
            master_volume: 1.0,
            music_volume: 1.0,
            effects_volume: 1.0,
            ambience_volume: 1.0,
            ..Settings::default()
        }
    }

    fn heard(mixer: &Mixer, part: Part) -> Vec<Cue> {
        let cues = mixer.voices.iter().map(|p| p.cue);
        cues.filter(|cue| cue.part() == part).collect()
    }

    #[test]
    fn replies_share_a_pause_keep_clicks_and_never_queue() {
        let company = &replies::COMPANIES[0];
        let (mut mixer, mut samples) = fixture(&["order"]);
        mixer.scene.company = Some(company);
        let mut settings = Settings::default();
        mixer.requests.notify(Cue::March);
        mixer.play(0.1, &settings);
        assert!(mixer.log.is_empty(), "no speech until decoded");
        for key in company.files {
            mixer.output.as_mut().unwrap().prepare_fixture(key);
        }
        let mut takes = Vec::new();
        for i in 0..40 {
            if i < 36 {
                mixer.requests.notify(Cue::Order);
                mixer.requests.notify(Cue::March);
                if i == 2 {
                    mixer.requests.notify(Cue::Charge);
                }
            }
            let before = mixer.log.len();
            mixer.play(0.25, &settings);
            if mixer.log[before..].contains(&Cue::March) {
                takes.push(mixer.takes[&Cue::March]);
            }
            for _ in 0..16000 {
                samples.next();
            }
        }
        assert_eq!(takes.len(), 2);
        assert_ne!(takes[0], takes[1]);
        assert_eq!(
            mixer.log.iter().filter(|&&cue| cue == Cue::Order).count(),
            36
        );
        assert!(!mixer.log.contains(&Cue::Charge));
        mixer.requests.notify(Cue::Charge);
        mixer.play(0.1, &settings);
        assert_eq!(mixer.log.last(), Some(&Cue::Charge));
        assert!(samples.by_ref().take(32000).any(|s| s.abs() > 0.01));
        settings.effects_volume = 0.0;
        mixer.play(0.1, &settings);
        assert!(mixer.voices.is_empty());
    }

    #[test]
    fn only_local_replies_load_and_the_battle_bed_waits_for_a_fight() {
        let (app, _samples) = menu();
        let (mut mixer, _out) = fixture(&[]);
        let mut settings = Settings {
            music_volume: 0.0,
            ..default()
        };
        let first = first_files(&settings);
        assert!(!first.iter().any(|file| file.contains("voice_")
            || file.contains("ranks")
            || file.contains("last_ferry")));
        mixer
            .bank
            .clips
            .extend(everything().into_iter().map(|key| (key, None)));
        let sync = |mixer: &mut Mixer, settings: &Settings| {
            mixer.sync_clips(
                app.world().resource(),
                app.world().resource(),
                1,
                settings,
                true,
                1,
            );
            mixer
                .bank
                .clips
                .keys()
                .filter(|key| key.starts_with("voice_"))
                .copied()
                .collect::<std::collections::HashSet<_>>()
        };
        for company in &replies::COMPANIES {
            mixer.scene.company = Some(company);
            assert_eq!(
                sync(&mut mixer, &settings),
                company.files.into_iter().collect()
            );
        }
        settings.effects_volume = 0.0;
        assert!(sync(&mut mixer, &settings).is_empty());
        let strike = |mixer: &mut Mixer, cue| {
            mixer.requests.notify(cue);
            mixer.play(0.25, &settings);
            sync(mixer, &settings);
            mixer.bank.clips.contains_key(nature::RANKS.file)
        };
        assert!(!strike(&mut mixer, Cue::Alarm));
        assert!(!strike(&mut mixer, Cue::Bow));
        assert!(!strike(&mut mixer, Cue::Hit));
        assert!(strike(&mut mixer, Cue::Clash));
        settings.ambience_volume = 0.0;
        mixer.play(0.25, &settings);
        sync(&mut mixer, &settings);
        assert!(!mixer.field.wants());
        assert!(!mixer.bank.clips.contains_key(nature::RANKS.file));
    }

    #[test]
    fn a_full_volume_volley_leaves_headroom_for_overlapping_alerts() {
        let mut keys = everything();
        keys.push(music::BATTLE);
        let (mut mixer, mut samples) = fixture(&keys);
        let settings = full_volume();
        let _music = mixer
            .output
            .as_mut()
            .unwrap()
            .play(music::BATTLE, 0.58, 0., 1.)
            .unwrap();
        for cue in Cue::all().filter(|cue| !cue.alert()) {
            mixer.requests.notify(cue);
        }
        mixer.play(1. / 60., &settings);
        assert!(samples.by_ref().take(1066).all(|s| s.abs() < 1.0));
        for cue in [Cue::Alarm, Cue::Age, Cue::Order, Cue::Research] {
            mixer.requests.notify(cue);
        }
        mixer.play(1. / 60., &settings);
        assert!(mixer.voices.len() >= 11);
        assert!(mixer.reduction > 0.25);
        assert!(samples.by_ref().take(32000 * 8).all(|s| s.abs() < 1.0));
        mixer.play(0.5, &settings);
        assert_eq!(mixer.reduction, 0.);
    }

    #[test]
    fn a_battle_leaves_room_for_the_alarm_and_does_not_queue_missed_sounds() {
        let (mut mixer, _samples) = fixture(&everything());
        for cue in Cue::all().filter(|cue| !cue.alert()) {
            mixer.requests.notify(cue);
        }
        mixer.play(0.02, &Settings::default());
        // One of each kind of arms.
        assert_eq!(heard(&mixer, Part::Battle).len(), 8);
        assert!(mixer.requests.best.is_empty());
        mixer.requests.notify(Cue::Alarm);
        mixer.play(0.02, &Settings::default());
        assert_eq!(heard(&mixer, Part::News), [Cue::Alarm]);
        mixer.quiet();
        assert!(mixer.voices.is_empty() && mixer.cooldowns.is_empty());
    }

    #[test]
    fn an_army_with_all_sorts_of_arms_is_heard_no_more_often_than_one_with_one() {
        let half_a_minute = |arms: &[Cue]| {
            let (mut mixer, mut samples) = fixture(&everything());
            for i in 0..30 * 20 {
                mixer.requests.notify(arms[i % arms.len()]);
                mixer.play(0.05, &Settings::default());
                samples.by_ref().take(3200).for_each(drop);
            }
            mixer.log
        };
        let swords = half_a_minute(&[Cue::Clash]);
        let all = half_a_minute(&[Cue::Clash, Cue::Spear, Cue::Bayonet]);
        assert!(all.len() <= swords.len(), "{} {}", all.len(), swords.len());
        for cue in [Cue::Clash, Cue::Spear, Cue::Bayonet] {
            assert!(all.contains(&cue), "{cue:?}");
        }
    }

    #[test]
    fn a_raid_takes_no_sound_from_the_battle_and_the_troops_below_it() {
        // Half a minute with everything there is going on at once.
        let half_a_minute = |raided: bool| {
            let (mut mixer, mut samples) = fixture(&everything());
            let below = [Part::Battle, Part::Travel, Part::Nature];
            let mut most = 0;
            for _ in 0..30 * 20 {
                for cue in Cue::all() {
                    if below.contains(&cue.part()) || raided && cue.part() == Part::Air {
                        mixer.requests.notify(cue);
                    }
                }
                mixer.play(0.05, &Settings::default());
                most = most.max(heard(&mixer, Part::Air).len());
                samples.by_ref().take(3200).for_each(drop);
            }
            let (air, below): (Vec<Cue>, Vec<Cue>) =
                mixer.log.iter().partition(|cue| cue.part() == Part::Air);
            (below.len() as f32, air, most)
        };
        let (alone, none, _) = half_a_minute(false);
        let (below, raid, most) = half_a_minute(true);
        assert!(none.is_empty());
        // But for the chance in how long each waits for its next.
        assert!((below / alone - 1.0).abs() < 0.05, "{below} of {alone}");
        assert_eq!(most, Part::Air.room().1);
        // The guns leave room for the bombs, and both for whoever is shot
        // down.
        let times = |cue: Cue| raid.iter().filter(|&&heard| heard == cue).count();
        assert!(times(Cue::ShotDown) >= 9, "{raid:?}");
        assert!(times(Cue::Bomb) >= 25, "{raid:?}");
        assert!(times(Cue::Flak) >= 25, "{raid:?}");
    }

    #[test]
    fn news_is_told_one_piece_at_a_time_and_only_what_matters_waits() {
        let (mut mixer, _samples) = fixture(&everything());
        let settings = Settings::default();
        // All at once: a city lost under attack, an age reached, a
        // technology in, a farm finished and a soldier trained.
        for cue in [
            Cue::Trained,
            Cue::Built,
            Cue::Research,
            Cue::Age,
            Cue::Alarm,
            Cue::Fallen,
        ] {
            mixer.requests.notify(cue);
        }
        let mut told = Vec::new();
        for _ in 0..80 {
            mixer.play(0.1, &settings);
            for cue in heard(&mixer, Part::News) {
                if !told.contains(&cue) {
                    told.push(cue);
                }
            }
        }
        assert_eq!(told, [Cue::Fallen, Cue::Alarm, Cue::Age, Cue::Research]);
        assert!(mixer.news.is_empty());
        // With nothing else to say, the small things are said.
        mixer.voices.clear();
        mixer.requests.notify(Cue::Built);
        mixer.play(0.1, &settings);
        assert_eq!(heard(&mixer, Part::News), [Cue::Built]);
    }

    fn field() -> (App, rodio::mixer::MixerSource) {
        use bevy::time::TimeUpdateStrategy;
        use std::time::Duration;

        let (mut app, samples) = menu();
        app.insert_resource(State::new(GameState::InGame))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                250,
            )))
            .insert_resource(Settings {
                music_volume: 0.0,
                ambience_volume: 0.0,
                ..default()
            });
        app.world_mut().spawn((
            MainCamera,
            Transform::default(),
            Projection::Orthographic(OrthographicProjection::default_2d()),
        ));
        // Leave decoding under the test's control, independent of asset I/O.
        app.world_mut()
            .non_send_mut::<Mixer>()
            .bank
            .clips
            .extend(everything().into_iter().map(|key| (key, None)));
        (app, samples)
    }

    #[test]
    fn each_raid_notice_five_seconds_apart_gets_one_centered_siren() {
        use crate::input::sorties::tests::{airfield, squadron};
        use shared::{AirPhase, EntityId, PlayerId, WorldSnapshot};

        let (mut app, mut samples) = field();
        app.init_resource::<crate::session::MatchRoster>()
            .add_systems(Update, crate::ui::watch_the_war);
        app.world_mut()
            .non_send_mut::<Mixer>()
            .output
            .as_mut()
            .unwrap()
            .prepare_fixture("siren");
        let mut world = WorldSnapshot::new(1);
        world.entities = vec![airfield(1, 0.), airfield(2, 10.), airfield(3, 20.)];
        let raid = |target| {
            let mut plane = squadron(10 + target, 9, AirPhase::Raiding);
            plane.owner = Some(PlayerId(2));
            plane.position[0] = 40.;
            plane.air.as_mut().unwrap().target = Some(EntityId(target));
            plane
        };
        // Two simultaneous targets share a warning. A third becomes a new
        // notice five seconds later, while the first two are still in view.
        world.entities.extend([raid(1), raid(2)]);
        for frame in 0..=20 {
            if frame == 1 {
                world.entities.push(raid(3));
            }
            world.tick += 1;
            app.world_mut().non_send_mut::<SimSession>().current = Some(world.clone());
            app.update();
            let log = &app.world().non_send::<Mixer>().log;
            if frame < 20 {
                assert_eq!(log, &[Cue::Siren]);
            } else {
                assert_eq!(log, &[Cue::Siren, Cue::Siren]);
            }
            // Rodio can return None in the gap between sirens. Keep the
            // stereo clock running through the silence, like a device.
            let mut peak = 0.0_f32;
            for _ in 0..8000 {
                let left = samples.next().unwrap_or_default();
                let right = samples.next().unwrap_or_default();
                assert_eq!(left, right);
                peak = peak.max(left.abs());
            }
            if frame == 0 || frame == 20 {
                assert!(peak > 0.001, "silent siren on frame {frame}");
            }
        }
    }

    #[test]
    fn inaudible_news_does_not_duck_or_block_the_next_announcement() {
        for effects_volume in [0.0, 0.001, 1.0] {
            let (mut mixer, _samples) = fixture(&["age"]);
            let mut settings = Settings {
                effects_volume,
                ..Settings::default()
            };
            // Age is loaded but too quiet, or the siren hasn't decoded yet.
            let cue = if effects_volume < 1.0 {
                Cue::Age
            } else {
                Cue::Siren
            };
            mixer.requests.notify(cue);
            mixer.play(0.1, &settings);
            assert!(mixer.log.is_empty());
            assert_eq!(mixer.hush, 0.0);
            assert_eq!(mixer.telling, None);
            assert!(mixer.cooldowns.is_empty());
            settings.effects_volume = 1.0;
            mixer.play(0.1, &settings);
            assert!(mixer.log.is_empty(), "no catch-up on unmute");
            mixer.requests.notify(Cue::Age);
            mixer.play(0.1, &settings);
            assert_eq!(mixer.log, [Cue::Age]);
            assert!(mixer.hush > 0.0);
            assert_eq!(mixer.telling, Some((Cue::Age, NEWS_TAKES)));
        }
    }

    #[test]
    fn a_siren_comes_before_routine_news_but_respects_more_urgent_news() {
        let settings = Settings::default();
        let (mut mixer, _samples) = fixture(&["siren", "age", "research", "fallen"]);
        for cue in [Cue::Research, Cue::Age, Cue::Siren, Cue::Siren] {
            mixer.requests.notify(cue);
        }
        mixer.play(0.1, &settings);
        assert_eq!(mixer.log, [Cue::Siren]);
        for _ in 0..12 {
            mixer.play(0.25, &settings);
        }
        assert_eq!(mixer.log, [Cue::Siren, Cue::Age, Cue::Research]);

        mixer.quiet();
        mixer.log.clear();
        mixer.requests.notify(Cue::Age);
        mixer.play(0.1, &settings);
        mixer.requests.notify(Cue::Siren);
        mixer.play(0.1, &settings);
        assert_eq!(mixer.log, [Cue::Age, Cue::Siren]);

        mixer.quiet();
        mixer.log.clear();
        mixer.requests.notify(Cue::Siren);
        mixer.requests.notify(Cue::Fallen);
        mixer.play(0.1, &settings);
        for _ in 0..8 {
            mixer.play(0.25, &settings);
        }
        assert_eq!(mixer.log, [Cue::Fallen]);
        assert!(mixer.news.is_empty());
    }

    #[test]
    fn a_siren_can_wait_briefly_for_decoding_but_never_survives_a_long_frame() {
        let settings = Settings::default();
        for elapsed in [0.4, 0.6, 4.0] {
            let (mut mixer, _samples) = fixture(&[]);
            mixer.requests.notify(Cue::Siren);
            mixer.play(0.1, &settings);
            assert_eq!(mixer.hush, 0.);
            assert_eq!(mixer.telling, None);
            mixer.output.as_mut().unwrap().prepare_fixture("siren");
            mixer.play(elapsed, &settings);
            if elapsed < 0.5 {
                assert_eq!(mixer.log, [Cue::Siren]);
                assert!(mixer.hush > 0.);
            } else {
                assert!(mixer.log.is_empty());
                assert_eq!(mixer.hush, 0.);
            }
            assert!(mixer.news.is_empty());
        }
    }

    #[test]
    fn a_full_news_channel_does_not_reserve_time_for_an_unheard_siren() {
        let settings = Settings::default();
        let (mut mixer, _samples) = fixture(&["siren", "tick"]);
        for _ in 0..Part::News.room().1 {
            mixer.requests.notify(Cue::Tick);
            mixer.play(0.25, &settings);
            mixer.play(0.25, &settings);
        }
        assert_eq!(mixer.voices.len(), Part::News.room().1);
        mixer.requests.notify(Cue::Siren);
        mixer.play(0.1, &settings);
        assert_eq!(mixer.hush, 0.);
        assert_eq!(mixer.telling, None);
        assert!(!mixer.log.contains(&Cue::Siren));
        mixer.voices.pop();
        mixer.play(0.1, &settings);
        assert_eq!(mixer.log.last(), Some(&Cue::Siren));
        assert_eq!(mixer.telling, Some((Cue::Siren, NEWS_TAKES)));
    }

    #[test]
    fn pausing_and_seeking_discard_pending_and_recreated_warnings() {
        let (mut app, _samples) = field();
        app.world_mut()
            .non_send_mut::<SimSession>()
            .start_replay(crate::replay::Watch {
                replay: protocol::replay::Replay {
                    protocol_version: protocol::PROTOCOL_VERSION,
                    game_version: env!("CARGO_PKG_VERSION").into(),
                    seed: 7,
                    tick_rate: 20,
                    setup: shared::SkirmishSetup {
                        rulers: vec![Some(shared::Ruler {
                            empire: "romans".into(),
                            leader: "augustus".into(),
                        })],
                        ..default()
                    },
                    orders: vec![],
                    hashes: vec![],
                    end_tick: 10,
                },
                humans: vec![],
                viewer: shared::PlayerId(1),
                entry: protocol::history::MatchId::from_random(1),
            });
        app.update();
        assert!(app.world().non_send::<Mixer>().scene.company.is_none());
        for pause in [true, false] {
            app.world_mut().write_message(Told(Cue::Siren));
            app.update();
            assert!(app
                .world()
                .non_send::<Mixer>()
                .news
                .contains_key(&Cue::Siren));
            let mut session = app.world_mut().non_send_mut::<SimSession>();
            if pause {
                session.watching.as_mut().unwrap().paused = true;
            } else {
                session.seek_replay(1);
                // A seek can take several slices. Finish it between mixes.
                while session.jump_reached().is_some() {
                    session.advance_replay(0.);
                }
                assert_eq!(session.tick(), 1);
            }
            app.world_mut()
                .non_send_mut::<Mixer>()
                .output
                .as_mut()
                .unwrap()
                .prepare_fixture("siren");
            app.world_mut().write_message(Told(Cue::Siren));
            app.update();
            app.world_mut()
                .non_send_mut::<SimSession>()
                .watching
                .as_mut()
                .unwrap()
                .paused = false;
            app.update();
            let mut mixer = app.world_mut().non_send_mut::<Mixer>();
            assert!(mixer.news.is_empty());
            assert!(mixer.log.is_empty());
            assert_eq!(mixer.hush, 0.);
            mixer.output.as_mut().unwrap().forget("siren");
        }
    }

    #[test]
    fn the_rest_of_the_mix_steps_back_for_news_and_returns() {
        let (mut mixer, _samples) = fixture(&everything());
        let settings = Settings::default();
        mixer.play(0.1, &settings);
        assert_eq!(mixer.hush, 0.0);
        mixer.requests.notify(Cue::Alarm);
        for _ in 0..4 {
            mixer.play(0.1, &settings);
        }
        assert!(mixer.hush > 0.9);
        mixer.voices.clear();
        for _ in 0..60 {
            mixer.play(0.1, &settings);
        }
        assert_eq!(mixer.hush, 0.0);
    }

    #[test]
    fn a_big_town_is_no_louder_than_a_small_one_and_all_its_trades_are_heard() {
        let settings = Settings::default();
        let trades = [
            Cue::Chop,
            Cue::Pick,
            Cue::Build,
            Cue::Mill,
            Cue::Market,
            Cue::Forge,
            Cue::Pigs,
        ];
        let minute = |trades: &[Cue]| {
            let (mut mixer, mut samples) = fixture(&everything());
            for _ in 0..60 * 20 {
                for &cue in trades {
                    mixer.requests.notify(cue);
                }
                mixer.play(0.05, &settings);
                assert!(heard(&mixer, Part::Work).len() <= 3);
                samples.by_ref().take(3200).for_each(drop);
            }
            let mut counted = HashMap::<Cue, u32>::new();
            for &cue in &mixer.log {
                *counted.entry(cue).or_default() += 1;
            }
            counted
        };
        let town = minute(&trades);
        assert_eq!(town.len(), trades.len(), "{town:?}");
        assert!(town.values().all(|&n| n >= 1), "{town:?}");
        let all: u32 = town.values().sum();
        assert!((13..=22).contains(&all), "{all} a minute: {town:?}");
        // One camp by itself keeps its own slower time.
        let camp = minute(&[Cue::Chop]);
        assert!((7..=12).contains(&camp[&Cue::Chop]), "{camp:?}");
        let mixed = minute(&[Cue::Chop, Cue::DoubleChop]);
        assert_eq!(mixed.len(), 2);
        assert!((7..=12).contains(&mixed.values().sum::<u32>()), "{mixed:?}");
    }

    #[test]
    fn a_cue_never_repeats_a_take_and_plays_another_while_one_is_missing() {
        let (mut mixer, _samples) = fixture(&["pick", "pick_3"]);
        let settings = Settings::default();
        let mut takes = Vec::new();
        for _ in 0..24 {
            mixer.voices.clear();
            mixer.cooldowns.clear();
            mixer.turn = 0.0;
            mixer.requests.notify(Cue::Pick);
            mixer.play(0.1, &settings);
            takes.push(mixer.takes[&Cue::Pick]);
        }
        // The second never arrived.
        assert!(takes.iter().all(|&take| take != 1));
        assert!(takes.contains(&0) && takes.contains(&2));
        let (mut mixer, _samples) = fixture(&everything());
        let mut last = None;
        for _ in 0..24 {
            mixer.voices.clear();
            mixer.cooldowns.clear();
            mixer.requests.notify(Cue::Bow);
            mixer.play(0.1, &settings);
            assert_ne!(last, mixer.takes.get(&Cue::Bow).copied());
            last = mixer.takes.get(&Cue::Bow).copied();
        }
    }

    #[test]
    fn everything_shipped_is_used_and_stays_small() {
        let used: std::collections::HashSet<_> = everything()
            .into_iter()
            .chain(replies::COMPANIES.iter().flat_map(|company| company.files))
            .chain(music::TRACKS)
            .chain(nature::BEDS.iter().map(|bed| bed.file))
            .chain([nature::RANKS.file])
            .collect();
        let mut bytes = 0;
        for file in std::fs::read_dir("assets/audio").unwrap() {
            let file = file.unwrap();
            let name = file.file_name().into_string().unwrap();
            let key = name.strip_suffix(".mp3").expect("only MP3s");
            assert!(used.contains(key), "{name} is never played");
            bytes += file.metadata().unwrap().len();
        }
        assert!(bytes < 20 << 20, "{bytes} bytes of audio");
    }
}
