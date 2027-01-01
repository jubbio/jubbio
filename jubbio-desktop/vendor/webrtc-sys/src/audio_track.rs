// Copyright 2025 LiveKit, Inc.
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

#[path = "voice_activity_gate.rs"]
mod voice_activity_gate;
#[path = "voice_levels.rs"]
pub mod microphone_levels;

use cxx::type_id;
use cxx::ExternType;
use std::any::Any;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

use crate::impl_thread_safety;

#[cxx::bridge(namespace = "livekit_ffi")]
pub mod ffi {

    pub struct AudioSourceOptions {
        pub echo_cancellation: bool,
        pub noise_suppression: bool,
        pub auto_gain_control: bool,
    }

    #[derive(Clone, Copy, Default)]
    pub struct MicrophoneNoiseStats {
        pub processed: u64,
        pub unsupported: u64,
        pub input_energy: u64,
        pub output_energy: u64,
    }

    extern "C++" {
        include!("livekit/media_stream_track.h");

        type MediaStreamTrack = crate::media_stream_track::ffi::MediaStreamTrack;
        type CompleteCallback = crate::audio_track::CompleteCallback;
    }

    unsafe extern "C++" {
        include!("livekit/audio_track.h");

        type AudioTrack;
        type NativeAudioSink;
        type AudioTrackSource;

        fn set_audio_track_volume(track_id: String, volume: f64) -> bool;
        fn configure_native_microphone(gain_percent: u32, denoise: bool);
        fn add_sink(self: &AudioTrack, sink: &SharedPtr<NativeAudioSink>);
        fn remove_sink(self: &AudioTrack, sink: &SharedPtr<NativeAudioSink>);
        fn new_native_audio_sink(
            observer: Box<AudioSinkWrapper>,
            sample_rate: i32,
            num_channels: i32,
        ) -> SharedPtr<NativeAudioSink>;

        unsafe fn capture_frame(
            self: &AudioTrackSource,
            data: &[i16],
            sample_rate: u32,
            nb_channels: u32,
            nb_frames: usize,
            userdata: *const SourceContext,
            on_complete: CompleteCallback,
        ) -> bool;
        fn clear_buffer(self: &AudioTrackSource);
        fn audio_options(self: &AudioTrackSource) -> AudioSourceOptions;
        fn set_audio_options(self: &AudioTrackSource, options: &AudioSourceOptions);

        fn new_audio_track_source(
            options: AudioSourceOptions,
            sample_rate: i32,
            num_channels: i32,
            queue_size_ms: i32,
        ) -> SharedPtr<AudioTrackSource>;

        fn audio_to_media(track: SharedPtr<AudioTrack>) -> SharedPtr<MediaStreamTrack>;
        unsafe fn media_to_audio(track: SharedPtr<MediaStreamTrack>) -> SharedPtr<AudioTrack>;
        fn _shared_audio_track() -> SharedPtr<AudioTrack>;
        fn _shared_audio_track_source() -> SharedPtr<AudioTrackSource>;
    }

    extern "Rust" {
        type AudioSinkWrapper;
        type SourceContext;
        type MicrophoneDenoiser;
        fn new_microphone_denoiser() -> Box<MicrophoneDenoiser>;
        fn process_microphone_frame(self: &mut MicrophoneDenoiser, pcm: &mut [i16]);
        fn note_unsupported_microphone_frame();
        fn process_microphone_activity(self: &mut MicrophoneDenoiser, pcm: &mut [i16], gain: u32);

        fn on_data(
            self: &AudioSinkWrapper,
            data: &[i16],
            sample_rate: i32,
            nb_channels: usize,
            nb_frames: usize,
        );
    }
}

static MEASURE_MICROPHONE_NOISE: AtomicBool = AtomicBool::new(false);
static RNNOISE_PROCESSED: AtomicU64 = AtomicU64::new(0);
static RNNOISE_UNSUPPORTED: AtomicU64 = AtomicU64::new(0);
static RNNOISE_INPUT_ENERGY: AtomicU64 = AtomicU64::new(0);
static RNNOISE_OUTPUT_ENERGY: AtomicU64 = AtomicU64::new(0);

pub fn enable_microphone_noise_measurement() {
    MEASURE_MICROPHONE_NOISE.store(true, Relaxed);
}

pub fn microphone_noise_stats() -> ffi::MicrophoneNoiseStats {
    ffi::MicrophoneNoiseStats {
        processed: RNNOISE_PROCESSED.load(Relaxed),
        unsupported: RNNOISE_UNSUPPORTED.load(Relaxed),
        input_energy: RNNOISE_INPUT_ENERGY.load(Relaxed),
        output_energy: RNNOISE_OUTPUT_ENERGY.load(Relaxed),
    }
}

fn note_unsupported_microphone_frame() {
    if MEASURE_MICROPHONE_NOISE.load(Relaxed) {
        RNNOISE_UNSUPPORTED.fetch_add(1, Relaxed);
    }
}

struct MicrophoneDenoiser {
    gate: voice_activity_gate::VoiceActivityGate,
    /// Level of the block entering suppression, until its processing finishes.
    input_level: Option<u16>,
    state: Box<nnnoiseless::DenoiseState<'static>>,
}

fn new_microphone_denoiser() -> Box<MicrophoneDenoiser> {
    Box::new(MicrophoneDenoiser {
        gate: voice_activity_gate::VoiceActivityGate::new(),
        input_level: None,
        state: nnnoiseless::DenoiseState::new(),
    })
}

// One coherent settings snapshot for the capture thread; no locks or per-frame allocations.
static MICROPHONE_ACTIVITY: AtomicU64 = AtomicU64::new(0);
pub fn configure_microphone_activity(enabled: bool, threshold: f32, auto_gain: bool) {
    MICROPHONE_ACTIVITY.store(u64::from(threshold.to_bits()) | ((enabled as u64) << 32) | ((auto_gain as u64) << 33), Relaxed);
}
impl MicrophoneDenoiser {
    fn process_microphone_activity(&mut self, pcm: &mut [i16], gain: u32) {
        let config = MICROPHONE_ACTIVITY.load(Relaxed);
        let input = self.input_level.take().or_else(|| microphone_levels::before(pcm));
        self.gate.apply_input_gain(pcm, gain);
        self.gate.process(pcm, config & (1 << 32) != 0, f32::from_bits(config as u32));
        self.gate.auto_level(pcm, config & (1 << 33) != 0);
        if let Some(input) = input {
            microphone_levels::after(input, pcm);
        }
    }
    fn process_microphone_frame(&mut self, pcm: &mut [i16]) {
        let Ok(pcm) = <&mut [i16; nnnoiseless::DenoiseState::FRAME_SIZE]>::try_from(pcm) else {
            return;
        };
        let input = pcm.map(f32::from);
        self.input_level = microphone_levels::before(pcm);
        let mut output = [0.0; nnnoiseless::DenoiseState::FRAME_SIZE];
        self.state.process_frame(&mut output, &input);
        for (sample, filtered) in pcm.iter_mut().zip(output) {
            *sample = filtered as i16;
        }
        if MEASURE_MICROPHONE_NOISE.load(Relaxed) {
            let input_energy = input.into_iter().map(|sample| (sample * sample) as u64).sum();
            let output_energy = pcm.iter().map(|&sample| {
                let sample = i64::from(sample);
                (sample * sample) as u64
            }).sum();
            RNNOISE_INPUT_ENERGY.fetch_add(input_energy, Relaxed);
            RNNOISE_OUTPUT_ENERGY.fetch_add(output_energy, Relaxed);
            RNNOISE_PROCESSED.fetch_add(1, Relaxed);
        }
    }
}

impl_thread_safety!(ffi::AudioTrack, Send + Sync);
impl_thread_safety!(ffi::NativeAudioSink, Send + Sync);
impl_thread_safety!(ffi::AudioTrackSource, Send + Sync);

#[repr(transparent)]
pub struct SourceContext(pub Box<dyn Any + Send>);

#[repr(transparent)]
pub struct CompleteCallback(pub extern "C" fn(ctx: *const SourceContext));

unsafe impl ExternType for CompleteCallback {
    type Id = type_id!("livekit_ffi::CompleteCallback");
    type Kind = cxx::kind::Trivial;
}

pub trait AudioSink: Send {
    fn on_data(&self, data: &[i16], sample_rate: i32, nb_channels: usize, nb_frames: usize);
}

pub struct AudioSinkWrapper {
    observer: Arc<dyn AudioSink>,
}

impl AudioSinkWrapper {
    pub fn new(observer: Arc<dyn AudioSink>) -> Self {
        Self { observer }
    }

    fn on_data(&self, data: &[i16], sample_rate: i32, nb_channels: usize, nb_frames: usize) {
        self.observer.on_data(data, sample_rate, nb_channels, nb_frames);
    }
}
