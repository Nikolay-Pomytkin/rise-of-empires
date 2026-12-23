//! Client-only audio. Collect a frame's cues after input and presentation,
//! then resolve distance and concurrency before touching the output device.
mod music;
#[cfg(not(target_arch = "wasm32"))]
mod native;
mod preview;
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
use crate::fog::FogOfWar;
use crate::game_state::GameState;
use crate::input::SelectionState;
use crate::render::MatchArtLoading;
use crate::session::SimSession;
use crate::settings::{Settings, SettingsMenu};
use crate::ui::{BattleNews, Tips};
pub(crate) use preview::{AudioPreview, Sample};
use scene::{Listener, Scene};

pub struct SoundPlugin;

impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<WorldSound>()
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

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(crate) enum Cue {
    Alarm,
    Age,
    Research,
    Order,
    Select,
    Collapse,
    Cannon,
    Blast,
    Shot,
    Siege,
    Bow,
    Clash,
    Hit,
    Hoof,
    Step,
    Build,
    Forge,
    Harbor,
    Market,
}

impl Cue {
    // Priority order. A full screen of troops should sound like one group.
    const ALL: [Self; 19] = [
        Self::Alarm,
        Self::Age,
        Self::Research,
        Self::Order,
        Self::Select,
        Self::Collapse,
        Self::Cannon,
        Self::Blast,
        Self::Shot,
        Self::Siege,
        Self::Bow,
        Self::Clash,
        Self::Hit,
        Self::Hoof,
        Self::Step,
        Self::Build,
        Self::Forge,
        Self::Harbor,
        Self::Market,
    ];

    /// Filename stem, gain and minimum seconds between triggers.
    fn settings(self) -> (&'static str, f32, f32) {
        match self {
            Self::Alarm => ("alarm", 0.65, 12.0),
            Self::Age => ("age", 0.47, 2.0),
            Self::Research => ("research", 0.34, 1.0),
            Self::Select => ("select", 0.14, 0.095),
            Self::Order => ("order", 0.17, 0.115),
            Self::Collapse => ("collapse", 0.48, 1.5),
            Self::Cannon => ("cannon", 0.50, 0.52),
            Self::Blast => ("blast", 0.48, 0.57),
            Self::Shot => ("shot", 0.38, 0.175),
            Self::Siege => ("siege", 0.38, 0.45),
            Self::Bow => ("bow", 0.34, 0.22),
            Self::Clash => ("clash", 0.38, 0.25),
            Self::Hit => ("hit", 0.29, 0.18),
            Self::Step => ("step", 0.14, 0.305),
            Self::Hoof => ("hoof", 0.22, 0.51),
            Self::Build => ("build", 0.5, 2.8),
            Self::Forge => ("forge", 0.36, 6.1),
            Self::Harbor => ("harbor", 0.33, 7.8),
            Self::Market => ("market", 0.29, 6.7),
        }
    }

    fn key(self) -> &'static str {
        self.settings().0
    }

    fn alert(self) -> bool {
        matches!(
            self,
            Self::Alarm | Self::Age | Self::Research | Self::Select | Self::Order
        )
    }

    fn volume(self, settings: &Settings) -> f32 {
        let bus = match self {
            Self::Build | Self::Forge | Self::Market | Self::Harbor => settings.ambience_volume,
            _ => settings.effects_volume,
        };
        settings.master_volume * bus * self.settings().1
    }
}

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
            .or_insert_with(|| Some(server.load(format!("audio/{key}.mp3"))));
        if let Some(data) = pending.as_ref().and_then(|handle| assets.get(handle)) {
            out.prepare(key, &data.0);
            *pending = None;
        }
    }
}

#[derive(Clone, Copy)]
struct Source {
    volume: f32,
    pan: f32,
}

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
        self.offer(
            cue,
            Source {
                volume: 1.0,
                pan: 0.0,
            },
        );
    }
}

struct Playing {
    cue: Cue,
    gain: f32,
    voice: Voice,
}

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
    variation: u32,
    reduction: f32,
}

impl Mixer {
    fn sync_clips(
        &mut self,
        server: &AssetServer,
        assets: &Assets<Clip>,
        theme: &'static str,
        settings: &Settings,
        in_game: bool,
    ) {
        let Some(out) = self.output.as_mut() else {
            return;
        };
        // Never retain decoded music from every era. A fading voice owns
        // what it still needs. Only fetch the battle score when fighting.
        self.bank.clips.retain(|&key, _| {
            let keep = !music::TRACKS.contains(&key)
                || key == theme
                || (key == self.score.fight() && in_game);
            if !keep {
                out.forget(key);
            }
            keep
        });
        if settings.music_volume > 0.0 {
            self.bank.load(server, assets, out, theme);
            if in_game && self.score.in_battle() {
                self.bank.load(server, assets, out, self.score.fight());
            }
        }
        if in_game {
            for cue in Cue::ALL {
                if cue.volume(settings) > 0.0 {
                    self.bank.load(server, assets, out, cue.key());
                }
            }
        }
    }

    fn quiet(&mut self) {
        self.voices.clear();
        self.requests.best.clear();
        self.cooldowns.clear();
        self.reduction = 0.0;
        self.scene = Scene::default();
        self.score.calm();
    }

    fn play(&mut self, dt: f32, settings: &Settings) {
        let Some(output) = self.output.as_mut() else {
            return;
        };
        let gain = |playing: &Playing| playing.gain * playing.cue.volume(settings);
        self.voices.retain(|p| !p.voice.finished() && gain(p) > 0.0);
        self.cooldowns.retain(|_, wait| {
            *wait -= dt;
            *wait > 0.0
        });
        for cue in Cue::ALL {
            let Some(source) = self.requests.best.get(&cue) else {
                continue;
            };
            // Reserve capacity for local feedback even at a crowded siege.
            let limit = if cue.alert() { 14 } else { 10 };
            let level = source.volume * cue.volume(settings);
            if self.voices.len() >= limit || level <= 0.0 || self.cooldowns.contains_key(&cue) {
                continue;
            }
            let speed = if cue.alert() {
                1.0
            } else {
                self.variation = self
                    .variation
                    .wrapping_mul(1664525)
                    .wrapping_add(1013904223);
                0.91 + 0.18 * (self.variation as f32 / u32::MAX as f32)
            };
            let initial = level * (1.0 - self.reduction);
            if let Some(voice) = output.play(cue.key(), initial, source.pan, speed) {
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
                self.cooldowns.insert(cue, cue.settings().2 * jitter);
            }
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
    fog: Option<Res<FogOfWar>>,
    camera: Query<(&Transform, &Projection), With<MainCamera>>,
    mut events: MessageReader<WorldSound>,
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
            return;
        }
        preview.stop();
    }
    mixer.audition = None;
    if muted {
        mixer.quiet();
        mixer.score = music::Score::default();
        events.clear();
        return;
    }
    let output = mixer.output.get_or_insert_with(Output::open);
    if !output.ready() {
        mixer.quiet();
        events.clear();
        return;
    }

    let in_game = matches!(state.get(), GameState::InGame | GameState::Paused);
    let paused = in_game && (*state.get() == GameState::Paused || tips.holds()) && !session.remote
        || session
            .watching
            .as_ref()
            .is_some_and(|p| p.paused || p.jump_to.is_some() || p.broken.is_some());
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
    if !in_game || paused || loading.waiting() || news.ending_shown() {
        mixer.quiet();
    } else if let Ok((transform, Projection::Orthographic(projection))) = camera.single() {
        let listener = Listener {
            center: transform.translation.truncate(),
            half: projection.area.size() * 0.5,
            zoom: projection.scale,
        };
        if mixer.scene.collect(
            &session,
            &selection,
            &news,
            fog.as_deref(),
            listener,
            events.read(),
            &mut mixer.requests,
        ) {
            mixer.score.battle();
        }
        mixer.play(dt, &settings);
    }
    // Discard unread events on a seek, first frame or missing camera.
    events.clear();
    mixer.sync_clips(
        &server,
        &clips,
        mixer.score.piece(era),
        &settings,
        in_game && !loading.waiting(),
    );
    let level = music::volume(&settings, paused);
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

    #[test]
    fn a_full_volume_volley_leaves_headroom_for_overlapping_alerts() {
        let mut keys: Vec<_> = Cue::ALL.iter().map(|c| c.key()).collect();
        keys.push(music::BATTLE);
        let (mut mixer, mut samples) = fixture(&keys);
        let settings = Settings {
            master_volume: 1.0,
            music_volume: 1.0,
            effects_volume: 1.0,
            ambience_volume: 1.0,
            ..Settings::default()
        };
        let _music = mixer
            .output
            .as_mut()
            .unwrap()
            .play(music::BATTLE, 0.58, 0., 1.)
            .unwrap();
        for cue in Cue::ALL.into_iter().filter(|cue| !cue.alert()) {
            mixer.requests.notify(cue);
        }
        mixer.play(1. / 60., &settings);
        assert!(samples.by_ref().take(1066).all(|s| s.abs() < 1.0));
        for cue in [Cue::Alarm, Cue::Age, Cue::Order, Cue::Research] {
            mixer.requests.notify(cue);
        }
        mixer.play(1. / 60., &settings);
        assert_eq!(mixer.voices.len(), 14);
        assert!(mixer.reduction > 0.25);
        assert!(samples.by_ref().take(32000 * 8).all(|s| s.abs() < 1.0));
        mixer.play(0.5, &settings);
        assert_eq!(mixer.reduction, 0.);
    }

    #[test]
    fn a_battle_leaves_room_for_the_alarm_and_does_not_queue_missed_sounds() {
        let keys: Vec<_> = Cue::ALL.iter().map(|c| c.key()).collect();
        let (mut mixer, _samples) = fixture(&keys);
        for cue in Cue::ALL.into_iter().filter(|cue| !cue.alert()) {
            mixer.requests.notify(cue);
        }
        mixer.play(0.02, &Settings::default());
        assert_eq!(mixer.voices.len(), 10);
        assert!(mixer.requests.best.is_empty());
        mixer.requests.notify(Cue::Alarm);
        mixer.play(0.02, &Settings::default());
        assert_eq!(mixer.voices.len(), 11);
        assert_eq!(mixer.voices[10].cue, Cue::Alarm);
        mixer.quiet();
        assert!(mixer.voices.is_empty() && mixer.cooldowns.is_empty());
    }
}
