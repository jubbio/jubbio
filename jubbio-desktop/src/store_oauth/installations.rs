//! Account installs only grant command access. A group install is a separate
//! membership change with an explicit history grant for one selected group.
use super::*;
use crate::{i18n::tr as label, menus::Owner, ui::MenuEntry};
use reqwest::Method;
use serde_json::Value;
mod model;
#[cfg(test)]
mod tests;
use model::{Group, Mode};
use super::targets::valid_id;
pub(crate) use model::{Consent, Options, PersonalBot};

fn picture(url: &str, key: String, side: u32, fallback: &'static str, cx: &mut Context<HomeView>) -> AnyElement {
    let image = (!url.trim().is_empty())
        .then(|| crate::media::Images.get_cover(url, side, side, cx))
        .flatten();
    let radius = px(if side >= 44 { 12. } else { 8. });
    let frame = div()
        .size(px(side as f32))
        .flex_none()
        .rounded(radius)
        .overflow_hidden();
    if let Some(image) = image {
        frame.child(
            crate::media::picture(image, key)
                .size_full()
                .rounded(radius)
                .object_fit(gpui::ObjectFit::Cover),
        )
    } else {
        frame
            .flex()
            .items_center()
            .justify_center()
            .bg(alpha(Theme::accent_primary(), 0.1))
            .child(icon(
                fallback,
                if side >= 44 { 24. } else { 20. },
                Theme::accent_primary_text(),
            ))
    }
    .into_any_element()
}

impl PersonalBot {
    pub(crate) fn avatar(&self, surface: &str, side: u32, cx: &mut Context<HomeView>) -> AnyElement {
        picture(
            &self.avatar_url,
            format!("bot-{surface}-{}", self.application_id),
            side,
            "icons/solar-bot-bold-duotone.svg",
            cx,
        )
    }
}

impl Options {
    fn entries(&self) -> Vec<MenuEntry> {
        let mut rows = vec![];
        if self.guild() {
            rows.push(MenuEntry::item("guild", label("botInstall.guild")).icon("icons/solar-server-bold-duotone.svg"));
        }
        if self.group() {
            let mut group = MenuEntry::item("group", label("botInstall.group_dm"))
                .icon("icons/solar-users-group-rounded-bold-duotone.svg");
            if self.groups.is_empty() {
                group = group.description(label("botInstall.noGroups")).disabled(true);
            }
            rows.push(group);
        }
        if let Some(mode) = self.personal() {
            rows.push(
                MenuEntry::item(
                    "personal",
                    label(if mode == Mode::Remove {
                        "botInstall.remove"
                    } else {
                        "botInstall.personal"
                    }),
                )
                .icon(if mode == Mode::Remove {
                    "icons/solar-trash-bin-trash-bold-duotone.svg"
                } else {
                    "icons/solar-user-rounded-bold-duotone.svg"
                }),
            );
        }
        if rows.is_empty() {
            rows.push(MenuEntry::item("none", label("botInstall.unavailable")).disabled(true));
        }
        rows
    }
}

fn management_path() -> String {
    format!(
        "{} › {} › {}",
        label("settings.title"),
        label("settings.connections"),
        label("botInstall.mine"),
    )
}

impl HomeView {
    pub(crate) fn bench_bot_consent(&mut self, case: &str, cx: &mut Context<Self>) {
        let data: Options = serde_json::from_value(serde_json::json!({
            "application_id":"501","name":"Atlas","bot_user_id":71,"client_id":"atlas",
            "targets":{"guild":true,"group_dm":true,"personal":true},"installed":case=="remove",
            "groups":[
                {"id":"701","name":"Tasarım ekibi"},
                {"id":"702","name":"Hafta sonu oyunları"},
                {"id":"703","name":"Etkinlik ve turnuva takvimi"}
            ]
        }))
        .unwrap();
        let mode = match case {
            "personal" => Mode::Personal,
            "remove" => Mode::Remove,
            _ => Mode::Group,
        };
        self.bot_consent(data.bot, mode, data.groups, cx);
        if let Some(state) = self
            .bot_consent
            .as_mut()
            .filter(|s| s.mode == Mode::Group && case != "group-empty")
        {
            state.select("702");
            state.grant("702", true);
            state.failed = case == "group-error";
            state.busy = case == "group-loading";
        }
    }

    pub(crate) fn bot_install_menu(
        &mut self,
        app: String,
        guilds: Option<Vec<String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.oauth_consent_open() || !valid_id(&app) {
            return;
        }
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        let epoch = crate::navigation::next_request_epoch();
        let generation = self.realtime.generation;
        let at = window.mouse_position();
        self.show_menu(
            Owner::BotInstall(epoch, None),
            vec![MenuEntry::item("loading", label("common.loading")).disabled(true)],
            vec![],
            at,
            window,
            cx,
        );
        let work = cx.background_spawn(async move {
            crate::app_api::AppApi::for_session(session, 0)
                .and_then(|api| {
                    api.silent_json::<Options>(Method::GET, &format!("/api/v1/bot-installations/{app}"), None)
                })
                .ok()
                .and_then(|options| options.bind(&app, guilds, generation))
        });
        cx.spawn_in(window, async move |view, cx| {
            let result = work.await;
            let _ = view.update_in(cx, |this, _, cx| {
                if this.realtime.generation != generation
                    || !matches!(this.open_menu.as_ref().map(|m|&m.owner),Some(Owner::BotInstall(k,None)) if *k==epoch)
                {
                    return;
                }
                if let Some(open) = this.open_menu.as_mut() {
                    let entries = match result {
                        Some(data) => {
                            let entries = data.entries();
                            open.owner = Owner::BotInstall(epoch, Some(Box::new(data)));
                            entries
                        }
                        None => vec![MenuEntry::item("error", label("botInstall.failed")).disabled(true)],
                    };
                    open.menu.update(cx, |menu, cx| menu.set_entries(entries, cx));
                }
            });
        })
        .detach();
    }

    pub(crate) fn bot_install_picked(&mut self, data: Options, key: &str, cx: &mut Context<Self>) {
        self.open_menu = None;
        if data.generation != self.realtime.generation || self.oauth_consent_open() {
            return;
        }
        match key {
            "guild" if data.guild() => {
                self.close_user_popover(cx);
                self.close_profile_modal(cx);
                self.open_oauth(data.client_id, None, data.guilds, cx);
            }
            "group" if data.group() && !data.groups.is_empty() => {
                self.bot_consent(data.bot, Mode::Group, data.groups, cx)
            }
            "personal" => {
                if let Some(mode) = data.personal() {
                    self.bot_consent(data.bot, mode, vec![], cx);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn remove_personal_bot(&mut self, bot: PersonalBot, cx: &mut Context<Self>) {
        self.bot_consent(bot, Mode::Remove, vec![], cx);
    }
    fn bot_consent(&mut self, bot: PersonalBot, mode: Mode, groups: Vec<Group>, cx: &mut Context<Self>) {
        if self.oauth_consent_open() || !valid_id(&bot.application_id) {
            return;
        }
        self.bot_consent = Some(Consent::new(
            bot,
            mode,
            groups,
            crate::navigation::next_request_epoch(),
            self.realtime.generation,
        ));
        cx.notify();
    }

    fn close_bot_consent(&mut self, cx: &mut Context<Self>) {
        if self.bot_consent.as_ref().is_some_and(Consent::can_dismiss) {
            self.bot_consent = None;
            cx.notify();
        }
    }

    fn submit_bot_consent(&mut self, epoch: u64, cx: &mut Context<Self>) {
        let Some(state) = self.bot_consent.as_mut().filter(|s| s.epoch == epoch) else {
            return;
        };
        let generation = self.realtime.generation;
        let Some(request) = state.begin(generation) else { return };
        let bot = state.bot.clone();
        let mode = request.mode;
        let app = bot.application_id.clone();
        self.run_in_background(
            move |api| {
                let method = match mode {
                    Mode::Group => Method::PATCH,
                    Mode::Remove => Method::DELETE,
                    Mode::Personal => Method::POST,
                };
                api.silent_json::<Value>(method, &request.path, request.body.as_ref())
            },
            move |this, result, cx| {
                if this.realtime.generation != generation {
                    return;
                }
                let Some(state) = this.bot_consent.as_mut().filter(|s| s.epoch == epoch) else {
                    return;
                };
                if result.is_err() {
                    state.busy = false;
                    state.failed = true;
                } else {
                    this.bot_consent = None;
                    this.close_user_popover(cx);
                    this.close_profile_modal(cx);
                    if mode != Mode::Group {
                        if let Some(settings) = this.settings.as_mut() {
                            let ui = &mut settings.connections_ui;
                            ui.personal_request = crate::navigation::next_request_epoch();
                            ui.personal.retain(|b| b.application_id != app);
                            if mode == Mode::Personal {
                                ui.personal.push(bot);
                            }
                        }
                    }
                    this.stores.profiles.invalidate_bot_installs();
                    this.ensure_open_profile_sections(cx);
                    this.guild_commands_changed(None, cx);
                    if mode == Mode::Personal {
                        this.personal_installed_notice(cx);
                    } else {
                        this.toast(
                            crate::auth::ToastKind::Success,
                            label(if mode == Mode::Remove {
                                "botInstall.removed"
                            } else {
                                "botInstall.added"
                            }),
                            "",
                            cx,
                        );
                    }
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    fn personal_installed_notice(&mut self, cx: &mut Context<Self>) {
        let generation = self.realtime.generation;
        let view = cx.entity().downgrade();
        let open = std::rc::Rc::new(move |_: &mut Window, cx: &mut gpui::App| {
            let _ = view.update(cx, |this, cx| {
                if this.realtime.generation != generation {
                    return;
                }
                if !this.settings_open() {
                    this.open_settings(cx);
                }
                this.settings_select_tab(crate::user_settings::Tab::Connections, cx);
            });
        });
        self.toast_host(cx).update(cx, |host, cx| {
            host.push_card(
                |_| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(icon("icons/solar-check-circle-bold.svg", 18., Theme::status_success()))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(14.))
                                .child(label("botInstall.added")),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(Theme::accent_primary_text())
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .child(label("connections.manage")),
                        )
                        .into_any_element()
                },
                Some(open),
                Some(std::time::Duration::from_secs(5)),
                cx,
            );
        });
    }

    pub(crate) fn bot_consent_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self
            .bot_consent
            .as_ref()
            .filter(|s| s.generation == self.realtime.generation)?;
        let dismiss = cx.entity();
        let submit = dismiss.clone();
        let cancel = dismiss.clone();
        let epoch = state.epoch;
        let heading = div()
            .flex()
            .flex_col()
            .min_w_0()
            .flex_1()
            .gap(px(2.))
            .child(
                div()
                    .truncate()
                    .text_color(Theme::text_tertiary())
                    .text_size(px(12.))
                    .child(SharedString::from(state.bot.name.clone())),
            )
            .child(
                div()
                    .text_size(px(18.))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .child(label(match state.mode {
                        Mode::Personal => "botInstall.personal",
                        Mode::Group => "botInstall.group_dm",
                        Mode::Remove => "botInstall.remove",
                    })),
            );
        let mut body = div()
            .debug_selector(|| "bot-install-body".into())
            .flex()
            .flex_col()
            .gap(px(16.))
            .p(px(20.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .pr(px(28.))
                    .child(state.bot.avatar("consent", 44, cx))
                    .child(heading),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .text_color(Theme::text_secondary())
                    .child(label(match state.mode {
                        Mode::Personal => "botInstall.privateHint",
                        Mode::Group => "groupAccess.warning",
                        Mode::Remove => "botInstall.removeHint",
                    })),
            );
        if state.mode == Mode::Personal {
            body = body.child(
                div()
                    .flex()
                    .gap(px(10.))
                    .p(px(12.))
                    .rounded(px(12.))
                    .bg(alpha(Theme::surface_overlay(), 0.6))
                    .child(icon(
                        "icons/solar-settings-bold-duotone.svg",
                        16.,
                        Theme::text_tertiary(),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.))
                            .line_height(px(19.))
                            .child(
                                div()
                                    .text_color(Theme::text_secondary())
                                    .child(label("botInstall.manageHint")),
                            )
                            .child(
                                div()
                                    .text_color(Theme::text_primary())
                                    .child(SharedString::from(management_path())),
                            ),
                    ),
            );
        }
        if state.mode == Mode::Group {
            let mut list = div()
                .id("bot-install-groups")
                .max_h(px(192.))
                .overflow_y_scroll()
                .rounded(px(12.))
                .border_1()
                .border_color(Theme::border_default())
                .p(px(4.));
            for group in &state.groups {
                let id = group.id.clone();
                let selector = format!("install-group-{id}");
                list = list.child(
                    div()
                        .id(SharedString::from(selector.clone()))
                        .debug_selector(move || selector.clone())
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .p(px(8.))
                        .rounded(px(8.))
                        .child(picture(
                            &group.icon,
                            format!("bot-group-{id}"),
                            32,
                            "icons/solar-users-group-rounded-bold-duotone.svg",
                            cx,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(14.))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .truncate()
                                .child(SharedString::from(if group.name.is_empty() {
                                    format!("#{id}")
                                } else {
                                    group.name.clone()
                                })),
                        )
                        .when(id == state.selected, |row| {
                            row.bg(alpha(Theme::accent_primary(), 0.1))
                                .text_color(Theme::accent_primary_text())
                                .child(icon(
                                    "icons/solar-check-circle-bold.svg",
                                    18.,
                                    Theme::accent_primary_text(),
                                ))
                        })
                        .when(!state.busy, |row| {
                            row.cursor_pointer()
                                .hover(|s| s.bg(Theme::interactive_hover()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(s) = this.bot_consent.as_mut().filter(|s| s.epoch == epoch) {
                                        s.select(&id);
                                        cx.notify()
                                    }
                                }))
                        }),
                );
            }
            let check = cx.entity();
            let selected = state.selected.clone();
            let selected_for_label = selected.clone();
            body = body.child(list).child(
                div()
                    .debug_selector(|| "bot-history-consent".into())
                    .flex()
                    .items_start()
                    .gap(px(10.))
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .text_color(Theme::text_secondary())
                    .when(state.selected.is_empty() || state.busy, |line| line.opacity(0.60))
                    .child(
                        jubbio_ui::Checkbox::new("bot-history", state.allow)
                            .disabled(state.selected.is_empty() || state.busy)
                            .on_change(move |value, _, cx| {
                                check.update(cx, |this, cx| {
                                    if let Some(s) = this.bot_consent.as_mut().filter(|s| s.epoch == epoch) {
                                        s.grant(&selected, *value);
                                        cx.notify()
                                    }
                                });
                            }),
                    )
                    .child(
                        div()
                            .id("bot-history-label")
                            .flex_1()
                            .min_w_0()
                            .child(label("groupAccess.allow"))
                            .when(!state.selected.is_empty() && !state.busy, |text| {
                                text.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(s) = this.bot_consent.as_mut().filter(|s| s.epoch == epoch) {
                                        s.grant(&selected_for_label, !s.allow);
                                        cx.notify();
                                    }
                                }))
                            }),
                    ),
            );
        }
        body = body
            .when(state.failed, |d| {
                d.child(
                    div()
                        .debug_selector(|| "bot-install-error".into())
                        .text_color(Theme::danger())
                        .child(label("botInstall.failed")),
                )
            })
            .child(
                div()
                    .flex()
                    .gap(px(10.))
                    .child(
                        div().w(px(104.)).flex_none().child(
                            Btn::new("bot-cancel", label("common.cancel"))
                                .kind(BtnKind::Outline)
                                .disabled(state.busy)
                                .on_click(move |_, _, cx| cancel.update(cx, |this, cx| this.close_bot_consent(cx))),
                        ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .debug_selector(|| "bot-consent-submit".into())
                            .child(
                                Btn::new(
                                    "bot-confirm",
                                    label(if state.mode == Mode::Remove {
                                        "botInstall.remove"
                                    } else {
                                        "store.add"
                                    }),
                                )
                                .kind(if state.mode == Mode::Remove {
                                    BtnKind::Danger
                                } else {
                                    BtnKind::Default
                                })
                                .loading(state.busy)
                                .disabled(!state.enabled())
                                .on_click(move |_, _, cx| {
                                    submit.update(cx, |this, cx| this.submit_bot_consent(epoch, cx))
                                }),
                            ),
                    ),
            );
        Some(
            Dialog::new("bot-install-consent")
                .max_width(420.)
                .corner_radius(16.)
                .priority(200)
                .dismiss_on_click()
                .on_dismiss(move |_, cx| dismiss.update(cx, |this, cx| this.close_bot_consent(cx)))
                .child(body)
                .into_any_element(),
        )
    }
}
