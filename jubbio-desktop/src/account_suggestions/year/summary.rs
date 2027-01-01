//! Same data boundaries as home/year/model.ts. The two endpoints deploy
//! independently. Never manufacture a zero or infer attendance from an RSVP.
use super::{annual_counts, Value};
use chrono::{Datelike, NaiveDate};

pub(super) const YEAR: i32 = 2026;
const MAX_SAFE: u64 = 9_007_199_254_740_991;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scene {
    Cover,
    First,
    Messages,
    Reactions,
    Calendar,
    Peak,
    Rewards,
    Events,
    Final,
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Chat {
    pub messages: u64,
    pub reactions: u64,
    pub active: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Calendar {
    pub first: NaiveDate,
    pub peak: NaiveDate,
    pub peak_count: u64,
    pub streak: u64,
    pub monthly: [u64; 12],
    pub replies: u64,
    pub polls: u64,
    pub forwards: u64,
    pub attached: u64,
}

fn count(value: &Value) -> Option<u64> {
    value.as_u64().filter(|n| *n <= MAX_SAFE)
}

fn day(value: &Value) -> Option<NaiveDate> {
    let raw = value.as_str()?;
    let parsed = raw.parse::<NaiveDate>().ok()?;
    (parsed.year() == YEAR && parsed.to_string() == raw).then_some(parsed)
}

pub(super) fn joined(value: &str) -> Option<NaiveDate> {
    let date = chrono::DateTime::parse_from_rfc3339(value)
        .map(|d| d.to_utc().date_naive())
        .or_else(|_| value.parse::<NaiveDate>())
        .ok()?;
    (date.year() == YEAR).then_some(date)
}

impl Calendar {
    fn read(c: &Value, chat: Chat) -> Option<Self> {
        let months = c["monthly"].as_array().filter(|m| m.len() == 12)?;
        let mut monthly = [0; 12];
        for (dst, value) in monthly.iter_mut().zip(months) {
            *dst = count(value)?;
        }
        let data = Self {
            first: day(&c["firstDay"])?,
            peak: day(&c["peakDay"])?,
            peak_count: count(&c["peakCount"])?,
            streak: count(&c["longestStreak"])?,
            monthly,
            replies: count(&c["replies"])?,
            polls: count(&c["polls"])?,
            forwards: count(&c["forwards"])?,
            attached: count(&c["withAttachments"])?,
        };
        let actions = chat.messages + chat.reactions;
        (data.first <= data.peak
            && (1..=actions).contains(&data.peak_count)
            && (1..=chat.active).contains(&data.streak)
            && monthly.iter().sum::<u64>() == actions
            && data.replies + data.polls + data.forwards <= chat.messages
            && data.attached <= chat.messages)
            .then_some(data)
    }

    pub fn peak_month(&self) -> usize {
        let max = self.monthly.iter().max();
        self.monthly.iter().position(|x| Some(x) == max).unwrap_or_default()
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Rewards {
    pub claimed: u64,
    pub jubit: u64,
    pub days: u64,
    pub voice: u64,
}

impl Rewards {
    fn read(r: &Value) -> Option<Self> {
        let data = Self {
            claimed: count(&r["claimed"])?,
            jubit: count(&r["jubit"])?,
            days: count(&r["days"])?,
            voice: count(&r["voice"])?,
        };
        (data.days <= 365 && data.days <= data.claimed && data.voice <= data.days).then_some(data)
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Summary {
    pub chat: Option<Chat>,
    pub calendar: Option<Calendar>,
    pub rewards: Option<Rewards>,
    pub rsvps: Option<u64>,
}

impl Summary {
    pub fn read(main: &Value, events: &Value) -> Self {
        let chat =
            annual_counts(YEAR, main, ["messages", "reactions", "activeDays"]).map(|[messages, reactions, active]| {
                Chat {
                    messages,
                    reactions,
                    active,
                }
            });
        Self {
            chat,
            calendar: chat.and_then(|c| Calendar::read(&main["calendar"], c)),
            rewards: (main["year"] == YEAR)
                .then(|| Rewards::read(&main["rewards"]))
                .flatten(),
            rsvps: annual_counts(YEAR, events, ["rsvps"]).map(|v| v[0]),
        }
    }

    pub fn failed(&self) -> bool {
        self.chat.is_none() && self.rewards.is_none() && self.rsvps.is_none()
    }

    pub fn partial(&self) -> bool {
        self.chat.is_none() || self.rsvps.is_none()
    }

    pub fn scenes(&self, joined: bool) -> Vec<Scene> {
        use Scene::*;
        let chat = self.chat.unwrap_or_default();
        let mut list = vec![Cover];
        if joined || self.calendar.is_some() {
            list.push(First);
        }
        if chat.messages != 0 {
            list.push(Messages);
        }
        if chat.reactions != 0 {
            list.push(Reactions);
        }
        if chat.active > 1 {
            list.push(Calendar);
            if self.calendar.is_some_and(|c| c.peak_count > 1) {
                list.push(Peak);
            }
        }
        if self.rewards.is_some_and(|r| r.claimed != 0) {
            list.push(Rewards);
        }
        if self.rsvps.is_some_and(|r| r != 0) {
            list.push(Events);
        }
        list.push(Final);
        list
    }

    pub fn title(&self) -> &'static str {
        let chat = self.chat.unwrap_or_default();
        let rewards = self.rewards.unwrap_or_default();
        if chat.messages == 0 && chat.reactions == 0 && rewards.claimed == 0 && self.rsvps.unwrap_or(0) == 0 {
            if self.partial() {
                "profileYear.title"
            } else {
                "profileYear.beginning"
            }
        } else if chat.reactions > chat.messages {
            "profileYear.heart"
        } else if self.calendar.is_some_and(|c| c.streak >= 5) {
            "profileYear.regular"
        } else if rewards.claimed > chat.messages {
            "profileYear.collector"
        } else if chat.messages > 0 {
            "profileYear.speaker"
        } else {
            "profileYear.events"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Value {
        json!({
            "year":2026,"messages":11,"reactions":4,"activeDays":8,
            "rewards":{"claimed":4,"days":3,"voice":2,"jubit":40},
            "calendar":{"firstDay":"2026-02-07","peakDay":"2026-05-23","peakCount":3,"longestStreak":5,
                "monthly":[0,4,1,1,4,0,0,0,0,1,1,3],"replies":4,"polls":1,"forwards":0,"withAttachments":5}
        })
    }

    #[test]
    fn complete_year_has_nine_scenes_and_first_tied_peak_wins() {
        let all = Summary::read(&sample(), &json!({"year":2026,"rsvps":7}));
        use Scene::*;
        assert_eq!(
            all.scenes(false),
            [Cover, First, Messages, Reactions, Calendar, Peak, Rewards, Events, Final]
        );
        assert_eq!(all.calendar.unwrap().peak_month(), 1);
        assert_eq!(all.title(), "profileYear.regular");
        assert!(!all.failed() && !all.partial());
        assert_eq!(joined("2027-01-01T00:30:00+03:00").unwrap().to_string(), "2026-12-31");
        assert!(joined("2026-01-01T00:00:00+01:00").is_none());
    }

    #[test]
    fn hidden_sections_never_replace_missing_records_with_zero() {
        let events = json!({"year":2026,"rsvps":7});
        let partial = Summary::read(&json!({"year":2025}), &events);
        assert_eq!(partial.scenes(false), [Scene::Cover, Scene::Events, Scene::Final]);
        assert!(partial.partial() && !partial.failed());
        let empty = Summary::read(
            &json!({"year":2026,"messages":0,"reactions":0,"activeDays":0}),
            &json!({"year":2026,"rsvps":0}),
        );
        assert_eq!(empty.scenes(true), [Scene::Cover, Scene::First, Scene::Final]);
        assert_eq!(empty.title(), "profileYear.beginning");
        assert!(Summary::read(&Value::Null, &json!({"year":2025,"rsvps":7})).failed());
        for invalid in [json!(366), json!("3"), json!(-1), json!(9_007_199_254_740_992u64)] {
            let mut main = sample();
            main["activeDays"] = invalid;
            let summary = Summary::read(&main, &Value::Null);
            assert!(summary.chat.is_none() && summary.rewards.is_some() && summary.calendar.is_none());
        }
    }

    #[test]
    fn malformed_calendar_and_rewards_do_not_hide_valid_chat() {
        for (key, value) in [
            ("firstDay", json!("2026-02-29")),
            ("peakDay", json!("2026-1-03")),
            ("firstDay", json!("2026-06-01")),
            ("monthly", json!([15])),
            ("monthly", json!([0, 4, 1, 2, 4, 0, 0, 0, 0, 1, 1, 3])),
            ("peakCount", json!(16)),
            ("replies", json!(11)),
            ("withAttachments", json!(12)),
            ("longestStreak", json!(9)),
        ] {
            let mut main = sample();
            main["calendar"][key] = value;
            main["rewards"]["voice"] = json!(5);
            let result = Summary::read(&main, &Value::Null);
            assert!(
                result.calendar.is_none() && result.rewards.is_none() && result.chat.is_some(),
                "{key}"
            );
            assert_eq!(result.title(), "profileYear.speaker");
        }
    }
}
