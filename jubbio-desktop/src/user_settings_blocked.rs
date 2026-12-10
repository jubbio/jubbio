//! The Blocked users page (React `BlockedUsersSettings.tsx`): header with a search toggle, the result badge, the
//! list / empty / no-result states and the unblock confirmation. Texts are the web's `privacy` namespace.
use super::*;
use crate::input::TextInput;
use crate::theme::tw;
use crate::ui::ConfirmDialog;
use gpui::{Entity, FontWeight};

#[derive(Default)]
pub struct BlockedUi {
    pub search: Option<Entity<TextInput>>,
    pub search_open: bool,
    pub confirm: Option<(i64, String)>,
    observer: Option<gpui::Subscription>,
}

fn t(key: &'static str) -> SharedString {
    SharedString::from(crate::i18n::tr(key).to_owned())
}

impl HomeView {
    fn blocked_search(&mut self, cx: &mut Context<Self>) -> Entity<TextInput> {
        let state = self.settings.as_mut().unwrap();
        if let Some(input) = state.blocked_ui.search.clone() {
            return input;
        }
        let input = cx.new(|cx| TextInput::new(crate::i18n::tr("privacy.searchUser").to_owned(), false, cx));
        let observer = cx.observe(&input, |_, _, cx| cx.notify());
        let state = self.settings.as_mut().unwrap();
        state.blocked_ui.search = Some(input.clone());
        state.blocked_ui.observer = Some(observer);
        input
    }

    fn blocked_close_search(&mut self, cx: &mut Context<Self>) {
        if let Some(input) = self.settings.as_ref().and_then(|state| state.blocked_ui.search.clone()) {
            input.update(cx, |input, cx| input.clear(cx));
        }
        if let Some(state) = self.settings.as_mut() {
            state.blocked_ui.search_open = false;
        }
        cx.notify();
    }

    pub(super) fn settings_blocked_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let search = self.blocked_search(cx);
        let query = search.read(cx).text().to_owned();
        let (unblocking, search_open, confirm) = {
            let ui = &self.settings.as_ref().unwrap().blocked_ui;
            (self.settings.as_ref().unwrap().unblocking, ui.search_open, ui.confirm.clone())
        };
        let mut all: Vec<(i64, String, String, Option<String>)> = self
            .stores
            .blocked_users
            .values()
            .filter_map(|v| {
                let id = crate::wire::id(&v["id"]).and_then(|s| s.parse::<i64>().ok())?;
                let username = v["username"].as_str().unwrap_or_default().to_owned();
                let display = v["display_name"].as_str().filter(|s| !s.is_empty()).unwrap_or(&username).to_owned();
                Some((id, display, username, v["avatar_url"].as_str().map(str::to_owned)))
            })
            .collect();
        all.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
        let total = all.len();
        let needle = query.trim().to_lowercase();
        let rows: Vec<_> = if needle.is_empty() {
            all
        } else {
            all.into_iter().filter(|row| row.1.to_lowercase().contains(&needle) || row.2.to_lowercase().contains(&needle)).collect()
        };

        let desc = if total > 0 {
            SharedString::from(crate::i18n::format("privacy.blockedUsersDescCount", &[("count", &total.to_string())]))
        } else {
            t("privacy.blockedUsersDescEmpty")
        };
        let ghost = |title: SharedString, text: SharedString, action: Option<AnyElement>| {
            let mut body = div()
                .p(px(48.0))
                .flex()
                .flex_col()
                .items_center()
                .child(div().mb(px(16.0)).child(icon("icons/solar-ghost-bold-duotone.svg", 64.0, Theme::text_muted())))
                .child(
                    div()
                        .mb(px(8.0))
                        .text_size(px(18.0))
                        .line_height(px(28.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(Theme::text_secondary())
                        .child(title),
                )
                .child(
                    div()
                        .max_w(px(448.0))
                        .text_align(gpui::TextAlign::Center)
                        .text_size(px(14.0))
                        .line_height(px(20.0))
                        .text_color(Theme::text_tertiary())
                        .child(text),
                );
            if let Some(action) = action {
                body = body.child(div().mt(px(16.0)).child(action));
            }
            body.into_any_element()
        };

        let content: AnyElement = if total == 0 {
            ghost(t("privacy.noBlockedUsers"), t("privacy.noBlockedUsersDesc"), None)
        } else if rows.is_empty() {
            let show_all = div()
                .id("blocked-show-all")
                .h(px(32.0))
                .px(px(16.0))
                .flex()
                .items_center()
                .rounded(px(6.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(alpha(Theme::surface_overlay(), 0.6))
                .text_size(px(12.0))
                .text_color(Theme::text_secondary())
                .cursor_pointer()
                .hover(|style| style.bg(Theme::interactive_active()))
                .on_click(cx.listener(|this, _, _, cx| this.blocked_close_search(cx)))
                .child(t("privacy.showAllCapital"))
                .into_any_element();
            ghost(
                t("privacy.noResults"),
                SharedString::from(crate::i18n::format("privacy.noResultsUser", &[("query", &query)])),
                Some(show_all),
            )
        } else {
            let last = rows.len() - 1;
            let mut list = div().px(px(16.0));
            for (index, (id, display, username, avatar)) in rows.iter().enumerate() {
                let id = *id;
                let avatar_el = self.avatar(avatar.as_deref(), display, 48.0, 14.0, cx);
                let busy = unblocking == Some(id);
                let target = (id, display.clone());
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .py(px(14.0))
                        .when(index != last, |row| row.border_b_1().border_color(Theme::border_default()))
                        .child(div().flex_none().child(avatar_el))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .line_height(px(22.5))
                                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                        .text_color(Theme::text_secondary())
                                        .truncate()
                                        .child(crate::name_style::name(id, display.clone())),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .line_height(px(19.5))
                                        .text_color(Theme::text_muted())
                                        .truncate()
                                        .child(SharedString::from(format!("@{username}"))),
                                ),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("unblock-{id}")))
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .px(px(12.0))
                                .py(px(8.0))
                                .rounded(px(8.0))
                                .border_1()
                                .when(Theme::is_dark(), |d| d.border_raised())
                                .border_color(if Theme::is_dark() { alpha(tw::white(), 0.15) } else { alpha(Theme::border_strong(), 0.3) })
                                .bg(alpha(Theme::surface_inset(), 0.15))
                                .text_size(px(13.0))
                                .line_height(px(19.5))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_secondary())
                                .when(busy, |button| button.opacity(0.6))
                                .when(!busy, |button| {
                                    button
                                        .cursor_pointer()
                                        .hover(|style| {
                                            style
                                                .bg(alpha(tw::emerald_500(), 0.15))
                                                .border_color(alpha(tw::emerald_400(), if Theme::is_dark() { 0.45 } else { 0.3 }))
                                                .text_color(tw::emerald_400())
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(state) = this.settings.as_mut() {
                                                state.blocked_ui.confirm = Some(target.clone());
                                            }
                                            cx.notify();
                                        }))
                                })
                                .child(if busy {
                                    crate::ui::spinner(SharedString::from(format!("unblock-spin-{id}")), 14.0, Theme::text_secondary())
                                        .into_any_element()
                                } else {
                                    icon("icons/solar-forbidden-bold-duotone.svg", 14.0, Theme::text_secondary()).into_any_element()
                                })
                                .child(t("privacy.unblock")),
                        ),
                );
            }
            list.into_any_element()
        };

        let toggle: Option<AnyElement> = (total > 0).then(|| {
            if search_open {
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div().w(px(208.0)).child(
                            crate::ui::Field::new("blocked-search", &search).icon("icons/solar-magnifer-bold-duotone.svg").box_height(32.0),
                        ),
                    )
                    .child(
                        div()
                            .id("blocked-search-close")
                            .size(px(32.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .hover(|style| style.bg(Theme::interactive_hover()))
                            .on_click(cx.listener(|this, _, _, cx| this.blocked_close_search(cx)))
                            .child(icon("icons/lucide-x.svg", 14.0, Theme::text_tertiary())),
                    )
                    .into_any_element()
            } else {
                div()
                    .id("blocked-search-open")
                    .size(px(32.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .hover(|style| style.bg(Theme::interactive_hover()))
                    .on_click(cx.listener(|this, _, window, cx| {
                        if let Some(state) = this.settings.as_mut() {
                            state.blocked_ui.search_open = true;
                        }
                        if let Some(input) = this.settings.as_ref().and_then(|state| state.blocked_ui.search.clone()) {
                            input.read(cx).focus(window);
                        }
                        cx.notify();
                    }))
                    .child(icon("icons/solar-magnifer-bold-duotone.svg", 14.0, Theme::text_tertiary()))
                    .into_any_element()
            }
        });

        let mut section = div().flex().flex_col().child(
            div()
                .mb(px(16.0))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    crate::ui::SectionHeader::new(t("privacy.blockedUsers"))
                        .icon("icons/solar-shield-bold-duotone.svg")
                        .description(desc),
                )
                .children(toggle),
        );
        if !query.trim().is_empty() {
            section = section.child(
                div()
                    .mb(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .px(px(12.0))
                            .py(px(4.0))
                            .rounded_full()
                            .border_1()
                            .border_color(Theme::border_default())
                            .bg(alpha(Theme::surface_overlay(), 0.6))
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .text_color(Theme::text_secondary())
                            .child(icon("icons/solar-magnifer-bold-duotone.svg", 12.0, Theme::text_tertiary()))
                            .child(div().font(crate::theme::inter(FontWeight::MEDIUM)).child(SharedString::from(rows.len().to_string())))
                            .child(t("privacy.resultsFound")),
                    )
                    .child(
                        div()
                            .id("blocked-show-all-link")
                            .px(px(10.0))
                            .py(px(4.0))
                            .rounded(px(6.0))
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .text_color(Theme::text_tertiary())
                            .cursor_pointer()
                            .hover(|style| style.bg(alpha(Theme::interactive_hover(), 0.6)).text_color(Theme::text_secondary()))
                            .on_click(cx.listener(|this, _, _, cx| this.blocked_close_search(cx)))
                            .child(t("privacy.showAll")),
                    ),
            );
        }
        section = section.child(
            div()
                .w_full()
                .rounded(px(8.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(alpha(Theme::surface_raised(), 0.4))
                .overflow_hidden()
                .child(content),
        );
        let mut page = super::page::page().child(section);
        if let Some((id, name)) = confirm {
            let close = |this: &mut Self, cx: &mut Context<Self>| {
                if let Some(state) = this.settings.as_mut() {
                    state.blocked_ui.confirm = None;
                }
                cx.notify();
            };
            page = page.child(
                ConfirmDialog::new("blocked-unblock", t("privacy.unblock"))
                    .icon("icons/solar-forbidden-bold-duotone.svg")
                    .subject(SharedString::from(name))
                    .description(t("privacy.unblockConfirmDesc"))
                    .confirm_label(t("privacy.unblock"))
                    .cancel_label(t("privacy.cancel"))
                    .on_confirm(cx.listener(move |this, _, _, cx| {
                        close(this, cx);
                        this.settings_unblock_user(id, cx);
                    }))
                    .on_cancel(cx.listener(move |this, _, _, cx| close(this, cx)))
                    .on_dismiss({
                        let view = cx.entity();
                        move |_, cx| {
                            view.update(cx, |this, cx| {
                                if let Some(state) = this.settings.as_mut() {
                                    state.blocked_ui.confirm = None;
                                }
                                cx.notify();
                            })
                        }
                    }),
            );
        }
        page.into_any_element()
    }
}
