//! Message threads are joined by creating or replying. Membership comes from one
//! guild request, independent of the parent channel's loaded message window.
use super::*;
use crate::chat::message_policy::{channel_has_permission, READ_MESSAGE_HISTORY};
use crate::rest::forum::SubscribedForumThread;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Clone, Deserialize)]
pub(crate) struct JoinedThread {
    guild_id: String,
    parent_id: String,
    pub(crate) source_message_id: String,
    status: String,
    #[serde(default)]
    unread_count: u64,
    #[serde(default)]
    mention_count: u64,
    #[serde(flatten)]
    pub(crate) thread: SubscribedForumThread,
}

#[derive(Deserialize)]
struct Response {
    data: Vec<JoinedThread>,
}

#[derive(Default)]
pub(crate) struct JoinedRequest {
    requested: Option<(u64, u64)>,
    refresh: Option<gpui::Task<()>>,
}

fn group_active(guild: &str, rows: Vec<JoinedThread>) -> HashMap<String, Vec<JoinedThread>> {
    let mut parents = HashMap::<String, Vec<JoinedThread>>::new();
    let mut seen = HashSet::new();
    for row in rows {
        let thread = &row.thread;
        if row.guild_id != guild
            || !matches!(row.status.as_str(), "open" | "locked")
            || thread.is_archived
            || thread.name.trim().is_empty()
            || row.parent_id == thread.thread_channel_id
            || [&thread.thread_channel_id, &thread.post_id, &row.source_message_id]
                .iter()
                .any(|id| !id.parse::<i64>().is_ok_and(|id| id > 0))
            || !seen.insert(thread.thread_channel_id.clone())
        {
            continue;
        }
        parents.entry(row.parent_id.clone()).or_default().push(row);
    }
    parents
}

impl HomeView {
    fn can_show_joined_threads(&self, guild: &str, parent: &str) -> bool {
        !self.history_permissions_pending(guild)
            && self.current_room(guild, parent).is_some_and(|channel| {
                matches!(channel.channel_type.as_str(), "text" | "announcement")
                    && (channel_has_permission(channel.effective_permissions, READ_MESSAGE_HISTORY)
                        || self.resolved_guild_access(guild).has(crate::permissions::ADMINISTRATOR))
            })
            && self.room_preview_allowed(Some(guild), parent)
    }

    pub(crate) fn joined_threads(&self, guild: &str, parent: &str) -> &[JoinedThread] {
        self.forum_unread
            .joined
            .get(guild)
            .and_then(|channels| channels.get(parent))
            .filter(|_| self.can_show_joined_threads(guild, parent))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub(super) fn load_joined_threads(&mut self, guild: &str, cx: &mut Context<Self>) {
        if self.history_permissions_pending(guild) {
            if let Some(state) = &mut self.server {
                state.joined_request.requested = None;
            }
            return;
        }
        let Some(state) = self.server.as_mut() else { return };
        let cache = &mut state.joined_request;
        let generation = self.realtime.generation;
        if !matches!(state.channels, Fetch::Ready(_))
            || cache.requested.is_some_and(|(g, _)| g == generation)
            || cache.refresh.is_some()
        {
            return;
        }
        let token = (generation, crate::navigation::next_request_epoch());
        cache.requested = Some(token);
        let guild = guild.to_owned();
        let path = format!("/api/v1/channels/{guild}/joined-threads");
        self.run_in_background(
            move |api| api.get::<Response>(&path, vec![]),
            move |this, result, cx| {
                if this.channel_sidebar_guild().as_ref() != Some(&guild)
                    || !this
                        .server
                        .as_ref()
                        .is_some_and(|s| s.joined_request.requested == Some(token))
                {
                    return;
                }
                let mut grouped = match result {
                    Ok(response) => group_active(&guild, response.data),
                    Err(err) if matches!(err.status, Some(401 | 403 | 404)) => HashMap::new(),
                    Err(_) => return,
                };
                grouped.retain(|parent, _| this.can_show_joined_threads(&guild, parent));
                // The first empty response often arrives during a scroll. There are
                // no rows, badges or list geometry to update in this case.
                if grouped.is_empty() && this.forum_unread.joined.get(&guild).is_none_or(HashMap::is_empty) {
                    return;
                }
                if let Some(previous) = this.forum_unread.joined.remove(&guild) {
                    for row in previous.into_values().flatten() {
                        this.forum_unread.remove(&row.thread.thread_channel_id);
                    }
                }
                for (parent, rows) in &grouped {
                    for row in rows {
                        let thread = &row.thread;
                        this.forum_unread.register(
                            &thread.thread_channel_id,
                            crate::forum_unread::Topic {
                                guild: guild.clone(),
                                forum: parent.clone(),
                                post: thread.post_id.clone(),
                                name: thread.name.clone(),
                                last_read: thread.last_read_message_id.clone(),
                            },
                        );
                        this.unread.hydrate(
                            &thread.thread_channel_id,
                            &guild,
                            row.unread_count.max(u64::from(thread.has_unread)),
                            row.mention_count,
                        );
                    }
                }
                this.forum_unread.joined.insert(guild, grouped);
                if let Some(state) = this.server.as_mut() {
                    state.sidebar_layout = None;
                }
                cx.notify();
            },
            cx,
        );
    }

    /// Coalesce a burst of replies and the matching local mutation into one refresh.
    pub(crate) fn refresh_joined_threads(&mut self, guild: &str, cx: &mut Context<Self>) {
        if self.channel_sidebar_guild().as_deref() != Some(guild) {
            return;
        }
        let Some(state) = &mut self.server else { return };
        let cache = &mut state.joined_request;
        cache.requested = None;
        if cache.refresh.is_some() {
            return;
        }
        cache.refresh = Some(cx.spawn(async move |view, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(350))
                .await;
            let _ = view.update(cx, |this, cx| {
                if let Some(state) = &mut this.server {
                    state.joined_request.refresh = None;
                    cx.notify();
                }
            });
        }));
    }

    pub(crate) fn remove_joined_source(&mut self, parent: &str, source: &str) -> bool {
        let Some(guild) = self.channel_sidebar_guild() else {
            return false;
        };
        let Some(rows) = self
            .forum_unread
            .joined
            .get_mut(&guild)
            .and_then(|channels| channels.get_mut(parent))
        else {
            return false;
        };
        if let Some(i) = rows.iter().position(|row| row.source_message_id == source) {
            let row = rows.remove(i);
            self.forum_unread.remove(&row.thread.thread_channel_id);
            if let Some(state) = self.server.as_mut() {
                state.sidebar_layout = None;
                state.joined_request.requested = None;
            }
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn joined_wire_rows_keep_the_source_and_read_state_and_exclude_inactive_threads() {
        let first = json!({
            "guild_id":"1", "parent_id":"21", "source_message_id":"9007199254740993",
            "thread_channel_id":"32", "post_id":"1032", "name":"Hafta sonu buluşması",
            "status":"locked", "reply_count":8, "has_unread":true, "unread_count":3,
            "mention_count":1, "last_read_message_id":"9007199254740989"
        });
        let mut data = vec![
            first.clone(),
            first.clone(),
            json!({
                "guild_id":"1", "parent_id":"22", "source_message_id":"2033",
                "thread_channel_id":"33", "post_id":"1033", "name":"Müzik",
                "status":"open", "reply_count":0, "has_unread":false
            }),
        ];
        for (key, value) in [
            ("guild_id", json!("2")),
            ("status", json!("closed")),
            ("status", json!("archived")),
            ("is_archived", json!(true)),
            ("name", json!("   ")),
            ("source_message_id", json!("0")),
            ("post_id", json!("invalid")),
            ("parent_id", json!("99")),
        ] {
            let mut row = first.clone();
            row["thread_channel_id"] = json!("99");
            row[key] = value;
            data.push(row);
        }
        let response: Response = serde_json::from_value(json!({"success":true, "data":data})).unwrap();
        let groups = group_active("1", response.data);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups["21"].len(), 1);
        let row = &groups["21"][0];
        assert_eq!(row.source_message_id, "9007199254740993");
        assert_eq!(row.thread.thread_channel_id, "32");
        assert_eq!(row.thread.name, "Hafta sonu buluşması");
        assert_eq!(row.thread.last_read_message_id.as_deref(), Some("9007199254740989"));
        assert_eq!(
            (row.thread.has_unread, row.unread_count, row.mention_count),
            (true, 3, 1)
        );
        assert_eq!(groups["22"][0].thread.thread_channel_id, "33");
        assert_eq!(groups["22"][0].thread.last_read_message_id, None);
        assert!(group_active("1", vec![]).is_empty());
    }
}
