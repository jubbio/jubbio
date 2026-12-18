//! Local playback of guild soundboard files (React `soundboardPlayer.ts`).
//!
//! The soundboard is not a LiveKit track: every client plays the same catalog file locally and the
//! sender only broadcasts the sound id on the room data channel (see `engine.rs`). WebAudio decodes
//! the file; here Symphonia decodes it and cpal plays it on the default output device.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc, Mutex,
};
use symphonia::core::{
    audio::SampleBuffer,
    codecs::DecoderOptions,
    errors::Error as SymphoniaError,
    formats::FormatOptions,
    io::{MediaSourceStream, MediaSourceStreamOptions},
    meta::MetadataOptions,
    probe::Hint,
};

/// Web `MAX_VOICES`.
const MAX_VOICES: usize = 4;
static VOICES: AtomicUsize = AtomicUsize::new(0);
static STOP_GENERATION: AtomicUsize = AtomicUsize::new(0);

pub(super) fn stop_all() { STOP_GENERATION.fetch_add(1, Ordering::AcqRel); }

/// Fetches, decodes and plays `url` at `gain` (0..=1). Silent on any failure, like the web player.
pub fn play(url: &str, gain: f32) {
    if !gain.is_finite() || gain <= 0.0 { return; }
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return;
    }
    if VOICES.fetch_add(1, Ordering::AcqRel) >= MAX_VOICES {
        VOICES.fetch_sub(1, Ordering::AcqRel);
        return;
    }
    let url = url.to_owned();
    let generation = STOP_GENERATION.load(Ordering::Acquire);
    let spawned = std::thread::Builder::new().name("jubbio-soundboard".into()).spawn(move || {
        let result = reqwest::blocking::get(&url)
            .ok()
            .filter(|response| response.status().is_success())
            .and_then(|response| response.bytes().ok())
            .and_then(|bytes| decode(&bytes));
        if let Some((samples, rate, channels)) = result {
            if generation == STOP_GENERATION.load(Ordering::Acquire) {
                let _ = output(&samples, rate, channels, gain.clamp(0.0, 1.0), || generation != STOP_GENERATION.load(Ordering::Acquire));
            }
        }
        VOICES.fetch_sub(1, Ordering::AcqRel);
    });
    if spawned.is_err() {
        VOICES.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Decodes the first audio track into interleaved `f32` samples: (samples, rate, channels).
fn decode(bytes: &[u8]) -> Option<(Vec<f32>, u32, usize)> {
    decode_limited(bytes, None)
}

fn decode_limited(bytes: &[u8], max_seconds: Option<usize>) -> Option<(Vec<f32>, u32, usize)> {
    let source = MediaSourceStream::new(
        Box::new(std::io::Cursor::new(bytes.to_vec())),
        MediaSourceStreamOptions::default(),
    );
    let probed = symphonia::default::get_probe()
        .format(&Hint::new(), source, &FormatOptions::default(), &MetadataOptions::default())
        .ok()?;
    let mut format = probed.format;
    let track = format.default_track()?;
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .ok()?;
    let mut samples = Vec::new();
    let mut rate = track.codec_params.sample_rate.unwrap_or(48_000);
    let mut channels = track.codec_params.channels.map_or(2, |channels| channels.count());
    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(SymphoniaError::IoError(error)) if error.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(_) => break,
        };
        if packet.track_id() != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(decoded) => {
                let spec = *decoded.spec();
                rate = spec.rate;
                channels = spec.channels.count().max(1);
                let mut buffer = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
                buffer.copy_interleaved_ref(decoded);
                if max_seconds.is_some_and(|s| samples.len() + buffer.samples().len() > s * channels * rate as usize) {
                    return None;
                }
                samples.extend_from_slice(buffer.samples());
            }
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(_) => break,
        }
    }
    (!samples.is_empty()).then_some((samples, rate, channels))
}

/// Upload validation only: decode locally without opening any audio device.
pub(super) fn duration_ms(bytes: &[u8]) -> Option<i64> {
    let (samples, rate, channels) = decode(bytes)?;
    (rate > 0 && channels > 0).then(|| ((samples.len() as u64 * 1000) / (u64::from(rate) * channels as u64)) as i64)
}

/// Plays the buffer on the default output device and blocks until it has been consumed.
fn output(samples: &[f32], rate: u32, channels: usize, gain: f32, stopped: impl Fn() -> bool) -> Result<(), String> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or("no output device")?;
    let supported = device.default_output_config().map_err(|error| error.to_string())?;
    let out_rate = supported.sample_rate().0;
    let out_channels = supported.channels() as usize;
    let mixed = remix(samples, channels, rate, out_channels, out_rate, gain);
    let total = mixed.len() / out_channels.max(1);
    let buffer = Arc::new(mixed);
    let position = Arc::new(Mutex::new(0usize));
    let config: cpal::StreamConfig = supported.clone().into();
    let stream = match supported.sample_format() {
        SampleFormat::F32 => stream::<f32>(&device, &config, out_channels, buffer.clone(), position.clone()),
        SampleFormat::I16 => stream::<i16>(&device, &config, out_channels, buffer.clone(), position.clone()),
        SampleFormat::U16 => stream::<u16>(&device, &config, out_channels, buffer.clone(), position.clone()),
        other => Err(format!("unsupported sample format {other:?}")),
    }?;
    stream.play().map_err(|error| error.to_string())?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs_f64(total as f64 / f64::from(out_rate) + 5.0);
    while *position.lock().map_err(|error| error.to_string())? < total {
        if std::time::Instant::now() > deadline || stopped() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(80));
    }
    Ok(())
}

fn stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    channels: usize,
    buffer: Arc<Vec<f32>>,
    position: Arc<Mutex<usize>>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                let Ok(mut position) = position.lock() else { return };
                for frame in data.chunks_mut(channels.max(1)) {
                    let sample = buffer.get(*position).copied().unwrap_or(0.0);
                    for target in frame {
                        *target = T::from_sample(sample);
                    }
                    *position += 1;
                }
            },
            |error| eprintln!("soundboard output error: {error}"),
            None,
        )
        .map_err(|error| error.to_string())
}

/// Linear resample to the device rate and map to its channel count (mono is duplicated).
fn remix(samples: &[f32], channels: usize, rate: u32, out_channels: usize, out_rate: u32, gain: f32) -> Vec<f32> {
    let channels = channels.max(1);
    let frames = samples.len() / channels;
    if frames == 0 || out_channels == 0 {
        return Vec::new();
    }
    let ratio = f64::from(rate) / f64::from(out_rate.max(1));
    let out_frames = ((frames as f64 / ratio).ceil() as usize).max(1);
    let mut out = Vec::with_capacity(out_frames * out_channels);
    for frame in 0..out_frames {
        let source = (frame as f64 * ratio) as usize;
        let source = source.min(frames - 1);
        for channel in 0..out_channels {
            let value = samples[source * channels + (channel % channels)];
            out.push((value * gain).clamp(-1.0, 1.0));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::remix;
    #[test]
    fn upload_duration_is_decoded_without_starting_audio() {
        // Mono PCM at 8 kHz; covers upload boundary and invalid files without
        // touching CPAL or any microphone/output device.
        for milliseconds in [1000usize, 5200, 5300] {
            let size = milliseconds * 8 * 2;
            let mut wav = Vec::new();
            wav.extend_from_slice(b"RIFF"); wav.extend_from_slice(&((size + 36) as u32).to_le_bytes());
            wav.extend_from_slice(b"WAVEfmt "); wav.extend_from_slice(&16u32.to_le_bytes());
            wav.extend_from_slice(&1u16.to_le_bytes()); wav.extend_from_slice(&1u16.to_le_bytes());
            wav.extend_from_slice(&8000u32.to_le_bytes()); wav.extend_from_slice(&16000u32.to_le_bytes());
            wav.extend_from_slice(&2u16.to_le_bytes()); wav.extend_from_slice(&16u16.to_le_bytes());
            wav.extend_from_slice(b"data"); wav.extend_from_slice(&(size as u32).to_le_bytes());
            wav.resize(size + 44, 0);
            assert_eq!(super::duration_ms(&wav), Some(milliseconds as i64));
        }
        assert_eq!(super::duration_ms(b"not audio"), None);
    }

    #[test]
    fn mono_is_duplicated_to_stereo_at_the_device_rate() {
        let out = remix(&[0.5, -0.5], 1, 24_000, 2, 48_000, 1.0);
        assert_eq!(out.len(), 8);
        assert_eq!(&out[..2], &[0.5, 0.5]);
        assert_eq!(&out[6..], &[-0.5, -0.5]);
    }

    #[test]
    fn gain_is_applied_and_clamped() {
        let out = remix(&[0.8, -0.8], 2, 48_000, 2, 48_000, 2.0);
        assert_eq!(out, vec![1.0, -1.0]);
    }

    #[test]
    fn empty_input_stays_empty() {
        assert!(remix(&[], 2, 48_000, 2, 48_000, 1.0).is_empty());
    }
}

mod sticker_audio;
pub(crate) use sticker_audio::play_sticker;
