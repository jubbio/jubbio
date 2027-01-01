//! The existing blocked-users route also owns group re-entry restrictions.
#[path = "user_settings/blocked_groups.rs"]
mod blocked_groups;

use super::*;
use crate::input::TextInput;
use crate::theme::tw;
use crate::ui::{ConfirmDialog, Field, Tabs};
use gpui::{Entity, FontWeight};

const GROUP_ICON: &str = "icons/solar-users-group-rounded-bold-duotone.svg";

#[derive(Clone, Copy, PartialEq, Eq)]
struct Scope {
    user: i64,
    generation: u64,
    page: std::time::Instant,
}

struct Search {
    input: Entity<TextInput>,
    _observer: gpui::Subscription,
}

#[derive(Default)]
pub struct BlockedUi {
    scope: Option<Scope>,
    show_groups: bool,
    groups: Option<blocked_groups::BlockedGroups>,
    searches: [Option<Search>; 2],
    pub confirm: Option<(i64, String)>,
}

fn t(key: &'static str) -> SharedString {
    SharedString::from(crate::i18n::tr(key).to_owned())
}

fn search_key(value: &str) -> String {
    // Use the same case and accent folding in both tabs as in the group roster.
    crate::chat::conversation_tools::group_search_key(value.trim())
}

fn empty_state(title: SharedString, text: SharedString, action: Option<AnyElement>) -> AnyElement {
    let mut body = div()
        .px(px(16.))
        .py(px(44.))
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .mb(px(16.0))
                .child(icon("icons/solar-ghost-bold-duotone.svg", 64.0, Theme::text_muted())),
        )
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
}

fn unblock_button(id: String, label: SharedString, busy: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(SharedString::from(id.clone()))
        .debug_selector(move || id.clone())
        .flex_none()
        .flex()
        .items_center()
        .gap(px(6.0))
        .px(px(12.0))
        .py(px(8.0))
        .rounded(px(8.0))
        .border_1()
        .when(Theme::is_dark(), |d| d.border_raised())
        .border_color(if Theme::is_dark() {
            alpha(tw::white(), 0.15)
        } else {
            alpha(Theme::border_strong(), 0.3)
        })
        .bg(alpha(Theme::surface_inset(), 0.15))
        .text_size(px(13.0))
        .line_height(px(19.5))
        .font(crate::theme::inter(FontWeight::MEDIUM))
        .text_color(Theme::text_secondary())
        .when(busy, |button| button.opacity(0.6))
        .when(!busy, |button| {
            button.cursor_pointer().hover(|style| {
                style
                    .bg(alpha(tw::emerald_500(), 0.15))
                    .border_color(alpha(tw::emerald_400(), if Theme::is_dark() { 0.45 } else { 0.3 }))
                    .text_color(tw::emerald_400())
            })
        })
        .child(if busy {
            crate::ui::spinner("blocked-user-spin", 14., Theme::text_secondary()).into_any_element()
        } else {
            icon("icons/solar-forbidden-bold-duotone.svg", 14., Theme::text_secondary()).into_any_element()
        })
        .child(label)
}

impl HomeView {
    fn blocked_scope(&self) -> Option<Scope> {
        let state = self
            .settings
            .as_ref()
            .filter(|s| s.active == Tab::BlockedUsers && !s.hidden)?;
        Some(Scope {
            user: self.data()?.me.id,
            generation: self.realtime.generation,
            page: state.page_instance,
        })
    }

    fn blocked_ui_mut(&mut self) -> Option<&mut BlockedUi> {
        let scope = self.blocked_scope()?;
        let ui = &mut self.settings.as_mut()?.blocked_ui;
        (ui.scope == Some(scope)).then_some(ui)
    }

    fn select_blocked_tab(&mut self, groups: bool, cx: &mut Context<Self>) {
        let Some(ui) = self.blocked_ui_mut() else { return };
        if ui.show_groups == groups
            || ui.confirm.is_some()
            || ui.groups.as_ref().is_some_and(|g| g.confirming.is_some())
        {
            return;
        }
        // The web tabs unmount their contents. Clear the filter and any
        // previous request so a stale response cannot populate a new visit.
        ui.searches = [None, None];
        ui.groups = None;
        ui.show_groups = groups;
        if groups {
            self.load_blocked_groups(cx);
        }
        cx.notify();
    }

    pub(super) fn blocked_escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self.blocked_ui_mut().is_some_and(|ui| ui.confirm.take().is_some()) {
            cx.notify();
            return true;
        }
        if self.dismiss_blocked_group(cx) {
            return true;
        }
        if let Some(input) = self.blocked_ui_mut()
            .and_then(|ui| ui.searches[usize::from(ui.show_groups)].as_ref())
            .map(|search| search.input.clone())
        {
            if !input.read(cx).text().is_empty() {
                self.blocked_close_search(cx);
                return true;
            }
        }
        false
    }

    fn blocked_search(&mut self, groups: bool, cx: &mut Context<Self>) -> Entity<TextInput> {
        let ui = &mut self.settings.as_mut().unwrap().blocked_ui;
        let entry = ui.searches[usize::from(groups)].get_or_insert_with(|| {
            let key = if groups {
                "privacy.blockedGroups.search"
            } else {
                "privacy.searchUser"
            };
            let input = cx.new(|cx| TextInput::new(t(key), false, cx).with_text_size(13.));
            let observer = cx.observe(&input, |_, _, cx| cx.notify());
            Search {
                input,
                _observer: observer,
            }
        });
        entry.input.clone()
    }

    fn blocked_close_search(&mut self, cx: &mut Context<Self>) {
        let Some(ui) = self.blocked_ui_mut() else { return };
        if let Some(search) = &ui.searches[usize::from(ui.show_groups)] {
            search.input.update(cx, |input, cx| input.clear(cx));
        }
        cx.notify();
    }

    fn blocked_no_results(&self, groups: bool, query: &str, cx: &mut Context<Self>) -> AnyElement {
        let show_all = div()
            .id("blocked-show-all")
            .debug_selector(|| "blocked-show-all".to_owned())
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

        let key = if groups {
            "privacy.blockedGroups.noResults"
        } else {
            "privacy.noResultsUser"
        };
        empty_state(
            t("privacy.noResults"),
            crate::i18n::format(key, &[("query", query)]).into(),
            Some(show_all),
        )
    }

    fn blocked_users_content(
        &mut self,
        query: &str,
        cx: &mut Context<Self>,
    ) -> (SharedString, Option<usize>, AnyElement) {
        let unblocking = self.settings.as_ref().and_then(|s| s.unblocking);
        let mut all: Vec<(i64, String, String, Option<String>)> = self
            .stores
            .blocked_users
            .values()
            .filter_map(|v| {
                // READY and gateway events carry id. Optimistic blocks in the
                // friends store initially have only user_id. Keep them actionable.
                let id = crate::wire::id(&v["id"]).or_else(|| crate::wire::id(&v["user_id"]))
                    .and_then(|s| s.parse::<i64>().ok()).filter(|id| *id > 0)?;
                let handle = v["username"].as_str().unwrap_or_default().trim();
                let label = v["display_name"].as_str().unwrap_or_default().trim();
                let cached = (handle.is_empty() && label.is_empty()).then(|| self.participant_from_any(id)).flatten();
                let username = if handle.is_empty() {
                    cached.as_ref().map(|u| u.username.trim()).unwrap_or_default()
                } else { handle }.to_owned();
                let display = [label, cached.as_ref().map(|u|u.display_name.trim()).unwrap_or_default(), username.as_str()]
                    .into_iter().find(|s| !s.is_empty()).unwrap_or_else(|| crate::i18n::tr("server.unknownUser")).to_owned();
                Some((id, display, username, v["avatar_url"].as_str().map(str::to_owned)))
            })
            .collect();
        all.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
        let total = all.len();
        let query = query.trim();
        let needle = search_key(query.strip_prefix('@').unwrap_or(query));
        let rows: Vec<_> = if needle.is_empty() {
            all
        } else {
            all.into_iter()
                .filter(|row| search_key(&row.1).contains(&needle) || search_key(&row.2).contains(&needle))
                .collect()
        };

        let desc = if total > 0 {
            SharedString::from(crate::i18n::format(
                "privacy.blockedUsersDescCount",
                &[("count", &total.to_string())],
            ))
        } else {
            t("privacy.blockedUsersDescEmpty")
        };

        let content = if total == 0 {
            empty_state(t("privacy.noBlockedUsers"), t("privacy.noBlockedUsersDesc"), None)
        } else if rows.is_empty() {
            self.blocked_no_results(false, query, cx)
        } else {
            let last = rows.len() - 1;
            let mut list = div();
            for (index, (id, display, username, avatar)) in rows.iter().enumerate() {
                let id = *id;
                let avatar_el = self.avatar(avatar.as_deref(), display, 44.0, 14.0, cx);
                let busy = unblocking == Some(id);
                let target = (id, display.clone());
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .px(px(16.0))
                        .py(px(14.0))
                        .when(index != last, |row| {
                            row.border_b_1().border_color(Theme::border_default())
                        })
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
                                .when(!username.is_empty(), |column| column.child(
                                    div()
                                        .text_size(px(13.0))
                                        .line_height(px(19.5))
                                        .text_color(Theme::text_muted())
                                        .truncate()
                                        .child(SharedString::from(format!("@{username}"))),
                                )),
                        )
                        .child(
                            unblock_button(format!("unblock-{id}"), t("privacy.unblock"), busy).when(!busy, |button| {
                                button.on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(ui) = this.blocked_ui_mut().filter(|ui| !ui.show_groups) {
                                        ui.confirm = Some(target.clone());
                                        cx.notify();
                                    }
                                }))
                            }),
                        ),
                );
            }
            list.into_any_element()
        };
        (desc, Some(rows.len()), content)
    }

    pub(super) fn settings_blocked_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(scope) = self.blocked_scope() else {
            return div().into_any_element();
        };
        let state = self.settings.as_mut().unwrap();
        let ui = &mut state.blocked_ui;
        if ui.scope.is_some_and(|previous| previous != scope) {
            *ui = BlockedUi::default();
            state.unblocking = None;
        }
        ui.scope = Some(scope);
        let groups = ui.show_groups;
        let confirm = ui.confirm.clone();
        let input = self.blocked_search(groups, cx);
        let query = input.read(cx).text().to_owned();
        let (description, count, content) = if groups {
            let (count, content) = self.blocked_groups_content(&query, cx);
            (t("privacy.blockedGroups.description"), count, content)
        } else {
            self.blocked_users_content(&query, cx)
        };

        let tabs = Tabs::new("blocked-tabs", if groups { "groups" } else { "users" })
            .tab_with_icon(
                "users",
                t("privacy.blockedTabs.users"),
                "icons/solar-user-bold-duotone.svg",
            )
            .tab_with_icon("groups", t("privacy.blockedTabs.groups"), GROUP_ICON)
            .settings_grid(2)
            .on_change(cx.listener(move |this, key: &SharedString, _, cx| {
                if this.blocked_scope() == Some(scope) {
                    this.select_blocked_tab(key.as_ref() == "groups", cx);
                }
            }));
        let search = Field::new("blocked-search", &input)
            .icon("icons/solar-magnifer-bold-duotone.svg")
            .box_height(36.)
            .when(!query.is_empty(), |field| {
                field.right(
                    div()
                        .id("blocked-search-clear")
                        .debug_selector(|| "blocked-search-clear".to_owned())
                        .size(px(20.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .child(icon(
                            "icons/solar-close-circle-bold-duotone.svg",
                            16.,
                            Theme::text_tertiary(),
                        ))
                        .on_click(cx.listener(|this, _, _, cx| this.blocked_close_search(cx))),
                )
            });
        let toolbar = div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .mb(px(12.))
            .child(
                div()
                    .debug_selector(|| "blocked-tabs".to_owned())
                    .w(px(262.))
                    .max_w_full()
                    .child(tabs),
            )
            .child(
                div()
                    .debug_selector(|| "blocked-search".to_owned())
                    .w(px(236.))
                    .max_w_full()
                    .child(search),
            );
        let mut section = div()
            .flex()
            .flex_col()
            .child(toolbar)
            .child(
                div()
                    .mb(px(16.))
                    .text_size(px(13.))
                    .line_height(px(19.5))
                    .text_color(Theme::text_tertiary())
                    .child(description),
            );
        if let Some(count) = count.filter(|_| !query.trim().is_empty()) {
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
                            .child(icon(
                                "icons/solar-magnifer-bold-duotone.svg",
                                12.0,
                                Theme::text_tertiary(),
                            ))
                            .child(
                                div()
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .child(SharedString::from(count.to_string())),
                            )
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
                            .hover(|style| {
                                style
                                    .bg(alpha(Theme::interactive_hover(), 0.6))
                                    .text_color(Theme::text_secondary())
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.blocked_close_search(cx)))
                            .child(t("privacy.showAll")),
                    ),
            );
        }

        section = section.child(
            div()
                .w_full()
                .rounded(px(12.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(alpha(Theme::surface_raised(), 0.4))
                .overflow_hidden()
                .child(content),
        );
        let mut page = super::page::page().child(section).child(self.my_appeals_section(cx));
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
                        if this.blocked_scope() == Some(scope)
                            && this
                                .blocked_ui_mut()
                                .is_some_and(|ui| ui.confirm.as_ref().is_some_and(|v| v.0 == id))
                        {
                            close(this, cx);
                            this.settings_unblock_user(id, cx);
                        }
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

#[cfg(debug_assertions)]
impl HomeView {
    pub(crate) fn bench_dm_blocked_tab(&mut self, groups: bool, cx: &mut Context<Self>) {
        self.open_settings(cx);
        self.settings_select_tab(Tab::BlockedUsers, cx);
        for (id, handle, display) in [
            (7371, "deniz", "Deniz Şahin"),
            (7372, "mete", "Mete Burak Güneş"),
            (7373, "ipek", "İpek Çiçek • Görsel Tasarım ve Animasyon Atölyesi"),
            (7374, "beril", "Beril"),
            (7375, "ilay", "İlay Can"),
        ] {
            self.stores.blocked_users.insert(id.to_string(), serde_json::json!({
                "id":id, "username":handle, "display_name":display
            }));
        }
        if let Some(scope) = self.blocked_scope() {
            if let Some(state) = self.settings.as_mut() {
                state.blocked_ui = BlockedUi {
                    scope: Some(scope),
                    show_groups: groups,
                    groups: Some(blocked_groups::BlockedGroups::offline_example()),
                    ..Default::default()
                };
            }
        }
    }
}
