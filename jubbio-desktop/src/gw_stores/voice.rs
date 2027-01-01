//! Guild voice membership is independent of microphone and track state.
use super::{Entities, GatewayStores};
use crate::wire::{id, merge};
use serde_json::{json, Value};
use std::collections::VecDeque;

const HISTORY_LIMIT: usize = 256;

#[derive(Clone, Default)]
pub(super) struct History {
    ended: VecDeque<String>,
    changes: VecDeque<Change>,
}

#[derive(Clone)]
struct Change {
    guild: String,
    user: String,
    channel: String,
    at: i64,
    joined: bool,
}

impl History {
    // Both token issuance and the participant webhook publish a join. Only the
    // latter has a SID, but both have the voice service's original event time.
    fn stale(&mut self, guild: &str, user: &str, channel: &str, joined: bool, data: &Value) -> bool {
        let Some(at) = data["timestamp"]
            .as_str()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .and_then(|t| t.timestamp_nanos_opt())
        else {
            return false;
        };
        // A late departure in A must not override a join in B. A newer join,
        // however, supersedes earlier joins anywhere in the same guild.
        if self.changes.iter().rev().any(|old| {
            old.at > at && old.guild == guild && old.user == user && (old.channel == channel || (joined && old.joined))
        }) {
            return true;
        }
        if self.changes.len() >= HISTORY_LIMIT {
            self.changes.pop_front();
        }
        self.changes.push_back(Change {
            guild: guild.into(),
            user: user.into(),
            channel: channel.into(),
            at,
            joined,
        });
        false
    }
}

pub(crate) fn participant_sid(row: &Value) -> Option<&str> {
    row["metadata"]["participant_sid"]
        .as_str()
        .or_else(|| row["participant_sid"].as_str())
        .filter(|sid| !sid.is_empty())
}

pub(crate) fn channel_id(data: &Value) -> Option<String> {
    id(&data["channel_id"]).filter(|channel| channel != "0")
}

/// Voice snapshots use Unix seconds, while live events may carry milliseconds or RFC 3339.
pub(crate) fn timestamp_ms(value: &Value) -> Option<i64> {
    let ms = if let Some(n) = value.as_f64().or_else(|| value.as_str()?.parse::<f64>().ok()) {
        if n < 1e11 { (n * 1000.0) as i64 } else { n as i64 }
    } else {
        chrono::DateTime::parse_from_rfc3339(value.as_str()?).ok()?.timestamp_millis()
    };
    (ms > 0).then_some(ms)
}

pub(crate) fn is_leave(kind: &str, data: &Value) -> bool {
    kind == "voice_user_left"
        || (matches!(kind, "voice_state_update" | "VOICE_STATE_UPDATE")
            && data.get("channel_id").is_some()
            && channel_id(data).is_none())
}

impl GatewayStores {
    pub(super) fn seed_voice(&mut self, guild: &str, data: &Value) {
        let Some(rows) = data.as_array() else { return };
        let mut voices = Entities::with_capacity(rows.len());
        let mut order = Vec::with_capacity(rows.len());
        for row in rows {
            let Some(user) = id(&row["user_id"]) else { continue };
            if channel_id(row).is_none() || participant_sid(row).is_some_and(|sid| self.voice_session_ended(sid)) {
                continue;
            }
            if voices.insert(user.clone(), row.clone()).is_none() {
                order.push(user);
            }
        }
        if !voices.is_empty() || self.voice_states.get(guild).is_some_and(|old| !old.is_empty()) {
            self.voice_revision += 1;
        }
        self.voice_states.insert(guild.to_owned(), voices);
        self.voice_order.insert(guild.to_owned(), order);
    }

    // Member enrichment can delay a join until after the leave. Keep a bounded,
    // in-memory history of LiveKit participant SIDs, never a ban on a user id.
    pub(crate) fn voice_session_ended(&self, sid: &str) -> bool {
        self.voice_history.ended.iter().rev().any(|old| old == sid)
    }

    pub(crate) fn end_voice_session(&mut self, sid: &str) {
        if sid.is_empty() || self.voice_session_ended(sid) {
            return;
        }
        if self.voice_history.ended.len() >= HISTORY_LIMIT {
            self.voice_history.ended.pop_front();
        }
        self.voice_history.ended.push_back(sid.to_owned());
    }

    pub(crate) fn replace_voice_session(&mut self, guild: &str, user: &str, channel: &str, old: &str, new: &str, joined_at_ms: i64) {
        self.end_voice_session(old);
        let Some(row) = self.voice_states.get_mut(guild).and_then(|rows| rows.get_mut(user)) else {
            return;
        };
        if channel_id(row).as_deref() != Some(channel) || participant_sid(row) != Some(old) {
            return;
        }
        row["voice_app"] = json!("");
        row["joined_at"] = json!(if joined_at_ms > 0 { joined_at_ms / 1000 } else { chrono::Utc::now().timestamp() });
        if row["metadata"]["participant_sid"].is_string() {
            row["metadata"]["participant_sid"] = Value::String(new.into());
        } else {
            row["participant_sid"] = Value::String(new.into());
        }
        self.voice_revision += 1;
    }

    pub(crate) fn remove_voice_user(&mut self, guild: &str, user: &str, channel: Option<&str>, sid: Option<&str>) {
        let row = self.voice_states.get(guild).and_then(|voices| voices.get(user));
        let current_sid = row.and_then(participant_sid);
        let matches = row.is_some_and(|row| channel.is_none_or(|channel| channel_id(row).as_deref() == Some(channel)))
            && !sid.zip(current_sid).is_some_and(|(left, current)| left != current);
        if let Some(left) = sid {
            // A repeated leave can arrive after a fresh READY without SIDs.
            if self.voice_session_ended(left) && current_sid.is_none() {
                return;
            }
            self.end_voice_session(left);
        } else if matches {
            if let Some(old) = current_sid.map(str::to_owned) {
                self.end_voice_session(&old);
            }
        }
        if !matches {
            return;
        }
        if let Some(voices) = self.voice_states.get_mut(guild) {
            voices.remove(user);
        }
        if let Some(order) = self.voice_order.get_mut(guild) {
            order.retain(|id| id != user);
        }
        self.voice_revision += 1;
    }

    pub(crate) fn close_voice_room(&mut self, guild: &str, channel: &str) {
        let Some(voices) = self.voice_states.get_mut(guild) else {
            return;
        };
        let before = voices.len();
        let mut sessions = Vec::new();
        voices.retain(|_, row| {
            if channel_id(row).as_deref() != Some(channel) {
                return true;
            }
            if let Some(sid) = participant_sid(row) {
                sessions.push(sid.to_owned());
            }
            false
        });
        if voices.len() != before {
            if let Some(order) = self.voice_order.get_mut(guild) {
                order.retain(|user| voices.contains_key(user));
            }
            self.voice_revision += 1;
        }
        for sid in sessions {
            self.end_voice_session(&sid);
        }
    }

    pub(super) fn voice_event(
        &mut self,
        kind: &str,
        data: &Value,
        guild: String,
        user: String,
        local_confirmation: bool,
    ) {
        let source = channel_id(data);
        let sid = participant_sid(data);
        if kind != "voice_user_left" && sid.is_some_and(|s| self.voice_session_ended(s)) {
            return;
        }
        if matches!(kind, "voice_user_joined" | "voice_user_left")
            && source.as_deref().is_some_and(|channel| {
                self.voice_history
                    .stale(&guild, &user, channel, kind == "voice_user_joined", data)
            })
        {
            if kind == "voice_user_left" {
                if let Some(sid) = sid {
                    self.end_voice_session(sid);
                }
            }
            return;
        }
        if is_leave(kind, data) {
            self.remove_voice_user(&guild, &user, source.as_deref(), sid);
            return;
        }
        let moving = kind == "voice_user_moved";
        let joining = kind == "voice_user_joined" || moving || local_confirmation;
        let current = self.voice_states.get(&guild).and_then(|voices| voices.get(&user));
        let previous = current.and_then(channel_id);
        let previous_sid = current.and_then(participant_sid);
        if kind == "voice_app_update" {
            // A delayed presence update never admits anyone or alters their channel or media.
            let Some(app) = data["voice_app"].as_str().filter(|id| matches!(*id, "" | "seyir" | "tuval" | "social-room")) else { return };
            if source.is_none() || source != previous || sid.zip(previous_sid).is_some_and(|(a,b)| a != b) { return; }
            if let Some(row) = self.voice_states.get_mut(&guild).and_then(|rows| rows.get_mut(&user)) {
                if row["voice_app"] != app {
                    row["voice_app"] = json!(app);
                    self.voice_revision += 1;
                }
            }
            return;
        }
        let destination = if moving {
            id(&data["target_channel_id"])
                .or_else(|| id(&data["new_channel_id"]))
                .or_else(|| source.clone())
        } else {
            source.clone().or_else(|| id(&data["new_channel_id"]))
        };
        if !joining {
            // Delayed stream/camera and mute events may only patch a live row.
            if current.is_none()
                || destination
                    .as_ref()
                    .is_some_and(|channel| Some(channel) != previous.as_ref())
                || sid.zip(previous_sid).is_some_and(|(a, b)| a != b)
                || (data.get("channel_id").is_some() && source.is_none())
            {
                return;
            }
        } else if destination.is_none()
            || (moving && previous.is_some() && source.is_some() && previous != source && previous != destination)
        {
            return;
        }
        let Some(channel) = destination.or_else(|| previous.clone()) else {
            return;
        };
        let new_session = previous.as_ref() != Some(&channel) || sid.zip(previous_sid).is_some_and(|(a, b)| a != b);
        if new_session {
            if let Some(old) = previous_sid.filter(|old| Some(*old) != sid).map(str::to_owned) {
                self.end_voice_session(&old);
            }
            self.voice_revision += 1;
        }
        let voices = self.voice_states.entry(guild.clone()).or_default();
        if !voices.contains_key(&user) {
            self.voice_order.entry(guild).or_default().push(user.clone());
        }
        let row = voices.entry(user.clone()).or_insert_with(|| json!({}));
        if new_session && moving {
            if let Some(fields) = row.as_object_mut() {
                fields.remove("voice_app");
                fields.remove("participant_sid");
                fields.remove("metadata");
            }
        } else if new_session {
            *row = json!({});
        }
        // A token or settings patch can replace metadata without a SID.
        if data.get("metadata").is_some() && sid.is_none() {
            if let Some(old) = participant_sid(row).map(str::to_owned) {
                row["participant_sid"] = Value::String(old);
            }
        }
        // The token and the participant webhook can report the same join. Capture the
        // first event time once, before later track/mute updates overwrite timestamp.
        let joined_at = data.get("joined_at").filter(|at| timestamp_ms(at).is_some())
            .or_else(|| row.get("joined_at").filter(|at| !new_session && timestamp_ms(at).is_some()))
            .cloned()
            .or_else(|| joining.then(|| {
                let seconds = timestamp_ms(&data["timestamp"]).map(|ms| ms / 1000).unwrap_or_else(|| chrono::Utc::now().timestamp());
                json!(seconds)
            }));
        merge(row, &data["user"]);
        merge(row, data);
        if let Some(joined_at) = joined_at {
            row["joined_at"] = joined_at;
        }
        row["channel_id"] = json!(channel);
        row["user_id"] = json!(user);
    }
}
