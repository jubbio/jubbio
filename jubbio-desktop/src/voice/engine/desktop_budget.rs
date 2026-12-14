//! Free bandwidth for speech first when the screen publisher's uplink shrinks.
//! Never replace either track or change the channel's microphone bitrate.
use livekit::prelude::LocalAudioTrack;
use livekit::webrtc::stats::RtcStats;

const FULL: u64 = livekit::options::audio::MUSIC_HIGH_QUALITY_STEREO.encoding.max_bitrate;
const REDUCED: u64 = 80_000;
const LOW: u64 = 48_000;
const EMERGENCY: u64 = 32_000;

// Only use the selected route. A previous candidate may still report a
// successful state and a high rate after a network handover.
pub(super) fn outgoing_link(stats: &[RtcStats]) -> Option<(u32, f64)> {
    let id = stats.iter().find_map(|s| match s {
        RtcStats::Transport(t) if !t.transport.selected_candidate_pair_id.is_empty() => {
            Some(&t.transport.selected_candidate_pair_id)
        }
        _ => None,
    })?;
    stats.iter().find_map(|s| match s {
        RtcStats::CandidatePair(p) if &p.rtc.id == id => {
            let bps = p.candidate_pair.available_outgoing_bitrate;
            let rtt_ms = p.candidate_pair.current_round_trip_time * 1000.;
            (bps.is_finite() && bps > 0.).then_some(((bps / 1000.) as u32, rtt_ms))
        }
        _ => None,
    })
}

pub(super) struct DesktopBudget {
    track: LocalAudioTrack,
    rate: Rate,
}

impl DesktopBudget {
    pub(super) fn new(track: LocalAudioTrack) -> Self {
        Self {
            track,
            rate: Rate::default(),
        }
    }

    pub(super) fn update(
        &mut self,
        kbps: Option<u32>,
        fast_share: bool,
        reports: &[RtcStats],
    ) -> Result<Option<u64>, livekit::RoomError> {
        let Some(limit) = self.rate.choose_with_loss(kbps, fast_share, reports) else {
            return Ok(None);
        };
        self.track.set_max_bitrate(limit)?;
        self.rate.applied = limit;
        Ok(Some(limit))
    }
}

struct Rate {
    applied: u64,
    recovering_to: u64,
    healthy: u8,
}

impl Default for Rate {
    fn default() -> Self {
        Self {
            applied: FULL,
            recovering_to: FULL,
            healthy: 0,
        }
    }
}

impl Rate {
    fn choose_with_loss(&mut self, kbps: Option<u32>, fast_share: bool, reports: &[RtcStats]) -> Option<u64> {
        // The bandwidth estimator can lag a sudden drop by several
        // reports. React to severe audio loss without changing the ICE
        // estimate used by the video sender.
        let severe = fast_share
            && kbps.is_some()
            && reports.iter().any(|s| {
                matches!(s, RtcStats::RemoteInboundRtp(r)
                if r.stream.kind == "audio" && r.remote_inbound.fraction_lost >= 0.30)
            });
        if severe {
            self.healthy = 0;
            return (self.applied != EMERGENCY).then_some(EMERGENCY);
        }
        self.choose(kbps, fast_share)
    }

    fn choose(&mut self, kbps: Option<u32>, fast_share: bool) -> Option<u64> {
        // At two RED copies, 16 kbit/s of stereo payload can occupy
        // ~48 kbit/s on the wire. Give it back to speech on very tight
        // uplinks only. Keep stereo, and never touch the microphone.
        let in_reserve = self.applied == EMERGENCY;
        if fast_share && kbps.is_some_and(|rate| rate < if in_reserve { 380 } else { 300 }) {
            self.healthy = 0;
            return (!in_reserve).then_some(EMERGENCY);
        }
        if in_reserve && (!fast_share || kbps.is_some()) {
            self.healthy = 0;
            return Some(LOW);
        }
        self.next(kbps)
    }

    // 20 ms Opus with two previous frames in RED can cost ~384 kb/s
    // for desktop audio alone. Preserve the mono mic when competing
    // with video. High-rate 1080p GPU sharing polls every 500 ms.
    fn next(&mut self, kbps: Option<u32>) -> Option<u64> {
        let target = match kbps {
            Some(0..=599) => LOW,
            Some(600..=849) if self.applied == LOW => LOW,
            Some(600..=1199) => REDUCED,
            Some(1200..=1599) if self.applied < FULL => REDUCED,
            Some(_) => FULL,
            None => {
                self.healthy = 0;
                return None;
            }
        };
        if target > self.applied {
            if self.recovering_to != target {
                self.recovering_to = target;
                self.healthy = 0;
            }
            self.healthy += 1;
            if self.healthy < 3 {
                return None;
            }
        }
        self.healthy = 0;
        (target != self.applied).then_some(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protects_speech_while_the_route_still_reports_high_capacity() {
        use livekit::webrtc::stats::RemoteInboundRtpStats;
        let mut rate = Rate::default();
        let report = |kind: &str, loss| {
            let mut r = RemoteInboundRtpStats::default();
            r.stream.kind = kind.into();
            r.remote_inbound.fraction_lost = loss;
            RtcStats::RemoteInboundRtp(r)
        };
        let high = Some(5000);
        assert_eq!(rate.choose_with_loss(high, true, &[report("video", 0.7)]), None);
        assert_eq!(rate.choose_with_loss(high, true, &[report("audio", 0.29)]), None);
        let bad = [report("audio", 0.30)];
        assert_eq!(rate.choose_with_loss(high, false, &bad), None);
        assert_eq!(rate.choose_with_loss(high, true, &bad), Some(EMERGENCY));
        rate.applied = EMERGENCY;
        assert_eq!(rate.choose_with_loss(high, true, &bad), None);
        assert_eq!(rate.choose_with_loss(high, true, &[]), Some(LOW));
    }

    #[test]
    fn emergency_stereo_limit_is_scoped_and_has_hysteresis() {
        let mut rate = Rate::default();
        assert_eq!(rate.choose(Some(200), false), Some(LOW));
        assert_eq!(rate.choose(Some(300), true), Some(LOW));
        assert_eq!(rate.choose(Some(299), true), Some(EMERGENCY));
        // If SetParameters failed, the next update retries the limit.
        assert_eq!(rate.choose(Some(220), true), Some(EMERGENCY));
        rate.applied = EMERGENCY;
        assert_eq!(rate.choose(None, true), None);
        assert_eq!(rate.choose(Some(379), true), None);
        assert_eq!(rate.choose(Some(380), true), Some(LOW));
        assert_eq!(rate.choose(Some(180), false), Some(LOW));
        assert_eq!(rate.choose(Some(3000), true), Some(LOW));
        rate.applied = LOW;
        assert_eq!(rate.choose(Some(3000), true), None);
    }

    #[test]
    fn rate_and_rtt_must_belong_to_the_same_selected_route() {
        use livekit::webrtc::stats::{CandidatePairStats, TransportStats};
        let mut transport = TransportStats::default();
        transport.transport.selected_candidate_pair_id = "current".into();
        let pair = |id: &str, bps, seconds| {
            let mut p = CandidatePairStats::default();
            p.rtc.id = id.into();
            p.candidate_pair.available_outgoing_bitrate = bps;
            p.candidate_pair.current_round_trip_time = seconds;
            RtcStats::CandidatePair(p)
        };
        let mut reports = vec![RtcStats::Transport(transport), pair("stale", 5_000_000., 0.01)];
        assert_eq!(outgoing_link(&reports), None);
        reports.push(pair("current", 180_000., 0.125));
        assert_eq!(outgoing_link(&reports), Some((180, 125.)));
    }

    #[test]
    fn restores_full_bitrate_only_after_sustained_recovery() {
        let mut rate = Rate::default();
        assert_eq!(rate.next(Some(2500)), None);
        assert_eq!(rate.next(Some(1100)), Some(REDUCED));
        rate.applied = REDUCED;
        assert_eq!(rate.next(Some(1250)), None);
        assert_eq!(rate.next(Some(300)), Some(LOW));
        rate.applied = LOW;
        for sample in [
            Some(760),
            Some(1900),
            None,
            Some(990),
            Some(990),
            Some(1800),
            Some(1800),
        ] {
            assert_eq!(rate.next(sample), None);
        }
        assert_eq!(rate.next(Some(1800)), Some(FULL));
    }

    #[test]
    fn retries_an_unapplied_limit_and_ignores_missing_estimates() {
        let mut rate = Rate::default();
        for _ in 0..2 {
            assert_eq!(rate.next(Some(500)), Some(LOW));
        }
        rate.applied = LOW;
        assert_eq!(rate.next(None), None);
        assert_eq!(rate.next(Some(800)), None);
    }
}
