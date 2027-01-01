//! Onboarding's pending-application tab, opened by ServerButton's pending-count menu entry.
use crate::{
    home::HomeView,
    i18n::tr,
    rest::guilds::{GetGuildApplicationsOpts, GuildApplication},
    theme::Theme,
    ui::Btn,
};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};
use std::collections::HashSet;

#[derive(Default)]
pub(crate) struct Applications {
    rows: Vec<GuildApplication>,
    total: usize,
    loading: bool,
    loaded: bool,
    busy: HashSet<String>,
    revision: u64,
}
impl HomeView {
    pub(crate) fn open_guild_applications(&mut self, guild: String, cx: &mut Context<Self>) {
        if !self.resolved_guild_access(&guild).can_applications() {
            return;
        }
        self.open_server_settings(guild, cx);
        if let Some(state) = self.server_settings.as_mut() {
            state.active = "onboarding";
            state.applications_open = true;
        }
        self.ss_load_applications(true, cx);
    }
    fn ss_load_applications(&mut self, reset: bool, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        if !self.resolved_guild_access(&state.guild_id).can_applications() {
            return;
        }
        let Some(state) = self.server_settings.as_mut() else {
            return;
        };
        let guild = state.guild_id.clone();
        let instance = state.instance;
        let apps = state.applications.get_or_insert_with(Default::default);
        if apps.loading {
            return;
        }
        apps.loading = true;
        apps.revision = apps.revision.wrapping_add(1);
        let revision = apps.revision;
        let offset = if reset { 0 } else { apps.rows.len() };
        let request = guild.clone();
        self.run_in_background(
            move |api| {
                crate::rest::guilds::get_guild_applications(
                    &api,
                    &request,
                    Some(&GetGuildApplicationsOpts {
                        status: Some(0),
                        limit: Some(25),
                        offset: Some(offset as i64),
                    }),
                )
            },
            move |this, result, cx| {
                if !this.resolved_guild_access(&guild).can_applications() {
                    return;
                }
                let Some(state) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                else {
                    return;
                };
                let Some(apps) = state.applications.as_mut().filter(|a| a.revision == revision) else {
                    return;
                };
                apps.loading = false;
                if let Ok(reply) = result {
                    apps.loaded = true;
                    apps.total = reply.total.max(0) as usize;
                    if reset {
                        apps.rows.clear();
                    }
                    for row in reply.applications {
                        if !apps.rows.iter().any(|old| old.id == row.id) {
                            apps.rows.push(row);
                        }
                    }
                    this.stores.pending_applications.insert(guild, apps.total as u64);
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }
    fn ss_review_application(&mut self, id: String, approve: bool, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        if !self.resolved_guild_access(&state.guild_id).can_applications() {
            return;
        }
        let Some(state) = self.server_settings.as_mut() else {
            return;
        };
        let guild = state.guild_id.clone();
        let instance = state.instance;
        let Some(apps) = state.applications.as_mut() else {
            return;
        };
        if apps.loading || !apps.busy.insert(id.clone()) {
            return;
        }
        let request = guild.clone();
        let target = id.clone();
        self.run_in_background(
            move |api| {
                if approve {
                    crate::rest::guilds::approve_application(&api, &request, &target).map(|r| r.pending_total)
                } else {
                    crate::rest::guilds::reject_application(&api, &request, &target, None).map(|r| r.pending_total)
                }
            },
            move |this, result, cx| {
                let Some(state) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                else {
                    return;
                };
                let Some(apps) = state.applications.as_mut() else {
                    return;
                };
                apps.busy.remove(&id);
                if let Ok(total) = result {
                    apps.rows.retain(|row| row.id != id);
                    apps.total = total.max(0) as usize;
                    this.stores.pending_applications.insert(guild, apps.total as u64);
                } else if let Err(error) = result {
                    if let Some(notice) = crate::rest::guilds::JoinRequirements::from_error(&error) {
                        this.toast(crate::auth::ToastKind::Error, tr("guildTools.joinTitle"), notice.reviewer_message(), cx);
                    }
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }
    pub(crate) fn ss_onboarding_application(&mut self, cx: &mut Context<Self>) -> AnyElement {
        use crate::theme::{alpha, tw};
        use crate::ui::icon;
        use gpui::FontWeight;
        let show = self.server_settings.as_ref().is_some_and(|s| s.applications_open);
        let pending = self.server_settings.as_ref().and_then(|s| s.applications.as_ref()).map_or(0, |a| a.total);
        // pill switcher
        let pill = |applications: bool, key: &'static str, path: &'static str, count: usize, cx: &mut Context<Self>| {
            let active = applications == show;
            div()
                .id(SharedString::from(format!("onboarding-tab-{applications}")))
                .flex_1()
                .px(px(12.0))
                .py(px(8.0))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .rounded(px(8.0))
                .cursor_pointer()
                .text_size(px(14.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .when(active, |d| d.bg(Theme::surface_raised()).text_color(Theme::text_primary()).shadow_sm())
                .when(!active, |d| d.text_color(Theme::text_muted()).hover(|s| s.text_color(Theme::text_secondary())))
                .child(icon(path, 16.0, if active { Theme::text_primary() } else { Theme::text_muted() }))
                .child(crate::i18n::tr(key))
                .when(count > 0, |d| {
                    d.child(
                        div()
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded_full()
                            .bg(Theme::accent_primary())
                            .text_color(Theme::on_accent_button())
                            .text_size(px(10.0))
                            .line_height(px(10.0))
                            .font(crate::theme::inter(FontWeight::BOLD))
                            .child(count.to_string()),
                    )
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(state) = this.server_settings.as_mut() {
                        state.applications_open = applications;
                    }
                    cx.notify();
                }))
        };
        let mut root = div().flex().flex_col().gap(px(20.0)).child(
            div()
                .flex()
                .gap(px(4.0))
                .p(px(4.0))
                .rounded(px(10.0))
                .bg(alpha(Theme::surface_inset(), 0.3))
                .child(pill(false, "serverSettings.onboarding.applicationQuestions", "icons/solar-document-text-bold-duotone.svg", 0, cx))
                .child(pill(true, "serverSettings.onboarding.pendingApplications", "icons/solar-inbox-bold-duotone.svg", pending, cx)),
        );
        if !show {
            return root.child(self.ss_onboarding_questions(cx)).into_any_element();
        }
        let needed = self.server_settings.as_ref().and_then(|s| s.applications.as_ref()).is_none();
        if needed {
            self.ss_load_applications(true, cx);
        }
        let Some(apps) = self.server_settings.as_ref().and_then(|s| s.applications.as_ref()) else {
            return root.into_any_element();
        };
        let rows = apps.rows.clone();
        let loading = apps.loading;
        let loaded = apps.loaded;
        let total = apps.total;
        let busy = apps.busy.clone();
        let mut list = div().flex().flex_col().gap(px(12.0));
        if loading && rows.is_empty() {
            list = list.child(
                div()
                    .py(px(32.0))
                    .flex()
                    .justify_center()
                    .child(crate::ui::spinner("applications-loading", 24.0, Theme::accent_primary())),
            );
        } else if !loaded && !loading {
            list = list.child(
                Btn::new("applications-retry", tr("common.retry"))
                    .on_click(cx.listener(|this, _, _, cx| this.ss_load_applications(true, cx))),
            );
        } else if loaded && rows.is_empty() {
            list = list.child(
                div()
                    .py(px(40.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .text_center()
                    .child(div().mb(px(8.0)).child(icon("icons/solar-inbox-bold-duotone.svg", 40.0, Theme::text_muted())))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(Theme::text_muted())
                            .child(crate::i18n::tr("serverSettings.onboarding.noApplications")),
                    ),
            );
        }
        for row in &rows {
            let date = chrono::DateTime::parse_from_rfc3339(&row.created_at)
                .ok()
                .map(|d| {
                    use chrono::Datelike as _;
                    let d = d.with_timezone(&chrono::Local);
                    crate::dates::label(
                        crate::dates::Ymd { y: d.year(), m: d.month(), d: d.day() },
                        crate::dates::DateStyle::Short,
                    )
                })
                .unwrap_or_else(|| row.created_at.split('T').next().unwrap_or("").to_owned());
            let mut card = div()
                .p(px(16.0))
                .rounded(px(14.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(alpha(Theme::surface_raised(), 0.3))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_secondary())
                                .child(SharedString::from(format!(
                                    "{}: #{}",
                                    crate::i18n::tr("serverSettings.onboarding.applicant"),
                                    row.user_id
                                ))),
                        )
                        .child(div().text_size(px(12.0)).text_color(Theme::text_muted()).child(SharedString::from(date))),
                );
            if !row.answers.is_empty() {
                let mut answers = div().pl(px(8.0)).border_l_2().border_color(Theme::border_default()).flex().flex_col().gap(px(8.0));
                for answer in &row.answers {
                    answers = answers.child(
                        div()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_muted())
                                    .child(SharedString::from(answer.question.clone())),
                            )
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .text_color(Theme::text_secondary())
                                    .child(SharedString::from(answer.answer.clone())),
                            ),
                    );
                }
                card = card.child(answers);
            }
            let id = row.id.clone();
            let working = busy.contains(&id);
            let action = |approve: bool, cx: &mut Context<Self>| {
                let id = id.clone();
                let (ink, fill, path, key) = if approve {
                    (tw::green_400(), tw::green_500(), "icons/solar-check-circle-bold.svg", "serverSettings.onboarding.approve")
                } else {
                    (tw::red_400(), tw::red_500(), "icons/lucide-circle-x.svg", "serverSettings.onboarding.reject")
                };
                let base = div()
                    .id(SharedString::from(format!("application-{id}-{approve}")))
                    .px(px(12.0))
                    .py(px(6.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .rounded(px(10.0))
                    .bg(alpha(fill, 0.1))
                    .text_color(ink)
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .child(icon(path, 16.0, ink))
                    .child(crate::i18n::tr(key));
                if working || loading {
                    base.opacity(0.5).cursor_not_allowed()
                } else {
                    base.cursor_pointer()
                        .hover(move |s| s.bg(alpha(fill, 0.2)))
                        .on_click(cx.listener(move |this, _, _, cx| this.ss_review_application(id.clone(), approve, cx)))
                }
            };
            card = card.child(div().pt(px(4.0)).flex().gap(px(8.0)).child(action(true, cx)).child(action(false, cx)));
            list = list.child(card);
        }
        if loaded && !loading && rows.len() < total {
            list = list.child(
                div()
                    .id("applications-more")
                    .w_full()
                    .py(px(8.0))
                    .flex()
                    .justify_center()
                    .rounded(px(10.0))
                    .cursor_pointer()
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::accent_primary_text())
                    .hover(|s| s.bg(alpha(Theme::accent_primary(), 0.05)))
                    .child(crate::i18n::tr("search.loadMore"))
                    .on_click(cx.listener(|this, _, _, cx| this.ss_load_applications(false, cx))),
            );
        }
        root = root.child(list);
        root.into_any_element()
    }
}
