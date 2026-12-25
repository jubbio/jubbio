//! Bounded soundboard decoder and local output. Only a validated sound reference crosses LiveKit.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering},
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

use super::board_wire;
use crate::rest::types::soundboard::GuildSound;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Control {
    pub started: AtomicBool,
    pub stopped: AtomicBool,
    pub finished: AtomicBool,
    gain: AtomicU32,
}
impl Control {
    pub fn set_gain(&self, gain: f32) {
        self.gain.store(gain.clamp(0., 1.).to_bits(), Ordering::Relaxed);
    }
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
    }
    pub fn active(&self) -> bool {
        self.started.load(Ordering::Acquire)
            && !self.stopped.load(Ordering::Acquire)
            && !self.finished.load(Ordering::Acquire)
    }
}

type Clip = Arc<(Vec<f32>, u32, usize)>;

fn load_clip(sound: &GuildSound) -> Option<Clip> {
    use std::{collections::VecDeque, io::Read, sync::OnceLock};
    static CACHE: Mutex<VecDeque<(String, Clip)>> = Mutex::new(VecDeque::new());
    let key = format!("{}:{}", sound.id, sound.sound_url);
    if let Some((_, clip)) = CACHE.lock().ok()?.iter().find(|(id, _)| id == &key) {
        return Some(clip.clone());
    }
    let bytes = if let Some(data) = board_wire::bytes(&sound.id) {
        data.to_vec()
    } else {
        let expected = format!("{}{}.", board_wire::CDN, sound.id);
        if !board_wire::numeric(&sound.id)
            || !matches!(sound.sound_url.strip_prefix(&expected), Some("mp3" | "ogg" | "wav"))
        {
            return None;
        }
        static CLIENT: OnceLock<Option<reqwest::blocking::Client>> = OnceLock::new();
        let client = CLIENT
            .get_or_init(|| {
                reqwest::blocking::Client::builder()
                    .timeout(Duration::from_secs(6))
                    .redirect(reqwest::redirect::Policy::none())
                    .build()
                    .ok()
            })
            .as_ref()?;
        let mut data = Vec::new();
        client
            .get(&sound.sound_url)
            .send()
            .ok()?
            .error_for_status()
            .ok()?
            .take(524289)
            .read_to_end(&mut data)
            .ok()?;
        if data.len() > 524288 {
            return None;
        }
        data
    };
    let (mut samples, rate, channels) = decode_limited(&bytes, Some(6))?;
    samples.truncate(rate as usize * channels * 5);
    let clip = Arc::new((samples, rate, channels));
    let mut cache = CACHE.lock().ok()?;
    cache.retain(|(id, _)| id != &key);
    cache.truncate(23);
    cache.push_front((key, clip.clone()));
    Some(clip)
}

pub(super) fn play(
    sound: GuildSound,
    raw: Option<Vec<u8>>,
    control: Arc<Control>,
    device: String,
    after: Option<Instant>,
) {
    let flag = control.clone();
    let worker = std::thread::Builder::new()
        .name("jubbio-soundboard".into())
        .spawn(move || {
            let decoded = match raw {
                Some(data) => decode_limited(&data, Some(6)).map(Arc::new),
                None => load_clip(&sound),
            };
            if let Some(clip) = decoded {
                if let Some(start) = after {
                    std::thread::sleep(start.saturating_duration_since(Instant::now()));
                }
                let stopped = || flag.stopped.load(Ordering::Acquire);
                if !stopped() {
                    let _ = output_on(&clip.0, clip.1, clip.2, 1., stopped, Some(flag.clone()), &device);
                }
            }
            flag.finished.store(true, Ordering::Release);
        });
    if worker.is_err() {
        control.finished.store(true, Ordering::Release);
    }
}

fn decode_limited(bytes: &[u8], max_seconds: Option<usize>) -> Option<(Vec<f32>, u32, usize)> {
    let source = MediaSourceStream::new(
        Box::new(std::io::Cursor::new(bytes.to_vec())),
        MediaSourceStreamOptions::default(),
    );
    let probed = symphonia::default::get_probe()
        .format(
            &Hint::new(),
            source,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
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
                if !(8000..=192000).contains(&rate)
                    || channels > 8
                    || samples.len() + decoded.frames() * channels > 30_000_000
                {
                    return None;
                }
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

/// Decoded once off the UI thread. Both preview and upload use the same cropped WAV.
pub(super) struct Source {
    mono: Vec<f32>,
    rate: usize,
    pub ms: i64,
    pub peaks: Vec<f32>,
}
impl Source {
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let (samples, rate, channels) = decode_limited(bytes, Some(300))?;
        let rate = rate as usize;
        let mono = if channels == 1 {
            samples
        } else {
            samples
                .chunks_exact(channels)
                .map(|frame| frame.iter().sum::<f32>() / channels as f32)
                .collect()
        };
        let ms = (mono.len() * 1000 / rate) as i64;
        if ms == 0 {
            return None;
        }
        let peaks = mono
            .chunks(mono.len().div_ceil(72))
            .map(|part| part.iter().map(|x| x.abs()).fold(0., f32::max))
            .collect();
        Some(Self { mono, rate, ms, peaks })
    }
    pub fn wav(&self, start: i64, length: i64) -> Option<Vec<u8>> {
        if start < 0 || start >= self.ms || length <= 0 {
            return None;
        }
        let count = (self.ms - start).min(length).min(5000) as usize * 48;
        let size = (count * 2) as u32;
        let mut data = Vec::with_capacity(size as usize + 44);
        data.extend_from_slice(b"RIFF");
        data.extend_from_slice(&(size + 36).to_le_bytes());
        data.extend_from_slice(b"WAVEfmt ");
        for word in [16u32, 0x00010001, 48000, 96000, 0x00100002] {
            data.extend_from_slice(&word.to_le_bytes());
        }
        data.extend_from_slice(b"data");
        data.extend_from_slice(&size.to_le_bytes());
        let fade = 240.min(count / 2);
        for i in 0..count {
            let pos = (start as usize * 48 + i) * self.rate;
            let n = pos / 48000;
            let f = (pos % 48000) as f32 / 48000.;
            let a = self.mono[n];
            let b = self.mono.get(n + 1).copied().unwrap_or(a);
            let gain = i.min(count - 1 - i).min(fade) as f32 / fade as f32;
            let value = ((a + (b - a) * f) * gain).clamp(-1., 1.);
            data.extend_from_slice(&((value * 32767.).round() as i16).to_le_bytes());
        }
        Some(data)
    }
}

#[cfg(test)]
pub(super) fn duration_ms(bytes: &[u8]) -> Option<i64> {
    Source::decode(bytes).map(|s| s.ms)
}

/// Plays the buffer on the default output device and blocks until it has been consumed.
fn output(samples: &[f32], rate: u32, channels: usize, gain: f32, stopped: impl Fn() -> bool) -> Result<(), String> {
    output_on(samples, rate, channels, gain, stopped, None, "")
}

fn output_on(
    samples: &[f32],
    rate: u32,
    channels: usize,
    gain: f32,
    stopped: impl Fn() -> bool,
    control: Option<Arc<Control>>,
    preferred: &str,
) -> Result<(), String> {
    let host = cpal::default_host();
    let device = if preferred.is_empty() || preferred == "default" {
        None
    } else {
        host.output_devices()
            .ok()
            .and_then(|mut devices| devices.find(|d| d.name().ok().as_deref() == Some(preferred)))
    }
    .or_else(|| host.default_output_device())
    .ok_or("no output device")?;
    let supported = device.default_output_config().map_err(|error| error.to_string())?;
    let out_rate = supported.sample_rate().0;
    let out_channels = supported.channels() as usize;
    let mixed = remix(samples, channels, rate, out_channels, out_rate, gain);
    let total = mixed.len() / out_channels.max(1);
    let buffer = Arc::new(mixed);
    let position = Arc::new(Mutex::new(0usize));
    let config: cpal::StreamConfig = supported.clone().into();
    let stream = match supported.sample_format() {
        SampleFormat::F32 => stream::<f32>(
            &device,
            &config,
            out_channels,
            buffer.clone(),
            position.clone(),
            control.clone(),
        ),
        SampleFormat::I16 => stream::<i16>(
            &device,
            &config,
            out_channels,
            buffer.clone(),
            position.clone(),
            control.clone(),
        ),
        SampleFormat::U16 => stream::<u16>(
            &device,
            &config,
            out_channels,
            buffer.clone(),
            position.clone(),
            control.clone(),
        ),
        other => Err(format!("unsupported sample format {other:?}")),
    }?;
    if stopped() {
        return Ok(());
    }
    stream.play().map_err(|error| error.to_string())?;
    if let Some(c) = &control {
        c.started.store(true, Ordering::Release);
    }
    let deadline =
        std::time::Instant::now() + std::time::Duration::from_secs_f64(total as f64 / f64::from(out_rate) + 5.0);
    while *position.lock().map_err(|error| error.to_string())? < total {
        if std::time::Instant::now() > deadline || stopped() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    Ok(())
}

fn stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    channels: usize,
    buffer: Arc<Vec<f32>>,
    position: Arc<Mutex<usize>>,
    control: Option<Arc<Control>>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                let Ok(mut position) = position.lock() else { return };
                let gain = control
                    .as_ref()
                    .map_or(1., |c| f32::from_bits(c.gain.load(Ordering::Relaxed)));
                for frame in data.chunks_mut(channels.max(1)) {
                    for (ch, target) in frame.iter_mut().enumerate() {
                        let value = buffer.get(*position * channels + ch).copied().unwrap_or(0.);
                        *target = T::from_sample(value * gain);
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
            wav.extend_from_slice(b"RIFF");
            wav.extend_from_slice(&((size + 36) as u32).to_le_bytes());
            wav.extend_from_slice(b"WAVEfmt ");
            wav.extend_from_slice(&16u32.to_le_bytes());
            wav.extend_from_slice(&1u16.to_le_bytes());
            wav.extend_from_slice(&1u16.to_le_bytes());
            wav.extend_from_slice(&8000u32.to_le_bytes());
            wav.extend_from_slice(&16000u32.to_le_bytes());
            wav.extend_from_slice(&2u16.to_le_bytes());
            wav.extend_from_slice(&16u16.to_le_bytes());
            wav.extend_from_slice(b"data");
            wav.extend_from_slice(&(size as u32).to_le_bytes());
            wav.resize(size + 44, 0);
            let source = super::Source::decode(&wav).unwrap();
            assert_eq!(source.ms, milliseconds as i64);
            let clip = source.wav(100, 5500).unwrap();
            assert_eq!(super::duration_ms(&clip), Some((milliseconds as i64 - 100).min(5000)));
            assert!(clip.len() <= 480044);
            assert!(source.wav(source.ms, 1).is_none());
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
