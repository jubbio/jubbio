//! Decisions independent of the view. No credentials are stored in this state.
use serde::Deserialize;
use std::time::{Duration, Instant, SystemTime};
pub(super) fn valid_id(s: &str) -> bool {
    s.bytes().all(|b| b.is_ascii_digit()) && s.parse::<i64>().is_ok_and(|v| v > 0)
}

#[derive(Deserialize, Debug)]
pub(super) struct Entry {
    pub protected: bool,
    pub admitted: bool,
    pub admissions: Option<u64>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Lease {
    start: Instant,
    wall: SystemTime,
    duration: Option<Duration>,
}
impl Lease {
    pub fn start() -> Self {
        Self {
            start: Instant::now(),
            wall: SystemTime::now(),
            duration: None,
        }
    }
    pub fn limit(mut self, ms: Option<u64>) -> Option<Self> {
        if let Some(ms) = ms {
            if !(1..=14_400_000).contains(&ms) {
                return None;
            }
            self.duration = Some(Duration::from_millis(ms));
        }
        (!self.expired()).then_some(self)
    }
    pub fn expired(&self) -> bool {
        self.remaining().is_some_and(|v| v.is_zero())
    }
    pub fn remaining(&self) -> Option<Duration> {
        self.duration
            .map(|max| max.saturating_sub(self.start.elapsed().max(self.wall.elapsed().unwrap_or_default())))
    }
}

#[derive(PartialEq, Eq, Debug)]
pub(super) enum Step {
    Denied,
    AskPassword,
    CheckingAge,
    AskAge,
    Minor,
    MissingBirth,
    AgeUnavailable,
    Approved,
}

impl Step {
    pub(super) fn age_status(status: Option<&str>) -> Self {
        match status {
            Some("adult") => Self::AskAge,
            Some("minor") => Self::Minor,
            Some("missing") => Self::MissingBirth,
            _ => Self::AgeUnavailable,
        }
    }

    pub(super) fn age_message(&self) -> Option<&'static str> {
        match self {
            Self::CheckingAge => Some("common.loading"),
            Self::AskAge => Some("guildTools.ageWarning"),
            Self::Minor => Some("guildTools.ageMinor"),
            Self::MissingBirth => Some("guildTools.ageMissing"),
            Self::AgeUnavailable => Some("guildTools.ageUnavailable"),
            _ => None,
        }
    }
}

pub(super) fn check(
    entry: &Entry,
    visible: bool,
    connect: bool,
    needs_voice: bool,
    age_required: bool,
    confirmed: bool,
) -> Step {
    if !entry.admitted {
        return if entry.protected {
            Step::AskPassword
        } else {
            Step::Denied
        };
    }
    if !visible || needs_voice && !connect {
        return Step::Denied;
    }
    if age_required && !confirmed {
        return Step::AskAge;
    }
    Step::Approved
}

pub(super) fn password_valid(password: &str, manage: bool) -> bool {
    password.len() >= if manage { 8 } else { 1 } && password.len() <= 72
}

pub(super) fn appeal_payload(
    manager: bool,
    active: bool,
    current: &str,
    decision: &str,
    text: &str,
) -> Option<serde_json::Value> {
    let body = text.trim();
    if !active {
        return None;
    }
    if manager {
        if current != "pending" || !matches!(decision, "accepted" | "rejected") || body.chars().count() > 500 {
            return None;
        }
        Some(serde_json::json!({"decision":decision,"reply":body}))
    } else {
        if !current.is_empty() || body.is_empty() || body.chars().count() > 1000 {
            return None;
        }
        Some(serde_json::json!({"reason":body}))
    }
}
pub(super) fn transfer_allowed(from: &str, to: &str, emoji: &str, enabled: bool, managed: bool) -> bool {
    enabled && managed && from != to && [from, to, emoji].into_iter().all(valid_id)
}

pub(super) fn award_payload(
    kind: &str,
    member: i64,
    value: &str,
    confirm: bool,
    revoke: bool,
) -> Option<serde_json::Value> {
    if member < 1 {
        return None;
    }
    let mut body = serde_json::json!({"user_id":member,"revoke":revoke});
    if revoke {
        return Some(body);
    }
    match kind {
        "placement" => {
            let p = value.trim().parse::<u32>().ok()?;
            if !(1..=3).contains(&p) {
                return None;
            }
            body["place"] = p.into();
        }
        "bug_hunter" => {
            let n = value.trim().parse::<u32>().ok()?;
            if n == 0 {
                return None;
            }
            body["accepted_reports"] = n.into();
        }
        "first_purchase" if confirm => body["community_confirmed"] = true.into(),
        "first_task" | "participation" => (),
        _ => return None,
    }
    Some(body)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
