//! Opt-in loopback fixture. Project the received RTC track through the
//! production room, WebView thread and renderer, without joining a real room.
use super::*;
use livekit::webrtc::video_track::RtcVideoTrack;
use tokio::task::JoinHandle;

pub(super) fn enabled() -> bool {
    std::env::var("JUBBIO_TEST_PROJECTION").as_deref() == Ok("1")
}

pub(crate) struct Probe {
    bridge: Arc<Bridge>,
    reports: async_channel::Receiver<Value>,
    reader: Option<JoinHandle<()>>,
    sync: Option<JoinHandle<()>>,
}

impl Probe {
    pub(crate) async fn open() -> Option<Self> {
        if !enabled() {
            return None;
        }
        let member = |id: &str, screen: bool| {
            json!({
                "identity":id,"name":"Test","metadata":"{}","screen":screen,
                "isSpeaking":false,"isMicrophoneEnabled":false
            })
        };
        let state = json!({
            "type":"state","local":member("1",false),"peers":[member("2",true)],
            "blocked":[],"guildId":"42","channelId":"7","channelName":"Test","isDM":false,
            "language":"tr","dark":true,"manage":false,"lights":false,"metadata":"{}","connected":true,
            "generation":0,"deafened":true,"chat":false,"fullscreen":true,"watching":["2"]
        });
        let (messages, reports) = async_channel::bounded(128);
        let bridge = Arc::new(Bridge {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            messages,
            screen: Mutex::new(None),
            state: Mutex::new((state, false)),
            pending: false.into(),
            streaming: false.into(),
        });
        host::register(&bridge);
        app_host::open_projection_test(bridge.id);
        let p = Self {
            bridge,
            reports,
            reader: None,
            sync: None,
        };
        tokio::time::timeout(Duration::from_secs(15), async {
            while !p.bridge.streaming.load(Ordering::Acquire) {
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        })
        .await
        .expect("3D room did not open the shared projection");
        Some(p)
    }

    pub(crate) fn attach(&mut self, track: RtcVideoTrack) {
        let (state, mut rx) = tokio::sync::watch::channel(engine::Snapshot::default());
        self.reader = Some(engine::video_reader(track, "test".into(), "2".into(), true, state));
        let bridge = self.bridge.clone();
        self.sync = Some(tokio::spawn(async move {
            while rx.changed().await.is_ok() {
                *bridge.screen.lock().unwrap() = rx
                    .borrow()
                    .videos
                    .get("test")
                    .map(|video| ("2".to_owned(), video.image.clone()));
                screen_ready();
            }
        }));
    }

    pub(crate) fn reset(&self) {
        app_host::eval(self.bridge.id, "window.projectionSample(false)".to_owned());
    }

    pub(crate) async fn report(&self, height: u32) {
        app_host::eval(self.bridge.id, "window.projectionSample(true)".to_owned());
        let report = tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                let msg = self.reports.recv().await.unwrap();
                if msg["type"] == "projectionStats" {
                    break msg;
                }
            }
        })
        .await
        .expect("WebGL did not report");
        eprintln!("PROJECTION {height}p {report}");
        assert!(
            report["uploads"].as_u64().unwrap_or(0) > 0,
            "no video textures uploaded"
        );
        assert!(report["frames"].as_u64().unwrap_or(0) > 0, "no shared frames");
        assert_eq!(report["pulls"], 0, "unexpected fallback");
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        if let Some(t) = self.reader.take() {
            t.abort();
        }
        if let Some(t) = self.sync.take() {
            t.abort();
        }
        host::unregister(self.bridge.id);
        app_host::close();
    }
}
