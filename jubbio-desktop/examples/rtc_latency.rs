//! Synthetic peer for the local, two-process RTC latency measurement.
#[path = "../src/voice/capture/quality.rs"]
mod quality;
use futures_util::StreamExt;
use livekit::{
    options::{TrackPublishOptions, VideoEncoding},
    prelude::*,
    webrtc::{
        audio_frame::AudioFrame,
        audio_source::{native::NativeAudioSource, AudioSourceOptions, RtcAudioSource},
        audio_stream::native::NativeAudioStream,
        video_frame::{I420Buffer, VideoBuffer, VideoFrame, VideoRotation},
        video_source::{native::NativeVideoSource, RtcVideoSource, VideoResolution},
        video_stream::native::NativeVideoStream,
    },
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn millis() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs_f64() * 1000.0
}
fn event(direction: &str, id: usize, at: f64) {
    println!("MARK {direction} {id} {at:.3}");
}

#[tokio::main]
async fn main() {
    let kind = std::env::var("RTC_KIND").unwrap();
    let start: f64 = std::env::var("RTC_START").unwrap().parse().unwrap();
    let switch = std::env::var_os("RTC_SWITCH").is_some();
    let (room, mut events) = Room::connect(
        "ws://127.0.0.1:17880",
        &std::env::var("RTC_TOKEN").unwrap(),
        RoomOptions::default(),
    )
    .await
    .unwrap();
    tokio::spawn(async move {
        while let Some(e) = events.recv().await {
            if let RoomEvent::TrackSubscribed { track, publication, .. } = e {
                tokio::spawn(async move {
                    match track {
                        RemoteTrack::Audio(track) => {
                            let mut frames = NativeAudioStream::new(track.rtc_track(), 48000, 1);
                            let mut last = None;
                            let mut candidate = None;
                            while let Some(frame) = frames.next().await {
                                let now = millis();
                                let data = frame.data.as_ref();
                                if data.len() != 480
                                    || data.iter().map(|v| i32::from(*v).abs()).max().unwrap_or(0) < 500
                                {
                                    continue;
                                }
                                let crossings = data.windows(2).filter(|p| p[0] <= 0 && p[1] > 0).count();
                                // Only accept complete marker windows. Adjacent tags differ by 200 Hz.
                                if crossings < 6 || crossings % 2 != 0 {
                                    candidate = None;
                                    continue;
                                }
                                let id = (crossings - 6) / 2;
                                if let Some((tag, first)) = candidate {
                                    if tag == id && last != Some(id) {
                                        event("rx", id, first);
                                        last = Some(id);
                                    }
                                }
                                candidate = Some((id, now));
                            }
                        }
                        RemoteTrack::Video(track) => {
                            let mut frames = NativeVideoStream::new(track.rtc_track());
                            let mut last = None;
                            let mut dimensions = (0, 0);
                            while let Some(frame) = frames.next().await {
                                let now = millis();
                                let b = frame.buffer.to_i420();
                                let (y, _, _) = b.data();
                                let (stride, _, _) = b.strides();
                                let (w, h) = (b.width() as usize, b.height() as usize);
                                if dimensions != (w, h) {
                                    println!("SIZE {} {w} {h}", publication.sid());
                                    dimensions = (w, h);
                                }
                                let mut id = 0;
                                let mut valid = true;
                                for bit in 0..12 {
                                    let x = (2 * bit + 1) * w / 24;
                                    let top = y[(h / 4) * stride as usize + x] > 128;
                                    let bottom = y[(3 * h / 4) * stride as usize + x] > 128;
                                    valid &= top != bottom;
                                    if top {
                                        id |= 1 << bit;
                                    }
                                }
                                if valid && last != Some(id) {
                                    event("rx", id, now);
                                    last = Some(id);
                                }
                            }
                        }
                    }
                });
            }
        }
    });
    let audio = kind == "audio";
    let screen = kind == "screen";
    let hd = std::env::var_os("RTC_HD").is_some();
    let (width, height) = if hd { (1280, 720) } else { (640, 360) };
    let audio_src = NativeAudioSource::new(AudioSourceOptions::default(), 48000, 1, 10);
    let video_src = NativeVideoSource::new(VideoResolution { width, height }, screen);
    let (track, opts) = if audio {
        (
            LocalTrack::Audio(LocalAudioTrack::create_audio_track(
                "microphone",
                RtcAudioSource::Native(audio_src.clone()),
            )),
            TrackPublishOptions {
                source: TrackSource::Microphone,
                audio_encoding: Some(livekit::options::audio::MUSIC_HIGH_QUALITY.encoding),
                dtx: false,
                red: true,
                ..Default::default()
            },
        )
    } else {
        use livekit::webrtc::{
            peer_connection_factory::PeerConnectionFactory, rtp_sender::VideoEncoderBackend as Backend,
            video_codec::VideoCodec,
        };
        let hardware = hd
            && Backend::list_available()
                .into_iter()
                .any(|backend| backend == Backend::Hardware)
            && PeerConnectionFactory::default()
                .video_encoder_codecs(Backend::Hardware)
                .contains(&VideoCodec::H264);
        let codec = if hardware {
            livekit::options::VideoCodec::H264
        } else {
            livekit::options::VideoCodec::VP8
        };
        println!("VIDEO {width}x{height} {codec:?} hardware={hardware}");
        (
            LocalTrack::Video(LocalVideoTrack::create_video_track(
                &kind,
                RtcVideoSource::Native(video_src.clone()),
            )),
            TrackPublishOptions {
                source: if screen {
                    TrackSource::Screenshare
                } else {
                    TrackSource::Camera
                },
                video_codec: codec,
                video_encoder: if hardware { Backend::Hardware } else { Backend::Software },
                video_encoding: Some(VideoEncoding {
                    max_bitrate: if hd { 2_500_000 } else { 1_200_000 },
                    max_framerate: 30.,
                }),
                simulcast: false,
                ..Default::default()
            },
        )
    };
    let video_track = match &track {
        LocalTrack::Video(t) => Some(t.clone()),
        _ => None,
    };
    let full = quality::VideoLimits::new(width.into(), height.into(), 30, if hd { 2500 } else { 1200 });
    let output = quality::OutputQuality::new(full);
    let mut was_reduced = false;
    room.local_participant().publish_track(track, opts).await.unwrap();
    let mut timer = tokio::time::interval(Duration::from_secs_f64(if audio { 0.01 } else { 1. / 30. }));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut previous = None;
    loop {
        timer.tick().await;
        let elapsed = millis() - start;
        if elapsed >= 16_000. {
            break;
        }
        if audio {
            let id = (elapsed.max(0.) / 500.) as usize;
            let active = elapsed >= 0. && elapsed % 500. < 180.;
            let hz = if active { 600. + 200. * id as f64 } else { 200. };
            let mut f = AudioFrame::new(48000, 1, 480);
            for (i, v) in f.data.to_mut().iter_mut().enumerate() {
                *v = (7000. * (std::f64::consts::TAU * hz * i as f64 / 48000. + 0.3).sin()) as i16;
            }
            if active && previous != Some(id) {
                event("tx", id, millis());
                previous = Some(id);
            }
            audio_src.capture_frame(&f).await.unwrap();
        } else {
            let id = if elapsed < 0. { 4095 } else { (elapsed * 0.03) as usize };
            if previous == Some(id) && id != 4095 {
                continue;
            }
            let reduced = switch && (5000.0..10000.0).contains(&elapsed);
            if reduced != was_reduced {
                let limits = if reduced {
                    quality::VideoLimits {
                        width: width / 2,
                        height: height / 2,
                        fps: 15,
                        bitrate: full.bitrate / 3,
                    }
                } else {
                    full
                };
                output.change(video_track.as_ref().unwrap(), limits).unwrap();
                was_reduced = reduced;
            }
            let Some(limits) = output.next_frame(30) else { continue };
            let (w, h) = limits.fit(width, height);
            let (width, height) = (w as usize, h as usize);
            let mut b = I420Buffer::new(width as u32, height as u32);
            let (stride, _, _) = b.strides();
            let (y, u, v) = b.data_mut();
            u.fill(128);
            v.fill(128);
            for row in 0..height {
                for bit in 0..12 {
                    let on = ((id >> bit) & 1 != 0) ^ (row >= height / 2);
                    y[row * stride as usize + bit * width / 12..row * stride as usize + (bit + 1) * width / 12]
                        .fill(if on { 225 } else { 25 });
                }
            }
            let at = millis();
            if id != 4095 {
                event("tx", id, at);
            }
            video_src.capture_frame(&VideoFrame {
                rotation: VideoRotation::VideoRotation0,
                timestamp_us: (at * 1000.) as i64,
                frame_metadata: None,
                buffer: b,
            });
            previous = Some(id);
        }
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    room.close().await.unwrap();
}
