//! Desktop output. Stream music and share decoded mono cues across voices.
//! No device (e.g. a headless client) means no streams and no queued sounds.
use std::{collections::HashMap, io::Cursor, sync::Arc};

use rodio::{
    buffer::SamplesBuffer, source::ChannelVolume, Decoder, DeviceSinkBuilder, MixerDeviceSink,
    Player, Source,
};

#[derive(Default)]
pub(super) struct Output {
    // Keep the stream alive while any voice is playing.
    _stream: Option<MixerDeviceSink>,
    bus: Option<rodio::mixer::Mixer>,
    clips: HashMap<String, Sound>,
}

#[derive(Clone)]
pub(super) enum Sound {
    Cue(SamplesBuffer),
    Music(Arc<[u8]>),
}

impl Sound {
    // Called on Bevy's asset task pool. Decode short effects once, keeping
    // just the compressed bytes of the much longer stereo music.
    pub(super) fn load(bytes: Vec<u8>) -> std::io::Result<Self> {
        let data = Arc::from(bytes);
        let clip = decode(Arc::clone(&data))
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "Invalid MP3"))?;
        if clip.channels().get() == 1 {
            Ok(Self::Cue(SamplesBuffer::new(
                clip.channels(),
                clip.sample_rate(),
                clip.collect::<Vec<_>>(),
            )))
        } else {
            Ok(Self::Music(data))
        }
    }
}

impl Output {
    pub(super) fn open() -> Self {
        let stream = DeviceSinkBuilder::open_default_sink()
            .inspect_err(|e| bevy::log::warn!("Sound output unavailable: {e}"))
            .map(|mut stream| {
                stream.log_on_drop(false);
                stream
            })
            .ok();
        Self {
            bus: stream.as_ref().map(|s| s.mixer().clone()),
            _stream: stream,
            ..Self::default()
        }
    }

    #[cfg(test)]
    pub(super) fn offline() -> (Self, rodio::mixer::MixerSource) {
        let (bus, samples) = rodio::mixer::mixer(2.try_into().unwrap(), 32000.try_into().unwrap());
        (
            Self {
                bus: Some(bus),
                ..Self::default()
            },
            samples,
        )
    }

    pub(super) fn ready(&self) -> bool {
        self.bus.is_some()
    }

    pub(super) fn prepare(&mut self, key: &str, sound: &Sound) {
        self.clips.insert(key.to_owned(), sound.clone());
    }

    #[cfg(test)]
    pub(super) fn prepare_fixture(&mut self, key: &str) {
        let bytes = std::fs::read(format!("assets/audio/{key}.mp3")).unwrap();
        self.prepare(key, &Sound::load(bytes).unwrap());
    }

    pub(super) fn forget(&mut self, key: &str) {
        self.clips.remove(key);
    }

    pub(super) fn play(&mut self, key: &str, volume: f32, pan: f32, speed: f32) -> Option<Voice> {
        let bus = self.bus.as_ref()?;
        let sound = self.clips.get(key)?;
        // The mixer reads channel count and rate immediately. An empty
        // player reports mono and would duplicate the attack on both sides.
        let (player, queue) = Player::new();
        player.set_volume(volume);
        match sound {
            Sound::Cue(clip) => {
                // Equal-power panning, matching a Web Audio StereoPannerNode.
                let angle = (1.0 + pan) * std::f32::consts::FRAC_PI_4;
                player.append(
                    ChannelVolume::new(clip.clone(), vec![angle.cos(), angle.sin()]).speed(speed),
                );
            }
            Sound::Music(data) => player.append(decode(data.clone())?),
        }
        bus.add(queue);
        Some(Voice(player))
    }
}

fn decode(data: Arc<[u8]>) -> Option<Decoder<Cursor<Arc<[u8]>>>> {
    Decoder::builder()
        .with_hint("mp3")
        .with_byte_len(data.len() as u64)
        .with_data(Cursor::new(data))
        .build()
        .ok()
}

pub(super) struct Voice(Player);

impl Voice {
    pub(super) fn finished(&self) -> bool {
        self.0.empty()
    }

    pub(super) fn set_volume(&self, volume: f32) {
        self.0.set_volume(volume);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_clips_decode_and_have_the_right_layout() {
        let beds = super::super::nature::BEDS.iter().map(|bed| bed.file);
        for (key, channels) in super::super::Cue::all()
            .flat_map(|cue| cue.files().iter().map(|&key| (key, 1)))
            .chain(
                super::super::replies::COMPANIES
                    .iter()
                    .flat_map(|company| company.files.map(|key| (key, 1))),
            )
            .chain([(super::super::nature::RANKS.file, 2)])
            .chain(beds.map(|key| (key, 2)))
            .chain(super::super::music::TRACKS.iter().map(|&key| (key, 2)))
        {
            let bytes = std::fs::read(format!("assets/audio/{key}.mp3")).unwrap();
            let mut decoded = decode(bytes.into()).unwrap_or_else(|| panic!("{key}"));
            assert_eq!(decoded.channels().get(), channels, "{key}");
            assert!(
                decoded.by_ref().take(64000).any(|s| s.abs() > 0.005),
                "{key}"
            );
        }
    }
}
