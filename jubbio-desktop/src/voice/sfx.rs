//! React voice/PTT effects. Each group has one bounded worker; newer effects
//! cancel older playback instead of spawning overlapping output streams.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock, Mutex, Condvar};

struct Request { bytes: &'static [u8], gain: f32, generation: usize }
struct Player { pending: Arc<(Mutex<Option<Request>>, Condvar)>, generation: Arc<AtomicUsize> }
impl Player {
    fn new() -> Self {
        let pending = Arc::new((Mutex::new(None::<Request>), Condvar::new()));
        let generation = Arc::new(AtomicUsize::new(0));
        let current = generation.clone();
        let mailbox = pending.clone();
        let _ = std::thread::Builder::new().name("jubbio-voice-effects".into()).spawn(move || loop {
            let request = {
                let mut pending = mailbox.0.lock().unwrap_or_else(|e| e.into_inner());
                while pending.is_none() { pending = mailbox.1.wait(pending).unwrap_or_else(|e| e.into_inner()); }
                pending.take().unwrap()
            };
            if current.load(Ordering::Acquire) != request.generation { continue; }
            let _ = play_blocking(request.bytes, request.gain, &current, request.generation);
        });
        Self { pending, generation }
    }
    fn play(&self, bytes: &'static [u8], volume: f32) {
        if !volume.is_finite() || volume <= 0.0 { return; }
        let mut pending = self.pending.0.lock().unwrap_or_else(|e| e.into_inner());
        let generation = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        *pending = Some(Request { bytes, gain: (volume / 100.0).clamp(0.0, 1.0), generation });
        drop(pending);
        self.pending.1.notify_one();
    }
}

pub fn effect(effect: super::sounds::Effect) {
    if let Some(bytes) = crate::embedded_asset(effect.asset()) { play_voice_effect(bytes); }
}

pub(super) fn play_voice_effect(bytes: &'static [u8]) {
    static VOICE: OnceLock<Player> = OnceLock::new();
    VOICE.get_or_init(Player::new).play(bytes, 50.0);
}

/// Same asset and burst limit as the web notification group, separate from call and voice effects.
pub(crate) fn notification(volume: f32) {
    if cfg!(test) { return; }
    static NOTIFICATIONS: OnceLock<Player> = OnceLock::new();
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    let Some(bytes) = crate::embedded_asset("sounds/notification.wav") else { return };
    let mut last = LAST.lock().unwrap_or_else(|error| error.into_inner());
    if last.is_some_and(|time| time.elapsed() < std::time::Duration::from_millis(1500)) { return; }
    *last = Some(std::time::Instant::now());
    drop(last);
    NOTIFICATIONS.get_or_init(Player::new).play(bytes, volume);
}

/// The incoming-call ringtone (`SoundManager` group `call`: `/call_sound.wav` at 0.8, `loop = true`) until `ring(false)`.
pub fn ring(on: bool) {
    static GENERATION: AtomicUsize = AtomicUsize::new(0);
    let generation = GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    if !on {
        return;
    }
    let Some(bytes) = crate::embedded_asset("sounds/call_sound.wav") else { return };
    let _ = std::thread::Builder::new().name("jubbio-call-ring".into()).spawn(move || {
        let current = &GENERATION;
        while current.load(Ordering::Acquire) == generation {
            if play_blocking(bytes, 0.8, current, generation).is_err() {
                break;
            }
        }
    });
}

pub fn play(activate: bool, volume: f32) {
    static PTT: OnceLock<Player> = OnceLock::new();
    let name = if activate { "sounds/pttactive.wav" } else { "sounds/pttreleased.wav" };
    if let Some(bytes) = crate::embedded_asset(name) { PTT.get_or_init(Player::new).play(bytes, volume); }
}

fn play_blocking(bytes: &'static [u8], gain: f32, current: &AtomicUsize, generation: usize) -> Result<(), ()> {
    type Decoded = (Arc<Vec<f32>>, u32, usize);
    static CACHE: OnceLock<Mutex<std::collections::BTreeMap<(usize, usize), Decoded>>> = OnceLock::new();
    let (samples, rate, source_channels) = {
        let mut cache = CACHE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        let key = (bytes.as_ptr() as usize, bytes.len());
        if let std::collections::btree_map::Entry::Vacant(entry) = cache.entry(key) {
            let (samples, rate, channels) = wav(bytes).ok_or(())?;
            entry.insert((Arc::new(samples), rate, channels));
        }
        cache.get(&key).cloned().ok_or(())?
    };
    let host = cpal::default_host();
    let Some(device) = host.default_output_device() else { return Err(()) };
    let config = device.default_output_config().map_err(|_| ())?;
    let out_rate = config.sample_rate().0;
    let channels = config.channels() as usize;
    let format = config.sample_format();
    let stream_config: cpal::StreamConfig = config.into();
    let resample = f64::from(rate) / f64::from(out_rate.max(1));
    let total = (samples.len() as f64 / source_channels as f64 / resample) as usize;
    let stream = match format {
        SampleFormat::F32 => output::<f32>(&device, &stream_config, channels, samples, source_channels, resample, gain),
        SampleFormat::I16 => output::<i16>(&device, &stream_config, channels, samples, source_channels, resample, gain),
        SampleFormat::U16 => output::<u16>(&device, &stream_config, channels, samples, source_channels, resample, gain),
        _ => return Err(()),
    }?;
    if current.load(Ordering::Acquire) != generation { return Ok(()); }
    stream.play().map_err(|_| ())?;
    let end = std::time::Instant::now() + std::time::Duration::from_secs_f64(total as f64 / f64::from(out_rate) + 0.05);
    while std::time::Instant::now() < end && current.load(Ordering::Acquire) == generation {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    Ok(())
}

fn output<T>(
    device: &cpal::Device, config: &cpal::StreamConfig, channels: usize,
    samples: Arc<Vec<f32>>, source_channels: usize, resample: f64, gain: f32,
) -> Result<cpal::Stream, ()>
where T: SizedSample + FromSample<f32> {
    let mut position = 0.0f64;
    device.build_output_stream(config, move |data: &mut [T], _| {
        for frame in data.chunks_mut(channels.max(1)) {
            let index = position.floor() as usize;
            let fraction = (position - index as f64) as f32;
            let sample = |source: usize| {
                let a = samples.get(index * source_channels + source).copied().unwrap_or(0.0);
                let b = samples.get((index + 1) * source_channels + source).copied().unwrap_or(0.0);
                (a + (b - a) * fraction) * gain
            };
            for (channel, out) in frame.iter_mut().enumerate() {
                let value = if channels == 1 && source_channels > 1 {
                    (0..source_channels).map(sample).sum::<f32>() / source_channels as f32
                } else { sample(channel.min(source_channels - 1)) };
                *out = T::from_sample(value);
            }
            position += resample;
        }
    }, |_| {}, None).map_err(|_| ())
}

/// PCM 16-bit WAV reader preserving the original stereo effects.
fn wav(bytes: &[u8]) -> Option<(Vec<f32>, u32, usize)> {
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut offset = 12;
    let mut channels = 1usize;
    let mut rate = 48_000u32;
    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().ok()?) as usize;
        let body = bytes.get(offset + 8..offset + 8 + size)?;
        if id == b"fmt " && body.len() >= 16 {
            let format = u16::from_le_bytes(body[0..2].try_into().ok()?);
            channels = u16::from_le_bytes(body[2..4].try_into().ok()?).max(1) as usize;
            rate = u32::from_le_bytes(body[4..8].try_into().ok()?);
            let bits = u16::from_le_bytes(body[14..16].try_into().ok()?);
            if format != 1 || bits != 16 {
                return None;
            }
        } else if id == b"data" {
            let samples = body.chunks_exact(2).map(|sample|
                f32::from(i16::from_le_bytes([sample[0], sample[1]])) / 32768.0
            ).collect();
            return Some((samples, rate, channels));
        }
        offset += 8 + size + (size & 1);
    }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn room_transitions_are_playable() {
        for entering in [true, false] {
            let bytes = crate::voice::social::transition_sound(entering).expect("bundled room sound");
            let (samples, rate, channels) = super::wav(bytes).expect("decodes");
            assert_eq!((rate, channels), (48_000, 2));
            assert!(samples.iter().any(|s| s.abs() > 0.01));
        }
    }

    #[test]
    fn bundled_effects_decode_without_clipping() {
        for name in ["sounds/notification.wav", "sounds/call_sound.wav", "sounds/pttactive.wav", "sounds/pttreleased.wav", "sounds/join.wav", "sounds/leave.wav", "sounds/mic_on.wav", "sounds/mic_off.wav", "sounds/deafen_on.wav", "sounds/deafen_off.wav", "sounds/cam_on.wav", "sounds/cam_off.wav", "sounds/share_on.wav", "sounds/share_off.wav"] {
            let bytes = crate::embedded_asset(name).expect("bundled ptt sound");
            let (samples, rate, channels) = super::wav(bytes).expect("decodes");
            assert!(!samples.is_empty());
            assert_eq!(rate, 48_000);
            assert!((1..=2).contains(&channels));
            assert_eq!(samples.len() % channels, 0);
            assert!(samples.iter().all(|s| (-1.0..=1.0).contains(s)));
        }
    }
}
