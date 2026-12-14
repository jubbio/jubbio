//! A small, reversible minimum for a remote microphone when late audio
//! actually needs repair. NetEq still selects its own target above the floor.
use livekit::{prelude::RemoteAudioTrack, webrtc::stats::RtcStats};
use std::{collections::HashMap, time::Duration};

#[derive(Default)]
pub(super) struct Microphones(HashMap<String, Microphone>);

struct Microphone {
    track: RemoteAudioTrack,
    sid: String,
    buffer: Buffer,
}

impl Microphone {
    fn apply(&mut self, target: u64) {
        if target == self.buffer.applied {
            return;
        }
        let floor = (target > 0).then(|| Duration::from_millis(target));
        if webrtc_sys::rtp_transceiver::set_audio_minimum_delay(floor, || {
            let _ = self.track.receiver();
        }) {
            self.buffer.applied = target;
            #[cfg(test)]
            eprintln!("PLAYOUT minimum_ms={target}");
        }
    }
}

impl Drop for Microphone {
    fn drop(&mut self) {
        // A later subscription can reuse this transceiver.
        self.apply(0);
    }
}

impl Microphones {
    pub(super) fn subscribe(&mut self, track: RemoteAudioTrack) {
        let sid = track.sid().to_string();
        self.unsubscribe(&sid);
        self.0.insert(
            track.rtc_track().id(),
            Microphone {
                track,
                sid,
                buffer: Buffer::default(),
            },
        );
    }

    pub(super) fn unsubscribe(&mut self, sid: &str) {
        self.0.retain(|_, mic| mic.sid != sid);
    }

    pub(super) fn observe(&mut self, subscriber: &[RtcStats], publisher: &[RtcStats]) {
        // LiveKit returns both directions in publisher_stats when using
        // one peer connection. Only inbound microphone IDs are eligible.
        if self.0.is_empty() {
            return;
        }
        for stat in subscriber.iter().chain(publisher) {
            let RtcStats::InboundRtp(r) = stat else { continue };
            if r.stream.kind != "audio" {
                continue;
            }
            let Some(mic) = self.0.get_mut(&r.inbound.track_identifier) else {
                continue;
            };
            let current = Sample {
                ssrc: r.stream.ssrc,
                received: r.received.packets_received,
                lost: r.received.packets_lost,
                discarded: r.inbound.packets_discarded,
                concealed: r.inbound.concealed_samples,
            };
            let target = mic.buffer.target(current, r.received.jitter * 1000.);
            mic.apply(target);
        }
    }

    #[cfg(test)]
    pub(super) fn matched(&self) -> bool {
        self.0.values().any(|mic| mic.buffer.previous.is_some())
    }
}

#[derive(Default, Clone, Copy)]
struct Sample {
    ssrc: u32,
    received: u64,
    lost: i64,
    discarded: u64,
    concealed: u64,
}

impl Sample {
    // Loss alone may already have been repaired by RED. Reserve more
    // playout time only if this microphone also lost playable samples.
    fn severe_since(self, prev: Sample, jitter_ms: f64) -> bool {
        let received = self.received.saturating_sub(prev.received);
        // WebRTC's signed loss counter can decrease on late arrivals.
        let lost = self.lost.saturating_sub(prev.lost).max(0) as u64;
        let packets = received.saturating_add(lost);
        (12..=150).contains(&packets)
            && received >= 5
            && lost >= 4
            && lost.saturating_mul(100) >= packets * 15
            && self.concealed.saturating_sub(prev.concealed) >= 40 * 48
            && jitter_ms >= 8.
    }
}

const BURST_FLOOR_MS: u64 = 230;

#[derive(Default)]
struct Buffer {
    previous: Option<Sample>,
    recent: [Option<Sample>; 2],
    startup_protected: bool,
    applied: u64,
    quiet: u8,
}

impl Buffer {
    fn target(&mut self, now: Sample, jitter_ms: f64) -> u64 {
        let Some(prev) = self.previous.replace(now) else {
            // A new subscription can have several damaged packets by
            // the first poll. Never classify an old stream by lifetime loss.
            self.startup_protected = now.severe_since(Sample::default(), jitter_ms);
            return if self.startup_protected { BURST_FLOOR_MS } else { 0 };
        };
        if now.ssrc != prev.ssrc || now.received < prev.received || now.concealed < prev.concealed {
            self.recent = [None; 2];
            self.startup_protected = false;
            self.quiet = 0;
            return 0;
        }
        // Loss is counted at packet reception, concealment at playout.
        // They can straddle a stats poll. Use up to three intervals for
        // ongoing loss and never re-arm merely from old damage.
        let window = self.recent;
        self.recent = [Some(prev), window[0]];
        let repair_ms = (now.concealed - prev.concealed) / 48;
        // A long gap is already in progress. Avoid adding delay mid-outage.
        if repair_ms > 140 {
            self.quiet = 0;
            return 0;
        }
        if now.received == prev.received {
            return self.applied;
        }
        let new_damage = now.lost > prev.lost || now.concealed > prev.concealed;
        // A viewer polling from the start can split the initial loss
        // across the first reports or see it during an outage. Once
        // packets flow again, use the same short startup window as a
        // late first poll, at most once per stream (max 150 packets).
        let startup = !self.startup_protected
            && now.received - prev.received >= 5
            && now.severe_since(Sample::default(), jitter_ms);
        if startup
            || now.severe_since(prev, jitter_ms)
            || (new_damage
                && window
                    .into_iter()
                    .flatten()
                    .any(|start| now.severe_since(start, jitter_ms)))
        {
            self.startup_protected = true;
            self.quiet = 0;
            return BURST_FLOOR_MS;
        }
        let late = now.discarded.saturating_sub(prev.discarded);
        // With RED, discarded packets also include unneeded copies. Do not
        // stretch intact speech for these or for a slow feedback path.
        let need = if repair_ms >= 40 && jitter_ms >= 12. {
            140
        } else if (repair_ms >= 10 || (repair_ms >= 5 && late >= 3)) && jitter_ms >= 8. {
            self.applied.clamp(90, 140)
        } else {
            0
        };
        if need >= self.applied {
            self.quiet = 0;
            return need;
        }
        self.quiet += 1;
        let release_after = if self.applied == BURST_FLOOR_MS { 3 } else { 2 };
        if self.quiet < release_after {
            return self.applied;
        }
        self.quiet = 0;
        need
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reacts_to_unrecovered_audio_and_releases_after_two_fresh_samples() {
        let mut buffer = Buffer::default();
        let mut tick = |received, concealed, jitter| {
            buffer.applied = buffer.target(
                Sample {
                    received,
                    concealed,
                    ..Sample::default()
                },
                jitter,
            );
            buffer.applied
        };
        assert_eq!(tick(25, 0, 80.), 0);
        assert_eq!(tick(50, 0, 60.), 0);
        assert_eq!(tick(75, 480, 9.), 90);
        assert_eq!(tick(100, 2880, 20.), 140);
        assert_eq!(tick(125, 2880, 5.), 140);
        assert_eq!(tick(125, 2880, 5.), 140);
        assert_eq!(tick(150, 2880, 5.), 0);
    }

    #[test]
    fn redundant_packets_are_ignored_and_republish_clears_the_floor() {
        let mut b = Buffer::default();
        b.target(Sample::default(), 0.);
        let s = Sample {
            received: 20,
            discarded: 4,
            ..Sample::default()
        };
        assert_eq!(b.target(s, 18.), 0);
        let s = Sample {
            received: 40,
            discarded: 8,
            concealed: 288,
            ..s
        };
        b.applied = b.target(s, 18.);
        assert_eq!(b.applied, 90);
        assert_eq!(b.target(Sample { ssrc: 1, ..s }, 50.), 0);
    }

    #[test]
    fn severe_recent_loss_can_protect_a_new_or_an_existing_subscription() {
        let first = Sample {
            received: 72,
            lost: 18,
            concealed: 48 * 40,
            ..Sample::default()
        };
        let mut b = Buffer::default();
        b.applied = b.target(first, 12.);
        assert_eq!(b.applied, BURST_FLOOR_MS);
        assert_eq!(b.target(Sample { received: 97, ..first }, 10.), BURST_FLOOR_MS);
        assert_eq!(b.target(Sample { received: 110, ..first }, 10.), BURST_FLOOR_MS);
        assert_eq!(b.target(Sample { received: 122, ..first }, 10.), 0);
        b.applied = 0;
        let damaged = Sample {
            received: 142,
            lost: 23,
            concealed: 48 * 90,
            ..first
        };
        assert_eq!(b.target(damaged, 11.), BURST_FLOOR_MS);
        b.applied = BURST_FLOOR_MS;
        assert_eq!(
            b.target(
                Sample {
                    concealed: 48 * 450,
                    ..damaged
                },
                25.
            ),
            0
        );
    }

    #[test]
    fn early_startup_polls_do_not_hide_a_severe_initial_burst_or_rearm_it() {
        let mut b = Buffer::default();
        let mut poll = |received, lost, ms| {
            b.applied = b.target(
                Sample {
                    received,
                    lost,
                    concealed: ms * 48_u64,
                    ..Sample::default()
                },
                15.,
            );
            b.applied
        };
        assert_eq!(poll(17, 7, 0), 0);
        assert_eq!(poll(31, 17, 182), 0);
        assert_eq!(poll(31, 17, 182), 0);
        assert_eq!(poll(54, 17, 182), BURST_FLOOR_MS);
        assert_eq!(poll(64, 17, 182), BURST_FLOOR_MS);
        assert_eq!(poll(74, 17, 182), BURST_FLOOR_MS);
        assert_eq!(poll(84, 17, 182), 0);
        assert_eq!(poll(94, 17, 182), 0);
        assert_eq!(poll(124, 17, 182), 0);
    }

    #[test]
    fn loss_and_concealment_can_land_in_different_polls_but_must_expire() {
        let mut b = Buffer::default();
        let mut tick = |received, lost, ms, ssrc| {
            let sample = Sample {
                received,
                lost,
                ssrc,
                concealed: ms * 48_u64,
                ..Sample::default()
            };
            b.applied = b.target(sample, 11.);
            b.applied
        };
        assert_eq!(tick(25, 0, 0, 1), 0);
        assert_eq!(tick(37, 13, 0, 1), 0);
        assert_eq!(tick(62, 13, 45, 1), BURST_FLOOR_MS);
        assert_eq!(tick(87, 13, 45, 1), BURST_FLOOR_MS);
        assert_eq!(tick(112, 13, 45, 1), BURST_FLOOR_MS);
        assert_eq!(tick(137, 13, 45, 1), 0);
        assert_eq!(tick(147, 28, 45, 1), 0);
        assert_eq!(tick(172, 28, 45, 2), 0);
        assert_eq!(tick(197, 28, 95, 2), 90);
    }

    #[test]
    fn moderate_loss_red_and_old_or_corrected_counters_do_not_inflate_startup() {
        let bad = Sample {
            received: 70,
            lost: 19,
            concealed: 48 * 90,
            ..Sample::default()
        };
        for s in [
            Sample { lost: 4, ..bad },
            Sample { lost: -1, ..bad },
            Sample {
                received: 1500,
                lost: 380,
                ..bad
            },
            Sample { concealed: 0, ..bad },
            Sample { received: 4, ..bad },
        ] {
            assert_eq!(Buffer::default().target(s, 21.), 0);
        }
        assert_eq!(Buffer::default().target(bad, 2.), 0);
        assert!(!Sample {
            received: 95,
            lost: 10,
            concealed: 48 * 150,
            ..bad
        }
        .severe_since(bad, 14.));
    }

    #[test]
    fn long_media_outage_releases_the_minimum_instead_of_stretching_more() {
        let mut b = Buffer::default();
        b.target(Sample::default(), 0.);
        b.applied = 90;
        let delayed = Sample {
            received: 3,
            concealed: 350 * 48,
            ..Sample::default()
        };
        assert_eq!(b.target(delayed, 30.), 0);
    }

    #[test]
    fn unresolved_receiver_does_not_leak_a_delay_into_the_next_lookup() {
        for delay in [Some(Duration::from_millis(90)), None] {
            assert!(!webrtc_sys::rtp_transceiver::set_audio_minimum_delay(delay, || {
                assert!(!webrtc_sys::rtp_transceiver::set_audio_minimum_delay(None, || {}));
            }));
        }
    }
}
