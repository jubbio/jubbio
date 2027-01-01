//! `useGlobalShortcuts.ts` + `ShortcutsModal.tsx`: the in-app keyboard map and the Ctrl+/ overview.
use crate::{
    home::HomeView,
    theme::{alpha, Theme},
    ui::{icon, Kbd},
};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString, Window};

/// `SHORTCUTS`: (category, label key, keys).
const SHORTCUTS: [(&str, &str, &str); 13] = [
    ("navigation", "shortcuts.serverSwitch", "Ctrl+1-9"),
    ("navigation", "shortcuts.prevServer", "Ctrl+Alt+↑"),
    ("navigation", "shortcuts.nextServer", "Ctrl+Alt+↓"),
    ("navigation", "shortcuts.prevChannel", "Alt+↑"),
    ("navigation", "shortcuts.nextChannel", "Alt+↓"),
    ("messaging", "shortcuts.quickSwitcher", "Ctrl+K"),
    ("messaging", "shortcuts.searchMessages", "Ctrl+F"),
    ("messaging", "shortcuts.pinnedMessages", "Ctrl+P"),
    ("messaging", "shortcuts.emojiPicker", "Ctrl+E"),
    ("voice", "shortcuts.toggleMute", "Ctrl+Shift+M"),
    ("voice", "shortcuts.toggleDeafen", "Ctrl+Shift+D"),
    ("general", "shortcuts.userSettings", "Ctrl+,"),
    ("general", "shortcuts.showShortcuts", "Ctrl+/"),
];

const CATEGORIES: [(&str, &str, &str); 4] = [
    ("navigation", "shortcuts.categoryNavigation", "icons/solar-compass-bold-duotone.svg"),
    ("messaging", "shortcuts.categoryMessaging", "icons/solar-chat-square-bold-duotone.svg"),
    ("voice", "shortcuts.categoryVoice", "icons/solar-microphone-bold-duotone.svg"),
    ("general", "shortcuts.categoryGeneral", "icons/solar-settings-bold-duotone.svg"),
];

impl HomeView {
    /// Keys that work anywhere in the app. `typing` is true while a text field owns the keyboard: only the
    /// shortcuts the web keeps active while typing (Ctrl+/, Ctrl+F, Ctrl+E) run then.
    pub(crate) fn global_shortcut(&mut self, event: &gpui::KeyDownEvent, window: &mut Window, typing: bool, cx: &mut Context<Self>) -> bool {
        let m = event.keystroke.modifiers;
        let ctrl = m.control || m.platform;
        let key = event.keystroke.key.as_str();
        if ctrl && key == "/" {
            self.shortcuts_open = !self.shortcuts_open;
            cx.notify();
            return true;
        }
        if self.shortcuts_open || self.quick.is_some() {
            return false;
        }
        if ctrl && !m.alt && !m.shift && key == "f" && self.open_scope().is_some() && self.settings.is_none() && self.server_settings.is_none() {
            self.toggle_search(window, cx);
            return true;
        }
        if self.mark_active_chat(event, cx) {return true;}
        if typing || self.settings.is_some() || self.server_settings.is_some() {
            return false;
        }
        if self.chat_input_shortcut(event, window, cx) {
            return true;
        }
        if ctrl && !m.alt && !m.shift {
            if let Some(digit) = key.parse::<usize>().ok().filter(|d| (1..=9).contains(d)) {
                if self.data().is_some_and(|d| d.guilds.len() >= digit) {
                    self.select_by_user(Some(digit - 1), cx);
                }
                return true;
            }
            match key {
                "p" => {
                    self.toggle_pins(cx);
                    return true;
                }
                "," => {
                    self.open_settings(cx);
                    return true;
                }
                _ => {}
            }
        }
        if (key == "up" || key == "down") && !m.shift && (m.alt || ctrl) && !(ctrl && !m.alt) {
            let up = key == "up";
            if ctrl && m.alt {
                self.shortcut_step_server(up, cx);
            } else if m.alt && !ctrl {
                self.shortcut_step_channel(up, cx);
            }
            return true;
        }
        false
    }

    /// `Ctrl+Alt+↑/↓`: the previous / next server, wrapping.
    fn shortcut_step_server(&mut self, up: bool, cx: &mut Context<Self>) {
        let Some(count) = self.data().map(|d| d.guilds.len()).filter(|n| *n > 0) else { return };
        let current = self.server.as_ref().map(|s| s.guild);
        let next = match (current, up) {
            (None, true) => count - 1,
            (None, false) => 0,
            (Some(i), true) => if i == 0 { count - 1 } else { i - 1 },
            (Some(i), false) => if i + 1 >= count { 0 } else { i + 1 },
        };
        self.select_by_user(Some(next), cx);
    }

    /// `Alt+↑/↓`: the previous / next text or announcement channel of the open server, wrapping.
    fn shortcut_step_channel(&mut self, up: bool, cx: &mut Context<Self>) {
        let Some((Some(guild), open)) = self.open_scope() else { return };
        let channels: Vec<String> = self
            .known_channels(&guild)
            .unwrap_or_default()
            .into_iter()
            .flat_map(|category| category.channels)
            .filter(|c| c.channel_type == "text" || c.channel_type == "announcement")
            .map(|c| c.id)
            .collect();
        if channels.is_empty() {
            return;
        }
        let current = channels.iter().position(|id| *id == open);
        let next = match (current, up) {
            (None, true) => channels.len() - 1,
            (None, false) => 0,
            (Some(i), true) => if i == 0 { channels.len() - 1 } else { i - 1 },
            (Some(i), false) => if i + 1 >= channels.len() { 0 } else { i + 1 },
        };
        self.open_channel_by_user(channels[next].clone(), cx);
    }

    pub(crate) fn close_shortcuts(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.shortcuts_open {
            return false;
        }
        self.shortcuts_open = false;
        cx.notify();
        true
    }

    pub(crate) fn shortcuts_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.shortcuts_open {
            return None;
        }
        let tr = crate::i18n::tr;
        let mut content = div().p(px(24.0)).flex().flex_col().gap(px(24.0));
        for (category, label_key, icon_path) in CATEGORIES {
            let rows: Vec<_> = SHORTCUTS.iter().filter(|(c, _, _)| *c == category).collect();
            if rows.is_empty() {
                continue;
            }
            let mut list = div().flex().flex_col().gap(px(2.0));
            if category=="messaging" {list=list.child(self.read_shortcut_row(cx));}
            for (index, (_, label, keys)) in rows.into_iter().enumerate() {
                list = list.child(
                    div()
                        .id(SharedString::from(format!("shortcut-{category}-{index}")))
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(12.0))
                        .py(px(10.0))
                        .rounded(px(10.0))
                        .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.3)))
                        .child(div().text_size(px(13.0)).text_color(Theme::text_secondary()).child(tr(label)))
                        .child(Kbd::new(*keys)),
                );
            }
            content = content.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .pb(px(8.0))
                            .border_b_1()
                            .border_color(Theme::border_subtle())
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .size(px(28.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(10.0))
                                    .bg(alpha(Theme::surface_overlay(), 0.6))
                                    .child(icon(icon_path, 16.0, Theme::text_tertiary())),
                            )
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_secondary())
                                    .child(tr(label_key)),
                            ),
                    )
                    .child(list),
            );
        }
        let card = div()
            .w(px(512.0))
            .max_w_full()
            .max_h(px(self.viewport_h * 0.8))
            .flex()
            .flex_col()
            .rounded(px(16.0))
            .bg(Theme::surface_raised())
            .border_1()
            .border_color(alpha(Theme::border_strong(), 0.4))
            .shadow_lg()
            .overflow_hidden()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(24.0))
                    .py(px(20.0))
                    .border_b_1()
                    .border_color(Theme::border_subtle())
                    .child(
                        div()
                            .child(
                                div()
                                    .text_size(px(18.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_primary())
                                    .child(tr("shortcuts.title")),
                            )
                            .child(
                                div()
                                    .mt(px(2.0))
                                    .text_size(px(14.0))
                                    .text_color(Theme::text_muted())
                                    .child(tr("shortcuts.description")),
                            ),
                    )
                    .child(
                        div()
                            .id("shortcuts-close")
                            .size(px(36.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(14.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(Theme::interactive_muted()))
                            .child(icon("icons/lucide-x.svg", 20.0, Theme::text_muted()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.close_shortcuts(cx);
                            })),
                    ),
            )
            .child(div().id("shortcuts-scroll").flex_1().min_h_0().overflow_y_scroll().child(content))
            .child(
                div().flex_none().flex().flex_wrap().gap(px(8.0)).px(px(24.0)).py(px(12.0))
                    .border_t_1().border_color(Theme::border_subtle())
                    .child(jubbio_ui::Button::new("replay-app-tour", tr("tour.replayHome"))
                        .variant(jubbio_ui::ButtonVariant::Outline)
                        .icon("icons/solar-compass-bold-duotone.svg")
                        .on_click(cx.listener(|this, _, window, cx| this.replay_app_tour(false, window, cx))))
                    .when(self.can_replay_server_tour(), |footer| footer.child(
                        jubbio_ui::Button::new("replay-server-tour", tr("tour.replayServer"))
                            .variant(jubbio_ui::ButtonVariant::Outline)
                            .on_click(cx.listener(|this, _, window, cx| this.replay_app_tour(true, window, cx))),
                    )),
            );
        Some(
            gpui::deferred(
                div()
                    .id("shortcuts-backdrop")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .bg(alpha(crate::theme::tw::black(), 0.6))
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(16.0))
                    .font(crate::theme::inter(FontWeight::NORMAL))
                    .on_mouse_down(gpui::MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.close_shortcuts(cx);
                    }))
                    .child(card),
            )
            .with_priority(260)
            .into_any_element(),
        )
    }
}
