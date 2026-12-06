#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoLimits {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate: u32,
}
impl Default for VideoLimits {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 720,
            fps: 30,
            bitrate: 2500,
        }
    }
}
impl VideoLimits {
    pub fn new(w: i64, h: i64, fps: i64, bitrate: i64) -> Self {
        let d = Self::default();
        Self {
            width: if w > 0 { w.clamp(2, 3840) as u32 } else { d.width },
            height: if h > 0 { h.clamp(2, 2160) as u32 } else { d.height },
            fps: if fps > 0 { fps.clamp(1, 60) as u32 } else { d.fps },
            bitrate: if bitrate > 0 {
                bitrate.clamp(64, 20000) as u32
            } else {
                d.bitrate
            },
        }
    }
    pub fn fit(&self, w: u32, h: u32) -> (u32, u32) {
        let scale = (self.width as f64 / w.max(1) as f64)
            .min(self.height as f64 / h.max(1) as f64)
            .min(1.0);
        (
            ((w as f64 * scale) as u32 / 2 * 2).max(2),
            ((h as f64 * scale) as u32 / 2 * 2).max(2),
        )
    }
}

pub struct OutputQuality(std::sync::Mutex<(VideoLimits, std::time::Instant)>);

impl OutputQuality {
    pub fn new(limits: VideoLimits) -> Self {
        Self(std::sync::Mutex::new((limits, std::time::Instant::now())))
    }

    pub fn change(&self, track: &livekit::prelude::LocalVideoTrack, limits: VideoLimits) -> Result<(), String> {
        track
            .set_encoding_limits(u64::from(limits.bitrate) * 1000, f64::from(limits.fps))
            .map_err(|e| e.to_string())?;
        *self.0.lock().unwrap() = (limits, std::time::Instant::now());
        Ok(())
    }

    pub fn fps(&self) -> u32 { self.0.lock().unwrap().0.fps }

    pub fn next_frame(&self, input_fps: u32) -> Option<VideoLimits> {
        let mut state = self.0.lock().unwrap();
        let (limits, next) = &mut *state;
        if limits.fps < input_fps {
            let now = std::time::Instant::now();
            if now < *next {
                return None;
            }
            let period = std::time::Duration::from_secs_f64(1.0 / f64::from(limits.fps));
            *next += period;
            if *next <= now {
                *next = now + period;
            }
        }
        Some(*limits)
    }
}
