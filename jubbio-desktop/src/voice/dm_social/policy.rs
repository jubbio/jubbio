//! Consent belongs to a single device pair in a single call. A data packet
//! carries only the ID to look up. It cannot act on either user's behalf.
use std::time::{Duration, Instant};

pub(super) const CHECK_EVERY: Duration = Duration::from_millis(3500);
pub(super) const REQUEST_TIMEOUT: Duration = Duration::from_millis(4500);
// The server's lease lasts 12s. Do not display a room on a sleeping client's
// stale approval after it resumes, even before the next network response.
const FRESH_FOR: Duration = Duration::from_secs(10);

pub(super) fn uuid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(index, b)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

pub(super) fn call_id<'a>(room: &'a str, channel: &str) -> Option<&'a str> {
    let id = room
        .strip_prefix("call_dm_")?
        .strip_prefix(channel)?
        .strip_prefix('_')?;
    uuid(id).then_some(id)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Scope {
    pub account: i64,
    pub session: u64,
    pub reconnect: u64,
    pub call: String,
    pub sid: String,
    pub peer: String,
    pub peer_sid: String,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
    #[default]
    Idle,
    Confirm,
    Waiting,
    Incoming,
    Active,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Offer,
    Accept,
    Check,
}

impl Action {
    pub fn name(self) -> &'static str {
        match self {
            Self::Offer => "offer",
            Self::Accept => "accept",
            Self::Check => "check",
        }
    }
}

#[derive(Default)]
pub(super) struct Approval {
    pub stage: Stage,
    pub id: String,
    fresh_until: Option<Instant>,
}

impl Approval {
    pub fn expired(&self, now: Instant) -> bool {
        self.fresh_until.is_some_and(|end| now >= end)
    }

    pub fn may_check(&self, id: &str) -> bool {
        uuid(id) && (self.id.is_empty() || self.id == id)
    }

    // Only an explicit offer/accept or a refresh of the same previously
    // accepted invitation can yield Active. The other side can never wake the
    // feature from Idle, Incoming or Confirm by replaying an active ID.
    pub fn advance(
        &mut self,
        action: Action,
        asked: &str,
        state: &str,
        id: &str,
        started: Instant,
        now: Instant,
    ) -> bool {
        use Action::*;
        use Stage::*;
        if !self.may_check(id)
            || (!asked.is_empty() && asked != id)
            || (action != Offer && asked.is_empty())
            || self.expired(now)
            || now.saturating_duration_since(started) >= REQUEST_TIMEOUT
        {
            return false;
        }
        self.stage = match (self.stage, action, state) {
            (Confirm, Offer, "waiting") => Waiting,
            (Confirm, Offer, "incoming") | (Idle | Confirm | Incoming, Check, "incoming") => Incoming,
            (Incoming, Accept, "active") => Active,
            (Waiting, Check, "waiting") => Waiting,
            (Waiting | Active, Check, "active") => Active,
            _ => return false,
        };
        self.id = id.to_owned();
        self.fresh_until = Some(started + FRESH_FOR);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{Action::*, Stage::*, *};

    const A: &str = "efca3484-352d-4ccf-8996-449610c1581a";
    const B: &str = "2a8adf25-d75c-4b5e-8398-9a9333a53ef4";

    #[test]
    fn sender_needs_local_offer_and_same_server_invitation() {
        let now = Instant::now();
        let mut app = Approval {
            stage: Confirm,
            ..Default::default()
        };
        assert!(!app.advance(Offer, "", "active", A, now, now));
        assert!(app.advance(Offer, "", "waiting", A, now, now));
        assert_eq!(app.stage, Waiting);
        assert!(!app.advance(Check, A, "active", B, now, now));
        assert!(!app.may_check(B));
        assert!(app.advance(Check, A, "active", A, now, now));
        assert_eq!(app.stage, Active);
        assert!(!app.advance(Check, A, "gone", "", now, now));
    }

    #[test]
    fn receiving_an_id_never_grants_consent() {
        let now = Instant::now();
        let mut app = Approval::default();
        assert!(!app.advance(Check, A, "active", A, now, now));
        assert!(!app.advance(Check, A, "waiting", A, now, now));
        assert!(app.advance(Check, A, "incoming", A, now, now));
        assert!(!app.advance(Check, A, "active", A, now, now));
        assert_eq!(app.stage, Incoming);
        assert!(app.advance(Accept, A, "active", A, now, now));
        assert_eq!(app.stage, Active);
    }

    #[test]
    fn simultaneous_offers_require_an_affirmative_response() {
        let now = Instant::now();
        let mut app = Approval {
            stage: Confirm,
            ..Default::default()
        };
        assert!(app.advance(Offer, "", "incoming", B, now, now));
        assert_eq!(app.stage, Incoming);
        assert!(!app.advance(Check, B, "active", B, now, now));
        assert!(app.advance(Accept, B, "active", B, now, now));
    }

    #[test]
    fn bad_paths_slow_responses_and_stale_refreshes_fail_closed() {
        let now = Instant::now();
        assert_eq!(call_id(&format!("call_dm_321_{A}"), "321"), Some(A));
        assert_eq!(call_id(&format!("call_group_321_{A}"), "321"), None);
        assert_eq!(call_id(&format!("call_dm_321_{A}"), "32"), None);
        assert!(!uuid(&format!("../{A}")));
        let mut app = Approval {
            stage: Confirm,
            ..Default::default()
        };
        assert!(!app.advance(Offer, "", "waiting", A, now, now + REQUEST_TIMEOUT));
        assert!(app.advance(Offer, "", "waiting", A, now, now));
        assert!(app.advance(Check, A, "active", A, now, now));
        let later = now + FRESH_FOR;
        assert!(app.expired(later));
        assert!(!app.advance(Check, A, "active", A, later, later));
    }
}
