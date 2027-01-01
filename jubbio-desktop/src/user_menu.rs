//! Self-profile dropdown shared by SidebarUserPanel and ProfileHeader.
//! React's UserProfileMenu is the reference; credentials stay in the native account store.
mod geometry;
mod live_counts;
mod view;
use crate::{app_api::AppApi, home::HomeView, input::TextInput, rest::badge::UserBadge, theme::Theme};
use gpui::{AppContext, Context, Entity, FocusHandle, ScrollHandle, Window};
use serde_json::{json, Value};

pub(super) const STATUSES: [(i64, &str, &str, &str, fn() -> gpui::Rgba); 4] = [
    (
        1,
        "online",
        "userProfileMenu.online",
        "userProfileMenu.onlineDesc",
        Theme::presence_online,
    ),
    (
        3,
        "idle",
        "userProfileMenu.idle",
        "userProfileMenu.idleDesc",
        Theme::presence_idle,
    ),
    (
        2,
        "dnd",
        "userProfileMenu.dnd",
        "userProfileMenu.dndDesc",
        Theme::presence_dnd,
    ),
    (
        4,
        "invisible",
        "userProfileMenu.invisible",
        "userProfileMenu.invisibleDesc",
        Theme::presence_offline,
    ),
];
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Submenu {
    Status,
    Accounts,
    Emoji,
}
#[derive(Default)]
pub struct UserMenuState {
    pub(super) keyboard: bool,
    pub(super) menu_focus: usize,
    pub(super) sub_focus: usize,
    pub(super) anchor: Option<(&'static str, bool)>,
    pub(super) focus: Option<FocusHandle>,
    pub(super) sub: Option<Submenu>,
    /// Pointer is over the submenu's parent row; the submenu stays open while true.
    pub(super) trigger_hovered: Option<Submenu>,
    /// Pointer is inside the submenu panel.
    pub(super) submenu_hovered: bool,
    /// Bumped on every hover change so a pending close can tell it was superseded.
    pub(super) submenu_close: u64,
    /// A trigger press that closed the menu must not immediately reopen it on mouse-up.
    pub(super) suppress_toggle: Option<std::time::Instant>,
    pub(super) scroll: ScrollHandle,
    pub(super) submenu_scroll: ScrollHandle,
    pub(super) submenu_measure: Option<(Submenu, f32)>,
    pub(super) card_height: f32,
    pub(super) badges: Vec<UserBadge>,
    pub(super) badges_loading: bool,
    pub(super) accounts: Vec<crate::store::Account>,
    pub(super) removing: Option<i64>,
    pub(super) account_busy: bool,
    live_counts: live_counts::LiveCounts,
    pub(super) editing: bool,
    pub(super) status_input: Option<Entity<TextInput>>,
    pub(super) emoji: String,
    pub(super) emoji_search: Option<Entity<TextInput>>,
    pub(super) custom_busy: bool,
    pub(super) presence_busy: bool,
    pub(super) request: u64,
}
pub fn status_value(raw: &Value) -> i64 {
    if let Some(number) = raw.as_i64().or_else(|| raw.as_str().and_then(|s| s.parse().ok())) {
        return match number {
            1..=4 => number,
            _ => 4,
        };
    }
    match raw.as_str() {
        Some("online") => 1,
        Some("idle") => 3,
        Some("dnd") => 2,
        _ => 4,
    }
}
pub fn status_label(value: i64) -> &'static str {
    crate::i18n::tr(match value {
        1 => "userProfileMenu.online",
        2 => "userProfileMenu.dnd",
        3 => "userProfileMenu.idle",
        _ => "userProfileMenu.invisible",
    })
}
impl HomeView {
    #[cfg(any(test, debug_assertions))]
    pub(crate) fn bench_account_switcher(&mut self, cx: &mut Context<Self>) {
        self.menu_open = true;
        let state = &mut self.user_menu_state;
        state.focus = Some(cx.focus_handle());
        state.anchor = Some(("profile-header", false));
        state.sub = Some(Submenu::Accounts);
        state.keyboard = true;
        state.menu_focus = 2;
        state.accounts.clear();
        for (user_id, name, unread) in [(42, "Deniz", 19), (43, "Merve", 104)] {
            state.live_counts.preview(user_id, unread);
            state.accounts.push(crate::store::Account {
                user_id,
                username: name.to_lowercase(),
                email: String::new(),
                display_name: Some(name.into()),
                avatar_url: None,
                added_at: 0,
            });
        }
    }

    pub(super) fn user_menu_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let key = match (crate::i18n::rtl(), key) {
            (true, "left") => "right",
            (true, "right") => "left",
            _ => key,
        };
        if key == "escape" {
            if self.user_menu_state.removing.take().is_some() {
            } else if self.user_menu_state.sub.take().is_some() {
                self.status_open = false;
            } else if self.user_menu_state.editing {
                self.user_menu_state.editing = false;
            } else if self.menu_confirm {
                self.menu_confirm = false;
            } else {
                self.close_user_menu(window, cx);
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if self.user_menu_state.editing {
            return;
        }
        let me = self.data().map(|d| d.me.id);
        let accounts: Vec<i64> = self
            .user_menu_state
            .accounts
            .iter()
            .filter(|a| Some(a.user_id) != me)
            .map(|a| a.user_id)
            .collect();
        let count = match self.user_menu_state.sub {
            Some(Submenu::Status) => 4,
            Some(Submenu::Accounts) => accounts.len() + 1,
            _ => 4,
        };
        if matches!(key, "up" | "down") {
            self.user_menu_state.keyboard = true;
            let index = if self.user_menu_state.sub.is_some() {
                &mut self.user_menu_state.sub_focus
            } else {
                &mut self.user_menu_state.menu_focus
            };
            *index = if key == "up" {
                (*index + count - 1) % count
            } else {
                (*index + 1) % count
            };
        } else if key == "left" {
            self.user_menu_state.sub = None;
            self.status_open = false;
        } else if matches!(key, "enter" | "right" | "space") {
            match self.user_menu_state.sub {
                Some(Submenu::Status) => {
                    if key != "right" {
                        self.set_status(STATUSES[self.user_menu_state.sub_focus.min(3)].0, cx);
                    }
                }
                Some(Submenu::Accounts) if key == "right" => {}
                Some(Submenu::Accounts) => {
                    if let Some(user) = accounts.get(self.user_menu_state.sub_focus).copied() {
                        if self.user_menu_state.removing == Some(user) {
                            self.remove_menu_account(user, cx);
                        } else {
                            self.switch_menu_account(user, cx);
                        }
                    } else {
                        self.open_add_account_login(cx);
                    }
                }
                Some(Submenu::Emoji) => {}
                None => match self.user_menu_state.menu_focus {
                    0 => {
                        self.user_menu_state.sub = Some(Submenu::Status);
                        self.status_open = true;
                        self.user_menu_state.sub_focus = STATUSES.iter().position(|s| s.0 == self.status).unwrap_or(0);
                    }
                    1 if key != "right" => {
                        self.close_user_menu(window, cx);
                        self.open_settings(cx);
                    }
                    2 => {
                        self.user_menu_state.sub = Some(Submenu::Accounts);
                        self.user_menu_state.sub_focus = 0;
                    }
                    3 if key != "right" => {
                        if self.menu_confirm {
                            self.sign_out(cx);
                        } else {
                            self.menu_confirm = true;
                        }
                    }
                    _ => {}
                },
            }
        } else if key == "delete" && self.user_menu_state.sub == Some(Submenu::Accounts) {
            self.user_menu_state.removing = accounts.get(self.user_menu_state.sub_focus).copied();
        } else if key == "tab" {
            self.close_user_menu(window, cx);
        } else {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }
    pub(crate) fn update_self_profile_from_socket(&mut self, event: &Value) {
        let Some(user) = self.data().map(|d| d.me.id.to_string()) else {
            return;
        };
        if crate::wire::id(&event["user_id"])
            .or_else(|| crate::wire::id(&event["userId"]))
            .or_else(|| crate::wire::id(&event["id"]))
            != Some(user)
        {
            return;
        }
        let patch = event.get("changes").filter(|v| v.is_object()).unwrap_or(event);
        if let Some(data) = self.data_mut() {
            if let Some(name) = patch["username"].as_str() {
                data.me.username = name.to_owned();
            }
            for (key, field) in [
                ("display_name", &mut data.me.display_name),
                ("avatar_url", &mut data.me.avatar_url),
                ("banner_url", &mut data.me.banner_url),
                ("profile_theme", &mut data.me.profile_theme),
                ("bio", &mut data.me.bio),
                ("pronouns", &mut data.me.pronouns),
                ("allow_direct_messages", &mut data.me.allow_direct_messages),
            ] {
                if let Some(value) = patch.get(key) {
                    *field = value.as_str().map(str::to_owned);
                }
            }
        }
        let previous = self.self_custom_status();
        if let Some(custom) = crate::profile_store::custom_status_patch(patch, previous.as_ref()) {
            self.patch_self_custom((!custom.is_null()).then_some(custom));
        }
    }
    pub(crate) fn reset_account_popovers(&mut self, cx: &mut Context<Self>) {
        self.stop_message_audio();
        self.overlay_reset_account(cx);
        crate::video::hide_watch_media();
        self.guild_rows.clear();
        self.channel_sync = Default::default();
        self.pending_dm_previews.clear();
        self.app_tour = Default::default();
        cx.defer(jubbio_ui::DesktopNotificationPopup::close);
        self.moderation = None;
        self.timeout_modal = None;
        self.timeout_modal_timer = None;
        self.profile_modal = None;
        self.user_popover = None;
        self.open_menu = None;
        self.gallery = None;
        self.settings = None;
        self.server_settings = None;
        self.channel_settings = None;
        self.category_settings = None;
        self.start_chat = None;
        self.create_group = None;
        self.create_server = None;
        self.forum_create = None;
        self.forum_edit = None;
        self.pending_external_url = None;
        self.report = None;
        self.forward = None;
        self.guild_preview = None;
        self.invite_modal = None;
        self.reactions_dialog = None;
        self.friends_ui = crate::friends::FriendsUi::new(cx);
        self.reply = None;
        self.editing = None;
        self.typing.clear();
        self.revealed.clear();
        self.reaction_hover = Default::default();
        self.inbox=Default::default();
        self.message_search=crate::chat::search::SearchState::new(cx);
        self.message_pins=Default::default();
        self.composer_attachments.clear();
        self.drafts.flush();
        self.drafts = Default::default();
        self.draft_scope = None;
        self.composer.update(cx, |input, cx| input.clear(cx));
    }
    /// Hover bookkeeping for a submenu: it closes when the pointer is neither on its trigger nor
    /// inside its panel. A short grace period covers the trigger -> panel crossing.
    pub(super) fn submenu_hover(&mut self, trigger: Option<Submenu>, over: bool, cx: &mut Context<Self>) {
        {
            let state = &mut self.user_menu_state;
            if over {
                state.keyboard = false;
            }
            if let Some(trigger) = trigger {
                if !over && state.trigger_hovered != Some(trigger) { return; }
                state.trigger_hovered = over.then_some(trigger);
                if over {
                    state.submenu_hovered = false;
                }
            } else {
                state.submenu_hovered = over;
            }
            state.submenu_close = state.submenu_close.wrapping_add(1);
        }
        if over || self.user_menu_state.trigger_hovered.is_some() || self.user_menu_state.submenu_hovered {
            return;
        }
        let epoch = self.user_menu_state.submenu_close;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(160))
                .await;
            let _ = this.update(cx, |this, cx| {
                let state = &this.user_menu_state;
                if state.submenu_close != epoch
                    || state.trigger_hovered.is_some()
                    || state.keyboard
                    || state.submenu_hovered
                    || state.sub.is_none()
                {
                    return;
                }
                this.user_menu_state.sub = None;
                this.user_menu_state.keyboard = false;
                this.status_open = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn reset_submenu_hover(&mut self) {
        let state = &mut self.user_menu_state;
        state.trigger_hovered = None;
        state.submenu_hovered = false;
        state.submenu_close = state.submenu_close.wrapping_add(1);
    }

    pub(crate) fn close_user_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reset_submenu_hover();
        self.menu_open = false;
        self.menu_confirm = false;
        self.status_open = false;
        self.user_menu_state.sub = None;
        self.user_menu_state.editing = false;
        window.focus(&self.focus_handle);
        cx.notify();
    }
    pub(crate) fn toggle_user_menu(
        &mut self,
        anchor: &'static str,
        match_width: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.user_menu_state.suppress_toggle.is_some_and(|until| std::time::Instant::now() < until) {
            self.user_menu_state.suppress_toggle = None;
            return;
        }
        if self.menu_open && self.user_menu_state.anchor == Some((anchor, match_width)) {
            self.close_user_menu(window, cx);
            self.user_menu_state.suppress_toggle = Some(
                std::time::Instant::now() + std::time::Duration::from_millis(250),
            );
            return;
        }
        let Some((user, session)) = self.data().map(|d| (d.me.id, d.session.clone())) else {
            return;
        };
        self.menu_open = true;
        self.menu_confirm = false;
        self.status_open = false;
        self.user_menu_state.anchor = Some((anchor, match_width));
        self.user_menu_state.sub = None;
        self.reset_submenu_hover();
        self.user_menu_state.editing = false;
        self.user_menu_state.removing = None;
        self.user_menu_state.keyboard = false;
        self.user_menu_state.menu_focus = 0;
        self.user_menu_state.sub_focus = 0;
        self.user_menu_state.card_height = 0.0;
        self.user_menu_state.scroll = ScrollHandle::new();
        if self.bench.is_none() {
            let mut users = std::collections::HashSet::new();
            self.user_menu_state.accounts = crate::store::load(&crate::api::base_url()).into_iter()
                .filter(|account| account.user_id > 0 && users.insert(account.user_id))
                .collect();
        }
        let focus = self
            .user_menu_state
            .focus
            .get_or_insert_with(|| cx.focus_handle())
            .clone();
        window.focus(&focus);
        self.user_menu_state.badges_loading = true;
        self.user_menu_state.request = self.user_menu_state.request.wrapping_add(1);
        let request = self.user_menu_state.request;
        let generation = self.realtime.generation;
        let work = cx.background_spawn(async move {
            AppApi::for_session(session, 0).and_then(|api| crate::rest::badge::get_user_badges(&api, user))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation || this.user_menu_state.request != request {
                    return;
                }
                this.user_menu_state.badges_loading = false;
                this.user_menu_state.badges = result.map(|r| r.badges).unwrap_or_default();
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn self_custom_status(&self) -> Option<Value> {
        let me = &self.data()?.me;
        self.stores
            .presence
            .get(&me.id.to_string())
            .and_then(|p| p.get("custom_status"))
            .or_else(|| {
                self.stores
                    .users
                    .get(&me.id.to_string())
                    .and_then(|u| u.get("custom_status"))
            })
            .cloned()
            .or_else(|| me.custom_status.clone())
            .filter(|v| !v.is_null())
    }
    pub(super) fn edit_self_status(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.user_menu_state.custom_busy {
            return;
        }
        let custom = self.self_custom_status().unwrap_or_default();
        let input = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("userProfileMenu.customStatusPlaceholder"), false, cx)
                .with_max_len(128)
                .with_text_size(12.0)
        });
        input.update(cx, |i, cx| i.set_text(custom["text"].as_str().unwrap_or_default(), cx));
        cx.subscribe(&input, |_, _, _: &crate::input::Edited, cx| cx.notify())
            .detach();
        cx.subscribe(&input, |this, _, _: &crate::input::Submit, cx| {
            this.save_self_status(false, cx)
        })
        .detach();
        cx.subscribe(&input, |this, _, _: &crate::input::Cancel, cx| {
            this.user_menu_state.editing = false;
            this.user_menu_state.sub = None;
            cx.notify();
        })
        .detach();
        input.read(cx).focus(window);
        self.user_menu_state.status_input = Some(input);
        self.user_menu_state.emoji = custom["emoji"].as_str().unwrap_or_default().to_owned();
        self.user_menu_state.editing = true;
        self.status_open = false;
        self.user_menu_state.sub = None;
        cx.notify();
    }
    fn patch_self_custom(&mut self, value: Option<Value>) {
        let Some(user) = self.data().map(|d| d.me.id) else {
            return;
        };
        if let Some(d) = self.data_mut() {
            d.me.custom_status = value.clone();
        }
        for map in [&mut self.stores.users, &mut self.stores.presence] {
            let row = map.entry(user.to_string()).or_insert_with(|| json!({}));
            if let Some(row) = row.as_object_mut() {
                row.insert("custom_status".into(), value.clone().unwrap_or(Value::Null));
            }
        }
    }
    pub(super) fn save_self_status(&mut self, clear: bool, cx: &mut Context<Self>) {
        let text = self
            .user_menu_state
            .status_input
            .as_ref()
            .map(|i| i.read(cx).text().trim().to_owned())
            .unwrap_or_default();
        let status = (!clear).then(|| (text, self.user_menu_state.emoji.clone()));
        if self.commit_self_custom_status(status, cx) {
            self.user_menu_state.editing = false;
            self.user_menu_state.sub = None;
        }
    }

    pub(crate) fn commit_self_custom_status(
        &mut self,
        status: Option<(String, String)>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.user_menu_state.custom_busy
            || !self.guard_moderation(crate::moderation_ui::Action::ProfileEdit, None, cx)
        {
            return false;
        }
        if status.as_ref().is_some_and(|(text, emoji)| !crate::profile_suggestions::has_status(text, emoji) || text.chars().count() > 128) {
            return false;
        }
        let Some((user, session)) = self.data().map(|d| (d.me.id, d.session.clone())) else {
            return false;
        };
        let previous = self.self_custom_status();
        let desired = status.as_ref().map(|(text, emoji)| json!({ "text": text, "emoji": emoji }));
        self.patch_self_custom(desired.clone());
        self.user_menu_state.custom_busy = true;
        let generation = self.realtime.generation;
        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            if let Some((text, emoji)) = status {
                crate::rest::user::set_custom_status(&api, &text, &emoji).map(|_| ())
            } else {
                crate::rest::user::clear_custom_status(&api).map(|_| ())
            }
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation || this.data().is_none_or(|d| d.me.id != user) {
                    return;
                }
                this.user_menu_state.custom_busy = false;
                if result.is_err() && this.self_custom_status() == desired {
                    this.patch_self_custom(previous);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
        true
    }
    pub(super) fn set_status(&mut self, value: i64, cx: &mut Context<Self>) {
        if !self.guard_moderation(crate::moderation_ui::Action::ProfileEdit, None, cx) {
            return;
        }
        if self.user_menu_state.presence_busy || !STATUSES.iter().any(|s| s.0 == value) {
            return;
        }
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        let previous = self.status;
        self.status = value;
        self.user_menu_state.sub = None;
        self.status_open = false;
        self.user_menu_state.presence_busy = true;
        if let Some(d) = self.data_mut() {
            d.me.presence_status = json!(value);
        }
        let generation = self.realtime.generation;
        let work = cx.background_spawn(async move {
            AppApi::for_session(session, 0).and_then(|api| crate::rest::user::update_presence_status(&api, value))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation {
                    return;
                }
                this.user_menu_state.presence_busy = false;
                if result.is_err() && this.status == value {
                    this.status = previous;
                    if let Some(d) = this.data_mut() {
                        d.me.presence_status = json!(previous);
                    }
                } else if result.is_ok() {
                    if let Some(gateway) = &this.gateway {
                        if let Some((_, name, ..)) = STATUSES.iter().find(|s| s.0 == value) {
                            gateway.set_presence(name, None);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn switch_menu_account(&mut self, user: i64, cx: &mut Context<Self>) {
        if self.bench.is_some() { return; }
        if self.user_menu_state.account_busy || self.data().is_none_or(|d| d.me.id == user) {
            return;
        }
        self.menu_open = false;
        self.user_menu_state.account_busy = true;
        let generation = self.realtime.generation;
        let work = cx.background_spawn(async move { crate::session::restore(Some(user)) });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation {
                    return;
                }
                this.user_menu_state.account_busy = false;
                match result {
                    Ok((session, me)) => {
                        crate::store::activate_account(&session.base(), me.id);
                        this.begin(gpui::Task::ready(crate::home::load_data(session, me)), cx);
                    }
                    Err(crate::session::RestoreError::NoSession) => this.reauthenticate_menu_account(user, cx),
                    Err(crate::session::RestoreError::Unavailable(message)) => {
                        this.toast(crate::auth::ToastKind::Error, &message, "", cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn remove_menu_account(&mut self, user: i64, cx: &mut Context<Self>) {
        if self.bench.is_some() { return; }
        if self.user_menu_state.account_busy || self.data().is_none_or(|d| d.me.id == user) {
            return;
        }
        self.user_menu_state.account_busy = true;
        let generation = self.realtime.generation;
        let work = cx.background_spawn(async move {
            // Revoke with the target account's own credentials, never the active account's token.
            if let Ok((session, _)) = crate::session::restore(Some(user)) {
                session.sign_out();
            }
            crate::store::remove(&crate::api::base_url(), user)
        });
        cx.spawn(async move |this, cx| {
            let accounts = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation {
                    return;
                }
                this.user_menu_state.accounts = accounts;
                this.user_menu_state.account_busy = false;
                this.user_menu_state.removing = None;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(crate) fn sign_out(&mut self, cx: &mut Context<Self>) {
        if let Some(session) = self.data().map(|d| d.session.clone()) {
            let work = cx.background_spawn(async move { session.sign_out() });
            cx.spawn(async move |_, _| work.await).detach();
        }
        self.menu_open = false;
        self.menu_confirm = false;
        self.sign_out_screen(cx);
    }
}
