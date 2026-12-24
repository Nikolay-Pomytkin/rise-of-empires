//! The UI owns the choice. The non-send mixer owns the playback voices.
use super::{music, Clip, Cue, Mixer, Output, Settings, Voice};
use bevy::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sample {
    Master,
    Music,
    Effects,
    Ambience,
}

#[derive(Resource, Default)]
pub(crate) struct AudioPreview(Option<Sample>);

impl AudioPreview {
    pub(crate) fn active(&self) -> Option<Sample> {
        self.0
    }

    pub(crate) fn toggle(&mut self, sample: Sample) {
        self.0 = (self.0 != Some(sample)).then_some(sample);
    }

    pub(crate) fn stop(&mut self) {
        self.0 = None;
    }
}

pub(super) struct Audition {
    sample: Sample,
    elapsed: f32,
    voices: [Option<Voice>; 3],
}

impl Mixer {
    /// Returns true while any part is still loading or playing.
    pub(super) fn audition(
        &mut self,
        sample: Sample,
        settings: &Settings,
        dt: f32,
        server: &AssetServer,
        assets: &Assets<Clip>,
    ) -> bool {
        let audition = match self.audition {
            Some(ref mut current) if current.sample == sample => {
                current.elapsed += dt;
                current
            }
            _ => self.audition.insert(Audition {
                sample,
                elapsed: 0.0,
                voices: default(),
            }),
        };
        // Bound even a failed fetch or decode. Use real time, independent
        // of the match clock and the score's cap on crossfade steps.
        if audition.elapsed >= 9.0 {
            return false;
        }
        let out = self.output.get_or_insert_with(Output::open);
        if !out.ready() {
            return true;
        }
        let mut playing = false;
        let parts = [
            (
                Sample::Music,
                music::theme(1),
                music::volume(settings, false),
            ),
            (
                Sample::Effects,
                Cue::Research.files()[0],
                Cue::Research.volume(settings),
            ),
            (
                Sample::Ambience,
                Cue::Market.files()[0],
                Cue::Market.volume(settings),
            ),
        ];
        for (voice, (channel, key, volume)) in audition.voices.iter_mut().zip(parts) {
            if sample != Sample::Master && sample != channel {
                continue;
            }
            if volume <= 0.0 {
                *voice = None;
                continue;
            }
            if voice.is_none() {
                self.bank.load(server, assets, out, key);
                *voice = out.play(key, volume, 0.0, 1.0);
            }
            // None while loading. Keep a finished voice so the research
            // chime won't repeat while the rest of Master is playing.
            if let Some(voice) = voice {
                voice.set_volume(volume);
            }
            playing |= voice.as_ref().is_none_or(|v| !v.finished());
        }
        playing
    }
}
