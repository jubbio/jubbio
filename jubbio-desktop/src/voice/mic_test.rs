//! Microphone test (React `VoiceSettings.tsx` `toggleMicTest`): captures the selected input device,
//! reports its level and plays a short delayed loopback to the selected output device so the user can
//! hear themselves. cpal owns the streams; LiveKit's ADM exposes devices but not PCM frames.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

const DELAY_SECS: f32 = 0.18;

struct Shared {
    /// Mono loopback samples at the output rate.
    queue: Mutex<VecDeque<f32>>,
    gain: AtomicU32,
    level_db: AtomicU32,
    clipping: AtomicBool,
    sample_rate: u32,
}

pub struct Test {
    input: cpal::Stream,
    output: Option<cpal::Stream>,
    shared: Arc<Shared>,
}

impl Test {
    /// `input_name` / `output_name` are the ADM device names of the page selection, matched against
    /// cpal's list; `None` or no match uses the system default.
    pub fn start(input_name: Option<&str>, output_name: Option<&str>, gain: f32) -> Result<Self, String> {
        let host = cpal::default_host();
        let input_device = pick(host.input_devices().ok(), input_name)
            .or_else(|| host.default_input_device())
            .ok_or_else(|| "no input device".to_owned())?;
        let input_config = input_device.default_input_config().map_err(|error| error.to_string())?;
        let input_rate = input_config.sample_rate().0;
        let input_channels = input_config.channels() as usize;
        let input_format = input_config.sample_format();
        let input_stream_config: cpal::StreamConfig = input_config.into();

        let output_device = pick(host.output_devices().ok(), output_name)
            .or_else(|| host.default_output_device());
        let output_selection = output_device.and_then(|device| {
            let config = device.default_output_config().ok()?;
            let rate = config.sample_rate().0;
            let channels = config.channels() as usize;
            let format = config.sample_format();
            let stream_config: cpal::StreamConfig = config.into();
            Some((device, rate, channels, format, stream_config))
        });

        // The loopback queue runs at the output rate; without one the input still drives the level.
        let output_rate = output_selection.as_ref().map(|(_, rate, ..)| *rate).unwrap_or(input_rate);
        let capacity = (output_rate as f32 * (DELAY_SECS + 0.2)) as usize;
        let shared = Arc::new(Shared {
            queue: Mutex::new(VecDeque::from(vec![0.0; (output_rate as f32 * DELAY_SECS) as usize])),
            gain: AtomicU32::new((gain / 100.0).clamp(0.0, 2.0).to_bits()),
            level_db: AtomicU32::new(f32::NEG_INFINITY.to_bits()),
            clipping: AtomicBool::new(false),
            sample_rate: input_rate,
        });

        let input = build_input(
            input_format,
            &input_device,
            &input_stream_config,
            input_channels,
            input_rate,
            output_rate,
            capacity,
            shared.clone(),
        )?;
        input.play().map_err(|error| error.to_string())?;

        let output = match output_selection {
            Some((device, _, channels, format, config)) => {
                let stream = build_output(format, &device, &config, channels, shared.clone())?;
                stream.play().map_err(|error| error.to_string())?;
                Some(stream)
            }
            None => None,
        };
        Ok(Self { input, output, shared })
    }

    pub fn level_db(&self) -> f32 {
        f32::from_bits(self.shared.level_db.load(Ordering::Relaxed))
    }

    #[cfg(test)]
    pub fn sample_rate(&self) -> u32 {
        self.shared.sample_rate
    }

    #[allow(dead_code)]
    pub fn clipping(&self) -> bool {
        self.shared.clipping.load(Ordering::Relaxed)
    }

    /// React applies the output slider to the live loopback gain (`GainNode.gain`).
    pub fn set_gain(&self, gain: f32) {
        self.shared
            .gain
            .store((gain / 100.0).clamp(0.0, 2.0).to_bits(), Ordering::Relaxed);
    }
}

impl Drop for Test {
    fn drop(&mut self) {
        let _ = self.input.pause();
        if let Some(output) = &self.output {
            let _ = output.pause();
        }
    }
}

pub(super) fn pick(devices: Option<impl Iterator<Item = cpal::Device>>, name: Option<&str>) -> Option<cpal::Device> {
    let name = name.filter(|name| !name.is_empty())?;
    let devices: Vec<cpal::Device> = devices?.collect();
    let mut devices = devices;
    devices
        .iter()
        .position(|device| device.name().is_ok_and(|n| n == name))
        .or_else(|| {
            // ADM and cpal can differ in the " (device)" suffix; prefer a prefix match.
            devices
                .iter()
                .position(|device| device.name().is_ok_and(|n| !n.is_empty() && (n.starts_with(name) || name.starts_with(&n))))
        })
        .map(|index| devices.swap_remove(index))
}

fn build_input(
    format: SampleFormat,
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    channels: usize,
    input_rate: u32,
    output_rate: u32,
    capacity: usize,
    shared: Arc<Shared>,
) -> Result<cpal::Stream, String> {
    match format {
        SampleFormat::F32 => input_stream::<f32>(device, config, channels, input_rate, output_rate, capacity, shared),
        SampleFormat::I16 => input_stream::<i16>(device, config, channels, input_rate, output_rate, capacity, shared),
        SampleFormat::U16 => input_stream::<u16>(device, config, channels, input_rate, output_rate, capacity, shared),
        other => Err(format!("unsupported sample format {other:?}")),
    }
}

fn input_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    channels: usize,
    input_rate: u32,
    output_rate: u32,
    capacity: usize,
    shared: Arc<Shared>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let ratio = f64::from(output_rate) / f64::from(input_rate.max(1));
    let mut phase = 0.0f64;
    device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                let Ok(mut queue) = shared.queue.lock() else { return };
                let gain = f32::from_bits(shared.gain.load(Ordering::Relaxed));
                let mut sum = 0.0f32;
                let mut peak = 0.0f32;
                let mut count = 0usize;
                for frame in data.chunks(channels.max(1)) {
                    let mono = frame.iter().map(|sample| f32::from_sample(*sample)).sum::<f32>() / frame.len() as f32;
                    sum += mono * mono;
                    peak = peak.max(mono.abs());
                    count += 1;
                    // Nearest-sample resampling onto the output rate.
                    phase += ratio;
                    while phase >= 1.0 {
                        phase -= 1.0;
                        if queue.len() >= capacity {
                            queue.pop_front();
                        }
                        queue.push_back((mono * gain).clamp(-1.0, 1.0));
                    }
                }
                if count == 0 {
                    return;
                }
                let rms = (sum / count as f32).sqrt();
                let db = if rms > 0.0 { 20.0 * rms.log10() } else { -100.0 };
                shared.level_db.store(db.clamp(-100.0, 0.0).to_bits(), Ordering::Relaxed);
                if peak >= 0.99 {
                    shared.clipping.store(true, Ordering::Relaxed);
                }
            },
            |_| {},
            None,
        )
        .map_err(|error| error.to_string())
}

fn build_output(
    format: SampleFormat,
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    channels: usize,
    shared: Arc<Shared>,
) -> Result<cpal::Stream, String> {
    match format {
        SampleFormat::F32 => output_stream::<f32>(device, config, channels, shared),
        SampleFormat::I16 => output_stream::<i16>(device, config, channels, shared),
        SampleFormat::U16 => output_stream::<u16>(device, config, channels, shared),
        other => Err(format!("unsupported sample format {other:?}")),
    }
}

fn output_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    channels: usize,
    shared: Arc<Shared>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                let Ok(mut queue) = shared.queue.lock() else {
                    data.fill(T::from_sample(0.0f32));
                    return;
                };
                for frame in data.chunks_mut(channels.max(1)) {
                    let sample = queue.pop_front().unwrap_or(0.0);
                    for out in frame.iter_mut() {
                        *out = T::from_sample(sample);
                    }
                }
            },
            |_| {},
            None,
        )
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    /// Live audio hardware only: `cargo test -- --ignored`. Verifies cpal capture on the selected
    /// input and the delayed loopback stream (the meter is read, nothing is recorded or uploaded).
    #[test]
    #[ignore = "requires an audio device"]
    fn captures_the_default_microphone() {
        let test = super::Test::start(None, None, 0.0).expect("microphone stream");
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(test.sample_rate() >= 8_000);
        let level = test.level_db();
        assert!(level.is_finite() && (-100.0..=0.0).contains(&level));
    }
}
