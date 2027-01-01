//! Tuval is scoped to the joined voice channel. Keep the server snapshot separate
//! from pending edits and the pointer preview, even when a refresh arrives mid-drag.
use crate::{
    chat::emoji_picker::Source,
    home::HomeView,
    i18n::tr,
    input::TextInput,
    navigation::next_request_epoch,
    theme::{alpha, Theme},
    ui::{icon, tooltip::SimpleTooltip},
};
use gpui::{div, prelude::*, px, rgb, AnyElement, Context, Entity, FocusHandle, FontWeight, MouseButton, Window};
use reqwest::Method;
use serde_json::Value;
use std::{
    cell::Cell,
    collections::{HashSet, VecDeque},
    rc::Rc,
    time::Duration,
};

mod art;
mod board;
#[cfg(any(test, debug_assertions))]
mod fixture;
mod geometry;
mod media;
mod model;
mod panels;
mod share;
mod toolbar;
use geometry::*;
use model::*;
pub(crate) use share::send_png;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    Boards,
    Page(Operation, u64),
    Ink,
    Shapes,
    Keys,
    Share,
    Report,
}
struct Queued {
    mode: Mode,
    edit: Edit,
    draft: Option<(Item, Entity<TextInput>)>,
}

pub(crate) struct Panel {
    scope: Scope,
    // Session token only changes on page/epoch/access transitions. The shorter-lived
    // request id changes for every HTTP operation, including five-second refreshes.
    token: u64,
    request: u64,
    sending: bool,
    fetching: bool,
    switching: bool,
    revalidating: bool,
    focus_on_open: Rc<Cell<bool>>,
    pending: bool,
    queue: VecDeque<Queued>,
    error: Option<&'static str>,
    data: Option<Board>,
    focus: FocusHandle,
    view: Rc<Cell<Viewport>>,
    camera: Camera,
    gesture: Option<Gesture>,
    space: bool,
    tool: Tool,
    options: Options,
    selected: Vec<String>,
    history: History,
    menu: Option<Menu>,
    field: Option<Entity<TextInput>>,
    typing: Option<Item>,
    styling: Option<(Item, Options)>,
    hidden: HashSet<String>,
    report_by: String,
    report_hide: bool,
    reporting: bool,
    images: media::Images,
    exporting: bool,
    share_epoch: u64,
    link: Option<String>,
}

impl Panel {
    fn new(scope: Scope, focus: FocusHandle) -> Self {
        Self {
            scope,
            focus,
            token: next_request_epoch(),
            request: 0,
            sending: false,
            fetching: false,
            switching: false,
            revalidating: false,
            focus_on_open: Rc::new(Cell::new(true)),
            pending: false,
            queue: VecDeque::new(),
            error: None,
            data: None,
            view: Rc::new(Cell::new(Viewport::default())),
            camera: Camera::default(),
            gesture: None,
            space: false,
            tool: Tool::Draw(Kind::Pen),
            options: Options::default(),
            selected: vec![],
            history: History::default(),
            menu: None,
            field: None,
            typing: None,
            styling: None,
            hidden: HashSet::new(),
            report_by: String::new(),
            report_hide: true,
            reporting: false,
            images: media::Images::default(),
            exporting: false,
            share_epoch: 0,
            link: None,
        }
    }
    fn reset_editor(&mut self, cx: &mut gpui::App) {
        self.images.release(cx);
        let mut clean = Self::new(self.scope.clone(), self.focus.clone());
        clean.request = self.request;
        clean.view = self.view.clone();
        *self = clean;
    }
    fn set_snapshot(&mut self, board: Board, cx: &mut gpui::App) {
        if self.data.as_ref().is_none_or(|old| !old.same_editor(&board)) {
            self.reset_editor(cx);
            if !board.access.write {
                self.tool = Tool::Select;
            }
            self.hidden = panels::load_hidden(&self.scope, &board);
        } else {
            if matches!(self.menu, Some(Menu::Page(Operation::Clear | Operation::Drop, rev)) if rev != board.revision) {
                self.close_menu();
            }
            if matches!(self.menu, Some(Menu::Share))
                && self.data.as_ref().is_some_and(|b| b.revision != board.revision)
            {
                self.link = None;
            }
            self.selected.retain(|id| {
                board.objects.iter().any(|o| &o.id == id)
                    || self.queue.iter().any(|q| q.edit.after.iter().any(|o| &o.id == id))
            });
            if let Some(g) = &self.gesture {
                if g.before
                    .iter()
                    .chain(g.preview.before.iter())
                    .any(|o| !board.objects.contains(o))
                {
                    self.gesture = None;
                    self.error = Some("roomActivities.conflict");
                }
            }
            if !board.access.attach {
                self.images.cancel_uploads();
                self.link = None;
            }
            if self.error == Some("roomActivities.loadFailed") {
                self.error = None;
            }
        }
        self.data = Some(board);
    }
    fn busy(&self) -> bool {
        self.sending || self.switching || self.revalidating || !self.queue.is_empty()
    }
    fn visible(&self) -> Vec<Item> {
        self.data
            .iter()
            .flat_map(|b| b.objects.iter())
            .filter(|o| !self.hidden.contains(&o.id))
            .cloned()
            .collect()
    }
    fn picked(&self) -> Vec<Item> {
        self.data
            .iter()
            .flat_map(|b| b.objects.iter())
            .filter(|o| self.selected.contains(&o.id) && !self.hidden.contains(&o.id))
            .cloned()
            .collect()
    }
    fn displayed(&self) -> Vec<Item> {
        let mut items = self.visible();
        for q in &self.queue {
            q.edit.overlay(&mut items);
        }
        if let Some(g) = &self.gesture {
            g.preview.overlay(&mut items);
        }
        if let Some((original, opts)) = &self.styling {
            if let Some(o) = items.iter_mut().find(|o| *o == original) {
                opts.apply(o);
                art::fit_text(o);
            }
        }
        if let Some(typing) = &self.typing {
            items.retain(|o| o.id != typing.id);
        }
        items
    }
    fn cancel_export(&mut self) {
        self.exporting = false;
        self.share_epoch = next_request_epoch();
        self.link = None;
    }
    fn close_menu(&mut self) {
        if self.menu == Some(Menu::Share) {
            self.cancel_export();
        }
        self.menu = None;
        self.styling = None;
        if self.typing.is_none() {
            self.field = None;
        }
    }
    fn choose(&mut self, tool: Tool) {
        if self.data.as_ref().is_some_and(|b| tool.allowed(b.access.write)) {
            self.close_menu();
            self.gesture = None;
            self.tool = tool;
            self.selected.clear();
        }
    }
    fn commit_text(&mut self, cx: &gpui::App) -> bool {
        let (Some(original), Some(field), Some(board)) = (self.typing.clone(), self.field.clone(), self.data.as_ref())
        else {
            return false;
        };
        let text = field.read(cx).text().trim().to_owned();
        let current = board.objects.iter().find(|item| item.id == original.id);
        let mut selected = original.id.clone();
        if text.is_empty() {
            selected.clear();
        } else if text != original.text
            && !current.is_some_and(|o| o.kind == original.kind && o.editable(&board.access) && o.text == text)
        {
            // Another participant can move a note while its owner types.
            // Preserve their geometry, but never overwrite a concurrent text edit.
            let base = if original.v == 0 {
                original
            } else {
                let Some(saved) =
                    current.filter(|o| o.kind == original.kind && o.editable(&board.access) && o.text == original.text)
                else {
                    self.error = Some("roomActivities.conflict");
                    return false;
                };
                saved.clone()
            };
            let mut item = base.clone();
            item.text = text;
            art::fit_text(&mut item);
            let edit = Edit {
                before: if base.v > 0 { vec![base.clone()] } else { vec![] },
                after: vec![item],
            };
            if !self.queue_edit(edit, Mode::Normal) {
                return false;
            }
            if let Some(q) = self.queue.back_mut() {
                q.draft = Some((base, field));
            }
        }
        self.typing = None;
        self.field = None;
        self.choose(Tool::Select);
        if !selected.is_empty() {
            self.selected.push(selected);
        }
        true
    }
    fn reject_front(&mut self) {
        let Some((item, field)) = self.queue.pop_front().and_then(|q| q.draft) else {
            return;
        };
        if self.typing.is_none() && self.gesture.is_none() && self.menu.is_none() {
            self.selected.clear();
            self.typing = Some(item);
            self.field = Some(field);
        }
    }
    fn queue_edit(&mut self, edit: Edit, mode: Mode) -> bool {
        if edit.empty() || self.switching || self.revalidating {
            return false;
        }
        let Some(board) = self.data.as_ref() else { return false };
        if self.queue.len() >= 64
            || (self.sending && self.queue.is_empty())
            || (!self.queue.is_empty() && (mode != Mode::Normal || !edit.before.is_empty()))
            || board.edit(&edit).is_none()
            || self
                .queue
                .iter()
                .map(|q| q.edit.after.len().saturating_sub(q.edit.before.len()))
                .sum::<usize>()
                + board.objects.len()
                + edit.after.len()
                > MAX_OBJECTS + edit.before.len()
        {
            self.error = Some("roomActivities.conflict");
            return false;
        }
        self.error = None;
        self.link = None;
        self.queue.push_back(Queued {
            mode,
            edit,
            draft: None,
        });
        true
    }
}

impl HomeView {
    fn voice_board_scope(&self) -> Option<Scope> {
        if self.voice.status != crate::voice::VoiceStatus::Joined
            || !self.tools_online()
            || self.server_settings.is_some()
        {
            return None;
        }
        let guild = self.voice.guild_id.as_deref()?;
        let room = self.voice.channel_id.as_deref()?;
        let data = self.data()?;
        if !data.guilds.iter().any(|g| g.id == guild) {
            return None;
        }
        let channel = self.current_room(guild, room)?;
        if channel.channel_type != "voice"
            || channel.parent_id.is_some()
            || channel.is_nsfw
            || ![
                crate::permissions::VIEW_CHANNEL,
                crate::permissions::CONNECT,
                crate::permissions::USE_ACTIVITIES,
                crate::chat::message_policy::READ_MESSAGE_HISTORY,
            ]
            .into_iter()
            .all(|bit| self.room_mask(guild, &channel, bit))
        {
            return None;
        }
        let scope = Scope {
            user: data.me.id,
            generation: self.realtime.generation,
            guild: guild.into(),
            room: room.into(),
        };
        scope.path()?;
        Some(scope)
    }

    pub(crate) fn voice_board_available(&self) -> bool {
        self.voice_board_scope().is_some()
    }
    fn shared_scope_valid(&self, scope: &Scope) -> bool {
        self.voice_board_scope().as_ref() == Some(scope)
    }
    pub(crate) fn tuval_ready(&self) -> bool {
        self.guild_shared
            .as_ref()
            .is_some_and(|p| p.data.is_some() && !p.revalidating && self.shared_scope_valid(&p.scope))
    }
    pub(crate) fn close_shared(&mut self, cx: &mut Context<Self>) {
        if let Some(mut old) = self.guild_shared.take() {
            old.images.release(cx);
        }
        if self
            .message_ui
            .emoji_picker
            .as_ref()
            .is_some_and(|p| matches!(p.source, Source::Tuval(_)))
        {
            self.close_emoji_picker(cx);
        }
        if self.forward.as_ref().is_some_and(|s| s.tuval.is_some()) {
            self.close_forward(cx);
        }
        cx.notify();
    }
    pub(crate) fn open_voice_board(&mut self, cx: &mut Context<Self>) {
        let Some(scope) = self.voice_board_scope() else { return };
        if self.guild_shared.as_ref().is_some_and(|p| p.scope == scope) {
            return;
        }
        self.guild_shared = Some(Box::new(Panel::new(scope, cx.focus_handle())));
        self.fetch_shared(None, None, cx);
    }

    pub(crate) fn guild_shared_event(&mut self, kind: &str, data: &Value, cx: &mut Context<Self>) {
        let Some(panel) = self.guild_shared.as_mut() else {
            return;
        };
        if crate::wire::id(&data["guild_id"]).is_some_and(|g| g != panel.scope.guild) {
            return;
        }
        match kind.strip_prefix("guild_").unwrap_or(kind) {
            "activity_changed" if data["activity"].as_str().is_none_or(|kind| kind == "board") => {
                if panel.error == Some("roomActivities.unavailable") {
                    return;
                }
                if panel.sending || panel.fetching {
                    panel.pending = true;
                    return;
                }
            }
            "tools_changed"
            | "channel_updated"
            | "channel_deleted"
            | "channel_delete"
            | "channel_permissions_updated"
            | "permissions_updated"
            | "permission_created"
            | "permission_updated"
            | "permission_deleted"
            | "category_permission_updated"
            | "category_permissions_updated"
            | "category_updated"
            | "category_deleted"
            | "member_role_changed"
            | "member_timeout_updated"
            | "member_left"
            | "member_removed"
            | "member_banned"
            | "member_updated"
            | "role_update"
            | "role_updated"
            | "role_delete"
            | "role_deleted"
            | "ownership_transferred"
            | "resumed"
            | "app_resumed" => {
                // Hide the private surface during permission checks. A role event for another
                // member must not discard an unsent drawing, typed note or local history.
                let page = panel.data.as_ref().map(|b| b.page.id.clone());
                panel.revalidating = true;
                panel.cancel_export();
                panel.gesture = None;
                panel.space = false;
                panel.images.cancel_uploads();
                if panel.sending {
                    panel.pending = true;
                    cx.notify();
                    return;
                }
                self.fetch_shared(None, page, cx);
                return;
            }
            "deleted" | "delete" if matches!(kind, "guild_deleted" | "guild_delete") => {
                self.close_shared(cx);
                return;
            }
            _ => return,
        }
        self.fetch_shared(None, None, cx);
    }

    fn tuval_flush(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.guild_shared.as_mut() else { return };
        cx.notify();
        if p.sending || p.revalidating {
            return;
        }
        let (Some(board), Some(q)) = (p.data.as_ref(), p.queue.front()) else {
            return;
        };
        let command = board
            .edit(&q.edit)
            .and_then(|body| p.images.with_uploads(board, &q.edit, body));
        if let Some(body) = command {
            self.fetch_shared(Some(body), None, cx);
        } else {
            p.error = Some("roomActivities.failed");
            p.reject_front();
            self.fetch_shared(None, None, cx);
        }
    }

    fn fetch_shared(&mut self, body: Option<Value>, target: Option<String>, cx: &mut Context<Self>) {
        let Some(panel) = self.guild_shared.as_ref() else {
            return;
        };
        if !self.shared_scope_valid(&panel.scope) {
            self.close_shared(cx);
            return;
        }
        let scope = panel.scope.clone();
        let panel = self.guild_shared.as_mut().unwrap();
        let saving = body.is_some();
        if panel.sending || (!saving && panel.fetching && target.is_none()) {
            return;
        }
        let page = if saving {
            None
        } else {
            target
                .as_deref()
                .or_else(|| panel.data.as_ref().map(|b| b.page.id.as_str()))
        };
        let Some(path) = scope.route(page) else { return };
        let request = next_request_epoch();
        panel.request = request;
        panel.sending = saving;
        panel.fetching = !saving;
        panel.switching = target.is_some() || body.as_ref().is_some_and(|command| command["action"] != "edit");
        if !saving {
            panel.pending = false;
        }
        if saving || panel.data.is_none() || panel.revalidating {
            panel.error = None;
        }
        let user = scope.user;
        cx.notify();
        self.run_in_background(
            move |api| {
                let method = if saving { Method::POST } else { Method::GET };
                let timeout = Duration::from_secs(if saving { 25 } else { 12 });
                let value = api.silent_json_with_timeout::<Value>(method, &path, body.as_ref(), Some(timeout))?;
                Ok(Board::read(value, user))
            },
            move |this, result, cx| {
                let Some(p) = this.guild_shared.as_ref() else { return };
                if !scope.current(Some(&p.scope), request, p.request, true) {
                    return;
                }
                if !this.shared_scope_valid(&scope) {
                    this.close_shared(cx);
                    return;
                }
                let p = this.guild_shared.as_mut().unwrap();
                p.sending = false;
                p.fetching = false;
                p.switching = false;
                let mut reload = std::mem::take(&mut p.pending);
                match result {
                    Ok(Some(snapshot)) => {
                        if !saving {
                            p.revalidating = false;
                        }
                        if saving && p.data.as_ref().is_some_and(|b| b.same_editor(&snapshot)) {
                            if let Some(q) = p.queue.pop_front() {
                                p.history.remember(q.mode, &q.edit, &snapshot.objects);
                            }
                        }
                        p.set_snapshot(snapshot, cx);
                    }
                    failure => {
                        let status = failure.err().and_then(|e| e.status);
                        if matches!(status, Some(401 | 403 | 404)) {
                            p.reset_editor(cx);
                            p.error = Some("roomActivities.unavailable");
                            cx.notify();
                            return;
                        }
                        if saving {
                            p.reject_front();
                            reload = true;
                        }
                        p.error = Some(if status == Some(409) {
                            "roomActivities.conflict"
                        } else if p.data.is_none() || p.revalidating {
                            "roomActivities.loadFailed"
                        } else {
                            "roomActivities.failed"
                        });
                    }
                }
                cx.notify();
                let queued = !p.queue.is_empty() && !p.revalidating;
                if !p.revalidating {
                    this.tuval_fetch_images(cx);
                }
                if reload {
                    this.fetch_shared(None, None, cx);
                } else if queued {
                    this.tuval_flush(cx);
                } else {
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(Duration::from_secs(5)).await;
                        let _ = this.update(cx, |this, cx| {
                            if this
                                .guild_shared
                                .as_ref()
                                .is_some_and(|p| p.request == request && p.scope == scope)
                            {
                                this.fetch_shared(None, None, cx);
                            }
                        });
                    })
                    .detach();
                }
            },
            cx,
        );
    }

    /// The common voice-app surface owns the close button and participant strip.
    pub(crate) fn shared_guild_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let mut p = self.guild_shared.take()?;
        if !self.shared_scope_valid(&p.scope) {
            p.images.release(cx);
            return None;
        }
        let body = self.tuval_body(&p, cx);
        self.guild_shared = Some(p);
        Some(body)
    }
}
