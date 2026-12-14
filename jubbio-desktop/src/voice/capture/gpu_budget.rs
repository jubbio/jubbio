//! Budget one Windows H.264 screen sender. No microphone parameters or
//! audio capture settings are changed here.
use super::*;
use livekit::webrtc::stats::RtcStats;

const NORMAL_FLOOR: u32 = 550_000;
const SMALL_FLOOR: u32 = 180_000;

fn negotiated_high(stats: &[RtcStats]) -> Option<bool> {
    // The offer can contain both profiles. Only the codec selected for the
    // pre-encoded track may authorize the switch; never infer it from a camera.
    stats.iter().find_map(|stat| {
        let RtcStats::OutboundRtp(out) = stat else { return None };
        if !out.outbound.encoder_implementation.contains("pre-encoded passthrough") {
            return None;
        }
        stats.iter().find_map(|s| match s {
            RtcStats::Codec(c) if c.rtc.id == out.stream.codec_id => {
                let fmtp = c.codec.sdp_fmtp_line.to_ascii_lowercase();
                Some(
                    c.codec.mime_type.eq_ignore_ascii_case("video/h264")
                        && fmtp.split(';').any(|p| p.trim().starts_with("profile-level-id=6400")),
                )
            }
            _ => None,
        })
    })
}

pub(super) fn fast_share(limits: VideoLimits) -> bool {
    limits.height == 1080 && limits.fps >= 50
}

// If full-size IDRs keep getting lost, make the next reference smaller.
// Both size changes force an IDR in the native encoder. Expire on the
// capture clock even if the room stops delivering stats.
#[derive(Default)]
pub(super) struct ReferenceRecovery(Option<Instant>);

impl ReferenceRecovery {
    pub(super) fn output(&mut self, mut limits: VideoLimits, trigger: bool, now: Instant) -> VideoLimits {
        if !fast_share(limits) {
            self.0 = None;
        } else if trigger {
            self.0 = Some(now + Duration::from_millis(1500));
        }
        if self.0.is_some_and(|end| now < end) {
            limits.width = limits.width.min(1280);
            limits.height = 720;
        }
        limits
    }
}

// Hold new input before encoding, never discard a reference frame. A zero
// budget tells the native worker to resume with an IDR. Expire even if the
// next stats poll never arrives. Only fresh congestion can renew the hold.
#[derive(Default)]
pub(super) struct AudioBackoff(Option<Instant>);

impl AudioBackoff {
    pub(super) fn hold(&mut self, limits: VideoLimits, protected: bool, trigger: bool, now: Instant) -> bool {
        if !protected || !fast_share(limits) {
            self.0 = None;
        } else if trigger {
            self.0 = Some(now + Duration::from_millis(600));
        }
        self.0.is_some_and(|until| now < until)
    }
}

// A lower payload budget leaves room in the sender's pacing queue for
// video repairs. Never override a paused sender, or a tighter room limit.
pub(super) fn encoder_limits(mut limits: VideoLimits, bps: u32, protecting: bool) -> (VideoLimits, u32) {
    if !fast_share(limits) {
        return (limits, bps);
    }
    if protecting {
        limits.width = limits.width.min(640);
        limits.height = 360;
        (limits, bps.min(72_000))
    } else if bps <= NORMAL_FLOOR + 30_000 {
        (limits, bps.min(400_000))
    } else {
        (limits, bps)
    }
}

// The selected preset is always the ceiling. A stable rate deficit on a
// moving picture trades pixels for frame cadence; the 360p voice guard wins.
pub(super) fn fit_step(mut limits: VideoLimits, height: u32) -> VideoLimits {
    if height > 0 && height < limits.height && limits.fps >= 50 {
        limits.width = (limits.width * height / limits.height).max(2) & !1;
        limits.height = height;
    }
    limits
}

#[derive(Default)]
struct Ladder {
    height: u32,
    pending: u32,
    count: u8,
    recovery: u8,
}

impl Ladder {
    fn observe(&mut self, limits: VideoLimits, link: &Link) -> u32 {
        if !fast_share(limits) {
            *self = Self::default();
            return 0;
        }
        if self.recovery > 0 {
            self.recovery -= 1;
            return 0;
        }
        let Some(kbps) = link.uplink else {
            self.count = 0;
            return self.height;
        };
        let current = if self.height == 0 { limits.height } else { self.height };
        // A low actual byte count is normal for a still desktop. Use the
        // available target, not the payload rate, and ignore isolated spikes.
        let target = link.video_kbps.unwrap_or(kbps.saturating_sub(250)).min(kbps);
        let stressed =
            (link.qp.is_some_and(|q| q >= 38.) && target < 4600) || link.queue_ms > 55. || link.retries > 0.10;
        let rate = if stressed { target * 3 / 4 } else { target };
        let goal = match rate {
            0..=1099 => 540,
            1100..=2299 => 720,
            2300..=3499 => 900,
            _ => 1080,
        };
        let next = if goal < current && link.sending && (stressed || link.nacks > 0 || link.frames >= 8) {
            goal
        } else if goal > current
            && !stressed
            && link.audio_queue_ms < 30.
            && link.audio_loss < 0.025
            && link.nacks <= 2
            && link.retries < 0.04
        {
            // Separate up/down thresholds avoid repeated IDRs near a boundary.
            match rate {
                4600.. => 1080,
                2900.. => 900,
                1500.. => 720,
                _ => current,
            }
            .max(current)
        } else {
            current
        };
        if next == current {
            self.count = 0;
        } else {
            if self.pending != next {
                self.pending = next;
                self.count = 0;
            }
            self.count += 1;
            let needed = if next < current && rate < 1100 { 2 } else { 3 };
            if self.count >= needed {
                self.height = if next == limits.height { 0 } else { next };
                self.count = 0;
            }
        }
        self.height
    }
}

#[derive(Default)]
pub(super) struct VideoBudget {
    ladder: Ladder,
    audio: std::collections::HashMap<u32, (u64, f64)>,
    previous: Counters,
    caution: u8,
    last_queue: f64,
    applied: Option<(VideoLimits, u32)>,
    protecting: bool,
    healthy: u8,
    reports: u64,
    path_rtt: f64,
    audio_rtt: f64,
    last_sync: Option<Instant>,
    viewer_repair_until: Option<Instant>,
    failed_keys: u8,
    smaller_key_used: bool,
    viewer_stall: Option<Instant>,
    compact_until: Option<Instant>,
    verify_resize: bool,
    verify_small: bool,
    delayed_reports: u8,
}

#[derive(Default, Clone, Copy)]
struct Counters {
    frames: u32,
    qp: u64,
    bytes: u64,
    retries: u64,
    packets: u64,
    delay: f64,
    keys: u32,
    plis: u32,
    nacks: u32,
}

#[derive(Default)]
struct Link {
    frames: u32,
    video_kbps: Option<u32>,
    qp: Option<f64>,
    repeated_key: bool,
    audio_loss: f64,
    audio_queue_ms: f64,
    fresh_audio: bool,
    rtt: f64,
    path: f64,
    sync: bool,
    nacks: u32,
    sending: bool,
    retries: f64,
    queue_ms: f64,
    uplink: Option<u32>,
}

impl Link {
    fn voice_backlog(&self) -> bool {
        // Ping alone doesn't say that speech is blocked. Require either
        // actual audio send delay or corroborating loss and congestion.
        self.audio_queue_ms >= 80.
            || (self.audio_loss >= 0.30
                && (self.queue_ms >= 175.
                    || self.retries >= 0.50
                    || (self.fresh_audio && self.rtt.max(self.path) >= 500.)))
    }
}

impl VideoBudget {
    fn screen_step(&mut self, limits: VideoLimits, link: &Link) -> (u32, bool) {
        // The SFU can keep asking for keyframes while the first decodable
        // frame never reaches the viewer. Try one compact reference per
        // publication, only on a lossy adaptive stream with speech headroom.
        let now = Instant::now();
        if !fast_share(limits) {
            self.viewer_stall = None;
            self.compact_until = None;
        } else if self.compact_until.is_none()
            && self.viewer_stall.is_some_and(|expires| now < expires)
            && matches!(self.ladder.height, 540 | 720)
            && !self.protecting
            && link.sending
            && link.uplink.is_some_and(|rate| rate >= 500)
            && link.audio_queue_ms < 30.
            && link.queue_ms < 45.
            && link.rtt.max(link.path) < 350.
            && link.audio_loss < 0.12
            && link.retries < 0.25
            && (link.audio_loss >= 0.02 || link.retries >= 0.04)
        {
            self.compact_until = Some(now + Duration::from_millis(1400));
            self.viewer_stall = None;
            #[cfg(test)]
            eprintln!("STALL compact reference");
        }
        if self.compact_until.is_some_and(|end| now < end) {
            return (360, false);
        }
        let height = self.ladder.observe(limits, link);
        // A lost resize IDR can also strand the receiver at 900p/720p.
        // Reuse the existing bounded PLI+loss check at those sizes instead
        // of waiting for the bandwidth estimate to fall another step.
        if height != 540 && self.smaller_reference(limits, link) {
            if height == 0 {
                return (0, true);
            }
            self.ladder.height = 540;
            self.ladder.count = 0;
            return (540, false);
        }
        (height, false)
    }

    // A single PLI can be a new subscriber. Require repeated fresh
    // picture loss reports despite newly encoded keys, with real packet
    // loss and unblocked speech. Never cycle resolutions on a bad route.
    fn smaller_reference(&mut self, limits: VideoLimits, link: &Link) -> bool {
        if self.smaller_key_used {
            return false;
        }
        if !fast_share(limits)
            || self.protecting
            || !link.sending
            || link.uplink.is_none_or(|rate| rate < 500)
            || link.audio_loss >= 0.09
            || link.retries >= 0.25
            || link.queue_ms >= 35.
            || link.audio_queue_ms >= 30.
            || link.path.max(link.rtt) >= 350.
        {
            self.failed_keys = 0;
        } else if link.repeated_key && (link.nacks > 0 || link.retries > 0.) {
            self.failed_keys += 1;
        } else {
            self.failed_keys = self.failed_keys.saturating_sub(1);
        }
        self.smaller_key_used = self.failed_keys >= 3;
        self.smaller_key_used
    }

    fn accept_viewer_request(&mut self, now: Instant) -> bool {
        // A decoded-frame stall is stronger evidence than a NACK.
        // At full size allow a retry after one whole feedback interval.
        // Keep the longer guard on the protected low-rate stream.
        let cooldown = Duration::from_millis(if self.protecting { 900 } else { 500 });
        if self.viewer_repair_until.is_none_or(|end| now >= end)
            || self
                .last_sync
                .is_some_and(|key| now.saturating_duration_since(key) < cooldown)
        {
            return false;
        }
        self.viewer_repair_until = None;
        self.last_sync = Some(now);
        true
    }

    // Leave space for retransmission before the rate estimator reacts.
    // Keep the current dimensions and frame cadence until the normal
    // protection thresholds are crossed. Never raise a lower encoder rate.
    fn reserve_repairs(&mut self, limits: VideoLimits, link: &Link) -> bool {
        let rising = link.queue_ms >= 55. && link.queue_ms > self.last_queue + 25.;
        self.last_queue = link.queue_ms;
        if !fast_share(limits) || link.uplink.is_none() {
            self.caution = 0;
            return false;
        }
        let falling = self.protecting && self.path_rtt > 70. && link.path > 0. && link.path < self.path_rtt * 0.5;
        if falling && link.queue_ms < 50. && link.audio_loss < 0.12 {
            self.caution = 0;
        } else if (rising && (link.audio_loss >= 0.04 || link.retries >= 0.08))
            || (link.retries >= 0.20 && link.rtt.max(link.path) >= 85.)
            || (link.audio_loss >= 0.08 && link.retries >= 0.12)
        {
            self.caution = 3;
        } else {
            self.caution = self.caution.saturating_sub(1);
        }
        self.caution > 0
    }

    fn observe(&mut self, stats: &[RtcStats], route: Option<(u32, f64)>) -> Link {
        let mut link = Link {
            uplink: route.map(|(rate, _)| rate),
            path: route.map_or(0., |(_, rtt)| rtt),
            ..Default::default()
        };
        let mut reports = 0;
        self.audio.retain(|ssrc, _| {
            stats
                .iter()
                .any(|s| matches!(s, RtcStats::OutboundRtp(r) if r.stream.kind == "audio" && r.stream.ssrc == *ssrc))
        });
        for s in stats {
            match s {
                RtcStats::OutboundRtp(r) if r.stream.kind == "audio" => {
                    // Counters are per SSRC and reset on republish.
                    let sent = r.sent.packets_sent;
                    let delay = r.outbound.total_packet_send_delay;
                    if let Some((previous, elapsed)) = self.audio.insert(r.stream.ssrc, (sent, delay)) {
                        let packets = sent.saturating_sub(previous);
                        if packets >= 5 && delay >= elapsed {
                            link.audio_queue_ms = link.audio_queue_ms.max(1000. * (delay - elapsed) / packets as f64);
                        }
                    }
                }
                RtcStats::RemoteInboundRtp(r) if r.stream.kind == "audio" => {
                    reports += r.remote_inbound.round_trip_time_measurements;
                    link.rtt = link.rtt.max(r.remote_inbound.round_trip_time * 1000.);
                    link.audio_loss = link.audio_loss.max(r.remote_inbound.fraction_lost);
                }
                RtcStats::OutboundRtp(r)
                    if r.stream.kind == "video"
                        && r.outbound.encoder_implementation.contains("pre-encoded passthrough") =>
                {
                    let current = Counters {
                        frames: r.outbound.frames_encoded,
                        qp: r.outbound.qp_sum,
                        bytes: r.sent.bytes_sent,
                        retries: r.outbound.retransmitted_bytes_sent,
                        packets: r.sent.packets_sent,
                        delay: r.outbound.total_packet_send_delay,
                        keys: r.outbound.key_frames_encoded,
                        plis: r.outbound.pli_count,
                        nacks: r.outbound.nack_count,
                    };
                    let prior = std::mem::replace(&mut self.previous, current);
                    link.frames = current.frames.saturating_sub(prior.frames);
                    let qp = current.qp.saturating_sub(prior.qp);
                    if link.frames > 0 && qp > 0 {
                        link.qp = Some(qp as f64 / link.frames as f64);
                    }
                    let target = r.outbound.target_bitrate;
                    if target.is_finite() && target >= 1000. {
                        link.video_kbps = Some((target / 1000.) as u32);
                    }
                    let bytes = current.bytes.saturating_sub(prior.bytes);
                    let packets = current.packets.saturating_sub(prior.packets);
                    // Do not classify one late NACK on a static screen as congestion.
                    if bytes >= 12_000 {
                        link.retries = current.retries.saturating_sub(prior.retries) as f64 / bytes as f64;
                    }
                    link.sending = packets >= 15;
                    if link.sending {
                        link.queue_ms = 1000. * (current.delay - prior.delay).max(0.) / packets as f64;
                    }
                    if current.keys > prior.keys {
                        link.repeated_key = current.plis > prior.plis;
                        self.last_sync = Some(Instant::now());
                    }
                    link.nacks = current.nacks.saturating_sub(prior.nacks);
                    link.sync = link.sending
                        && link.nacks > 0
                        && self.last_sync.is_none_or(|t| t.elapsed() >= Duration::from_millis(900));
                }
                _ => {}
            }
        }
        link.fresh_audio = reports > self.reports;
        self.reports = reports;
        link
    }

    fn plan(&mut self, limits: VideoLimits, link: Link) -> (u32, bool) {
        // A viewer cannot force a keyframe on a static screen, a stale
        // route, or when doing so would compete with queued speech.
        let viewer_ready = fast_share(limits)
            && link.sending
            && link.queue_ms < 60.
            && link.audio_queue_ms < 30.
            && link.rtt.max(link.path) < 350.
            && link.audio_loss < 0.15
            && link.retries < 0.25;
        // Losing the first full-size IDR can leave the decoder displaying
        // its old 360p reference until the next GOP. Allow one more IDR
        // after a lossy resize, even if the first one was recently encoded.
        let resize = std::mem::take(&mut self.verify_resize)
            && link.audio_loss < 0.12
            && (link.retries > 0. || link.audio_loss > 0.);
        // The SFU can stop forwarding a damaged reference chain while
        // packets are still being encoded. Several fresh NACKs in one
        // sample matter even if the retransmitted byte count is tiny.
        // Small groups of NACKs are routine at 5% loss. Let RTX handle
        // them unless the viewer actually reports a stalled decoder.
        let missing_reference = link.nacks >= 7
            && link.audio_loss >= 0.02
            && link.rtt.max(link.path) < 350.
            && link.queue_ms < 35.
            && link.audio_queue_ms < 30.
            && link.uplink.is_some_and(|kbps| kbps >= 500);
        let repair = link.sync && (link.retries > 0.12 || link.audio_loss >= 0.09 || missing_reference);
        let drained = self.delayed_reports > 0 && link.audio_loss < 0.08 && link.retries < 0.1;
        let refresh = (resize || repair || drained) && link.queue_ms < 60.;
        let was_small = self.protecting;
        // An empty video queue during a feedback blackout is not proof
        // that the receiver has room for another keyframe.
        let check_small = std::mem::take(&mut self.verify_small)
            && link.fresh_audio
            && link.rtt.max(link.path) < 500.
            && link.queue_ms < 45.
            && link.audio_loss < 0.12
            && link.retries < 0.20
            && (link.audio_loss > 0. || link.retries > 0.);
        // Only repair an established low-rate stream on fresh audio
        // feedback. A pause or resize already causes an IDR on resume.
        let steady = if was_small {
            self.applied == Some((limits, SMALL_FLOOR))
                && link.uplink.is_some_and(|rate| rate >= 180)
                && link.fresh_audio
                && link.rtt > 0.
                && link.audio_loss < 0.08
                && link.queue_ms < 30.
                && link.retries < 0.12
        } else {
            link.uplink.is_some_and(|rate| rate >= 500)
        };
        let minimum = self.decide(limits, link);
        let unchanged = was_small == self.protecting && minimum > 0;
        self.viewer_repair_until = (viewer_ready && steady && unchanged && !refresh && !check_small)
            .then(|| Instant::now() + Duration::from_millis(700));
        self.verify_resize = was_small && !self.protecting && minimum > 0;
        // A lost first 360p keyframe is just as disruptive as a lost
        // resize back to HD. Allow a single retry on a draining queue.
        if self.protecting && minimum == SMALL_FLOOR {
            self.verify_small = self.applied.is_none_or(|(_, old)| old != SMALL_FLOOR);
            return (minimum, check_small && !self.verify_small);
        }
        (minimum, refresh && minimum > 0 && !self.protecting && !was_small)
    }

    fn decide(&mut self, limits: VideoLimits, link: Link) -> u32 {
        if !fast_share(limits) {
            self.protecting = false;
            self.delayed_reports = 0;
            self.healthy = 0;
            self.path_rtt = 0.;
            self.audio_rtt = 0.;
            return 0;
        }
        if link.voice_backlog() {
            self.delayed_reports = 0;
            self.protecting = true;
            self.healthy = 0;
            if link.path > 0. {
                self.path_rtt = link.path;
            }
            if link.fresh_audio && link.rtt > 0. {
                self.audio_rtt = link.rtt;
            }
            return 0;
        }
        let Some(kbps) = link.uplink else {
            self.healthy = 0;
            self.delayed_reports = 0;
            return 0;
        };
        // Delayed NACKs can arrive together just after a long RTT spike.
        // Avoid two resizes within one second on a still-usable route.
        // A real speech backlog above always takes priority.
        if !self.protecting
            && link.path >= 500.
            && kbps >= 550
            && link.audio_loss < 0.30
            && link.queue_ms < 350.
            && (link.retries >= 0.38 || (self.delayed_reports > 0 && link.audio_loss >= 0.20))
            && self.delayed_reports < 2
        {
            self.delayed_reports += 1;
            return NORMAL_FLOOR.min(limits.bitrate.saturating_mul(1000));
        }
        self.delayed_reports = 0;
        // An application-limited 360p stream can leave WebRTC's uplink
        // estimate stuck. An independent RTT drop can reveal recovery first.
        // Ignore missing (zero) RTT and don't jump out of an overloaded queue.
        let faster = |old: f64, new: f64| old.is_finite() && old > 70. && new > 0. && new < old * 0.5;
        let recovered = self.protecting
            && link.audio_loss < 0.19
            && link.queue_ms < 160.
            && link.retries < 0.20
            && (faster(self.path_rtt, link.path) || (link.fresh_audio && faster(self.audio_rtt, link.rtt)));
        self.path_rtt = link.path;
        self.audio_rtt = link.rtt;
        let congested = kbps < 90
            || (kbps < 450 && link.queue_ms >= 100. && (link.audio_loss >= 0.08 || link.retries >= 0.20))
            || link.audio_loss >= 0.20
            || link.retries >= 0.38
            || link.queue_ms > 220.
            || (kbps < 160 && link.audio_loss >= 0.02);
        if recovered {
            self.protecting = false;
            self.healthy = 0;
        } else if congested {
            self.protecting = true;
            self.healthy = 0;
        } else if self.protecting {
            // A half-second poll can see the same RTCP report twice.
            let quiet = link.fresh_audio && link.audio_loss < 0.015 && link.retries < 0.025 && link.queue_ms < 45.;
            let spare = kbps >= 550
                && link.audio_loss < 0.12
                && link.retries < 0.20
                && link.queue_ms < 100.
                && (link.fresh_audio || link.sending);
            if quiet || spare {
                self.healthy += 1;
                if self.healthy >= 2 {
                    self.protecting = false;
                    self.healthy = 0;
                }
            } else if link.fresh_audio || link.retries >= 0.20 || link.queue_ms >= 100. {
                self.healthy = 0;
            }
        }

        // The transport needs headroom for an IDR and retransmits. Keep
        // actual encoded payload below that rate, including at 360p.
        let floor = if !self.protecting {
            NORMAL_FLOOR
        } else if link.audio_loss < 0.19 && link.queue_ms < 175. && link.retries < 0.38 && kbps >= 90 {
            SMALL_FLOOR
        } else {
            0
        };
        floor.min(limits.bitrate.saturating_mul(1000))
    }
}

impl Capture {
    pub(crate) fn repair_stalled_screen(&self) {
        let Some((control, _)) = &self.gpu else { return };
        if !fast_share(self.live.output.current()) {
            return;
        }
        let mut budget = control.budget.lock().unwrap_or_else(|p| p.into_inner());
        budget.viewer_stall = Some(Instant::now() + Duration::from_millis(1050));
        if budget.accept_viewer_request(Instant::now()) {
            self.request_key();
            #[cfg(test)]
            eprintln!("STALL accepted");
        }
    }

    pub(crate) fn fast_screen_feedback(&self) -> bool {
        let limits = self.live.output.current();
        self.gpu.is_some() && fast_share(limits)
    }

    pub(crate) fn update_screen_budget(
        &self,
        track: &LocalVideoTrack,
        stats: &[RtcStats],
        route: Option<(u32, f64)>,
    ) -> Result<(), String> {
        let Some((control, _)) = &self.gpu else { return Ok(()) };
        let limits = self.live.output.current();
        let mut budget = control.budget.lock().unwrap_or_else(|p| p.into_inner());
        let link = budget.observe(stats, route);
        if let Some(high) = negotiated_high(stats) {
            control.high.store(high, Ordering::Release);
        }
        let (height, smaller_key) = budget.screen_step(limits, &link);
        #[cfg(test)]
        if height != control.adaptive_height.load(Ordering::Acquire) {
            eprintln!("HD step={height} target={:?} qp={:?}", link.video_kbps, link.qp);
        }
        control.adaptive_height.store(height, Ordering::Release);
        if smaller_key {
            control.smaller_key.store(true, Ordering::Release);
            #[cfg(test)]
            eprintln!("VIDEO smaller_reference");
        }
        let caution = budget.reserve_repairs(limits, &link);
        control
            .reserve_repairs
            .store(caution || height == 360, Ordering::Relaxed);
        #[cfg(test)]
        if caution && !budget.protecting {
            eprintln!("RESERVE repairs");
        }
        let relieve = fast_share(limits) && link.voice_backlog();
        #[cfg(test)]
        if relieve {
            eprintln!(
                "RELIEF audio_queue_ms={:.1} loss={:.2} video_queue_ms={:.1}",
                link.audio_queue_ms, link.audio_loss, link.queue_ms
            );
        }
        #[cfg(test)]
        eprintln!(
            "LINK up={:?} loss={:.2} retries={:.2} queue={:.1}ms rtt={:.0} fresh={} path={:.0}",
            link.uplink, link.audio_loss, link.retries, link.queue_ms, link.rtt, link.fresh_audio, link.path
        );
        // Proactively end a damaged reference chain only on a moving
        // screen with recent NACKs. Never stack refreshes on a busy pacer.
        let was_protected = budget.protecting;
        let (minimum, refresh) = budget.plan(limits, link);
        if was_protected && !budget.protecting {
            // An idle sender can still have a stale 550 kbps estimate when
            // RTT recovers. Let the existing recovery probe try the selected
            // size, without increasing its bitrate or bypassing audio protection.
            budget.ladder = Ladder {
                recovery: 4,
                ..Default::default()
            };
            control.adaptive_height.store(0, Ordering::Release);
        }
        if refresh {
            budget.last_sync = Some(Instant::now());
            self.request_key();
            #[cfg(test)]
            eprintln!("VIDEO refresh");
        }
        control.protecting.store(budget.protecting, Ordering::Relaxed);
        control.relieve_audio.store(relieve, Ordering::Release);
        if budget.applied == Some((limits, minimum)) {
            return Ok(());
        }
        if minimum > 0 || budget.applied.is_some_and(|(_, floor)| floor > 0) {
            let apply = || {
                webrtc_sys::rtp_sender::with_video_min_bitrate(minimum, || {
                    track.set_encoding_limits(u64::from(limits.bitrate) * 1000, f64::from(limits.fps))
                })
            };
            if let Err(error) = apply() {
                let msg = error.to_string();
                if !msg.contains("transactionId") && !msg.contains("getParameters()") {
                    return Err(msg);
                }
                apply().map_err(|e| e.to_string())?;
            }
            #[cfg(test)]
            eprintln!("VIDEO minimum={minimum}");
            if minimum > 0 && (budget.protecting || budget.applied.is_some_and(|(_, old)| old < minimum)) {
                // SetRates is delivered via the next submitted frame.
                self.request_key();
            }
        }
        budget.applied = Some((limits, minimum));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> VideoLimits {
        VideoLimits::new(1920, 1080, 60, 8000)
    }

    #[test]
    fn confirmed_loss_allows_one_short_reference_with_audio_headroom() {
        let mut b = VideoBudget::default();
        b.ladder.height = 540;
        let moving = || Link {
            sending: true,
            retries: 0.05,
            ..sample(900, 0.05)
        };
        let stalled = || Some(Instant::now() + Duration::from_secs(1));
        assert_eq!(b.screen_step(full(), &moving()), (540, false));
        b.viewer_stall = stalled();
        for blocked in [
            Link {
                audio_queue_ms: 45.,
                ..moving()
            },
            Link { path: 450., ..moving() },
            Link {
                audio_loss: 0.3,
                ..moving()
            },
            Link {
                sending: false,
                ..moving()
            },
            Link {
                uplink: None,
                ..moving()
            },
            Link {
                audio_loss: 0.,
                retries: 0.,
                ..moving()
            },
        ] {
            assert_eq!(b.screen_step(full(), &blocked), (540, false));
        }
        assert_eq!(b.screen_step(full(), &moving()), (360, false));
        b.compact_until = Some(Instant::now() - Duration::from_millis(1));
        b.viewer_stall = stalled();
        assert_eq!(b.screen_step(full(), &moving()), (540, false));
        assert_eq!(
            b.screen_step(VideoLimits::new(1280, 720, 5, 800), &moving()),
            (0, false)
        );
    }

    #[test]
    fn ladder_holds_static_and_transient_samples_and_recovers_without_oscillation() {
        let mut ladder = Ladder::default();
        let moving = |kbps| Link {
            frames: 28,
            sending: true,
            ..sample(kbps, 0.)
        };
        for _ in 0..6 {
            assert_eq!(ladder.observe(full(), &sample(700, 0.)), 0);
        }
        assert_eq!(ladder.observe(full(), &moving(800)), 0);
        assert_eq!(ladder.observe(full(), &moving(6000)), 0);
        for (rate, expected) in [
            (3100, 900),
            (2200, 720),
            (900, 540),
            (1450, 540),
            (2600, 720),
            (3500, 900),
            (5400, 0),
        ] {
            for _ in 0..3 {
                ladder.observe(full(), &moving(rate));
            }
            assert_eq!(ladder.height, expected);
        }
        let small = fit_step(full(), 540);
        assert_eq!((small.width, small.height, small.fps), (960, 540, 60));
        assert_eq!(fit_step(small, 900), small);
        let text = VideoLimits::new(1280, 720, 5, 1500);
        assert_eq!(fit_step(text, 540), text);
        assert_eq!(ladder.observe(text, &moving(900)), 0);
    }

    #[test]
    fn failed_keys_at_an_intermediate_size_get_one_smaller_reference() {
        let mut budget = VideoBudget::default();
        budget.ladder.height = 720;
        let broken = Link {
            sending: true,
            repeated_key: true,
            nacks: 4,
            ..sample(2100, 0.05)
        };
        assert_eq!(budget.screen_step(full(), &broken), (720, false));
        assert_eq!(budget.screen_step(full(), &broken), (720, false));
        assert_eq!(budget.screen_step(full(), &broken), (540, false));
        assert!(budget.smaller_key_used);
        assert_eq!(budget.screen_step(full(), &broken), (540, false));
    }

    #[test]
    fn resolution_does_not_bounce_up_during_retransmission_or_override_voice() {
        let mut ladder = Ladder {
            height: 720,
            ..Default::default()
        };
        let mut link = Link {
            frames: 30,
            sending: true,
            nacks: 6,
            ..sample(5300, 0.05)
        };
        for _ in 0..8 {
            assert_eq!(ladder.observe(full(), &link), 720);
        }
        link.nacks = 0;
        link.audio_loss = 0.;
        for _ in 0..3 {
            ladder.observe(full(), &link);
        }
        assert_eq!(ladder.height, 0);
        let (voice, _) = encoder_limits(full(), 160_000, true);
        assert_eq!(fit_step(voice, 720), voice);
    }

    #[test]
    fn reserve_precedes_congestion_and_expires_on_clear_feedback() {
        let mut b = VideoBudget::default();
        let mut link = sample(800, 0.04);
        link.path = 200.;
        assert!(!b.reserve_repairs(full(), &link));
        link.queue_ms = 65.;
        assert!(b.reserve_repairs(full(), &link));
        assert!(b.reserve_repairs(full(), &link));
        assert!(b.reserve_repairs(full(), &link));
        assert!(!b.reserve_repairs(full(), &link));
        link.retries = 0.14;
        assert!(!b.reserve_repairs(full(), &link));
        link.retries = 0.21;
        assert!(b.reserve_repairs(full(), &link));
        assert!(!b.reserve_repairs(VideoLimits::default(), &link));
        assert!(!b.reserve_repairs(full(), &Link::default()));
    }

    #[test]
    fn first_clear_sample_after_backlog_can_restore_full_size() {
        let mut b = VideoBudget::default();
        let stalled = Link {
            path: 700.,
            queue_ms: 190.,
            ..sample(200, 0.45)
        };
        assert_eq!(b.decide(full(), stalled), 0);
        let clear = Link {
            path: 55.,
            ..sample(250, 0.04)
        };
        assert_eq!(b.decide(full(), clear), NORMAL_FLOOR);
    }

    #[test]
    fn delayed_repairs_get_at_most_two_polls_unless_audio_is_blocked() {
        let mut b = VideoBudget::default();
        let late = || Link {
            path: 1200.,
            retries: 0.60,
            queue_ms: 100.,
            ..sample(550, 0.24)
        };
        for _ in 0..2 {
            assert_eq!(b.decide(full(), late()), NORMAL_FLOOR);
        }
        assert_eq!(b.decide(full(), late()), 0);
        assert!(b.protecting);
        for blocked in [
            Link {
                audio_queue_ms: 85.,
                ..late()
            },
            Link {
                audio_loss: 0.40,
                ..late()
            },
            Link {
                uplink: Some(150),
                ..late()
            },
        ] {
            assert_eq!(VideoBudget::default().decide(full(), blocked), 0);
        }
        let mut b = VideoBudget::default();
        b.plan(full(), late());
        assert_eq!(b.plan(full(), sample(550, 0.02)), (NORMAL_FLOOR, true));
        assert_eq!(b.plan(full(), sample(550, 0.02)), (NORMAL_FLOOR, false));
    }

    #[test]
    fn low_rate_retry_is_once_per_transition_and_skips_busy_audio() {
        for (queue_ms, fresh_audio, rtt, retry) in [
            (5., true, 120., true),
            (60., true, 120., false),
            (5., false, 120., false),
            (5., true, 820., false),
        ] {
            let mut b = VideoBudget::default();
            assert_eq!(b.plan(full(), sample(200, 0.44)), (0, false));
            assert_eq!(b.plan(full(), sample(180, 0.07)), (SMALL_FLOOR, false));
            b.applied = Some((full(), SMALL_FLOOR));
            let low = Link {
                queue_ms,
                fresh_audio,
                rtt,
                ..sample(180, 0.06)
            };
            assert_eq!(b.plan(full(), low), (SMALL_FLOOR, retry));
            assert_eq!(b.plan(full(), sample(180, 0.06)), (SMALL_FLOOR, false));
        }
    }

    fn sample(kbps: u32, loss: f64) -> Link {
        Link {
            uplink: Some(kbps),
            fresh_audio: true,
            audio_loss: loss,
            ..Default::default()
        }
    }

    #[test]
    fn backlog_stops_video_briefly_and_never_blocks_a_changed_profile() {
        let mut hold = AudioBackoff::default();
        let t = Instant::now();
        assert!(hold.hold(full(), true, true, t));
        assert!(hold.hold(full(), true, false, t + Duration::from_millis(599)));
        assert!(!hold.hold(full(), true, false, t + Duration::from_millis(600)));
        assert!(hold.hold(full(), true, true, t));
        assert!(!hold.hold(full(), false, false, t));
        assert!(!hold.hold(full(), true, false, t));
        for other in [
            VideoLimits::default(),
            VideoLimits { height: 360, ..full() },
            VideoLimits { fps: 30, ..full() },
        ] {
            assert!(!hold.hold(other, true, true, t));
        }
    }

    #[test]
    fn audio_queue_uses_per_stream_deltas_and_handles_republish() {
        use livekit::webrtc::stats::OutboundRtpStats;
        let mut b = VideoBudget::default();
        let audio = |ssrc, packets, delay| {
            let mut r = OutboundRtpStats::default();
            r.stream.kind = "audio".into();
            r.stream.ssrc = ssrc;
            r.sent.packets_sent = packets;
            r.outbound.total_packet_send_delay = delay;
            RtcStats::OutboundRtp(r)
        };
        assert!(!b.observe(&[audio(1, 40, 1.), audio(2, 25, 0.)], None).voice_backlog());
        let congested = b.observe(&[audio(2, 50, 0.), audio(1, 50, 2.)], None);
        assert_eq!(congested.audio_queue_ms, 100.);
        assert!(congested.voice_backlog());
        assert_eq!(b.decide(full(), congested), 0);
        assert!(b.protecting);
        assert!(!b.observe(&[audio(1, 5, 0.)], None).voice_backlog());
        assert!(!b.observe(&[audio(2, 70, 30.)], None).voice_backlog());
    }

    #[test]
    fn delayed_feedback_alone_does_not_suspend_video() {
        for loss in [0., 0.15, 0.29] {
            assert!(!Link {
                rtt: 1506.,
                ..sample(600, loss)
            }
            .voice_backlog());
        }
        assert!(Link {
            rtt: 1506.,
            ..sample(600, 0.33)
        }
        .voice_backlog());
        assert!(!Link {
            rtt: 1506.,
            fresh_audio: false,
            ..sample(600, 0.33)
        }
        .voice_backlog());
        assert!(Link {
            queue_ms: 434.,
            ..sample(275, 0.48)
        }
        .voice_backlog());
        assert!(Link {
            retries: 0.63,
            ..sample(550, 0.33)
        }
        .voice_backlog());
    }

    #[test]
    fn keeps_pacing_headroom_without_raising_the_payload_cap() {
        let mut b = VideoBudget::default();
        assert_eq!(b.decide(full(), sample(415, 0.09)), NORMAL_FLOOR);
        assert_eq!(
            b.decide(VideoLimits { bitrate: 230, ..full() }, sample(450, 0.)),
            230_000
        );
        assert_eq!(encoder_limits(full(), NORMAL_FLOOR, false), (full(), 400_000));
        let (small, bps) = encoder_limits(full(), SMALL_FLOOR, true);
        assert_eq!((small.width, small.height, small.fps, bps), (640, 360, 60, 72_000));
        for cap in [0, 64_000] {
            for protected in [true, false] {
                assert_eq!(encoder_limits(full(), cap, protected).1, cap);
            }
        }
        for limits in [
            VideoLimits::default(),
            VideoLimits { fps: 30, ..full() },
            VideoLimits::new(3840, 2160, 60, 16000),
        ] {
            assert_eq!(b.decide(limits, sample(95, 0.35)), 0);
            assert!(!b.protecting);
            assert_eq!(encoder_limits(limits, 440_000, true), (limits, 440_000));
        }
    }

    #[test]
    fn releases_reservation_on_critical_congestion_and_stages_recovery() {
        for bad in [
            sample(600, 0.23),
            sample(70, 0.04),
            Link {
                retries: 0.45,
                ..sample(650, 0.)
            },
            Link {
                queue_ms: 250.,
                ..sample(650, 0.)
            },
        ] {
            let mut b = VideoBudget::default();
            assert_eq!(b.decide(full(), sample(650, 0.07)), NORMAL_FLOOR);
            assert_eq!(b.decide(full(), bad), 0);
            assert!(b.protecting);
            assert_eq!(b.decide(full(), sample(800, 0.04)), SMALL_FLOOR);
            assert_eq!(b.decide(full(), Link::default()), 0);
            assert_eq!(b.decide(full(), sample(800, 0.04)), SMALL_FLOOR);
            assert_eq!(b.decide(full(), sample(800, 0.04)), NORMAL_FLOOR);
            assert!(!b.protecting);
        }
    }

    #[test]
    fn one_followup_after_lossy_resize_and_none_on_a_backlogged_link() {
        for (queue_ms, retry) in [(10., true), (100., false)] {
            let mut b = VideoBudget::default();
            b.plan(
                full(),
                Link {
                    path: 160.,
                    ..sample(110, 0.4)
                },
            );
            assert_eq!(
                b.plan(
                    full(),
                    Link {
                        path: 35.,
                        ..sample(330, 0.04)
                    }
                ),
                (NORMAL_FLOOR, false)
            );
            assert_eq!(
                b.plan(
                    full(),
                    Link {
                        queue_ms,
                        ..sample(550, 0.04)
                    }
                )
                .1,
                retry
            );
            assert!(!b.plan(full(), sample(550, 0.04)).1);
        }
    }

    #[test]
    fn small_viewer_repairs_require_an_established_stream_and_fresh_voice_reports() {
        let current = || Link {
            sending: true,
            rtt: 132.,
            ..sample(180, 0.02)
        };
        for (link, allowed) in [
            (current(), true),
            (
                Link {
                    fresh_audio: false,
                    ..current()
                },
                false,
            ),
            (Link { rtt: 835., ..current() }, false),
            (
                Link {
                    audio_queue_ms: 45.,
                    ..current()
                },
                false,
            ),
            (
                Link {
                    audio_loss: 0.25,
                    ..current()
                },
                false,
            ),
        ] {
            let mut b = VideoBudget {
                protecting: true,
                ..Default::default()
            };
            b.plan(full(), current());
            assert!(!b.accept_viewer_request(Instant::now()));
            b.applied = Some((full(), SMALL_FLOOR));
            // The first follow-up already requests the resize IDR.
            assert!(b.plan(full(), current()).1);
            assert!(!b.accept_viewer_request(Instant::now()));
            b.plan(full(), link);
            assert_eq!(b.accept_viewer_request(Instant::now()), allowed);
        }
    }

    #[test]
    fn repeated_failed_keys_get_one_bounded_recovery_without_affecting_voice() {
        let mut budget = VideoBudget::default();
        let bad = || Link {
            sending: true,
            repeated_key: true,
            nacks: 2,
            ..sample(550, 0.05)
        };
        for _ in 0..4 {
            assert!(!budget.smaller_reference(
                full(),
                &Link {
                    audio_queue_ms: 70.,
                    ..bad()
                }
            ));
            assert!(!budget.smaller_reference(full(), &Link { nacks: 0, ..bad() }));
        }
        for n in 1..10 {
            assert_eq!(budget.smaller_reference(full(), &bad()), n == 3);
        }
        let mut recovery = ReferenceRecovery::default();
        let t = Instant::now();
        assert_eq!(recovery.output(full(), false, t), full());
        let reduced = recovery.output(full(), true, t);
        assert_eq!((reduced.width, reduced.height, reduced.fps), (1280, 720, 60));
        assert_eq!(recovery.output(full(), false, t + Duration::from_secs(1)), reduced);
        assert_eq!(recovery.output(full(), false, t + Duration::from_millis(1500)), full());
        recovery.output(full(), true, t);
        let small = VideoLimits::new(640, 360, 60, 8000);
        assert_eq!(recovery.output(small, false, t), small);
        assert_eq!(recovery.output(full(), false, t), full());
    }

    #[test]
    fn confirmed_stall_can_retry_before_the_next_proactive_refresh() {
        let now = Instant::now();
        for protecting in [false, true] {
            let mut b = VideoBudget {
                protecting,
                viewer_repair_until: Some(now + Duration::from_millis(700)),
                last_sync: Some(now),
                ..Default::default()
            };
            assert!(!b.accept_viewer_request(now + Duration::from_millis(499)));
            assert_eq!(b.accept_viewer_request(now + Duration::from_millis(550)), !protecting);
            assert!(!b.accept_viewer_request(now + Duration::from_millis(650)));
        }
    }

    #[test]
    fn all_viewers_share_the_same_cooldown_and_voice_guard() {
        let mut b = VideoBudget::default();
        let moving = || Link {
            sending: true,
            ..sample(550, 0.05)
        };
        b.plan(full(), moving());
        let now = Instant::now();
        assert!(b.accept_viewer_request(now));
        assert!(!b.accept_viewer_request(now));
        b.plan(full(), moving());
        assert!(!b.accept_viewer_request(now + Duration::from_millis(400)));
        assert!(!b.accept_viewer_request(now + Duration::from_secs(2)));
        for link in [
            sample(550, 0.),
            Link {
                audio_queue_ms: 60.,
                ..moving()
            },
            Link { path: 850., ..moving() },
            Link {
                queue_ms: 80.,
                ..moving()
            },
        ] {
            let mut b = VideoBudget::default();
            b.plan(full(), link);
            assert!(!b.accept_viewer_request(Instant::now()));
        }
    }

    #[test]
    fn several_nacks_can_repair_small_packets_only_when_speech_has_room() {
        let lost = || Link {
            sync: true,
            nacks: 7,
            path: 150.,
            ..sample(550, 0.05)
        };
        let may_retry = |link| VideoBudget::default().plan(full(), link).1;
        assert!(may_retry(lost()));
        assert!(!may_retry(Link { nacks: 4, ..lost() }));
        assert!(!may_retry(Link { nacks: 1, ..lost() }));
        assert!(!may_retry(Link { sync: false, ..lost() }));
        assert!(!may_retry(Link {
            queue_ms: 45.,
            ..lost()
        }));
        assert!(!may_retry(Link {
            audio_queue_ms: 35.,
            ..lost()
        }));
        assert!(!may_retry(Link { path: 750., ..lost() }));
        assert!(!may_retry(Link {
            uplink: Some(230),
            ..lost()
        }));
    }

    #[test]
    fn sync_requires_new_nacks_motion_and_no_recent_keyframe() {
        use livekit::webrtc::stats::OutboundRtpStats;
        let mut b = VideoBudget::default();
        let mut observe = |packets, nacks, keys| {
            let mut r = OutboundRtpStats::default();
            r.stream.kind = "video".into();
            r.outbound.encoder_implementation = "LiveKit pre-encoded passthrough".into();
            r.sent.packets_sent = packets;
            r.outbound.nack_count = nacks;
            r.outbound.key_frames_encoded = keys;
            b.observe(&[RtcStats::OutboundRtp(r)], Some((550, 120.))).sync
        };
        assert!(!observe(1, 1, 0));
        assert!(!observe(30, 1, 0));
        assert!(observe(60, 3, 0));
        assert!(!observe(90, 4, 1));
        assert!(!observe(120, 5, 1));
    }

    #[test]
    fn one_quiet_audio_report_cannot_be_counted_twice() {
        let mut b = VideoBudget::default();
        assert_eq!(b.decide(full(), sample(260, 0.57)), 0);
        assert_eq!(b.decide(full(), sample(134, 0.)), SMALL_FLOOR);
        for _ in 0..3 {
            assert_eq!(
                b.decide(
                    full(),
                    Link {
                        uplink: Some(210),
                        ..Link::default()
                    }
                ),
                SMALL_FLOOR
            );
        }
        assert_eq!(b.decide(full(), sample(184, 0.)), NORMAL_FLOOR);
        assert!(!b.protecting);
    }

    #[test]
    fn fresh_rtt_drop_can_restore_full_size_before_the_estimate_rises() {
        for (path, rtt) in [(30., 155.), (150., 32.)] {
            let mut b = VideoBudget::default();
            assert_eq!(
                b.decide(
                    full(),
                    Link {
                        path: 150.,
                        rtt: 155.,
                        ..sample(180, 0.38)
                    }
                ),
                0
            );
            assert_eq!(
                b.decide(
                    full(),
                    Link {
                        path,
                        rtt,
                        ..sample(180, 0.04)
                    }
                ),
                NORMAL_FLOOR
            );
            assert!(!b.protecting);
        }
    }

    #[test]
    fn missing_rtt_or_continuing_congestion_cannot_trigger_fast_recovery() {
        for next in [
            sample(180, 0.05),
            Link {
                path: 20.,
                ..sample(180, 0.24)
            },
            Link {
                rtt: 20.,
                queue_ms: 220.,
                ..sample(180, 0.01)
            },
            Link {
                rtt: 20.,
                fresh_audio: false,
                ..sample(180, 0.01)
            },
            Link {
                path: 20.,
                retries: 0.45,
                ..sample(180, 0.01)
            },
        ] {
            let mut b = VideoBudget::default();
            b.decide(
                full(),
                Link {
                    path: 150.,
                    rtt: 155.,
                    ..sample(180, 0.45)
                },
            );
            b.decide(full(), next);
            assert!(b.protecting);
        }
    }
}
