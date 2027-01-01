//! Message-anchored threads share the forum thread channel, composer and
//! pagination. The only dialog here is for choosing or editing the title.
use crate::{
    app_api::Message,
    forum::ForumState,
    home::HomeView,
    i18n::tr,
    input::{Edited, TextInput},
    rest::types::forum::{ForumPost, ItemPostStatus},
    theme::Theme,
    ui::{Btn, Dialog},
};
use gpui::{AnyElement, Context, Entity, div, prelude::*, px};
use reqwest::Method;
use serde::Deserialize;

mod layout;
mod membership_button;
mod view;
mod workspace;
pub(super) use workspace::Waiting;
#[cfg(debug_assertions)]
mod preview;

#[derive(Deserialize)]
struct ThreadResponse {
    data: ThreadMetadata,
}

#[derive(Deserialize)]
struct ThreadMetadata {
    #[serde(rename = "type")]
    kind: String,
    id: Option<String>,
    guild_id: String,
    parent_id: String,
    source_message_id: String,
    excerpt: String,
    can_create: bool,
    can_reply: bool,
    can_manage: bool,
    #[serde(default)]
    can_join: bool,
    #[serde(default)]
    is_joined: bool,
    post: Option<ForumPost>,
}

type Scope = (String, String, String);

impl ThreadMetadata {
    /// A thread as its message row shows it. Management and membership wait for the server.
    fn known(scope: &Scope, post: ForumPost) -> Self {
        Self {
            kind: "thread".into(),
            id: Some(post.thread_channel_id.clone()),
            guild_id: scope.0.clone(),
            parent_id: scope.1.clone(),
            source_message_id: scope.2.clone(),
            excerpt: String::new(),
            can_create: false,
            can_reply: true,
            can_manage: false,
            can_join: false,
            is_joined: false,
            post: Some(post),
        }
    }

    fn matches(&self, scope: &Scope, active: Option<&str>) -> bool {
        if self.kind != "thread" || self.guild_id != scope.0 || self.parent_id != scope.1
            || self.source_message_id != scope.2 || !layout::valid_id(&scope.2) {
            return false;
        }
        match (&self.id, &self.post) {
            (None, None) => active.is_none(),
            (Some(id), Some(post)) => {
                layout::valid_id(id)
                    && !post.title.trim().is_empty()
                    && post.reply_count >= 0
                    && id != &scope.1
                    && active.is_none_or(|current| current == id)
                    && post.thread_channel_id == *id
                    && post.channel_id == scope.1
                    && post.guild_id == scope.0
            }
            _ => false,
        }
    }
}

pub(crate) struct Panel {
    scope: Scope,
    request: u64,
    busy: bool,
    refreshing: bool,
    hover: layout::Hover,
    workspace: workspace::Workspace,
    failed: bool,
    editing: bool,
    thread: Option<ThreadMetadata>,
    /// False while `thread` is absent or only holds what the message row already knew.
    confirmed: bool,
    title: Entity<TextInput>,
    _refresh: gpui::Task<()>,
}

impl Panel {
    fn channel(&self) -> Option<&str> {
        self.thread.as_ref()?.id.as_deref()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Refresh,
    SaveTitle,
    Set(&'static str),
}

fn title_body(source: &str, draft: &str, editing: bool) -> Option<serde_json::Value> {
    if !layout::valid_id(source) {
        return None;
    }
    let name = layout::valid_title(draft)?;
    if editing {
        Some(serde_json::json!({"name":name}))
    } else {
        Some(serde_json::json!({"message_id":source,"name":name}))
    }
}

impl HomeView {
    pub(crate) fn can_discuss(&self, row: &Message) -> bool {
        if !matches!(row.message_type.as_str(), "default" | "reply" | "")
            || row.deleted_at.is_some()
            || super::super::expiry::message_expired(row)
            || Self::message_ephemeral(row)
            || super::super::conversation_tools::is_private(row)
            || row.poll.is_some()
            || !layout::valid_id(&row.id)
            || self.message_ui.read_only
            || !self.can_read_chat_history()
        {
            return false;
        }
        let Some((Some(guild), channel)) = self.open_scope() else {
            return false;
        };
        if row.guild_id != guild || row.channel_id != channel {
            return false;
        }
        let Some(crate::home::Fetch::Ready(cats)) = self.server.as_ref().map(|state| &state.channels) else {
            return false;
        };
        cats.iter()
            .flat_map(|g| &g.channels)
            .any(|ch| ch.id == channel && matches!(ch.channel_type.as_str(), "text" | "announcement"))
    }

    fn thread_source_visible(&self) -> bool {
        let Some(panel) = &self.message_ui.tools.discussion else {
            return false;
        };
        if let Some(id) = panel.channel() {
            return self.thread_split().is_some()
                && self.open_scope().is_some_and(|(guild, _)| guild.as_ref() == Some(&panel.scope.0))
                && self
                    .thread_forum()
                    .and_then(|forum| forum.post.as_ref())
                    .is_some_and(|post| post.thread_channel_id == id && post.channel_id == panel.scope.1);
        }
        self.open_rows().is_some_and(|rows| {
            rows.iter().any(|row| {
                row.id == panel.scope.2
                    && row.channel_id == panel.scope.1
                    && row.guild_id == panel.scope.0
                    && self.can_discuss(row)
            })
        })
    }

    pub(crate) fn message_thread_reply_denied(&self, channel: &str) -> bool {
        self.message_ui
            .tools
            .discussion
            .as_ref()
            .and_then(|panel| panel.thread.as_ref())
            .is_some_and(|data| data.id.as_deref() == Some(channel) && !data.can_reply)
    }

    pub(crate) fn open_discussion(&mut self, row: &Message, cx: &mut Context<Self>) {
        if !self.can_discuss(row) {
            return;
        }
        self.nav.message_request = None;
        self.close_thread_pane(cx);
        self.start_thread_panel((row.guild_id.clone(), row.channel_id.clone(), row.id.clone()), None, cx);
        // The row knows its thread: open it now, with the usual message skeleton, and load the rest behind it.
        if let Some(post) = self.known_thread(row) {
            if let Some(panel) = self.message_ui.tools.discussion.as_mut() {
                panel.thread = Some(ThreadMetadata::known(&panel.scope, post.clone()));
            }
            self.show_message_thread(post, true, cx);
        }
        self.update_message_thread(Action::Refresh, cx)
    }

    fn start_thread_panel(&mut self, scope: Scope, thread: Option<ThreadMetadata>, cx: &mut Context<Self>) {
        let title = cx.new(|cx| TextInput::new(tr("conversation.title"), false, cx).with_max_len(100));
        cx.subscribe(&title, |_, _, _: &Edited, cx| cx.notify()).detach();
        cx.subscribe(&title, |this, _, _: &crate::input::Submit, cx| {
            if this.message_thread_modal_open() {
                this.update_message_thread(Action::SaveTitle, cx);
            }
        }).detach();
        cx.subscribe(&title, |this, _, _: &crate::input::Cancel, cx| {
            this.close_discussion(cx);
        }).detach();
        let generation = self.realtime.generation;
        let refresh = cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_secs(15)).await;
                if !view
                    .update(cx, |this, cx| {
                        if generation != this.realtime.generation || !this.thread_source_visible() {
                            return false;
                        }
                        this.update_message_thread(Action::Refresh, cx);
                        true
                    })
                    .unwrap_or(false)
                {
                    break;
                }
            }
        });
        self.message_ui.tools.discussion = Some(Panel {
            scope,
            request: 0,
            busy: false,
            refreshing: false,
            hover: Default::default(),
            workspace: Default::default(),
            failed: false,
            editing: false,
            confirmed: thread.is_some(),
            thread,
            title,
            _refresh: refresh,
        });
    }

    fn show_message_thread(&mut self, post: ForumPost, first: bool, cx: &mut Context<Self>) {
        if first {
            // The channel keeps its place on screen; only the thread is loaded.
            self.park_channel(post.thread_channel_id.clone(), cx);
            if let Some(state) = self.server.as_mut() {
                state.forum = Some(ForumState::new(post.channel_id.clone(), cx));
            }
            self.open_forum_post(post, cx);
            // The normal draft switch drops obsolete message tools. Preserve only
            // this validated source across that switch.
            let binding = self.message_ui.tools.discussion.take();
            self.sync_drafts(cx);
            self.message_ui.tools.discussion = binding;
        } else if let Some(forum) = self.thread_forum_mut() {
            forum.post = Some(post);
        }
        if let Some(forum) = self.thread_forum_mut() {
            forum.expanded = true;
        }
    }

    /// The source can be outside the loaded history. Revalidate the exact
    /// guild, parent, source, child and post before switching the composer.
    pub(crate) fn open_joined_thread(
        &mut self,
        guild: String,
        parent: String,
        row: crate::server::sidebar::JoinedThread,
        jump: Option<(String, String)>,
        cx: &mut Context<Self>,
    ) {
        let child = row.thread.thread_channel_id;
        if jump.as_ref().is_some_and(|(channel, _)| channel != &child) {
            self.message_destination_error(None, cx);
            return;
        }
        if self.activate_pane(&child, cx) {
            if let Some((_, message)) = jump {
                self.jump_to_message(message, cx);
            }
            return;
        }
        let request = crate::navigation::next_request_epoch();
        self.nav.message_request = Some(request);
        let path = format!("/api/v1/channels/{guild}/{parent}/threads/{}", row.source_message_id);
        let scope = (guild, parent, row.source_message_id);
        self.run_in_background(
            move |api| api.get::<ThreadResponse>(&path, vec![]),
            move |this, result, cx| {
                if this.nav.message_request != Some(request) {
                    return;
                }
                this.nav.message_request = None;
                if this.channel_sidebar_guild().as_ref() != Some(&scope.0)
                    || !this.joined_threads(&scope.0, &scope.1).iter().any(|t| {
                        t.source_message_id == scope.2 && t.thread.thread_channel_id == child
                    })
                {
                    return;
                }
                match result {
                    Ok(ThreadResponse { data }) if data.matches(&scope, Some(&child))
                        && data.post.as_ref().is_some_and(|p| {
                            p.id == row.thread.post_id && p.status == ItemPostStatus::Open && !p.is_archived
                        }) =>
                    {
                        this.close_thread_pane(cx);
                        let parent = scope.1.clone();
                        this.message_ui.tools.waiting_thread = Some(Waiting {
                            scope,
                            data,
                            jump,
                            until: std::time::Instant::now() + std::time::Duration::from_secs(30),
                        });
                        if this.primary_channel().as_ref() == Some(&parent) {
                            this.open_waiting_thread(&parent, cx);
                        } else {
                            this.open_channel_by_user(parent, cx);
                        }
                    }
                    other => {
                        this.refresh_joined_threads(&scope.0, cx);
                        this.message_destination_error(other.err().as_ref(), cx);
                    }
                }
            },
            cx,
        );
    }

    /// The page of `channel` is open now. A thread that waited for it opens beside it; one for another channel is dropped.
    pub(crate) fn open_waiting_thread(&mut self, channel: &str, cx: &mut Context<Self>) {
        let Some(Waiting { scope, data, jump, until }) = self.message_ui.tools.waiting_thread.take() else {
            return;
        };
        if scope.1 != channel || std::time::Instant::now() > until
            || !self.open_scope().is_some_and(|(guild, open)| guild.as_ref() == Some(&scope.0) && open == channel)
        {
            return;
        }
        let Some(post) = data.post.clone() else { return };
        self.sync_drafts(cx);
        self.start_thread_panel(scope, Some(data), cx);
        self.nav.jump_on_open = jump.clone();
        self.show_message_thread(post, true, cx);
        self.nav.jump_on_open = None;
        if let Some((_, id)) = jump {
            self.jump_to_message(id, cx);
        }
        cx.notify();
    }

    pub(crate) fn close_discussion(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(panel) = self.message_ui.tools.discussion.as_mut() else {
            return false;
        };
        if panel.busy && (panel.editing || panel.channel().is_none()) { return true; }
        if panel.channel().is_some() {
            if !panel.editing {
                self.dismiss_thread_panel(cx);
                return true;
            }
            panel.editing = false;
        } else {
            self.message_ui.tools.discussion = None;
        }
        cx.notify();
        true
    }

    fn return_to_thread_source(&mut self, jump: bool, cx: &mut Context<Self>) {
        let Some((guild, parent, source)) = self.message_ui.tools.discussion.as_ref().map(|panel| panel.scope.clone()) else {
            return;
        };
        if self.close_thread_pane(cx) {
            if jump {
                self.jump_to_message(source, cx);
            }
            return;
        }
        self.message_ui.tools.discussion = None;
        self.open_message_destination(Some(guild), parent, jump.then_some(source), cx);
        cx.notify();
    }

    fn update_message_thread(&mut self, action: Action, cx: &mut Context<Self>) {
        if !self.thread_source_visible() {
            return;
        }
        let Some(panel) = self.message_ui.tools.discussion.as_ref() else {
            return;
        };
        if panel.busy || (panel.refreshing && action == Action::Refresh) {
            return;
        }
        let (guild, parent, source) = panel.scope.clone();
        if action != Action::Refresh && !self.guard_message_moderation(Some(&guild), cx) {
            return;
        }
        let Some(panel) = self.message_ui.tools.discussion.as_mut() else {
            return;
        };
        let threads = format!("/api/v1/channels/{guild}/{parent}/threads");
        let endpoint = format!("{threads}/{source}");
        let (path, mutation) = match action {
            Action::Refresh => (endpoint, None),
            Action::Set(status) => {
                if !panel.thread.as_ref().is_some_and(|t| t.can_manage) {
                    return;
                }
                (endpoint, Some((Method::PATCH, serde_json::json!({"status":status}))))
            }
            Action::SaveTitle => {
                let Some(data) = panel.thread.as_ref() else {
                    return;
                };
                let editing = panel.editing;
                if !(if editing { data.can_manage } else { data.can_create }) {
                    return;
                }
                let Some(body) = title_body(&source, panel.title.read(cx).text(), editing) else {
                    return;
                };
                if editing {
                    (endpoint, Some((Method::PATCH, body)))
                } else {
                    (threads, Some((Method::POST, body)))
                }
            }
        };
        let request = crate::navigation::next_request_epoch();
        panel.request = request;
        panel.refreshing = action == Action::Refresh;
        panel.busy = !panel.refreshing;
        self.run_in_background(
            move |api| {
                if let Some((method, body)) = mutation {
                    api.request_json::<ThreadResponse>(method, &path, &body)
                } else {
                    api.get::<ThreadResponse>(&path, Vec::new())
                }
            },
            move |this, result, cx| {
                if !this.thread_source_visible() {
                    return;
                }
                let Some(panel) = this
                    .message_ui
                    .tools
                    .discussion
                    .as_mut()
                    .filter(|p| p.request == request)
                else {
                    return;
                };
                panel.busy = false;
                panel.refreshing = false;
                match result {
                    Ok(ThreadResponse { data }) if data.matches(&panel.scope, panel.channel()) => {
                        let first = panel.channel().is_none();
                        panel.failed = false;
                        if action == Action::SaveTitle || !data.can_manage {
                            panel.editing = false;
                        }
                        let post = data.post.clone();
                        if panel.thread.as_ref().is_some_and(|old| old.is_joined != data.is_joined) {
                            panel.hover.membership_changed();
                        }
                        panel.thread = Some(data);
                        panel.confirmed = true;
                        if let Some(post) = post {
                            if action != Action::Refresh {
                                if post.is_archived || post.status != ItemPostStatus::Open {
                                    this.remove_joined_source(&parent, &source);
                                }
                                this.refresh_joined_threads(&guild, cx);
                            }
                            this.show_message_thread(post, first, cx);
                        }
                    }
                    // The row's thread is gone or was replaced: follow the server's answer.
                    Ok(ThreadResponse { data }) if !panel.confirmed && data.matches(&panel.scope, None) => {
                        let scope = panel.scope.clone();
                        let post = data.post.clone();
                        this.close_thread_pane(cx);
                        this.start_thread_panel(scope, Some(data), cx);
                        if let Some(post) = post {
                            this.show_message_thread(post, true, cx);
                        }
                    }
                    Err(error) if matches!(error.status, Some(401 | 403 | 404)) => {
                        if panel.channel().is_some() {
                            this.return_to_thread_source(false, cx);
                        } else {
                            this.message_ui.tools.discussion = None;
                        }
                        this.remove_joined_source(&parent, &source);
                        this.refresh_joined_threads(&guild, cx);
                    }
                    _ => panel.failed = true,
                }
                cx.notify()
            },
            cx,
        );
        cx.notify()
    }

    pub(crate) fn message_thread_source_deleted(&mut self, parent: &str, source: &str, cx: &mut Context<Self>) -> bool {
        let removed = self.remove_joined_source(parent, source);
        let Some(panel) = self.message_ui.tools.discussion.as_ref() else {
            return removed;
        };
        if panel.scope.1 != parent || panel.scope.2 != source {
            return removed;
        }
        if panel.channel().is_some() {
            self.return_to_thread_source(false, cx);
        } else {
            self.message_ui.tools.discussion = None;
        }
        true
    }

    pub(crate) fn set_message_thread_membership(
        &mut self,
        scope: (String, String, String),
        child: String,
        join: bool,
        cx: &mut Context<Self>,
    ) {
        if self.channel_sidebar_guild().as_ref() != Some(&scope.0) {
            return;
        }
        let request = crate::navigation::next_request_epoch();
        if let Some(panel) = self.message_ui.tools.discussion.as_mut().filter(|p| p.scope == scope) {
            if panel.busy || panel.channel() != Some(child.as_str())
                || !panel.thread.as_ref().is_some_and(|data| data.can_join && data.is_joined != join)
            {
                return;
            }
            panel.request = request;
            panel.refreshing = false;
            panel.busy = true;
            if join {
                panel.hover.membership_changed();
            }
            cx.notify();
        }
        let path = format!("/api/v1/channels/{}/{}/threads/{}/membership", scope.0, scope.1, scope.2);
        let method = if join { Method::PUT } else { Method::DELETE };
        self.run_in_background(
            move |api| api.request_json::<serde_json::Value>(method, &path, &serde_json::Value::Null),
            move |this, result, cx| {
                let accepted = result.is_ok_and(|body| {
                    body["success"] == true && (!join || serde_json::from_value::<ThreadResponse>(body)
                        .is_ok_and(|reply| reply.data.is_joined && reply.data.matches(&scope, Some(&child))))
                });
                if let Some(panel) = this.message_ui.tools.discussion.as_mut()
                    .filter(|p| p.scope == scope && p.request == request)
                {
                    panel.busy = false;
                    if let Some(data) = panel.thread.as_mut().filter(|_| accepted) {
                        data.is_joined = join;
                        panel.hover.membership_changed();
                        if let Some(post) = data.post.as_mut() {
                            post.is_subscribed = join;
                        }
                    }
                }
                if this.channel_sidebar_guild().as_ref() != Some(&scope.0) {
                    return;
                }
                if accepted {
                    if !join {
                        this.remove_joined_source(&scope.1, &scope.2);
                    }
                    this.refresh_joined_threads(&scope.0, cx);
                } else {
                    let error = if join { "conversation.joinFailed" } else { "conversation.leaveFailed" };
                    this.toast(crate::auth::ToastKind::Error, tr(error), "", cx);
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(crate) fn message_thread_replied(&mut self, child: &str, cx: &mut Context<Self>) {
        let Some(panel) = self.message_ui.tools.discussion.as_mut().filter(|panel| panel.channel() == Some(child)) else {
            return;
        };
        if let Some(data) = panel.thread.as_mut().filter(|d| d.can_join && !d.is_joined) {
            data.is_joined = true;
            panel.hover.membership_changed();
            // A GET started before the first reply must not undo auto-join.
            if panel.refreshing {
                panel.refreshing = false;
                panel.request = crate::navigation::next_request_epoch();
            }
        }
        let (guild, parent, _) = panel.scope.clone();
        if !self.joined_threads(&guild, &parent).iter().any(|row| row.thread.thread_channel_id == child) {
            self.refresh_joined_threads(&guild, cx);
        }
    }

    pub(crate) fn refresh_open_message_thread(
        &mut self,
        guild: &str,
        parent: &str,
        source: &str,
        child: &str,
        count: Option<i64>,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = self.message_ui.tools.discussion.as_ref() else {
            return;
        };
        if panel.scope.0 != guild
            || panel.scope.1 != parent
            || panel.scope.2 != source
            || panel.channel() != Some(child)
        {
            return;
        }
        if let Some(count) = count {
            if let Some(post) = self
                .thread_forum_mut()
                .and_then(|f| f.post.as_mut())
                .filter(|p| p.thread_channel_id == child)
            {
                post.reply_count = count;
            }
        } else {
            self.update_message_thread(Action::Refresh, cx);
        }
    }

    pub(crate) fn message_thread_modal_open(&self) -> bool {
        self.message_ui
            .tools
            .discussion
            .as_ref()
            .is_some_and(|p| p.editing || p.channel().is_none())
    }

    pub(crate) fn active_message_thread(&self, post: &ForumPost) -> bool {
        self.message_ui.tools.discussion.as_ref().is_some_and(|panel| {
            panel.channel() == Some(post.thread_channel_id.as_str())
                && panel.scope.0 == post.guild_id && panel.scope.1 == post.channel_id
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn thread_creation_uses_source_id_and_rename_uses_only_the_title() {
        assert_eq!(
            title_body("12", " Topic ", false),
            Some(json!({"message_id":"12","name":"Topic"}))
        );
        assert_eq!(title_body("12", "Topic", true), Some(json!({"name":"Topic"})));
        assert!(title_body("12", " ", false).is_none());
        assert!(title_body("0", "Topic", false).is_none());
        assert!(title_body("12", &"ı".repeat(101), false).is_none());
        assert!(title_body("12", "a\nb", false).is_none());
    }
    #[test]
    fn message_thread_metadata_stays_bound_to_the_source() {
        let row: ThreadResponse = serde_json::from_value(json!({"data":{
            "type":"thread","guild_id":"1","parent_id":"2","source_message_id":"3","can_create":true,
            "can_manage":false,"can_reply":false,"excerpt":"Hello"
        }}))
        .unwrap();
        let source = ("1".into(), "2".into(), "3".into());
        assert!(row.data.matches(&source, None));
        assert!(!row.data.matches(&source, Some("4")));
        assert!(!row.data.matches(&("1".into(), "2".into(), "99".into()), None));
    }
}
