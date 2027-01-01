//! The topics of the forums the user can read and their unread state: `stores/unreadMessagesStore.ts` (`forumThreads`,
//! `registerForumThread`, `hydrateForumThreads`), `hooks/useForumUnreadSync.ts`, `services/forumEvents.ts` and
//! `hooks/useForumMentionNavigation.ts`.
//!
//! A topic is a post with its own thread channel. The server tells which topics are unread (one request per forum, in pages);
//! topics met on the way (a loaded post list, a gateway event) are registered too, so the unread pill and the badges know a
//! topic even when its post is not on screen.
use crate::home::HomeView;
use crate::unread::Read;
use gpui::Context;
use std::collections::{HashMap, HashSet};

/// `ForumThreadIdentity`, plus the last message the user read there (the start of the search for a mention).
#[derive(Clone, Debug, PartialEq)]
pub struct Topic {
    pub guild: String,
    pub forum: String,
    pub post: String,
    pub name: String,
    pub last_read: Option<String>,
}

#[derive(Default)]
pub struct State {
    /// thread channel id → topic
    topics: HashMap<String, Topic>,
    threads_by_forum: HashMap<String, HashSet<String>>,
    /// Membership is per account and guild. Keep the source for history and mention jumps.
    pub(crate) joined: HashMap<String, HashMap<String, Vec<crate::server::sidebar::JoinedThread>>>,
    pub(crate) sidebar_revision: u64,
    /// `(guild, forum)` whose unread topics were requested for this connection.
    synced: HashSet<(String, String)>,
    /// The connection the synced set belongs to.
    generation: u64,
    pub(crate) resolving: HashSet<(u64, String)>,
    /// The thread a "go to mention" request is running for.
    pub jumping: Option<String>,
}

impl State {
    pub fn get(&self, thread: &str) -> Option<&Topic> {
        self.topics.get(thread)
    }

    pub fn register(&mut self, thread: &str, topic: Topic) {
        let previous_forum = self.topics.get(thread).map(|known| known.forum.as_str());
        if previous_forum != Some(topic.forum.as_str()) {
            if let Some(previous) = previous_forum {
                if let Some(ids) = self.threads_by_forum.get_mut(previous) {
                    ids.remove(thread);
                }
            }
            self.threads_by_forum.entry(topic.forum.clone()).or_default().insert(thread.to_owned());
            self.sidebar_revision = self.sidebar_revision.wrapping_add(1);
        }
        match self.topics.get_mut(thread) {
            Some(known) => {
                let last_read = topic.last_read.clone().or_else(|| known.last_read.take());
                *known = Topic { last_read, ..topic };
            }
            None => {
                self.topics.insert(thread.to_owned(), topic);
            }
        }
    }

    pub fn remove(&mut self, thread: &str) {
        if let Some(topic) = self.topics.remove(thread) {
            if let Some(ids) = self.threads_by_forum.get_mut(&topic.forum) {
                ids.remove(thread);
            }
            self.sidebar_revision = self.sidebar_revision.wrapping_add(1);
        }
    }

    /// The threads of one forum.
    pub fn of_forum<'a>(&'a self, forum: &str) -> impl Iterator<Item = (&'a String, &'a Topic)> {
        self.threads_by_forum.get(forum).into_iter().flatten().map(|id| (id, &self.topics[id]))
    }
}

/// What a forum event carries about its topic: `(thread, topic)`, or `None` when it names no topic.
pub fn topic_of_event(data: &serde_json::Value) -> Option<(String, Topic)> {
    let id = |value: &serde_json::Value| crate::wire::id(value).filter(|text| !text.is_empty());
    let thread = id(&data["thread_channel_id"]).or_else(|| id(&data["thread_id"]))?;
    let forum = id(&data["forum_channel_id"]).or_else(|| id(&data["channel_id"]))?;
    if forum == thread { return None; }
    let guild = id(&data["guild_id"])?;
    let post = id(&data["post_id"]).or_else(|| id(&data["id"]))?;
    let name = data["title"].as_str().or_else(|| data["post_title"].as_str()).or_else(|| data["post"]["title"].as_str()).or_else(|| data["name"].as_str()).unwrap_or_default().to_owned();
    Some((thread, Topic { guild, forum, post, name, last_read: None }))
}

impl HomeView {
    /// The loaded posts of a forum become known topics (`ForumTopicUnreadBadge` registers what it draws).
    pub(crate) fn forum_unread_register_posts(&mut self, posts: &[crate::rest::types::forum::ForumPost]) {
        for post in posts.iter().filter(|post| !post.thread_channel_id.is_empty()) {
            self.forum_unread.register(
                &post.thread_channel_id,
                Topic { guild: post.guild_id.clone(), forum: post.channel_id.clone(), post: post.id.clone(), name: post.title.clone(), last_read: None },
            );
        }
    }

    /// `applyForumEvent`: a post or thread event registers its topic, a deleted one drops it and its counters.
    pub(crate) fn forum_unread_event(&mut self, kind: &str, data: &serde_json::Value) -> bool {
        let kind = kind.replace("forum_post_", "forum.post.");
        if !(kind.starts_with("forum.post.") || kind.starts_with("forum_thread_")) {
            return false;
        }
        if kind.ends_with("deleted") {
            let thread = topic_of_event(data).map(|(thread, _)| thread).or_else(|| {
                let forum = crate::wire::id(&data["channel_id"])?;
                let post = crate::wire::id(&data["post_id"]).or_else(|| crate::wire::id(&data["id"]))?;
                let thread = self.forum_unread.of_forum(&forum).find(|(_, topic)| topic.post == post)
                    .map(|(thread, _)| thread.clone());
                thread
            });
            if let Some(thread) = thread {
                self.forum_unread.remove(&thread);
                self.unread.clear(&thread);
                return true;
            }
            return false;
        }
        let Some((thread, mut topic)) = topic_of_event(data) else { return false };
        if topic.name.is_empty() {
            if let Some(known) = self.forum_unread.get(&thread) {
                topic.name = known.name.clone();
            }
        }
        self.forum_unread.register(&thread, topic);
        true
    }

    /// `useForumUnreadSync`: once per connection, every forum the user can see has its unread topics asked for.
    pub(crate) fn forum_unread_discover(&mut self, cx: &mut Context<Self>) {
        if self.gateway.is_none() || !self.realtime.snapshot_ready {
            return;
        }
        let generation = self.realtime.generation;
        if self.forum_unread.generation != generation {
            self.forum_unread.generation = generation;
            self.forum_unread.synced.clear();
            self.forum_unread.resolving.retain(|(owner, _)| *owner == generation);
        }
        let Some(guilds) = self.data().map(|data| data.guilds.iter().map(|guild| guild.id.clone()).collect::<Vec<_>>()) else { return };
        let mut jobs: Vec<(String, String)> = Vec::new();
        for guild in guilds {
            let Some(categories) = self.known_channels(&guild) else { continue };
            for channel in categories.iter().flat_map(|category| category.channels.iter()).filter(|channel| channel.channel_type == "forum") {
                let key = (guild.clone(), channel.id.clone());
                if self.forum_unread.synced.insert(key.clone()) {
                    jobs.push(key);
                }
            }
        }
        for (guild, forum) in jobs {
            self.forum_unread_hydrate(guild, forum, generation, cx);
        }
    }

    /// The unread topics of one forum, page after page (`GET …/forum/read-states`).
    fn forum_unread_hydrate(&mut self, guild: String, forum: String, generation: u64, cx: &mut Context<Self>) {
        let (request_guild, request_forum) = (guild.clone(), forum.clone());
        self.run_in_background(
            move |api| {
                let mut rows = Vec::new();
                let mut before: Option<String> = None;
                let mut cursors = HashSet::new();
                loop {
                    let page = crate::rest::forum::get_forum_read_states_legacy(&api, &request_guild, &request_forum, before.as_deref())?;
                    rows.extend(page.data);
                    match page.next_cursor {
                        Some(cursor) if page.has_more && cursors.insert(cursor.clone()) => before = Some(cursor),
                        _ => break,
                    }
                }
                Ok(rows)
            },
            move |this, result, cx| {
                if this.realtime.generation != generation {
                    return;
                }
                match result {
                    Ok(rows) => {
                        for row in rows {
                            if row.guild_id != guild || row.forum_channel_id != forum {
                                continue;
                            }
                            this.forum_unread.register(
                                &row.channel_id,
                                Topic { guild: row.guild_id.clone(), forum: row.forum_channel_id.clone(), post: row.post_id.clone(), name: row.name.clone(), last_read: row.last_read_message_id.clone() },
                            );
                            let unread = if row.has_unread || row.mention_count > 0 { row.unread_count.max(1) as u64 } else { 0 };
                            this.unread.hydrate(&row.channel_id, &row.guild_id, unread, row.mention_count.max(0) as u64);
                        }
                        cx.notify();
                    }
                    // Discovery runs during rendering. Keep the failed key until
                    // reconnect so a repaint cannot turn a 429 into a retry loop.
                    Err(_) => {}
                }
            },
            cx,
        );
    }

    /// `useForumMentionNavigation`: the oldest message after the last read one that mentions the user, in its thread.
    pub(crate) fn forum_mention_jump(&mut self, thread: String, cx: &mut Context<Self>) {
        if self.forum_unread.jumping.is_some() {
            return;
        }
        let (Some(topic), Some(owner)) = (self.forum_unread.get(&thread).cloned(), self.me_id()) else { return };
        self.forum_unread.jumping = Some(thread.clone());
        let request = crate::navigation::next_request_epoch();
        self.nav.message_request = Some(request);
        if let Some(forum) = self.server.as_mut().and_then(|state| state.forum.as_mut()) {
            forum.pending_sidebar_post = None;
        }
        cx.notify();
        let (guild, last_read, channel) = (topic.guild.clone(), topic.last_read.clone(), thread.clone());
        let generation = self.realtime.generation;
        self.run_in_background(
            move |api| {
                let params = crate::rest::search::SearchParams { channel_id: Some(channel.clone()), mentions: Some(owner), after: last_read, limit: Some(1), ..Default::default() };
                let response = crate::rest::search::search_guild_messages(&api, &guild, &params)?;
                Ok(response.messages.into_iter().find(|item| item.message.channel_id == channel).map(|item| item.message.id))
            },
            move |this, result, cx| {
                this.forum_unread.jumping = None;
                if this.realtime.generation != generation || this.nav.message_request != Some(request) {
                    cx.notify();
                    return;
                }
                this.nav.message_request = None;
                match result {
                    Ok(Some(message)) => {
                        this.open_message_destination(Some(topic.guild), thread, Some(message), cx);
                    }
                    Ok(None) => this.toast(crate::auth::ToastKind::Info, crate::i18n::tr("forum.mentionNotFound"), "", cx),
                    Err(_) => this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("forum.mentionLoadError"), "", cx),
                }
                cx.notify();
            },
            cx,
        );
    }

    /// The unread state of a topic: how many mentions (the red `@n` button) or whether anything is unread (the dot).
    pub(crate) fn forum_topic_read(&self, thread: &str) -> Read {
        self.unread.channel(thread)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_event_names_its_topic() {
        let data = json!({"channel_id": "10", "guild_id": "5", "post_id": "77", "thread_channel_id": "900", "title": "Merhaba"});
        let (thread, topic) = topic_of_event(&data).unwrap();
        assert_eq!(thread, "900");
        assert_eq!((topic.guild.as_str(), topic.forum.as_str(), topic.post.as_str(), topic.name.as_str()), ("5", "10", "77", "Merhaba"));
        assert!(topic_of_event(&json!({"channel_id": "10"})).is_none());
    }

    #[test]
    fn registering_again_keeps_the_last_read_message() {
        let mut state = State::default();
        let topic = |last: Option<&str>| Topic { guild: "1".into(), forum: "2".into(), post: "3".into(), name: "x".into(), last_read: last.map(str::to_owned) };
        state.register("9", topic(Some("500")));
        state.register("9", topic(None));
        assert_eq!(state.get("9").unwrap().last_read.as_deref(), Some("500"));
        assert_eq!(state.of_forum("2").count(), 1);
        state.remove("9");
        assert!(state.get("9").is_none());
    }
}

impl HomeView {
    /// `ForumTopicUnreadBadge`: a red `@n` button that goes to the mention, else a dot when anything is unread.
    pub(crate) fn forum_topic_badge(&mut self, thread: &str, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        use crate::theme::{alpha, tw, Theme};
        use gpui::{div, prelude::*, px, FontWeight, MouseButton, SharedString};
        if thread.is_empty() {
            return None;
        }
        let read = self.forum_topic_read(thread);
        if read.mentions > 0 {
            let busy = self.forum_unread.jumping.as_deref() == Some(thread);
            let label = if read.mentions > 99 { "99+".to_owned() } else { read.mentions.to_string() };
            let target = thread.to_owned();
            return Some(
                div()
                    .id(SharedString::from(format!("forum-mention-{thread}")))
                    .flex_none()
                    .h(px(20.0))
                    .px(px(6.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(alpha(tw::red_500(), 0.15))
                    .text_color(tw::red_400())
                    .text_size(px(11.0))
                    .font(crate::theme::tabular(crate::theme::inter(FontWeight::SEMIBOLD)))
                    .when(busy, |button| button.opacity(0.5))
                    .when(!busy, |button| button.cursor_pointer().hover(|style| style.bg(alpha(tw::red_500(), 0.25))))
                    .child(SharedString::from(format!("@{label}")))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.forum_mention_jump(target.clone(), cx);
                    }))
                    .into_any_element(),
            );
        }
        (read.unread > 0).then(|| div().flex_none().size(px(8.0)).rounded_full().bg(Theme::accent_primary()).into_any_element())
    }
}
