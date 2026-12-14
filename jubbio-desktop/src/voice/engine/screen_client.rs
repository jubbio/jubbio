//! Screen-only LiveKit participant. The main connection keeps the microphone,
//! viewer messages, and subscriptions. There is no second audio device.
use super::*;

pub(super) fn owner(identity: &str) -> &str {
    if let Some((id, sid)) = identity.strip_prefix("screen:").and_then(|s| s.split_once(':')) {
        if !id.starts_with('0')
            && !id.is_empty()
            && id.bytes().all(|c| c.is_ascii_digit())
            && sid.starts_with("PA_")
            && sid.len() > 3
            && !sid.contains([':', '|'])
        {
            return id;
        }
    }
    identity
}

pub(super) struct Publisher {
    pub room: Arc<Room>,
    events: tokio::task::JoinHandle<()>,

    closed: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Ticket {
    pub url: String,
    pub token: String,
    pub room: String,
    pub identity: String,
}

impl Ticket {
    pub async fn open(parent: &Room, config: &Config) -> Result<Option<Self>, capture::StartError> {
        if config.encrypted
            || config.guild.parse::<u64>().is_err()
            || config.channel.parse::<u64>().is_err()
            || std::env::var_os("JUBBIO_SINGLE_PUBLISHER").is_some()
        {
            return Ok(None);
        }
        let sid = parent.local_participant().sid().to_string();
        let identity = format!("screen:{}:{sid}", parent.local_participant().identity());
        let path = format!(
            "/api/v1/voice/rooms/{}/{}/screen-publisher",
            config.guild, config.channel
        );
        let session = config.session.clone();
        let request = tokio::task::spawn_blocking(move || {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            api.request_json::<serde_json::Value>(
                reqwest::Method::POST,
                &path,
                &serde_json::json!({"participant_sid":sid, "separate_process":true}),
            )
        });
        let response = match tokio::time::timeout(Duration::from_secs(2), request).await {
            Ok(Ok(Ok(body))) => body,
            Ok(Ok(Err(err))) if matches!(err.status, Some(401 | 403)) => return Err(capture::StartError::Publish),
            _ => return Ok(None), // Existing installations may not yet have the endpoint.
        };
        let Some(token) = response.get("token").and_then(|s| s.as_str()).filter(|s| !s.is_empty()) else {
            return Ok(None);
        };
        Ok(Some(Self {
            url: config.url.clone(),
            token: token.to_owned(),
            room: parent.name(),
            identity,
        }))
    }
}

impl Publisher {
    pub(super) async fn connect(
        url: &str,
        token: &str,
        room_name: &str,
        identity: &str,
    ) -> Result<Option<Self>, capture::StartError> {
        let mut options = RoomOptions::default();
        options.auto_subscribe = false;
        options.join_retries = 0;
        let Ok(Ok((room, mut events))) =
            tokio::time::timeout(Duration::from_secs(5), Room::connect(url, token, options)).await
        else {
            return Ok(None);
        };
        if room.name() != room_name || room.local_participant().identity().as_str() != identity {
            let _ = room.close().await;
            return Err(capture::StartError::Publish);
        }
        // An ordinary voice token must never be accepted in this process.
        let valid = room.local_participant().permission().is_some_and(|p| {
            p.can_publish
                && !p.can_subscribe
                && !p.can_publish_data
                && p.can_publish_sources.contains(&3)
                && p.can_publish_sources.iter().all(|s| matches!(*s, 3 | 4))
        });
        if !valid {
            let _ = room.close().await;
            return Err(capture::StartError::Publish);
        }
        let events = tokio::spawn(async move {
            while let Some(event) = events.recv().await {
                if matches!(event, RoomEvent::Disconnected { .. }) {
                    break;
                }
            }
        });
        Ok(Some(Self {
            room: Arc::new(room),
            events,
            closed: false,
        }))
    }

    pub fn ended(&self) -> bool {
        self.events.is_finished() || self.room.connection_state() == livekit::ConnectionState::Disconnected
    }

    pub async fn close(&mut self) {
        let _ = self.room.close().await;
        self.closed = true;
    }
}

impl Drop for Publisher {
    fn drop(&mut self) {
        self.events.abort();
        if !self.closed && tokio::runtime::Handle::try_current().is_ok() {
            let room = self.room.clone();
            tokio::spawn(async move {
                let _ = room.close().await;
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{owner, Publisher};
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "requires local LiveKit from tools/gpu-share/loopback.ps1 -Media publisher"]
    async fn screen_client_lifecycle() {
        let url = "ws://127.0.0.1:17880";
        let token = std::env::var("JUBBIO_TEST_SCREEN_TOKEN").unwrap();
        assert!(Publisher::connect(url, &token, "wrong-room", "screen:1:PA_fixture")
            .await
            .is_err());
        #[cfg(windows)]
        {
            use super::super::{
                gpu_share_test::Pattern, share_process::Worker, NativeVideoStream, StreamExt, VideoLimits,
            };
            let pattern = Pattern::start(1280, 720);
            let limits = VideoLimits::new(1280, 720, 5, 2500);
            let ticket = |room: &str| super::Ticket {
                url: url.into(),
                token: token.clone(),
                room: room.into(),
                identity: "screen:1:PA_fixture".into(),
            };
            assert!(
                Worker::start(ticket("wrong-room"), &pattern.source, limits, limits, false, true)
                    .await
                    .is_err()
            );
            for eof in [false, true] {
                let Ok(Some(mut worker)) =
                    Worker::start(ticket("gpu-check"), &pattern.source, limits, limits, false, true).await
                else {
                    panic!("screen worker failed to start");
                };
                assert_ne!(worker.pid(), std::process::id());
                assert!(!worker.audio);
                let mut frames = NativeVideoStream::new(worker.preview.rtc_track());
                worker.preview_mode(true, false);
                let frame = tokio::time::timeout(std::time::Duration::from_secs(4), frames.next())
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!((frame.buffer.width(), frame.buffer.height()), (1280, 720));
                worker.set_limits(VideoLimits::new(1280, 720, 30, 3500)).unwrap();
                // Require a sustained rate above 5 FPS. Allow for cold GPU
                // setup separately, so a late first frame cannot mask a
                // sender stuck at the old rate (12 frames at 5 FPS take 2.2s).
                tokio::time::timeout(std::time::Duration::from_secs(4), async {
                    let mut samples = std::collections::VecDeque::new();
                    loop {
                        let frame = frames.next().await.expect("preview ended after quality change");
                        assert_eq!((frame.buffer.width(), frame.buffer.height()), (1280, 720));
                        samples.push_back(frame.timestamp_us);
                        if samples.len() == 12 {
                            let span = frame.timestamp_us - samples.pop_front().unwrap();
                            if (1..1_000_000).contains(&span) {
                                break;
                            }
                        }
                    }
                })
                .await
                .expect("preview stayed at 5 FPS");
                worker.preview_mode(false, false);
                if eof {
                    worker.lose_parent().await;
                } else {
                    worker.close().await;
                }
                assert!(worker.ended());
                eprintln!("WORKER pid={} stopped=true parent_eof={eof}", worker.pid());
            }
        }
        for _ in 0..2 {
            let Ok(Some(mut helper)) = Publisher::connect(url, &token, "gpu-check", "screen:1:PA_fixture").await else {
                panic!("screen client unavailable")
            };
            assert!(!helper.ended());
            let p = helper.room.local_participant().permission().unwrap();
            assert!(p.can_publish && !p.can_subscribe && !p.can_publish_data);
            assert_eq!(p.can_publish_sources, [3, 4]);
            helper.close().await;
            assert!(helper.ended());
        }
    }

    #[test]
    fn identity_is_scoped_to_a_numeric_parent_and_session() {
        assert_eq!(owner("screen:73:PA_X"), "73");
        for id in ["73", "screen:73:", "screen:7:PA_X:x", "screen:0:PA_X", "screen:7:foo"] {
            assert_eq!(owner(id), id);
        }
    }
}
