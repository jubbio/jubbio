//! One request covers every loaded message of the open channel, not only the rows on screen. Titles are
//! short-lived UI state, never included in the message or draft snapshots.
use crate::{
    app_api::Message,
    home::HomeView,
    i18n::tr,
    rest::types::forum::{ForumPost, ItemPostStatus},
    theme::Theme,
    ui::{action_icons, icon},
};
use gpui::{AnyElement, Context, div, prelude::*, px};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};

#[derive(Deserialize)]
struct Page {
    data: Vec<Summary>,
}

#[derive(Deserialize)]
struct Summary {
    id: String,
    guild_id: String,
    parent_id: String,
    source_message_id: String,
    name: String,
    reply_count: i64,
    status: String,
}

impl Summary {
    fn valid(&self, guild: &str, parent: &str) -> bool {
        self.guild_id == guild
            && self.parent_id == parent
            && self.id != parent
            && self.id.parse::<i64>().is_ok_and(|id| id > 0)
            && !self.name.trim().is_empty()
            && self.reply_count >= 0
            && matches!(self.status.as_str(), "open" | "locked" | "closed")
    }
}

#[derive(Default)]
pub(crate) struct ThreadIndex {
    queued: BTreeSet<String>,
    requested: HashMap<String, u64>,
    topics: HashMap<String, Summary>,
}

impl HomeView {
    /// The thread of `row` as its link shows it, enough to open it before the server answers.
    pub(super) fn known_thread(&self, row: &Message) -> Option<ForumPost> {
        let topic = self.message_ui.tools.thread_index.topics.get(&row.id)?;
        if !topic.valid(&row.guild_id, &row.channel_id) {
            return None;
        }
        Some(ForumPost {
            id: topic.id.clone(),
            channel_id: row.channel_id.clone(),
            guild_id: row.guild_id.clone(),
            thread_channel_id: topic.id.clone(),
            author: None,
            author_id: 0,
            title: topic.name.clone(),
            content: String::new(),
            status: if topic.status == "closed" { ItemPostStatus::Closed } else { ItemPostStatus::Open },
            is_pinned: false,
            is_locked: topic.status == "locked",
            is_private: false,
            is_answered: false,
            is_archived: false,
            archived_at: None,
            answer_message_id: None,
            upvote_count: 0,
            downvote_count: 0,
            score: 0,
            reply_count: topic.reply_count,
            view_count: 0,
            thumbnail_url: String::new(),
            user_vote: None,
            is_subscribed: false,
            tags: vec![],
            last_activity_at: String::new(),
            created_at: String::new(),
            updated_at: String::new(),
        })
    }

    fn queue_source(&mut self, source: &str, cx: &mut Context<Self>) {
        let index = &mut self.message_ui.tools.thread_index;
        let schedule = index.queued.is_empty();
        index.queued.insert(source.to_owned());
        index.requested.insert(source.to_owned(), 0);
        if schedule {
            let home = cx.entity().downgrade();
            cx.defer(move |cx| {
                let _ = home.update(cx, |view, cx| view.load_thread_links(cx));
            });
        }
    }

    fn load_thread_links(&mut self, cx: &mut Context<Self>) {
        let mut queued = std::mem::take(&mut self.message_ui.tools.thread_index.queued);
        if !queued.is_empty() {
            // Asking row by row as they scroll into view sent a request per frame and ran into the rate limit.
            let requested = &self.message_ui.tools.thread_index.requested;
            let rest: Vec<_> = self.open_rows().unwrap_or_default().iter()
                .filter(|row| !requested.contains_key(&row.id) && self.can_discuss(row))
                .map(|row| row.id.clone())
                .collect();
            queued.extend(rest);
        }
        let Some((Some(guild), parent)) = self.open_scope() else {
            return;
        };
        if queued.is_empty() || !self.can_read_chat_history() {
            return;
        }
        for ids in queued.into_iter().collect::<Vec<_>>().chunks(50) {
            let request = crate::navigation::next_request_epoch();
            let ids = ids.to_owned();
            let guild = guild.clone();
            let parent = parent.clone();
            for id in &ids {
                self.message_ui.tools.thread_index.requested.insert(id.clone(), request);
            }
            let path = format!("/api/v1/channels/{guild}/{parent}/threads");
            let query = ids.join(",");
            self.run_in_background(
                move |api| api.get::<Page>(&path, vec![("message_ids", query)]),
                move |view, result, cx| {
                    if !view
                        .open_scope()
                        .is_some_and(|(g, p)| g.as_ref() == Some(&guild) && p == parent)
                    {
                        return;
                    }
                    let index = &mut view.message_ui.tools.thread_index;
                    let rows = match result {
                        Ok(page) => page.data,
                        Err(err) if matches!(err.status, Some(401 | 403 | 404)) => {
                            index.topics.clear();
                            cx.notify();
                            return;
                        }
                        Err(_) => return,
                    };
                    let mut changed = false;
                    for id in &ids {
                        if index.requested.get(id) == Some(&request) {
                            changed |= index.topics.remove(id).is_some();
                        }
                    }
                    for row in rows {
                        if index.requested.get(&row.source_message_id) == Some(&request) && row.valid(&guild, &parent) {
                            index.topics.insert(row.source_message_id.clone(), row);
                            changed = true;
                        }
                    }
                    if changed {
                        cx.notify();
                    }
                },
                cx,
            );
        }
    }

    pub(crate) fn message_thread_event(&mut self, kind: &str, data: &Value, cx: &mut Context<Self>) -> bool {
        if !matches!(kind, "forum_post_updated" | "forum_post_reply_count" | "forum_post_created" | "forum_post_deleted"
            | "forum.post.updated" | "forum.post.reply_count" | "forum.post.created" | "forum.post.deleted") {
            return false;
        }
        let Some(source) = crate::wire::id(&data["source_message_id"]) else {
            return false;
        };
        let (Some(guild), Some(parent), Some(child)) = (
            crate::wire::id(&data["guild_id"]),
            crate::wire::id(&data["channel_id"]),
            crate::wire::id(&data["thread_channel_id"]),
        ) else {
            return true;
        };
        if kind.ends_with("deleted") || matches!(data["status"].as_str(), Some("closed" | "archived"))
            || data["is_archived"].as_bool() == Some(true)
        {
            self.remove_joined_source(&parent, &source);
        }
        let count = data["reply_count"].as_i64().filter(|n| *n >= 0 && kind.ends_with("reply_count"));
        // Reply counters are broadcast to readers of the parent. Only a local
        // first reply changes membership; the message echo handles that case.
        if !kind.ends_with("reply_count") {
            self.refresh_joined_threads(&guild, cx);
        }
        if self
            .open_scope()
            .is_some_and(|(g, p)| g.as_ref() == Some(&guild) && p == parent)
            && self.message_ui.tools.thread_index.requested.contains_key(&source)
        {
            let index = &mut self.message_ui.tools.thread_index;
            match (index.topics.get_mut(&source), count) {
                (Some(row), Some(n)) if row.id == child => {
                    row.reply_count = n;
                    index.requested.insert(source.clone(), 0);
                }
                _ => self.queue_source(&source, cx),
            }
        }
        self.refresh_open_message_thread(&guild, &parent, &source, &child, count, cx);
        true
    }

    pub(crate) fn message_thread_link(&mut self, message: &Message, cx: &mut Context<Self>) -> Option<AnyElement> {
        if message.guild_id.is_empty() || self.message_ui.read_only {
            return None;
        }
        if !self.message_ui.tools.thread_index.requested.contains_key(&message.id) {
            if !self.can_discuss(message) {
                return None;
            }
            self.queue_source(&message.id, cx);
        }
        let topic = self.message_ui.tools.thread_index.topics.get(&message.id)?;
        if !topic.valid(&message.guild_id, &message.channel_id) || !self.can_read_chat_history() {
            return None;
        }
        let source = message.id.clone();
        let button = div()
            .id(gpui::SharedString::from(format!("thread-link-{source}")))
            .debug_selector(|| format!("thread-link-{source}"))
            .max_w_full()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(8.))
            .min_h(px(40.))
            .pl(px(10.))
            .pr(px(8.))
            .py(px(6.))
            .rounded(px(10.))
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_raised())
            .hover(|s| s.bg(Theme::interactive_hover()))
            .cursor_pointer()
            .text_size(px(14.))
            .text_color(Theme::text_primary())
            .child(icon(action_icons::DISCUSSION, 20., Theme::accent_primary_text()))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(topic.name.clone()),
            )
            .when(topic.status != "open", |row| {
                row.child(icon(
                    if topic.status == "locked" {
                        action_icons::LOCK
                    } else {
                        "icons/lucide-x.svg"
                    },
                    14.,
                    Theme::text_secondary(),
                ))
            })
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .text_size(px(12.))
                    .text_color(Theme::text_secondary())
                    .child(format!("{} {}", topic.reply_count, tr("forum.replies")))
                    .child(icon("icons/lucide-chevron-right.svg", 16., Theme::text_tertiary())),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                if let Some(message) = this
                    .open_rows()
                    .and_then(|rows| rows.iter().find(|row| row.id == source))
                    .cloned()
                {
                    this.open_discussion(&message, cx);
                }
            }));
        Some(div().mt(px(8.)).flex().min_w_0().child(button).into_any_element())
    }
}
