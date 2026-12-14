//! Keep WebRTC's immutable I420 buffer alive through paint; Windows converts YUV on the GPU.
use livekit::webrtc::video_frame::{BoxVideoBuffer, VideoFormatType};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// One latest-frame mailbox. GPUI samples it during paint without rebuilding the room UI.
pub(super) struct VideoPlayback(Mutex<Playback>);
struct Playback {
    image: Arc<gpui::RenderImage>,
    arrived: Instant,
    interval: Duration,
}
impl VideoPlayback {
    pub fn new(image: Arc<gpui::RenderImage>) -> Self {
        Self(Mutex::new(Playback {
            image,
            arrived: Instant::now(),
            interval: Duration::from_micros(16_667),
        }))
    }
    pub fn publish(&self, image: Arc<gpui::RenderImage>) {
        let mut state = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let now = Instant::now();
        state.interval = now
            .duration_since(state.arrived)
            .clamp(Duration::from_millis(1), Duration::from_secs(1));
        state.arrived = now;
        state.image = image;
    }
}
impl gpui::ImageStream for VideoPlayback {
    fn frame(&self, _: Instant, playing: bool) -> gpui::StreamFrame {
        let state = self.0.lock().unwrap_or_else(|p| p.into_inner());
        gpui::StreamFrame {
            image: state.image.clone(),
            // Sample faster than arrival, with no 30/60 FPS ceiling. Unchanged frames do not repaint.
            repaint_after: playing
                .then_some((state.interval / 2).clamp(Duration::from_millis(1), Duration::from_millis(16))),
        }
    }
}

#[derive(Debug)]
pub(super) struct VideoImage {
    buffer: BoxVideoBuffer,
    bt709: bool,
}

impl VideoImage {
    pub fn new(buffer: BoxVideoBuffer, bt709: bool) -> Self {
        // to_i420() copies an already-I420 buffer in this SDK. Retain it instead.
        let buffer = if buffer.as_i420().is_some() {
            buffer
        } else {
            Box::new(buffer.to_i420())
        };
        Self { buffer, bt709 }
    }
}

impl gpui::PlanarImage for VideoImage {
    fn bt709(&self) -> bool { self.bt709 }

    fn dimensions(&self) -> (u32, u32) {
        (self.buffer.width(), self.buffer.height())
    }

    fn planes(&self) -> [(&[u8], u32); 3] {
        let buffer = self.buffer.as_i420().expect("VideoImage normalizes non-I420 buffers");
        let (y, u, v) = buffer.data();
        let (sy, su, sv) = buffer.strides();
        [(y, sy), (u, su), (v, sv)]
    }

    fn to_bgra(&self) -> Vec<u8> {
        let (w, h) = self.dimensions();
        let mut pixels = vec![0; w as usize * h as usize * 4];
        self.buffer
            .to_argb(VideoFormatType::ARGB, &mut pixels, w * 4, w as i32, h as i32);
        pixels
    }
}
