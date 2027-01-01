//! API responses and local permission checks for scheduled events.
use chrono::{DateTime, Local, Months, NaiveDateTime, SecondsFormat, TimeZone, Utc};
use serde::{Deserialize, Deserializer};
use serde_json::{json, Value};

fn rows<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Vec<T>, D::Error> {
    Ok(Option::<Vec<T>>::deserialize(d)?.unwrap_or_default())
}

pub(super) struct Room {
    pub id: String,
    pub name: String,
    pub kind: String,
}

#[derive(Deserialize)]
pub(super) struct Agenda {
    #[serde(default)]
    pub can_manage: bool,
    #[serde(deserialize_with = "rows")]
    pub events: Vec<Event>,
}
#[derive(Deserialize, Clone)]
pub(super) struct Event {
    pub id: String,
    pub guild_id: String,
    pub guild_name: String,
    pub channel_id: String,
    pub channel_name: String,
    #[serde(default)]
    pub channel_type: String,
    pub title: String,
    pub description: String,
    pub starts_at: String,
    pub version: u64,
    pub attending: bool,
    pub remind: bool,
    #[serde(default)]
    pub remind_email: Option<bool>,
    #[serde(default)]
    pub phase: String,
    pub participants: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Revision(pub String, pub u64);

#[derive(Debug, PartialEq)]
pub(super) enum Request {
    Post(String, Value),
    Put(String, Value),
    Delete(String),
}

pub(super) fn id(s: &str) -> Option<&str> {
    (s.bytes().all(|c| c.is_ascii_digit()) && s.parse::<i64>().is_ok_and(|n| n > 0)).then_some(s)
}

pub(super) const DATE_FORMAT: &str = "%Y-%m-%d %H:%M";

pub(super) fn event_error(status: Option<u16>, code: Option<&str>) -> &'static str {
    match (status, code) {
        (_, Some("EVENT_LIMIT")) => "guildEvents.limit",
        (Some(400), _) => "guildEvents.invalid",
        (Some(401 | 403 | 404 | 409), _) => "guildEvents.changed",
        _ => "guildEvents.failed",
    }
}

pub(super) fn local_time(text: &str) -> Option<DateTime<Utc>> {
    // Do not guess a DST offset when the specified local minute occurs twice.
    let t = NaiveDateTime::parse_from_str(text.trim(), DATE_FORMAT).ok()?;
    Some(Local.from_local_datetime(&t).single()?.with_timezone(&Utc))
}

pub(super) fn form_date(item: Option<&Event>) -> String {
    let dt = item
        .and_then(|e| DateTime::parse_from_rfc3339(&e.starts_at).ok())
        .map(|v| v.with_timezone(&Local))
        .unwrap_or_else(|| Local::now() + chrono::Duration::hours(1));
    dt.format(DATE_FORMAT).to_string()
}

pub(super) struct Draft<'a> {
    pub channel: &'a str,
    pub title: &'a str,
    pub description: &'a str,
    pub when: &'a str,
    pub revision: Option<&'a Revision>,
}

impl Event {
    pub fn starts(&self) -> Option<DateTime<Local>> {
        DateTime::parse_from_rfc3339(&self.starts_at).ok().map(|v| v.with_timezone(&Local))
    }

    pub fn upcoming(&self, now: DateTime<Utc>) -> bool {
        self.starts().is_some_and(|start| start > now)
    }

    pub fn revision(&self) -> Revision {
        Revision(self.id.clone(), self.version)
    }

    fn path(&self, action: &str) -> Option<String> {
        Some(format!(
            "/api/v1/guilds/{}/events/{}{action}?version={}",
            id(&self.guild_id)?,
            id(&self.id)?,
            self.version
        ))
    }

    pub fn attend(&self, reminder: Option<bool>) -> Option<Request> {
        let path = self.path("/attendance")?;
        Some(match reminder {
            Some(remind) => Request::Put(path, json!({"remind":remind})),
            None => Request::Delete(path),
        })
    }
    pub fn set_event_email(&self, enabled: bool) -> Option<Request> {
        if !self.attending || !self.remind || self.remind_email.is_none() {
            return None;
        }
        Some(Request::Put(
            self.path("/attendance")?,
            json!({"remind":true,"remind_email":enabled}),
        ))
    }
    pub fn dismiss(&self) -> Option<Request> {
        let mut path = self.path("/dismiss")?;
        if matches!(self.phase.as_str(), "soon" | "start") {
            path.push_str("&phase=");
            path.push_str(&self.phase);
        }
        Some(Request::Post(path, json!({})))
    }
}

impl Agenda {
    /// None when there is no future event to explain reminder timing for.
    pub fn upcoming_reminders(&self, now: DateTime<Utc>) -> Option<bool> {
        self.events.iter()
            .filter(|event| event.upcoming(now))
            .map(|event| event.attending && event.remind)
            .reduce(|a, b| a || b)
    }

    pub fn next(&self, now: DateTime<Utc>) -> Option<&Event> {
        self.events.iter().find(|e| e.upcoming(now)).or_else(|| self.events.first())
    }

    pub fn lookup(&self, guild: &str, rev: &Revision) -> Option<&Event> {
        self.events
            .iter()
            .find(|e| e.guild_id == guild && e.id == rev.0 && e.version == rev.1)
    }
    pub fn cancel(&self, guild: &str, rev: &Revision) -> Option<Request> {
        if !self.can_manage {
            return None;
        }
        Some(Request::Delete(self.lookup(guild, rev)?.path("")?))
    }

    pub fn save(&self, guild: &str, draft: Draft<'_>, rooms: &[Room], now: DateTime<Utc>) -> Option<Request> {
        let title = draft.title.trim();
        let description = draft.description.trim();
        let starts = local_time(draft.when)?;
        if !self.can_manage
            || !rooms.iter().any(|room| room.id == draft.channel)
            || !(1..=100).contains(&title.chars().count())
            || title.contains(['\0', '\n', '\r'])
            || description.chars().count() > 600
            || description.contains('\0')
            || starts <= now
            || starts > now.checked_add_months(Months::new(12))?
        {
            return None;
        }
        let mut body = json!({
            "title":title, "description":description, "channel_id":id(draft.channel)?,
            "starts_at":starts.to_rfc3339_opts(SecondsFormat::Secs,true),
        });
        let path = format!("/api/v1/guilds/{}/events", id(guild)?);
        if let Some(rev) = draft.revision {
            let event = self.lookup(guild, rev)?;
            if !event.upcoming(now) {
                return None;
            }
            body["version"] = json!(event.version);
            Some(Request::Put(format!("{path}/{}", id(&event.id)?), body))
        } else if self.events.len() < 50 {
            Some(Request::Post(path, body))
        } else {
            None
        }
    }
}

/// Request generations also cover view replacement. An old success cannot
/// reintroduce information cleared by a later revocation or disconnect.
pub(super) struct Snapshot<T> {
    pub data: Option<T>,
    pub loading: bool,
    pub failed: bool,
    pub token: u64,
}
impl<T> Default for Snapshot<T> {
    fn default() -> Self {
        Self {
            data: None,
            loading: false,
            failed: false,
            token: 0,
        }
    }
}
impl<T> Snapshot<T> {
    pub fn begin(&mut self, token: u64, invalidate: bool) {
        self.token = token;
        if invalidate {
            self.data = None;
        }
        self.loading = true;
        self.failed = false;
    }
    pub fn finish(&mut self, token: u64, result: Option<T>) -> bool {
        if !self.loading || self.token != token {
            return false;
        }
        self.loading = false;
        self.failed = result.is_none();
        self.data = result;
        true
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
