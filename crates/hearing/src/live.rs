//! Sound from a microphone, with `cpal`.

use crate::Sound;
use anyhow::{anyhow, bail, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// A microphone being listened to, until it is dropped.
pub struct Microphone {
    pub name: String,
    /// Samples a second.
    pub rate: u32,
    _stream: cpal::Stream,
}

pub fn list_microphones() -> Result<Vec<String>> {
    let devices = cpal::default_host().input_devices()?;
    Ok(devices.filter_map(|d| d.name().ok()).collect())
}

impl Microphone {
    /// Open the microphone called `name`, or the system's own choice.
    pub fn open(name: Option<&str>, to: mpsc::Sender<Sound>) -> Result<Microphone> {
        let host = cpal::default_host();
        let device = match name {
            None => host
                .default_input_device()
                .ok_or_else(|| anyhow!("no microphone found"))?,
            Some(name) => host
                .input_devices()?
                .find(|d| d.name().is_ok_and(|n| n == name))
                .ok_or_else(|| anyhow!("the microphone {name:?} is not connected"))?,
        };
        let name = device.name().unwrap_or_else(|_| "microphone".into());
        let config = device
            .default_input_config()
            .with_context(|| format!("could not open the microphone {name:?}"))?;
        let stream = match config.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, &config, to),
            SampleFormat::I16 => build::<i16>(&device, &config, to),
            SampleFormat::U16 => build::<u16>(&device, &config, to),
            SampleFormat::I32 => build::<i32>(&device, &config, to),
            other => bail!("the microphone {name:?} has samples of an unknown format ({other})"),
        }
        .with_context(|| format!("could not open the microphone {name:?}"))?;
        stream
            .play()
            .with_context(|| format!("could not start the microphone {name:?}"))?;
        Ok(Microphone {
            name,
            rate: config.sample_rate().0,
            _stream: stream,
        })
    }
}

fn build<T>(
    device: &cpal::Device,
    config: &cpal::SupportedStreamConfig,
    to: mpsc::Sender<Sound>,
) -> Result<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels().max(1) as usize;
    let lost = to.clone();
    let stream = device.build_input_stream(
        &config.config(),
        move |data: &[T], info: &cpal::InputCallbackInfo| {
            let now = Instant::now();
            let stamp = info.timestamp();
            // Some drivers give no usable time of capture; a buffer cannot
            // be older than this.
            let ago = stamp
                .callback
                .duration_since(&stamp.capture)
                .unwrap_or_default()
                .min(Duration::from_millis(500));
            let samples = data
                .chunks_exact(channels)
                .map(|c| c.iter().map(|&s| f32::from_sample(s)).sum::<f32>() / channels as f32)
                .collect();
            let _ = to.send(Sound::Samples(now.checked_sub(ago).unwrap_or(now), samples));
        },
        move |e| {
            let _ = lost.send(Sound::Lost(e.to_string()));
        },
        None,
    )?;
    Ok(stream)
}
