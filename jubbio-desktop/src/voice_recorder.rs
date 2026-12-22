//! Microphone recording for voice messages (React `VoiceRecorder`): captures the selected input
//! device to mono 16-bit PCM and encodes it as a WAV file when stopped.
use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

/// Voice is stored at about this rate or below (an integer divisor of the device rate).
const TARGET_RATE: u32 = 24_000;
/// One level bar per this many milliseconds (React `SAMPLE_INTERVAL`).
const BAR_MS: u32 = 60;

#[derive(Default)]
struct Shared {
    samples: Vec<i16>,
    bars: Vec<f32>,
}

pub struct Recorder {
    stream: cpal::Stream,
    shared: Arc<Mutex<Shared>>,
    paused: Arc<AtomicBool>,
    rate: u32,
}

impl Recorder {
    pub fn start() -> Result<Self, String> {
        let device = crate::voice::devices::input_device(&cpal::default_host()).ok_or("no input device")?;
        let config = device.default_input_config().map_err(|error| error.to_string())?;
        let device_rate = config.sample_rate().0;
        let channels = config.channels() as usize;
        let factor = (device_rate / TARGET_RATE).max(1) as usize;
        let rate = device_rate / factor as u32;
        let shared = Arc::new(Mutex::new(Shared::default()));
        let paused = Arc::new(AtomicBool::new(false));
        let stream_config: cpal::StreamConfig = config.clone().into();
        let stream = match config.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, &stream_config, channels, factor, rate, &shared, &paused),
            SampleFormat::I16 => build::<i16>(&device, &stream_config, channels, factor, rate, &shared, &paused),
            SampleFormat::U16 => build::<u16>(&device, &stream_config, channels, factor, rate, &shared, &paused),
            other => Err(format!("unsupported sample format {other:?}")),
        }?;
        stream.play().map_err(|error| error.to_string())?;
        #[cfg(target_os = "linux")]
        crate::voice::devices::route_recording();
        Ok(Self { stream, shared, paused, rate })
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::SeqCst);
    }

    pub fn seconds(&self) -> u32 {
        self.shared.lock().map(|shared| shared.samples.len() as u32 / self.rate).unwrap_or(0)
    }

    /// The most recent `count` level bars, 0.1..=1.0, oldest first.
    pub fn bars(&self, count: usize) -> Vec<f32> {
        self.shared
            .lock()
            .map(|shared| shared.bars[shared.bars.len().saturating_sub(count)..].to_vec())
            .unwrap_or_default()
    }

    /// Stops the microphone and returns the recording as a WAV file.
    pub fn finish(self) -> Vec<u8> {
        let _ = self.stream.pause();
        drop(self.stream);
        let samples = self.shared.lock().map(|shared| shared.samples.clone()).unwrap_or_default();
        wav(&samples, self.rate)
    }
}

fn build<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    channels: usize,
    factor: usize,
    rate: u32,
    shared: &Arc<Mutex<Shared>>,
    paused: &Arc<AtomicBool>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let (shared, paused) = (shared.clone(), paused.clone());
    let bar_len = (rate * BAR_MS / 1000).max(1) as usize;
    // Frames of a decimation group and of a level bar that were cut by the previous callback.
    let (mut group_sum, mut group_count) = (0.0f32, 0usize);
    let (mut bar_sum, mut bar_count) = (0.0f32, 0usize);
    device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                if paused.load(Ordering::SeqCst) {
                    return;
                }
                let Ok(mut shared) = shared.lock() else { return };
                for frame in data.chunks(channels.max(1)) {
                    let mono = frame.iter().map(|sample| f32::from_sample(*sample)).sum::<f32>() / frame.len() as f32;
                    group_sum += mono;
                    group_count += 1;
                    if group_count < factor {
                        continue;
                    }
                    let value = (group_sum / group_count as f32).clamp(-1.0, 1.0);
                    group_sum = 0.0;
                    group_count = 0;
                    shared.samples.push((value * i16::MAX as f32) as i16);
                    bar_sum += value * value;
                    bar_count += 1;
                    if bar_count >= bar_len {
                        let rms = (bar_sum / bar_count as f32).sqrt();
                        // Same loudness curve as the web recorder, so quiet voices still show.
                        shared.bars.push((rms.powf(0.55) * 1.4).clamp(0.1, 1.0));
                        bar_sum = 0.0;
                        bar_count = 0;
                    }
                }
            },
            |error| eprintln!("voice recorder stream error: {error}"),
            None,
        )
        .map_err(|error| error.to_string())
}

fn wav(samples: &[i16], rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn wav_header_matches_the_data() {
        let bytes = super::wav(&[1, -1, 2], 24_000);
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()), 36 + 6);
        assert_eq!(bytes.len(), 44 + 6);
        assert_eq!(u32::from_le_bytes(bytes[24..28].try_into().unwrap()), 24_000);
    }
}
