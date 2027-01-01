//! Account-scoped inbox; React InboxPopover + notificationInboxStore semantics.
mod model;
#[cfg(debug_assertions)]
mod preview;
mod view;
use crate::{app_api::AppApi, home::HomeView};
use gpui::{prelude::*, px, Context, ListAlignment, ListState};
use model::{apply_markers, normalize};
pub(crate) use model::Item;
use serde_json::Value;
use std::time::{Duration, Instant};
pub(crate) fn mention_item(value: Value) -> Item { normalize("mention",value) }
pub(crate) fn prepare_mentions(archive: &mut crate::chat::message_tools::Mentions, markers: &Value) {
    model::apply_inbox_markers(&mut archive.rows, markers, archive.all);
    if !archive.all {
        archive.rows.retain(|row| !row.read);
    }
}

pub(crate) struct InboxUi {
    pub(crate) mentions: crate::chat::message_tools::Mentions,
    pub open: bool,
    pub bookmarks: bool,
    pub filter: &'static str,
    pub rows: Vec<Item>,
    pub markers: Value,
    pub bookmarks_rows: Vec<Item>,
    pub bookmarks_loading: bool,
    pub cursor: Option<String>,
    pub more: bool,
    pub loading: bool,
    pub error: bool,
    pub updating: bool,
    list: ListState,
    list_keys: Vec<String>,
    pub generation: u64,
    pub fetched: Option<Instant>,
    pub cursors: std::collections::HashMap<String, String>,
    pub revision: u64,
    pub pending_refresh: bool,
    changed_channels: std::collections::HashSet<String>,
    deleted_messages: std::collections::HashSet<String>,
    /// Full messages fetched for the previews (`None`: gone or no longer readable), by "channel:message".
    previews: std::collections::HashMap<String, Option<crate::app_api::Message>>,
    previews_requested: std::collections::HashSet<String>,
    /// The pending quiet refresh after a change (replaced, hence debounced, by the next change).
    background_refresh: Option<gpui::Task<()>>,
}
impl Default for InboxUi {
    fn default() -> Self {
        Self {
            open: false,
            bookmarks: false,
            filter: "mention",
            mentions: Default::default(),
            rows: Vec::new(),
            markers: Value::Null,
            bookmarks_rows: Vec::new(),
            bookmarks_loading: false,
            cursor: None,
            more: false,
            loading: false,
            error: false,
            updating: false,
            list: ListState::new(0, ListAlignment::Top, px(48.0)),
            list_keys: Vec::new(),
            generation: 0,
            fetched: None,
            cursors: Default::default(),
            revision: 0,
            pending_refresh: false,
            changed_channels: Default::default(),
            deleted_messages: Default::default(),
            previews: Default::default(),
            previews_requested: Default::default(),
            background_refresh: None,
        }
    }
}

impl InboxUi {
    fn reset_list(&mut self) {
        self.list.reset(0);
        self.list_keys.clear();
        crate::ui::scrollbar::cancel_drag();
    }

    fn sync_list(&mut self, keys: Vec<String>) {
        if self.list_keys == keys {
            return;
        }
        let prefix = self
            .list_keys
            .iter()
            .zip(&keys)
            .take_while(|(old, new)| old == new)
            .count();
        let suffix = self.list_keys[prefix..]
            .iter()
            .rev()
            .zip(keys[prefix..].iter().rev())
            .take_while(|(old, new)| old == new)
            .count();
        self.list
            .splice(prefix..self.list_keys.len() - suffix, keys.len() - prefix - suffix);
        self.list_keys = keys;
    }
}
impl HomeView {
    pub(crate) fn inbox_receive_message(&mut self, mut raw: Value, mention: bool) {
        raw["message_id"] = raw["id"].clone();
        if self.inbox.loading {
            if let Some(channel) = crate::wire::id(&raw["channel_id"]) {
                self.inbox.changed_channels.insert(channel);
            }
        }
        let channel = raw["channel_id"].clone();
        let count = self
            .inbox
            .rows
            .iter()
            .filter(|row| row.raw["channel_id"] == channel && row.id.starts_with("message:"))
            .filter_map(|row| row.raw["unread_count"].as_u64())
            .max()
            .unwrap_or(0)
            + 1;
        raw["unread_count"] = count.into();
        self.inbox
            .rows
            .retain(|row| !(row.id.starts_with("message:") && row.raw["channel_id"] == channel));
        let row = normalize(if mention { "mention" } else { "message" }, raw);
        if mention && self.inbox.open && self.inbox.filter=="mention" {
            self.inbox.mentions.rows.push(row.clone());
            prepare_mentions(&mut self.inbox.mentions, &self.inbox.markers);
        }
        self.inbox.rows.push(row);
        apply_markers(&mut self.inbox.rows, &self.inbox.markers);
    }
    pub(crate) fn inbox_clear_channel(&mut self, channel: &str) {
        if self.inbox.mentions.busy {
            self.inbox.mentions.read_channels.insert(channel.to_owned());
        }
        for row in &mut self.inbox.mentions.rows {
            if row.channel.as_deref()==Some(channel) {row.read=true;}
        }
        if !self.inbox.mentions.all {self.inbox.mentions.rows.retain(|row|!row.read);}
        if self.inbox.loading {
            self.inbox.changed_channels.insert(channel.to_owned());
        }
        self.inbox.rows.retain(|row| {
            row.channel.as_deref() != Some(channel)
                || !matches!(row.kind, "message" | "mention") && !row.id.starts_with("message:")
        });
    }

    pub(crate) fn inbox_delete_message(&mut self, message: &str) -> bool {
        if self.inbox.loading {
            self.inbox.deleted_messages.insert(message.to_owned());
        }
        let suffix = format!(":{message}");
        let old_mentions = self.inbox.mentions.rows.len();
        self.inbox.mentions.rows.retain(|row| row.message.as_deref() != Some(message));
        if self.inbox.mentions.busy {
            self.inbox.mentions.deleted.insert(message.to_owned());
        }
        self.inbox.previews.retain(|key, _| !key.ends_with(&suffix));
        let before = (self.inbox.rows.len(), self.inbox.bookmarks_rows.len());
        self.inbox.rows.retain(|row| row.message.as_deref() != Some(message));
        self.inbox
            .bookmarks_rows
            .retain(|row| row.message.as_deref() != Some(message));
        self.inbox.open && (old_mentions != self.inbox.mentions.rows.len()
            || before != (self.inbox.rows.len(), self.inbox.bookmarks_rows.len()))
    }

    pub(crate) fn inbox_sync_friends(&mut self) {
        self.inbox.rows.retain(|row| row.kind != "friend");
        self.inbox.rows.extend(
            self.stores
                .incoming_requests
                .values()
                .cloned()
                .map(|row| normalize("friend", row)),
        );
        apply_markers(&mut self.inbox.rows, &self.inbox.markers);
    }

    pub(crate) fn inbox_remove_scope(&mut self, guild: Option<&str>, channel: Option<&str>) {
        let matches = |row: &Item| {
            guild.is_some_and(|id| row.guild.as_deref() == Some(id))
                || channel.is_some_and(|id| row.channel.as_deref() == Some(id))
        };
        if self.inbox.loading {
            self.inbox.changed_channels.extend(
                self.inbox
                    .rows
                    .iter()
                    .filter(|row| matches(row))
                    .filter_map(|row| row.channel.clone()),
            );
            self.inbox.deleted_messages.extend(
                self.inbox
                    .rows
                    .iter()
                    .filter(|row| matches(row))
                    .filter_map(|row| row.message.clone()),
            );
        }
        self.inbox.mentions.rows.retain(|row|!matches(row));
        if self.inbox.mentions.busy {self.inbox.mentions.invalidate();self.inbox.mentions.failed=true;}
        self.inbox.rows.retain(|row| !matches(row));
        self.inbox.bookmarks_rows.retain(|row| !matches(row));
    }

    pub(crate) fn inbox_invalidate(&mut self, cx: &mut Context<Self>) {
        self.load_mention_history(false,cx);
        self.inbox.fetched = None;
        if self.inbox.open {
            self.refresh_inbox(true, cx);
        } else {
            // closed: bring it up to date quietly, a moment after the last change, so it opens complete
            self.inbox.background_refresh = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                let _ = this.update(cx, |this, cx| {
                    if !this.inbox.open && this.inbox.fetched.is_none() {
                        this.refresh_inbox(true, cx);
                    }
                });
            }));
        }
    }

    /// Loads the full messages of the first rows before the popover is opened.
    fn inbox_prefetch_previews(&mut self, cx: &mut Context<Self>) {
        const AHEAD: usize = 20;
        let items: Vec<Item> = self.inbox.rows.iter().take(AHEAD).cloned().collect();
        for item in &items {
            self.inbox_request_preview(item, cx);
        }
    }

    pub(crate) fn toggle_inbox(&mut self, cx: &mut Context<Self>) {
        self.inbox.open = !self.inbox.open;
        if self.inbox.open {
            self.inbox.reset_list();
            self.inbox.bookmarks = false;
            self.inbox.filter = "mention";
            self.inbox.mentions.all = false;
            self.load_mention_history(false, cx);
            // the list is kept current in the background (see `inbox_invalidate`): open it as it is
            self.refresh_inbox(false, cx);
        } else {
            self.inbox.mentions.invalidate();
        }
        cx.notify();
    }
    pub(crate) fn refresh_inbox(&mut self, force: bool, cx: &mut Context<Self>) {
        if self.inbox.loading {
            self.inbox.pending_refresh |= force;
            return;
        }
        if !force
            && self
                .inbox
                .fetched
                .is_some_and(|at| at.elapsed() < Duration::from_secs(60))
        {
            return;
        }
        self.fetch_inbox_page(false, force, cx);
    }
    pub(crate) fn inbox_more(&mut self, cx: &mut Context<Self>) {
        if !self.inbox.loading && !self.inbox.cursors.is_empty() {
            self.fetch_inbox_page(true, false, cx);
        }
    }
    fn fetch_inbox_page(&mut self, more: bool, force: bool, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        let full = more
            || self.inbox.fetched.is_none()
            || self
                .inbox
                .fetched
                .is_some_and(|at| at.elapsed() >= Duration::from_secs(60));
        let channels = self.unread.unread_channels();
        let friends = self.stores.incoming_requests.values().cloned().collect::<Vec<_>>();
        let account = self.realtime.generation;
        self.inbox.generation = self.inbox.generation.wrapping_add(1);
        let request = self.inbox.generation;
        let revision = self.inbox.revision;
        let cached = self.inbox.rows.clone();
        let markers = self.inbox.markers.clone();
        let mut cursors = self.inbox.cursors.clone();
        self.inbox.loading = true;
        self.inbox.changed_channels.clear();
        self.inbox.deleted_messages.clear();
        self.inbox.error = false;
        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            let mut rows = cached;
            let mut failed = false;
            let mut markers = markers;
            if full && !more {
                match crate::rest::startup::inbox_bootstrap(&api) {
                    Ok(response) => {
                        for (name, kind, key) in [
                            ("state", "state", ""),
                            ("mention", "mention", "mentions"),
                            ("invite", "invite", "invites"),
                            ("inviteHistory", "message", "messages"),
                        ] {
                            if let Some(section) =
                                response.sections.get(name).filter(|s| (200..300).contains(&s.status))
                            {
                                if kind == "state" {
                                    markers = section.data.clone();
                                } else {
                                    if name != "inviteHistory" {
                                        rows.retain(|row| {
                                            if kind == "invite" {
                                                row.kind != "invite" || row.message.is_some()
                                            } else {
                                                row.kind != kind
                                            }
                                        });
                                    }
                                    if let Some(list) = section.data[key].as_array() {
                                        for raw in list {
                                            let row = normalize(kind, raw.clone());
                                            if name != "inviteHistory" || row.kind == "invite" {
                                                rows.push(row);
                                            }
                                        }
                                    }
                                    set_cursor(&mut cursors, name, &section.data);
                                }
                            } else {
                                failed = true;
                            }
                        }
                    }
                    Err(error) if matches!(error.status, Some(404 | 405)) => {
                        markers = api.inbox_state()?;
                        for source in ["mention", "invite", "inviteHistory"] {
                            match inbox_source(&api, source, None) {
                                Ok(value) => {
                                    append_source(&mut rows, source, &value, false);
                                    set_cursor(&mut cursors, source, &value);
                                }
                                Err(_) => failed = true,
                            }
                        }
                    }
                    Err(_) => failed = true,
                }
                rows.retain(|row| row.kind != "friend");
                rows.extend(friends.into_iter().map(|raw| normalize("friend", raw)));
                match api.application_inbox(None) {
                    Ok(value) => {
                        let value = value.get("data").unwrap_or(&value);
                        append_source(&mut rows, "app", value, false);
                        set_cursor(&mut cursors, "app", value);
                    }
                    Err(_) => failed = true,
                }
            } else if more {
                let pages = cursors.clone();
                for (source, cursor) in pages {
                    match inbox_source(&api, &source, Some(&cursor)) {
                        Ok(value) => {
                            let value = value.get("data").unwrap_or(&value);
                            append_source(&mut rows, &source, value, true);
                            set_cursor(&mut cursors, &source, value);
                        }
                        Err(_) => failed = true,
                    }
                }
            }
            if !more && (force || full) {
                rows.retain(|row| !row.id.starts_with("message:"));
                for batch in channels.chunks(50) {
                    match crate::rest::inbox::get_unread_messages(&api, batch, None) {
                        Ok(response) => rows.extend(
                            response
                                .unreads
                                .into_iter()
                                .filter_map(|row| serde_json::to_value(row).ok())
                                .map(|raw| normalize("message", raw)),
                        ),
                        Err(_) => failed = true,
                    }
                }
            }
            Ok::<_, crate::app_api::ApiError>((rows, markers, cursors, failed))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != account || this.inbox.generation != request {
                    return;
                }
                this.inbox.loading = false;
                if !this.inbox.pending_refresh {
                    this.inbox.fetched = Some(Instant::now());
                }
                match result {
                    Ok((mut rows, markers, cursors, failed)) => {
                        if this.inbox.revision == revision {
                            this.inbox.markers = markers;
                        }
                        let changed_channels = std::mem::take(&mut this.inbox.changed_channels);
                        let deleted_messages = std::mem::take(&mut this.inbox.deleted_messages);
                        let is_live_preview =
                            |row: &Item| matches!(row.kind, "message" | "mention") || row.id.starts_with("message:");
                        rows.retain(|row| {
                            !row.message.as_ref().is_some_and(|id| deleted_messages.contains(id))
                                && !(is_live_preview(row)
                                    && row
                                        .channel
                                        .as_ref()
                                        .is_some_and(|channel| changed_channels.contains(channel)))
                        });
                        rows.extend(
                            this.inbox
                                .rows
                                .iter()
                                .filter(|row| {
                                    is_live_preview(row)
                                        && row
                                            .channel
                                            .as_ref()
                                            .is_some_and(|channel| changed_channels.contains(channel))
                                })
                                .cloned(),
                        );
                        apply_markers(&mut rows, &this.inbox.markers);
                        crate::startup::reconcile(&mut this.inbox.rows, rows, |item| item.id.clone());
                        prepare_mentions(&mut this.inbox.mentions, &this.inbox.markers);
                        this.inbox_sync_friends();
                        this.inbox_prefetch_previews(cx);
                        this.inbox.cursors = cursors;
                        this.inbox.error = failed;
                        this.schedule_startup_save(cx);
                    }
                    Err(_) => this.inbox.error = true,
                }
                if std::mem::take(&mut this.inbox.pending_refresh) {
                    this.refresh_inbox(true, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(crate) fn inbox_operate(&mut self, action: &'static str, ids: Vec<String>, cx: &mut Context<Self>) {
        if self.inbox.updating {
            return;
        }
        self.inbox.updating = true;
        self.inbox.revision = self.inbox.revision.wrapping_add(1);
        let account = self.realtime.generation;
        let mentions = self
            .inbox
            .rows
            .iter()
            .chain(self.inbox.mentions.rows.iter())
            .filter(|row| ids.contains(&row.id) && row.kind == "mention")
            .filter_map(|row| crate::wire::id(&row.raw["id"]))
            .collect::<std::collections::HashSet<_>>().into_iter().collect::<Vec<_>>();
        let checkpoints = if action == "view_all" {
            self.unread
                .unread_channels()
                .into_iter()
                .map(|channel| {
                    let checkpoint = self.unread.begin_read(&channel);
                    (channel, checkpoint)
                })
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        cx.notify();
        self.run_in_background(
            move |api| {
                if action == "view_all" {
                    let result = crate::rest::inbox::mark_inbox_all_as_read(&api, Some(true))?;
                    return Ok((
                        serde_json::to_value(result.markers).unwrap_or_default(),
                        result.read_states,
                        false,
                    ));
                }
                let markers = api.patch_inbox_state(action, &ids)?;
                let mut failed = false;
                if action == "dismiss_all" {
                    failed |= api.mark_all_mentions_read().is_err();
                    let state = markers.get("data").unwrap_or(&markers);
                    failed |= api.read_application_inbox_all(&state["dismissed_before"]).is_err();
                } else {
                    for batch in mentions.chunks(100) {
                        failed |= api.mark_mentions_read(batch).is_err();
                    }
                    for app in ids.iter().filter_map(|id| id.strip_prefix("app:")) {
                        failed |= api.read_application_inbox(app).is_err();
                    }
                }
                Ok((markers, Vec::new(), failed))
            },
            move |this, result, cx| {
                if this.realtime.generation != account {
                    return;
                }
                this.inbox.updating = false;
                match result {
                    Ok((markers, states, failed)) => {
                        for (channel, checkpoint) in checkpoints {
                            if let Some(state) = states.iter().find(|state| state.channel_id == channel) {
                                this.unread.finish_read(
                                    &channel,
                                    checkpoint,
                                    state.unread_count.max(0) as u64,
                                    state.mention_count.max(0) as u64,
                                );
                            }
                        }
                        this.inbox.revision = this.inbox.revision.wrapping_add(1);
                        this.inbox.markers = markers;
                        apply_markers(&mut this.inbox.rows, &this.inbox.markers);
                        prepare_mentions(&mut this.inbox.mentions, &this.inbox.markers);
                        this.inbox.error = failed;
                    }
                    Err(_) => {
                        for (channel, checkpoint) in checkpoints {
                            this.unread.rollback_read(&channel, checkpoint);
                        }
                        this.inbox.error = true;
                    }
                }
                cx.notify();
            },
            cx,
        );
    }
    pub(crate) fn inbox_bookmarks(&mut self, more: bool, cx: &mut Context<Self>) {
        if self.inbox.bookmarks_loading {
            return;
        }
        self.inbox.bookmarks = true;
        if !more {
            self.inbox.reset_list();
        }
        self.inbox.bookmarks_loading = true;
        let before = more.then(|| self.inbox.cursor.clone()).flatten();
        let account = self.realtime.generation;
        self.run_in_background(
            move |api| api.bookmarks(before.as_deref()),
            move |this, result, cx| {
                if this.realtime.generation != account {
                    return;
                }
                this.inbox.bookmarks_loading = false;
                match result {
                    Ok(value) => {
                        let value = value.get("data").unwrap_or(&value);
                        let rows = value["bookmarks"]
                            .as_array()
                            .cloned()
                            .unwrap_or_default()
                            .into_iter()
                            .filter(|row| row["deleted"] != true)
                            .map(|row| normalize("bookmark", row))
                            .collect::<Vec<_>>();
                        if !more {
                            this.inbox.bookmarks_rows.clear();
                        }
                        for row in rows {
                            if !this.inbox.bookmarks_rows.iter().any(|old| old.id == row.id) {
                                this.inbox.bookmarks_rows.push(row);
                            }
                        }
                        this.inbox.cursor = value["next_cursor"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned);
                        this.inbox.more = this.inbox.cursor.is_some();
                    }
                    Err(_) => this.inbox.error = true,
                }
                cx.notify();
            },
            cx,
        );
    }
    pub(crate) fn inbox_jump(&mut self, item: Item, cx: &mut Context<Self>) {
        self.inbox.open = false;
        if item.kind == "invite" {
            if item.raw["expired"] == true {
                cx.notify();
                return;
            }
            if let Some(code) = item.raw["invite_code"].as_str() {
                self.open_invite_modal(code.to_owned(), cx);
                return;
            }
        }
        if let Some(channel) = item.channel {
            self.open_message_destination(item.guild, channel, item.message, cx);
        }
        cx.notify();
    }
}

fn set_cursor(cursors: &mut std::collections::HashMap<String, String>, source: &str, value: &Value) {
    cursors.remove(source);
    if let Some(cursor) = value["next_cursor"].as_str().filter(|s| !s.is_empty()) {
        cursors.insert(source.to_owned(), cursor.into());
    }
}
fn append_source(rows: &mut Vec<Item>, source: &str, value: &Value, more: bool) {
    let (kind, key) = match source {
        "mention" => ("mention", "mentions"),
        "invite" => ("invite", "invites"),
        "inviteHistory" => ("message", "messages"),
        _ => ("app", "notifications"),
    };
    if !more {
        rows.retain(|row| match source {
            "inviteHistory" => !(row.kind == "invite" && row.message.is_some()),
            "app" => !(row.kind == "app" && row.message.is_none()),
            _ => row.kind != kind,
        });
    }
    if let Some(list) = value[key].as_array() {
        for raw in list {
            let row = normalize(kind, raw.clone());
            if source != "inviteHistory" || row.kind == "invite" {
                rows.push(row);
            }
        }
    }
}
fn inbox_source(api: &AppApi, source: &str, before: Option<&str>) -> Result<Value, crate::app_api::ApiError> {
    match source {
        "mention" => serde_json::to_value(crate::rest::inbox::get_recent_mentions(
            api,
            Some(&crate::rest::inbox::GetRecentMentionsParams {
                limit: Some(50),
                before: before.map(str::to_owned),
                ..Default::default()
            }),
        )?)
        .map_err(|e| crate::app_api::ApiError::local(e.to_string())),
        "invite" => api.community_invites(before),
        "inviteHistory" => api.invite_messages(before),
        _ => api.application_inbox(before),
    }
}
