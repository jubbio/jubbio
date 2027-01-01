//! Contracts shared by the desktop renderer and its offline fixture tests.
use chrono::{DateTime, Utc};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Deserialize)]
pub struct Hit {
    pub id: String,
    pub channel_id: String,
    pub author_id: i64,
    pub content: String,
    #[serde(default)]
    pub filename: String,
    pub created_at: String,
    pub expires_at: Option<String>,
}

#[derive(Deserialize)]
pub struct Page {
    pub messages: Vec<Hit>,
    pub next_cursor: String,
}

pub fn query_ok(text: &str) -> bool {
    (2..=200).contains(&text.trim().chars().count()) && !text.contains('\0')
}

pub fn live(at: Option<&str>, now: i64) -> bool {
    at.is_none_or(|at| DateTime::parse_from_rfc3339(at).is_ok_and(|at| at.timestamp_millis() > now))
}

pub fn now() -> i64 {
    Utc::now().timestamp_millis()
}

/// Wake on the next visible tick. Long pins only show hours and minutes.
pub fn pin_tick_delay(at: &str, now: i64) -> Option<u64> {
    let ms = DateTime::parse_from_rfc3339(at).ok()?.timestamp_millis().saturating_sub(now);
    if ms <= 0 { return None; }
    let unit = if ms > 86_399_000 { 60_000 } else { 1_000 };
    let delay = (ms - 1).rem_euclid(unit) + 1;
    Some(if unit == 60_000 { (ms.saturating_sub(86_399_000)).min((ms + 999).rem_euclid(unit) + 1) as u64 }
        else { delay as u64 })
}

pub fn countdown(at: &str, now: i64) -> Option<String> {
    let remaining = DateTime::parse_from_rfc3339(at).ok()?.timestamp_millis() - now;
    if remaining <= 0 {
        return None;
    }
    let seconds = (remaining + 999) / 1000;
    if seconds >= 86400 {
        return Some(format!("{}{} {:02}:{:02}", seconds / 86400, crate::i18n::tr("time.daysShort"),
            seconds / 3600 % 24, seconds / 60 % 60));
    }
    Some(format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    ))
}

pub fn preview(text: &str) -> String {
    let mut safe = String::new();
    for (i, part) in text.split("||").enumerate() {
        if i % 2 == 0 {
            safe.push_str(part);
        } else {
            safe.push_str("•••");
        }
    }
    safe.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub struct Snippet {
    pub text: String,
    pub matched: Option<std::ops::Range<usize>>,
}

pub fn snippet(text: &str, query: &str) -> Snippet {
    let text = preview(text);
    // Match in character space. Lowercase İ expands to i plus a dot, so offsets
    // from a lowercased string cannot be used directly on the source bytes.
    let fold = |s: &str| {
        s.chars()
            .map(|ch| ch.to_lowercase().next().unwrap_or(ch))
            .collect::<String>()
    };
    let lower = fold(&text);
    let needle = fold(query);
    let Some(index) = lower.find(&needle).filter(|_| !needle.is_empty()) else {
        return Snippet { text, matched: None };
    };
    let count = lower[..index].chars().count();
    let at = |n| text.char_indices().nth(n).map_or(text.len(), |(i, _)| i);
    let from = at(count.saturating_sub(16));
    let start = at(count);
    let end = at(count + needle.chars().count());
    let prefix = if from == 0 { "" } else { "…" };
    let matched = Some(prefix.len() + start - from..prefix.len() + end - from);
    Snippet {
        text: format!("{prefix}{}", &text[from..]),
        matched,
    }
}

#[derive(Default)]
pub struct Results {
    pub request: u64,
    pub hits: Vec<Hit>,
    pub cursor: String,
    pub busy: bool,
    pub failed: bool,
}

impl Results {
    pub fn finish(&mut self, request: u64, page: Option<Page>, now: i64) {
        if request != self.request || !self.busy {
            return;
        }
        self.busy = false;
        self.failed = page.is_none();
        if let Some(page) = page {
            let mut seen: HashSet<_> = self.hits.iter().map(|hit| hit.id.clone()).collect();
            self.hits.extend(page.messages.into_iter().filter(|hit| {
                !hit.id.is_empty()
                    && !hit.channel_id.is_empty()
                    && live(hit.expires_at.as_deref(), now)
                    && seen.insert(hit.id.clone())
            }));
            self.cursor = if page.next_cursor == self.cursor {
                String::new()
            } else {
                page.next_cursor
            };
        }
    }

    pub fn groups(&self, now: i64, allowed: impl Fn(&Hit) -> bool) -> Vec<Vec<&Hit>> {
        let mut groups = Vec::<Vec<&Hit>>::new();
        let mut by_channel = HashMap::new();
        for hit in &self.hits {
            if !live(hit.expires_at.as_deref(), now) || !allowed(hit) {
                continue;
            }
            let index = *by_channel.entry(&hit.channel_id).or_insert_with(|| {
                groups.push(Vec::new());
                groups.len() - 1
            });
            groups[index].push(hit);
        }
        groups
    }
}

pub fn channel_path(guild: Option<&str>, channel: &str) -> String {
    match guild.filter(|g| !g.is_empty() && *g != "0") {
        Some(g) => format!("/api/v1/guilds/{g}/channels/{channel}"),
        None => format!("/api/v1/dm/{channel}"),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Duration(u32);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PinUnit {
    Minutes,
    Hours,
    Days,
}

impl PinUnit {
    pub fn label(self) -> &'static str {
        match self {
            Self::Minutes => "time.minutes",
            Self::Hours => "time.hours",
            Self::Days => "time.days",
        }
    }

    fn scale(self) -> u32 {
        match self {
            Self::Minutes => 60,
            Self::Hours => 3600,
            Self::Days => 86400,
        }
    }
}

impl Duration {
    pub const PRESETS: [Self; 6] = [
        Self(0), Self(15 * 60), Self(3600), Self(6 * 3600), Self(86400), Self(7 * 86400),
    ];

    pub fn from_input(text: &str, unit: PinUnit) -> Option<Self> {
        if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let seconds = text.parse::<u32>().ok()?.checked_mul(unit.scale())?;
        (60..=365 * 86400).contains(&seconds).then_some(Self(seconds))
    }

    pub fn seconds(self) -> u32 { self.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn search_uses_unicode_bounds_and_removes_spoilers() {
        assert!(!query_ok(" i "));
        assert!(query_ok("şğ"));
        assert!(query_ok(&"İ".repeat(200)));
        assert!(!query_ok(&"ö".repeat(201)));
        assert!(!query_ok("a\0b"));
        assert_eq!(preview("  a ||private||\n b  ||open"), "a ••• b •••");
        let result = snippet(&format!("{}🎲{}", "İ".repeat(30), "q".repeat(80)), "🎲");
        assert_eq!(&result.text[result.matched.unwrap()], "🎲");
        let turkish = snippet("İleti AFİŞ hazır", "afiş");
        assert_eq!(&turkish.text[turkish.matched.unwrap()], "AFİŞ");
        assert!(snippet("||özel||", "özel").matched.is_none());
    }

    #[test]
    fn cross_chat_paging_keeps_first_group_order_and_rechecks_access() {
        let hit = |id, channel, author| json!({"id":id,"channel_id":channel,"author_id":author,"created_at":"2026-01-01T00:00:00Z","content":"meeting"});
        let mut results = Results {
            request: 2,
            busy: true,
            ..Default::default()
        };
        let mut timed = hit("52", "b", 1);
        timed["expires_at"] = json!("1970-01-01T00:00:02Z");
        let page = |list, cursor| serde_json::from_value(json!({"messages":list,"next_cursor":cursor})).unwrap();
        results.finish(1, Some(page(vec![hit("expired", "a", 1)], "")), 1);
        assert!(results.busy && results.hits.is_empty());
        results.finish(
            2,
            Some(page(
                vec![hit("54", "a", 2), hit("53", "b", 1), timed, hit("51", "c", 3)],
                "51",
            )),
            1,
        );
        results.busy = true;
        results.finish(2, None, 1000);
        assert!(results.failed && results.cursor == "51");
        results.busy = true;
        results.finish(2, Some(page(vec![hit("51", "c", 3), hit("50", "a", 1)], "")), 1000);
        assert_eq!(results.hits.len(), 5);
        let groups = results.groups(2000, |h| h.channel_id != "c" && h.author_id != 2);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0][0].id, "53");
        assert_eq!(groups[0].len(), 1);
        assert_eq!(groups[1][0].id, "50");
        assert!(results.cursor.is_empty());
    }

    #[test]
    fn custom_pin_uses_whole_minutes_and_cannot_become_permanent() {
        use PinUnit::*;
        for (text, unit, seconds) in [
            ("1", Minutes, 60), ("90", Minutes, 5400), ("37", Hours, 133200),
            ("365", Days, 31536000), ("525600", Minutes, 31536000),
        ] {
            assert_eq!(Duration::from_input(text, unit).map(Duration::seconds), Some(seconds));
        }
        for invalid in ["", "0", "-1", "+1", "1.5", "1e2", " 5", "366", "4294967295", "9999999999999"] {
            assert_eq!(Duration::from_input(invalid, Days), None);
        }
        assert!(Duration::from_input("525601", Minutes).is_none());
        assert!(Duration::from_input("8761", Hours).is_none());
    }

    #[test]
    fn pin_tick_moves_from_minutes_to_seconds_without_losing_a_deadline() {
        let deadline = "1970-01-03T00:00:00+00:00";
        assert_eq!(pin_tick_delay(deadline, 0), Some(1_000));
        assert_eq!(pin_tick_delay(deadline, 1_000), Some(60_000));
        assert_eq!(pin_tick_delay(deadline, 86_400_300), Some(700));
        assert_eq!(pin_tick_delay(deadline, 172_799_833), Some(167));
        assert_eq!(pin_tick_delay(deadline, 172_800_000), None);
        assert_eq!(pin_tick_delay("invalid", 0), None);
    }

    #[test]
    fn deadlines_fail_closed_and_expire_at_the_boundary() {
        let expiry = "1970-01-02T00:00:00+00:00";
        assert!(live(None, 0));
        assert!(!live(Some("invalid"), 0));
        assert_eq!(countdown(expiry, 0), Some(format!("1{} 00:00", crate::i18n::tr("time.daysShort"))));
        assert_eq!(countdown(expiry, 86_399_999).as_deref(), Some("00:00:01"));
        assert!(!live(Some(expiry), 86_400_000));
        assert_eq!(countdown(expiry, 86_400_000), None);
        assert_eq!(
            Duration::PRESETS.map(Duration::seconds),
            [0, 900, 3600, 21600, 86400, 604800]
        );
        assert_eq!(channel_path(Some("0"), "21"), "/api/v1/dm/21");
        assert_eq!(channel_path(Some("12"), "21"), "/api/v1/guilds/12/channels/21");
    }
}
