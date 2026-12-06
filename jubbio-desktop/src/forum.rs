//! The forum channel view: a post list and a single-post detail (web `ForumPanel`,
//! `ForumPostList`, `ForumPostCard` 'list' layout, `ForumPostDetail`; visual reference the Slint
//! `jubbio-native/src/forum.rs`, a SEPARATE project — not touched here).
//!
//! React is the single source of truth. A forum channel shows a toolbar (title + post count), an
//! optional tag chip bar, and the post list (each card: status/pin/lock/tag chips, title, a
//! two-line content preview, and a footer with the author + relative time on the left and a reply
//! count chip on the right). Clicking a post opens the detail: a header bar (back arrow, title, a
//! status line with pin/lock/answered icons) above the post thread's chat, which is the existing
//! chat message view pointed at the post's `thread_channel_id` — exactly as React renders the
//! `Chat` component with the thread channel id.
//!
const MANAGE_THREADS: u64 = 140_737_488_355_328;
const SEND_MESSAGES_IN_THREADS: u64 = 281_474_976_710_656;
const CREATE_THREADS: u64 = 1 << 49;

use crate::home::{Fetch, HomeView};
use crate::input::{Edited, TextInput};
use crate::rest::types::forum::{CreateForumPostPayload, ForumPost, ForumSettings, ForumTag};
use crate::theme::{alpha, tw, Theme};
use crate::ui::dialog::{dialog_description, dialog_title, Dialog, DialogButton};
use crate::ui::icon;
use crate::menus::Owner;
use crate::ui::menu::{MenuEntry, Quick};
use gpui::{
    div, prelude::*, point, px, AnyElement, Context, ElementId, Entity, FontWeight, MouseButton, Pixels, Point,
    SharedString, Window,
};

enum ForumListRow {
    Controls,
    Divider,
    Post(usize),
    Gallery(Vec<usize>),
    Status,
}

#[derive(PartialEq, Eq)]
enum ForumListKey {
    Controls,
    Divider,
    Post(String),
    Gallery(Vec<String>),
    Status,
}

#[derive(Default)]
struct ForumListPlan {
    columns: usize,
    source: Vec<(String, bool)>,
    rows: Vec<ForumListRow>,
    keys: Vec<ForumListKey>,
}

impl ForumListPlan {
    fn sync(&mut self, posts: &[ForumPost], columns: usize, list: &gpui::ListState) {
        if !self.rows.is_empty() && self.columns == columns && self.source.len() == posts.len()
            && self.source.iter().zip(posts).all(|((id, pinned), post)| id == &post.id && *pinned == post.is_pinned)
        {
            return;
        }
        let mut rows = vec![ForumListRow::Controls];
        let mut keys = vec![ForumListKey::Controls];
        let mut regular = Vec::with_capacity(posts.len());
        for (index, post) in posts.iter().enumerate() {
            if post.is_pinned {
                rows.push(ForumListRow::Post(index));
                keys.push(ForumListKey::Post(post.id.clone()));
            } else {
                regular.push(index);
            }
        }
        if rows.len() > 1 {
            rows.push(ForumListRow::Divider);
            keys.push(ForumListKey::Divider);
        }
        if columns == 0 {
            for index in regular {
                rows.push(ForumListRow::Post(index));
                keys.push(ForumListKey::Post(posts[index].id.clone()));
            }
        } else {
            for row in regular.chunks(columns) {
                rows.push(ForumListRow::Gallery(row.to_vec()));
                keys.push(ForumListKey::Gallery(row.iter().map(|&index| posts[index].id.clone()).collect()));
            }
        }
        rows.push(ForumListRow::Status);
        keys.push(ForumListKey::Status);
        let prefix = self.keys.iter().zip(&keys).take_while(|(old, new)| old == new).count();
        let suffix = self.keys[prefix..].iter().rev().zip(keys[prefix..].iter().rev())
            .take_while(|(old, new)| old == new).count();
        list.splice(prefix..self.keys.len() - suffix, keys.len() - prefix - suffix);
        self.columns = columns;
        self.source = posts.iter().map(|post| (post.id.clone(), post.is_pinned)).collect();
        self.rows = rows;
        self.keys = keys;
    }
}

/// Everything a forum channel needs: the loaded post list, its tags and settings, the open post
/// (detail view) and the list's scroll handle. Lives on `ServerState.forum`; `None` for a text
/// channel.
pub struct ForumState {
    /// The forum channel this state is for (NOT the open post's thread channel).
    pub channel: String,
    pub posts: Fetch<Vec<ForumPost>>,
    pub tags: Vec<ForumTag>,
    pub settings: Option<ForumSettings>,
    /// The open post (detail view), or `None` for the list view.
    pub post: Option<ForumPost>,
    pub(crate) pending_sidebar_post: Option<u64>,
    pub(crate) list_scroll: gpui::ListState,
    list_plan: ForumListPlan,
    /// Query state of the list (React `activeSort` / `activeFilters` / `activeLayout`).
    pub sort: crate::rest::types::forum::ItemSortOrder,
    pub status: Option<crate::rest::types::forum::ItemPostStatus>,
    pub tag_ids: Vec<String>,
    pub query: String,
    pub search_open: bool,
    pub search: Entity<TextInput>,
    filter_picker: ForumTagPicker,
    unread_open: bool,
    pub gallery: bool,
    /// Bumped by every refetch so a late answer of an older query is dropped.
    pub fetch_epoch: u64,
    page: i64,
    has_more: bool,
    fetching: bool,
    page_error: bool,
    live_refresh: Option<gpui::Task<()>>,
    detail_epoch: u64,
    deleting: Option<(String, bool)>,
    pending_votes: std::collections::HashSet<String>,
    /// The open post fills the page (`onExpandFullPage`) instead of sitting in the side panel next to the list.
    pub expanded: bool,
    /// The share of the page the thread panel takes (`defaultSize={35} minSize={25} maxSize={50}`) and whether its handle is dragged.
    pub panel: f32,
    pub resizing: bool,
}

impl ForumState {
    pub(crate) fn new(channel: String, cx: &mut Context<HomeView>) -> Self {
        let search = cx.new(|cx| TextInput::new(crate::i18n::tr("forum.searchPlaceholder"), false, cx));
        cx.subscribe(&search, |this, input, _: &Edited, cx| this.forum_query_edited(input.read(cx).text().trim().to_owned(), cx))
            .detach();
        Self {
            channel,
            posts: Fetch::Loading,
            tags: Vec::new(),
            settings: None,
            post: None,
            pending_sidebar_post: None,
            list_scroll: gpui::ListState::new(0, gpui::ListAlignment::Top, px(144.0)),
            list_plan: ForumListPlan::default(),
            sort: crate::rest::types::forum::ItemSortOrder::LatestActivity,
            status: None,
            tag_ids: Vec::new(),
            query: String::new(),
            expanded: false,
            panel: 0.35,
            resizing: false,
            search_open: false,
            search,
            filter_picker: ForumTagPicker::new(cx),
            unread_open: false,
            gallery: false,
            fetch_epoch: 0,
            page: 0,
            has_more: false,
            fetching: false,
            page_error: false,
            live_refresh: None,
            detail_epoch: 0,
            deleting: None,
            pending_votes: Default::default(),
        }
    }
}

/// Open/close + transient UI state of the create-post dialog (React `ForumCreatePost`): the title
/// and content fields, selected tags, attachments and submit state.
pub struct ForumCreateState {
    /// The forum channel the post is created in.
    pub channel: String,
    pub title: Entity<TextInput>,
    pub content: Entity<TextInput>,
    emoji_in_title: bool,
    emoji_focus: Vec<gpui::Subscription>,
    pub title_text: String,
    pub content_text: String,
    template: String,
    /// Selected tag ids, in click order (max 5, React `handleTagToggle`).
    pub selected_tags: Vec<String>,
    pub submitting: bool,
    attachments: Vec<std::path::PathBuf>,
    tag_picker: ForumTagPicker,
    guidelines_open: bool,
}

impl ForumCreateState {
    fn new(channel: String, template: String, saved: Option<crate::drafts::ForumDraft>, cx: &mut Context<HomeView>) -> Self {
        let title = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("forum.postTitlePlaceholder"), false, cx)
                .with_placeholder_alpha(1.0)
                .with_max_len(100)
        });
        let content = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("forum.postContentPlaceholder"), false, cx)
                .with_placeholder_alpha(1.0)
                .with_multiline()
                .with_max_len(2000)
        });
        let crate::drafts::ForumDraft { title: title_text, content: content_text } = saved
            .unwrap_or_else(|| crate::drafts::ForumDraft { title: String::new(), content: template.clone() });
        title.update(cx, |input, cx| input.set_text(&title_text, cx));
        content.update(cx, |input, cx| input.set_text(&content_text, cx));
        cx.subscribe(&title, |this, input, _: &Edited, cx| {
            if let Some(state) = this.forum_create.as_mut().filter(|state| state.title == input) {
                state.title_text = input.read(cx).text().to_owned();
                this.save_forum_post_draft(cx);
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&content, |this, input, _: &Edited, cx| {
            if let Some(state) = this.forum_create.as_mut().filter(|state| state.content == input) {
                state.content_text = input.read(cx).text().to_owned();
                this.save_forum_post_draft(cx);
                cx.notify();
            }
        })
        .detach();
        Self {
            channel,
            title,
            content,
            emoji_in_title: true,
            emoji_focus: Vec::new(),
            title_text,
            content_text,
            template,
            selected_tags: Vec::new(),
            submitting: false,
            attachments: Vec::new(),
            tag_picker: ForumTagPicker::new(cx),
            guidelines_open: false,
        }
    }
}

/// Open/close + transient UI state of the edit-post dialog (React `ForumEditPostDialog`): the
/// title/content fields seeded from the post, the chosen tag ids and the submitting flag. Mirrors
/// `ForumCreateState` (that dialog is its template), plus the post id and a snapshot of the
/// original values so the save payload sends only changed fields (React `isDirty`/`handleSubmit`).
pub struct ForumEditState {
    /// The forum channel the post lives in.
    pub channel: String,
    /// The post being edited.
    pub post_id: String,
    pub title: Entity<TextInput>,
    pub content: Entity<TextInput>,
    emoji_in_title: bool,
    emoji_focus: Vec<gpui::Subscription>,
    pub title_text: String,
    pub content_text: String,
    /// Selected tag ids, in click order (max 5, React `handleTagToggle`).
    pub selected_tags: Vec<String>,
    pub submitting: bool,
    tag_picker: ForumTagPicker,
    /// Original values (for the dirty check): title, content, sorted tag ids joined by ",".
    orig_title: String,
    orig_content: String,
    orig_tags: String,
}

impl ForumEditState {
    fn new(channel: String, post: &ForumPost, cx: &mut Context<HomeView>) -> Self {
        let title = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("forum.postTitlePlaceholder"), false, cx)
                .with_placeholder_alpha(1.0)
                .with_max_len(100)
        });
        let content = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("forum.postContentPlaceholder"), false, cx)
                .with_placeholder_alpha(1.0)
                .with_multiline()
                .with_max_len(2000)
        });
        title.update(cx, |input, cx| input.set_text(&post.title, cx));
        content.update(cx, |input, cx| input.set_text(&post.content, cx));
        cx.subscribe(&title, |this, input, _: &Edited, cx| {
            if let Some(state) = this.forum_edit.as_mut().filter(|state| state.title == input) {
                state.title_text = input.read(cx).text().to_owned();
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&content, |this, input, _: &Edited, cx| {
            if let Some(state) = this.forum_edit.as_mut().filter(|state| state.content == input) {
                state.content_text = input.read(cx).text().to_owned();
                cx.notify();
            }
        })
        .detach();
        let selected: Vec<String> = post.tags.iter().map(|tag| tag.id.clone()).collect();
        Self {
            channel,
            post_id: post.id.clone(),
            title,
            content,
            emoji_in_title: true,
            emoji_focus: Vec::new(),
            title_text: post.title.clone(),
            content_text: post.content.clone(),
            orig_title: post.title.clone(),
            orig_content: post.content.clone(),
            orig_tags: sorted_tags(&selected),
            selected_tags: selected,
            submitting: false,
            tag_picker: ForumTagPicker::new(cx),
        }
    }
}

struct ForumTagPicker {
    open: bool,
    search: Entity<TextInput>,
}

impl ForumTagPicker {
    fn new(cx: &mut Context<HomeView>) -> Self {
        let search = cx.new(|cx| TextInput::new(crate::i18n::tr("common.search"), false, cx));
        cx.subscribe(&search, |_, _, _: &Edited, cx| cx.notify()).detach();
        Self { open: false, search }
    }
}

/// Sorted, comma-joined tag ids (React `isDirty`'s `[...].sort().join(',')`).
fn sorted_tags(ids: &[String]) -> String {
    let mut v = ids.to_vec();
    v.sort();
    v.join(",")
}

fn s(text: impl Into<String>) -> SharedString {
    SharedString::from(text.into())
}

/// The relative time of a post (React `formatRelativeTime`, shared in `dates`).
fn relative_time(iso: &str) -> String {
    crate::dates::relative_time(iso)
}

/// The narrowest the side panel of an open forum post may get (the list keeps the rest).
const FORUM_PANEL_MIN_WIDTH: f32 = 380.0;

impl HomeView {
    /// Opens a forum channel: sets up the forum state, points `state.channel` at the forum channel
    /// and loads its posts, tags and settings. Clears the chat message list (the forum panel
    /// replaces the chat content).
    pub fn open_forum_channel(&mut self, channel: String, cx: &mut Context<Self>) {
        self.remember_server_channel(&channel);
        self.nav.message_request = None;
        self.realtime.history_epoch = self.realtime.history_epoch.wrapping_add(1);
        let Some(state) = self.server.as_mut() else { return };
        state.orientation = None;
        state.channel = Some(channel.clone());
        state.messages = Fetch::Loading;
        state.pagination.jump = None;
        state.pagination.highlight = None;
        state.members = Fetch::Loading;
        state.forum = Some(ForumState::new(channel.clone(), cx));
        let index = state.guild;
        self.sync_gateway_subscriptions();
        self.load_members(index, channel.clone(), cx);
        self.load_forum(channel, cx);
        cx.notify();
    }

    /// Fetches the forum channel's posts, tags and settings on a background thread (React
    /// `ForumPanel` init: settings → tags → posts).
    fn load_forum(&mut self, channel: String, cx: &mut Context<Self>) {
        let index = self.server.as_ref().map(|state| state.guild);
        let Some(index) = index else { return };
        let Some((session, guild)) = self
            .data()
            .and_then(|data| Some((data.session.clone(), data.guilds.get(index)?.id.clone())))
        else {
            return;
        };
        let generation = self.realtime.generation;
        let Some(instance) = self.server.as_ref().and_then(|state| state.forum.as_ref())
            .filter(|forum| forum.channel == channel).map(|forum| forum.search.clone()) else { return };
        let target = channel.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            let settings = crate::rest::forum::get_forum_settings(&api, &guild, &target).ok();
            let tags = crate::rest::forum::get_forum_tags(&api, &guild, &target).unwrap_or_default();
            let prefs = crate::forum_prefs::load(&target);
            Ok::<_, crate::app_api::ApiError>((settings, tags, prefs))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation {
                    return;
                }
                let Some(forum) = this.server.as_mut().and_then(|state| {
                    state.forum.as_mut().filter(|forum| forum.channel == channel && forum.search == instance)
                }) else {
                    return;
                };
                match result {
                    Ok((settings, tags, prefs)) => {
                        if let Some(default) = settings.as_ref().map(|set| set.default_sort_order.clone()).filter(|sort| *sort != crate::rest::types::forum::ItemSortOrder::Other) {
                            forum.sort = default;
                        }
                        // React `fetchSettings`: the user's last choice (localStorage) beats the API default
                        if let Some(layout) = settings.as_ref().map(|set| set.default_layout.clone()) {
                            forum.gallery = layout == crate::rest::types::forum::ItemLayout::Gallery;
                        }
                        if let Some(layout) = &prefs.layout {
                            forum.gallery = layout == "gallery";
                        }
                        if let Some(sort) = &prefs.sort {
                            forum.sort = match sort.as_str() {
                                "creation_date" => crate::rest::types::forum::ItemSortOrder::CreationDate,
                                "most_votes" => crate::rest::types::forum::ItemSortOrder::MostVotes,
                                "most_replies" => crate::rest::types::forum::ItemSortOrder::MostReplies,
                                _ => crate::rest::types::forum::ItemSortOrder::LatestActivity,
                            };
                        }
                        use crate::rest::types::forum::ItemPostStatus as Status;
                        forum.status = match prefs.status.as_deref() {
                            Some("open") => Some(Status::Open),
                            Some("closed") => Some(Status::Closed),
                            Some("resolved") => Some(Status::Resolved),
                            Some("archived") => Some(Status::Archived),
                            _ => None,
                        };
                        forum.tag_ids = prefs.tag_ids.clone();
                        forum.settings = settings;
                        forum.tags = tags;
                        this.forum_refetch(cx);
                    }
                    Err(error) => forum.posts = Fetch::Failed(error.message),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Opens a post's detail view: records the open post and routes the chat at the post's thread
    /// channel so the existing message view and composer target the thread (React renders the
    /// `Chat` component with `thread_channel_id`).
    pub(crate) fn open_forum_post(&mut self, post: ForumPost, cx: &mut Context<Self>) {
        self.nav.message_request = None;
        let thread = if post.thread_channel_id.is_empty() {
            post.id.clone()
        } else {
            post.thread_channel_id.clone()
        };
        if let Some(state) = self.server.as_mut() {
            state.orientation = None;
        }
        if let Some(forum) = self.server.as_mut().and_then(|state| state.forum.as_mut()) {
            forum.pending_sidebar_post = None;
            forum.detail_epoch = forum.detail_epoch.wrapping_add(1);
            forum.post = Some(post);
            forum.expanded = false;
        } else {
            return;
        }
        // Load the thread's messages without clearing `state.forum`.
        self.load_channel_messages(thread, cx);
    }

    /// Returns from a post's detail view to the forum post list, pointing the chat back at the
    /// forum channel (so a later text-channel switch is not confused by a thread channel id).
    fn close_forum_post(&mut self, cx: &mut Context<Self>) {
        self.nav.message_request = None;
        let channel = self.server.as_ref().and_then(|state| state.forum.as_ref()).map(|forum| forum.channel.clone());
        if let Some(forum) = self.server.as_mut().and_then(|state| state.forum.as_mut()) {
            forum.post = None;
            forum.expanded = false;
            forum.pending_sidebar_post = None;
        }
        if let Some(channel) = channel {
            self.realtime.history_epoch = self.realtime.history_epoch.wrapping_add(1);
            if let Some(state) = self.server.as_mut() {
                state.channel = Some(channel);
                state.pagination.jump = None;
                state.pagination.highlight = None;
            }
            self.sync_gateway_subscriptions();
        }
        cx.notify();
    }

    pub(crate) fn expand_forum_post(&mut self, cx: &mut Context<Self>) {
        let Some(post) = self.server.as_ref().and_then(|state| state.forum.as_ref())
            .and_then(|forum| forum.post.clone()) else { return };
        let thread = if post.thread_channel_id.is_empty() { post.id.clone() } else { post.thread_channel_id.clone() };
        self.forum_unread.register(&thread, crate::forum_unread::Topic {
            guild: post.guild_id.clone(), forum: post.channel_id, post: post.id, name: post.title, last_read: None,
        });
        if let Some(forum) = self.server.as_mut().and_then(|state| state.forum.as_mut()) {
            forum.expanded = true;
        }
        self.nav.record(crate::navigation::Route::Guild(post.guild_id, Some(thread)));
        cx.notify();
    }

    /// `(session, guild_id)` for the current server, or `None` when no server/guild is active.
    fn forum_ids(&self) -> Option<(crate::C, String)> {
        let index = self.server.as_ref()?.guild;
        let data = self.data()?;
        Some((data.session.clone(), data.guilds.get(index)?.id.clone()))
    }

    /// Applies a vote delta to a single post in place (optimistic update + revert), matching React
    /// `ForumVotePill`'s store update: toggling off clears `user_vote`, switching sides moves the
    /// score by the full swing, and the counts/score are kept consistent.
    fn apply_vote(post: &mut ForumPost, new_vote: i64) {
        let old = post.user_vote.unwrap_or(0);
        if old == new_vote {
            return;
        }
        // Undo the old vote.
        match old {
            1 => {
                post.upvote_count = (post.upvote_count - 1).max(0);
                post.score -= 1;
            }
            -1 => {
                post.downvote_count = (post.downvote_count - 1).max(0);
                post.score += 1;
            }
            _ => {}
        }
        // Apply the new vote.
        match new_vote {
            1 => {
                post.upvote_count += 1;
                post.score += 1;
            }
            -1 => {
                post.downvote_count += 1;
                post.score -= 1;
            }
            _ => {}
        }
        post.user_vote = (new_vote != 0).then_some(new_vote);
    }

    /// Mutates the post with `id` in both the list and the open-detail copy (they are separate
    /// `ForumPost` clones) via `f`.
    fn forum_mutate_post(&mut self, id: &str, f: impl Fn(&mut ForumPost)) {
        let Some(forum) = self.server.as_mut().and_then(|state| state.forum.as_mut()) else {
            return;
        };
        if let Fetch::Ready(rows) = &mut forum.posts {
            if let Some(post) = rows.iter_mut().find(|p| p.id == id) {
                f(post);
            }
        }
        if let Some(post) = forum.post.as_mut().filter(|p| p.id == id) {
            f(post);
        }
    }

    /// Votes on a post: `value` is 1 (upvote) or -1 (downvote); clicking the current direction again
    /// removes the vote (React `handleVote`). Optimistically updates the local post, calls the REST
    /// endpoint on a background thread, and reverts on failure.
    fn forum_vote(&mut self, id: String, value: i64, cx: &mut Context<Self>) {
        if !self.message_channel_permission(SEND_MESSAGES_IN_THREADS) {
            return;
        }
        let Some((_, guild)) = self.forum_ids() else { return };
        if !self.guard_moderation(crate::moderation_ui::Action::MessageReact, Some(&guild), cx)
            || !self.guard_guild_timeout(Some(&guild), cx) { return; }
        let Some(before) = self.forum_find_post(&id) else { return };
        let Some(forum) = self.server.as_mut().and_then(|state| state.forum.as_mut()) else { return };
        let allowed = forum.settings.as_ref().is_some_and(|settings| settings.allow_voting && (value == 1 || (value == -1 && settings.allow_downvotes)));
        if !allowed || !forum.pending_votes.insert(id.clone()) { return; }
        let (channel, instance) = (forum.channel.clone(), forum.search.clone());
        let remove = before.user_vote == Some(value);

        // Optimistic update.
        let new_vote = if remove { 0 } else { value };
        self.forum_mutate_post(&id, |post| Self::apply_vote(post, new_vote));
        cx.notify();

        let post_id = id.clone();
        self.run_in_background(
            move |api| {
                if remove {
                    crate::rest::forum::remove_forum_post_vote(&api, &guild, &channel, &post_id)
                } else {
                    crate::rest::forum::vote_forum_post(&api, &guild, &channel, &post_id, value)
                }
            },
            move |this, result, cx| {
                let Some(forum) = this.server.as_mut().and_then(|state| state.forum.as_mut())
                    .filter(|forum| forum.search == instance) else { return };
                forum.pending_votes.remove(&id);
                if let Err(error) = result {
                    this.forum_mutate_post(&id, |post| Self::apply_vote(post, before.user_vote.unwrap_or(0)));
                    this.toast(crate::auth::ToastKind::Error, &error.message, "", cx);
                }
                cx.notify();
            },
            cx,
        );
    }

    /// The forum content region: the post list, or a post's detail (header bar + thread chat).
    pub fn forum_pane(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let open_post = self
            .server
            .as_ref()
            .and_then(|state| state.forum.as_ref())
            .and_then(|forum| forum.post.clone());
        let expanded = self.server.as_ref().and_then(|state| state.forum.as_ref()).is_some_and(|forum| forum.expanded);
        match open_post {
            Some(post) if expanded => {
                let detail = self.forum_detail(post, true, cx);
                self.forum_with_members(detail, cx)
            }
            // `ForumThreadSidePanel`: a card at the right of the list, 35 % of the page
            Some(post) => {
                let list = self.forum_list(cx);
                let panel = self.forum_detail(post, false, cx);
                let (fraction, resizing) = self.server.as_ref().and_then(|state| state.forum.as_ref()).map_or((0.35, false), |forum| (forum.panel, forum.resizing));
                // `ResizableHandle withHandle`: a 2px line that lights up on hover, with a grip in the middle
                let handle = div()
                    .id("forum-panel-handle")
                    .group("forum-panel-handle")
                    .relative()
                    .flex_none()
                    .w(px(8.0))
                    .h_full()
                    .cursor(gpui::CursorStyle::ResizeLeftRight)
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(|this, _: &gpui::MouseDownEvent, _, cx| {
                            if let Some(forum) = this.server.as_mut().and_then(|state| state.forum.as_mut()) {
                                forum.resizing = true;
                            }
                            cx.notify();
                        }),
                    )
                    .child(div().absolute().left(px(3.0)).top_0().w(px(2.0)).h_full().when(resizing, |d| d.bg(Theme::accent_primary())).when(!resizing, |d| d.group_hover("forum-panel-handle", |s| s.bg(Theme::interactive_active()))))
                    .child(
                        div().absolute().left(px(-2.0)).top_0().h_full().flex().items_center().child(
                            div()
                                .w(px(12.0))
                                .h(px(16.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(2.0))
                                .border_1()
                                .border_color(Theme::border())
                                .bg(Theme::surface_overlay())
                                .child(icon("icons/lucide-grip-vertical.svg", 10.0, Theme::text_secondary())),
                        ),
                    );
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .relative()
                    .child(crate::ui::anchor::probe("forum-split"))
                    .when(resizing, |d| d.cursor(gpui::CursorStyle::ResizeLeftRight))
                    .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                        let Some(forum) = this.server.as_mut().and_then(|state| state.forum.as_mut()).filter(|forum| forum.resizing) else { return };
                        if let Some(area) = crate::ui::anchor::bounds("forum-split").filter(|area| f32::from(area.size.width) > 0.0) {
                            let right = f32::from(area.origin.x) + f32::from(area.size.width);
                            // never narrower than FORUM_PANEL_MIN_WIDTH, nor wider than half of the page
                            let width = f32::from(area.size.width);
                            let lowest = (FORUM_PANEL_MIN_WIDTH / width).clamp(0.25, 0.5);
                            forum.panel = ((right - f32::from(event.position.x)) / width).clamp(lowest, 0.5);
                            cx.notify();
                        }
                    }))
                    .on_mouse_up(
                        gpui::MouseButton::Left,
                        cx.listener(|this, _: &gpui::MouseUpEvent, _, cx| {
                            if let Some(forum) = this.server.as_mut().and_then(|state| state.forum.as_mut()).filter(|forum| forum.resizing) {
                                forum.resizing = false;
                                cx.notify();
                            }
                        }),
                    )
                    .child(div().flex_1().min_w_0().h_full().flex().child(list))
                    .child(handle)
                    .child(
                        div()
                            .w(gpui::relative(fraction))
                            .min_w(px(FORUM_PANEL_MIN_WIDTH))
                            .flex_none()
                            .h_full()
                            .py(px(12.0))
                            .pr(px(12.0))
                            .flex()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    .flex()
                                    .rounded(px(8.0))
                                    .border_1()
                                    .border_color(alpha(Theme::border_strong(), 0.4))
                                    .bg(Theme::surface_raised())
                                    .overflow_hidden()
                                    .child(panel),
                            ),
                    )
                    .into_any_element()
            }
            None => {
                let list = self.forum_list(cx);
                self.forum_with_members(list, cx)
            }
        }
    }

    /// React `ServerLayout`: the member list sits next to the forum list and the full-page topic
    /// (per the header toggle), but not next to the side-panel topic.
    fn forum_with_members(&mut self, content: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        if !self.server_members_visible() || self.search_visible() {
            return content;
        }
        let members = self.members_panel(cx);
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .child(div().flex_1().min_w_0().h_full().flex().child(content))
            .child(members)
            .into_any_element()
    }

    /// The post list: a toolbar (title + count), an optional tag chip bar, and the cards.
    fn forum_list_controls(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(forum) = self.server.as_ref().and_then(|state| state.forum.as_ref()) else {
            return div().into_any_element();
        };
        let (tags, sort_key, has_filters, active_tags, search_open, search) = (
            forum.tags.clone(), forum_sort_key(&forum.sort), forum.status.is_some() || !forum.tag_ids.is_empty(),
            forum.tag_ids.clone(), forum.search_open, Some(forum.search.clone()),
        );
        let sort_label = crate::i18n::tr(sort_key);
        // Sort / status / layout dropdown (React `ForumToolbar`).
        let filter_button = div()
            .id("forum-filter-open")
            .debug_selector(|| "forum-filter-open".to_owned())
            .flex_none()
            .h(px(34.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .rounded_full()
            .border_1()
            .border_color(alpha(tw::white(), 0.08))
            .bg(alpha(Theme::surface_inset(), 0.6))
            .cursor_pointer()
            .hover(|style| style.bg(alpha(Theme::surface_inset(), 0.8)))
            .child(icon("icons/lucide-sliders-horizontal.svg", 14.0, Theme::text_primary()))
            .child(
                div()
                    .text_size(px(13.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_primary())
                    .child(s(sort_label)),
            )
            .when(has_filters, |button| button.child(div().size(px(6.0)).rounded_full().bg(Theme::accent_primary())))
            .relative()
            .child(crate::ui::anchor::probe("forum-filter-open"))
            .on_click(cx.listener(|this, _, window, cx| {
                if let Some(forum) = this.server.as_mut().and_then(|state| state.forum.as_mut()) {
                    forum.filter_picker.open = !forum.filter_picker.open;
                    if forum.filter_picker.open {
                        forum.filter_picker.search.update(cx, |input, cx| input.set_text("", cx));
                        let input = forum.filter_picker.search.clone();
                        window.on_next_frame(move |window, cx| input.read(cx).focus(window));
                    }
                    cx.notify();
                }
            }));
        // `ForumUnreadTopics`: a pill with the topics of this forum that have unread messages or mentions.
        let unread_topics = self.forum_unread_topics();
        let unread_button = (!unread_topics.is_empty()).then(|| {
            div()
                .id("forum-unread-open")
                .relative()
                .flex_none()
                .h(px(34.0))
                .px(px(12.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .rounded_full()
                .border_1()
                .border_color(Theme::border_subtle())
                .bg(alpha(Theme::surface_inset(), 0.6))
                .cursor_pointer()
                .hover(|style| style.bg(Theme::surface_inset()))
                .text_size(px(12.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_primary())
                .child(icon("icons/solar-chat-unread-bold-duotone.svg", 16.0, Theme::text_primary()))
                .child(s(crate::i18n::tr("forum.unreadTopics")))
                .child(div().font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM))).text_color(Theme::accent_primary_text()).child(s(unread_topics.len().to_string())))
                .child(crate::ui::anchor::probe("forum-unread-open"))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(forum) = this.server.as_mut().and_then(|state| state.forum.as_mut()) {
                        forum.unread_open = !forum.unread_open;
                        cx.notify();
                    }
                }))
        });
        // Search pill that expands into a field (React `showSearch`).
        let search_control = if search_open {
            search.map(|input| {
                div()
                    .flex_none()
                    .w(px(192.0))
                    .h(px(34.0))
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .rounded_full()
                    .border_1()
                    .border_color(alpha(tw::white(), 0.08))
                    .bg(alpha(Theme::surface_inset(), 0.6))
                    .child(icon("icons/solar-magnifer-bold.svg", 16.0, Theme::text_primary()))
                    .child(div().flex_1().min_w_0().child(input))
                    .child(
                        div()
                            .id("forum-search-close")
                            .size(px(20.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .child(icon("icons/lucide-x.svg", 14.0, Theme::text_muted()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let cleared = if let Some(forum) = this.server.as_mut().and_then(|state| state.forum.as_mut()) {
                                    forum.search_open = false;
                                    let had = !forum.query.is_empty();
                                    forum.query.clear();
                                    forum.search.update(cx, |input, cx| input.set_text("", cx));
                                    had
                                } else {
                                    false
                                };
                                if cleared {
                                    this.forum_refetch(cx);
                                }
                                cx.notify();
                            })),
                    )
                    .into_any_element()
            })
        } else {
            Some(
                div()
                    .id("forum-search-open")
                    .flex_none()
                    .size(px(34.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_1()
                    .border_color(alpha(tw::white(), 0.08))
                    .bg(alpha(Theme::surface_inset(), 0.6))
                    .cursor_pointer()
                    .hover(|style| style.bg(alpha(Theme::surface_inset(), 0.8)))
                    .child(icon("icons/solar-magnifer-bold.svg", 16.0, Theme::text_primary()))
                    .on_click(cx.listener(|this, _, window, cx| {
                        if let Some(forum) = this.server.as_mut().and_then(|state| state.forum.as_mut()) {
                            forum.search_open = true;
                            forum.search.read(cx).focus(window);
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            )
        };

        // React `ForumPanel`: the filters, search and the new-post button sit in a row under the channel header.
        let can_create = self.message_channel_permission(CREATE_THREADS);
        let create_button = div()
            .id("forum-create-open")
            .flex_none()
            .h(px(34.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .rounded_full()
            .bg(Theme::accent_primary())
            .when(!can_create, |button| button.opacity(0.5))
            .when(can_create, |button| button.cursor_pointer()
                .hover(|style| style.bg(alpha(Theme::accent_primary(), 0.9)))
                .on_click(cx.listener(|this, _, window, cx| this.open_forum_create(window, cx))))
            .child(icon("icons/lucide-plus.svg", 16.0, tw::black()))
            .child(
                div()
                    .text_size(px(13.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(tw::black())
                    .child(s(crate::i18n::tr("forum.createPost"))),
            );
        // Tag filter bar (React `ForumTagBar`): clicking a chip toggles it and refetches by tag_ids.
        let tag_chips = (!tags.is_empty()).then(|| {
            // The width the bar really got last frame (it is `flex-1`, so it does not depend on its own
            // content); the first frame falls back to a guess from the row width.
            let available = crate::ui::anchor::bounds("forum-tags-bar")
                .map(|bounds| f32::from(bounds.size.width)).filter(|width| *width > 40.0)
                .unwrap_or_else(|| crate::ui::anchor::bounds("forum-list-controls")
                    .map(|bounds| f32::from(bounds.size.width)).filter(|width| *width > 0.0).unwrap_or(500.0)
                    - if search_open { 420.0 } else { 260.0 });
            // React `ForumTagBadge` default size: border, px-3, gap-2, 13px text, size-5 emoji, check when active
            let widths: Vec<f32> = tags.iter().map(|tag| {
                2.0 + 24.0 + tag.name.chars().count() as f32 * 7.8
                    + if tag.emoji.is_empty() { 0.0 } else { 28.0 }
                    + if active_tags.contains(&tag.id) { 22.0 } else { 0.0 }
            }).collect();
            let total: f32 = widths.iter().sum::<f32>() + 6.0 * widths.len().saturating_sub(1) as f32;
            let visible = if total <= available {
                tags.len()
            } else {
                // keep room for the 34 px "+N" button and its gap
                let mut occupied = 0.0;
                widths.iter().take_while(|width| {
                    occupied += **width + 6.0;
                    occupied + 40.0 <= available + 6.0
                }).count().max(1)
            };
            let mut bar = div().relative().flex_1().min_w_0().flex().items_center().gap(px(6.0)).overflow_hidden()
                .child(crate::ui::anchor::probe("forum-tags-bar"));
            for tag in tags.iter().take(visible) {
                let active = active_tags.contains(&tag.id);
                let tag_id = tag.id.clone();
                bar = bar.child(
                    div()
                        .id(ElementId::Name(s(format!("forum-tag-{}", tag.id))))
                        .flex_none()
                        .cursor_pointer()
                        .when(active, |chip| chip.opacity(1.0))
                        .when(!active && !active_tags.is_empty(), |chip| chip.opacity(0.55))
                        .child(tag_badge(&tag.name, &tag.color, &tag.emoji, active, false))
                        .on_click(cx.listener(move |this, _, _, cx| this.forum_toggle_tag(tag_id.clone(), cx)))
                        .into_any_element(),
                );
            }
            if visible < tags.len() {
                let entries: Vec<MenuEntry> = tags.iter().skip(visible).map(|tag| {
                    let name = if tag.emoji.is_empty() { tag.name.clone() } else { format!("{} {}", tag.emoji, tag.name) };
                    MenuEntry::item(format!("tag:{}", tag.id), name).radio(active_tags.contains(&tag.id))
                }).collect();
                let hidden_active = tags.iter().skip(visible).any(|tag| active_tags.contains(&tag.id));
                bar = bar.child(div().id("forum-tags-overflow").size(px(34.0)).flex_none()
                    .flex().items_center().justify_center().rounded_full().border_1().border_color(alpha(tw::white(), 0.08))
                    .bg(alpha(Theme::surface_inset(), 0.6)).cursor_pointer()
                    .child(icon("icons/solar-tag-bold-duotone.svg", 16.0, if hidden_active { Theme::accent_primary_text() } else { Theme::text_secondary() }))
                    .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                        this.show_menu(Owner::ForumFilter, entries.clone(), Vec::new(), event.position(), window, cx);
                    })));
            }
            bar
        });

        // React `ForumPanel`: tags, a separator and the controls share one wrapping row at the top of the
        // scrolling area (`flex flex-wrap items-center gap-2 px-4 pt-4 pb-2`).
        let mut controls = div().relative().w_full().flex().flex_wrap().items_center().gap(px(8.0))
            .child(crate::ui::anchor::probe("forum-list-controls"));
        if let Some(chips) = tag_chips {
            controls = controls
                .child(chips.min_w(px(34.0)))
                .child(div().w(px(1.0)).h(px(20.0)).flex_none().bg(Theme::border_default()));
        }
        controls = controls.child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(filter_button)
                .children(unread_button)
                .children(search_control)
                .child(create_button),
        );
        div().w_full().px(px(16.0)).pt(px(16.0)).pb(px(8.0)).child(controls).into_any_element()
    }

    fn forum_list(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(state) = self.server.as_mut() else { return div().into_any_element() };
        let Some(forum) = state.forum.as_mut() else { return div().into_any_element() };
        let (title, topic) = match &state.channels {
            Fetch::Ready(categories) => categories.iter().flat_map(|category| &category.channels)
                .find(|channel| channel.id == forum.channel)
                .map(|channel| (channel.name.clone(), channel.topic.clone().filter(|topic| !topic.is_empty())))
                .unwrap_or_default(),
            _ => Default::default(),
        };
        let list = forum.list_scroll.clone();
        let width = crate::ui::anchor::bounds("forum-grid").map(|bounds| f32::from(bounds.size.width) - 32.0);
        let columns = if forum.gallery { ((width.unwrap_or(600.0) + 12.0) / 292.0).floor().max(1.0) as usize } else { 0 };
        let posts = match &forum.posts { Fetch::Ready(posts) => posts.as_slice(), _ => &[] };
        forum.list_plan.sync(posts, columns, &list);
        let count = list.item_count();
        let can_page = forum.has_more && !forum.fetching && !forum.page_error;
        if can_page {
            let home = cx.weak_entity();
            list.set_scroll_handler(move |event, _, cx| {
                if event.visible_range.end.saturating_add(2) >= count {
                    let home = home.clone();
                    cx.defer(move |cx| { let _ = home.update(cx, |this, cx| this.forum_fetch_page(true, cx)); });
                }
            });
        } else {
            list.set_scroll_handler(|_, _, _| {});
        }
        let topics = self.forum_unread_topics();
        let header = self.channel_chat_header("#", title, topic, cx);
        let home = cx.weak_entity();
        let body = gpui::list(list.clone(), move |index, _, cx| {
            home.update(cx, |this, cx| this.forum_list_item(index, cx)).unwrap_or_else(|_| div().into_any_element())
        }).size_full();
        div().flex_1().min_w_0().h_full().flex().flex_col().bg(Theme::surface_base())
            .child(header)
            .child(div().relative().flex_1().min_h_0().min_w_0().child(crate::ui::anchor::probe("forum-grid"))
                .child(body)
                .child(crate::ui::scrollbar("forum-posts-scrollbar", crate::ui::ScrollMetrics::from_list(&list), crate::ui::ScrollTarget::List(list))))
            .children(self.forum_filter_popover(cx))
            .children(self.forum_unread_popover(&topics, cx))
            .into_any_element()
    }

    fn forum_list_item(&mut self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(forum) = self.server.as_ref().and_then(|state| state.forum.as_ref()) else {
            return div().into_any_element();
        };
        let Some(row) = forum.list_plan.rows.get(index) else { return div().into_any_element() };
        let settings = forum.settings.clone();
        let mut item = div().w_full().px(px(16.0));
        match row {
            ForumListRow::Controls => return self.forum_list_controls(cx),
            ForumListRow::Divider => item = item.py(px(8.0)).child(div().h(px(1.0)).bg(Theme::border_default())),
            ForumListRow::Post(index) => {
                if let Fetch::Ready(posts) = &forum.posts {
                    if let Some(post) = posts.get(*index).cloned() {
                        item = item.pb(px(8.0)).child(self.forum_card(post, settings.as_ref(), cx));
                    }
                }
            }
            ForumListRow::Gallery(indices) => {
                let posts: Vec<_> = match &forum.posts {
                    Fetch::Ready(posts) => indices.iter().filter_map(|&index| posts.get(index).cloned()).collect(),
                    _ => Vec::new(),
                };
                let columns = forum.list_plan.columns;
                let mut row = div().flex().items_start().gap(px(12.0));
                let filled = posts.len();
                for post in posts {
                    row = row.child(div().flex_1().min_w_0().flex().flex_col()
                        .child(self.forum_gallery_card(post, settings.as_ref(), cx)));
                }
                for _ in filled..columns {
                    row = row.child(div().flex_1().min_w_0());
                }
                item = item.pb(px(12.0)).child(row);
            }
            ForumListRow::Status => return self.forum_list_status(cx),
        }
        item.into_any_element()
    }

    fn forum_list_status(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(forum) = self.server.as_ref().and_then(|state| state.forum.as_ref()) else { return div().into_any_element() };
        let can_create = self.message_channel_permission(CREATE_THREADS);
        let body = div().w_full().px(px(16.0));
        if forum.fetching || matches!(forum.posts, Fetch::Loading) {
            return body.flex().justify_center().py(px(24.0)).child(icon("icons/spinner.svg", 24.0, Theme::accent_primary())).into_any_element();
        }
        match &forum.posts {
            Fetch::Failed(error) => body.flex().items_center().gap(px(8.0))
                .child(div().text_size(px(13.0)).text_color(Theme::text_secondary()).child(error.clone()))
                .child(DialogButton::new("forum-retry", crate::i18n::tr("common.retry")).compact(28.0, 12.0)
                    .on_click(cx.listener(|this, _, _, cx| this.forum_refetch(cx)))).into_any_element(),
            Fetch::Ready(posts) if posts.is_empty() => {
                let viewport = crate::ui::anchor::bounds("forum-grid").map(|bounds| bounds.size.height).unwrap_or(px(0.0));
                let toolbar = crate::ui::anchor::bounds("forum-list-controls").map(|bounds| bounds.size.height).unwrap_or(px(34.0));
                body.min_h((viewport - toolbar - px(24.0)).max(px(0.0))).flex().flex_col().items_center().justify_center()
                .px(px(32.0)).py(px(28.0)).gap(px(8.0)).text_center()
                .child(div().mb(px(12.0)).child(icon("icons/solar-ghost-bold-duotone.svg", 80.0, alpha(Theme::text_muted(), 0.6))))
                .child(div().text_size(px(20.0)).font(crate::theme::inter(FontWeight::BOLD))
                    .text_color(Theme::text_primary()).child(crate::i18n::tr("forum.emptyState.title")))
                .child(div().max_w(px(320.0)).mb(px(12.0)).text_size(px(14.0))
                    .text_color(Theme::text_muted()).child(crate::i18n::tr("forum.emptyState.description")))
                .when(can_create, |empty| empty.child(DialogButton::new("forum-create-first", crate::i18n::tr("forum.emptyState.createFirst"))
                    .compact(32.0, 13.0).primary()
                    .on_click(cx.listener(|this, _, window, cx| this.open_forum_create(window, cx))))).into_any_element()
            }
            _ if forum.has_more => {
                let label = if forum.page_error { "common.retry" } else { "inbox.loadMore" };
                body.flex().justify_center().py(px(12.0))
                    .child(div().debug_selector(|| "forum-next-page".to_owned())
                        .child(DialogButton::new("forum-next-page", crate::i18n::tr(label)).compact(28.0, 12.0)
                            .on_click(cx.listener(|this, _, _, cx| this.forum_fetch_page(true, cx))))).into_any_element()
            }
            _ => body.h(px(16.0)).into_any_element(),
        }
    }

    /// One post card in the 'list' layout (React `ForumPostCard`, list branch): flag/tag chips,
    /// title (semibold), a two-line content preview, and a footer (author + relative time on the
    /// left, reply-count chip on the right).
    fn forum_card(&mut self, post: ForumPost, settings: Option<&ForumSettings>, cx: &mut Context<Self>) -> AnyElement {
        let id = post.id.clone();
        // Flag chips: pinned / locked as icon chips; a non-open status and the archive flag as
        // labelled chips (React `PostFlags`).
        let has_status = post.status != crate::rest::types::forum::ItemPostStatus::Open;
        let has_flags = post.is_pinned || post.is_locked || has_status || post.is_archived;
        let mut chips = div().flex().flex_wrap().items_center().gap(px(6.0)).mb(px(8.0));
        if post.is_pinned {
            chips = chips.child(icon_chip("icons/solar-pin-bold-duotone.svg", tw::amber_400()));
        }
        if post.is_locked {
            chips = chips.child(icon_chip("icons/solar-lock-bold-duotone.svg", Theme::text_muted()));
        }
        if has_status {
            chips = chips.child(status_chip(&post.status));
        }
        if post.is_archived && post.status != crate::rest::types::forum::ItemPostStatus::Archived {
            chips = chips.child(label_chip(crate::i18n::tr("forum.status.archived"), tw::amber_400()));
        }
        for tag in &post.tags {
            chips = chips.child(tag_chip(&tag.name, &tag.color, &tag.emoji, false));
        }

        // Title row (a check icon when answered, React `is_answered`).
        let mut title_row = div().flex().items_start().gap(px(8.0));
        if post.is_answered {
            title_row = title_row.child(
                icon("icons/solar-check-circle-bold-duotone.svg", 16.0, tw::emerald_400())
                    .flex_none()
                    .mt(px(3.0)),
            );
        }
        let topic_read = self.forum_topic_read(&post.thread_channel_id);
        let has_unread = topic_read.unread > 0 || topic_read.mentions > 0;
        let topic_badge = self.forum_topic_badge(&post.thread_channel_id, cx);
        title_row = title_row
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .line_clamp(2)
                    .text_size(px(15.0))
                    .line_height(px(20.0))
                    .font(crate::theme::inter(if has_unread { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }))
                    .text_color(Theme::text_primary())
                    .child(s(post.title.clone())),
            )
            .children(topic_badge.map(|badge| div().flex_none().mt(px(2.0)).child(badge)));

        let preview = (!post.content.is_empty()).then(|| {
            div()
                .mt(px(4.0))
                .line_clamp(2)
                .text_size(px(12.5))
                .line_height(px(18.0))
                .text_color(Theme::text_muted())
                .child(s(post.content.split_whitespace().collect::<Vec<_>>().join(" ")))
        });

        // Footer: author avatar + name + · + relative time (left); reply chip + vote placeholder
        // (right).
        let author_id = post.author.as_ref().map(|a| a.id);
        let author_name = post
            .author
            .as_ref()
            .map(|a| {
                if a.display_name.is_empty() {
                    a.username.clone()
                } else {
                    a.display_name.clone()
                }
            })
            .unwrap_or_default();
        let avatar = self.avatar(
            post.author.as_ref().map(|a| a.avatar_url.as_str()).filter(|u| !u.is_empty()),
            &author_name,
            16.0,
            8.0,
            cx,
        );
        let mut footer_left = div().flex().min_w_0().items_center().gap(px(6.0)).child(avatar);
        if !author_name.is_empty() {
            footer_left = footer_left
                .child(
                    div()
                        .truncate()
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_secondary())
                        .child(crate::name_style::name(author_id, author_name)),
                )
                .child(div().flex_none().child("·"))
                .child(div().flex_none().child(s(relative_time(&post.last_activity_at))));
        } else {
            footer_left = footer_left.child(div().flex_none().child(s(relative_time(&post.last_activity_at))));
        }

        let mut footer_right = div().ml_auto().flex().flex_none().items_center().gap(px(6.0));
        if post.is_subscribed {
            footer_right = footer_right.child(icon("icons/solar-bell-bold-duotone.svg", 16.0, Theme::accent_primary_text()));
        }
        // Reply count chip (React `forum.replies`).
        footer_right = footer_right.child(
            div()
                .h(px(28.0))
                .px(px(8.0))
                .flex()
                .items_center()
                .gap(px(4.0))
                .rounded_full()
                .bg(alpha(Theme::surface_inset(), 0.5))
                .border_1()
                .border_color(alpha(tw::white(), 0.06))
                .child(icon("icons/solar-chat-round-dots-bold-duotone.svg", 16.0, Theme::text_muted()))
                .child(
                    div()
                        .font(crate::theme::tabular(crate::theme::inter(FontWeight::SEMIBOLD)))
                        .text_color(Theme::text_secondary())
                        .child(s(post.reply_count.to_string())),
                ),
        );
        // Vote pill (React `ForumVotePill`) when voting is enabled; vertical when downvotes are on.
        // The pill stays visible when voting is enabled; its buttons enforce canVote.
        if settings.is_some_and(|set| set.allow_voting) {
            let allow_down = settings.is_some_and(|set| set.allow_downvotes);
            footer_right = footer_right.child(self.forum_vote_pill(&post, allow_down, false, cx));
        }

        let footer = div()
            .mt(px(10.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .text_size(px(12.0))
            .text_color(Theme::text_muted())
            .child(footer_left)
            .child(footer_right);

        // React list card: text on the left, the thumbnail on the right (`w-[clamp(88px,30%,160px)] aspect-[4/3]`).
        let is_active = self
            .server
            .as_ref()
            .and_then(|state| state.forum.as_ref())
            .and_then(|forum| forum.post.as_ref())
            .is_some_and(|open| open.id == id);
        let thumb = (!post.thumbnail_url.is_empty()).then(|| {
            let picture = self.images.get_fit(&post.thumbnail_url, 320, cx);
            let mut frame = div()
                .relative()
                .w(gpui::relative(0.3))
                .min_w(px(88.0))
                .max_w(px(160.0))
                .flex_none()
                .rounded(px(8.0))
                .border_1()
                .border_color(alpha(Theme::border_default(), 0.4))
                .overflow_hidden()
                .bg(alpha(Theme::surface_inset(), 0.3));
            frame.style().aspect_ratio = Some(4.0 / 3.0);
            frame.children(picture.map(|picture| {
                // laid over the whole frame: a percentage size would resolve before the frame got its width
                crate::media::picture(picture, format!("forum-thumb-{id}"))
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .h_full()
                    .object_fit(gpui::ObjectFit::Cover)
            }))
        });
        let mut text_column = div().min_w_0().flex_1().flex().flex_col();
        if has_flags || !post.tags.is_empty() {
            text_column = text_column.child(chips);
        }
        text_column = text_column.child(title_row).children(preview);
        let (border, background, hover_border, hover_background) = if is_active {
            (alpha(Theme::border_strong(), 0.6), Theme::interactive_active(), alpha(Theme::border_strong(), 0.6), Theme::interactive_active())
        } else if post.is_pinned {
            (alpha(Theme::border_strong(), 0.5), alpha(Theme::surface_raised(), 0.8), alpha(Theme::border_strong(), 0.7), Theme::surface_raised())
        } else {
            (alpha(Theme::border_default(), 0.6), alpha(Theme::surface_raised(), 0.5), Theme::border_default(), alpha(Theme::surface_raised(), 0.8))
        };
        let card = div()
            .id(ElementId::Name(s(format!("forum-card-{id}"))))
            .debug_selector(|| format!("forum-card-{id}"))
            .relative()
            .flex_none()
            .px(px(14.0))
            .py(px(12.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(border)
            .bg(background)
            .cursor_pointer()
            .hover(move |style| style.bg(hover_background).border_color(hover_border))
            .flex()
            .flex_col()
            // unread marker: `absolute left-0 top-3 bottom-3 w-[3px] rounded-r-full bg-accent-primary`
            .when(has_unread && !is_active, |card| {
                card.child(
                    div().absolute().left_0().top(px(12.0)).bottom(px(12.0)).w(px(3.0)).rounded_r_full().bg(Theme::accent_primary()),
                )
            })
            .child(div().flex().items_start().gap(px(12.0)).child(text_column).children(thumb))
            .child(footer);
        self.forum_card_events(card, id, cx)
    }

    /// Gallery layout card (React `ForumPostCard`, `layout === 'gallery'`): a 140px thumbnail area with the flags,
    /// vote pill and tags laid over it, then title, a fixed-height preview and the footer.
    fn forum_gallery_card(&mut self, post: ForumPost, settings: Option<&ForumSettings>, cx: &mut Context<Self>) -> AnyElement {
        use crate::rest::types::forum::ItemPostStatus;
        let id = post.id.clone();
        let is_active = self
            .server
            .as_ref()
            .and_then(|state| state.forum.as_ref())
            .and_then(|forum| forum.post.as_ref())
            .is_some_and(|open| open.id == id);
        let topic_read = self.forum_topic_read(&post.thread_channel_id);
        let has_unread = topic_read.unread > 0 || topic_read.mentions > 0;
        let topic_badge = self.forum_topic_badge(&post.thread_channel_id, cx);

        // thumbnail, or the muted chat glyph when the post has none
        let picture = (!post.thumbnail_url.is_empty())
            .then(|| self.images.get_fit(&post.thumbnail_url, 480, cx))
            .flatten();
        let mut thumb = div()
            .relative()
            .h(px(140.0))
            .flex_none()
            .overflow_hidden()
            .bg(alpha(Theme::surface_inset(), 0.3));
        thumb = match picture {
            Some(picture) => thumb.child(
                crate::media::picture(picture, format!("forum-gallery-{id}"))
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .h_full()
                    .object_fit(gpui::ObjectFit::Cover),
            ),
            None => thumb.child(
                div().absolute().top_0().left_0().right_0().bottom_0().flex().items_center().justify_center().child(icon(
                    "icons/solar-chat-round-dots-bold-duotone.svg",
                    32.0,
                    alpha(Theme::text_muted(), 0.2),
                )),
            ),
        };
        // status / pin / lock capsule, top-left
        let divider = alpha(tw::white(), 0.06);
        let has_status = post.status != ItemPostStatus::Open;
        if post.is_pinned || post.is_locked || has_status || post.is_archived {
            let mut capsule = div()
                .absolute()
                .top(px(6.0))
                .left(px(6.0))
                .h(px(28.0))
                .flex()
                .items_center()
                .rounded_full()
                .bg(Theme::surface_inset())
                .border_1()
                .border_color(divider)
                .overflow_hidden();
            let cell = |glyph: &'static str, color: gpui::Rgba, tint: Option<gpui::Rgba>, left: f32, right: f32, line: bool| {
                div()
                    .h_full()
                    .pl(px(left))
                    .pr(px(right))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when_some(tint, |cell, tint| cell.bg(tint))
                    .when(line, |cell| cell.border_r_1().border_color(divider))
                    .child(icon(glyph, 14.0, color))
            };
            if post.is_pinned {
                capsule = capsule.child(cell("icons/solar-pin-bold-duotone.svg", tw::amber_400(), Some(alpha(tw::amber_400(), 0.1)), 8.0, 6.0, true));
            }
            if post.is_locked {
                capsule = capsule.child(cell("icons/solar-lock-bold-duotone.svg", Theme::text_muted(), None, 6.0, 6.0, true));
            }
            if post.is_archived && post.status != ItemPostStatus::Archived {
                capsule = capsule.child(cell("icons/solar-archive-bold-duotone.svg", tw::amber_400(), None, 6.0, 6.0, has_status));
            }
            if has_status {
                let (glyph, color) = match post.status {
                    ItemPostStatus::Resolved => ("icons/solar-check-circle-bold-duotone.svg", tw::emerald_400()),
                    ItemPostStatus::Closed => ("icons/solar-close-circle-bold-duotone.svg", tw::red_400()),
                    _ => ("icons/solar-archive-bold-duotone.svg", tw::amber_400()),
                };
                capsule = capsule.child(cell(glyph, color, None, 6.0, 6.0, false));
            }
            thumb = thumb.child(capsule);
        }
        // vote pill, top-right (vertical when downvotes are on)
        if settings.is_some_and(|set| set.allow_voting) {
            let allow_down = settings.is_some_and(|set| set.allow_downvotes);
            thumb = thumb.child(
                div().absolute().top(px(6.0)).right(px(6.0)).child(self.forum_vote_pill(&post, allow_down, allow_down, cx)),
            );
        }
        // the first two tags and a "+N", bottom-left
        if !post.tags.is_empty() {
            let mut tags = div().absolute().bottom(px(6.0)).left(px(6.0)).flex().items_center().gap(px(4.0));
            for tag in post.tags.iter().take(2) {
                tags = tags.child(tag_chip(&tag.name, &tag.color, &tag.emoji, false));
            }
            if post.tags.len() > 2 {
                tags = tags.child(
                    div()
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded_full()
                        .border_1()
                        .border_color(divider)
                        .bg(alpha(Theme::surface_inset(), 0.8))
                        .text_size(px(10.0))
                        .text_color(Theme::text_muted())
                        .child(s(format!("+{}", post.tags.len() - 2))),
                );
            }
            thumb = thumb.child(tags);
        }

        // title (one line)
        let mut title_row = div().flex().items_center().gap(px(6.0)).mb(px(4.0));
        if post.is_answered {
            title_row = title_row.child(icon("icons/solar-check-circle-bold-duotone.svg", 14.0, tw::emerald_400()).flex_none());
        }
        title_row = title_row
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.0))
                    .line_height(px(19.0))
                    .font(crate::theme::inter(if has_unread { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }))
                    .text_color(Theme::text_primary())
                    .child(s(post.title.clone())),
            )
            .children(topic_badge.map(|badge| div().flex_none().child(badge)));
        // preview in a fixed 68px box (four lines)
        let preview = div().h(px(68.0)).flex_none().mb(px(8.0)).overflow_hidden().children((!post.content.is_empty()).then(|| {
            div()
                .line_clamp(4)
                .text_size(px(12.0))
                .line_height(px(16.8))
                .text_color(Theme::text_muted())
                .child(s(post.content.split_whitespace().collect::<Vec<_>>().join(" ")))
        }));
        // footer: replies (and the bell) on the left, the time on the right
        let pill = || {
            div()
                .h(px(28.0))
                .flex()
                .items_center()
                .rounded_full()
                .bg(alpha(Theme::surface_inset(), 0.5))
                .border_1()
                .border_color(divider)
        };
        let mut footer = div().h(px(28.0)).flex_none().mt_auto().flex().items_center().gap(px(12.0)).text_size(px(11.0)).text_color(Theme::text_muted()).child(
            pill()
                .gap(px(6.0))
                .px(px(10.0))
                .child(icon("icons/solar-chat-round-dots-bold-duotone.svg", 16.0, Theme::text_muted()))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font(crate::theme::tabular(crate::theme::inter(FontWeight::BOLD)))
                        .text_color(Theme::text_secondary())
                        .child(s(post.reply_count.to_string())),
                ),
        );
        if post.is_subscribed {
            footer = footer.child(
                pill()
                    .justify_center()
                    .px(px(8.0))
                    .child(icon("icons/solar-bell-bold-duotone.svg", 14.0, Theme::accent_primary_text())),
            );
        }
        footer = footer.child(div().ml_auto().text_size(px(12.0)).text_color(Theme::text_muted()).child(s(relative_time(&post.last_activity_at))));

        let (border, background, hover_border, hover_background) = if is_active {
            (alpha(Theme::border_strong(), 0.6), Theme::interactive_active(), alpha(Theme::border_strong(), 0.6), Theme::interactive_active())
        } else {
            (alpha(Theme::border_default(), 0.6), alpha(Theme::surface_raised(), 0.5), Theme::border_default(), alpha(Theme::surface_raised(), 0.8))
        };
        let card = div()
            .id(ElementId::Name(s(format!("forum-card-{id}"))))
            .relative()
            .rounded(px(12.0))
            .border_1()
            .border_color(border)
            .bg(background)
            .overflow_hidden()
            .cursor_pointer()
            .hover(move |style| style.bg(hover_background).border_color(hover_border))
            .flex()
            .flex_col()
            .child(thumb)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .px(px(12.0))
                    .py(px(10.0))
                    .child(title_row)
                    .child(preview)
                    .child(footer),
            );
        self.forum_card_events(card, id, cx)
    }

    /// The right-click moderation menu (React `ForumPostCard` ContextMenu) and the click that opens the post, shared
    /// by both layouts.
    fn forum_card_events(&mut self, card: gpui::Stateful<gpui::Div>, id: String, cx: &mut Context<Self>) -> AnyElement {
        let menu_id = id.clone();
        let key_id = id.clone();
        card.tab_index(0).focus(|style| style.border_color(Theme::accent_primary()))
        .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, _, cx| {
            if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                cx.stop_propagation();
                this.forum_select_list_post(&key_id, cx);
            }
        }))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                this.show_forum_post_menu(menu_id.clone(), false, event.position, window, cx)
            }),
        )
        .on_click(cx.listener(move |this, _, _, cx| this.forum_select_list_post(&id, cx)))
        .into_any_element()
    }

    fn forum_select_list_post(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(post) = self.forum_find_post(id) else { return };
        self.open_forum_post(post, cx);
        let Some(forum) = self.server.as_ref().and_then(|state| state.forum.as_ref()) else { return };
        let Some((_, guild)) = self.forum_ids() else { return };
        let (instance, epoch, channel) = (forum.search.clone(), forum.detail_epoch, forum.channel.clone());
        let post_id = id.to_owned();
        self.run_in_background(
            move |api| crate::rest::forum::get_forum_post(&api, &guild, &channel, &post_id),
            move |this, result, cx| {
                let Ok(post) = result else { return };
                let current = this.server.as_ref().and_then(|state| state.forum.as_ref())
                    .filter(|forum| forum.search == instance && forum.detail_epoch == epoch)
                    .and_then(|forum| forum.post.as_ref());
                if current.is_some_and(|current| current.id == post.id) {
                    this.forum_mutate_post(&post.id, |current| *current = post.clone());
                    this.forum_unread_register_posts(&[post]);
                    cx.notify();
                }
            },
            cx,
        );
    }

    /// The post detail: a header bar (back arrow, title, status line, vote pill) above the thread
    /// chat (the existing chat message view, pointed at the post's thread channel by
    /// `open_forum_post`).
    fn forum_detail(&mut self, post: ForumPost, expanded: bool, cx: &mut Context<Self>) -> AnyElement {
        let settings = self
            .server
            .as_ref()
            .and_then(|state| state.forum.as_ref())
            .and_then(|forum| forum.settings.clone());
        // Status line: status word, then pin/lock/answered icons (React `ForumPostDetail` header).
        let status_color = match post.status {
            crate::rest::types::forum::ItemPostStatus::Resolved => tw::emerald_400(),
            crate::rest::types::forum::ItemPostStatus::Closed => tw::red_400(),
            crate::rest::types::forum::ItemPostStatus::Archived => tw::amber_400(),
            _ => Theme::text_muted(),
        };
        let mut status_line = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .text_size(px(11.0))
            .line_height(px(16.0))
            .text_color(Theme::text_muted())
            .child(div().text_color(status_color).child(s(status_word(&post.status))));
        if post.is_archived {
            status_line = status_line.child(
                div().text_color(tw::amber_400()).child(s(format!("· {}", crate::i18n::tr("forum.status.archived")))),
            );
        }
        if post.is_pinned {
            status_line = status_line.child(icon("icons/solar-pin-bold-duotone.svg", 12.0, tw::amber_400()));
        }
        if post.is_locked {
            status_line = status_line.child(icon("icons/solar-lock-bold-duotone.svg", 12.0, Theme::text_muted()));
        }
        if post.is_answered {
            status_line = status_line.child(icon("icons/solar-check-circle-bold-duotone.svg", 12.0, tw::emerald_400()));
        }

        let back = div()
            .id("forum-back")
            .flex_none()
            .size(px(32.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.0))
            .cursor_pointer()
            .text_color(Theme::text_primary())
            .hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.5)))
            .child(icon("icons/lucide-arrow-left.svg", 16.0, Theme::text_primary()))
            .on_click(cx.listener(|this, _, _, cx| this.close_forum_post(cx)));

        let subscribe = {
            let id = post.id.clone();
            let subscribed = post.is_subscribed;
            let ink = if subscribed { Theme::accent_primary_text() } else { Theme::text_muted() };
            div().id("forum-thread-subscription").flex_none().h(px(28.0)).px(px(10.0)).mr(px(8.0))
                .flex().items_center().gap(px(6.0)).rounded_full().border_1()
                .border_color(if subscribed { alpha(Theme::accent_primary(), 0.2) } else { alpha(tw::white(), 0.06) })
                .bg(if subscribed { alpha(Theme::accent_primary(), 0.1) } else { alpha(Theme::surface_inset(), 0.5) })
                .text_size(px(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(ink)
                .cursor_pointer().hover(|style| style.bg(Theme::interactive_hover()))
                .child(icon(if subscribed { "icons/solar-bell-off-bold-duotone.svg" } else { "icons/solar-bell-bold-duotone.svg" }, 14.0, ink))
                .child(crate::i18n::tr(if subscribed { "forum.unsubscribe" } else { "forum.subscribe" }))
                .on_click(cx.listener(move |this, _, _, cx| this.forum_set_subscribed(id.clone(), !subscribed, false, cx)))
        };
        let side_header = div()
            .min_h(px(57.0))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(Theme::border_subtle())
            .bg(Theme::surface_raised())
            .child(back)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .truncate()
                            .child(s(post.title.clone())),
                    )
                    .child(status_line),
            )
            // Vote pill on the right of the detail header (React `ForumPostDetail` header), vertical
            // when downvotes are enabled.
            .when(settings.as_ref().is_some_and(|set| set.allow_voting), |header| {
                let allow_down = settings.as_ref().is_some_and(|set| set.allow_downvotes);
                header.child(self.forum_vote_pill(&post, allow_down, false, cx))
            })
            // 3-dot moderation menu button (React `ForumPostDetail` MoreHorizontal DropdownMenu).
            .child({
                let menu_id = post.id.clone();
                div()
                    .id("forum-detail-menu")
                    .flex_none()
                    .size(px(32.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .text_color(Theme::text_muted())
                    .hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.5)).text_color(Theme::text_primary()))
                    .child(icon("icons/solar-menu-dots-bold.svg", 18.0, Theme::text_muted()))
                    .child(crate::ui::anchor::probe("forum-detail-menu"))
                    .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                        // React ForumPostDetail DropdownMenu: align="end" (right edge aligned to the
                        // trigger), sideOffset 8, below the trigger (cursor unused). Falls back to the
                        // cursor until the trigger has been painted once.
                        let at = match crate::ui::anchor::bounds("forum-detail-menu") {
                            Some(b) => point(b.right() - px(crate::ui::Menu::WIDTH), b.bottom() + px(8.0)),
                            None => {
                                let p = event.position();
                                point((p.x - px(crate::ui::Menu::WIDTH)).max(px(8.0)), p.y + px(8.0))
                            }
                        };
                        this.show_forum_post_menu(menu_id.clone(), true, at, window, cx)
                    }))
            })
            ;

        // Full page (React `ChannelHeader` of the thread channel): the channel tile and name, then the status
        // badges and the subscribe button, then pins / notifications / members / search. In the side panel
        // (React `ForumPostDetail`) it is the quieter back / title / vote / menu bar above.
        let badge = |id: &'static str, color: gpui::Rgba, glyph: &'static str, label: String| {
            div().id(id).flex_none().h(px(28.0)).px(px(10.0)).mr(px(8.0)).flex().items_center().gap(px(6.0))
                .rounded_full().border_1().border_color(alpha(color, 0.2)).bg(alpha(color, 0.1))
                .text_size(px(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(color)
                .child(icon(glyph, 14.0, color)).child(s(label)).into_any_element()
        };
        let header = if expanded {
            let mut extra: Vec<AnyElement> = Vec::new();
            match post.status {
                crate::rest::types::forum::ItemPostStatus::Resolved => extra.push(badge("forum-status-badge", tw::emerald_400(), "icons/solar-check-circle-bold-duotone.svg", status_word(&post.status).to_string())),
                crate::rest::types::forum::ItemPostStatus::Closed => extra.push(badge("forum-status-badge", tw::red_400(), "icons/solar-close-circle-bold-duotone.svg", status_word(&post.status).to_string())),
                crate::rest::types::forum::ItemPostStatus::Archived => extra.push(badge("forum-status-badge", tw::amber_400(), "icons/solar-archive-bold-duotone.svg", status_word(&post.status).to_string())),
                _ => {}
            }
            // archive is independent of the status
            if post.is_archived && post.status != crate::rest::types::forum::ItemPostStatus::Archived {
                extra.push(badge("forum-archived-badge", tw::amber_400(), "icons/solar-archive-bold-duotone.svg", crate::i18n::tr("forum.status.archived").to_string()));
            }
            extra.push(subscribe.into_any_element());
            self.channel_chat_header_with("#", post.title.clone(), None, extra, cx)
        } else {
            side_header.into_any_element()
        };

        // The thread chat body, drawn from the open channel's messages (already pointed at the
        // thread channel by `open_forum_post`). Same scroll-anchored pagination path as a text
        // channel; the welcome block uses the post title.
        let meta = crate::chat::messages::ChatMeta {
            first_unread: self.open_scope().and_then(|(_, channel)| self.stores.new_message_markers.get(&channel).cloned()),
            welcome_name: post.title.clone(),
            welcome_topic: None,
            welcome_avatar: None,
            is_dm: false,
            is_group: false,
            is_forum: true,
            has_more: self.server.as_ref().is_some_and(|state| state.pagination.has_more),
            loading_older: self.server.as_ref().is_some_and(|state| state.pagination.loading_older),
        };
        let own = self.data().map(|data| data.me.id.to_string());
        let pending = self.open_scope().map(|(_, channel)| channel);
        let pending = pending.as_ref().and_then(|channel| self.message_ui.pending_messages.get(channel));
        let (list_state, items, error, wants_older) = match self.server.as_mut() {
            Some(state) => {
                let list_state = state.messages_list.clone();
                match &state.messages {
                    Fetch::Ready(rows) => {
                        let items = rows.chat_rows(&meta, pending.map_or(&[][..], Vec::as_slice));
                        Self::sync_chat_list(&items, own.as_deref(), &mut state.pagination, &list_state);
                        let wants = Self::near_top_wants_older(&state.pagination, &list_state);
                        (list_state, Some(items), None, wants)
                    }
                    Fetch::Failed(error) => (list_state, None, Some(error.clone()), false),
                    Fetch::Loading => (list_state, None, None, false),
                }
            }
            None => return div().into_any_element(),
        };
        if wants_older {
            self.load_older_messages(cx);
        }
        let placeholder = crate::i18n::format("chat.placeholderChannel", &[("name", &post.title)]);
        self.composer
            .update(cx, |input, cx| input.set_placeholder(placeholder, cx));
        let body = self.chat_body(items, meta, error, list_state, cx);
        // Full page: same floating card as a text channel (m-3 rounded-lg border bg-surface-raised).
        // The side panel already sits inside its own card, so it keeps the bare body.
        let body = if expanded {
            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .m(px(12.0))
                .flex()
                .flex_col()
                .overflow_hidden()
                .rounded(px(8.0))
                .border_1()
                .border_color(Theme::border_subtle())
                .bg(Theme::surface_raised())
                .child(body)
                .into_any_element()
        } else {
            body
        };
        let search = self.search_visible().then(|| self.search_panel(cx));
        // (the member list is added around the whole page by `forum_with_members`)

        div()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .flex()
            .flex_col()
            .bg(Theme::surface_base())
            .child(header)
            .child(
                div().flex_1().min_h_0().min_w_0().flex()
                    .child(div().flex_1().min_w_0().min_h_0().flex().flex_col().overflow_hidden().child(body))
                    .children(search),
            )
            .into_any_element()
    }

    /// The vote pill (React `ForumVotePill`): a rounded pill with an up-arrow, the score, and (when
    /// downvotes are allowed) a down-arrow. `vertical` stacks them (as the React `vertical` prop,
    /// used in the detail header). Each arrow toggles the vote; the active direction is tinted.
    fn forum_vote_pill(&self, post: &ForumPost, allow_down: bool, vertical: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = post.id.clone();
        let score = post.score;
        let user_vote = post.user_vote.unwrap_or(0);
        // React `canVote`: SEND_MESSAGES_IN_THREADS in the forum channel; without it the pill is
        // dimmed and inert.
        let can_vote = self.message_channel_permission(SEND_MESSAGES_IN_THREADS)
            && self.server.as_ref().and_then(|state| state.forum.as_ref())
                .is_some_and(|forum| !forum.pending_votes.contains(&id));

        let up_active = user_vote == 1;
        let up_id = id.clone();
        let up = div()
            .id(ElementId::Name(s(format!("vote-up-{id}"))))
            .size(px(24.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .when(can_vote, |b| b.cursor_pointer())
            .when(up_active, |b| b.bg(alpha(tw::green_400(), 0.1)))
            .text_color(if up_active { tw::green_400() } else { Theme::text_muted() })
            .hover(|style| style.bg(alpha(tw::green_400(), 0.1)).text_color(tw::green_400()))
            .child(icon("icons/lucide-chevron-up.svg", 16.0, if up_active { tw::green_400() } else { Theme::text_muted() }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| this.forum_vote(up_id.clone(), 1, cx)));

        let score_color = if score > 0 {
            tw::green_400()
        } else if score < 0 {
            tw::red_400()
        } else {
            Theme::text_secondary()
        };
        let score_label = div()
            .min_w(px(18.0))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(12.0))
            .font(crate::theme::tabular(crate::theme::inter(FontWeight::BOLD)))
            .text_color(score_color)
            .child(s(score.to_string()));

        let mut pill = div()
            .flex()
            .when(vertical, |b| b.flex_col())
            .items_center()
            .gap(px(2.0))
            .rounded_full()
            .bg(alpha(Theme::surface_inset(), 0.6))
            .border_1()
            .border_color(alpha(tw::white(), 0.06))
            .when(!can_vote, |b| b.opacity(0.6))
            .flex_none();
        pill = if vertical {
            pill.py(px(2.0)).w(px(28.0))
        } else {
            pill.px(px(2.0)).h(px(28.0))
        };
        pill = pill.child(up).child(score_label);
        if allow_down {
            let down_active = user_vote == -1;
            let down_id = id.clone();
            pill = pill.child(
                div()
                    .id(ElementId::Name(s(format!("vote-down-{id}"))))
                    .size(px(24.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .when(can_vote, |b| b.cursor_pointer())
                    .when(down_active, |b| b.bg(alpha(tw::red_400(), 0.1)))
                    .text_color(if down_active { tw::red_400() } else { Theme::text_muted() })
                    .hover(|style| style.bg(alpha(tw::red_400(), 0.1)).text_color(tw::red_400()))
                    .child(icon(
                        "icons/lucide-chevron-down.svg",
                        16.0,
                        if down_active { tw::red_400() } else { Theme::text_muted() },
                    ))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| this.forum_vote(down_id.clone(), -1, cx))),
            );
        }
        pill.into_any_element()
    }

    /// Opens the create-post dialog for the current forum channel, seeding the content from the
    /// settings `post_template`, and focuses the title field.
    fn open_forum_create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let scope = self.channel_sidebar_guild();
        if !self.guard_message_moderation(scope.as_deref(), cx) { return; }
        if !self.message_channel_permission(CREATE_THREADS) {
            return;
        }
        let Some(forum) = self.server.as_ref().and_then(|state| state.forum.as_ref()) else {
            return;
        };
        let channel = forum.channel.clone();
        let template = forum.settings.as_ref().map(|s| s.post_template.clone()).unwrap_or_default();
        let saved = self.drafts.forum_post(&channel).cloned();
        let state = ForumCreateState::new(channel, template, saved, cx);
        state.title.read(cx).focus(window);
        self.forum_create = Some(state);
        cx.notify();
    }

    fn save_forum_post_draft(&mut self, cx: &mut Context<Self>) {
        let Some(state) = &self.forum_create else { return };
        let draft = (!state.title_text.trim().is_empty() || state.content_text != state.template).then(|| crate::drafts::ForumDraft {
            title: state.title_text.clone(),
            content: state.content_text.clone(),
        });
        self.drafts.set_forum_post(&state.channel, draft);
        self.queue_draft_save(cx);
    }

    pub(crate) fn close_forum_create(&mut self, cx: &mut Context<Self>) {
        if self.forum_create.as_ref().is_some_and(|state| state.submitting) {
            return;
        }
        if let Some(state) = self.forum_create.take() {
            self.close_append_emoji_picker(&state.title, &state.content, cx);
            cx.notify();
        }
    }

    /// React `isValid`: title within [min_title, max_title], content within [max(1,min_content),
    /// 2000], and a tag chosen when `require_tag`.
    fn forum_create_valid(&self) -> bool {
        let Some(state) = self.forum_create.as_ref() else { return false };
        let settings = self.server.as_ref().and_then(|st| st.forum.as_ref()).and_then(|f| f.settings.as_ref());
        let min_title = settings.map(|s| s.min_title_length).unwrap_or(5).max(0) as usize;
        let max_title = settings.map(|s| s.max_title_length).filter(|v| *v > 0).unwrap_or(100) as usize;
        let min_content = settings.map(|s| s.min_content_length).unwrap_or(0).max(0) as usize;
        let require_tag = settings.map(|s| s.require_tag).unwrap_or(false);

        let title_len = state.title_text.trim().chars().count();
        let title_total = state.title_text.chars().count();
        let content_trim = state.content_text.trim().chars().count();
        let content_total = state.content_text.chars().count();
        if title_len < min_title || title_total > max_title {
            return false;
        }
        if content_trim < min_content.max(1) || content_total > 2000 {
            return false;
        }
        if require_tag && state.selected_tags.is_empty() {
            return false;
        }
        true
    }

    fn forum_create_toggle_tag(&mut self, tag_id: String, cx: &mut Context<Self>) {
        if let Some(state) = self.forum_create.as_mut() {
            if let Some(pos) = state.selected_tags.iter().position(|t| *t == tag_id) {
                state.selected_tags.remove(pos);
            } else if state.selected_tags.len() < 5 {
                state.selected_tags.push(tag_id);
            }
            cx.notify();
        }
    }

    fn forum_create_pick_files(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.forum_create.as_ref().filter(|state| !state.submitting) else {
            return;
        };
        if !self.message_channel_permission(1 << 15) {
            return;
        }
        let draft = state.title.clone();
        let generation = self.realtime.generation;
        let paths = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(crate::i18n::tr("chat.upload.file").into()),
            filters: Vec::new(),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation || !this.message_channel_permission(1 << 15) {
                    return;
                }
                let Some(state) = this.forum_create.as_mut()
                    .filter(|state| state.title == draft && !state.submitting)
                else { return };
                state.attachments.extend(paths);
                cx.notify();
            });
        }).detach();
    }

    /// Sends the post and its attachments using the same direct/multipart choice as React.
    fn forum_create_submit(&mut self, cx: &mut Context<Self>) {
        let scope = self.channel_sidebar_guild();
        if !self.guard_message_moderation(scope.as_deref(), cx) { return; }
        if !self.message_channel_permission(CREATE_THREADS) || !self.forum_create_valid() {
            return;
        }
        let Some(state) = self.forum_create.as_ref() else { return };
        if state.submitting {
            return;
        }
        let Some((session, guild)) = self.forum_ids() else { return };
        let channel = state.channel.clone();
        let title = state.title_text.trim().to_owned();
        let content = state.content_text.trim().to_owned();
        let tag_ids = (!state.selected_tags.is_empty()).then(|| state.selected_tags.clone());
        let attachments = state.attachments.clone();
        if !attachments.is_empty() && !self.message_channel_permission(1 << 15) {
            return;
        }
        let draft = state.title.clone();
        let generation = self.realtime.generation;
        let max_attachment_bytes = if self.has_nexus() {
            500
        } else {
            match self.stores.guild_fuel.get(&guild).and_then(|fuel| fuel["boost_tier"].as_u64()) {
                Some(2) => 50,
                Some(3) => 100,
                _ => 25,
            }
        } * 1024 * 1024;

        if let Some(state) = self.forum_create.as_mut() {
            state.submitting = true;
        }
        cx.notify();

        let mut payload = CreateForumPostPayload {
            title,
            content: (!content.is_empty()).then_some(content),
            tag_ids,
            is_private: None,
            files: None,
        };
        let channel_reload = channel.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            use crate::rest::direct_uploads::{UploadCoordinator, UploadFile, UploadKind};
            let mut remaining = max_attachment_bytes;
            let mut files = Vec::with_capacity(attachments.len());
            for path in attachments {
                let meta = path.metadata().map_err(|error| crate::app_api::ApiError::local(error.to_string()))?;
                if !meta.is_file() || meta.len() > remaining {
                    return Err(crate::app_api::ApiError::local(crate::i18n::tr("forum.attachmentLimit")));
                }
                let file = crate::chat::composer::read_attachment(&path, None)?;
                remaining = remaining.checked_sub(file.bytes.len() as u64)
                    .ok_or_else(|| crate::app_api::ApiError::local(crate::i18n::tr("forum.attachmentLimit")))?;
                files.push(UploadFile::new(file));
            }
            let coordinator = UploadCoordinator::new(api.clone());
            let direct = match coordinator.prepare(&channel, &files, UploadKind::Forum, std::sync::Arc::new(|_| {})) {
                Ok(direct) => direct,
                Err(error) => {
                    for file in &files { let _ = coordinator.cancel(file); }
                    return Err(error);
                }
            };
            if direct.is_none() && !files.is_empty() {
                payload.files = Some(files.iter().map(|file| file.upload().clone()).collect());
            }
            let result = crate::rest::forum::create_forum_post_with_uploads(
                &api, &guild, &channel, &payload, direct.as_ref().map(|direct| &direct.batch),
            );
            if let Some(direct) = direct {
                if result.is_ok() {
                    coordinator.consumed(direct, &|_| {});
                } else {
                    for file in &files {
                        let _ = coordinator.cancel(file);
                    }
                }
            }
            result
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation
                    || !this.forum_create.as_ref().is_some_and(|state| state.title == draft)
                {
                    return;
                }
                match result {
                    Ok(post) => {
                        this.drafts.set_forum_post(&channel_reload, None);
                        this.queue_draft_save(cx);
                        if let Some(state) = this.forum_create.as_mut() {
                            state.submitting = false;
                        }
                        this.close_forum_create(cx);
                        if this.server.as_ref().and_then(|state| state.forum.as_ref()).is_some_and(|forum| forum.channel == channel_reload) {
                            this.forum_unread_register_posts(std::slice::from_ref(&post));
                            this.open_forum_post(post, cx);
                            this.forum_refetch(cx);
                        }
                    }
                    Err(error) => {
                        if let Some(state) = this.forum_create.as_mut() {
                            state.submitting = false;
                        }
                        this.toast(crate::auth::ToastKind::Error, &error.message, "", cx);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    /// The create-post dialog overlay (React `ForumCreatePost`): `None` when closed. A plain 560px
    /// dialog with a title field, a content field, an optional tag picker row and a publish button.
    pub(crate) fn forum_create_layer(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let guidelines = self.server.as_ref().and_then(|state| state.forum.as_ref())
            .and_then(|forum| forum.settings.as_ref()).map(|settings| settings.guidelines.clone())
            .filter(|text| !text.trim().is_empty());
        if let Some(text) = guidelines.as_ref().filter(|_| self.forum_create.as_ref().is_some_and(|state| state.guidelines_open)) {
            let home = cx.entity();
            let text = crate::chat::text::pre_line(
                self, cx, "forum-guidelines", &text.replace("\r\n", "\n"),
                crate::chat::text::Style { size: 13.0, ..crate::chat::text::Style::body() }, 22.0,
            );
            return Some(Dialog::new("forum-create-guidelines")
                .max_width(448.0).corner_radius(16.0).dismiss_on_click()
                .on_dismiss(move |_, cx| home.update(cx, |this, cx| {
                    if let Some(state) = this.forum_create.as_mut() {
                        state.guidelines_open = false;
                        cx.notify();
                    }
                }))
                .child(div().px(px(20.0)).pt(px(20.0)).pb(px(16.0)).flex().items_center().gap(px(12.0))
                    .child(div().size(px(36.0)).rounded_full().bg(alpha(Theme::accent_primary(), 0.1))
                        .flex().items_center().justify_center().child(icon("icons/solar-book-bold-duotone.svg", 18.0, Theme::accent_primary())))
                    .child(div().flex().flex_col().gap(px(3.0))
                        .child(dialog_title(crate::i18n::tr("forum.guidelines"), 16.0))
                        .child(dialog_description(crate::i18n::tr("forum.guidelinesDialogDesc"), 12.0))))
                .child(div().id("forum-guidelines-text").px(px(20.0)).pb(px(20.0)).max_h(px(360.0))
                    .overflow_y_scroll().text_size(px(13.0)).line_height(px(22.0)).text_color(Theme::text_secondary())
                    .child(text))
                .into_any_element());
        }
        let state = self.forum_create.as_mut()?;
        if state.emoji_focus.is_empty() {
            state.emoji_focus = [(&state.title, true), (&state.content, false)]
                .into_iter()
                .map(|(input, in_title)| {
                    let handle = gpui::Focusable::focus_handle(input.read(cx), cx);
                    let input = input.clone();
                    cx.on_focus(&handle, window, move |this, _, _| {
                        if let Some(state) = this.forum_create.as_mut() {
                            if (in_title && state.title == input) || (!in_title && state.content == input) {
                                state.emoji_in_title = in_title;
                            }
                        }
                    })
                })
                .collect();
        }
        let mut attachment_row = div().id("forum-create-attachments").px(px(16.0)).pb(px(8.0))
            .flex().items_center().overflow_x_scroll().gap(px(8.0));
        for (index, path) in state.attachments.iter().enumerate() {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let is_image = path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| {
                matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp")
            });
            let preview = if is_image {
                gpui::img(path.clone()).size(px(64.0)).object_fit(gpui::ObjectFit::Cover).into_any_element()
            } else {
                icon("icons/solar-file-bold-duotone.svg", 24.0, Theme::text_muted()).into_any_element()
            };
            attachment_row = attachment_row.child(
                div().relative().size(px(64.0)).flex_none().rounded(px(8.0)).overflow_hidden()
                    .border_1().border_color(Theme::border_default()).bg(alpha(Theme::surface_inset(), 0.5))
                    .flex().items_center().justify_center()
                    .child(preview)
                    .child(div().absolute().bottom_0().left_0().right_0().truncate().px(px(4.0)).py(px(2.0))
                        .text_color(Theme::text_muted()).bg(alpha(Theme::surface_overlay(), 0.9)).text_size(px(9.0)).child(s(name)))
                    .when(!state.submitting, |card| card.child(
                        div().id(ElementId::Name(s(format!("forum-file-remove-{index}"))))
                        .absolute().top(px(2.0)).right(px(2.0)).size(px(16.0)).rounded_full()
                        .flex().items_center().justify_center().bg(alpha(Theme::surface_overlay(), 0.9)).cursor_pointer()
                        .child(icon("icons/lucide-x.svg", 12.0, Theme::text_secondary()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(state) = this.forum_create.as_mut().filter(|state| !state.submitting) {
                                if index < state.attachments.len() {
                                    state.attachments.remove(index);
                                    cx.notify();
                                }
                            }
                        })))),
            );
        }
        let this = cx.entity();
        let submitting = self.forum_create.as_ref().is_some_and(|s| s.submitting);
        let valid = self.forum_create_valid();
        let title_input = self.forum_create.as_ref().map(|s| s.title.clone());
        let content_input = self.forum_create.as_ref().map(|s| s.content.clone());

        let content_length = self.forum_create.as_ref().map(|draft| draft.content_text.chars().count()).unwrap_or_default();

        // Title field.
        let focus_title = title_input.clone();
        let title_field = div().pl(px(16.0)).pr(px(52.0)).pt(px(16.0)).child(
            div()
                .id("forum-create-title")
                .w_full()
                .flex()
                .items_center()
                .when_some(focus_title, |d, input| {
                    d.on_mouse_down(MouseButton::Left, move |_, window, cx| input.read(cx).focus(window))
                })
                .children(title_input.map(|input| {
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(18.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .child(input)
                })),
        );

        // Give the multiline input a fixed viewport so long drafts scroll within the field.
        let focus_content = content_input.clone();
        let content_field = div().px(px(16.0)).py(px(12.0)).child(
            div()
                .id("forum-create-content")
                .w_full()
                .h(px(120.0))
                .flex()
                .when_some(focus_content, |d, input| {
                    d.on_mouse_down(MouseButton::Left, move |_, window, cx| input.read(cx).focus(window))
                })
                .children(content_input.map(|input| {
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(13.0))
                        .text_color(Theme::text_secondary())
                        .child(input)
                })),
        );

        let (tag_button, tag_panel) = self.forum_tag_picker(false, cx);
        let footer = div()
            .flex()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(12.0))
            .border_t_1()
            .border_color(Theme::border_subtle())
            .items_center()
            .child(self.forum_emoji_button(false, submitting, cx))
            .when(self.message_channel_permission(1 << 15), |footer| footer.child(
                div()
                    .id("forum-create-attach")
                    .size(px(32.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(alpha(Theme::surface_inset(), 0.5))
                    .border_1()
                    .border_color(alpha(tw::white(), 0.06))
                    .when(submitting, |d| d.opacity(0.5))
                    .when(!submitting, |d| d.cursor_pointer().hover(|s| s.bg(alpha(Theme::surface_inset(), 0.6))))
                    .child(icon("icons/solar-paperclip-bold-duotone.svg", 16.0, Theme::text_muted()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !submitting {
                            this.forum_create_pick_files(cx)
                        }
                    })),
            ))
            .children(tag_button)
            .child(div().flex_1())
            .when(guidelines.is_some(), |footer| footer.child(
                div().id("forum-guidelines-open").size(px(32.0)).flex_none().rounded_full()
                    .flex().items_center().justify_center().cursor_pointer()
                    .bg(alpha(Theme::surface_inset(), 0.5)).border_1().border_color(alpha(tw::white(), 0.06))
                    .hover(|button| button.bg(alpha(Theme::surface_inset(), 0.8)))
                    .child(icon("icons/solar-book-bold-duotone.svg", 14.0, Theme::text_muted()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(state) = this.forum_create.as_mut() {
                            state.guidelines_open = true;
                            cx.notify();
                        }
                    })),
            ))
            .child(div().w(px(96.0)).flex().child(
                DialogButton::new("forum-create-publish", crate::i18n::tr("forum.publish"))
                    .compact(32.0, 13.0)
                    .primary()
                    .disabled(!valid)
                    .busy(submitting)
                    .on_click(cx.listener(|this, _, _, cx| this.forum_create_submit(cx))),
            ));

        let dismiss = this.clone();
        Some(
            Dialog::new("forum-create")
                .max_width(448.0)
                .corner_radius(16.0)
                .dismiss_on_click()
                .on_dismiss(move |_, cx| {
                    dismiss.update(cx, |view, cx| view.close_forum_create(cx));
                })
                .child(title_field)
                .child(content_field)
                .when(content_length > 1600, |dialog| dialog.child(
                    div().px(px(16.0)).pb(px(8.0)).text_right().text_size(px(11.0))
                        .text_color(if content_length > 1800 { tw::amber_400() } else { Theme::text_muted() })
                        .child(format!("{content_length}/2000")),
                ))
                .child(attachment_row)
                .child(footer)
                .when_some(tag_panel, |dialog, panel| dialog.foreground(panel))
                .into_any_element(),
        )
    }

    fn forum_tag_picker(&self, edit: bool, cx: &mut Context<Self>) -> (Option<AnyElement>, Option<AnyElement>) {
        let Some(forum) = self.server.as_ref().and_then(|state| state.forum.as_ref()).filter(|forum| !forum.tags.is_empty()) else {
            return (None, None);
        };
        let state = if edit {
            self.forum_edit.as_ref().map(|draft| (&draft.tag_picker, &draft.selected_tags, draft.submitting))
        } else {
            self.forum_create.as_ref().map(|draft| (&draft.tag_picker, &draft.selected_tags, draft.submitting))
        };
        let Some((picker, selected, busy)) = state else { return (None, None) };
        let required = forum.settings.as_ref().is_some_and(|settings| settings.require_tag);
        let caption = if selected.is_empty() {
            crate::i18n::tr(if required { "forum.tags.required" } else { "forum.tags.selectTags" }).to_owned()
        } else {
            format!("{} ({})", crate::i18n::tr("forum.tags.title"), selected.len())
        };
        let color = if !selected.is_empty() { Theme::accent_primary_text() }
            else if required { Theme::danger() } else { Theme::text_secondary() };
        let anchor_id = if edit { "forum-edit-tags" } else { "forum-create-tags" };
        let button = div().id(anchor_id).relative().h(px(32.0)).px(px(12.0)).flex_none()
            .flex().items_center().gap(px(6.0)).rounded_full().border_1().border_color(alpha(color, 0.22))
            .bg(alpha(color, 0.08)).text_color(color).text_size(px(12.0))
            .child(icon("icons/solar-tag-bold-duotone.svg", 14.0, color)).child(caption)
            .child(crate::ui::anchor::surface_probe(anchor_id))
            .when(!busy, |button| button.cursor_pointer().on_click(cx.listener(move |this, _, window, cx| {
                let picker = if edit { this.forum_edit.as_mut().map(|draft| &mut draft.tag_picker) }
                    else { this.forum_create.as_mut().map(|draft| &mut draft.tag_picker) };
                if let Some(picker) = picker {
                    picker.open = !picker.open;
                    if picker.open {
                        picker.search.update(cx, |input, cx| input.set_text("", cx));
                        picker.search.read(cx).focus(window);
                    }
                    cx.notify();
                }
            }))).into_any_element();
        if !picker.open {
            return (Some(button), None);
        }
        let query = picker.search.read(cx).text().trim().to_lowercase();
        let mut rows = div().id("forum-tag-picker-results").max_h(px(180.0)).overflow_y_scroll().flex().flex_col().gap(px(2.0));
        let mut found = false;
        for tag in forum.tags.iter().filter(|tag| tag.name.to_lowercase().contains(&query)) {
            found = true;
            let checked = selected.contains(&tag.id);
            let disabled = busy || (!checked && selected.len() >= 5);
            let id = tag.id.clone();
            rows = rows.child(div().id(ElementId::Name(s(format!("forum-picker-tag-{id}"))))
                .flex().items_center().justify_between().min_h(px(28.0)).px(px(6.0)).rounded(px(6.0))
                .child(tag_chip(&tag.name, &tag.color, &tag.emoji, checked))
                .when(checked, |row| row.child(icon("icons/lucide-check.svg", 14.0, Theme::accent_primary_text())))
                .when(disabled, |row| row.opacity(0.45))
                .when(!disabled, |row| row.cursor_pointer().hover(|row| row.bg(Theme::surface_inset()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if edit { this.forum_edit_toggle_tag(id.clone(), cx); }
                        else { this.forum_create_toggle_tag(id.clone(), cx); }
                    }))));
        }
        if !found {
            rows = rows.child(center_note(crate::i18n::tr("common.noResults")));
        }
        let Some(anchor) = crate::ui::anchor::bounds(anchor_id) else { return (Some(button), None); };
        let panel = div().id("forum-tag-picker-panel").p(px(8.0)).flex().flex_col().gap(px(6.0))
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(div().h(px(32.0)).px(px(8.0)).rounded(px(6.0)).bg(Theme::surface_inset())
                .flex().items_center().gap(px(6.0)).child(icon("icons/solar-magnifer-bold.svg", 14.0, Theme::text_muted()))
                .child(div().flex_1().min_w_0().child(picker.search.clone())))
            .child(div().flex().justify_between().px(px(6.0)).text_size(px(11.0)).text_color(Theme::text_muted())
                .child(crate::i18n::tr("forum.tags.selectTags")).child(format!("{}/5", selected.len())))
            .child(rows);
        let home = cx.entity();
        let popover = crate::ui::popover(point(anchor.left(), anchor.bottom() + px(8.0))).width(px(208.0)).defer(false)
            .on_dismiss(move |window, cx| {
                if crate::ui::anchor::bounds(anchor_id).is_some_and(|bounds| bounds.contains(&window.mouse_position())) { return; }
                home.update(cx, |this, cx| {
                    let picker = if edit { this.forum_edit.as_mut().map(|draft| &mut draft.tag_picker) }
                        else { this.forum_create.as_mut().map(|draft| &mut draft.tag_picker) };
                    if let Some(picker) = picker {
                        picker.open = false;
                        cx.notify();
                    }
                });
            }).child(panel).into_any_element();
        (Some(button), Some(popover))
    }

    fn forum_emoji_button(&self, edit: bool, busy: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let key = if edit { "forum-edit-emoji" } else { "forum-create-emoji" };
        let inputs = if edit {
            self.forum_edit.as_ref().map(|state| (state.title.clone(), state.content.clone()))
        } else {
            self.forum_create.as_ref().map(|state| (state.title.clone(), state.content.clone()))
        };
        div().relative()
            .child(crate::ui::anchor::probe(key))
            // React: `h-8 rounded-full bg-surface-inset/50 border border-white/[0.06]` pill holding
            // a `w-8 h-8` button with `solar:emoji-funny-circle-bold` (`size-4`, `text-text-muted`)
            .child(div()
                .id(key)
                .h(px(32.0))
                .w(px(32.0))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .rounded_full()
                .bg(alpha(Theme::surface_inset(), 0.5))
                .border_1()
                .border_color(alpha(tw::white(), 0.06))
                .when(busy, |d| d.opacity(0.5))
                .when(!busy, |d| d.cursor_pointer().hover(|s| s.bg(alpha(Theme::surface_inset(), 0.6))))
                .child(icon("icons/solar-emoji-funny-circle-bold.svg", 16.0, Theme::text_muted()))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if busy {
                        return;
                    }
                    let Some((title, content)) = &inputs else { return };
                    let in_title = if edit {
                        this.forum_edit.as_ref().filter(|state| state.title == *title).map(|state| state.emoji_in_title)
                    } else {
                        this.forum_create.as_ref().filter(|state| state.title == *title).map(|state| state.emoji_in_title)
                    };
                    let Some(in_title) = in_title else { return };
                    let input = if in_title { title } else { content };
                    let anchor = crate::ui::anchor::bounds(key)
                        .unwrap_or_else(|| gpui::Bounds::new(window.mouse_position(), gpui::size(px(0.0), px(0.0))));
                    this.open_append_emoji_picker(input.clone(), anchor, cx);
                })))
    }

    /// Opens the card context menu or the thread header's moderation menu.
    pub fn show_forum_post_menu(
        &mut self,
        post_id: String,
        detail: bool,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(post) = self.forum_find_post(&post_id) else { return };
        let (moderator, can_edit) = self.forum_post_rights(&post);
        let mut entries = Self::forum_post_menu_entries(&post, moderator, can_edit);
        // `forum.openFullPage`: only the open post, while it sits in the side panel
        let in_panel = self.server.as_ref().and_then(|state| state.forum.as_ref()).is_some_and(|forum| !forum.expanded && forum.post.as_ref().is_some_and(|open| open.id == post_id));
        if detail && in_panel {
            let at = entries.len().min(1);
            entries.insert(at, MenuEntry::item("full-page", crate::i18n::tr("forum.openFullPage")).icon("icons/solar-maximize-square-linear.svg"));
        }
        // React `ForumPostCard`: "Copy post ID" at the end of the menu, developer mode only
        if !detail && self.message_developer_mode() {
            entries.push(MenuEntry::separator());
            entries.push(
                MenuEntry::item("copy-id", crate::i18n::tr("forum.copyPostId")).icon("icons/solar-copy-bold-duotone.svg"),
            );
        }
        self.show_menu(Owner::ForumPost(post_id, detail), entries, Vec::<Quick>::new(), at, window, cx);
    }

    /// Refetches the post list with the current sort / status / tags / query (React
    /// `fetchPosts`, which reads the channel state after the setters ran).
    fn forum_refetch(&mut self, cx: &mut Context<Self>) {
        self.forum_fetch_page(false, cx);
    }

    pub(crate) fn forum_live_event(&mut self, kind: &str, data: &serde_json::Value, cx: &mut Context<Self>) -> bool {
        let kind = kind.strip_prefix("forum_post_").or_else(|| kind.strip_prefix("forum.post.")).unwrap_or(kind);
        if !matches!(kind, "created" | "deleted" | "updated" | "reply_count" | "voted" | "forum_settings_updated" | "forum_tags_updated") {
            return false;
        }
        let Some(channel) = crate::wire::id(&data["channel_id"]) else { return false };
        let Some(forum) = self.server.as_ref().and_then(|state| state.forum.as_ref()).filter(|forum| forum.channel == channel) else {
            return false;
        };
        if matches!(kind, "forum_settings_updated" | "forum_tags_updated") {
            self.load_forum(channel, cx);
            return true;
        }
        let Some(id) = crate::wire::id(&data["post_id"]).or_else(|| crate::wire::id(&data["id"])) else { return false };
        let current = self.forum_find_post(&id);
        let own_vote = kind == "voted" && current.is_some() && !forum.pending_votes.contains(&id)
            && self.data().is_some_and(|home| crate::wire::id(&data["user_id"]).and_then(|id| id.parse().ok()) == Some(home.me.id));
        let refresh = kind == "created" || !forum.query.is_empty()
            || (kind == "updated" && current.is_none());
        let close = kind == "deleted" && forum.post.as_ref().is_some_and(|post| post.id == id);
        if close {
            self.close_forum_post(cx);
        }
        if let Some(mut post) = current.filter(|_| matches!(kind, "updated" | "reply_count" | "voted")) {
            apply_forum_event_patch(&mut post, kind, data);
            self.forum_mutate_post(&id, |current| *current = post.clone());
            self.forum_unread_register_posts(&[post]);
        }
        let Some(forum) = self.server.as_mut().and_then(|state| state.forum.as_mut()) else { return true };
        if kind == "deleted" && forum.deleting.as_ref().is_some_and(|(target, _)| target == &id) {
            forum.deleting = None;
        }
        if let Fetch::Ready(rows) = &mut forum.posts {
            if kind == "deleted" {
                rows.retain(|post| post.id != id);
            } else if matches!(kind, "updated" | "reply_count" | "voted") {
                rows.retain(|post| {
                    use crate::rest::types::forum::ItemPostStatus::Archived;
                    let archived = post.is_archived || post.status == Archived;
                    let status_ok = match &forum.status {
                        Some(Archived) => archived,
                        Some(status) => !archived && &post.status == status,
                        None => !archived,
                    };
                    status_ok && (forum.tag_ids.is_empty() || post.tags.iter().any(|tag| forum.tag_ids.contains(&tag.id)))
                });
                if forum.query.is_empty() {
                    sort_forum_rows(rows, &forum.sort);
                }
            }
        }
        if refresh {
            let instance = forum.search.clone();
            forum.live_refresh = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_millis(250)).await;
                let _ = this.update(cx, |this, cx| {
                    if this.server.as_ref().and_then(|state| state.forum.as_ref()).is_some_and(|forum| forum.search == instance) {
                        this.forum_refetch(cx);
                    }
                });
            }));
        }
        if own_vote {
            let instance = forum.search.clone();
            let Some((_, guild)) = self.forum_ids() else { return true };
            let post_id = id.clone();
            self.run_in_background(
                move |api| crate::rest::forum::get_forum_post(&api, &guild, &channel, &post_id),
                move |this, result, cx| {
                    let Ok(post) = result else { return };
                    if this.server.as_ref().and_then(|state| state.forum.as_ref()).is_some_and(|forum| {
                        forum.search == instance && !forum.pending_votes.contains(&id)
                    }) {
                        this.forum_mutate_post(&id, |current| current.user_vote = post.user_vote);
                        cx.notify();
                    }
                },
                cx,
            );
        }
        true
    }

    fn forum_fetch_page(&mut self, append: bool, cx: &mut Context<Self>) {
        let Some((session, guild)) = self.forum_ids() else { return };
        let Some(forum) = self.server.as_mut().and_then(|state| state.forum.as_mut()) else { return };
        if append && (!forum.has_more || forum.fetching || forum.page == 0) {
            return;
        }
        if !append {
            forum.fetch_epoch = forum.fetch_epoch.wrapping_add(1);
            forum.has_more = false;
        }
        forum.fetching = true;
        forum.page_error = false;
        let page = if append { forum.page + 1 } else { 1 };
        let (epoch, channel, instance) = (forum.fetch_epoch, forum.channel.clone(), forum.search.clone());
        let params = crate::rest::types::forum::ForumPostsParams {
            page: Some(page),
            limit: Some(20),
            sort: Some(forum.sort.clone()),
            status: forum.status.clone(),
            tag_ids: (!forum.tag_ids.is_empty()).then(|| forum.tag_ids.join(",")),
            filter_mode: Some(crate::rest::types::forum::ItemFilterMode::Or),
            q: (!forum.query.is_empty()).then(|| forum.query.clone()),
            ..Default::default()
        };
        let generation = self.realtime.generation;
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::forum::get_forum_posts(&api, &guild, &channel, Some(&params))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation {
                    return;
                }
                let Some(forum) = this
                    .server
                    .as_mut()
                    .and_then(|state| state.forum.as_mut())
                    .filter(|forum| forum.search == instance && forum.fetch_epoch == epoch)
                else {
                    return;
                };
                forum.fetching = false;
                match result {
                    Ok(response) => {
                        forum.page = page;
                        forum.has_more = response.has_more && !response.posts.is_empty();
                        let registered = response.posts.clone();
                        if append {
                            if let Fetch::Ready(rows) = &mut forum.posts {
                                append_forum_page(rows, response.posts);
                            }
                        } else {
                            forum.posts = Fetch::Ready(response.posts);
                        }
                        this.forum_unread_register_posts(&registered);
                    }
                    Err(error) if !append => forum.posts = Fetch::Failed(error.message),
                    Err(_) => forum.page_error = true,
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// React `handleSearchChange`: the query is applied 500 ms after the last keystroke.
    fn forum_query_edited(&mut self, query: String, cx: &mut Context<Self>) {
        let Some(forum) = self.server.as_mut().and_then(|state| state.forum.as_mut()) else { return };
        if forum.query == query {
            return;
        }
        forum.query = query.clone();
        forum.fetch_epoch = forum.fetch_epoch.wrapping_add(1);
        forum.has_more = false;
        let (epoch, instance) = (forum.fetch_epoch, forum.search.clone());
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(500)).await;
            let _ = this.update(cx, |this, cx| {
                if this
                    .server
                    .as_ref()
                    .and_then(|state| state.forum.as_ref())
                    .is_some_and(|forum| forum.search == instance && forum.fetch_epoch == epoch && forum.query == query)
                {
                    this.forum_refetch(cx);
                }
            });
        })
        .detach();
    }

    fn forum_toggle_tag(&mut self, tag_id: String, cx: &mut Context<Self>) {
        let Some(forum) = self.server.as_mut().and_then(|state| state.forum.as_mut()) else { return };
        match forum.tag_ids.iter().position(|id| *id == tag_id) {
            Some(position) => {
                forum.tag_ids.remove(position);
            }
            None => forum.tag_ids.push(tag_id),
        }
        crate::forum_prefs::save(&forum.channel, serde_json::json!({ "tag_ids": forum.tag_ids }));
        self.forum_refetch(cx);
    }

    fn forum_filter_popover(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::rest::types::forum::{ItemPostStatus as Status, ItemSortOrder as Sort};
        let forum = self.server.as_ref()?.forum.as_ref()?;
        if !forum.filter_picker.open { return None; }
        let anchor = crate::ui::anchor::bounds("forum-filter-open")?;
        let search = &forum.filter_picker.search;
        let query = search.read(cx).text().trim().to_lowercase();
        let sort = [
            ("sort:latest_activity", forum_sort_key(&Sort::LatestActivity), forum.sort == Sort::LatestActivity),
            ("sort:creation_date", forum_sort_key(&Sort::CreationDate), forum.sort == Sort::CreationDate),
            ("sort:most_votes", forum_sort_key(&Sort::MostVotes), forum.sort == Sort::MostVotes),
            ("sort:most_replies", forum_sort_key(&Sort::MostReplies), forum.sort == Sort::MostReplies),
        ];
        let status = [
            ("status:all", "forum.statusDefault", forum.status.is_none()),
            ("status:open", "forum.status.open", forum.status == Some(Status::Open)),
            ("status:closed", "forum.status.closed", forum.status == Some(Status::Closed)),
            ("status:resolved", "forum.status.resolved", forum.status == Some(Status::Resolved)),
            ("status:archived", "forum.status.archived", forum.status == Some(Status::Archived)),
        ];
        let layout = [
            ("layout:list", "forum.layout.list", !forum.gallery),
            ("layout:gallery", "forum.layout.gallery", forum.gallery),
        ];
        let sections = [
            ("forum.sortLabel", sort.as_slice()), ("forum.filterByStatus", status.as_slice()),
            ("forum.layoutLabel", layout.as_slice()),
        ];
        let mut options = div().id("forum-filter-options").max_h(px(288.0)).overflow_y_scroll().p(px(8.0))
            .flex().flex_col().gap(px(8.0));
        let mut found = false;
        for (heading, group) in sections {
            let mut section = div().flex().flex_col().gap(px(2.0)).child(
                div().px(px(8.0)).py(px(4.0)).text_size(px(11.0)).font_weight(FontWeight::SEMIBOLD)
                    .text_color(Theme::text_primary()).child(crate::i18n::tr(heading)),
            );
            let mut visible = false;
            for &(action, label, selected) in group {
                let label = crate::i18n::tr(label);
                if !label.to_lowercase().contains(&query) { continue; }
                visible = true;
                section = section.child(div().id(action).debug_selector(|| action.to_owned()).px(px(8.0)).py(px(6.0)).rounded(px(6.0))
                    .flex().items_center().justify_between().cursor_pointer().text_size(px(12.0))
                    .text_color(if selected { Theme::accent_primary_text() } else { Theme::text_secondary() })
                    .when(selected, |row| row.bg(Theme::accent_subtle()))
                    .hover(|row| row.bg(Theme::interactive_hover()))
                    .child(label)
                    .when(selected, |row| row.child(icon("icons/lucide-check.svg", 14.0, Theme::accent_primary_text())))
                    .on_click(cx.listener(move |this, _, _, cx| this.forum_filter_picked(action, cx))));
            }
            if visible {
                found = true;
                options = options.child(section);
            }
        }
        if !found {
            options = options.child(center_note(crate::i18n::tr("common.noResults")));
        }
        let home = cx.entity();
        Some(crate::ui::popover(point(anchor.right(), anchor.bottom() + px(8.0)))
            .anchor(gpui::Corner::TopRight).width(px(208.0))
            .on_dismiss(move |window, cx| {
                if crate::ui::anchor::bounds("forum-filter-open").is_some_and(|bounds| bounds.contains(&window.mouse_position())) { return; }
                home.update(cx, |this, cx| this.close_forum_filter(cx));
            })
            .child(div().id("forum-filter-panel").debug_selector(|| "forum-filter-panel".to_owned()).on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" { this.close_forum_filter(cx); }
            }))
                .child(div().p(px(8.0)).border_b_1().border_color(Theme::border_subtle())
                    .child(div().id("forum-filter-input").debug_selector(|| "forum-filter-input".to_owned())
                        .h(px(32.0)).px(px(8.0)).rounded(px(6.0)).bg(Theme::surface_inset()).flex().items_center().gap(px(8.0))
                        .on_mouse_down(MouseButton::Left, {
                            let input = search.clone();
                            move |_, window, cx| input.read(cx).focus(window)
                        })
                        .child(icon("icons/solar-magnifer-bold.svg", 14.0, Theme::text_muted()))
                        .child(div().flex_1().min_w_0().child(search.clone()))))
                .child(options))
            .into_any_element())
    }

    fn close_forum_filter(&mut self, cx: &mut Context<Self>) {
        if let Some(forum) = self.server.as_mut().and_then(|state| state.forum.as_mut()) {
            forum.filter_picker.open = false;
            cx.notify();
        }
    }

    /// The posts of the open forum whose topic has unread messages or mentions, the ones with mentions first.
    fn forum_unread_topics(&self) -> Vec<(String, crate::forum_unread::Topic, u64, u64)> {
        let Some(forum) = self.server.as_ref().and_then(|state| state.forum.as_ref()) else { return Vec::new() };
        let mut topics: Vec<(String, crate::forum_unread::Topic, u64, u64)> = self
            .forum_unread
            .of_forum(&forum.channel)
            .filter_map(|(thread, topic)| {
                let read = self.unread.channel(thread);
                (read.unread > 0 || read.mentions > 0).then(|| (thread.clone(), topic.clone(), read.unread, read.mentions))
            })
            .collect();
        topics.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.1.name.cmp(&b.1.name)));
        topics
    }

    /// Topic title opens the thread; its separate badge jumps to the unread mention.
    fn forum_unread_popover(&mut self, topics: &[(String, crate::forum_unread::Topic, u64, u64)], cx: &mut Context<Self>) -> Option<AnyElement> {
        if topics.is_empty() || !self.server.as_ref()?.forum.as_ref()?.unread_open { return None; }
        let anchor = crate::ui::anchor::bounds("forum-unread-open")?;
        let mut items = div().id("forum-unread-list").p(px(6.0)).max_h(px(288.0)).overflow_y_scroll().flex().flex_col();
        for (thread, topic, _, _) in topics {
            let title = if topic.name.is_empty() { crate::i18n::tr("forum.postTitle").to_owned() } else { topic.name.clone() };
            let channel = thread.clone();
            items = items.child(div().flex().items_center().gap(px(8.0)).px(px(8.0)).rounded(px(6.0))
                .hover(|row| row.bg(Theme::interactive_hover()))
                .child(div().id(ElementId::Name(s(format!("forum-unread-{thread}")))).flex_1().min_w_0().truncate()
                    .py(px(10.0)).text_size(px(13.0)).text_color(Theme::text_primary()).cursor_pointer().child(title)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.close_forum_unread(cx);
                        this.forum_unread_picked(&channel, cx);
                    })))
                .children(self.forum_topic_badge(thread, cx)));
        }
        let home = cx.entity();
        Some(crate::ui::popover(point(anchor.left(), anchor.bottom() + px(8.0))).width(px(320.0))
            .on_dismiss(move |window, cx| {
                if crate::ui::anchor::bounds("forum-unread-open").is_some_and(|bounds| bounds.contains(&window.mouse_position())) { return; }
                home.update(cx, |this, cx| this.close_forum_unread(cx));
            }).child(items).into_any_element())
    }

    fn close_forum_unread(&mut self, cx: &mut Context<Self>) {
        if let Some(forum) = self.server.as_mut().and_then(|state| state.forum.as_mut()) {
            forum.unread_open = false;
            cx.notify();
        }
    }

    fn forum_unread_picked(&mut self, thread: &str, cx: &mut Context<Self>) {
        if let Some(topic) = self.forum_unread.get(thread).cloned() {
            self.open_message_destination(Some(topic.guild), thread.to_owned(), None, cx);
        }
    }

    pub(crate) fn forum_filter_picked(&mut self, action: &str, cx: &mut Context<Self>) {
        if let Some(tag) = action.strip_prefix("tag:") {
            self.forum_toggle_tag(tag.to_owned(), cx);
            return;
        }
        use crate::rest::types::forum::{ItemPostStatus as Status, ItemSortOrder as Sort};
        let Some(forum) = self.server.as_mut().and_then(|state| state.forum.as_mut()) else { return };
        let Some((kind, value)) = action.split_once(':') else { return };
        match (kind, value) {
            ("sort", value) => {
                forum.sort = match value {
                    "creation_date" => Sort::CreationDate,
                    "most_votes" => Sort::MostVotes,
                    "most_replies" => Sort::MostReplies,
                    _ => Sort::LatestActivity,
                };
                crate::forum_prefs::save(&forum.channel, serde_json::json!({ "sort": forum_sort_value(&forum.sort) }));
                self.forum_refetch(cx);
            }
            ("status", value) => {
                forum.status = match value {
                    "open" => Some(Status::Open),
                    "closed" => Some(Status::Closed),
                    "resolved" => Some(Status::Resolved),
                    "archived" => Some(Status::Archived),
                    _ => None,
                };
                crate::forum_prefs::save(&forum.channel, serde_json::json!({ "status": if value == "all" { "" } else { value } }));
                self.forum_refetch(cx);
            }
            ("layout", value) => {
                forum.gallery = value == "gallery";
                crate::forum_prefs::save(&forum.channel, serde_json::json!({ "layout": if forum.gallery { "gallery" } else { "list" } }));
                cx.notify();
            }
            _ => {}
        }
    }

    /// `(isModerator, canEditPost)` of React `ForumPostDetail`: MANAGE_THREADS in the channel, and
    /// editing/deleting also for the author who may reply in threads.
    fn forum_post_rights(&self, post: &ForumPost) -> (bool, bool) {
        let moderator = self.message_channel_permission(MANAGE_THREADS);
        let author = self.data().is_some_and(|data| data.me.id == post.author_id);
        (moderator, moderator || (author && self.message_channel_permission(SEND_MESSAGES_IN_THREADS)))
    }

    /// Finds a post by id in the list or the open-detail copy.
    pub(crate) fn forum_find_post(&self, id: &str) -> Option<ForumPost> {
        let forum = self.server.as_ref().and_then(|state| state.forum.as_ref())?;
        if let Fetch::Ready(rows) = &forum.posts {
            if let Some(post) = rows.iter().find(|p| p.id == id) {
                return Some(post.clone());
            }
        }
        forum.post.as_ref().filter(|p| p.id == id).cloned()
    }

    /// The moderation menu entries (React order: subscribe, edit, pin, lock, status open/closed/
    /// resolved, archive, delete). `confirm` swaps in the delete confirmation step (same in-menu
    /// pattern as the message menu).
    fn forum_post_menu_entries(post: &ForumPost, moderator: bool, can_edit: bool) -> Vec<MenuEntry> {
        let subscribe = if post.is_subscribed {
            MenuEntry::item("unsubscribe", crate::i18n::tr("forum.unsubscribe"))
                .icon("icons/solar-bell-off-bold-duotone.svg")
        } else {
            MenuEntry::item("subscribe", crate::i18n::tr("forum.subscribe"))
                .icon("icons/solar-bell-bold-duotone.svg")
        };
        let pin_label = if post.is_pinned {
            crate::i18n::tr("forum.unpin")
        } else {
            crate::i18n::tr("forum.pin")
        };
        let lock_label = if post.is_locked {
            crate::i18n::tr("forum.unlock")
        } else {
            crate::i18n::tr("forum.lock")
        };
        let archive_label = if post.is_archived {
            crate::i18n::tr("forum.unarchive")
        } else {
            crate::i18n::tr("forum.archive")
        };
        let mut entries = vec![subscribe];
        if can_edit {
            entries.push(MenuEntry::separator());
            entries.push(
                MenuEntry::item("edit", crate::i18n::tr("common.edit"))
                    .icon("icons/solar-pen-bold-duotone.svg"),
            );
        }
        if moderator {
            entries.extend([
                MenuEntry::separator(),
                MenuEntry::item("pin", pin_label).icon("icons/solar-pin-bold-duotone.svg"),
                MenuEntry::item("lock", lock_label).icon("icons/solar-lock-bold-duotone.svg"),
                MenuEntry::separator(),
                // React `ForumPostCard`: green open, red closed, blue resolved, amber archive
                MenuEntry::item("status-open", crate::i18n::tr("forum.status.open"))
                    .icon("icons/solar-check-circle-bold-duotone.svg")
                    .icon_color(tw::green_400()),
                MenuEntry::item("status-closed", crate::i18n::tr("forum.status.closed"))
                    .icon("icons/solar-close-circle-bold-duotone.svg")
                    .icon_color(tw::red_400()),
                MenuEntry::item("status-resolved", crate::i18n::tr("forum.status.resolved"))
                    .icon("icons/solar-check-circle-bold-duotone.svg")
                    .icon_color(tw::blue_400()),
                MenuEntry::separator(),
                MenuEntry::item("archive", archive_label).icon("icons/lucide-archive.svg").icon_color(tw::amber_400()),
            ]);
        }
        if can_edit {
            entries.push(MenuEntry::separator());
            entries.push(
                MenuEntry::item("delete", crate::i18n::tr("common.delete"))
                    .icon("icons/solar-trash-bin-trash-bold-duotone.svg")
                    .destructive(),
            );
        }
        entries
    }

    /// Routes a pick from a post's moderation menu to the matching REST action (React card/detail
    /// handlers). Deleting requires confirmation in the shared destructive dialog.
    pub(crate) fn forum_post_picked(
        &mut self,
        id: String,
        detail: bool,
        action: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(post) = self.forum_find_post(&id) else { return };
        let (moderator, can_edit) = self.forum_post_rights(&post);
        if (matches!(action, "pin" | "lock" | "archive" | "status-open" | "status-closed" | "status-resolved") && !moderator)
            || (matches!(action, "edit" | "delete") && !can_edit)
        {
            return;
        }
        match action {
            "subscribe" => self.forum_set_subscribed(id, true, detail, cx),
            "unsubscribe" => self.forum_set_subscribed(id, false, detail, cx),
            "edit" => self.open_forum_edit(&post, cx),
            "full-page" => self.expand_forum_post(cx),
            "pin" => self.forum_set_pin(id, !post.is_pinned, cx),
            "lock" => self.forum_set_lock(id, !post.is_locked, cx),
            "status-open" => self.forum_set_status(id, crate::rest::types::forum::ItemPostStatus::Open, cx),
            "status-closed" => self.forum_set_status(id, crate::rest::types::forum::ItemPostStatus::Closed, cx),
            "status-resolved" => self.forum_set_status(id, crate::rest::types::forum::ItemPostStatus::Resolved, cx),
            "archive" => self.forum_set_archived(id, !post.is_archived, cx),
            "delete" => {
                if let Some(forum) = self.server.as_mut().and_then(|state| state.forum.as_mut()) {
                    forum.deleting = Some((id, false));
                    cx.notify();
                }
            }
            "copy-id" if self.message_developer_mode() => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(id));
            }
            _ => {}
        }
    }

    /// Runs a forum moderation REST call on a background thread, applying `optimistic` to the local
    /// post first and reverting with `revert` on failure. `reload` refetches the list on success
    /// (used by delete, which removes a row). The closures capture only what they need.
    fn forum_moderate(
        &mut self,
        id: String,
        optimistic: impl Fn(&mut ForumPost),
        work: impl FnOnce(crate::app_api::AppApi, String, String, String) -> Result<(), crate::app_api::ApiError>
            + Send
            + 'static,
        revert: Option<Box<dyn Fn(&mut ForumPost) + Send>>,
        reload: bool,
        cx: &mut Context<Self>,
    ) {
        let Some((session, guild)) = self.forum_ids() else { return };
        let channel = match self.server.as_ref().and_then(|state| state.forum.as_ref()) {
            Some(forum) => forum.channel.clone(),
            None => return,
        };
        self.forum_mutate_post(&id, &optimistic);
        cx.notify();
        let post_id = id.clone();
        let (guild_w, channel_w) = (guild.clone(), channel.clone());
        let bg = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            work(api, guild_w, channel_w, post_id)
        });
        cx.spawn(async move |this, cx| {
            let result = bg.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(()) => {
                    this.invalidate_sidebar_forum(&channel);
                    if reload {
                        this.load_forum(channel, cx);
                    }
                    cx.notify();
                }
                Err(_) => {
                    if let Some(revert) = &revert {
                        this.forum_mutate_post(&id, revert.as_ref());
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn forum_set_pin(&mut self, id: String, pinned: bool, cx: &mut Context<Self>) {
        let prev = !pinned;
        self.forum_moderate(
            id,
            move |post| post.is_pinned = pinned,
            move |api, g, c, p| crate::rest::forum::update_post_pin(&api, &g, &c, &p, pinned),
            Some(Box::new(move |post| post.is_pinned = prev)),
            false,
            cx,
        );
    }

    fn forum_set_lock(&mut self, id: String, locked: bool, cx: &mut Context<Self>) {
        let prev = !locked;
        self.forum_moderate(
            id,
            move |post| post.is_locked = locked,
            move |api, g, c, p| crate::rest::forum::update_post_lock(&api, &g, &c, &p, locked),
            Some(Box::new(move |post| post.is_locked = prev)),
            false,
            cx,
        );
    }

    fn forum_set_archived(&mut self, id: String, archived: bool, cx: &mut Context<Self>) {
        let prev = !archived;
        self.forum_moderate(
            id,
            move |post| post.is_archived = archived,
            move |api, g, c, p| crate::rest::forum::set_post_archived(&api, &g, &c, &p, archived),
            Some(Box::new(move |post| post.is_archived = prev)),
            false,
            cx,
        );
    }

    fn forum_set_status(
        &mut self,
        id: String,
        status: crate::rest::types::forum::ItemPostStatus,
        cx: &mut Context<Self>,
    ) {
        let prev = self.forum_find_post(&id).map(|p| p.status).unwrap_or_default();
        let status_set = status.clone();
        let status_call = status.clone();
        self.forum_moderate(
            id,
            move |post| post.status = status_set.clone(),
            move |api, g, c, p| crate::rest::forum::update_post_status(&api, &g, &c, &p, &status_call),
            Some(Box::new(move |post| post.status = prev.clone())),
            false,
            cx,
        );
    }

    fn forum_set_subscribed(&mut self, id: String, subscribed: bool, mentions_only: bool, cx: &mut Context<Self>) {
        let prev = !subscribed;
        self.forum_moderate(
            id,
            move |post| post.is_subscribed = subscribed,
            move |api, g, c, p| {
                if subscribed {
                    crate::rest::forum::subscribe_to_post(
                        &api,
                        &g,
                        &c,
                        &p,
                        Some(&if mentions_only { crate::rest::types::forum::ItemNotifyLevel::Mentions }
                            else { crate::rest::types::forum::ItemNotifyLevel::All }),
                    )
                } else {
                    crate::rest::forum::unsubscribe_from_post(&api, &g, &c, &p)
                }
            },
            Some(Box::new(move |post| post.is_subscribed = prev)),
            false,
            cx,
        );
    }

    pub(crate) fn forum_delete_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (id, busy) = self.server.as_ref()?.forum.as_ref()?.deleting.as_ref()?;
        let post = self.forum_find_post(id)?;
        let home = cx.entity();
        Some(crate::ui::ConfirmDialog::new("forum-delete", crate::i18n::tr("forum.deletePost"))
            .icon("icons/solar-trash-bin-trash-bold-duotone.svg")
            .subtitle(post.title)
            .description(crate::i18n::tr("forum.deletePostDesc"))
            .danger().loading(*busy)
            .confirm_label(crate::i18n::tr("common.delete"))
            .on_dismiss(move |_, cx| home.update(cx, |this, cx| this.forum_cancel_delete(cx)))
            .on_cancel(cx.listener(|this, _, _, cx| this.forum_cancel_delete(cx)))
            .on_confirm(cx.listener(move |this, _, _, cx| this.forum_delete_post(post.id.clone(), cx)))
            .into_any_element())
    }

    fn forum_cancel_delete(&mut self, cx: &mut Context<Self>) {
        if let Some(forum) = self.server.as_mut().and_then(|state| state.forum.as_mut()) {
            if forum.deleting.as_ref().is_some_and(|(_, busy)| !busy) {
                forum.deleting = None;
                cx.notify();
            }
        }
    }

    fn forum_delete_post(&mut self, id: String, cx: &mut Context<Self>) {
        if !self.forum_find_post(&id).is_some_and(|post| self.forum_post_rights(&post).1) {
            return;
        }
        let Some((_, guild)) = self.forum_ids() else { return };
        let Some(forum) = self.server.as_mut().and_then(|state| state.forum.as_mut()) else { return };
        if !forum.deleting.as_ref().is_some_and(|(target, busy)| target == &id && !busy) { return; }
        forum.deleting = Some((id.clone(), true));
        let (channel, instance) = (forum.channel.clone(), forum.search.clone());
        let post_id = id.clone();
        let event_channel = channel.clone();
        self.run_in_background(
            move |api| crate::rest::forum::delete_forum_post(&api, &guild, &channel, &post_id),
            move |this, result, cx| {
                let Some(forum) = this.server.as_mut().and_then(|state| state.forum.as_mut())
                    .filter(|forum| forum.search == instance) else { return };
                match result {
                    Ok(()) => {
                        forum.deleting = None;
                        if let Some(thread) = this.forum_find_post(&id).map(|post| post.thread_channel_id) {
                            this.forum_unread.remove(&thread);
                            this.unread.clear(&thread);
                        }
                        this.forum_live_event("forum_post_deleted", &serde_json::json!({"channel_id": event_channel, "post_id": id}), cx);
                    }
                    Err(error) => {
                        forum.deleting = Some((id, false));
                        this.toast(crate::auth::ToastKind::Error, &error.message, "", cx);
                    }
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    /// Opens the edit-post dialog for a post (React `ForumEditPostDialog`), seeding the fields from
    /// the post's current values.
    fn open_forum_edit(&mut self, post: &ForumPost, cx: &mut Context<Self>) {
        let Some(channel) = self.server.as_ref().and_then(|state| state.forum.as_ref()).map(|f| f.channel.clone())
        else {
            return;
        };
        let state = ForumEditState::new(channel, post, cx);
        self.forum_edit = Some(state);
        cx.notify();
    }

    pub(crate) fn close_forum_edit(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.forum_edit.take() {
            self.close_append_emoji_picker(&state.title, &state.content, cx);
            cx.notify();
        }
    }

    fn forum_edit_toggle_tag(&mut self, tag_id: String, cx: &mut Context<Self>) {
        if let Some(state) = self.forum_edit.as_mut() {
            if let Some(pos) = state.selected_tags.iter().position(|t| *t == tag_id) {
                state.selected_tags.remove(pos);
            } else if state.selected_tags.len() < 5 {
                state.selected_tags.push(tag_id);
            }
            cx.notify();
        }
    }

    /// React `isValid` for the edit dialog (same bounds as create).
    fn forum_edit_valid(&self) -> bool {
        let Some(state) = self.forum_edit.as_ref() else { return false };
        let settings = self.server.as_ref().and_then(|st| st.forum.as_ref()).and_then(|f| f.settings.as_ref());
        let min_title = settings.map(|s| s.min_title_length).unwrap_or(5).max(0) as usize;
        let max_title = settings.map(|s| s.max_title_length).filter(|v| *v > 0).unwrap_or(100) as usize;
        let min_content = settings.map(|s| s.min_content_length).unwrap_or(0).max(0) as usize;
        let require_tag = settings.map(|s| s.require_tag).unwrap_or(false);

        let title_len = state.title_text.trim().chars().count();
        let title_total = state.title_text.chars().count();
        let content_trim = state.content_text.trim().chars().count();
        let content_total = state.content_text.chars().count();
        if title_len < min_title || title_total > max_title {
            return false;
        }
        if content_trim < min_content.max(1) || content_total > 2000 {
            return false;
        }
        if require_tag && state.selected_tags.is_empty() {
            return false;
        }
        true
    }

    /// React `isDirty`: any of title / content / sorted tag ids differs from the original.
    fn forum_edit_dirty(&self) -> bool {
        let Some(state) = self.forum_edit.as_ref() else { return false };
        state.title_text != state.orig_title
            || state.content_text != state.orig_content
            || sorted_tags(&state.selected_tags) != state.orig_tags
    }

    /// Submits the edited post (React `handleSubmit`): sends only the changed fields, closes the
    /// dialog on success and reloads the list (and the open detail) so the change shows.
    fn forum_edit_submit(&mut self, cx: &mut Context<Self>) {
        let scope = self.channel_sidebar_guild();
        if !self.guard_message_moderation(scope.as_deref(), cx) { return; }
        if !self.forum_edit_valid() || !self.forum_edit_dirty() {
            return;
        }
        let Some(state) = self.forum_edit.as_ref() else { return };
        if state.submitting {
            return;
        }
        let Some((session, guild)) = self.forum_ids() else { return };
        let channel = state.channel.clone();
        let post_id = state.post_id.clone();
        let draft = state.title.clone();
        let generation = self.realtime.generation;

        let title = (state.title_text != state.orig_title).then(|| state.title_text.trim().to_owned());
        let content = (state.content_text != state.orig_content).then(|| state.content_text.trim().to_owned());
        let tag_ids = (sorted_tags(&state.selected_tags) != state.orig_tags).then(|| state.selected_tags.clone());

        if let Some(state) = self.forum_edit.as_mut() {
            state.submitting = true;
        }
        cx.notify();

        let payload = crate::rest::types::forum::UpdateForumPostPayload { title, content, tag_ids };
        let channel_reload = channel.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::forum::update_forum_post(&api, &guild, &channel, &post_id, &payload)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation {
                    return;
                }
                match result {
                    Ok(post) => {
                        if this.forum_edit.as_ref().is_some_and(|state| state.title == draft) {
                            this.close_forum_edit(cx);
                        }
                        if this.server.as_ref().and_then(|state| state.forum.as_ref()).is_some_and(|forum| forum.channel == channel_reload) {
                            this.forum_mutate_post(&post.id, |current| *current = post.clone());
                            cx.notify();
                        }
                    }
                    Err(error) => {
                        if let Some(state) = this.forum_edit.as_mut().filter(|state| state.title == draft) {
                            state.submitting = false;
                            this.toast(crate::auth::ToastKind::Error, &error.message, "", cx);
                            cx.notify();
                        }
                    }
                }
            });
        })
        .detach();
    }

    /// The edit-post dialog overlay (React `ForumEditPostDialog`): `None` when closed. Same 560px
    /// layout as the create dialog — a title field, a content field, an optional tag picker row and
    /// a save button (disabled until valid and dirty).
    pub(crate) fn forum_edit_layer(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.forum_edit.as_mut()?;
        if state.emoji_focus.is_empty() {
            state.title.read(cx).focus(window);
            state.emoji_focus = [(&state.title, true), (&state.content, false)]
                .into_iter()
                .map(|(input, in_title)| {
                    let handle = gpui::Focusable::focus_handle(input.read(cx), cx);
                    let input = input.clone();
                    cx.on_focus(&handle, window, move |this, _, _| {
                        if let Some(state) = this.forum_edit.as_mut() {
                            if (in_title && state.title == input) || (!in_title && state.content == input) {
                                state.emoji_in_title = in_title;
                            }
                        }
                    })
                })
                .collect();
        }
        let this = cx.entity();
        let submitting = self.forum_edit.as_ref().is_some_and(|s| s.submitting);
        let valid = self.forum_edit_valid();
        let dirty = self.forum_edit_dirty();
        let title_input = self.forum_edit.as_ref().map(|s| s.title.clone());
        let content_input = self.forum_edit.as_ref().map(|s| s.content.clone());

        let focus_title = title_input.clone();
        let title_field = div().pl(px(16.0)).pr(px(52.0)).pt(px(16.0)).child(
            div()
                .id("forum-edit-title")
                .w_full()
                .flex()
                .items_center()
                .when_some(focus_title, |d, input| {
                    d.on_mouse_down(MouseButton::Left, move |_, window, cx| input.read(cx).focus(window))
                })
                .children(title_input.map(|input| {
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(18.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .child(input)
                })),
        );

        let focus_content = content_input.clone();
        let content_field = div().px(px(16.0)).py(px(12.0)).child(
            div()
                .id("forum-edit-content")
                .w_full()
                .h(px(120.0))
                .flex()
                .when_some(focus_content, |d, input| {
                    d.on_mouse_down(MouseButton::Left, move |_, window, cx| input.read(cx).focus(window))
                })
                .children(content_input.map(|input| {
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(13.0))
                        .text_color(Theme::text_secondary())
                        .child(input)
                })),
        );

        let (tag_button, tag_panel) = self.forum_tag_picker(true, cx);
        let footer = div()
            .flex()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(12.0))
            .border_t_1()
            .border_color(Theme::border_subtle())
            .items_center()
            .child(self.forum_emoji_button(true, submitting, cx))
            .children(tag_button)
            .child(div().flex_1())
            // React: `Button size="sm" h-8 px-4 text-[13px] font-semibold ml-auto`
            .child(div().w(px(88.0)).flex().child(
                DialogButton::new("forum-edit-save", crate::i18n::tr("common.save"))
                    .compact(32.0, 13.0)
                    .primary()
                    .disabled(!valid || !dirty)
                    .busy(submitting)
                    .on_click(cx.listener(|this, _, _, cx| this.forum_edit_submit(cx))),
            ));

        let dismiss = this.clone();
        Some(
            Dialog::new("forum-edit")
                .max_width(448.0)
                .corner_radius(16.0)
                .dismiss_on_click()
                .on_dismiss(move |_, cx| {
                    dismiss.update(cx, |view, cx| view.close_forum_edit(cx));
                })
                .child(title_field)
                .child(content_field)
                .child(footer)
                .when_some(tag_panel, |dialog, panel| dialog.foreground(panel))
                .into_any_element(),
        )
    }
}

/// The status word for a post status (React `forum.status.*`).
fn status_word(status: &crate::rest::types::forum::ItemPostStatus) -> String {
    use crate::rest::types::forum::ItemPostStatus::*;
    let key = match status {
        Open => "forum.status.open",
        Closed => "forum.status.closed",
        Resolved => "forum.status.resolved",
        Archived => "forum.status.archived",
        Other => "forum.status.open",
    };
    crate::i18n::tr(key).to_owned()
}

/// A labelled status chip (non-open status), tinted by its colour.
fn status_chip(status: &crate::rest::types::forum::ItemPostStatus) -> AnyElement {
    use crate::rest::types::forum::ItemPostStatus::*;
    let (icon_path, color) = match status {
        Resolved => ("icons/solar-check-circle-bold-duotone.svg", tw::emerald_400()),
        Closed => ("icons/solar-close-circle-bold-duotone.svg", tw::red_400()),
        Archived => ("icons/solar-archive-bold-duotone.svg", tw::amber_400()),
        _ => ("icons/solar-check-circle-bold-duotone.svg", Theme::text_muted()),
    };
    div()
        .h(px(26.0))
        .px(px(10.0))
        .flex()
        .items_center()
        .gap(px(4.0))
        .rounded_full()
        .bg(alpha(color, 0.1))
        .text_size(px(11.0))
        .font(crate::theme::inter(FontWeight::MEDIUM))
        .text_color(color)
        .child(icon(icon_path, 14.0, color))
        .child(s(status_word(status)))
        .into_any_element()
}

/// A round icon-only chip (pin, lock) tinted by `color`.
fn icon_chip(icon_path: &'static str, color: gpui::Rgba) -> AnyElement {
    div()
        .size(px(26.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(alpha(color, 0.1))
        .child(icon(icon_path, 14.0, color))
        .into_any_element()
}

/// A labelled chip with a leading pin glyph colour (used for the archive flag).
fn label_chip(label: impl Into<String>, color: gpui::Rgba) -> AnyElement {
    div()
        .h(px(26.0))
        .px(px(10.0))
        .flex()
        .items_center()
        .gap(px(4.0))
        .rounded_full()
        .bg(alpha(color, 0.1))
        .text_size(px(11.0))
        .font(crate::theme::inter(FontWeight::MEDIUM))
        .text_color(color)
        .child(icon("icons/solar-archive-bold-duotone.svg", 14.0, color))
        .child(s(label.into()))
        .into_any_element()
}

/// A forum tag chip (React `ForumTagBadge`, small): rounded, the tag colour at 25% as background,
/// optional emoji prefix. `active` adds a subtle ring (tag filtering is deferred, so always false
/// here).
pub(crate) fn tag_chip(name: &str, color: &str, emoji: &str, active: bool) -> AnyElement {
    tag_badge(name, color, emoji, active, true)
}

/// React `ForumTagBadge`: `small` is `h-[26px] px-2.5 gap-1.5 text-[11px]`, the default (filter bar)
/// `h-[34px] px-3 gap-2 text-[13px]`; an active badge gets a `ring-1 ring-white/20` and a check.
pub(crate) fn tag_badge(name: &str, color: &str, emoji: &str, active: bool, small: bool) -> AnyElement {
    let bg = parse_hex(color)
        .map(|rgb| alpha(rgb, 0.25))
        .unwrap_or_else(|| alpha(Theme::surface_inset(), 0.6));
    let (height, pad, gap, size) = if small { (26.0, 10.0, 6.0, 11.0) } else { (34.0, 12.0, 8.0, 13.0) };
    let mut chip = div()
        .h(px(height))
        .px(px(pad))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(gap))
        .rounded_full()
        .border_1()
        .border_color(alpha(tw::white(), 0.08))
        .bg(bg)
        .text_size(px(size))
        .font(crate::theme::inter(FontWeight::MEDIUM))
        .text_color(Theme::text_primary());
    if active {
        chip = chip.border_color(alpha(tw::white(), 0.2));
    }
    if !emoji.is_empty() {
        chip = chip.child(div().text_size(px(if small { 11.0 } else { 14.0 })).child(s(emoji.to_owned())));
    }
    chip = chip.child(s(name.to_owned()));
    if active {
        chip = chip.child(icon("icons/lucide-check.svg", if small { 12.0 } else { 14.0 }, Theme::text_primary()));
    }
    chip.into_any_element()
}

/// Parse a `#RRGGBB` (or `RRGGBB`) hex colour; `None` for anything else.
pub(crate) fn parse_hex(color: &str) -> Option<gpui::Rgba> {
    let hex = color.trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    u32::from_str_radix(hex, 16).ok().map(gpui::rgb)
}

/// A centered muted note (loading / empty / error).
fn center_note(text: impl Into<String>) -> AnyElement {
    div()
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .py(px(40.0))
        .text_size(px(13.0))
        .text_color(Theme::text_muted())
        .child(s(text.into()))
        .into_any_element()
}

fn forum_sort_value(sort: &crate::rest::types::forum::ItemSortOrder) -> &'static str {
    use crate::rest::types::forum::ItemSortOrder as Sort;
    match sort {
        Sort::CreationDate => "creation_date",
        Sort::MostVotes => "most_votes",
        Sort::MostReplies => "most_replies",
        _ => "latest_activity",
    }
}

fn forum_sort_key(sort: &crate::rest::types::forum::ItemSortOrder) -> &'static str {
    use crate::rest::types::forum::ItemSortOrder as Sort;
    match sort {
        Sort::CreationDate => "forum.sort.creationDate",
        Sort::MostVotes => "forum.sort.mostVotes",
        Sort::MostReplies => "forum.sort.mostReplies",
        _ => "forum.sort.latestActivity",
    }
}

fn apply_forum_event_patch(post: &mut ForumPost, kind: &str, data: &serde_json::Value) {
    if kind == "voted" {
        post.upvote_count = data["upvote_count"].as_i64().unwrap_or(post.upvote_count);
        post.downvote_count = data["downvote_count"].as_i64().unwrap_or(post.downvote_count);
        post.score = post.upvote_count - post.downvote_count;
        return;
    }
    let changes = data.get("changes").or_else(|| data.get("post")).unwrap_or(data);
    let Ok(serde_json::Value::Object(mut snapshot)) = serde_json::to_value(&*post) else { return };
    for key in [
        "title", "content", "status", "is_pinned", "is_locked", "is_answered", "is_archived",
        "archived_at", "answer_message_id", "reply_count", "view_count", "tags",
        "last_activity_at", "updated_at", "thumbnail_url",
    ] {
        if let Some(value) = changes.get(key) {
            snapshot.insert(key.to_owned(), value.clone());
        }
    }
    if changes["is_answered"] == false {
        snapshot.remove("answer_message_id");
    } else if let Some(id) = crate::wire::id(&changes["answer_message_id"]) {
        snapshot.insert("answer_message_id".to_owned(), id.into());
    }
    if let Ok(updated) = serde_json::from_value(snapshot.into()) {
        *post = updated;
    }
}

fn sort_forum_rows(rows: &mut [ForumPost], sort: &crate::rest::types::forum::ItemSortOrder) {
    use crate::rest::types::forum::ItemSortOrder as Sort;
    let time = |value: &str| chrono::DateTime::parse_from_rfc3339(value).map(|time| time.timestamp_millis()).unwrap_or_default();
    rows.sort_by(|left, right| {
        let newest = || time(&right.created_at).cmp(&time(&left.created_at));
        let order = match sort {
            Sort::CreationDate => newest(),
            Sort::OldestFirst => newest().reverse(),
            Sort::MostVotes => right.score.cmp(&left.score).then_with(newest),
            Sort::MostReplies => right.reply_count.cmp(&left.reply_count).then_with(newest),
            Sort::MostViewed => right.view_count.cmp(&left.view_count).then_with(newest),
            _ => right.is_pinned.cmp(&left.is_pinned)
                .then_with(|| time(&right.last_activity_at).cmp(&time(&left.last_activity_at))),
        };
        order.then_with(|| right.id.len().cmp(&left.id.len()).then_with(|| right.id.cmp(&left.id)))
    });
}

fn append_forum_page(rows: &mut Vec<ForumPost>, page: Vec<ForumPost>) {
    let mut ids: std::collections::HashSet<_> = rows.iter().map(|post| post.id.clone()).collect();
    rows.extend(page.into_iter().filter(|post| ids.insert(post.id.clone())));
}

#[cfg(test)]
mod forum_tests {
    use super::*;
    use serde_json::json;

    fn post(id: &str) -> ForumPost {
        serde_json::from_value(json!({
            "id": id, "guild_id": "1", "channel_id": "2", "thread_channel_id": "3",
            "author_id": 4, "title": "Topic", "content": "Body", "status": "open",
            "is_pinned": false, "is_locked": false, "is_private": false,
            "is_answered": true, "answer_message_id": "5", "is_archived": false,
            "upvote_count": 3, "downvote_count": 1, "score": 2, "reply_count": 1,
            "view_count": 0, "thumbnail_url": "", "user_vote": 1, "is_subscribed": true, "tags": [],
            "created_at": "2026-11-29T12:00:00Z", "updated_at": "2026-11-29T12:00:00Z",
            "last_activity_at": "2026-11-29T12:00:00Z"
        })).unwrap()
    }

    #[test]
    fn overlapping_forum_pages_keep_updated_rows_and_append_each_id_once() {
        let mut live = post("21");
        live.title = "Edited while paging".to_owned();
        let mut rows = vec![live];
        append_forum_page(&mut rows, vec![post("21"), post("20"), post("20"), post("19")]);
        assert_eq!(rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(), ["21", "20", "19"]);
        assert_eq!(rows[0].title, "Edited while paging");
    }

    #[test]
    fn forum_events_keep_account_fields_and_clear_removed_answers() {
        let mut topic = post("21");
        apply_forum_event_patch(&mut topic, "updated", &json!({
            "title": "New title", "is_locked": true, "is_answered": false,
            "user_vote": null, "is_subscribed": false,
        }));
        apply_forum_event_patch(&mut topic, "voted", &json!({"upvote_count": 5, "downvote_count": 2}));
        assert_eq!(topic.title, "New title");
        assert!(topic.is_locked);
        assert_eq!(topic.answer_message_id, None);
        assert_eq!(topic.user_vote, Some(1));
        assert!(topic.is_subscribed);
        assert_eq!(topic.score, 3);
    }
}
