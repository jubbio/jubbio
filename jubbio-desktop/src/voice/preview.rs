//! Thumbnails follow the explicit preview preference, independently of frame encryption.
use futures_util::StreamExt;
use livekit::webrtc::{
    video_frame::{native::VideoFrameBufferExt, VideoFormatType},
    video_stream::native::NativeVideoStream,
    video_track::RtcVideoTrack,
};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

pub struct Preview {
    stop: Arc<AtomicBool>,
    task: tokio::task::JoinHandle<()>,
    session: crate::C,
    guild: String,
    channel: String,
    sid: String,
}
impl Preview {
    pub fn start(track: RtcVideoTrack, session: crate::C, guild: String, channel: String, sid: String) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let (cancel, request_session, request_guild, request_channel, request_sid) = (
            stop.clone(),
            session.clone(),
            guild.clone(),
            channel.clone(),
            sid.clone(),
        );
        let task = tokio::spawn(async move {
            let mut frames = NativeVideoStream::new(track);
            // NativeVideoStream keeps only the latest frame. Drain between thumbnail uploads;
            // a slow upload cannot accumulate full-resolution video in memory.
            let mut last: Option<std::time::Instant> = None;
            loop {
                let Some(frame) = frames.next().await else { break };
                if cancel.load(Ordering::Acquire) {
                    break;
                }
                if last.is_some_and(|at| at.elapsed() < Duration::from_secs(10)) {
                    continue;
                }
                last = Some(std::time::Instant::now());
                let (session, guild, channel, sid, stopped) = (
                    request_session.clone(),
                    request_guild.clone(),
                    request_channel.clone(),
                    request_sid.clone(),
                    cancel.clone(),
                );
                let _ = tokio::task::spawn_blocking(move || {
                    if stopped.load(Ordering::Acquire) {
                        return;
                    }
                    let mut buffer = frame.buffer.to_i420();
                    use livekit::webrtc::video_frame::VideoBuffer;
                    let (w, h) = (buffer.width(), buffer.height());
                    if w == 0 || h == 0 {
                        return;
                    }
                    let fit = super::capture::VideoLimits::new(320, 180, 1, 100);
                    let (w, h) = fit.fit(w, h);
                    let buffer = buffer.scale(w as i32, h as i32);
                    let mut rgba = vec![0; (w * h * 4) as usize];
                    buffer.to_argb(VideoFormatType::ABGR, &mut rgba, w * 4, w as i32, h as i32);
                    let Some(image) = image::RgbaImage::from_raw(w, h, rgba) else {
                        return;
                    };
                    let rgb = image::DynamicImage::ImageRgba8(image).to_rgb8();
                    let mut thumbnail = image::RgbImage::new(320, 180);
                    image::imageops::overlay(&mut thumbnail, &rgb, ((320 - w) / 2) as i64, ((180 - h) / 2) as i64);
                    let mut jpeg = Vec::new();
                    if image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 60)
                        .encode_image(&thumbnail)
                        .is_err()
                        || jpeg.len() > 48 * 1024
                    {
                        return;
                    }
                    if stopped.load(Ordering::Acquire) { return; }
                    let Ok(api) = crate::app_api::AppApi::for_session(session, 0) else {
                        return;
                    };
                    let upload = crate::rest::Upload::new("preview.jpg", "image/jpeg", jpeg);
                    let _ = crate::rest::stream_preview::upload(&api, &guild, &channel, &sid, &upload);
                    // A request already in flight when disabled must not leave a late thumbnail behind.
                    if stopped.load(Ordering::Acquire) {
                        let _ = crate::rest::stream_preview::remove(&api, &guild, &channel, &sid);
                    }
                })
                .await;
            }
        });
        Self {
            stop,
            task,
            session,
            guild,
            channel,
            sid,
        }
    }
}
impl Drop for Preview {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.task.abort();
        let (session, guild, channel, sid) = (
            self.session.clone(),
            self.guild.clone(),
            self.channel.clone(),
            self.sid.clone(),
        );
        tokio::task::spawn_blocking(move || {
            if let Ok(api) = crate::app_api::AppApi::for_session(session, 0) {
                let _ = crate::rest::stream_preview::remove(&api, &guild, &channel, &sid);
            }
        });
    }
}
