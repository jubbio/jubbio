//! Per-account, per-guild administration settings. Every authority decision
//! is rechecked by community-service; this state is only for presentation.
use crate::{
    home::{Fetch, HomeView},
    i18n::{format as translate, tr},
    input::{Edited, TextInput},
    navigation::next_request_epoch,
    theme::Theme,
    ui::{
        dialog::{dialog_title, Dialog},
        Button, ButtonSize, ButtonVariant,
    },
};
use gpui::{div, prelude::*, px, AnyElement, ClipboardItem, Context, Entity, SharedString};
use reqwest::Method;
use serde_json::{json, Value};
use std::collections::HashMap;
mod model;
pub(crate) use model::{Room, RoleDraft, RoleUpdate, secondary_rgb, show_role_grants};
use model::*;
mod display;
mod grant;
mod options;
mod owner_settings;
pub(crate) use display::{ban_active, ban_deadline, ban_timestamp, styled_name};

#[derive(Default)]
pub(crate) struct State {
    guild: String,
    account: i64,
    request: u64,
    data: Option<Tools>,
    failure: bool,
    loading: bool,
    pins: Pins,
    ban_timer: Option<u64>,
    dialog: Option<Panel>,
    saving_preference: Option<u64>,
    preference_draft: Option<(u64, PreferenceChange)>,
    preference_error: Option<(u64, &'static str)>,
}

struct Panel {
    grant: grant::Grant,
    token: u64,
    saving: bool,
    error: Option<&'static str>,
}
pub(crate) fn column() -> gpui::Div {
    div().w_full().flex().flex_col().gap(px(12.))
}
pub(crate) fn row() -> gpui::Div {
    div().flex().flex_wrap().items_center().gap(px(8.))
}
pub(crate) fn note(value: impl Into<SharedString>) -> gpui::Div {
    div()
        .text_size(px(13.))
        .line_height(px(19.))
        .text_color(Theme::text_secondary())
        .child(value.into())
}
pub(crate) fn button(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    disabled: bool,
    run: impl Fn(&mut HomeView, &mut Context<HomeView>) + 'static,
    cx: &mut Context<HomeView>,
) -> Button {
    let key: SharedString = id.into();
    Button::new(key, text)
        .size(ButtonSize::Sm)
        .variant(ButtonVariant::Secondary)
        .disabled(disabled)
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            run(this, cx);
        }))
}
/// Themed actions need one hover style for their icon, label and background.
pub(crate) fn guild_action(
    id: impl Into<SharedString>,
    label: &'static str,
    glyph: &'static str,
    reject: bool,
    disabled: bool,
    activate: impl Fn(&mut HomeView, &gpui::ClickEvent, &mut gpui::Window, &mut Context<HomeView>) + 'static,
    cx: &mut Context<HomeView>,
) -> gpui::Stateful<gpui::Div> {
    let id: SharedString = id.into();
    let (ink, fill, hover) = if reject {
        let red = crate::theme::tw::red_500_v4();
        (crate::theme::tw::red_400_v4(), crate::theme::alpha(red, 0.10), crate::theme::alpha(red, 0.20))
    } else {
        (Theme::on_accent_button(), Theme::accent_primary(), Theme::accent_primary_hover())
    };
    Button::frame(id.clone())
        .debug_selector(|| id.to_string())
        .gap(px(8.)).min_h(px(36.)).px(px(12.)).py(px(6.)).rounded(px(8.))
        .max_w_full().bg(fill).text_color(ink).text_size(px(14.)).line_height(px(20.))
        .font(crate::theme::inter(gpui::FontWeight::SEMIBOLD))
        .when(disabled, |b| b.opacity(0.5))
        .when(!disabled, |b| jubbio_ui::focus::tabbable(b).cursor_pointer().hover(|style| style.bg(hover))
            .on_click(cx.listener(move |home, event, window, cx| {
                cx.stop_propagation();
                activate(home, event, window, cx);
            })))
        .child(crate::ui::icon(glyph, 16., ink))
        .child(div().min_w_0().child(label))
}

pub(crate) fn input(
    value: &str,
    placeholder: &'static str,
    max: usize,
    cx: &mut Context<HomeView>,
) -> Entity<TextInput> {
    cx.new(|cx| {
        let mut t = TextInput::new(placeholder, false, cx).with_max_len(max);
        t.set_text(value, cx);
        t
    })
}
pub(crate) fn field(input: &Entity<TextInput>) -> gpui::Div {
    div()
        .p(px(10.))
        .rounded(px(8.))
        .bg(Theme::surface_inset())
        .child(input.clone())
}
impl HomeView {
    pub(crate) fn tools_online(&self) -> bool {
        self.realtime.snapshot_ready
            && self.realtime.error.is_none()
            && self.realtime.status == crate::gateway::ConnectionStatus::Connected
    }

    pub(crate) fn sync_guild_admin_tools(&mut self, cx: &mut Context<Self>) {
        let account = self.data().map(|data| data.me.id).unwrap_or_default();
        let guild = self
            .server_settings
            .as_ref()
            .map(|s| s.guild_id.clone())
            .or_else(|| self.channel_sidebar_guild())
            .unwrap_or_default();
        if self.guild_admin_tools.account != account || self.guild_admin_tools.guild != guild {
            let pins = if account > 0 && numeric(&guild) {
                crate::platform::prefs_dir()
                    .map(|path| Pins::load(&path, account, &guild))
                    .unwrap_or_default()
            } else {
                Pins::default()
            };
            self.guild_admin_tools = State {
                account,
                guild,
                pins,
                ..Default::default()
            };
        }
        self.sync_owner_preference();
        let state = &self.guild_admin_tools;
        if account > 0 && numeric(&state.guild) && self.tools_online() && state.request == 0 {
            self.refresh_guild_admin_tools(cx);
        }
    }

    pub(crate) fn refresh_guild_admin_tools(&mut self, cx: &mut Context<Self>) {
        let guild = self.guild_admin_tools.guild.clone();
        if !numeric(&guild) || !self.tools_online() {
            return;
        }
        let token = next_request_epoch();
        let state = &mut self.guild_admin_tools;
        state.request = token;
        state.failure = false;
        state.loading = true;
        let path = format!("/api/v1/guilds/{guild}/tools");
        self.run_in_background(
            move |api| api.silent_json::<Tools>(Method::GET, &path, None),
            move |this, result, cx| {
                let state = &mut this.guild_admin_tools;
                if state.request != token {
                    return;
                }
                state.failure = result.is_err();
                state.loading = false;
                state.data = result.ok();
                if let Some(tools) = &state.data {
                    let guild = state.guild.clone();
                    let locked = tools.rooms.iter().map(|room| room.id.clone()).collect();
                    this.remember_preview_locks(guild, Some(locked));
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(crate) fn guild_admin_changed(&mut self, kind: &str, data: &Value, cx: &mut Context<Self>) {
        if matches!(kind, "guild_appeal_reviewed" | "guild_appeal_created") {
            self.refresh_appeals_event(kind, data, cx);
            return;
        }
        if !matches!(
            kind.strip_prefix("guild_").unwrap_or(kind),
            "tools_changed"
                | "permissions_updated"
                | "category_permissions_updated"
                | "member_timeout_updated"
                | "permission_updated"
                | "permission_created"
                | "permission_deleted"
                | "category_permission_updated"
                | "member_role_changed"
                | "member_update"
                | "member_updated"
                | "member_left"
                | "role_created"
                | "role_updated"
                | "role_deleted"
                | "role_update"
                | "role_delete"
                | "ownership_transferred"
                | "channel_updated"
                | "channel_deleted"
                | "category_updated"
                | "category_deleted"
                | "resumed"
                | "app_resumed"
                | "connection"
        ) {
            return;
        }
        self.room_permissions_changed(kind, data, cx);
        if matches!(kind, "guild_tools_changed" | "tools_changed") {
            if let Some(guild) = crate::wire::id(&data["guild_id"]) {
                self.remember_preview_locks(guild, None);
                cx.notify();
            }
        }
        let state = &mut self.guild_admin_tools;
        if state.guild.is_empty() || crate::wire::id(&data["guild_id"]).is_some_and(|id| id != state.guild) {
            return;
        }
        if kind.contains("member_")
            && crate::wire::id(&data["user_id"]).is_some_and(|id| id != state.account.to_string())
        {
            return;
        }
        state.data = None;
        state.request = 0;
        state.loading = false;
        state.failure = false;
        // The next render issues one read even for a burst of permission events.
        cx.notify();
    }

    fn admin_for(&self, guild: &str) -> Option<&Tools> {
        let state = &self.guild_admin_tools;
        if state.guild != guild || self.data()?.me.id != state.account {
            return None;
        }
        state.data.as_ref()
    }

    pub(crate) fn protected_rooms(&self, guild: &str) -> Option<&[Room]> {
        self.admin_for(guild).map(|data| data.rooms.as_slice())
    }
    pub(crate) fn guild_emoji_permitted(&self, guild: &str) -> bool {
        self.admin_for(guild)
            .is_some_and(|data| data.settings.emoji_copy_enabled)
    }

    pub(crate) fn guild_slowmode_exempt(&self, guild: &str) -> bool {
        self.admin_for(guild).is_some_and(|t| t.slowmode_exempt)
    }

    pub(crate) fn close_guild_tools(&mut self, cx: &mut Context<Self>) {
        self.guild_admin_tools.dialog = None;
        cx.notify();
    }

    fn admin_show(&mut self, grant: grant::Grant, cx: &mut Context<Self>) {
        self.guild_admin_tools.dialog = Some(Panel {
            grant,
            token: next_request_epoch(),
            saving: false,
            error: None,
        });
        cx.notify();
    }

    pub(crate) fn guild_admin_button(&self, guild: &str, cx: &mut Context<Self>) -> AnyElement {
        let target = guild.to_owned();
        div()
            .debug_selector(|| "guild-tools-entry".into())
            .mx(px(12.))
            .mt(px(4.))
            .flex()
            .flex_col()
            .child(
                Self::sidebar_shortcut("guildTools.title", crate::ui::action_icons::SETTINGS,
                    self.guild_trophies_open(guild))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if this.channel_sidebar_guild().as_ref() == Some(&target) {
                            this.open_guild_trophies(cx);
                        }
                    })),
            )
            .into_any_element()
    }

    fn panel_allowed(&self) -> bool {
        self.channel_sidebar_guild().as_ref() == Some(&self.guild_admin_tools.guild)
            && !self.is_role_preview()
            && self.server_settings.is_none()
    }

    pub(crate) fn guild_admin_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = &self.guild_admin_tools;
        let panel = state.dialog.as_ref()?;
        if !self.panel_allowed() || state.data.as_ref().is_some_and(|t| !t.has_grant_roles()) {
            self.guild_admin_tools.dialog = None;
            return None;
        }
        let mut body = column();
        if let Some(error) = panel.error {
            body = body.child(note(tr(error)).text_color(Theme::status_warning()));
        }
        if state.data.is_some() {
            body = body.child(self.grant_options(cx));
        } else if state.loading {
            body = body.child(note(tr("common.loading")));
        } else {
            body = body.child(note(tr("guildTools.configError"))).child(row().child(button(
                "tools-retry",
                tr("common.retry"),
                false,
                |this, cx| {
                    this.refresh_guild_admin_tools(cx);
                    cx.notify();
                },
                cx,
            )));
        }
        let view = cx.entity();
        Some(
            Dialog::new("guild-admin-tools")
                .max_width(440.)
                .priority(275)
                .header(dialog_title(tr("guildTools.grant"), 19.))
                .child(body)
                .footer(row().child(button(
                    "close-guild-tools",
                    tr("common.close"),
                    false,
                    HomeView::close_guild_tools,
                    cx,
                )))
                .on_dismiss(move |_, cx| view.update(cx, |this, cx| this.close_guild_tools(cx)))
                .into_any_element(),
        )
    }

    fn admin_write(
        &mut self,
        method: Method,
        suffix: String,
        body: Value,
        error: &'static str,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = self.guild_admin_tools.dialog.as_ref() else {
            return;
        };
        if !self.panel_allowed() || !self.tools_online() || panel.saving || self.guild_admin_tools.data.is_none() {
            return;
        }
        let state = &mut self.guild_admin_tools;
        let dialog = state.dialog.as_mut().unwrap();
        let token = dialog.token;
        let guild = state.guild.clone();
        let path = format!("/api/v1/guilds/{guild}/tools{suffix}");
        dialog.saving = true;
        dialog.error = None;
        cx.notify();
        self.run_in_background(
            move |api| api.silent_json::<Value>(method, &path, Some(&body)),
            move |this, result, cx| {
                if this.guild_admin_tools.guild != guild {
                    return;
                }
                let current = this.guild_admin_tools.dialog.as_mut().filter(|p| p.token == token);
                if result.is_ok() {
                    if current.is_some() {
                        this.guild_admin_tools.dialog = None
                    }
                    this.refresh_guild_admin_tools(cx);
                    this.toast(crate::auth::ToastKind::Success, tr("guildTools.saved"), "", cx);
                } else if let Some(p) = current {
                    p.saving = false;
                    p.error = Some(error);
                }
                cx.notify();
            },
            cx,
        );
    }

    fn admin_invalid(&mut self, key: &'static str, cx: &mut Context<Self>) {
        if let Some(p) = self.guild_admin_tools.dialog.as_mut() {
            p.error = Some(key);
            cx.notify();
        }
    }
}
