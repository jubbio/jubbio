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

use std::any::Any;

use crate::impl_thread_safety;

#[cxx::bridge(namespace = "livekit_ffi")]
pub mod ffi {
    extern "C++" {
        include!("livekit/webrtc.h");
        include!("livekit/rtp_parameters.h");
        include!("livekit/media_stream.h");

        type MediaType = crate::webrtc::ffi::MediaType;
        type VideoEncoderBackend = crate::webrtc::ffi::VideoEncoderBackend;
        type RtpEncodingParameters = crate::rtp_parameters::ffi::RtpEncodingParameters;
        type RtpParameters = crate::rtp_parameters::ffi::RtpParameters;
        type MediaStreamTrack = crate::media_stream::ffi::MediaStreamTrack;
    }

    unsafe extern "C++" {
        include!("livekit/rtp_sender.h");

        type RtpSender;

        fn set_track(self: &RtpSender, track: SharedPtr<MediaStreamTrack>) -> bool;
        fn track(self: &RtpSender) -> SharedPtr<MediaStreamTrack>;
        fn get_stats(
            self: &RtpSender,
            ctx: Box<SenderContext>,
            on_stats: fn(ctx: Box<SenderContext>, json: String),
        );
        fn ssrc(self: &RtpSender) -> u32;
        fn media_type(self: &RtpSender) -> MediaType;
        fn id(self: &RtpSender) -> String;
        fn stream_ids(self: &RtpSender) -> Vec<String>;
        fn set_streams(self: &RtpSender, stream_ids: &Vec<String>);
        fn init_send_encodings(self: &RtpSender) -> Vec<RtpEncodingParameters>;
        fn get_parameters(self: &RtpSender) -> RtpParameters;
        #[rust_name = "set_native_parameters"]
        fn set_parameters(self: &RtpSender, parameters: RtpParameters) -> Result<()>;
        fn set_video_encoder_backend(self: &RtpSender, backend: VideoEncoderBackend);

        fn _shared_rtp_sender() -> SharedPtr<RtpSender>;
    }

    extern "Rust" {
        type SenderContext;
    }
}

#[repr(transparent)]
pub struct SenderContext(pub Box<dyn Any + Send>);

impl_thread_safety!(ffi::RtpSender, Send + Sync);

// libwebrtc 0.4 drops min_bitrate_bps when converting Rust parameters. Bind
// the missing value to one synchronous video SetParameters transaction. No
// sender handles are retained and other threads have no access to this slot.
thread_local! {
    static VIDEO_MIN_BPS: std::cell::Cell<Option<i32>> = const { std::cell::Cell::new(None) };
}

/// Run one synchronous, single-encoding video parameter update. A zero floor
/// returns bitrate allocation to WebRTC. Never hold this scope across an await.
pub fn with_video_min_bitrate<T>(bps: u32, update: impl FnOnce() -> T) -> T {
    struct Restore(Option<i32>);
    impl Drop for Restore {
        fn drop(&mut self) {
            VIDEO_MIN_BPS.set(self.0);
        }
    }
    let _restore = Restore(VIDEO_MIN_BPS.replace(Some(bps.min(i32::MAX as u32) as i32)));
    update()
}

impl ffi::RtpSender {
    pub fn set_parameters(
        &self,
        mut parameters: crate::rtp_parameters::ffi::RtpParameters,
    ) -> Result<(), cxx::Exception> {
        if let Some(floor) = VIDEO_MIN_BPS.get() {
            if let [encoding] = parameters.encodings.as_mut_slice() {
                if encoding.has_max_framerate && encoding.has_max_bitrate_bps
                    && self.media_type() == crate::webrtc::ffi::MediaType::Video
                {
                    VIDEO_MIN_BPS.set(None);
                    encoding.min_bitrate_bps = floor.min(encoding.max_bitrate_bps).max(0);
                    encoding.has_min_bitrate_bps = encoding.min_bitrate_bps > 0;
                }
            }
        }
        self.set_native_parameters(parameters)
    }
}
