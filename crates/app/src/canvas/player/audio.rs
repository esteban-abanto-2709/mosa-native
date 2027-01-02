use std::fmt::Display;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[cfg(not(test))]
use rodio::DeviceSinkBuilder;
#[cfg(not(test))]
use rodio::cpal::ErrorKind;
use rodio::mixer::Mixer;
use rodio::{Decoder, MixerDeviceSink, Player, Source};

pub struct Speaker {
    mixer: Mixer,
    is_lost: Arc<AtomicBool>,
    _sink: Option<MixerDeviceSink>,
}

impl Speaker {
    #[cfg(not(test))]
    pub fn open() -> Result<Self, String> {
        let is_lost = Arc::new(AtomicBool::new(false));
        let lost = is_lost.clone();
        let sink = DeviceSinkBuilder::from_default_device().and_then(|builder| {
            let builder = builder.with_error_callback(move |error: rodio::cpal::Error| {
                let goes_on = matches!(
                    error.kind(),
                    ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied | ErrorKind::Xrun
                );
                if !goes_on {
                    lost.store(true, Ordering::Relaxed);
                }
            });
            builder.open_sink_or_fallback()
        });
        let mut sink = sink.map_err(text)?;
        sink.log_on_drop(false);
        Ok(Self {
            mixer: sink.mixer().clone(),
            is_lost,
            _sink: Some(sink),
        })
    }

    #[cfg(test)]
    pub fn open() -> Result<Self, String> {
        let (mixer, _) = rodio::mixer::mixer(rodio::nz!(2), rodio::nz!(44100));
        Ok(Self {
            mixer,
            is_lost: Arc::new(AtomicBool::new(false)),
            _sink: None,
        })
    }

    pub fn is_lost(&self) -> bool {
        self.is_lost.load(Ordering::Relaxed)
    }

    pub fn mixer(&self) -> Mixer {
        self.mixer.clone()
    }
}

pub fn play(mixer: &Mixer, file: &Path, from: Duration, volume: f32) -> Result<Sound, String> {
    let source = open_at(file, from)?;
    let player = Player::connect_new(mixer);
    player.set_volume(volume);
    player.append(source);
    Ok(Sound { player, from })
}

pub struct Sound {
    player: Player,
    from: Duration,
}

impl Sound {
    pub fn position(&self) -> Duration {
        self.from + self.player.get_pos()
    }

    pub fn is_over(&self) -> bool {
        self.player.empty()
    }

    pub fn set_volume(&self, volume: f32) {
        self.player.set_volume(volume);
    }
}

fn text(error: impl Display) -> String {
    error.to_string()
}

fn open(file: &Path) -> Result<Decoder<BufReader<File>>, String> {
    Decoder::try_from(File::open(file).map_err(text)?).map_err(text)
}

fn open_at(file: &Path, from: Duration) -> Result<Decoder<BufReader<File>>, String> {
    let mut source = open(file)?;
    if !from.is_zero() {
        source.try_seek(from).map_err(text)?;
    }
    Ok(source)
}

pub fn length(file: &Path) -> Option<Duration> {
    let source = open(file).ok()?;
    Some(source.total_duration().unwrap_or_default())
}

pub fn clock(time: Duration) -> String {
    let total = time.as_secs();
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use std::prelude::v1::test;

    use super::*;

    #[test]
    fn every_kind_of_audio_can_start_in_its_middle() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/audio");
        for end in ["mp3", "wav", "ogg", "m4a", "flac"] {
            let file = folder.join(format!("tone.{end}"));
            assert!(board::is_audio(&file.to_string_lossy()));
            let length = length(&file).unwrap().as_secs_f64();
            assert!((length - 2.0).abs() < 0.15, "{end} lasts {length}");
            let source = open_at(&file, Duration::from_secs_f64(length / 2.0)).unwrap();
            let rate = source.sample_rate().get() * u32::from(source.channels().get());
            let left = source.count() as f64 / f64::from(rate);
            assert!((left - 1.0).abs() < 0.15, "{end} has {left} left");
        }
        assert_eq!(super::length(&folder.join("gone.mp3")), None);
        let text = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        assert_eq!(super::length(&text), None);
    }

    #[test]
    fn a_time_is_written_like_a_clock() {
        let clock = |seconds| clock(Duration::from_secs_f64(seconds));
        assert_eq!(clock(0.0), "0:00");
        assert_eq!(clock(65.9), "1:05");
        assert_eq!(clock(3725.0), "1:02:05");
    }
}
