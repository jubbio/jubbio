//! The Deleted servers page (React `DeletedServersSettings.tsx`): the servers that can still be restored within 30
//! days, searchable, each with its expiry bar and a restore confirmation. Texts are the web's `serverSettings`
//! namespace (`deletedServers.*`).
use super::*;
use crate::input::TextInput;
use crate::rest::guilds::RestorableGuild;
use crate::theme::tw;
use gpui::{Entity, FontWeight};

const TOTAL_DAYS: f32 = 30.0;

#[derive(Default)]
pub struct DeletedUi {
    pub servers: Option<crate::home::Fetch<Vec<RestorableGuild>>>,
    pub search: Option<Entity<TextInput>>,
    pub search_open: bool,
    pub restoring: Option<String>,
    /// The restore popover: the server and where it opens.
    pub popover: Option<(String, gpui::Point<gpui::Pixels>)>,
    observer: Option<gpui::Subscription>,
}

fn d(key: &str) -> SharedString {
    SharedString::from(crate::i18n::tr_dynamic(&format!("serverSettings.deletedServers.{key}")).to_owned())
}

fn dfmt(key: &str, arguments: &[(&str, &str)]) -> SharedString {
    SharedString::from(crate::i18n::format(&format!("serverSettings.deletedServers.{key}"), arguments))
}

fn initials(name: &str) -> String {
    name.split(' ').filter_map(|word| word.chars().next()).take(2).collect::<String>().to_uppercase()
}

/// `toLocaleDateString(undefined, { day: 'numeric', month: 'long', year: 'numeric' })`
fn date_label(stamp: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(stamp)
        .map(|date| crate::dates::date(&date.with_timezone(&chrono::Local), crate::dates::DateStyle::Long))
        .unwrap_or_else(|_| stamp.to_owned())
}

fn outline_button(id: impl Into<gpui::ElementId>) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .h(px(32.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.0))
        .border_1()
        .border_color(Theme::border_default())
        .text_size(px(13.0))
        .font(crate::theme::inter(FontWeight::MEDIUM))
        .text_color(Theme::text_secondary())
        .cursor_pointer()
        .hover(|style| style.bg(Theme::interactive_hover()))
}

impl HomeView {
    pub(super) fn settings_fetch_deleted(&mut self, session: crate::C, epoch: u64, cx: &mut Context<Self>) {
        if let Some(state) = self.settings.as_mut() {
            state.deleted_ui.servers = Some(crate::home::Fetch::Loading);
        }
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::guilds::get_restorable_guilds(&api).map(|response| response.guilds)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.settings.as_mut() {
                    if state.fetch_epoch != epoch {
                        return;
                    }
                    state.deleted_ui.servers = Some(match result {
                        Ok(mut servers) => {
                            servers.sort_by_key(|server| server.days_remaining);
                            crate::home::Fetch::Ready(servers)
                        }
                        Err(error) => crate::home::Fetch::Failed(error.message),
                    });
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn deleted_search(&mut self, cx: &mut Context<Self>) -> Entity<TextInput> {
        if let Some(input) = self.settings.as_ref().and_then(|state| state.deleted_ui.search.clone()) {
            return input;
        }
        let input = cx.new(|cx| TextInput::new(d("searchServer").to_string(), false, cx));
        let observer = cx.observe(&input, |_, _, cx| cx.notify());
        let state = self.settings.as_mut().unwrap();
        state.deleted_ui.search = Some(input.clone());
        state.deleted_ui.observer = Some(observer);
        input
    }

    fn deleted_clear_search(&mut self, cx: &mut Context<Self>) {
        if let Some(input) = self.settings.as_ref().and_then(|state| state.deleted_ui.search.clone()) {
            input.update(cx, |input, cx| input.clear(cx));
        }
        if let Some(state) = self.settings.as_mut() {
            state.deleted_ui.search_open = false;
        }
        cx.notify();
    }

    fn deleted_restore(&mut self, server: RestorableGuild, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        if let Some(state) = self.settings.as_mut() {
            state.deleted_ui.restoring = Some(server.id.clone());
            state.deleted_ui.popover = None;
        }
        cx.notify();
        let id = server.id.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::guilds::restore_guild(&api, &id)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.settings.as_mut() {
                    state.deleted_ui.restoring = None;
                    if result.is_ok() {
                        if let Some(crate::home::Fetch::Ready(list)) = state.deleted_ui.servers.as_mut() {
                            list.retain(|item| item.id != server.id);
                        }
                    }
                }
                match result {
                    Ok(response) => {
                        let message = if response.message.is_empty() {
                            dfmt("restoreSuccess", &[("name", &server.name)]).to_string()
                        } else {
                            response.message
                        };
                        this.toast(crate::auth::ToastKind::Success, &message, "", cx);
                    }
                    Err(error) => {
                        let message = if error.message.is_empty() { d("restoreError").to_string() } else { error.message };
                        this.toast(crate::auth::ToastKind::Error, &message, "", cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn settings_deleted_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let search = self.deleted_search(cx);
        let query = search.read(cx).text().to_owned();
        let (servers, search_open, restoring, popover) = {
            let ui = &self.settings.as_ref().unwrap().deleted_ui;
            (
                match &ui.servers {
                    Some(crate::home::Fetch::Ready(list)) => Some(Ok(list.clone())),
                    Some(crate::home::Fetch::Failed(message)) => Some(Err(message.clone())),
                    _ => None,
                },
                ui.search_open, ui.restoring.clone(), ui.popover.clone())
        };
        let servers = match servers {
            Some(Ok(list)) => list,
            Some(Err(message)) => {
                return div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .py(px(64.0))
                    .child(
                        div()
                            .size(px(64.0))
                            .mb(px(16.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(alpha(tw::red_500(), 0.1))
                            .child(icon("icons/solar-danger-circle-bold-duotone.svg", 32.0, tw::red_400())),
                    )
                    .child(
                        div()
                            .mb(px(8.0))
                            .text_size(px(18.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_secondary())
                            .child(d("errorOccurred")),
                    )
                    .child(
                        div()
                            .mb(px(16.0))
                            .max_w(px(448.0))
                            .text_align(gpui::TextAlign::Center)
                            .text_size(px(14.0))
                            .text_color(Theme::text_tertiary())
                            .child(SharedString::from(if message.is_empty() { d("loadError").to_string() } else { message })),
                    )
                    .child(outline_button("deleted-retry").h(px(36.0)).px(px(16.0)).text_size(px(14.0)).on_click(cx.listener(|this, _, _, cx| {
                        if let Some(session) = this.data().map(|data| data.session.clone()) {
                            let epoch = this.settings.as_ref().map_or(0, |state| state.fetch_epoch);
                            this.settings_fetch_deleted(session, epoch, cx);
                        }
                    })).child(d("retry")))
                    .into_any_element();
            }
            // the parent shows its skeleton while loading
            _ => return div().into_any_element(),
        };

        let title = |count_text: SharedString| {
            crate::ui::SectionHeader::new(d("title")).icon("icons/solar-trash-bin-trash-bold-duotone.svg").description(count_text)
        };
        let ghost = |heading: SharedString, text: SharedString, action: Option<AnyElement>| {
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
                        .child(heading),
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

        if servers.is_empty() {
            return div()
                .flex()
                .flex_col()
                .child(div().mb(px(16.0)).child(title(d("emptyDesc"))))
                .child(ghost(d("noDeletedServers"), d("noDeletedServersDesc"), None))
                .into_any_element();
        }

        let needle = query.trim().to_lowercase();
        let shown: Vec<RestorableGuild> =
            servers.iter().filter(|server| needle.is_empty() || server.name.to_lowercase().contains(&needle)).cloned().collect();

        let toggle: AnyElement = if search_open {
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(div().w(px(208.0)).child(
                    crate::ui::Field::new("deleted-search", &search).icon("icons/solar-magnifer-bold-duotone.svg").box_height(32.0),
                ))
                .child(
                    div()
                        .id("deleted-search-close")
                        .size(px(32.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .hover(|style| style.bg(Theme::interactive_hover()))
                        .on_click(cx.listener(|this, _, _, cx| this.deleted_clear_search(cx)))
                        .child(icon("icons/lucide-x.svg", 14.0, Theme::text_tertiary())),
                )
                .into_any_element()
        } else {
            div()
                .id("deleted-search-open")
                .size(px(32.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.0))
                .cursor_pointer()
                .hover(|style| style.bg(Theme::interactive_hover()))
                .on_click(cx.listener(|this, _, window, cx| {
                    if let Some(state) = this.settings.as_mut() {
                        state.deleted_ui.search_open = true;
                    }
                    if let Some(input) = this.settings.as_ref().and_then(|state| state.deleted_ui.search.clone()) {
                        input.read(cx).focus(window);
                    }
                    cx.notify();
                }))
                .child(icon("icons/solar-magnifer-bold-duotone.svg", 14.0, Theme::text_tertiary()))
                .into_any_element()
        };

        let mut page = super::page::page().gap(24.0).child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(title(dfmt("restorableCount", &[("count", &servers.len().to_string())])))
                .child(toggle),
        );
        if !query.trim().is_empty() {
            page = page.child(
                div()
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
                            .child(div().font(crate::theme::inter(FontWeight::MEDIUM)).child(SharedString::from(shown.len().to_string())))
                            .child(d("resultsFound")),
                    )
                    .child(
                        div()
                            .id("deleted-show-all-link")
                            .px(px(10.0))
                            .py(px(4.0))
                            .rounded(px(6.0))
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .text_color(Theme::text_tertiary())
                            .cursor_pointer()
                            .hover(|style| style.bg(alpha(Theme::interactive_hover(), 0.6)).text_color(Theme::text_secondary()))
                            .on_click(cx.listener(|this, _, _, cx| this.deleted_clear_search(cx)))
                            .child(d("showAll")),
                    ),
            );
        }
        // the restore-period info box
        page = page.child(
            div()
                .p(px(16.0))
                .rounded(px(12.0))
                .bg(alpha(tw::blue_500(), 0.05))
                .border_1()
                .border_color(alpha(tw::blue_500(), 0.2))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(12.0))
                        .child(
                            div()
                                .mt(px(2.0))
                                .size(px(20.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(alpha(tw::blue_500(), 0.2))
                                .child(icon("icons/solar-clock-circle-bold-duotone.svg", 12.0, tw::blue_400())),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .text_color(Theme::text_secondary())
                                .child(
                                    div()
                                        .mb(px(4.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(tw::blue_400())
                                        .child(d("restoreTimeTitle")),
                                )
                                .child(d("restoreTimeDesc")),
                        ),
                ),
        );

        if shown.is_empty() {
            let show_all = div()
                .id("deleted-show-all")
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
                .on_click(cx.listener(|this, _, _, cx| this.deleted_clear_search(cx)))
                .child(d("showAllCapital"))
                .into_any_element();
            page = page.child(ghost(d("noResults"), dfmt("noResultsServer", &[("query", &query)]), Some(show_all)));
        } else {
            let mut list = div().flex().flex_col().gap(px(12.0));
            for server in shown.iter() {
                list = list.child(self.deleted_row(server, restoring.as_deref(), cx));
            }
            page = page.child(list);
        }

        if let Some((id, position)) = popover {
            if let Some(server) = servers.iter().find(|server| server.id == id).cloned() {
                let target = server.clone();
                page = page.child(
                    crate::ui::popover(position)
                        .anchor(gpui::Corner::TopRight)
                        .width(px(288.0))
                        .on_dismiss({
                            let view = cx.entity();
                            move |_, cx| {
                                view.update(cx, |this, cx| {
                                    if let Some(state) = this.settings.as_mut() {
                                        state.deleted_ui.popover = None;
                                    }
                                    cx.notify();
                                })
                            }
                        })
                        .child(
                            div()
                                .p(px(16.0))
                                .flex()
                                .flex_col()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(icon("icons/lucide-refresh-cw.svg", 20.0, Theme::accent_primary_text()))
                                        .child(
                                            div()
                                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                                .text_color(Theme::text_secondary())
                                                .child(d("restoreServer")),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap(px(4.0))
                                        .text_size(px(14.0))
                                        .line_height(px(20.0))
                                        .text_color(Theme::text_tertiary())
                                        .child(
                                            div()
                                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                                .text_color(Theme::text_secondary())
                                                .child(SharedString::from(server.name.clone())),
                                        )
                                        .child(d("restoreConfirm")),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(8.0))
                                        .pt(px(4.0))
                                        .child(outline_button("deleted-cancel").flex_1().on_click(cx.listener(|this, _, _, cx| {
                                            if let Some(state) = this.settings.as_mut() {
                                                state.deleted_ui.popover = None;
                                            }
                                            cx.notify();
                                        })).child(d("cancel")))
                                        .child(
                                            div()
                                                .id("deleted-confirm")
                                                .flex_1()
                                                .h(px(32.0))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .rounded(px(8.0))
                                                .bg(Theme::accent_primary())
                                                .text_size(px(13.0))
                                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                                .text_color(Theme::text_on_accent())
                                                .cursor_pointer()
                                                .hover(|style| style.bg(alpha(Theme::accent_primary(), 0.9)))
                                                .on_click(cx.listener(move |this, _, _, cx| this.deleted_restore(target.clone(), cx)))
                                                .child(d("restore")),
                                        ),
                                ),
                        ),
                );
            }
        }
        page.into_any_element()
    }

    fn deleted_row(&mut self, server: &RestorableGuild, restoring: Option<&str>, cx: &mut Context<Self>) -> AnyElement {
        let days = server.days_remaining;
        let critical = days <= 3;
        let soon = days <= 7;
        let progress = (days as f32 / TOTAL_DAYS).clamp(0.0, 1.0);
        let busy = restoring == Some(server.id.as_str());
        let blocked = restoring.is_some() && !busy;
        let tone = if critical { tw::red_400() } else if soon { tw::amber_400() } else { Theme::text_muted() };
        let bar = if critical { tw::red_500() } else if soon { tw::amber_500() } else { alpha(Theme::accent_primary(), 0.6) };
        let face: AnyElement = match server.avatar_url.as_deref().and_then(|url| self.images.get(url, 48, cx)) {
            Some(image) => gpui::img(image).size(px(48.0)).rounded(px(12.0)).object_fit(gpui::ObjectFit::Cover).into_any_element(),
            None => div()
                .size(px(48.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(12.0))
                .bg(Theme::surface_inset())
                .text_size(px(14.0))
                .font(crate::theme::inter(FontWeight::BOLD))
                .text_color(Theme::text_secondary())
                .child(SharedString::from(initials(&server.name)))
                .into_any_element(),
        };
        let id = server.id.clone();
        div()
            .id(SharedString::from(format!("deleted-row-{id}")))
            .p(px(16.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_raised(), 0.4))
            .hover(|style| style.bg(alpha(Theme::surface_raised(), 0.6)))
            .flex()
            .items_start()
            .gap(px(16.0))
            .child(div().flex_none().child(face))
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
                            .child(SharedString::from(server.name.clone())),
                    )
                    .child(
                        div()
                            .mt(px(4.0))
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .text_size(px(13.0))
                            .line_height(px(19.5))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .text_color(Theme::text_tertiary())
                                    .child(icon("icons/solar-users-group-rounded-bold-duotone.svg", 12.0, Theme::text_tertiary()))
                                    .child(SharedString::from(format!("{} {}", server.member_count, d("member")))),
                            )
                            .child(div().text_color(Theme::text_muted()).child("•"))
                            .child(
                                div()
                                    .text_color(Theme::text_tertiary())
                                    .child(SharedString::from(format!("{}: {}", d("deletedAt"), date_label(&server.deleted_at)))),
                            ),
                    )
                    .child(
                        div()
                            .mt(px(4.0))
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .text_size(px(13.0))
                            .line_height(px(19.5))
                            .text_color(tone)
                            .child(icon("icons/solar-clock-circle-bold-duotone.svg", 12.0, tone))
                            .child(dfmt("daysUntilDeletion", &[("days", &days.to_string())])),
                    )
                    .child(
                        div().mt(px(8.0)).child(
                            div()
                                .h(px(6.0))
                                .rounded_full()
                                .bg(Theme::surface_overlay())
                                .overflow_hidden()
                                .child(div().h_full().w(gpui::relative(progress)).rounded_full().bg(bar)),
                        ),
                    ),
            )
            .child(
                div().flex_none().child(
                    outline_button(SharedString::from(format!("deleted-restore-{id}")))
                        .px(px(12.0))
                        .gap(px(6.0))
                        .when(busy || blocked, |button| button.opacity(0.5))
                        .when(!busy && !blocked, |button| {
                            let target = id.clone();
                            button.on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                                let mut at = event.position();
                                at.y += px(16.0);
                                if let Some(state) = this.settings.as_mut() {
                                    state.deleted_ui.popover = Some((target.clone(), at));
                                }
                                cx.notify();
                            }))
                        })
                        .child(if busy {
                            crate::ui::spinner(SharedString::from(format!("deleted-spin-{id}")), 16.0, Theme::text_secondary()).into_any_element()
                        } else {
                            icon("icons/lucide-refresh-cw.svg", 16.0, Theme::text_secondary()).into_any_element()
                        })
                        .child(d(if busy { "loading" } else { "restore" })),
                ),
            )
            .into_any_element()
    }
}
