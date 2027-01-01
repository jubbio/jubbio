//! Explicit virtual-source selection for a single screen share. No default input fallback.
use super::{Chunks, CHANNELS, CHUNK, SAMPLE_RATE};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use serde::{Deserialize, Serialize};
use std::sync::{mpsc, OnceLock};
use std::time::Duration;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Sound {
    Off,
    System,
    Virtual { id: String, name: String },
}

impl From<bool> for Sound {
    fn from(on: bool) -> Self {
        if on {
            Self::System
        } else {
            Self::Off
        }
    }
}

impl Sound {
    pub(crate) fn enabled(&self) -> bool {
        *self != Self::Off
    }

    pub(crate) fn key(&self) -> String {
        match self {
            Self::Off => "off".into(),
            Self::System => "system".into(),
            Self::Virtual { id, .. } => format!("input:{id}"),
        }
    }

    pub(crate) fn available(&self, inputs: &[(String, String)]) -> bool {
        match self {
            Self::Off | Self::System => true,
            Self::Virtual { id, name } => {
                eligible(id, name)
                    && inputs.iter().any(|(k, n)| k == id && n == name)
                    && inputs.iter().filter(|(k, n)| n == name && eligible(k, n)).count() == 1
            }
        }
    }

    pub(crate) fn start(self, chunks: Chunks, voice_pid: u32) -> Option<Box<dyn Send>> {
        match self {
            Self::Off => None,
            Self::System => {
                let capture = if voice_pid == std::process::id() {
                    super::DesktopAudio::start(chunks)
                } else {
                    super::DesktopAudio::excluding(chunks, voice_pid)
                }?;
                Some(Box::new(capture))
            }
            device @ Self::Virtual { .. } => Some(Box::new(VirtualCapture::open(device, chunks)?)),
        }
    }
}

pub(crate) fn eligible(id: &str, name: &str) -> bool {
    static VIRTUAL: OnceLock<regex::Regex> = OnceLock::new();
    let virtual_name = VIRTUAL.get_or_init(|| regex::Regex::new(
        r"(?i)(?:\b(?:vb[- ]?audio|voicemeeter|blackhole|soundflower|loopback|stereo mix|stereo karışımı|what u hear|virtual (?:audio|cable|output)|cable (?:output|out)|monitor of|pulse monitor|wave out mix|audio hijack|ndi virtual audio)\b|\.monitor\b)"
    ).expect("virtual audio driver names"));
    !id.is_empty()
        && id.len() < 1024
        && name.len() < 512
        && !id.chars().any(char::is_control)
        && !matches!(
            id.to_ascii_lowercase().as_str(),
            "default" | "communications" | "-1" | "-2"
        )
        && virtual_name.is_match(name)
}

// The CPAL stream must be constructed and dropped on the same thread on several platforms.
struct VirtualCapture {
    stop: mpsc::Sender<()>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for VirtualCapture {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl VirtualCapture {
    fn open(device: Sound, chunks: Chunks) -> Option<Self> {
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let (stop, wait) = mpsc::channel();
        let error = stop.clone();
        let thread = std::thread::Builder::new()
            .name("screen-virtual-audio".into())
            .spawn(move || {
                let Some(stream) = open_stream(device, chunks, error) else {
                    return;
                };
                if stream.play().is_err() || ready_tx.send(()).is_err() {
                    return;
                }
                let _ = wait.recv();
                drop(stream);
            })
            .ok()?;
        if ready_rx.recv_timeout(Duration::from_secs(5)).is_err() {
            let _ = stop.send(());
            return None;
        }
        Some(Self {
            stop,
            thread: Some(thread),
        })
    }
}

fn open_stream(device: Sound, chunks: Chunks, stop: mpsc::Sender<()>) -> Option<cpal::Stream> {
    // Verify the LiveKit device id again in the publisher process, then require a
    // single exact name from CPAL. A moved, duplicated or missing source stays silent.
    let inputs = super::super::devices::enumerate().ok()?.inputs;
    if !device.available(&inputs) {
        return None;
    }
    let Sound::Virtual { name, .. } = device else {
        return None;
    };
    let mut candidates = cpal::default_host()
        .input_devices()
        .ok()?
        .filter(|source| source.name().is_ok_and(|n| n == name));
    let input = candidates.next()?;
    if candidates.next().is_some() {
        return None;
    }
    let config = input.default_input_config().ok()?;
    let format = config.sample_format();
    let config = config.config();
    match format {
        SampleFormat::F32 => capture::<f32>(&input, &config, chunks, stop),
        SampleFormat::I16 => capture::<i16>(&input, &config, chunks, stop),
        SampleFormat::U16 => capture::<u16>(&input, &config, chunks, stop),
        SampleFormat::I32 => capture::<i32>(&input, &config, chunks, stop),
        _ => None,
    }
}

fn capture<T: SizedSample>(
    input: &cpal::Device,
    config: &cpal::StreamConfig,
    chunks: Chunks,
    stop: mpsc::Sender<()>,
) -> Option<cpal::Stream>
where
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels);
    if channels == 0 {
        return None;
    }
    let mut converter = Stereo::new(config.sample_rate.0)?;
    input
        .build_input_stream(
            config,
            move |samples: &[T], _| {
                for frame in samples.chunks_exact(channels) {
                    let left = f32::from_sample(frame[0]);
                    let right = if channels == 1 {
                        left
                    } else {
                        f32::from_sample(frame[1])
                    };
                    converter.push([left, right], |block| {
                        let _ = chunks.send(block);
                    });
                }
            },
            move |_| {
                let _ = stop.send(());
            },
            None,
        )
        .ok()
}

const BLOCK: usize = CHUNK * CHANNELS as usize;

struct Stereo {
    rate: u32,
    cursor: u32,
    previous: Option<[f32; 2]>,
    pending: Vec<i16>,
}

impl Stereo {
    fn new(rate: u32) -> Option<Self> {
        (8_000..=384_000).contains(&rate).then(|| Self {
            rate,
            cursor: 0,
            previous: None,
            pending: Vec::with_capacity(BLOCK),
        })
    }

    // Retain the fractional position across callbacks. Always publish 10 ms stereo frames.
    fn push(&mut self, frame: [f32; 2], mut send: impl FnMut(Vec<i16>)) {
        let frame = frame.map(|v| if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 });
        let Some(previous) = self.previous.replace(frame) else {
            return;
        };
        while self.cursor < SAMPLE_RATE {
            let amount = self.cursor as f32 / SAMPLE_RATE as f32;
            for i in 0..2 {
                let value = previous[i] + (frame[i] - previous[i]) * amount;
                self.pending.push((value * 32767.0).round() as i16);
            }
            self.cursor += self.rate;
            if self.pending.len() == BLOCK {
                send(std::mem::replace(&mut self.pending, Vec::with_capacity(BLOCK)));
            }
        }
        self.cursor -= SAMPLE_RATE;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_identified_unique_virtual_inputs_are_selectable() {
        let chosen = Sound::Virtual {
            id: "cable-1".into(),
            name: "CABLE Output (VB-Audio Virtual Cable)".into(),
        };
        assert!(chosen.available(&[("cable-1".into(), "CABLE Output (VB-Audio Virtual Cable)".into())]));
        assert!(!chosen.available(&[("cable-1".into(), "Microphone".into())]));
        assert!(!chosen.available(&[]));
        assert!(!chosen.available(&[
            ("cable-1".into(), "CABLE Output (VB-Audio Virtual Cable)".into()),
            ("cable-2".into(), "CABLE Output (VB-Audio Virtual Cable)".into()),
        ]));
        assert!(!eligible("default", "Stereo Mix"));
        assert!(!eligible("communications", "VB-Audio"));
        assert!(!eligible("123", "Built-in Microphone"));
        for name in [
            "Stereo Karışımı",
            "BlackHole 2ch",
            "alsa.monitor",
            "Loopback Audio",
            "VoiceMeeter Output",
        ] {
            assert!(eligible("123", name), "{name}");
        }
        let wire = serde_json::to_vec(&chosen).unwrap();
        assert!(serde_json::from_slice::<Sound>(&wire).unwrap() == chosen);
        assert!(!Sound::from(false).enabled());
    }

    #[test]
    fn source_rate_and_channel_separation_survive_packet_boundaries() {
        for rate in [16_000, 44_100, 48_000, 96_000] {
            let mut converter = Stereo::new(rate).unwrap();
            let mut count = 0;
            for _ in 0..=rate {
                converter.push([0.5, -0.25], |samples| {
                    assert_eq!(samples.len(), 960);
                    assert!(samples.chunks_exact(2).all(|p| p == [16384, -8192]));
                    count += 1;
                });
            }
            assert_eq!(count, 100);
            assert!(converter.pending.is_empty());
        }
        assert!(Stereo::new(0).is_none());
    }

    #[test]
    fn invalid_samples_are_silenced_and_extremes_are_bounded() {
        let mut converter = Stereo::new(48_000).unwrap();
        converter.push([f32::NAN, f32::INFINITY], |_| unreachable!());
        converter.push([-2.0, 2.0], |_| unreachable!());
        converter.push([0.0, 0.0], |_| unreachable!());
        assert_eq!(&converter.pending, &[0, 0, -32767, 32767]);
    }
}
