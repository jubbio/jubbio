//! Run via tools/rtc-latency/run.py ... e2ee. All sources are synthetic.
#[path = "../src/voice/exchange.rs"]
mod exchange;

use futures_util::StreamExt;
use livekit::{
    e2ee::{E2eeOptions, EncryptionType},
    options::TrackPublishOptions,
    prelude::*,
    webrtc::{
        audio_frame::AudioFrame,
        audio_source::{native::NativeAudioSource, AudioSourceOptions, RtcAudioSource},
        audio_stream::native::NativeAudioStream,
    },
};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tokio::time::sleep;

const N: usize = 5;
#[derive(Default)]
struct Signal {
    frames: AtomicUsize,
    silence: AtomicUsize,
    longest: AtomicUsize,
}

impl Signal {
    fn sample(&self, audible: bool, expected_tone: bool) {
        if audible {
            if expected_tone {
                self.frames.fetch_add(1, Ordering::Relaxed);
            }
            self.silence.store(0, Ordering::Relaxed);
        } else {
            let gap = self.silence.fetch_add(1, Ordering::Relaxed) + 1;
            self.longest.fetch_max(gap, Ordering::Relaxed);
        }
    }
}

// Two optional browser participants stay connected during the native churn.
type Matrix = [[Signal; N + 2]; N];

fn continuity(heard: &Matrix, count: usize, label: &str) -> usize {
    let mut longest = 0;
    for (i, row) in heard.iter().enumerate().take(count) {
        for (j, signal) in row.iter().enumerate() {
            if i == j || (count..N).contains(&j) {
                continue;
            }
            let ms = 10 * signal.longest.swap(0, Ordering::Relaxed);
            if ms > 0 {
                println!("{label} {i}<-{j} silent={ms}ms");
            }
            longest = longest.max(ms);
        }
    }
    longest
}

struct Client {
    provider: livekit::e2ee::key_provider::KeyProvider,
    pause: Arc<AtomicBool>,
    room: Arc<Room>,
    feed: tokio::task::JoinHandle<()>,
    events: tokio::task::JoinHandle<()>,
}

impl Client {
    async fn join(i: usize, heard: Arc<Matrix>, start: Instant) -> Self {
        let mut exchange = exchange::Exchange::new();
        let mut options = RoomOptions::default();
        options.auto_subscribe = false;
        #[allow(deprecated)]
        {
            options.e2ee = Some(E2eeOptions {
                encryption_type: EncryptionType::Gcm,
                key_provider: exchange.provider.clone(),
            });
        }
        let token = std::env::var(format!("TEST_TOKEN_{i}")).unwrap();
        let (room, mut events) = Room::connect("ws://127.0.0.1:17880", &token, options).await.unwrap();
        let room = Arc::new(room);
        exchange.begin(&room);
        let source = NativeAudioSource::new(AudioSourceOptions::default(), 48000, 1, 0);
        let mic = LocalAudioTrack::create_audio_track("test", RtcAudioSource::Native(source.clone()));
        room.local_participant()
            .publish_track(
                LocalTrack::Audio(mic),
                TrackPublishOptions {
                    source: TrackSource::Microphone,
                    dtx: false,
                    red: true,
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        let pause = Arc::new(AtomicBool::new(false));
        let muted = pause.clone();
        let provider = exchange.provider.clone();
        let feed = tokio::spawn(async move {
            let mut tone = AudioFrame::new(48000, 1, 480);
            for (n, sample) in tone.data.to_mut().iter_mut().enumerate() {
                let cycles = (5 + i) as f64 * n as f64 / 480.0;
                *sample = (1500.0 * (std::f64::consts::TAU * cycles).sin()) as i16;
            }
            let mut tick = tokio::time::interval(Duration::from_millis(10));
            loop {
                tick.tick().await;
                if !muted.load(Ordering::Relaxed) {
                    source.capture_frame(&tone).await.unwrap();
                }
            }
        });
        let r = room.clone();
        let events = tokio::spawn(async move {
            for p in r.remote_participants().values() {
                for t in p.track_publications().values() {
                    t.set_subscribed(true);
                }
            }
            let mut readers = tokio::task::JoinSet::new();
            let mut active = std::collections::HashMap::<ParticipantIdentity, tokio::task::AbortHandle>::new();
            loop {
                let event = tokio::select! {
                    _ = exchange::Exchange::wait(Some(&exchange)) => {
                        exchange.maintain(&r).await;
                        continue;
                    }
                    e = events.recv() => match e { Some(e) => e, None => break },
                };
                match event {
                    RoomEvent::E2eeStateChanged { participant, state } => {
                        eprintln!(
                            "{:.3} {i}<-{} {state:?}",
                            start.elapsed().as_secs_f32(),
                            participant.identity()
                        );
                    }
                    RoomEvent::ParticipantConnected(p) => exchange.hello(&r, Some(p.identity().to_string())).await,
                    RoomEvent::ParticipantDisconnected(p) => {
                        if let Some(reader) = active.remove(&p.identity()) {
                            reader.abort();
                        }
                        eprintln!("{:.2} {i} saw {} leave", start.elapsed().as_secs_f32(), p.identity());
                        exchange.left(&r, &p).await;
                    }
                    RoomEvent::DataReceived {
                        payload,
                        topic,
                        participant: Some(p),
                        ..
                    } if topic.as_deref() == Some(exchange::TOPIC) => {
                        exchange.receive(&r, &p, &payload).await;
                    }
                    RoomEvent::TrackPublished { publication, .. } => publication.set_subscribed(true),
                    RoomEvent::TrackSubscribed {
                        track: RemoteTrack::Audio(t),
                        participant,
                        publication,
                    } => {
                        assert_eq!(publication.encryption_type(), EncryptionType::Gcm);
                        let j: usize = participant.identity().as_str().parse().unwrap();
                        let heard = heard.clone();
                        let task = readers.spawn(async move {
                            let mut frames = NativeAudioStream::new(t.rtc_track(), 48000, 1);
                            while let Some(frame) = frames.next().await {
                                // Count decoded 10 ms frames of the expected sender's tone.
                                let crossings = frame.data.windows(2).filter(|p| p[0] <= 0 && p[1] > 0).count();
                                // Time stretching can shift zero crossings without
                                // muting the signal. Track tone and silence separately.
                                let peak = frame.data.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
                                let expected = crossings.abs_diff(5 + j) <= 2;
                                if peak <= 250 && heard[i][j].silence.load(Ordering::Relaxed) == 0 {
                                    eprintln!("{:.3} {i}<-{j} silence started", start.elapsed().as_secs_f32());
                                }
                                heard[i][j].sample(peak > 250, expected);
                            }
                        });
                        if let Some(old) = active.insert(participant.identity(), task) {
                            old.abort();
                        }
                    }
                    _ => {}
                }
            }
        });
        Self {
            room,
            feed,
            events,
            provider,
            pause,
        }
    }
    async fn leave(self) {
        self.feed.abort();
        self.events.abort();
        let _ = self.feed.await;
        let _ = self.events.await;
        self.room.close().await.unwrap();
    }
}

async fn verify(clients: &[Client], heard: &Matrix, start: Instant, seconds: usize) {
    let count = clients.len();
    let read = |i: usize, j: usize| heard[i][j].frames.swap(0, Ordering::Relaxed);
    let mut stable = 0;
    for t in 0..=seconds {
        if t != 0 {
            sleep(Duration::from_secs(1)).await;
        }
        let mut lost = Vec::new();
        for i in 0..count {
            for j in (0..count).chain(
                N..if std::env::var_os("TEST_WEB").is_some() {
                    N + 2
                } else {
                    N
                },
            ) {
                if i != j && read(i, j) < 80 {
                    lost.push(format!("{i}<-{j}"));
                }
            }
        }
        if t == 0 {
            continue;
        }
        stable = if lost.is_empty() { stable + 1 } else { 0 };
        println!(
            "{:.2} {count} clients, missing {} {lost:?}",
            start.elapsed().as_secs_f32(),
            lost.len()
        );
    }
    assert!(stable >= 2, "encrypted audio did not stabilize");
    for (j, sender) in clients.iter().enumerate() {
        let id = sender.room.local_participant().identity();
        let slot = sender
            .room
            .e2ee_manager()
            .frame_cryptors()
            .into_iter()
            .find(|((owner, _), _)| owner == &id)
            .unwrap()
            .1
            .key_index();
        let expected = sender.provider.get_key(&id, slot).unwrap();
        for (i, c) in clients.iter().enumerate() {
            assert!(
                c.provider.get_key(&id, slot).as_ref() == Some(&expected),
                "key mismatch {i}<-{j}"
            );
        }
    }
}

#[tokio::main(worker_threads = 8)]
async fn main() {
    let heard = Arc::<Matrix>::default();
    let start = Instant::now();
    let mut clients = Vec::new();
    let total = if std::env::var_os("TEST_WEB").is_some() {
        N - 2
    } else {
        N
    };
    for i in 0..total {
        clients.push(Client::join(i, heard.clone(), start).await);
    }
    // Wait out the last startup hello at 10 s. Leave while only two peers
    // are sending, then resume the other two and rejoin under the same identity.
    verify(&clients, &heard, start, 12).await;
    continuity(&heard, total, "startup");
    let paused = if total == N { 2 } else { 0 };
    for c in &clients[..paused] {
        c.pause.store(true, Ordering::Relaxed);
    }
    sleep(Duration::from_millis(450)).await;
    clients.pop().unwrap().leave().await;
    sleep(Duration::from_millis(1500)).await;
    for c in &clients[..paused] {
        c.pause.store(false, Ordering::Relaxed);
    }
    verify(&clients, &heard, start, 4).await;
    // Only the continuing participants count. A new track has no previous audio.
    let mut longest = if paused == 0 {
        continuity(&heard, clients.len(), "initial leave")
    } else {
        continuity(&heard, total, "intentional pause");
        0
    };
    for departures in [1, 2] {
        let staying = clients.len();
        while clients.len() < total {
            clients.push(Client::join(clients.len(), heard.clone(), start).await);
        }
        verify(&clients, &heard, start, 5).await;
        longest = longest.max(continuity(&heard, staying, "join"));
        continuity(&heard, total, "new tracks");
        for _ in 0..departures {
            clients.pop().unwrap().leave().await;
        }
        verify(&clients, &heard, start, 6).await;
        longest = longest.max(continuity(&heard, clients.len(), "leave"));
    }
    while clients.len() < total {
        clients.push(Client::join(clients.len(), heard.clone(), start).await);
    }
    verify(&clients, &heard, start, 5).await;
    longest = longest.max(continuity(&heard, total - 2, "rejoin"));
    continuity(&heard, total, "new tracks");
    if std::env::var_os("TEST_V1").is_some() {
        println!("ready for v1");
        verify(&clients, &heard, start, 6).await;
        longest = longest.max(continuity(&heard, total, "v1 join"));
        for client in heard.iter().take(total) {
            assert!(client[4].frames.load(Ordering::Relaxed) >= 200, "missing v1 audio");
        }
    }
    println!("longest continuing-stream silence: {longest}ms");
    println!("measurements complete");
    for c in clients {
        c.leave().await;
    }
    assert_eq!(longest, 0, "silence in continuing encrypted audio (ms)");
}
