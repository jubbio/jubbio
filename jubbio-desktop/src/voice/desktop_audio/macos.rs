//! macOS 13+: ScreenCaptureKit's system-audio capture with `excludesCurrentProcessAudio`, which leaves this app out. The
//! system asks for the Screen Recording permission the first time.
use super::{Chunks, CHANNELS, CHUNK, SAMPLE_RATE};
use screencapturekit::prelude::*;
use std::sync::Mutex;

struct Output {
    chunks: Chunks,
    pending: Mutex<Vec<i16>>,
}

impl SCStreamOutputTrait for Output {
    fn did_output_sample_buffer(&self, sample: CMSampleBuffer, output_type: SCStreamOutputType) {
        if !matches!(output_type, SCStreamOutputType::Audio) {
            return;
        }
        let Ok(list) = sample.audio_buffer_list() else { return };
        // ScreenCaptureKit delivers 32-bit float: one buffer per channel (planar) or one interleaved buffer
        let buffers: Vec<Vec<f32>> = (&list)
            .into_iter()
            .map(|buffer| buffer.data().chunks_exact(4).map(|bytes| f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])).collect())
            .collect();
        let channels = CHANNELS as usize;
        let interleaved: Vec<f32> = if buffers.len() >= channels {
            // planar: left, right, …
            let frames = buffers.iter().take(channels).map(Vec::len).min().unwrap_or(0);
            (0..frames).flat_map(|frame| (0..channels).map(move |channel| (frame, channel))).map(|(frame, channel)| buffers[channel][frame]).collect()
        } else if let Some(only) = buffers.first() {
            only.clone()
        } else {
            return;
        };
        let mut pending = self.pending.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        pending.extend(interleaved.iter().map(|sample| (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16));
        while pending.len() >= CHUNK * channels {
            let rest = pending.split_off(CHUNK * channels);
            let chunk = std::mem::replace(&mut *pending, rest);
            if self.chunks.send(chunk).is_err() {
                return;
            }
        }
    }
}

/// A running capture; dropping it stops the stream.
pub struct DesktopAudio {
    stream: SCStream,
}

impl Drop for DesktopAudio {
    fn drop(&mut self) {
        let _ = self.stream.stop_capture();
    }
}

impl DesktopAudio {
    /// `None` without the permission, on a macOS before 13, or when the system refuses.
    pub fn start(chunks: Chunks) -> Option<Self> {
        Self::excluding(chunks, std::process::id())
    }

    pub(crate) fn excluding(chunks: Chunks, voice_pid: u32) -> Option<Self> {
        let content = SCShareableContent::get().ok()?;
        let display = content.displays().into_iter().next()?;
        let filter = SCContentFilter::create().with_display(&display);
        let filter = if voice_pid == std::process::id() {
            filter.with_excluding_windows(&[]).build().ok()?
        } else {
            // excludesCurrentProcessAudio covers the helper, not playback in
            // the call process. Do not publish an unfiltered mix on failure.
            let voice = content.applications().into_iter()
                .find(|app| u32::try_from(app.process_id()).ok() == Some(voice_pid))?;
            filter.with_excluding_applications(&[&voice], &[]).build().ok()?
        };
        // the picture is never asked for: a 2×2 stream keeps the unused video path as small as it can be
        let config = SCStreamConfiguration::new()
            .with_width(2)
            .with_height(2)
            .with_captures_audio(true)
            .with_excludes_current_process_audio(true)
            .with_sample_rate(SAMPLE_RATE as i32)
            .with_channel_count(CHANNELS as i32);
        let mut stream = SCStream::new(&filter, &config).ok()?;
        stream.add_output_handler(Output { chunks, pending: Mutex::new(Vec::new()) }, SCStreamOutputType::Audio).ok()?;
        stream.start_capture().ok()?;
        Some(Self { stream })
    }
}
