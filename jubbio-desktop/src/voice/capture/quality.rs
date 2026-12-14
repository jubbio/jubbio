#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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
        self.change_with(limits, || {
            track.set_encoding_limits(u64::from(limits.bitrate) * 1000, f64::from(limits.fps))
                .map_err(|e| e.to_string())
        })
    }

    fn change_with(&self, limits: VideoLimits, mut update_sender: impl FnMut() -> Result<(), String>) -> Result<(), String> {
        let previous = self.0.lock().unwrap().0;
        if previous == limits { return Ok(()); }
        // Resolution is applied by the capture worker. Only touch the sender
        // for changes to the two fields its set_encoding_limits API controls.
        if (previous.bitrate, previous.fps) != (limits.bitrate, limits.fps) {
            if let Err(error) = update_sender() {
                // Concurrent layer updates can invalidate the WebRTC parameter
                // transaction. The SDK fetches fresh parameters on each call.
                if !error.contains("getParameters()") && !error.contains("transactionId") {
                    return Err(error);
                }
                update_sender()?;
            }
        }
        *self.0.lock().unwrap() = (limits, std::time::Instant::now());
        Ok(())
    }

    pub fn fps(&self) -> u32 { self.0.lock().unwrap().0.fps }

    #[cfg(windows)]
    pub fn current(&self) -> VideoLimits { self.0.lock().unwrap().0 }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_or_size_only_updates_leave_the_sender_alone() {
        let initial = VideoLimits::default();
        let output = OutputQuality::new(initial);
        output.change_with(initial, || panic!("already configured")).unwrap();
        let smaller = VideoLimits { width: 640, height: 360, ..initial };
        output.change_with(smaller, || panic!("size-only change")).unwrap();
        assert_eq!(output.0.lock().unwrap().0, smaller);
    }

    #[test]
    fn stale_sender_transaction_is_refreshed_once_without_masking_failures() {
        let initial = VideoLimits::default();
        let output = OutputQuality::new(initial);
        let next = VideoLimits { fps: 60, ..initial };
        let mut calls = 0;
        output.change_with(next, || {
            calls += 1;
            if calls == 1 { Err("InvalidState: getParameters() has never been called".into()) } else { Ok(()) }
        }).unwrap();
        assert_eq!(calls, 2);
        for (message, expected) in [("transactionId mismatch", 2), ("no video sender", 1)] {
            let mut attempts = 0;
            let failure = output.change_with(initial, || {
                attempts += 1;
                Err(message.to_owned())
            });
            assert_eq!(failure.unwrap_err(), message);
            assert_eq!(attempts, expected);
            assert_eq!(output.0.lock().unwrap().0, next);
        }
    }
}
