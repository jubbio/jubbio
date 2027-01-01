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
    pub count: Option<usize>,
    count_only: bool,
    legacy: bool,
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
    /// The pending quiet refresh after a change (replaced, hence debounced, by the next change).
    background_refresh: Option<gpui::Task<()>>,
}
impl Default for InboxUi {
    fn default() -> Self {
        Self {
            open: false,
            count: None,
            count_only: false,
            legacy: false,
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
        let replacing = !mention && self.unread.channel(row.channel.as_deref().unwrap_or_default()).unread > 1;
        if !replacing {
            if let Some(count) = &mut self.inbox.count { *count += 1; }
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

    /// Realtime pushes update lists locally. Coalesce bursts and only request
    /// a badge while the popover is closed, never histories or previews.
    pub(crate) fn inbox_invalidate(&mut self, cx: &mut Context<Self>) {
        self.inbox.fetched = None;
        self.inbox.background_refresh = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let _ = this.update(cx, |this, cx| {
                if this.inbox.fetched.is_none() {
                    this.refresh_inbox(true, cx);
                }
            });
        }));
    }

    pub(crate) fn inbox_unread_mentions(&mut self) {
        let archive = &mut self.inbox.mentions;
        archive.invalidate();
        archive.all = false;
        archive.rows = self.inbox.rows.iter().filter(|row| row.kind == "mention" && !row.read).cloned().collect();
    }

    pub(crate) fn toggle_inbox(&mut self, cx: &mut Context<Self>) {
        self.inbox.open = !self.inbox.open;
        if self.inbox.open {
            self.inbox.background_refresh = None;
            self.inbox.reset_list();
            self.inbox.bookmarks = false;
            self.inbox.filter = "mention";
            self.inbox_unread_mentions();
            self.refresh_inbox(false, cx);
        } else {
            self.inbox.mentions.invalidate();
        }
        cx.notify();
    }

    pub(crate) fn refresh_inbox(&mut self, force: bool, cx: &mut Context<Self>) {
        if self.inbox.loading && self.inbox.count_only == !self.inbox.open {
            self.inbox.pending_refresh |= force;
            return;
        }
        if !force && self.inbox.open && self.inbox.fetched.is_some_and(|at| at.elapsed() < Duration::from_secs(60)) {
            return;
        }
        self.fetch_inbox_page(false, cx);
    }

    pub(crate) fn inbox_more(&mut self, cx: &mut Context<Self>) {
        if self.inbox.open && !self.inbox.loading && !self.inbox.cursors.is_empty() {
            self.fetch_inbox_page(true, cx);
        }
    }

    fn fetch_inbox_page(&mut self, more: bool, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|d| d.session.clone()) else { return };
        let count_only = !self.inbox.open;
        let channels = self.unread.unread_channels();
        let friends = self.stores.incoming_requests.values().cloned()
            .map(|raw| normalize("friend", raw))
            .map(|row| serde_json::json!({"id": row.id.trim_start_matches("friend:"), "created_ms": row.created}))
            .collect::<Vec<_>>();
        let fallback_count = channels.len() + friends.len();
        let legacy = self.inbox.legacy;
        if count_only && legacy {
            self.inbox.count = Some(fallback_count);
            return;
        }
        let cursor = if more { self.inbox.cursors.clone() } else { Default::default() };
        let account = self.realtime.generation;
        let request = crate::navigation::next_request_epoch();
        self.inbox.generation = request;
        let revision = self.inbox.revision;
        self.inbox.loading = true;
        self.inbox.count_only = count_only;
        self.inbox.pending_refresh = false;
        self.inbox.changed_channels.clear();
        self.inbox.deleted_messages.clear();
        self.inbox.error = false;
        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            if !legacy {
                let body = serde_json::json!({"count_only":count_only, "channel_ids":channels, "friends":friends, "cursor":cursor});
                match api.silent_json::<InboxPage>(reqwest::Method::POST, "/api/v1/users/@me/inbox", Some(&body)) {
                    Ok(page) => return Ok((page, false)),
                    Err(error) if matches!(error.status, Some(404 | 405)) => {}
                    Err(error) => return Err(error),
                }
            }
            // Older clusters have no badge endpoint. READY is enough until
            // explicit opening. Never fall back on 429, timeouts or 5xx.
            if count_only {
                return Ok((InboxPage {count:fallback_count, ..Default::default()}, true));
            }
            legacy_page(&api, &channels, cursor).map(|page| (page, true))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != account || this.inbox.generation != request { return; }
                this.inbox.loading = false;
                match result {
                    Ok((page, legacy)) => {
                        this.inbox.legacy = legacy;
                        if this.inbox.revision == revision && !this.inbox.pending_refresh {
                            this.inbox.count = Some(page.count);
                        }
                        if !count_only && this.inbox.open {
                            this.install_inbox_page(page, more, revision);
                            if !this.inbox.pending_refresh && !this.inbox.error {
                                this.inbox.fetched = Some(Instant::now());
                            }
                        }
                    }
                    Err(_) if count_only => { this.inbox.count.get_or_insert(fallback_count); }
                    Err(_) => this.inbox.error = true,
                }
                if std::mem::take(&mut this.inbox.pending_refresh) {
                    this.refresh_inbox(true, cx);
                }
                cx.notify();
            });
        }).detach();
    }

    fn install_inbox_page(&mut self, page: InboxPage, more: bool, revision: u64) {
        if self.inbox.revision == revision && !page.markers.is_null() {
            self.inbox.markers = page.markers;
        }
        let changed = std::mem::take(&mut self.inbox.changed_channels);
        let deleted = std::mem::take(&mut self.inbox.deleted_messages);
        if !more {
            self.inbox.rows.retain(|row| row.channel.as_ref().is_some_and(|id| changed.contains(id)));
            self.inbox.previews.clear();
        }
        for entry in page.items {
            let kind = match entry.kind.as_str() {
                "mention" => "mention", "message" => "message", "invite" => "invite", "app" => "app", _ => continue,
            };
            let mut row = normalize(kind, entry.raw);
            if row.message.as_ref().is_some_and(|id| deleted.contains(id))
                || row.channel.as_ref().is_some_and(|id| changed.contains(id)) {continue}
            if let (Some(channel), Some(id)) = (&row.channel, &row.message) {
                row.raw["unread_count"] = self.unread.channel(channel).unread.into();
                if !self.inbox.legacy {
                    if let Ok(message) = serde_json::from_value::<crate::app_api::Message>(row.raw.clone()) {
                        if message.id != *id || message.channel_id != *channel || message.deleted_at.is_some() {continue}
                        self.inbox.previews.insert(format!("{channel}:{id}"), Some(message));
                    }
                }
            }
            self.inbox.rows.push(row);
        }
        self.inbox_sync_friends();
        self.inbox.cursors = page.cursors;
        if !self.inbox.mentions.all {
            self.inbox_unread_mentions();
        }
        self.inbox.error = page.partial;
        if self.inbox.legacy {
            self.inbox.count = Some(self.inbox.rows.iter().filter(|r| !r.read).count());
        }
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
                        let previous = this.inbox.rows.iter().filter(|row| !row.read).count();
                        apply_markers(&mut this.inbox.rows, &this.inbox.markers);
                        prepare_mentions(&mut this.inbox.mentions, &this.inbox.markers);
                        let remaining = this.inbox.rows.iter().filter(|row| !row.read).count();
                        if let Some(count) = &mut this.inbox.count {
                            *count = if matches!(action, "view_all" | "dismiss_all") {remaining}
                                else {count.saturating_sub(previous.saturating_sub(remaining))};
                        }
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

#[derive(Default, serde::Deserialize)]
struct InboxPage {
    count: usize,
    #[serde(default)]
    items: Vec<InboxEntry>,
    #[serde(default)]
    markers: Value,
    #[serde(default)]
    cursors: std::collections::HashMap<String, String>,
    #[serde(default)]
    partial: bool,
}

#[derive(serde::Deserialize)]
struct InboxEntry {
    kind: String,
    raw: Value,
}

// Compatibility with gateways predating the combined endpoint. This runs
// only on explicit open and never fetches individual message histories.
fn legacy_page(api: &AppApi, channels: &[String], cursor: std::collections::HashMap<String,String>) -> Result<InboxPage,crate::app_api::ApiError> {
    let mut page = InboxPage::default();
    let mut rows = Vec::new();
    if cursor.is_empty() {
        let response = crate::rest::startup::inbox_bootstrap(api)?;
        for source in ["state", "mention", "invite", "inviteHistory"] {
            let Some(section) = response.sections.get(source).filter(|s| (200..300).contains(&s.status)) else {
                page.partial = true;
                continue;
            };
            if source == "state" {
                page.markers = section.data.clone();
            } else {
                append_source(&mut rows, source, &section.data, true);
                set_cursor(&mut page.cursors, source, &section.data);
            }
        }
        match api.application_inbox(None) {
            Ok(value) => {
                let value = value.get("data").unwrap_or(&value);
                append_source(&mut rows, "app", value, true);
                set_cursor(&mut page.cursors, "app", value);
            }
            Err(_) => page.partial = true,
        }
        for batch in channels.chunks(50) {
            match crate::rest::inbox::get_unread_messages(api, batch, None) {
                Ok(response) => rows.extend(response.unreads.into_iter()
                    .filter_map(|row| serde_json::to_value(row).ok()).map(|raw| normalize("message",raw))),
                Err(_) => {page.partial = true; break;}
            }
        }
    } else {
        for (source, token) in cursor {
            let value = inbox_source(api, &source, Some(&token))?;
            let value = value.get("data").unwrap_or(&value);
            append_source(&mut rows, &source, value, true);
            set_cursor(&mut page.cursors, &source, value);
        }
    }
    page.items = rows.into_iter().map(|row| InboxEntry{
        kind: if row.id.starts_with("message:") || row.id.starts_with("invite:message:") {"message"} else {row.kind}.to_owned(),
        raw: row.raw,
    }).collect();
    Ok(page)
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
