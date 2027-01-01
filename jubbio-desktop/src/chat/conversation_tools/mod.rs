//! Account-bound, opt-in DM interactions. The media viewer intentionally bypasses
//! ordinary attachments, their caches, history serialization and retries.
#[cfg(debug_assertions)]
mod bench;
mod group;
mod model;
mod preview;
mod private_photo;
mod viewer;
mod wallpaper;

use super::message_policy::message_author_id;
use crate::{
    app_api::{DMParticipant, Message},
    auth::ToastKind,
    home::HomeView,
    i18n::tr,
    theme::{inter, tw, Theme},
    ui::{tooltip::SimpleTooltip, Dialog},
};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString, Window};
pub(crate) use model::{group_search_key, leave_url, Access};
use model::{Scope, Settings, ThemeId};
use std::{collections::HashSet, path::PathBuf, sync::Arc};

pub(crate) fn bot(person: &DMParticipant) -> bool {
    person.is_bot == Some(true)
        || person
            .application_id
            .as_deref()
            .is_some_and(|id| !id.is_empty() && !id.starts_with('0') && id.bytes().all(|c| c.is_ascii_digit()))
}
pub(crate) fn is_private(message: &Message) -> bool {
    message.flags & model::PRIVATE_PHOTO != 0
}

#[derive(Clone)]
enum Panel {
    Preferences,
    Receive(String),
}

struct Texture {
    image: Arc<gpui::RenderImage>,
    width: f32,
    height: f32,
    /// Drawn by the offline gallery, not a real photo. Only it may show without the window in front.
    sample: bool,
}
#[derive(Default)]
pub(crate) struct State {
    current: Option<Scope>,
    #[cfg(debug_assertions)]
    offline_example: Option<Scope>,
    clock: Option<gpui::Task<()>>,
    /// The chat is connected and its window is in front: only then it asks the server.
    live: bool,
    /// The last answer arrived since then and was good. One-time photos need it; the wallpaper does not.
    confirmed: bool,
    request: Option<u64>,
    receipt_refresh_pending: bool,
    settings: Option<Settings>,
    standard: HashSet<String>,
    panel: Option<Panel>,
    preview: Option<preview::PrivatePreview>,
    opens: private_photo::Opens,
    texture: Option<Texture>,
    card_corners: gpui::Corners<gpui::Pixels>,
}

fn preference_path(view: &HomeView, user: i64) -> Option<PathBuf> {
    let path = crate::store::drafts_path(&view.data()?.session.base(), user)?;
    let filename = path.file_name()?.to_str()?;
    let service = filename.strip_suffix(&format!("-drafts-{user}.json"))?;
    Some(path.with_file_name(format!("{service}-standard-theme-{user}.json")))
}
fn label(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .text_color(Theme::text_muted())
        .text_size(px(13.))
        .child(text.into())
}
fn title(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .text_color(Theme::text_primary())
        .font(inter(FontWeight::SEMIBOLD))
        .text_size(px(15.))
        .child(text.into())
}
fn control(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    selected: bool,
    enabled: bool,
) -> gpui::Stateful<gpui::Div> {
    control_row(id, selected, enabled).child(text.into())
}

fn control_row(id: impl Into<SharedString>, selected: bool, enabled: bool) -> gpui::Stateful<gpui::Div> {
    let id: SharedString = id.into();
    div()
        .id(id.clone())
        .debug_selector(move || id.to_string())
        .px(px(10.))
        .py(px(6.))
        .rounded(px(8.))
        .text_size(px(13.))
        .text_color(if selected {
            Theme::accent_primary_text()
        } else {
            Theme::text_secondary()
        })
        .bg(if selected {
            Theme::interactive_hover()
        } else {
            Theme::surface_inset()
        })
        .when(enabled, |row| {
            row.cursor_pointer().hover(|style| style.bg(Theme::interactive_hover()))
        })
        .when(!enabled, |row| row.opacity(0.55))
        .flex()
        .items_center()
        .gap(px(6.))
}

impl HomeView {
    pub(crate) fn dm_peer_blocked(&self, p: &DMParticipant) -> bool {
        [p.is_blocked, p.is_blocked_by, p.is_blocked_by_me, p.is_blocking_me].contains(&Some(true))
            || self.profile_blocked(p.user_id)
    }

    /// Strict form of `dm_identity`: also connected and, when asked, in front. Guards everything that acts.
    fn current_dm_scope(&self, active: bool) -> Option<Scope> {
        self.dm_identity()
            .filter(|_| active && self.realtime.status == crate::gateway::ConnectionStatus::Connected)
    }
    /// The open DM, also while the window is behind another one or the connection is being restored.
    fn dm_identity(&self) -> Option<Scope> {
        if self.server.is_some() {
            return None;
        }
        let data = self.data()?;
        let item = data.dms.get(self.dm.as_ref()?.index)?;
        let (peer, denied) = if item.is_group {
            (None, false)
        } else {
            let p = item.participant.as_ref()?;
            let blocked = self.dm_peer_blocked(p);
            (Some(p.user_id), blocked || bot(p))
        };
        let scope = Scope {
            session: self.realtime.generation,
            me: data.me.id,
            channel: item.channel_id.clone(),
            peer,
        };
        scope
            .eligible(denied)
            .then_some(scope)
    }
    fn current_pair(&self) -> Option<&Scope> {
        self.message_ui
            .conversation
            .current
            .as_ref()
            .filter(|s| s.peer.is_some())
    }
    fn still_current(&self, scope: &Scope) -> bool {
        self.message_ui.conversation.current.as_ref() == Some(scope)
            && self.current_dm_scope(true).as_ref() == Some(scope)
    }
    /// The settings on screen belong to the open DM. Enough to draw with them, not to act.
    fn shows_current(&self, scope: &Scope) -> bool {
        self.message_ui.conversation.current.as_ref() == Some(scope) && self.dm_identity().as_ref() == Some(scope)
    }
    pub(crate) fn reset_conversation(&mut self, cx: &mut Context<Self>) {
        self.close_conversation_dialog(cx);
        let state = &mut self.message_ui.conversation;
        state.current = None;
        #[cfg(debug_assertions)]
        {
            state.offline_example = None;
        }
        state.live = false;
        state.confirmed = false;
        state.request = None;
        state.receipt_refresh_pending = false;
        state.settings = None;
        state.clock = None;
        state.standard.clear();
        if let Some(editor) = self.edit_group.as_mut() {
            editor.access = Access::default();
        }
    }
    fn conversation_window_active(&self, focused: bool) -> bool {
        // The Windows screenshot fixture uses a hidden, nonactivating window.
        // Only its offline identity can present synthetic preference/confirmation
        // panels. Real photo bytes always require actual window focus.
        #[cfg(debug_assertions)]
        if !focused && self.offline_conversation_example() {
            return true;
        }
        focused
    }
    pub(crate) fn sync_conversation(&mut self, active: bool, cx: &mut Context<Self>) {
        // Losing the focus or the connection keeps the wallpaper, the settings and the button (React keeps them too).
        let next = self.dm_identity();
        #[cfg(debug_assertions)]
        let replaced = self.message_ui.conversation.offline_example.is_some() && !self.offline_conversation_example();
        #[cfg(not(debug_assertions))]
        let replaced = false;
        if replaced || self.message_ui.conversation.current != next {
            self.reset_conversation(cx);
            if let Some(scope) = next {
                if self
                    .edit_group
                    .as_ref()
                    .is_some_and(|editor| editor.channel != scope.channel)
                {
                    self.close_edit_group(cx);
                }
                self.message_ui.conversation.current = Some(scope.clone());
                if scope.peer.is_some() {
                    self.message_ui.conversation.standard = preference_path(self, scope.me)
                        .and_then(|path| std::fs::read(path).ok())
                        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                        .unwrap_or_default();
                }
                self.message_ui.conversation.clock = Some(cx.spawn(async move |view, cx| loop {
                    cx.background_executor().timer(std::time::Duration::from_secs(12)).await;
                    let keep = view
                        .update(cx, |this, cx| {
                            if !this.shows_current(&scope) {
                                return false;
                            }
                            if !this.message_ui.conversation.live {
                                return true;
                            }
                            if scope.peer.is_some() {
                                this.refresh_pair(None, cx);
                            } else {
                                this.refresh_group_rights(cx);
                            }
                            true
                        })
                        .unwrap_or(false);
                    if !keep {
                        break;
                    }
                }));
            }
        }
        let live = self.current_dm_scope(self.conversation_window_active(active)).is_some();
        if self.message_ui.conversation.live != live {
            self.message_ui.conversation.live = live;
            self.message_ui.conversation.confirmed = false;
            if live {
                if self.current_pair().is_some() {
                    self.refresh_pair(None, cx);
                } else {
                    self.refresh_group_rights(cx);
                }
            }
        }
        if let Some(Panel::Receive(id)) = &self.message_ui.conversation.panel {
            if !live || !self.openable_photo(id) {
                self.close_conversation_dialog(cx);
            }
        }
        self.reconcile_private_preview();
    }
    pub(crate) fn refresh_pair_receipts(&mut self, channel: &str, cx: &mut Context<Self>) {
        if !self
            .current_pair()
            .is_some_and(|s| s.channel == channel && self.still_current(s))
        {
            return;
        }
        if self.message_ui.conversation.request.is_some() {
            self.message_ui.conversation.receipt_refresh_pending = true;
        } else {
            self.refresh_pair(None, cx);
        }
    }
    fn refresh_pair(&mut self, change: Option<serde_json::Value>, cx: &mut Context<Self>) {
        let Some(scope) = self.current_pair().cloned().filter(|s| self.still_current(s)) else {
            return;
        };
        let state = &mut self.message_ui.conversation;
        if state.request.is_some() {
            return;
        }
        let request = crate::navigation::next_request_epoch();
        state.request = Some(request);
        let path = format!("/api/v1/dm/{}/preferences", scope.channel);
        let patch = change.is_some();
        if change.as_ref().is_some_and(|body| body.get("enabled").is_some()) {
            if let Some(s) = &mut state.settings {
                s.mutual = false;
                s.read_through = None;
            }
            cx.notify();
        }
        self.run_in_background(
            move |api| {
                api.silent_json::<Settings>(
                    if patch {
                        reqwest::Method::PATCH
                    } else {
                        reqwest::Method::GET
                    },
                    &path,
                    change.as_ref(),
                )
            },
            move |view, response, cx| {
                if !view.shows_current(&scope) || view.message_ui.conversation.request != Some(request) {
                    return;
                }
                let state = &mut view.message_ui.conversation;
                state.request = None;
                let refresh = std::mem::take(&mut state.receipt_refresh_pending);
                state.confirmed = state.live && response.is_ok();
                match response {
                    Ok(settings) => state.settings = Some(settings),
                    // A periodic refresh that did not get through says nothing about the settings.
                    Err(error)
                        if !patch && error.status.is_none_or(|code| matches!(code, 408 | 429) || code >= 500) => {}
                    Err(_) => state.settings = None,
                }
                if state.settings.is_none() {
                    if !matches!(state.panel, Some(Panel::Preferences)) {
                        view.close_conversation_dialog(cx);
                    }
                    if patch {
                        view.toast(ToastKind::Error, tr("dm.operationFailed"), "", cx);
                    }
                }
                if refresh {
                    view.refresh_pair(None, cx);
                }
                cx.notify();
            },
            cx,
        );
    }
    fn toggle_standard(&mut self, cx: &mut Context<Self>) {
        let Some(scope) = self.current_pair().cloned().filter(|s| self.shows_current(s)) else {
            return;
        };
        let mut standard = self.message_ui.conversation.standard.clone();
        if !standard.remove(&scope.channel) {
            standard.insert(scope.channel);
        }
        if preference_path(self, scope.me).is_some_and(|path| crate::store::write_local_json(&path, &standard).is_ok())
        {
            self.message_ui.conversation.standard = standard;
        } else {
            self.toast(ToastKind::Error, tr("messageTools.saveFailed"), "", cx);
        }
        cx.notify();
    }
    pub(crate) fn conversation_receipts_enabled(&self, channel: &str) -> bool {
        !self.message_ui.read_only
            && self.current_pair().is_some_and(|scope| scope.channel == channel)
            && self
                .message_ui
                .conversation
                .settings
                .as_ref()
                .is_some_and(|s| s.enabled && s.mutual)
    }

    pub(crate) fn conversation_receipt(&self, message: &Message) -> Option<AnyElement> {
        if self.message_ui.read_only || message.deleted_at.is_some() || !matches!(message.guild_id.as_str(), "" | "0") {
            return None;
        }
        let scope = self.current_pair()?;
        let receipt = self.message_ui.conversation.settings.as_ref()?.receipt(
            scope,
            &message.channel_id,
            &message_author_id(message),
            &message.id,
        )?;
        let ink = match receipt {
            "conversation.read" if Theme::is_dark() => tw::sky_400(),
            "conversation.read" => gpui::rgb(0x0284c7),
            _ => Theme::text_muted(),
        };
        let key = SharedString::from(format!("message-receipt-{}", message.id));
        Some(
            div()
                .id(key.clone())
                .flex_none()
                .size(px(16.))
                .child(crate::ui::icon(crate::ui::action_icons::READ, 16., ink))
                .debug_selector(|| format!("receipt-{receipt}-{}", message.id))
                .simple_tooltip(key, tr(receipt))
                .into_any_element(),
        )
    }

    // Keep the marker in the open chat even when a panel or its receipt state is reset.
    // History responses supply view_once_opened for subsequent visits and devices.
    fn mark_private_opened(&mut self, scope: &Scope, id: &str) {
        if !self.message_ui.conversation.opens.confirmed(scope, id)
            || self.realtime.generation != scope.session
            || self.data().is_none_or(|d| d.me.id != scope.me)
            || self
                .open_scope()
                .is_none_or(|(guild, channel)| guild.is_some() || channel != scope.channel)
        {
            return;
        }
        if let Some(message) = self.open_rows_mut().and_then(|rows| {
            rows.iter_mut()
                .find(|m| m.id == id && m.channel_id == scope.channel && is_private(m))
        }) {
            message.view_once_opened = true;
        }
    }
    pub(crate) fn close_conversation_dialog(&mut self, cx: &mut Context<Self>) -> bool {
        let state = &mut self.message_ui.conversation;
        let panel = state.panel.take();
        let showing = panel.is_some();
        state.opens.close();
        if let Some(texture) = state.texture.take() {
            // An event handler can currently own the window, removing it from
            // App::windows. Defer until it is back so the active atlas is purged too.
            gpui::App::defer(cx, move |app| app.drop_image(texture.image, None));
        }
        if let (Some(Panel::Receive(id)), Some(scope)) = (panel, state.current.clone()) {
            self.mark_private_opened(&scope, &id);
        }
        if showing {
            cx.notify();
        }
        showing
    }
    pub(crate) fn conversation_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let panel = self.message_ui.conversation.panel.clone()?;
        let scope = self.current_pair()?;
        let allowed = match &panel {
            Panel::Preferences => self.shows_current(scope),
            // a one-time photo is only shown to the person in front of the window
            Panel::Receive(_) => {
                self.conversation_window_active(window.is_window_active()) && self.still_current(scope)
            }
        };
        if !allowed {
            self.close_conversation_dialog(cx);
            return None;
        }
        let dialog = match panel {
            Panel::Preferences => Dialog::new("conversation-dialog")
                .plain()
                .max_width(420.)
                .corner_radius(16.)
                .child(self.preferences_panel(window, cx).p(px(20.))),
            Panel::Receive(id) => {
                Dialog::new("conversation-photo").stage().child(self.private_photo_stage(id, window, cx))
            }
        };
        let dismiss = cx.entity();
        Some(
            dialog
                .on_dismiss(move |_, cx| {
                    dismiss.update(cx, |this, cx| {
                        this.close_conversation_dialog(cx);
                    });
                })
                .into_any_element(),
        )
    }
}
