//! Unread messages and mentions per channel (web `unreadMessagesStore`; Slint client `realtime/stores.rs`
//! `reads`). Seeded from the READY read states, raised by new messages in channels that are not open
//! and cleared when a channel is opened or acknowledged. Muted servers are not handled yet.
use serde_json::Value;
use std::collections::HashMap;

#[derive(Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Read {
    pub unread: u64,
    pub mentions: u64,
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct Unread {
    reads: HashMap<String, Read>,
    /// Channel to server, `None` for direct messages.
    guilds: HashMap<String, Option<String>>,
    #[serde(skip)]
    read_revision: u64,
    #[serde(skip)]
    read_revisions: HashMap<String, u64>,
    // Invalidate row visibility when unread presence or the thread fallback state changes.
    sidebar_revision: u64,
}

pub(crate) struct ReadCheckpoint {
    before: Read,
    revision: u64,
}

fn id_of(value: &Value) -> Option<String> {
    match value {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn count(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

impl Unread {
    pub(crate) fn forget_guild(&mut self, guild: &str) {
        self.guilds.retain(|channel, owner| {
            if owner.as_deref() != Some(guild) {
                return true;
            }
            self.reads.remove(channel);
            self.read_revisions.remove(channel);
            false
        });
        self.sidebar_revision = self.sidebar_revision.wrapping_add(1);
    }

    pub(crate) fn sidebar_revision(&self) -> u64 {
        self.sidebar_revision
    }

    /// The READY data: `read_states`, with the channels of `guilds` telling which server owns a channel.
    pub fn seed(&mut self, data: &Value) -> bool {
        let Some(states) = data["read_states"].as_array() else {
            return false;
        };
        let mut owners: HashMap<String, String> = HashMap::new();
        for guild in data["guilds"].as_array().into_iter().flatten() {
            let Some(guild_id) = id_of(&guild["id"]) else { continue };
            for channel in guild["channels"].as_array().into_iter().flatten() {
                if let Some(channel_id) = id_of(&channel["id"]) {
                    owners.insert(channel_id, guild_id.clone());
                }
            }
        }
        let mut seen = std::collections::HashSet::with_capacity(states.len());
        let mut changed = !self.read_revisions.is_empty();
        self.read_revisions.clear();
        for row in states {
            let Some(channel) = id_of(&row["channel_id"]) else {
                continue;
            };
            let guild = id_of(&row["guild_id"])
                .filter(|guild| guild != "0")
                .or_else(|| owners.get(&channel).cloned());
            let unread = match row["has_unread"].as_bool() {
                Some(false) => 0,
                Some(true) => count(&row["unread_count"]).unwrap_or(0).max(1),
                None => count(&row["unread_count"]).unwrap_or(0),
            };
            let mentions = count(&row["mention_count"]).unwrap_or(0);
            if self.guilds.get(&channel) != Some(&guild) {
                self.guilds.insert(channel.clone(), guild);
                changed = true;
            }
            let next = Read { unread, mentions };
            if self.reads.get(&channel) != Some(&next) {
                self.reads.insert(channel.clone(), next);
                changed = true;
            }
            seen.insert(channel);
        }
        if self.reads.len() != seen.len() {
            self.reads.retain(|channel, _| seen.contains(channel));
            changed = true;
        }
        self.guilds.retain(|channel, _| seen.contains(channel));
        if changed {
            self.sidebar_revision = self.sidebar_revision.wrapping_add(1);
        }
        true
    }

    /// A message arrived in a channel that is not open.
    pub fn message(&mut self, channel: &str, guild: Option<&str>, mention: bool) {
        self.guilds.entry(channel.to_owned()).or_insert_with(|| {
            guild
                .filter(|guild| !guild.is_empty() && *guild != "0")
                .map(str::to_owned)
        });
        let read = self.reads.entry(channel.to_owned()).or_default();
        let before = *read;
        read.unread = (read.unread + 1).min(100);
        if mention {
            read.mentions += 1;
        }
        if (before.unread == 0 && read.unread != 0) || (before.mentions == 0 && read.mentions != 0) {
            self.sidebar_revision = self.sidebar_revision.wrapping_add(1);
        }
    }

    /// A later mention envelope upgrades an already-counted message without another unread.
    pub(crate) fn add_message_mention(&mut self, channel: &str) {
        let Some(read) = self.reads.get_mut(channel).filter(|read| read.unread > 0) else { return };
        read.mentions = read.mentions.saturating_add(1);
        self.sidebar_revision = self.sidebar_revision.wrapping_add(1);
    }

    /// Returns true when something was unread.
    pub fn clear(&mut self, channel: &str) -> bool {
        self.read_revision = self.read_revision.wrapping_add(1);
        let had_state = self.has_state(channel);
        self.read_revisions.insert(channel.to_owned(), self.read_revision);
        let cleared = match self.reads.get_mut(channel) {
            Some(read) if read.unread > 0 || read.mentions > 0 => {
                *read = Read::default();
                true
            }
            _ => false,
        };
        if !had_state || cleared {
            self.sidebar_revision = self.sidebar_revision.wrapping_add(1);
        }
        cleared
    }

    pub(crate) fn begin_read(&mut self, channel: &str) -> ReadCheckpoint {
        let before = self.channel(channel);
        self.clear(channel);
        ReadCheckpoint { before, revision: self.read_revision }
    }

    pub(crate) fn rollback_read(&mut self, channel: &str, checkpoint: ReadCheckpoint) {
        // New messages are retained and added to the restored counts. A later ACK/READY
        // supersedes this transaction, and must never be undone by its failed request.
        if self.read_revisions.get(channel) != Some(&checkpoint.revision) { return; }
        let read = self.reads.entry(channel.to_owned()).or_default();
        read.unread = read.unread.saturating_add(checkpoint.before.unread);
        read.mentions = read.mentions.saturating_add(checkpoint.before.mentions);
        if checkpoint.before != Read::default() {
            self.sidebar_revision = self.sidebar_revision.wrapping_add(1);
        }
    }

    pub(crate) fn finish_read(&mut self, channel: &str, checkpoint: ReadCheckpoint, unread: u64, mentions: u64) {
        if self.read_revisions.get(channel) != Some(&checkpoint.revision) || self.channel(channel).unread > 0 { return; }
        self.reads.insert(channel.to_owned(), Read { unread, mentions });
        self.sidebar_revision = self.sidebar_revision.wrapping_add(1);
    }

    /// The channels of a server that have unread messages or mentions.
    pub fn channels_of(&self, guild: &str) -> Vec<String> {
        let mut ids: Vec<String> = self
            .reads
            .iter()
            .filter(|(channel, read)| {
                (read.unread > 0 || read.mentions > 0)
                    && self.guilds.get(*channel).and_then(|owner| owner.as_deref()) == Some(guild)
            })
            .map(|(channel, _)| channel.clone())
            .collect();
        ids.sort();
        ids
    }

    pub(crate) fn unread_channels(&self)->Vec<String>{self.reads.iter().filter(|(_,read)|read.unread>0).map(|(id,_)|id.clone()).collect()}
    pub fn channel(&self, channel: &str) -> Read {
        self.reads.get(channel).copied().unwrap_or_default()
    }

    pub(crate) fn has_state(&self, channel: &str) -> bool {
        self.reads.contains_key(channel) || self.read_revisions.contains_key(channel)
    }

    /// What the server says about a topic: unless a live message or a read already touched it since the request started.
    pub(crate) fn hydrate(&mut self, channel: &str, guild: &str, unread: u64, mentions: u64) {
        if self.read_revisions.contains_key(channel) || self.reads.get(channel).is_some_and(|read| read.unread > unread || read.mentions > mentions) {
            return;
        }
        let next = Read { unread, mentions };
        if self.reads.insert(channel.to_owned(), next) != Some(next) {
            self.sidebar_revision = self.sidebar_revision.wrapping_add(1);
        }
        self.guilds.insert(channel.to_owned(), Some(guild.to_owned()));
    }

    pub(crate) fn seed_thread_unread(&mut self, channel: &str, guild: &str) {
        if !self.has_state(channel) {
            self.reads.insert(channel.to_owned(), Read { unread: 1, mentions: 0 });
            self.sidebar_revision = self.sidebar_revision.wrapping_add(1);
            self.guilds.insert(channel.to_owned(), Some(guild.to_owned()));
        }
    }

    /// Unread messages and mentions summed over the channels of a server.
    pub fn guild(&self, guild: &str) -> Read {
        let mut total = Read::default();
        for (channel, read) in &self.reads {
            if self.guilds.get(channel).and_then(|owner| owner.as_deref()) == Some(guild) {
                total.unread += read.unread;
                total.mentions += read.mentions;
            }
        }
        total
    }

    /// Unread direct messages in all conversations.
    pub fn direct(&self) -> u64 {
        self.reads
            .iter()
            .filter(|(channel, _)| self.guilds.get(*channel).is_none_or(Option::is_none))
            .map(|(_, read)| read.unread)
            .sum()
    }
}

/// Whether a message payload mentions the user (`mentions_user` of the Slint client's message store).
pub fn mentions_me(raw: &Value, me: i64) -> bool {
    if raw["has_mention"].as_bool() == Some(true) {
        return true;
    }
    let me = me.to_string();
    let mentions = &raw["mentions"];
    let flag = |key: &str| raw[key].as_bool().unwrap_or(false) || mentions[key].as_bool().unwrap_or(false);
    if flag("mention_everyone") || flag("mention_here") || flag("everyone") {
        return true;
    }
    let users = if mentions.is_array() {
        mentions
    } else {
        &mentions["users"]
    };
    if users
        .as_array()
        .into_iter()
        .flatten()
        .any(|user| id_of(&user["id"]).as_deref() == Some(me.as_str()))
    {
        return true;
    }
    let content = raw["content"].as_str().unwrap_or("");
    content.contains(&format!("<@{me}>")) || content.contains(&format!("<@!{me}>"))
}

#[cfg(test)]
mod dm_read_tests {
    use super::*;
    #[test]
    fn failed_read_restores_old_counts_without_losing_arrivals() {
        let mut reads = Unread::default();
        reads.message("1", None, true);
        let checkpoint = reads.begin_read("1");
        reads.message("1", None, false);
        reads.rollback_read("1", checkpoint);
        assert_eq!(reads.channel("1").unread, 2);
        assert_eq!(reads.channel("1").mentions, 1);
    }
    #[test]
    fn later_ack_prevents_a_failed_older_read_from_restoring_counts() {
        let mut reads = Unread::default();
        reads.message("1", None, false);
        let checkpoint = reads.begin_read("1");
        reads.clear("1");
        reads.rollback_read("1", checkpoint);
        assert_eq!(reads.channel("1").unread, 0);
    }
    #[test]
    fn successful_old_request_does_not_erase_a_new_message() {
        let mut reads = Unread::default();
        reads.message("1", None, false);
        let checkpoint = reads.begin_read("1");
        reads.message("1", None, true);
        reads.finish_read("1", checkpoint, 0, 0);
        assert_eq!(reads.channel("1").unread, 1);
        assert_eq!(reads.channel("1").mentions, 1);
    }
}
