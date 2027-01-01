//! A replaced READY or REST list may invalidate a room without a channel
//! update event. Check the parent of an open forum post, not its thread id.
use super::*;

impl HomeView {
    pub(crate) fn remember_preview_locks(&mut self, guild: String, locked: Option<HashSet<String>>) {
        if locked.as_ref().is_some_and(HashSet::is_empty) {
            self.guild_community.preview_locks.remove(&guild);
        } else if self.data().is_some_and(|data| data.guilds.iter().any(|g| g.id == guild)) {
            self.guild_community.preview_locks.insert(guild, locked);
        }
    }

    /// Search and moderation keep rows across frames. Never rely on the
    /// permissions that happened to be current when a page was fetched.
    fn history_target_allowed(&self, guild: &str, id: &str, moderation: bool) -> bool {
        use crate::chat::message_policy::{channel_has_permission, ADMINISTRATOR, MANAGE_MESSAGES};
        if !self.tools_online()
            || guild.is_empty()
            || guild == "0"
            || id.is_empty()
            || !self.data().is_some_and(|data| data.guilds.iter().any(|g| g.id == guild))
            || self.history_permissions_pending(guild)
        {
            return false;
        }
        let access = self.resolved_guild_access(guild);
        let admin = access.has(ADMINISTRATOR);
        if moderation && !access.has(MANAGE_MESSAGES) || !admin && self.channel_sync.history_loading(guild) {
            return false;
        }
        let topic = self.forum_unread.get(id);
        if topic.is_some_and(|t| t.guild != guild) {
            return false;
        }
        let current = self.current_room(guild, id);
        let parent = if let Some(ch) = current.as_ref().filter(|ch| ch.channel_type == "thread") {
            let parent = ch.parent_id.as_deref().or_else(|| topic.map(|t| t.forum.as_str()));
            if parent.is_none() || topic.is_some_and(|t| Some(t.forum.as_str()) != parent) {
                return false;
            }
            parent
        } else {
            topic.map(|t| t.forum.as_str())
        };
        let target = parent.unwrap_or(id);
        let Some(ch) = self.current_room(guild, target) else { return false };
        if parent.is_some() && ch.channel_type != "forum" {
            return false;
        }
        // /tools is scoped to the selected guild. For other guilds the
        // inbox uses the membership-filtered channels from READY or REST.
        // Do not require a tools panel to be open for every inbox row.
        if !access.owner
            && matches!(ch.channel_type.as_str(), "text" | "voice")
            && self.protected_rooms(guild).is_none()
            && (self.channel_sidebar_guild().as_deref() == Some(guild)
                || self.server_settings.as_ref().is_some_and(|s| s.guild_id == guild)
                || self.guild_community.preview_locks.get(guild).is_some_and(|rooms| {
                    rooms.as_ref().is_none_or(|ids| ids.contains(target))
                }))
        {
            return false;
        }
        self.preview_access(Some(guild), target, true)
            && (!moderation || admin || channel_has_permission(ch.effective_permissions, MANAGE_MESSAGES))
    }

    fn history_forward_allowed(&self, guild: &str, channel: &str) -> bool {
        if guild.is_empty() || guild == "0" {
            return !channel.is_empty() && self.forum_unread.get(channel).is_none()
                && self.data().is_some_and(|d| d.dms.iter().any(|dm| dm.channel_id == channel));
        }
        self.history_target_allowed(guild, channel, false)
    }

    fn history_source_allowed(&self, source: Option<&Value>) -> bool {
        source.filter(|v| !v.is_null()).is_none_or(|source| {
            let guild = crate::wire::id(&source["guild_id"]).unwrap_or_default();
            let channel = crate::wire::id(&source["channel_id"]).unwrap_or_default();
            self.history_forward_allowed(&guild, &channel)
        })
    }

    /// The inbox summary, its full message and any forwarded body can
    /// arrive separately. Recheck both scopes before preloading media.
    pub(crate) fn inbox_history_allowed(&self, item: &crate::inbox::Item, row: Option<&crate::app_api::Message>) -> bool {
        let Some(channel) = item.channel.as_deref() else { return false };
        let guild = item.guild.as_deref().filter(|id| !id.is_empty() && *id != "0");
        let same_guild = |id: &str| if id.is_empty() || id == "0" { guild.is_none() } else { guild == Some(id) };
        self.room_history_preview_allowed(guild, channel)
            && crate::wire::id(&item.raw["guild_id"]).as_deref().is_none_or(same_guild)
            && crate::wire::id(&item.raw["channel_id"]).as_deref().is_none_or(|id| id == channel)
            && self.history_source_allowed(item.raw.get("forwarded_from"))
            && row.is_none_or(|row| {
                item.message.as_deref() == Some(row.id.as_str())
                    && row.channel_id == channel
                    && (row.guild_id.is_empty() || same_guild(&row.guild_id))
                    && self.history_source_allowed(row.forwarded_from.as_ref())
            })
    }

    pub(crate) fn moderation_row_allowed(&self, guild: &str, row: &crate::app_api::Message) -> bool {
        if (!row.guild_id.is_empty() && row.guild_id != guild)
            || !self.history_target_allowed(guild, &row.channel_id, true)
        {
            return false;
        }
        self.history_source_allowed(row.forwarded_from.as_ref())
    }

    pub(crate) fn search_row_allowed(&self, row: &crate::rest::search::SearchMessage) -> bool {
        let Some((guild, channel)) = self.message_search.scope.as_ref() else { return false };
        if !self.search_visible() {
            return false;
        }
        if let Some(guild) = guild {
            if (!row.guild_id.is_empty() && &row.guild_id != guild)
                || !self.history_target_allowed(guild, &row.channel_id, false)
            {
                return false;
            }
        } else if (!row.guild_id.is_empty() && row.guild_id != "0") || &row.channel_id != channel {
            return false;
        }
        row.forwarded_from.as_ref().is_none_or(|source| self.history_forward_allowed(&source.guild_id, &source.channel_id))
    }

    fn room_visible(&self, guild: &str, ch: &Channel) -> bool {
        self.room_mask(guild, ch, VIEW_CHANNEL)
            && (!ch.is_nsfw || self.guild_community.approved.contains(&(guild.to_owned(), ch.id.clone())))
    }

    /// A preview never asks for admission. Navigation still goes through the
    /// full entry check. Unknown guild rooms must not use a cached body.
    pub(crate) fn room_preview_allowed(&self, guild: Option<&str>, id: &str) -> bool {
        self.preview_access(guild, id, false)
    }

    /// Previously sent messages need the same history permission even when
    /// an inbox row or a search result still has the body cached.
    pub(crate) fn room_history_preview_allowed(&self, guild: Option<&str>, id: &str) -> bool {
        self.history_forward_allowed(guild.unwrap_or_default(), id)
    }

    fn preview_access(&self, guild: Option<&str>, id: &str, history: bool) -> bool {
        use crate::chat::message_policy::{channel_has_permission, ADMINISTRATOR, READ_MESSAGE_HISTORY};
        let Some(guild) = guild.filter(|g| !g.is_empty() && *g != "0") else {
            return true;
        };
        let id = self.forum_unread.get(id).filter(|topic| topic.guild == guild)
            .map(|topic| topic.forum.as_str()).unwrap_or(id);
        let Some(room) = self.current_room(guild, id) else { return false };
        if !self.room_visible(guild, &room) {
            return false;
        }
        if history
            && !self.resolved_guild_access(guild).has(ADMINISTRATOR)
            && !channel_has_permission(room.effective_permissions, READ_MESSAGE_HISTORY)
        {
            return false;
        }
        let key = (guild.to_owned(), id.to_owned());
        if self.guild_community.suspended.as_ref() == Some(&key) {
            return false;
        }
        if let Some(lock) = self.protected_rooms(guild).and_then(|list| list.iter().find(|r| r.id == id)) {
            return lock.admitted && (lock.admission_ms.is_none()
                || self.guild_community.leases.get(&key).is_some_and(|(_, lease)| !lease.expired()));
        }
        true
    }

    pub(crate) fn stream_preview_allowed(&self, guild: &str, id: &str) -> bool {
        self.tools_online()
            && self.channel_sidebar_guild().as_deref() == Some(guild)
            && self.protected_rooms(guild).is_some()
            && self.room_preview_allowed(Some(guild), id)
            && self.current_room(guild, id).is_some_and(|c| self.room_mask(guild, &c, CONNECT))
    }

    /// A voice join may still be waiting for the asynchronous /entry check.
    pub(crate) fn pending_voice_entry(&self, guild: &str, id: &str) -> bool {
        self.guild_community.door.as_ref()
            .is_some_and(|door| door.join && door.busy && door.guild == guild && door.id == id)
    }

    pub(crate) fn reconcile_visible_rooms(&mut self, guild: &str, rows: &[ChannelCategory], cx: &mut Context<Self>) {
        self.guild_community.approved.retain(|(g, id)| {
            g != guild || gate_channel(rows, id).is_some_and(|c| c.is_nsfw)
        });
        if self.channel_sidebar_guild().as_deref() == Some(guild) {
            let open = self.server.as_ref().and_then(|state| {
                state.forum.as_ref().map(|f| f.channel.clone()).or_else(|| state.channel.clone())
            });
            if let Some(id) = open {
                if !gate_channel(rows, &id).is_some_and(|c| self.room_visible(guild, c)) {
                    self.revoke_room(guild, &id, cx);
                }
            }
        }
        if self.voice.guild_id.as_deref() == Some(guild) {
            if let Some(id) = self.voice.channel_id.clone().filter(|id| self.voice.is_in(id)) {
                match gate_channel(rows, &id) {
                    Some(c) if self.room_visible(guild, c) => {
                        if !self.room_mask(guild, c, CONNECT) {
                            self.leave_voice(cx);
                        }
                    }
                    _ => self.revoke_room(guild, &id, cx),
                }
            }
        }
    }

    /// Run after matching the old selection against the new guild indices,
    /// before restoring subscriptions or loading any channel history.
    pub(crate) fn reconcile_ready_rooms(&mut self, cx: &mut Context<Self>) {
        self.sync_room_scope(cx);
        // A new READY supplies the current membership-filtered room list.
        // Retain known passwords but drop obsolete guilds and unknowns.
        let joined: HashSet<_> = self.data().into_iter()
            .flat_map(|d| d.guilds.iter().map(|g| g.id.clone())).collect();
        self.guild_community.preview_locks.retain(|guild, locks| joined.contains(guild) && locks.is_some());
        self.guild_community.door = None;
        self.clear_stream_previews(None, None);
        let active = self.channel_sidebar_guild();
        if let Some(guild) = &active {
            let rooms = self.known_channels(guild);
            self.reconcile_visible_rooms(guild, rooms.as_deref().unwrap_or_default(), cx);
            if let Some(mut rows) = rooms {
                crate::server::order(&mut rows);
                if let Some(state) = self.server.as_mut() {
                    state.set_channels(Fetch::Ready(rows));
                }
            } else if let Some(state) = self.server.as_mut() {
                let index = state.guild;
                state.set_channels(Fetch::Loading);
                self.show_guild_channels(index, crate::guild_channels::Trigger::Enter, cx);
            }
        }
        // A voice room remains live when the user is reading another guild or
        // a DM. A DM call has its own membership and is not a guild channel.
        if let Some(guild) = self.voice.guild_id.clone().filter(|g| valid_id(g) && active.as_ref() != Some(g)) {
            let rooms = self.known_channels(&guild).unwrap_or_default();
            self.reconcile_visible_rooms(&guild, &rooms, cx);
        }
    }
}
