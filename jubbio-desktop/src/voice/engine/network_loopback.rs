//! Impair only one leg of the local test SFU. The relay never decodes media.
//! Only the synthetic test source and the decoded test microphone are saved.
use super::*;
use futures_util::SinkExt;
use livekit_protocol::{signal_response::Message as Signal, SignalResponse};
use prost::Message as _;
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
    net::{Ipv4Addr, SocketAddr},
    sync::OnceLock,
};
use tokio::net::{TcpListener, UdpSocket};
use tokio_tungstenite::{
    accept_hdr_async, connect_async,
    tungstenite::{
        client::IntoClientRequest,
        handshake::server::{Request, Response},
        Message,
    },
};

const SECONDS: usize = 12;
const RESTORE_MS: u64 = 6000;
const RATE: usize = 48000;
const BLOCK: usize = RATE / 100;

// Only replace host candidates for our test port. The local SFU is in ICE-lite
// mode, so it cannot choose a direct route from a client-side candidate.
fn route(message: Message, ip: Ipv4Addr, port: u16) -> Option<Message> {
    let Message::Binary(data) = &message else {
        return Some(message);
    };
    let mut response = SignalResponse::decode(data.clone()).unwrap();
    let from = format!(" {ip} 17882 ");
    let to = format!(" {ip} {port} ");
    match response.message.as_mut()? {
        Signal::Trickle(t) => {
            if !t.candidate_init.contains(&from) {
                return None;
            }
            t.candidate_init = t.candidate_init.replace(&from, &to);
        }
        Signal::Offer(s) | Signal::Answer(s) => {
            s.sdp = s
                .sdp
                .lines()
                .filter(|l| !l.starts_with("a=candidate:") || l.contains(&from))
                .map(|l| l.replace(&from, &to) + "\r\n")
                .collect();
        }
        _ => return Some(message),
    }
    Some(Message::Binary(response.encode_to_vec().into()))
}

async fn signal(listener: TcpListener, ip: Ipv4Addr, port: u16) {
    let (stream, peer) = listener.accept().await.unwrap();
    assert!(peer.ip().is_loopback());
    let mut upstream = None;
    let mut client = accept_hdr_async(stream, |req: &Request, reply: Response| {
        let uri = req.uri().path_and_query().unwrap().as_str();
        assert!(uri.starts_with("/rtc"));
        let mut request = format!("ws://127.0.0.1:17880{uri}").into_client_request().unwrap();
        if let Some(auth) = req.headers().get("authorization") {
            request.headers_mut().insert("authorization", auth.clone());
        }
        upstream = Some(request);
        Ok(reply)
    })
    .await
    .expect("local test websocket");
    let (mut server, _) = connect_async(upstream.unwrap()).await.expect("local SFU");
    loop {
        tokio::select! {
            msg=client.next()=>match msg {
                Some(Ok(m))=>if server.send(m).await.is_err(){break},
                _=>break
            },
            msg=server.next()=>match msg {
                Some(Ok(m))=>if let Some(m)=route(m,ip,port) {if client.send(m).await.is_err(){break}},
                _=>break
            },
        }
    }
}

#[derive(Clone, Copy)]
struct Profile {
    video_gap: bool,
    recovery: bool,
    spike: bool,
    feedback_only: bool,
    limit_kbps: Option<u64>,
    loss: u32,
    jitter: bool,
    burst: bool,
    base: u64,
}

impl Profile {
    fn new(name: &str) -> Self {
        let (loss, jitter, burst, base) = match name {
            "clean" | "video-gap" => (0, false, false, 0),
            "loss" => (5, false, false, 35),
            "jitter" => (0, true, false, 35),
            "poor" => (5, true, false, 35),
            "burst" => (8, true, true, 55),
            "limited" | "narrow" | "recovery" | "spike" | "feedback" | "stress" => (3, true, false, 35),
            _ => panic!("unknown network profile"),
        };
        Self {
            video_gap: name == "video-gap",
            recovery: matches!(name, "recovery" | "stress"),
            spike: matches!(name, "spike" | "feedback" | "stress"),
            feedback_only: name == "feedback",
            limit_kbps: match name {
                "limited" => Some(900),
                "narrow" | "recovery" | "stress" => Some(450),
                _ => None,
            },
            loss,
            jitter,
            burst,
            base,
        }
    }
    fn delay(&self, ms: u64, draw: u64) -> u64 {
        if !self.jitter {
            return self.base;
        }
        // Correlated queue oscillation, per-datagram variation and a short
        // additional queue every 1.8 s. No system-wide network settings.
        let wave = ms % 1000;
        self.base + wave.min(1000 - wave) / 15 + draw % 21 + if ms % 1800 < 140 { 65 } else { 0 }
    }
    fn spike_ms(&self, ms: u64, media: bool) -> u64 {
        // Symmetric RTT jump vs delayed return path with unaffected media.
        if !self.spike || !(3000..5500).contains(&ms) {
            return 0;
        }
        if self.feedback_only {
            if media {
                0
            } else {
                1400
            }
        } else {
            700
        }
    }
    fn drop_packet(&self, ms: u64, draw: u64) -> bool {
        draw % 100 < u64::from(self.loss) || (self.burst && (1450..1530).contains(&(ms % 3000)))
    }
}

fn mix(mut n: u64) -> u64 {
    n = (n ^ (n >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    n = (n ^ (n >> 27)).wrapping_mul(0x94d049bb133111eb);
    n ^ (n >> 31)
}

#[derive(Default)]
struct Counts {
    seen: usize,
    lost: usize,
    back: usize,
    late: u128,
    dispatch: u128,
    flows: HashMap<u32, Flow>,
}

#[derive(Default)]
struct Flow {
    pt: u8,
    seen: u64,
    dropped: u64,
    missing: u64,
    last_seq: Option<u16>,
    arrival: Option<Instant>,
    max_gap: u128,
}

impl Flow {
    fn receive(&mut self, data: &[u8], now: Instant) {
        self.pt = data[1] & 0x7f;
        self.seen += 1;
        let number = u16::from_be_bytes([data[2], data[3]]);
        if let Some(n) = self.last_seq {
            let delta = number.wrapping_sub(n);
            if delta > 0 && delta < 32768 {
                self.missing += u64::from(delta - 1);
                self.last_seq = Some(number);
            }
        } else {
            self.last_seq = Some(number);
        }
        if let Some(t) = self.arrival.replace(now) {
            self.max_gap = self.max_gap.max(now.saturating_duration_since(t).as_millis());
        }
    }
}

async fn route_udp(
    socket: UdpSocket,
    ip: Ipv4Addr,
    profile: Profile,
    seed: u64,
    since: Arc<OnceLock<Instant>>,
    sender_leg: bool,
    shared_uplink: Arc<Mutex<Instant>>,
    mut stop: tokio::sync::oneshot::Receiver<()>,
) -> Counts {
    let server = SocketAddr::from((ip, 17882));
    let mut peer = None;
    let mut pending = BinaryHeap::<Reverse<(Instant, SocketAddr, Vec<u8>)>>::new();
    let mut scratch = [0u8; 65536];
    let mut counts = Counts::default();
    let mut prior = Instant::now();
    loop {
        let now = Instant::now();
        if since.get().is_some() {
            counts.dispatch = counts.dispatch.max(now.duration_since(prior).as_millis());
        }
        prior = now;
        while pending.peek().is_some_and(|Reverse((due, ..))| *due <= now) {
            let Reverse((due, to, bytes)) = pending.pop().unwrap();
            counts.late = counts
                .late
                .max(Instant::now().saturating_duration_since(due).as_millis());
            socket.send_to(&bytes, to).await.unwrap();
        }
        let next = pending
            .peek()
            .map_or(now + Duration::from_millis(100), |Reverse((due, ..))| *due);
        let (size, from) = tokio::select! {
            _=&mut stop=>return counts,
            _=tokio::time::sleep_until(next.into())=>continue,
            read=socket.recv_from(&mut scratch)=>read.unwrap(),
        };
        if from.ip() != ip {
            continue;
        }
        let down = from == server;
        let to = if down {
            let Some(p) = peer else { continue };
            p
        } else {
            if *peer.get_or_insert(from) != from {
                continue;
            }
            server
        };
        let data = &scratch[..size];
        let Some(started) = since.get() else {
            socket.send_to(data, to).await.unwrap();
            continue;
        };
        let ms = started.elapsed().as_millis() as u64;
        let profile = if profile.recovery && ms >= RESTORE_MS {
            Profile::new("clean")
        } else {
            profile
        };
        let media = down != sender_leg;
        let rtp = size >= 12 && data[0] >> 6 == 2 && !(192..=223).contains(&data[1]);
        let mut flow = None;
        let draw = if media && rtp {
            let ssrc = u32::from_be_bytes(data[8..12].try_into().unwrap());
            let f = counts.flows.entry(ssrc).or_default();
            f.receive(data, Instant::now());
            counts.seen += 1;
            let draw = mix(seed.wrapping_mul(1000003) + f.seen);
            // This fixture negotiates PT 96 for Baseline and PT 107 for High.
            // Keep both audio streams, feedback and data channels intact.
            let video_gap = profile.video_gap && matches!(f.pt, 96 | 107) && (5500..7100).contains(&ms);
            if video_gap || profile.drop_packet(ms, draw) {
                counts.lost += 1;
                f.dropped += 1;
                continue;
            }
            flow = Some(f);
            mix(draw)
        } else {
            counts.back += 1;
            mix(seed + counts.back as u64)
        };
        let mut delivery = Instant::now();
        if let Some(kbps) = profile.limit_kbps.filter(|_| media && rtp) {
            // One shared uplink for speech, desktop and GPU video.
            // Drop the tail at 90 ms so the queue cannot grow indefinitely.
            let mut available = shared_uplink.lock().unwrap();
            let slot = (*available).max(delivery) + Duration::from_micros((size as u64 + 28) * 8_000 / kbps);
            if slot.duration_since(delivery) > Duration::from_millis(90) {
                counts.lost += 1;
                if let Some(f) = flow {
                    f.dropped += 1;
                }
                continue;
            }
            *available = slot;
            delivery = slot;
        }
        let delay = profile.delay(ms, draw) + profile.spike_ms(ms, media);
        assert!(pending.len() < 8192);
        pending.push(Reverse((delivery + Duration::from_millis(delay), to, data.to_vec())));
    }
}

use livekit::webrtc::stats::RtcStats;

async fn send_speech(source: NativeAudioSource, start: Arc<OnceLock<Instant>>) {
    let file = std::fs::read("target/net-speech.pcm").unwrap();
    let pcm: Vec<_> = file.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
    assert!(pcm.len() >= RATE * SECONDS);
    let mut tick = tokio::time::interval(Duration::from_millis(10));
    let mut frame = sound(1, 0);
    let mut offset = 0;
    let mut last = Instant::now();
    let mut gap = 0;
    loop {
        tick.tick().await;
        let now = Instant::now();
        gap = gap.max(now.duration_since(last).as_millis());
        last = now;
        if start.get().is_some_and(|t| Instant::now() >= *t) {
            if offset + BLOCK > SECONDS * RATE {
                frame.data.to_mut().fill(0);
            } else {
                frame.data.to_mut().copy_from_slice(&pcm[offset..offset + BLOCK]);
            }
            offset += BLOCK;
        }
        source.capture_frame(&frame).await.unwrap();
        if offset == RATE * SECONDS {
            eprintln!("SPEECH source_gap_ms={gap}");
        }
    }
}

async fn collect(mut stream: NativeAudioStream, start: Instant, channels: usize) -> Vec<i16> {
    let mut samples = Vec::new();
    let mut silence = 0;
    let mut max_silence = 0;
    let mut clipped = 0;
    while let Some(b) = stream.next().await {
        if Instant::now() < start {
            continue;
        }
        if samples.len() >= channels * RATE * (SECONDS + 1) {
            break;
        }
        assert_eq!(b.data.len(), channels * BLOCK);
        if b.data.iter().all(|v| v.unsigned_abs() < 70) {
            silence += 10;
        } else {
            silence = 0;
        }
        max_silence = max_silence.max(silence);
        if b.data.iter().any(|v| v.unsigned_abs() >= 32760) {
            clipped += 1;
        }
        samples.extend_from_slice(&b.data);
    }
    assert_eq!(samples.len(), channels * RATE * (SECONDS + 1));
    if channels == 1 {
        eprintln!("GAPS mic_longest_silence_ms={max_silence} clipped={clipped}");
    } else if channels == 2 {
        eprintln!("DESKTOP longest_silence={max_silence}ms clipped={clipped}");
    }
    samples
}

#[derive(Default)]
struct Sample {
    bytes: u64,
    packets: u64,
    lost: i64,
    concealed: u64,
    silent: u64,
    events: u64,
    total: u64,
    delay: f64,
    emitted: u64,
    inserted: u64,
    removed: u64,
    jitter: f64,
}
impl Sample {
    async fn read(track: &RemoteAudioTrack) -> Self {
        for s in track.get_stats().await.unwrap() {
            if let RtcStats::InboundRtp(r) = s {
                if r.stream.kind != "audio" {
                    continue;
                }
                let a = r.inbound;
                return Self {
                    bytes: a.bytes_received,
                    packets: r.received.packets_received,
                    lost: r.received.packets_lost,
                    concealed: a.concealed_samples,
                    silent: a.silent_concealed_samples,
                    events: a.concealment_events,
                    total: a.total_samples_received,
                    delay: a.jitter_buffer_delay,
                    emitted: a.jitter_buffer_emitted_count,
                    inserted: a.inserted_samples_for_deceleration,
                    removed: a.removed_samples_for_acceleration,
                    jitter: r.received.jitter,
                };
            }
        }
        panic!("no received audio statistics")
    }
    fn report(&self, initial: &Self, label: &str) {
        let total = self.total - initial.total;
        // Reordered packets can correct losses counted before the window.
        let lost = (self.lost - initial.lost).max(0);
        let packets = self.packets - initial.packets;
        let concealed = self.concealed - initial.concealed;
        assert!(total > 0 && packets > 0);
        let kbps = (self.bytes - initial.bytes) as f64 * 0.008 / SECONDS as f64;
        eprintln!("QUALITY {label} lost={lost} received={packets} kbps={kbps:.1} conceal={:.3}% conceal_ms={:.1} silent_ms={:.1} events={} buffer={:.1}ms stretch_ms={:.1} shrink_ms={:.1}",
            concealed as f64*100./total as f64,concealed as f64/48.,(self.silent-initial.silent) as f64/48.,self.events-initial.events,
            (self.delay-initial.delay)*1000./(self.emitted-initial.emitted).max(1) as f64,
            (self.inserted-initial.inserted) as f64/48.,(self.removed-initial.removed) as f64/48.);
    }
}

// Snapshot both ends of the same media path without an extra stats poll.
// A decoder that stalls while the sender advances needs a different fix
// from a capture/encode stall. These are cumulative counters.
fn media_progress(stats: &[RtcStats], tick: usize) {
    for s in stats {
        match s {
            RtcStats::OutboundRtp(r) if r.stream.kind == "video" => {
                let v = &r.outbound;
                eprintln!(
                    "TX tick={tick} frames={} keys={} nack={} pli={} bytes={}",
                    v.frames_sent, v.key_frames_encoded, v.nack_count, v.pli_count, r.sent.bytes_sent
                );
            }
            RtcStats::InboundRtp(r) if r.stream.kind == "video" => {
                let v = &r.inbound;
                eprintln!(
                    "RX tick={tick} frames={} keys={} complete={} pli={} frozen={}",
                    v.frames_decoded, v.key_frames_decoded, v.frames_received, v.pli_count, v.freeze_count
                );
            }
            _ => {}
        }
    }
}

// Production device capture and network I/O run on native threads. Using
// the application executor for the synthetic device and the emulated link
// can turn a local stall into both a capture dropout and an artificial RTT.
struct FixtureRuntime {
    handle: tokio::runtime::Handle,
    shutdown: Option<(tokio::sync::oneshot::Sender<()>, std::thread::JoinHandle<()>)>,
}

impl FixtureRuntime {
    fn new(name: &str, shared: bool) -> Self {
        if shared {
            return Self {
                handle: tokio::runtime::Handle::current(),
                shutdown: None,
            };
        }
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let handle = rt.handle().clone();
        let (stop, exit) = tokio::sync::oneshot::channel();
        let thread = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let _ = rt.block_on(exit);
            })
            .unwrap();
        Self {
            handle,
            shutdown: Some((stop, thread)),
        }
    }
}

impl Drop for FixtureRuntime {
    fn drop(&mut self) {
        if let Some((stop, thread)) = self.shutdown.take() {
            let _ = stop.send(());
            let _ = thread.join();
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "local LiveKit only; tools/gpu-share/loopback.ps1 -Media gpu -Network poor"]
async fn network_livekit_loopback() {
    let mut projection = crate::voice::social::probe::Probe::open().await;
    let var = |name: &str| std::env::var(format!("JUBBIO_TEST_{name}")).unwrap();
    let ip: Ipv4Addr = var("MEDIA_IP").parse().unwrap();
    assert!(ip.is_loopback() || ip.is_private());
    let seed = var("SEED").parse().unwrap();
    let network = var("NETWORK");
    let stall = network == "scheduler";
    let profile = Profile::new(if stall { "recovery" } else { &network });
    let on_sender = var("LEG") == "sender";
    livekit::webrtc::enable_zero_playout_delay().unwrap();
    let listener = TcpListener::bind("127.0.0.1:17883").await.unwrap();
    let shared = std::env::var("JUBBIO_TEST_SHARED").unwrap_or_else(|_| "none".into());
    assert!(shared == "none" || (stall && matches!(shared.as_str(), "all" | "relay" | "device")));
    let relay = FixtureRuntime::new("test-relay", matches!(shared.as_str(), "all" | "relay"));
    let device = FixtureRuntime::new("test-device", matches!(shared.as_str(), "all" | "device"));
    // Binding has to happen on the relay reactor too.
    let udp = relay
        .handle
        .spawn(async move { UdpSocket::bind((ip, 17884)).await.unwrap() })
        .await
        .unwrap();
    let signaling = tokio::spawn(signal(listener, ip, 17884));
    let since = Arc::new(OnceLock::new());
    let (stop, exit) = tokio::sync::oneshot::channel();
    let uplink = Arc::new(Mutex::new(Instant::now()));
    let media = relay.handle.spawn(route_udp(
        udp,
        ip,
        profile,
        seed,
        since.clone(),
        on_sender,
        uplink.clone(),
        exit,
    ));
    let helper_token = std::env::var("JUBBIO_TEST_SCREEN_TOKEN").ok();
    let auxiliary = if helper_token.is_some() && on_sender {
        let listener = TcpListener::bind("127.0.0.1:17885").await.unwrap();
        let socket = relay
            .handle
            .spawn(async move { UdpSocket::bind((ip, 17886)).await.unwrap() })
            .await
            .unwrap();
        let (stop, exit) = tokio::sync::oneshot::channel();
        Some((
            tokio::spawn(signal(listener, ip, 17886)),
            stop,
            relay
                .handle
                .spawn(route_udp(socket, ip, profile, seed, since.clone(), true, uplink, exit)),
        ))
    } else {
        None
    };
    let connect = |via: bool, token: String, screen: bool, subscribe: bool| async move {
        let mut opts = RoomOptions::default();
        opts.dynacast = true;
        opts.auto_subscribe = subscribe;
        let url = if via && screen {
            "ws://127.0.0.1:17885"
        } else if via {
            "ws://127.0.0.1:17883"
        } else {
            "ws://127.0.0.1:17880"
        };
        tokio::time::timeout(Duration::from_secs(15), Room::connect(url, &token, opts))
            .await
            .expect("local connection timed out")
            .expect("local connection failed")
    };
    let (receiver, mut rx) = connect(!on_sender, var("SUBSCRIBE_TOKEN"), false, true).await;
    let (sender, mut events) = connect(on_sender, var("PUBLISH_TOKEN"), false, false).await;
    let read_sender = || async { sender.get_stats().await.unwrap() };
    let kbps = std::env::var("JUBBIO_TEST_VIDEO_KBPS").map_or(12_000, |v| v.parse().unwrap());
    let height: i64 = std::env::var("JUBBIO_TEST_HEIGHT").map_or(1080, |v| v.parse().unwrap());
    assert!(matches!(height, 720 | 1080 | 1440 | 2160));
    let limits = VideoLimits::new(height * 16 / 9, height, 60, kbps);
    let pattern = Pattern::start(limits.width as i32, limits.height as i32);
    let preview_enabled = std::env::var_os("JUBBIO_TEST_NO_PREVIEW").is_none();
    let (mut video, mut helper, local) = if let Some(token) = helper_token {
        let ticket = screen_client::Ticket {
            url: if on_sender { "ws://127.0.0.1:17885" } else { "ws://127.0.0.1:17880" }.into(),
            identity: "screen:1:PA_fixture".into(),
            room: sender.name(),
            token,
        };
        let Ok(Some(worker)) = share_process::Worker::start(ticket, &pattern.source, limits, limits, true, true).await else {
            panic!("screen process unavailable");
        };
        assert!(worker.gpu && worker.audio);
        eprintln!("AUX parent={} child={} GPU={} audio={}", std::process::id(),worker.pid(),worker.gpu,worker.audio);
        worker.preview_mode(preview_enabled, false);
        let local = worker.preview.rtc_track();
        let video = TestVideo {
            gpu_track: None, drawn: pattern.drawn.clone(), _pattern: Some(pattern), capture: None, producer: None,
        };
        (video, Some(worker), local)
    } else {
        let video = TestVideo::start(&sender, "gpu", limits, Some(pattern)).await;
        let capture = video.capture.as_ref().unwrap();
        capture.preview_mode(preview_enabled, false);
        let local = capture.local_track(video.gpu_track.as_ref().unwrap()).rtc_track();
        (video, None, local)
    };
    let preview = preview_enabled.then(|| NativeVideoStream::new(local));
    let start = Arc::new(OnceLock::new());
    let mut producers = Vec::new();
    let mut budget = None;
    for channels in [1, 2] {
        if channels == 2 && helper.is_some() { continue; }
        let (source, options) = if channels == 1 {
            (
                NativeAudioSource::new(AudioSourceOptions::default(), 48000, 1, 0),
                microphone_options(64000),
            )
        } else {
            (desktop_source(), desktop_options())
        };
        let local = LocalAudioTrack::create_audio_track(
            if channels == 1 { "mic" } else { "desktop" },
            RtcAudioSource::Native(source.clone()),
        );
        if channels == 2 && std::env::var_os("JUBBIO_TEST_FIXED_AUDIO").is_none() {
            budget = Some(desktop_budget::DesktopBudget::new(local.clone()));
        }
        sender
            .local_participant()
            .publish_track(LocalTrack::Audio(local), options)
            .await
            .unwrap();
        producers.push(if channels == 1 {
            device.handle.spawn(send_speech(source, start.clone()))
        } else {
            device
                .handle
                .spawn(produce(source, 2, Arc::new(Mutex::new([None; PILOTS.len()]))))
        });
    }
    let (mut mic, mut desktop, mut screen) = (None, None, None);
    tokio::time::timeout(Duration::from_secs(12), async {
        while mic.is_none() || desktop.is_none() || screen.is_none() {
            if let RoomEvent::TrackSubscribed { track, publication, .. } = rx.recv().await.unwrap() {
                match track {
                    RemoteTrack::Audio(a) if publication.source() == TrackSource::Microphone => mic = Some(a),
                    RemoteTrack::Audio(a) if publication.source() == TrackSource::ScreenshareAudio => desktop = Some(a),
                    RemoteTrack::Video(v) => screen = Some(v),
                    _ => {}
                }
            }
        }
    })
    .await
    .expect("test media subscription timeout");
    let (mic, desktop) = (mic.unwrap(), desktop.unwrap());
    let mut microphones = playout::Microphones::default();
    microphones.subscribe(mic.clone());
    let impaired = Instant::now();
    since.set(impaired).unwrap();
    let begin = impaired + Duration::from_secs(2);
    let restored = profile.recovery.then(|| impaired + Duration::from_millis(RESTORE_MS));
    start.set(begin).unwrap();
    let m = device
        .handle
        .spawn(collect(NativeAudioStream::new(mic.rtc_track(), 48000, 1), begin, 1));
    let d = device
        .handle
        .spawn(collect(NativeAudioStream::new(desktop.rtc_track(), 48000, 2), begin, 2));
    let screen = screen.unwrap();
    if let Some(p) = &mut projection { p.attach(screen.rtc_track()); }
    let mut screens = screen_repair::Screens::default();
    screens.subscribe(
        screen.rtc_track().id(),
        screen.sid().to_string(),
        sender.local_participant().identity().to_string(),
    );
    let stream = NativeVideoStream::new(screen.rtc_track());
    let _load = Load::start(
        std::env::var("JUBBIO_TEST_LOAD_THREADS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
    );
    // A positive control. Occupy the four application workers, not the
    // OS or native WebRTC threads. A late starter uses the same deadline.
    let scheduler = async {
        if !stall {
            return;
        }
        let at = begin + Duration::from_millis(200);
        tokio::time::sleep_until(at.into()).await;
        let end = at + Duration::from_millis(3200);
        let workers: Vec<_> = (0..4)
            .map(|_| {
                tokio::spawn(async move {
                    let remaining = end.saturating_duration_since(Instant::now());
                    std::thread::sleep(remaining);
                    remaining.as_millis()
                })
            })
            .collect();
        let mut overlap = u128::MAX;
        for worker in workers {
            overlap = overlap.min(worker.await.unwrap());
        }
        eprintln!("SCHEDULER overlap_ms={overlap}");
        assert!(overlap > 2800, "scheduler stall was not reproduced");
    };
    let observe = async {
        let mut uplink = Vec::new();
        let mut jitter = Vec::new();
        let mut rtt = Vec::new();
        let mut sample = |reports: &[RtcStats], tick: usize| {
            if let Some(worker) = &helper {
                worker.feedback(reports);
                return;
            }
            let link = desktop_budget::outgoing_link(reports);
            let kbps = link.map(|(rate, _)| rate);
            uplink.push(kbps.unwrap_or_default());
            if let Some(budget) = budget.as_mut() {
                let fast = video.capture.as_ref().unwrap().fast_screen_feedback();
                if let Some(bps) = budget.update(kbps, fast, reports).unwrap() {
                    eprintln!("AUDIO desktop={bps}bps at={}ms", tick * 500);
                }
            }
            if std::env::var_os("JUBBIO_TEST_FIXED_VIDEO").is_none() {
                video
                    .capture
                    .as_ref()
                    .unwrap()
                    .update_screen_budget(video.gpu_track.as_ref().unwrap(), reports, link)
                    .unwrap();
            }
        };
        // Preserve the original two-second warm-up for A/B comparisons.
        // Also exercise a viewer already polling when the link deteriorates.
        let early = std::env::var("JUBBIO_TEST_OBSERVE_STARTUP").as_deref() == Ok("1");
        for tick in 1..4 {
            tokio::time::sleep_until((impaired + Duration::from_millis(tick * 500)).into()).await;
            if early {
                let listener = receiver.get_stats().await.unwrap();
                microphones.observe(&listener.subscriber_stats, &listener.publisher_stats);
                screens
                    .observe(&receiver, &listener.subscriber_stats, &listener.publisher_stats)
                    .await;
            }
            sample(&read_sender().await.publisher_stats, tick as usize);
        }
        tokio::time::sleep_until(begin.into()).await;
        if let Some(p) = &projection { p.reset(); }
        let before = Sample::read(&mic).await;
        let other = Sample::read(&desktop).await;
        for tick in 0..=SECONDS * 2 {
            tokio::time::sleep_until((begin + Duration::from_millis(tick as u64 * 500)).into()).await;
            let now = Sample::read(&mic).await;
            eprintln!(
                "MIC tick={tick} received={} conceal={} silent={} jitter_ms={:.1} lost={}",
                now.packets,
                now.concealed,
                now.silent,
                now.jitter * 1000.,
                now.lost
            );
            jitter.push((now.jitter * 1000.).round() as u128);
            let stats = if on_sender {
                read_sender().await
            } else {
                receiver.get_stats().await.unwrap()
            };
            media_progress(&stats.publisher_stats, tick);
            media_progress(&stats.subscriber_stats, tick);
            if on_sender {
                let listener = receiver.get_stats().await.unwrap();
                media_progress(&listener.publisher_stats, tick);
                media_progress(&listener.subscriber_stats, tick);
                microphones.observe(&listener.subscriber_stats, &listener.publisher_stats);
                screens
                    .observe(&receiver, &listener.subscriber_stats, &listener.publisher_stats)
                    .await;
            } else {
                microphones.observe(&stats.subscriber_stats, &stats.publisher_stats);
                screens
                    .observe(&receiver, &stats.subscriber_stats, &stats.publisher_stats)
                    .await;
            }
            if tick < SECONDS * 2 {
                let sender_stats;
                let reports = if on_sender {
                    &stats.publisher_stats
                } else {
                    sender_stats = read_sender().await;
                    media_progress(&sender_stats.publisher_stats, tick);
                    &sender_stats.publisher_stats
                };
                sample(reports, tick + 4);
            }
            for s in stats.subscriber_stats.into_iter().chain(stats.publisher_stats) {
                if let RtcStats::CandidatePair(p) = s {
                    if p.candidate_pair.current_round_trip_time > 0. {
                        rtt.push((p.candidate_pair.current_round_trip_time * 1000.).round() as u128);
                    }
                }
            }
        }
        let after = Sample::read(&mic).await;
        after.report(&before, "mic");
        Sample::read(&desktop).await.report(&other, "desktop");
        rtt.sort_unstable();
        eprintln!("UPLINK estimate_kbps={uplink:?}");
        eprintln!(
            "PATH jitter50={} jitter95={} rtt={:?}..{:?}ms",
            percentile(&mut jitter, 50),
            percentile(&mut jitter, 95),
            rtt.first(),
            rtt.last()
        );
        (after.silent - before.silent) as f64 / 48.
    };
    let mut feedback_received = false;
    let feedback = async {
        while let Some(event) = events.recv().await {
            if let RoomEvent::DataReceived {
                payload,
                topic,
                participant: Some(p),
                ..
            } = event
            {
                if topic.as_deref() == Some(screen_repair::TOPIC)
                    && p.identity() == receiver.local_participant().identity()
                    && payload.as_slice() == screen.sid().as_str().as_bytes()
                {
                    feedback_received = true;
                    eprintln!("STALL received");
                    if let Some(worker) = &helper { worker.repair(); }
                    else { video.capture.as_ref().unwrap().repair_stalled_screen(); }
                }
            }
        }
    };
    let observe_with_feedback = async {
        tokio::select! {
            ms = observe => ms,
            _ = feedback => panic!("screen feedback channel closed"),
        }
    };
    let local_view = async move {
        let Some(mut preview) = preview else { return };
        let end = begin + Duration::from_secs(SECONDS as u64);
        let mut count = 0;
        let mut first_four = 0;
        let mut sizes = std::collections::BTreeMap::new();
        while let Ok(frame) = tokio::time::timeout_at(end.into(), preview.next()).await {
            let frame = frame.expect("local video ended early");
            let now = Instant::now();
            if now < begin {
                continue;
            }
            let size = (frame.buffer.width(), frame.buffer.height());
            assert!(size == (limits.width, limits.height) ||
                (limits.height == 1080 && matches!(size, (1600,900) | (1280,720) | (960,540) | (640,360))));
            *sizes.entry(size.1).or_insert(0) += 1;
            count += 1;
            if now < begin + Duration::from_secs(4) {
                first_four += 1;
            }
        }
        eprintln!(
            "LOCAL heights={sizes:?} fps={:.1} first_four_s={:.1}",
            count as f64 / SECONDS as f64,
            first_four as f64 / 4.
        );
        assert!(count > 0);
    };
    let silent_ms = tokio::time::timeout(Duration::from_secs(23), async {
        let (_, silent_ms, _, _) = tokio::join!(
            video.measure(stream, begin, "network", limits, SECONDS, restored),
            observe_with_feedback,
            scheduler,
            local_view
        );
        // Match the receiver's video window, excluding the extra second
        // captured by the speech collector for lag alignment.
        if let Some(p) = &projection { p.report(limits.height).await; }
        let pcm = m.await.unwrap();
        d.await.unwrap();
        std::fs::write(
            "target/net-received.pcm",
            pcm.into_iter().flat_map(i16::to_le_bytes).collect::<Vec<u8>>(),
        )
        .unwrap();
        silent_ms
    })
    .await
    .expect("media test timed out");
    drop(projection);
    for p in producers {
        p.abort();
        let _ = p.await;
    }
    if let Some(worker) = helper.as_mut() {
        let mut stats = Stats::default();
        let live = worker.merge(&mut stats);
        eprintln!("AUX worker live={live:?} outbound={} videos={}", stats.outbound_kbps, stats.videos.len());
        assert!(!stats.videos.is_empty() && stats.outbound_kbps > 0.);
    }
    // Cancel pending UDP deliveries before closing the peer. On Windows a
    // late packet to a closed port can surface as WSAECONNRESET on recv_from.
    stop.send(()).unwrap();
    let mut counts = media.await.unwrap();
    if let Some((signal, stop, packets)) = auxiliary {
        stop.send(()).unwrap();
        let extra = packets.await.unwrap();
        assert!(extra.seen > 100 && counts.seen > 100);
        eprintln!("AUX voice_packets={} share_packets={}", counts.seen, extra.seen);
        counts.seen += extra.seen;
        counts.lost += extra.lost;
        counts.back += extra.back;
        counts.late = counts.late.max(extra.late);
        counts.flows.extend(extra.flows);
        signal.abort();
        let _ = signal.await;
    }
    if let Some(worker) = helper.as_mut() {
        worker.close().await;
        assert!(worker.ended());
    }
    video.stop().await;
    let matched = microphones.matched();
    microphones.unsubscribe(&mic.sid().to_string());
    assert!(!microphones.matched());
    eprintln!("PIPE dispatch_ms={} late_ms={}", counts.dispatch, counts.late);
    for f in counts.flows.values() {
        eprintln!(
            "FLOW pt={} seen={} dropped={} missing={} ingress_gap_ms={}",
            f.pt, f.seen, f.dropped, f.missing, f.max_gap
        );
    }
    sender.close().await.unwrap();
    receiver.close().await.unwrap();
    eprintln!(
        "PATH seen={} dropped={} feedback={}",
        counts.seen, counts.lost, counts.back
    );
    assert!(
        counts.seen > 500 && counts.back > 0 && (profile.loss == 0 || counts.lost > 0),
        "impaired route was bypassed"
    );
    signaling.abort();
    let _ = signaling.await;
    assert!(matched, "microphone's inbound track ID did not match the subscription");
    assert!(screens.matched(), "screen was never found in the receiver RTP stats");
    screens.unsubscribe(screen.sid().as_str());
    assert!(!screens.matched());
    if profile.video_gap {
        assert!(counts.lost > 0, "the video gap was not injected");
        assert!(feedback_received, "screen repair request did not reach the publisher");
    }
    // Save the failing recording and release all resources first. The shared
    // fixture is a positive control for the old multi-second starvation bug.
    if shared == "none" {
        assert!(
            silent_ms < 1000.,
            "microphone starvation: {silent_ms:.1} ms of silent concealment"
        );
        assert!(
            counts.late < 200,
            "test relay overloaded, deadline missed by {} ms",
            counts.late
        );
    } else {
        assert!(
            silent_ms >= 1000.,
            "scheduler control did not starve the shared fixture"
        );
    }
}

#[test]
fn spike_profiles_separate_rtt_from_media_starvation() {
    let feedback = Profile::new("feedback");
    let media = Profile::new("spike");
    for ms in [0, 2999, 5500, 7000] {
        assert_eq!(feedback.spike_ms(ms, false), 0);
        assert_eq!(media.spike_ms(ms, true), 0);
    }
    for ms in [3000, 4000, 5499] {
        assert_eq!(feedback.spike_ms(ms, true), 0);
        assert_eq!(feedback.spike_ms(ms, false), 1400);
        assert_eq!(media.spike_ms(ms, true), 700);
        assert_eq!(media.spike_ms(ms, false), 700);
    }
    let stress = Profile::new("stress");
    assert!(stress.recovery && stress.spike);
    assert_eq!(stress.limit_kbps, Some(450));
}

#[test]
fn media_sequence_measurement_handles_wrap_and_duplicate_packets() {
    let mut f = Flow::default();
    for seq in [65534u16, 65535, 0, 0, 2] {
        let [a, b] = seq.to_be_bytes();
        f.receive(&[0x80, 63, a, b], Instant::now());
    }
    assert_eq!(f.missing, 1);
    assert_eq!(f.seen, 5);
}

#[test]
fn network_profiles_keep_delay_bounded_and_blackouts_local() {
    let clean = Profile::new("clean");
    let burst = Profile::new("burst");
    for t in 0..6000 {
        assert_eq!(clean.delay(t, t), 0);
        assert!(!clean.drop_packet(t, 0));
        assert!((55..=173).contains(&burst.delay(t, t)));
        assert_eq!(burst.drop_packet(t, 99), (1450..1530).contains(&(t % 3000)));
    }
    assert!(Profile::new("poor").drop_packet(0, 4));
    assert!(!Profile::new("poor").drop_packet(0, 5));
}

#[test]
#[ignore = "initializes the native media factory, run in isolation on Windows"]
fn audio_factory_teardown() {
    use webrtc_sys::peer_connection_factory::ffi::create_peer_connection_factory_with_options;
    use webrtc_sys::webrtc::ffi::MediaType;
    // Also drop before creating streams, as when cancelling a join.
    for (zero, cancel) in [(false, true), (true, false), (true, true), (false, false)] {
        let factory = create_peer_connection_factory_with_options(zero, false);
        assert!(!factory.is_null());
        let weak = factory.downgrade();
        assert_eq!(factory.zero_playout_delay_enabled(), zero);
        if !cancel {
            let caps = factory.rtp_sender_capabilities(MediaType::Audio);
            assert!(caps.codecs.iter().any(|c| c.name.eq_ignore_ascii_case("opus")));
        }
        // A receiver can disappear between the stats sample and the
        // synchronous lookup. A failed lookup must not retain the factory.
        let floor = Some(Duration::from_millis(90));
        assert!(!webrtc_sys::rtp_transceiver::set_audio_minimum_delay(floor, || {}));
        drop(factory);
        assert!(weak.upgrade().is_null());
    }
}
