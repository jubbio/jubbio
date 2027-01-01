//! Scheduled events and the temporary server projection. The signed-in session's
//! dialog and reminder requests use separate response generations.
use crate::{
    app_api::AppApi,
    home::{Fetch, HomeView},
    i18n::{format as translate, tr},
    input::TextInput,
    navigation::next_request_epoch,
    theme::Theme,
    ui::{
        dialog::{dialog_title, Dialog},
        Button, ButtonSize, ButtonVariant,
    },
};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString};
use reqwest::Method;
use serde_json::Value;
mod model;
use model::*;
mod events;
mod schedule;
#[cfg(debug_assertions)]
mod bench;

#[derive(Default)]
pub(crate) struct State {
    panel: Option<Panel>,
    pub(crate) role: Option<crate::discover::Guest>,
    reminders: Snapshot<Agenda>,
    dismissing: Option<u64>,
    timer: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EventSave {
    Writing(u64),
    RefreshingList,
}

struct Panel {
    guild: String,
    viewer: i64,
    opened: bool,
    content: Snapshot<Agenda>,
    saving: Option<EventSave>,
    error: Option<&'static str>,
    edit: Option<EventEditor>,
    cancel: Option<Revision>,
}

impl Panel {
    fn finish_reload(&mut self, token: u64, result: Option<Agenda>) -> bool {
        if !self.content.finish(token, result) {
            return false;
        }
        if self.saving == Some(EventSave::RefreshingList) {
            self.saving = None;
        }
        true
    }
}

struct EventEditor {
    channel: String,
    room_open: bool,
    title: Entity<TextInput>,
    description: Entity<TextInput>,
    date: String,
    calendar: Option<schedule::Picker>,
    revision: Option<Revision>,
}

fn send(api: AppApi, request: Request) -> Result<Value, crate::api::ApiError> {
    match request {
        Request::Put(path, body) => api.silent_json(Method::PUT, &path, Some(&body)),
        Request::Post(path, body) => api.silent_json(Method::POST, &path, Some(&body)),
        Request::Delete(path) => api.silent_json(Method::DELETE, &path, None),
    }
}

fn note(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .text_size(px(13.))
        .line_height(px(19.))
        .text_color(Theme::text_secondary())
        .child(text.into())
}

fn field(
    value: &str,
    placeholder: &'static str,
    limit: usize,
    multi: bool,
    cx: &mut Context<HomeView>,
) -> Entity<TextInput> {
    let input = cx.new(|cx| {
        let field = TextInput::new(placeholder, false, cx).with_max_len(limit).with_inline_emojis();
        let mut field = if multi { field.with_growing_multiline() } else { field };
        field.set_text(value, cx);
        field
    });
    cx.subscribe(&input, |_, _, _: &crate::input::Edited, cx| cx.notify()).detach();
    input
}

impl State {
    pub(crate) fn owns_event_input(&self, input: &Entity<TextInput>) -> bool {
        self.panel.as_ref().filter(|panel| panel.opened)
            .filter(|panel| panel.saving.is_none() && panel.content.data.as_ref().is_some_and(|agenda| agenda.can_manage))
            .and_then(|panel| panel.edit.as_ref())
            .is_some_and(|edit| input == &edit.title || input == &edit.description)
    }
}

fn actions() -> gpui::Div {
    div().flex().items_center().flex_wrap().gap(px(8.))
}

fn column() -> gpui::Div {
    div().w_full().flex().flex_col().gap(px(10.))
}

fn action(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    busy: bool,
    cb: impl Fn(&mut HomeView, &mut Context<HomeView>) + 'static,
    cx: &mut Context<HomeView>,
) -> Button {
    let id: SharedString = id.into();
    Button::new(id, label)
        .size(ButtonSize::Sm)
        .variant(ButtonVariant::Secondary)
        .disabled(busy)
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            cb(this, cx);
        }))
}

impl HomeView {
    fn suggestions_online(&self) -> bool {
        self.realtime.snapshot_ready
            && self.realtime.error.is_none()
            && self.realtime.status == crate::gateway::ConnectionStatus::Connected
            && self.data().is_some()
    }

    fn suggestions_allowed(&self, panel: &Panel) -> bool {
        self.channel_sidebar_guild().as_ref() == Some(&panel.guild) && !self.has_server_preview()
            && self.data().is_some_and(|d| d.me.id == panel.viewer)
    }

    fn watch_guild_events(&mut self, cx: &mut Context<Self>) {
        if self.guild_suggestions.panel.is_some() || self.has_server_preview() || !self.suggestions_online() {
            return;
        }
        let Some(guild) = self.channel_sidebar_guild().filter(|guild| id(guild).is_some()) else { return };
        let Some(viewer) = self.data().map(|d| d.me.id) else { return };
        let panel = Panel {
            guild,
            viewer,
            opened: false,
            content: Snapshot::default(),
            saving: None,
            error: None,
            edit: None,
            cancel: None,
        };
        if !self.suggestions_allowed(&panel) {
            return;
        }
        self.guild_suggestions.panel = Some(panel);
        self.suggestions_reload(true, cx);
    }

    fn suggestions_show(&mut self, guild: String, cx: &mut Context<Self>) {
        let Some(panel) = self.guild_suggestions.panel.as_ref().filter(|p| p.guild == guild && self.suggestions_allowed(p)) else { return };
        if panel.content.failed {
            self.suggestions_reload(true, cx);
            cx.notify();
            return;
        }
        let create = panel.content.data.as_ref().is_some_and(|a| a.can_manage && a.events.is_empty());
        if let Some(panel) = self.guild_suggestions.panel.as_mut() {
            panel.opened = true;
        }
        if create {
            self.event_edit(None, cx);
        }
        self.poll_guild_events(cx);
        cx.notify();
    }

    fn hide_guild_events(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = self.guild_suggestions.panel.as_mut() {
            panel.opened = false;
            panel.edit = None;
            panel.cancel = None;
            panel.error = None;
        }
        cx.notify();
    }

    fn poll_guild_events(&mut self, cx: &mut Context<Self>) {
        if self.guild_suggestions.panel.as_ref().is_some_and(|p| !p.content.loading) {
            self.suggestions_reload(false, cx);
        }
    }

    // A focus change supersedes an in-flight read without revoking access.
    // Reminders, unlike the sidebar row, must always be current on return.
    pub(crate) fn refresh_guild_events_on_focus(&mut self, cx: &mut Context<Self>) {
        if self.guild_suggestions.timer && self.suggestions_online() {
            self.suggestions_reload(false, cx);
            self.refresh_event_reminders(true, cx);
            cx.notify();
        }
    }

    fn suggestions_reload(&mut self, invalidate: bool, cx: &mut Context<Self>) {
        let online = self.suggestions_online();
        let Some(panel) = self.guild_suggestions.panel.as_mut() else {
            return;
        };
        // Only an access recheck may interrupt a write. Its response is
        // authoritative even if the in-flight save resolves afterwards.
        if !invalidate && matches!(panel.saving, Some(EventSave::Writing(_))) {
            return;
        }
        let token = next_request_epoch();
        panel.content.begin(token, invalidate);
        if !online {
            panel.finish_reload(token, None);
            return;
        }
        let guild = &panel.guild;
        let path = format!("/api/v1/guilds/{guild}/events");
        self.run_in_background(
            move |api| api.silent_json::<Agenda>(Method::GET, &path, None),
            move |this, result, cx| {
                let Some(panel) = this.guild_suggestions.panel.as_mut() else {
                    return;
                };
                let denied = result.as_ref().is_err_and(|e| matches!(e.status, Some(401 | 403 | 404)));
                let result = result.ok().map(|mut data| {
                    data.events.retain(|e| e.guild_id == panel.guild && id(&e.id).is_some() && id(&e.channel_id).is_some());
                    data
                });
                if !panel.finish_reload(token, result) {
                    return;
                }
                if (panel.edit.is_some() || panel.cancel.is_some()) && (denied || panel.content.data.as_ref().is_some_and(|a| {
                    let version = panel.edit.as_ref().and_then(|e| e.revision.as_ref()).or(panel.cancel.as_ref());
                    !a.can_manage || version.is_some_and(|v| a.lookup(&panel.guild, v).is_none())
                })) {
                    panel.edit = None;
                    panel.cancel = None;
                    panel.error = Some("guildEvents.changed");
                }
                cx.notify();
            },
            cx,
        );
    }

    fn suggestions_save(&mut self, request: Option<Request>, cx: &mut Context<Self>) {
        let Some(p) = self.guild_suggestions.panel.as_ref() else {
            return;
        };
        if p.saving.is_some() || p.content.data.is_none() || !self.suggestions_online() || !self.suggestions_allowed(p)
        {
            return;
        }
        let panel = self.guild_suggestions.panel.as_mut().unwrap();
        let Some(request) = request else {
            panel.error = Some("guildEvents.invalid");
            cx.notify();
            return;
        };
        let token = next_request_epoch();
        panel.saving = Some(EventSave::Writing(token));
        panel.error = None;
        cx.notify();
        self.run_in_background(
            move |api| send(api, request),
            move |this, result, cx| {
                let Some(p) = this
                    .guild_suggestions
                    .panel
                    .as_mut()
                    .filter(|p| p.saving == Some(EventSave::Writing(token)))
                else {
                    return;
                };
                // Attendance changes don't revoke access. Keep the cards and scroll position
                // until the server confirms the new preferences, with repeat clicks blocked.
                let refresh_list = result.is_ok() && p.edit.is_none() && p.cancel.is_none();
                p.saving = refresh_list.then_some(EventSave::RefreshingList);
                match result {
                    Ok(_) => {
                        p.edit = None;
                        p.cancel = None;
                    }
                    Err(error) => {
                        let key = event_error(error.status, error.code.as_deref());
                        p.error = p.opened.then_some(key);
                        if key != "guildEvents.changed" {
                            cx.notify();
                            return;
                        }
                        p.edit = None;
                        p.cancel = None;
                    }
                }
                this.suggestions_reload(!refresh_list, cx);
                this.refresh_event_reminders(true, cx);
                cx.notify();
            },
            cx,
        )
    }

    fn suggestions_back(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = &mut self.guild_suggestions.panel {
            if panel.saving.is_some() {
                return;
            }
            if panel.edit.is_some() && panel.content.data.as_ref().is_some_and(|a| a.events.is_empty()) {
                panel.opened = false;
            }
            panel.edit = None;
            panel.cancel = None;
            panel.error = None;
            cx.notify();
        }
    }

    // Both selectors use the same field surface as channel names. The menu is
    // painted by Dialog::foreground, so opening it never reflows the form.
    fn suggestions_pick_room(
        &self,
        rooms: &[Room],
        selected: &str,
        placeholder: &'static str,
        open: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let choice = rooms.iter().find(|room| room.id == selected);
        let busy = self.guild_suggestions.panel.as_ref().is_none_or(|p| p.saving.is_some());
        let button = div()
            .id("event-room")
            .debug_selector(|| "event-room".into())
            .relative()
            .flex()
            .w_full()
            .h(px(44.))
            .px(px(10.))
            .gap(px(8.))
            .items_center()
            .rounded(px(8.))
            .bg(crate::ui::field_surface::field_background(open, false))
            .children(crate::ui::field_surface::field_rings(open, false))
            .child(crate::ui::anchor::surface_probe("event-room"))
            .when(!busy, |b| jubbio_ui::focus::tabbable(b).cursor_pointer().hover(|s| s.bg(Theme::interactive_hover())))
            .when(busy, |b| b.opacity(0.5))
            .child(crate::ui::icon(
                crate::server::channel_type_icon(choice.map_or("text", |room| room.kind.as_str())),
                20., Theme::text_muted(),
            ))
            .child(div().flex_1().min_w_0().truncate().text_size(px(13.)).text_color(Theme::text_primary())
                .child(events::event_text(choice.map_or(placeholder, |room| room.name.as_str()), "chosen-room", cx)))
            .child(crate::ui::icon(
                if open { "icons/lucide-chevron-up.svg" } else { "icons/lucide-chevron-down.svg" },
                16., Theme::text_muted(),
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(edit) = this.guild_suggestions.panel.as_mut()
                    .filter(|p| p.saving.is_none()).and_then(|p| p.edit.as_mut()) {
                    edit.room_open = !edit.room_open;
                    edit.calendar = None;
                    cx.notify();
                }
            }));
        button.into_any_element()
    }

    fn event_room_options(&self, rooms: &[Room], selected: &str, cx: &mut Context<Self>) -> AnyElement {
        let mut options = div().flex().flex_col().w_full().gap(px(2.));
        for room in rooms {
            let active = room.id == selected;
            let id = room.id.clone();
            options = options.child(
                div()
                    .id(SharedString::from(format!("schedule-room-{id}")))
                    .debug_selector(|| format!("schedule-room-{id}"))
                    .flex_none()
                    .cursor_pointer()
                    .rounded(px(6.))
                    .px(px(10.))
                    .py(px(8.))
                    .text_color(Theme::text_primary())
                    .when(active, |d| {
                        d.bg(Theme::accent_subtle()).text_color(Theme::accent_primary_text())
                    })
                    .hover(|s| s.bg(Theme::interactive_hover()))
                    .text_size(px(13.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(crate::ui::icon(
                        crate::server::channel_type_icon(&room.kind),
                        16.,
                        Theme::text_secondary(),
                    ))
                    .child(div().flex_1().min_w_0().truncate().child(events::event_text(&room.name, &id, cx)))
                    .when(active, |row| {
                        row.child(crate::ui::icon(
                            crate::ui::action_icons::CHECK,
                            15.,
                            Theme::accent_primary_text(),
                        ))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(p) = this.guild_suggestions.panel.as_mut().filter(|p| p.saving.is_none()) {
                            if let Some(edit) = p.edit.as_mut() {
                                edit.channel.clone_from(&id);
                                edit.room_open = false;
                                p.error = None;
                                cx.notify();
                            }
                        }
                    })),
            );
        }
        options.p(px(4.)).into_any_element()
    }

    fn dismiss_event_menu(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(edit) = self.guild_suggestions.panel.as_mut().and_then(|p| p.edit.as_mut()) else { return false };
        if !edit.room_open && edit.calendar.is_none() { return false; }
        edit.room_open = false;
        edit.calendar = None;
        cx.notify();
        true
    }

    // Start polling only for an authenticated, connected snapshot. A gateway
    // stop resets State, and the old task cannot run in the next generation.
    pub(crate) fn guild_suggestion_layer(&mut self, window: &gpui::Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.guild_suggestions.timer && self.suggestions_online() {
            self.guild_suggestions.timer = true;
            self.refresh_event_reminders(false, cx);
            let generation = self.realtime.generation;
            cx.spawn(async move |this, cx| {
                let mut step = 0u8;
                loop {
                    gpui::Timer::after(std::time::Duration::from_secs(5)).await;
                    step = (step + 1) % 12;
                    let keep = this.update(cx, |this, cx| {
                        if this.realtime.generation != generation || !this.guild_suggestions.timer {
                            return false;
                        }
                        if this.suggestions_online() {
                            if step == 0
                                || step % 3 == 0 && this
                                    .guild_suggestions
                                    .reminders
                                    .data
                                    .as_ref()
                                    .is_some_and(|a| !a.events.is_empty())
                            {
                                this.refresh_event_reminders(false, cx);
                            }
                            if step % 4 == 0 {
                                this.refresh_discovery_guest(None, false, cx);
                            }
                            if step == 0 {
                                this.poll_guild_events(cx);
                            }
                        }
                        true
                    });
                    if !matches!(keep, Ok(true)) {
                        break;
                    }
                }
            })
            .detach();
        }
        if self
            .guild_suggestions
            .panel
            .as_ref()
            .is_some_and(|p| !self.suggestions_allowed(p))
        {
            self.guild_suggestions.panel = None;
        }
        self.watch_guild_events(cx);
        let Some(panel) = self.guild_suggestions.panel.as_ref().filter(|p| p.opened) else {
            return self.guild_event_reminder(cx);
        };
        let busy = panel.saving.is_some();
        let can_dismiss = !busy || (panel.edit.is_none() && panel.cancel.is_none());
        let header = self.guild_event_header(panel, cx);
        let footer = self.guild_event_footer(panel, cx);
        let menu = self.event_menu(panel, cx);
        let mut body = column().gap(px(12.)).px(px(20.)).pb(px(20.));
        if let Some(key) = panel.error.or(panel.content.failed.then_some("guildEvents.failed")) {
            body = body.child(
                note(tr(key)).rounded(px(10.)).px(px(12.)).py(px(10.))
                    .bg(crate::theme::alpha(Theme::status_error(), 0.1))
                    .text_color(Theme::status_error()),
            );
        }
        body = match &panel.content.data {
            Some(data) => body.child(self.guild_event_list(panel, data, window, cx)),
            None if panel.content.failed => body.child(actions().child(action(
                "guild-panel-retry", tr("guildEvents.retry"), panel.content.loading || busy,
                |this, cx| {
                    if let Some(p) = this.guild_suggestions.panel.as_mut() {
                        p.error = None;
                    }
                    this.suggestions_reload(true, cx);
                    cx.notify();
                }, cx,
            ).icon("icons/solar-refresh-bold-duotone.svg"))),
            None => body.child(note(tr("common.loading")).py(px(16.)).text_center()),
        };
        let view = cx.entity();
        Some(
            Dialog::new("guild-suggestions")
                .priority(280)
                .max_width(580.)
                .corner_radius(16.)
                .dismiss_on_click()
                .show_close(can_dismiss)
                .on_dismiss(move |_, cx| {
                    if can_dismiss {
                        view.update(cx, |this, cx| {
                            if !this.dismiss_event_menu(cx) {
                                this.hide_guild_events(cx);
                            }
                        })
                    }
                })
                .header(header)
                .child(body)
                .when_some(footer, |dialog, footer| dialog.footer(footer))
                .when_some(menu, |dialog, menu| dialog.foreground(menu))
                .into_any_element(),
        )
    }

    pub(crate) fn guild_suggestion_change(&mut self, kind: &str, data: &Value, cx: &mut Context<Self>) {
        let event = kind.strip_prefix("guild_").unwrap_or(kind);
        if event == "trophy_changed" {
            if let Some(guild) = crate::wire::id(&data["guild_id"]) {
                self.refresh_trophy_catalog(&guild, cx);
                self.stores.profiles.trophies_changed(&guild);
                self.ensure_open_profile_sections(cx);
            }
            return;
        }
        if !matches!(
            event,
            "events_changed"
                | "tools_changed"
                | "app_resumed"
                | "resumed"
                | "permission_created"
                | "permission_updated"
                | "permission_deleted"
                | "permissions_updated"
                | "permissions_update"
                | "category_permission_updated"
                | "member_role_changed"
                | "member_updated"
                | "member_update"
                | "member_left"
                | "member_removed"
                | "member_banned"
                | "channel_updated"
                | "channel_created"
                | "channel_deleted"
                | "channel_update"
                | "channel_delete"
                | "category_updated"
                | "category_created"
                | "category_deleted"
                | "role_created"
                | "role_updated"
                | "role_deleted"
                | "role_create"
                | "role_update"
                | "role_delete"
                | "ownership_transferred"
                | "delete"
                | "deleted"
                | "updated"
                | "connection"
        ) {
            return;
        }
        if event.starts_with("member_")
            && crate::wire::id(&data["user_id"])
                .is_some_and(|user| self.data().is_some_and(|d| d.me.id.to_string() != user))
        {
            return;
        }
        let guild = crate::wire::id(&data["guild_id"]);
        if event != "events_changed" {
            self.refresh_discovery_guest(guild.as_deref(), true, cx);
        }
        let relevant = |key: &str| guild.as_deref().is_none_or(|id| key == id);
        if self
            .guild_suggestions
            .panel
            .as_ref()
            .is_some_and(|p| relevant(&p.guild))
        {
            // An event edit or a return to the app keeps the authorised row.
            // Access events and websocket reconnects still clear it immediately.
            self.suggestions_reload(!matches!(event, "events_changed" | "app_resumed"), cx);
        }
        let reminders = &self.guild_suggestions.reminders;
        if self.guild_suggestions.timer
            && (matches!(event, "events_changed" | "app_resumed" | "resumed" | "connection")
                || reminders.loading
                || reminders
                    .data
                    .as_ref()
                    .is_some_and(|a| a.events.iter().any(|e| relevant(&e.guild_id))))
        {
            self.refresh_event_reminders(true, cx);
        }
        cx.notify();
    }
}
