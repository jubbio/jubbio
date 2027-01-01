//! User settings → Overlay (`OverlaySettings.tsx`).
use super::prefs::{accelerator_key, ChatPrefs, Prefs, CHAT_HEIGHT, CHAT_WIDTH, DEFAULT_SHORTCUT};
use crate::home::HomeView;
use crate::i18n::{format, tr};
use crate::theme::{alpha, Theme};
use crate::ui::{icon, Select, Slider};
use crate::user_settings::{card, Tab};
use crate::user_settings_voice::{disc, dom_code, key_cap, trs};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, KeyDownEvent, Modifiers, SharedString};

#[derive(Clone, Default)]
pub struct OverlayDraft {
    pub prefs: Prefs,
    pub original: Prefs,
    saving: Option<std::sync::Arc<()>>,
}

impl OverlayDraft {
    pub(crate) fn new(prefs: Prefs) -> Self {
        Self { original: prefs.clone(), prefs, saving: None }
    }
    pub fn is_dirty(&self) -> bool {
        self.prefs != self.original
    }
}

/// The shortcut editor: waiting for a combination, with the modifiers held so far (`pendingModifiers`).
#[derive(Default)]
pub struct Capture {
    pub editing: bool,
    pub pending: Option<Modifiers>,
    unsupported: bool,
}

fn shortcut_modifiers(modifiers: Modifiers) -> [(bool, &'static str); 4] {
    let mac = cfg!(target_os = "macos");
    [(modifiers.control || (!mac && modifiers.platform), "Ctrl"),
        (mac && modifiers.platform, "Cmd"), (modifiers.shift, "Shift"), (modifiers.alt, "Alt")]
}

pub(super) fn shortcut_code(key: &str) -> Option<String> {
    dom_code(if key == "~" { "`" } else { key })
}

/// The shortcut editor's window-level entry point.
pub(crate) fn capture_active(settings: Option<&crate::user_settings::SettingsState>) -> bool {
    settings.is_some_and(|state| !state.hidden && state.active == Tab::Overlay && state.overlay_capture.editing)
}

impl HomeView {
    pub(crate) fn settings_save_overlay(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.settings.as_mut() else { return };
        if state.saving || state.active != Tab::Overlay || !state.overlay.is_dirty() {
            return;
        }
        let submitted = state.overlay.prefs.clone();
        let patch = submitted.patch(&state.overlay.original);
        let ticket = std::sync::Arc::new(());
        state.saving = true;
        state.overlay.saving = Some(ticket.clone());
        self.submit_overlay_change(patch, Some((ticket, submitted)), cx);
    }

    /// Both the in-game chat menu and the settings page patch the same object.
    /// Apply each server snapshot before sending the next patch for this session.
    pub(super) fn submit_overlay_change(
        &mut self,
        patch: crate::rest::settings_model::OverlaySettingsPatch,
        page: Option<(std::sync::Arc<()>, Prefs)>,
        cx: &mut Context<Self>,
    ) {
        use std::sync::Arc;
        let Some((session, user)) = self.data().map(|d| (d.session.clone(), d.me.id)) else {
            if page.is_some() {
                if let Some(state) = self.settings.as_mut() {
                    state.overlay.saving = None;
                    state.saving = false;
                }
            }
            cx.notify();
            return;
        };
        let writes = self.overlay.writes.clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let _guard = writes.lock().await;
            let belongs_to_session = |view: &HomeView| {
                Arc::ptr_eq(&writes, &view.overlay.writes)
                    && view.data().is_some_and(|d| d.me.id == user && Arc::ptr_eq(&d.session, &session))
            };
            if !this.read_with(cx, |view, _| belongs_to_session(view)).unwrap_or(false) {
                return;
            }
            let sending = session.clone();
            let work = cx.background_spawn(async move {
                let api = crate::app_api::AppApi::for_session(sending, 0)?;
                crate::rest::settings::update_overlay(&api, patch)
            });
            let reply = work.await.ok();
            let _ = this.update(cx, |this, cx| {
                if !belongs_to_session(this) {
                    return;
                }
                let submitted = page.as_ref().and_then(|(ticket, prefs)| {
                    let state = this.settings.as_mut()?;
                    if !state.overlay.saving.as_ref().is_some_and(|id| Arc::ptr_eq(id, ticket)) {
                        return None;
                    }
                    state.overlay.saving = None;
                    if state.active == Tab::Overlay {
                        state.saving = false;
                    }
                    Some(prefs)
                });
                let Some(overlay) = reply else {
                    if submitted.is_some() || page.is_none() {
                        this.toast(crate::auth::ToastKind::Error, tr("settings.saveError"), "", cx);
                    }
                    cx.notify();
                    return;
                };
                // The service returns the full overlay after merging this patch.
                // Never copy the stale draft over another device's privacy choices.
                let Some(data) = this.data_mut() else { return };
                if !data.me.settings.is_object() {
                    data.me.settings = serde_json::json!({});
                }
                data.me.settings["overlay"] = overlay;
                let saved = Prefs::from_settings(&data.me.settings);
                if let Some(state) = this.settings.as_mut().filter(|s| s.active == Tab::Overlay) {
                    let draft = &mut state.overlay;
                    let baseline = submitted.unwrap_or(&draft.original);
                    draft.prefs = saved.with_edits_since(baseline, &draft.prefs);
                    draft.original = saved;
                    state.dirty = draft.is_dirty();
                }
                this.overlay_prefs_changed(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn settings_revert_overlay(&mut self) {
        if let Some(state) = self.settings.as_mut() {
            state.overlay.prefs = state.overlay.original.clone();
            state.overlay_capture = Default::default();
        }
    }

    fn overlay_edit(&mut self, change: impl FnOnce(&mut Prefs), cx: &mut Context<Self>) {
        if let Some(state) = self.settings.as_mut() {
            change(&mut state.overlay.prefs);
        }
        self.settings_recompute_dirty();
        cx.notify();
    }

    /// The channels the chat widget can show: text and voice channels of the chosen server.
    pub(crate) fn overlay_channels(&self, guild: &str) -> Vec<(String, String)> {
        let Some(categories) = self.known_channels(guild) else { return Vec::new() };
        categories
            .iter()
            .flat_map(|category| category.channels.iter())
            .filter(|channel| matches!(channel.channel_type.as_str(), "text" | "voice" | "announcement" | "stage"))
            .map(|channel| (channel.id.clone(), channel.name.clone()))
            .collect()
    }

    /// Feeds a window key press into the shortcut editor. Returns true when it consumed the event.
    pub(crate) fn overlay_capture_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let key = event.keystroke.key.as_str();
        if matches!(key, "shift" | "control" | "alt" | "platform" | "function") {
            return self.overlay_capture_modifiers(event.keystroke.modifiers, cx);
        }
        let code = shortcut_code(key);
        self.overlay_record_shortcut(code.as_deref(), event.keystroke.modifiers, event.is_held, cx)
    }

    pub(super) fn overlay_capture_modifiers(&mut self, modifiers: Modifiers, cx: &mut Context<Self>) -> bool {
        if !capture_active(self.settings.as_ref()) {
            return false;
        }
        if let Some(state) = self.settings.as_mut() {
            state.overlay_capture.pending = Some(modifiers);
        }
        cx.notify();
        true
    }

    pub(super) fn overlay_record_shortcut(&mut self, code: Option<&str>, modifiers: Modifiers, repeated: bool, cx: &mut Context<Self>) -> bool {
        if !capture_active(self.settings.as_ref()) { return false; }
        if repeated { return true; }
        if code == Some("Escape") {
            self.cancel_overlay_capture(cx);
            return true;
        }
        let Some(code) = code else {
            if let Some(state) = self.settings.as_mut() {
                state.overlay_capture.unsupported = true;
            }
            cx.notify();
            return true;
        };
        let mut parts: Vec<String> = shortcut_modifiers(modifiers).into_iter()
            .filter_map(|(on, name)| on.then(|| name.to_owned())).collect();
        parts.push(accelerator_key(code));
        let shortcut = parts.join("+");
        if let Some(state) = self.settings.as_mut() {
            state.overlay.prefs.shortcut = shortcut.clone();
            state.overlay_capture = Default::default();
        }
        self.toast(crate::auth::ToastKind::Success, &format("overlay.shortcutSet", &[("shortcut", &shortcut)]), "", cx);
        self.settings_recompute_dirty();
        cx.notify();
        true
    }

    fn cancel_overlay_capture(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.settings.as_mut() {
            state.overlay_capture = Capture::default();
        }
        cx.notify();
    }

    fn overlay_label(text: SharedString) -> AnyElement {
        div().text_size(px(12.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::text_muted()).child(text).into_any_element()
    }

    #[cfg(any(test, debug_assertions))]
    pub(crate) fn bench_overlay_settings(&mut self) {
        if self.bench.is_none() { return; }
        if let Some(state) = self.settings.as_mut() {
            // Change only the simulated draft, never the OS overlay or its hooks.
            let prefs = &mut state.overlay.prefs;
            prefs.enabled = true;
            prefs.direct.enabled = true;
            prefs.direct.preview = true;
            prefs.direct.silent_sharing = true;
            state.overlay.original = prefs.clone();
        }
    }

    pub(crate) fn settings_overlay_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(state) = self.settings.as_ref() else { return div().into_any_element() };
        let prefs = state.overlay.prefs.clone();
        let editing = state.overlay_capture.editing;
        let pending = state.overlay_capture.pending;
        let unsupported = state.overlay_capture.unsupported;

        let enable = self.settings_toggle_row(
            "overlay-enabled",
            "icons/solar-layers-bold-duotone.svg",
            SharedString::from("Overlay"),
            trs("overlay.overlayToggleDesc"),
            prefs.enabled,
            false,
            |this, cx| this.overlay_edit(|prefs| prefs.enabled = !prefs.enabled, cx),
            cx,
        );

        // --- shortcut ---------------------------------------------------------------------------------------------
        let parts: Vec<String> = prefs.shortcut.split('+').map(str::to_owned).collect();
        let plus = || div().mx(px(2.0)).text_size(px(12.0)).text_color(Theme::text_muted()).child("+").into_any_element();
        let mut right = div().flex().items_center().gap(px(8.0));
        if editing {
            let mut caps = div().flex().items_center().gap(px(4.0)).min_w(px(80.0)).justify_end();
            match pending {
                Some(modifiers) => {
                    for (on, name) in shortcut_modifiers(modifiers) {
                        if on {
                            caps = caps.child(key_cap(name.into(), false));
                        }
                    }
                    caps = caps.child(plus()).child(div().text_size(px(12.0)).text_color(Theme::text_muted()).child("..."));
                }
                None => {
                    caps = caps.child(
                        div()
                            .h(px(28.0))
                            .px(px(12.0))
                            .rounded(px(6.0))
                            .border_2()
                            .border_dashed()
                            .border_color(Theme::accent_border())
                            .flex()
                            .items_center()
                            .text_size(px(12.0))
                            .text_color(alpha(Theme::accent_primary_text(), 0.6))
                            .child("..."),
                    );
                }
            }
            right = right.child(caps).child(crate::ui::Btn::new("overlay-cancel-shortcut", tr("common.cancel"))
                .kind(crate::ui::BtnKind::Secondary)
                .on_click(cx.listener(|this, _, _, cx| this.cancel_overlay_capture(cx))));
        } else {
            let mut caps = div()
                .id("overlay-caps")
                .flex()
                .items_center()
                .gap(px(4.0))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, window, cx| {
                    if let Some(state) = this.settings.as_mut() {
                        state.overlay_capture = Capture { editing: true, ..Capture::default() };
                    }
                    window.focus(&this.focus_handle);
                    cx.notify();
                }));
            let last = parts.len().saturating_sub(1);
            for (index, part) in parts.into_iter().enumerate() {
                if index > 0 {
                    caps = caps.child(plus());
                }
                caps = caps.child(key_cap(part, index == last));
            }
            right = right.child(caps).child(
                div()
                    .id("overlay-reset-shortcut")
                    .size(px(32.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(Theme::surface_overlay()))
                    .child(icon("icons/solar-restart-bold-duotone.svg", 14.0, Theme::text_muted()))
                    .on_click(cx.listener(|this, _, _, cx| this.overlay_edit(|prefs| prefs.shortcut = DEFAULT_SHORTCUT.to_owned(), cx))),
            );
        }
        let shortcut_row = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(14.0))
            .when(editing, |d| d.bg(Theme::accent_subtle()))
            .child(disc("icons/solar-keyboard-bold-duotone.svg"))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(div().text_size(px(14.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::text_secondary()).child(trs("overlay.shortcutKey")))
                    .when(editing, |d| d.child(div().text_size(px(11.0)).text_color(Theme::accent_primary_text())
                        .child(trs(if unsupported { "overlay.shortcutUnsupported" } else { "overlay.pressCombo" })))),
            )
            .child(right)
            .into_any_element();
        let shortcut_rows = vec![shortcut_row];
        #[cfg(target_os = "macos")]
        let shortcut_rows = {
            let mut rows = shortcut_rows;
            if prefs.enabled && !crate::os::global_hook::keyboard_ready() {
                rows.push(div().flex().flex_wrap().items_center().gap(px(8.0)).px(px(16.0)).py(px(10.0))
                    .child(div().flex_1().min_w(px(180.0)).text_size(px(12.0)).text_color(Theme::text_secondary())
                        .child(trs("overlay.inputMonitoringDesc")))
                    .child(crate::ui::Btn::new("overlay-request-input-monitoring", tr("overlay.inputMonitoringAllow"))
                        .kind(crate::ui::BtnKind::Secondary)
                        .on_click(|_, _, _| crate::os::global_hook::request_keyboard_access()))
                    .into_any_element());
            }
            rows
        };

        // --- chat widget --------------------------------------------------------------------------------------------
        let chat_toggle = self.settings_toggle_row(
            "overlay-chat-enabled",
            "icons/solar-chat-square-bold-duotone.svg",
            trs("overlay.enableChatWidget"),
            trs("overlay.showChannelMessages"),
            prefs.chat.enabled,
            false,
            |this, cx| this.overlay_edit(|prefs| prefs.chat.enabled = !prefs.chat.enabled, cx),
            cx,
        );
        let mut chat_rows = vec![chat_toggle];
        if prefs.chat.enabled {
            let guilds: Vec<(String, String)> = self.data().map(|data| data.guilds.iter().map(|guild| (guild.id.clone(), guild.name.clone())).collect()).unwrap_or_default();
            let mut server = Select::new("overlay-chat-guild", prefs.chat.guild_id.clone().map(SharedString::from))
                .full_width()
                .placeholder(trs("overlay.selectServer"));
            for (id, name) in guilds {
                server = server.option(SharedString::from(id), SharedString::from(name));
            }
            let server = server.on_change(cx.listener(|this, value: &SharedString, _, cx| {
                let guild = (!value.is_empty()).then(|| value.to_string());
                this.overlay_edit(
                    |prefs| prefs.chat = ChatPrefs { guild_id: guild, channel_id: None, channel_name: None, ..prefs.chat.clone() },
                    cx,
                );
            }));
            let channels = prefs.chat.guild_id.as_deref().map(|guild| self.overlay_channels(guild)).unwrap_or_default();
            let mut channel = Select::new("overlay-chat-channel", prefs.chat.channel_id.clone().map(SharedString::from))
                .full_width()
                .disabled(prefs.chat.guild_id.is_none())
                .placeholder(trs("overlay.selectChannel"));
            for (id, name) in &channels {
                channel = channel.option(SharedString::from(id.clone()), SharedString::from(format!("#{name}")));
            }
            let channel = channel.on_change(cx.listener(move |this, value: &SharedString, _, cx| {
                let id = value.to_string();
                let name = channels.iter().find(|(candidate, _)| *candidate == id).map(|(_, name)| name.clone());
                this.overlay_edit(
                    |prefs| {
                        prefs.chat.channel_id = (!id.is_empty()).then_some(id);
                        prefs.chat.channel_name = name;
                    },
                    cx,
                );
            }));
            let size = |id: &'static str, caption: &'static str, value: f64, (min, max, _): (f64, f64, f64), width: bool, cx: &mut Context<Self>| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(Self::overlay_label(trs(caption)))
                            .child(div().text_size(px(12.0)).font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL))).text_color(Theme::text_tertiary()).child(SharedString::from(format!("{}px", value.round() as i64)))),
                    )
                    .child(Slider::new(id, value as f32).range(min as f32, max as f32).step(1.0).on_change(cx.listener(move |this, v: &f32, _, cx| {
                        let v = f64::from(*v).round().clamp(min, max);
                        this.overlay_edit(|prefs| if width { prefs.chat.width = v } else { prefs.chat.height = v }, cx);
                    })))
                    .into_any_element()
            };
            chat_rows.push(
                div()
                    .p(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(div().flex().flex_col().gap(px(6.0)).child(Self::overlay_label(trs("overlay.server"))).child(server))
                    .child(div().flex().flex_col().gap(px(6.0)).child(Self::overlay_label(trs("overlay.channel"))).child(channel))
                    .child(div().pt(px(8.0)).flex().flex_col().gap(px(12.0)).child(size("overlay-chat-width", "overlay.width", prefs.chat.width, CHAT_WIDTH, true, cx)).child(size(
                        "overlay-chat-height",
                        "overlay.height",
                        prefs.chat.height,
                        CHAT_HEIGHT,
                        false,
                        cx,
                    )))
                    .into_any_element(),
            );
        }

        // --- reset positions ----------------------------------------------------------------------------------------
        let mut direct_rows = vec![self.settings_toggle_row(
            "overlay-direct-alerts", crate::ui::action_icons::REMINDER,
            trs("overlay.directEnable"), trs("overlay.directEnableDesc"), prefs.direct.enabled, false,
            |this, cx| this.overlay_edit(|p| p.direct.enabled = !p.direct.enabled, cx), cx,
        )];
        if prefs.direct.enabled {
            direct_rows.push(self.settings_toggle_row(
                "overlay-direct-preview", "icons/solar-chat-square-bold-duotone.svg",
                trs("overlay.directPreview"), trs("overlay.directPreviewDesc"), prefs.direct.preview, false,
                |this, cx| this.overlay_edit(|p| p.direct.preview = !p.direct.preview, cx), cx,
            ));
            direct_rows.push(self.settings_toggle_row(
                "overlay-direct-quiet", crate::ui::action_icons::REMINDER_OFF,
                trs("overlay.directSilent"), trs("overlay.directSilentDesc"), prefs.direct.silent_sharing, false,
                |this, cx| this.overlay_edit(|p| p.direct.silent_sharing = !p.direct.silent_sharing, cx), cx,
            ));
        }
        let reset = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .id("overlay-reset-positions")
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .px(px(16.0))
                    .py(px(12.0))
                    .rounded(px(12.0))
                    .border_1()
                    .when(Theme::is_dark(), |d| d.border_raised())
                    .border_color(if Theme::is_dark() { alpha(crate::theme::tw::white(), 0.15) } else { Theme::border_default() })
                    .bg(alpha(Theme::surface_overlay(), 0.6))
                    .cursor_pointer()
                    .hover(|d| d.bg(alpha(Theme::danger(), 0.1)).border_color(alpha(Theme::danger(), if Theme::is_dark() { 0.4 } else { 0.2 })))
                    .on_click(cx.listener(|this, _, _, cx| {
                        super::positions::reset();
                        this.overlay_positions_reset(cx);
                        this.toast(crate::auth::ToastKind::Success, &tr("overlay.positionsReset"), "", cx);
                    }))
                    .child(icon("icons/solar-restart-bold-duotone.svg", 16.0, Theme::text_muted()))
                    .child(div().text_size(px(13.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::text_muted()).child(trs("overlay.resetPositions"))),
            )
            .child(div().text_size(px(11.0)).text_color(Theme::text_muted()).flex().justify_center().child(trs("overlay.resetPositionsDesc")));

        let section = |title: &'static str, desc: &'static str, icon_path: &'static str, body: AnyElement| {
            div()
                .flex()
                .flex_col()
                .child(crate::ui::SectionHeader::new(trs(title)).icon(icon_path).description(trs(desc)).mb(16.0).element())
                .child(body)
        };
        crate::user_settings::page::page()
            .child(div().flex().flex_col().gap(px(4.0)).child(div().text_size(px(18.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::text_primary()).child("Overlay")).child(div().text_size(px(14.0)).text_color(Theme::text_muted()).child(trs("overlay.description"))))
            .child(card(vec![enable]))
            .child(section("overlay.shortcutTitle", "overlay.shortcutDesc", "icons/solar-keyboard-bold-duotone.svg", card(shortcut_rows).into_any_element()))
            .child(section("overlay.chatWidget", "overlay.chatWidgetDesc", "icons/solar-chat-square-bold-duotone.svg", card(chat_rows).into_any_element()))
            .child(section("overlay.directTitle", "overlay.directDesc", crate::ui::action_icons::REMINDER, card(direct_rows).into_any_element()))
            .child(reset)
            .into_any_element()
    }
}
