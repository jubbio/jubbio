//! Gateway membership and LiveKit room events can arrive in either order.
use super::{engine, HomeView, VoiceParticipant};
use crate::gw_stores::voice::{channel_id, is_leave, participant_sid, timestamp_ms};
use crate::wire::id;
use gpui::Context;
use serde_json::Value;
use std::sync::Arc;

impl HomeView {
    /// The panel and the overlay display the same room. Speaker changes arrive
    /// independently of gateway rows, and a mic toggle can precede its gateway echo.
    pub(crate) fn live_voice_participants(&self, guild: &str, channel: &str, me: Option<&str>) -> Vec<VoiceParticipant> {
        let mut people = if guild.starts_with("dm-call-") {
            self.dm_call_people(channel)
        } else {
            self.voice_participants(guild, channel)
        };
        let voice = &self.voice;
        for person in &mut people {
            if me == Some(person.user_id.as_str()) {
                person.self_mute = voice.self_mute || voice.self_deaf;
                person.self_deaf = voice.self_deaf;
            } else if voice.snapshot.phase == engine::Phase::Connected {
                if let Some(open) = voice.snapshot.mics.get(&person.user_id) {
                    person.self_mute = !open || person.self_deaf;
                }
            }
        }
        people
    }

    /// The room can already show a remote participant before the gateway join arrives.
    pub(super) fn voice_joined_at_ms(&self, guild: &str, channel: &str, user: &str) -> Option<i64> {
        let row = self.stores.voice_states.get(guild).and_then(|rows| rows.get(user));
        if row.is_some_and(|row| channel_id(row).as_deref() != Some(channel)) {
            return None;
        }
        if self.voice.guild_id.as_deref() == Some(guild) && self.voice.is_in(channel) {
            if let Some(peer) = self.voice.connected_members.get(user) {
                if peer.joined_at_ms > 0
                    && row.and_then(participant_sid).is_none_or(|sid| sid == peer.sid)
                    && !self.stores.voice_session_ended(&peer.sid)
                {
                    return Some(peer.joined_at_ms);
                }
            }
        }
        timestamp_ms(&row?["joined_at"])
    }

    /// Only compare complete, connected rosters. An unpublished track, an empty
    /// reconnect snapshot or a gateway-only member is not evidence of a leave.
    pub(super) fn sync_voice_roster(&mut self, next: &engine::Snapshot, cx: &mut Context<Self>) {
        if next.phase != engine::Phase::Connected || Arc::ptr_eq(&self.voice.connected_members, &next.remote_members) {
            return;
        }
        let Some((guild, channel)) = self.voice.guild_id.as_deref().zip(self.voice.channel_id.as_deref()) else {
            return;
        };
        if guild.starts_with("dm-call-") {
            return;
        }
        let previous = std::mem::replace(&mut self.voice.connected_members, next.remote_members.clone());
        let revision = self.stores.voice_revision;
        for (user, old) in previous.iter() {
            if user == &next.identity {
                continue;
            }
            if let Some(new) = next.remote_members.get(user) {
                if new.sid != old.sid {
                    // A watch receiver can see a rejoin without an empty intermediate snapshot.
                    self.stores
                        .replace_voice_session(guild, user, channel, &old.sid, &new.sid, new.joined_at_ms);
                }
                continue;
            }
            self.stores
                .remove_voice_user(guild, user, Some(channel), Some(&old.sid));
        }
        if revision != self.stores.voice_revision {
            if let Some(panes) = &self.panes {
                panes.invalidate_rail(cx);
            }
        }
    }

    /// A gateway leave without a SID must also retire a LiveKit-only fallback
    /// until the media event catches up. A new connection has a different SID.
    pub(super) fn observe_voice_departure(&mut self, kind: &str, data: &Value) {
        let closed = matches!(kind, "voice_room_closed" | "voice_room_deleted");
        let moving = kind == "voice_user_moved";
        if !closed && !moving && !is_leave(kind, data) {
            return;
        }
        let Some((guild, channel)) = self.voice.guild_id.as_deref().zip(self.voice.channel_id.as_deref()) else {
            return;
        };
        if guild.starts_with("dm-call-") || id(&data["guild_id"]).as_deref() != Some(guild) {
            return;
        }
        let source = channel_id(data);
        if source.as_deref().is_some_and(|room| room != channel) {
            return;
        }
        if closed {
            if source.is_some() {
                for member in self.voice.connected_members.values() {
                    self.stores.end_voice_session(&member.sid);
                }
            }
            return;
        }
        if !moving && participant_sid(data).is_some() {
            return;
        }
        let Some(user) = id(&data["user_id"]) else { return };
        if self
            .stores
            .voice_states
            .get(guild)
            .and_then(|rows| rows.get(&user))
            .and_then(channel_id)
            .as_deref()
            == Some(channel)
        {
            return;
        }
        if let Some(member) = self.voice.connected_members.get(&user) {
            self.stores.end_voice_session(&member.sid);
        }
    }
}

#[cfg(test)]
mod tests;
