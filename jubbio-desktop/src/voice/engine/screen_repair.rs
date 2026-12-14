//! Recover a missing first image or a stalled moving screen.
//! No periodic traffic or subscription changes.
use livekit::{prelude::Room, webrtc::stats::RtcStats, DataPacket};
use std::{collections::HashMap, time::Duration};

pub(super) const TOPIC: &str = "jubbio.screen-refresh.v1";

#[derive(Default)]
pub(super) struct Screens(HashMap<String, Screen>);

struct Screen {
    publisher: String,
    sid: String,
    progress: Progress,
    sample: Option<(u32, u32)>,
}

#[derive(Default)]
struct Progress {
    last: Option<(u32, u32)>,
    waiting: u8,
    recent_motion: u8,
    stopped: u8,
}

impl Progress {
    fn poll(&mut self, sample: Option<(u32, u32)>) -> bool {
        // The SFU may have no inbound RTP stats at all until the
        // first usable reference. Bound the retries across both cases.
        let stalled = sample.is_some_and(|(ssrc, decoded)| self.stalled(ssrc, decoded));
        if self.last.is_none_or(|(_, decoded)| decoded == 0) {
            self.waiting = self.waiting.saturating_add(1);
            return matches!(self.waiting, 3 | 6);
        }
        self.waiting = 0;
        stalled
    }

    fn stalled(&mut self, ssrc: u32, decoded: u32) -> bool {
        let Some((old_ssrc, previous)) = self.last.replace((ssrc, decoded)) else {
            return false;
        };
        if ssrc != old_ssrc || decoded < previous {
            self.recent_motion = 0;
            self.stopped = 0;
        } else if decoded != previous {
            // A freeze near the start of a poll may leave just one or
            // two new frames. Remember the preceding active interval too.
            self.recent_motion = if decoded - previous >= 6 {
                2
            } else {
                self.recent_motion.saturating_sub(1)
            };
            self.stopped = 0;
        } else if self.recent_motion > 0 {
            self.stopped = self.stopped.saturating_add(1);
            // One retry if the first lossy datagram or keyframe was lost.
            return matches!(self.stopped, 1 | 3);
        }
        false
    }
}

impl Screens {
    #[cfg(test)]
    pub(super) fn matched(&self) -> bool {
        self.0.values().any(|s| s.progress.last.is_some())
    }

    pub(super) fn subscribe(&mut self, id: String, sid: String, publisher: String) {
        self.unsubscribe(&sid);
        self.0.insert(
            id,
            Screen {
                publisher,
                sid,
                progress: Progress::default(),
                sample: None,
            },
        );
    }

    pub(super) fn unsubscribe(&mut self, sid: &str) {
        self.0.retain(|_, screen| screen.sid != sid);
    }

    pub(super) async fn observe(&mut self, room: &Room, subscriber: &[RtcStats], publisher: &[RtcStats]) {
        if self.0.is_empty() {
            return;
        }
        let participant = room.local_participant();
        let mut requests = Vec::new();
        for stat in subscriber.iter().chain(publisher) {
            let RtcStats::InboundRtp(r) = stat else { continue };
            if r.stream.kind != "video" {
                continue;
            }
            let Some(screen) = self.0.get_mut(&r.inbound.track_identifier) else {
                continue;
            };
            screen.sample = Some((r.stream.ssrc, r.inbound.frames_decoded));
        }
        for screen in self.0.values_mut() {
            if !screen.progress.poll(screen.sample.take()) {
                continue;
            }
            let packet = DataPacket {
                payload: screen.sid.as_bytes().to_vec(),
                topic: Some(TOPIC.to_owned()),
                reliable: false,
                destination_identities: vec![screen.publisher.clone().into()],
            };
            requests.push(participant.publish_data(packet));
            #[cfg(test)]
            eprintln!("STALL request");
        }
        // One deadline for the whole room, even when several screens stall.
        if !requests.is_empty() {
            let _ = tokio::time::timeout(Duration::from_millis(25), futures_util::future::join_all(requests)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absent_rtp_and_zero_decoded_share_two_startup_attempts() {
        let mut p = Progress::default();
        for tick in 1..=12 {
            let sample = (tick >= 5).then_some((1, 0));
            assert_eq!(p.poll(sample), matches!(tick, 3 | 6));
        }
        for _ in 0..8 {
            assert!(!p.poll(Some((1, 1))));
            assert!(!p.poll(None));
        }
    }

    #[test]
    fn a_partial_interval_before_a_freeze_preserves_recent_motion() {
        let mut p = Progress::default();
        for n in [13, 29, 50, 54] {
            assert!(!p.stalled(1, n));
        }
        assert!(p.stalled(1, 54));
        for n in [55, 56, 56, 56, 56] {
            assert!(!p.stalled(1, n));
        }
    }

    #[test]
    fn only_a_moving_screen_can_request_a_bounded_retry() {
        let mut p = Progress::default();
        for n in [0, 0, 1, 1, 2, 25] {
            assert!(!p.stalled(1, n));
        }
        for n in 1..=10 {
            assert_eq!(p.stalled(1, 25), matches!(n, 1 | 3));
        }
        assert!(!p.stalled(1, 50));
        assert!(p.stalled(1, 50));
        assert!(!p.stalled(2, 50));
        assert!(!p.stalled(2, 50));
        assert!(!p.stalled(2, 80));
        assert!(!p.stalled(2, 0));
        assert!(!p.stalled(2, 0));
    }
}
