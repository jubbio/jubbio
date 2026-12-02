use super::*;
use crate::{
    rest::referrals::{DailyJubitTask, ReferralSummary},
    ui::icon,
};
use std::time::{Duration, Instant};

pub(super) fn has_tasks(value: &serde_json::Value) -> bool {
    serde_json::from_value::<ReferralSummary>(value.clone()).is_ok_and(|s| {
        s.daily_tasks
            .as_ref()
            .is_some_and(|rows| rows.iter().any(|r| r.eligible && !r.claimed))
            || !s.code.is_empty() && s.rules.points_per_invite > 0
    })
}
/// `useAvailableTasks`: the daily tasks that can be done plus the repeatable invite task.
fn available_tasks(value: &serde_json::Value) -> usize {
    serde_json::from_value::<ReferralSummary>(value.clone()).map_or(0, |summary| {
        let daily = summary.daily_tasks.as_ref().map_or(0, |rows| rows.iter().filter(|row| row.eligible && !row.claimed).count());
        daily + usize::from(!summary.code.is_empty() && summary.rules.points_per_invite > 0)
    })
}
impl HomeView {
    pub(super) fn dashboard_tick(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.home_dash.as_mut() else { return };
        if s.ticker {
            return;
        }
        s.ticker = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(s) = this.home_dash.as_mut() {
                    s.ticker = false;
                }
                this.dashboard_focus_complete(cx);
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn dashboard_quests_widget(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let colors = self.dashboard_colors(SERVERS);
        let state = self.home_dash.as_ref().unwrap();
        let summary = serde_json::from_value::<ReferralSummary>(state.quests_data.clone()).ok();
        let disabled = state.draft.is_some() || state.claiming.is_some();
        let mut body = div()
            .id("dashboard-quests")
            .h_full()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .text_color(colors.ink);
        let mut list = div()
            .id("dashboard-quests-scroll")
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(10.0));
        if let Some(summary) = summary {
            let mut daily = summary
                .daily_tasks
                .unwrap_or_default()
                .into_iter()
                .filter(|t| t.eligible && !t.claimed)
                .collect::<Vec<_>>();
            daily.sort_by_key(|t| !t.claimable);
            for task in daily {
                let key = serde_json::to_value(&task.id)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap_or_default();
                let title = crate::i18n::tr_dynamic(&format!("tasks.daily.{key}.title"));
                let claim = task.clone();
                let fraction = if task.target > 0 {
                    (task.progress / task.target as f64).clamp(0.0, 1.0) as f32
                } else {
                    0.0
                };
                list = list.child(
                    div()
                        .id(SharedString::from(format!("quest-{key}")))
                        .p(px(12.0))
                        .rounded(px(16.0))
                        .border_1()
                        .border_color(gpui::rgba(0xffffff2a))
                        .bg(gpui::rgba(0xffffff18))
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .size(px(34.0))
                                .flex_none()
                                .rounded(px(10.0))
                                .bg(ink_alpha(colors.ink, 0.08))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon(
                                    match key.as_str() {
                                        "daily-login" => "icons/solar-calendar-date-bold-duotone.svg",
                                        "daily-voice" => "icons/solar-headphones-round-bold-duotone.svg",
                                        _ => "icons/solar-chat-round-dots-bold-duotone.svg",
                                    },
                                    20.0,
                                    colors.ink,
                                )),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(5.0))
                                .child(div().text_size(px(12.0)).font_weight(FontWeight::SEMIBOLD).child(title))
                                .child(
                                    div()
                                        .flex().items_center().gap(px(4.0))
                                        .text_size(px(10.0))
                                        .font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL)))
                                        .child(crate::ui::JubitIcon::new().size(16.0))
                                        .child(format!("+{} · {} / {}", crate::tasks::points(task.reward as i64), task.progress, task.target)),
                                )
                                .child(
                                    div()
                                        .h(px(3.0))
                                        .w_full()
                                        .rounded_full()
                                        .bg(ink_alpha(colors.ink, 0.1))
                                        .child(
                                            div().h_full().w(gpui::relative(fraction)).rounded_full().bg(colors.ink),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .id("quest-claim")
                                .flex_none()
                                .px(px(9.0))
                                .py(px(7.0))
                                .rounded_full()
                                .bg(ink_alpha(colors.ink, 0.12))
                                .text_size(px(10.0))
                                .child(tr(if task.claimable {
                                    "tasks.claimReward"
                                } else {
                                    "tasks.widgetViewAll"
                                }))
                                .when(!disabled, |d| {
                                    d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                                        if claim.claimable {
                                            this.dashboard_claim_task(claim.clone(), cx)
                                        } else {
                                            this.open_tasks(cx)
                                        }
                                    }))
                                }),
                        ),
                );
            }
            if !summary.code.is_empty() && summary.rules.points_per_invite > 0 {
                list = list.child(
                    div()
                        .rounded(px(18.0))
                        .border_1()
                        .border_color(gpui::rgba(0xffffff2a))
                        .bg(gpui::rgba(0xffffff18))
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .h(px(100.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(art::illustration("quests", colors)),
                        )
                        .child(
                            div()
                                .p(px(16.0))
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex()
                                        .justify_between()
                                        .text_size(px(10.0))
                                        .child(tr("tasks.repeatable"))
                                        .child(div().flex().items_center().gap(px(4.0)).child(crate::ui::JubitIcon::new().size(20.0)).child(format!("+{}", crate::tasks::points(summary.rules.points_per_invite as i64)))),
                                )
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(tr("referrals.title")),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .line_height(px(19.0))
                                        .child(tr("tasks.widgetInviteDescription")),
                                )
                                .child(
                                    div()
                                        .id("dashboard-invite-friends")
                                        .py(px(8.0))
                                        .cursor_pointer()
                                        .text_size(px(12.0))
                                        .child(tr("tasks.inviteAction"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.open_settings(cx);
                                            this.settings_select_tab(crate::user_settings::Tab::Referrals, cx);
                                        })),
                                ),
                        ),
                );
            }
        } else {
            list = list.child(tr("dashboard.loading"));
        }
        body = body.child(list).child(
            div()
                .id("dashboard-quests-all")
                .py(px(6.0))
                .text_size(px(12.0))
                .cursor_pointer()
                .child(tr("tasks.widgetViewAll"))
                .on_click(cx.listener(|this, _, _, cx| this.open_tasks(cx))),
        );
        // `TasksHeaderInfo`: how many tasks can be done, in the card header
        let available = available_tasks(&self.home_dash.as_ref().unwrap().quests_data);
        let tones = workspace::tones(self.home_dash.as_ref().and_then(|state| state.rendering_widget.as_ref()));
        let header = (available > 0).then(|| {
            div()
                .flex_none()
                .px(px(10.0))
                .py(px(5.0))
                .rounded_full()
                .bg(tones.overlay)
                .text_size(px(12.0))
                .line_height(px(16.0))
                .font(crate::theme::tabular(crate::theme::inter(FontWeight::SEMIBOLD)))
                .text_color(colors.ink)
                .child(crate::i18n::format("tasks.availableCount_other", &[("count", &available.to_string())]))
                .into_any_element()
        });
        self.dashboard_card_with(colors, tr("dashboard.widgets.quests.title"), s(""), 1.0, 370.0, body.into_any_element(), header)
    }
    fn dashboard_claim_task(&mut self, task: DailyJubitTask, cx: &mut Context<Self>) {
        let Some(state) = self.home_dash.as_mut() else { return };
        if state.claiming.is_some() || !task.claimable || task.claimed || !task.eligible || state.draft.is_some() {
            return;
        }
        let key = serde_json::to_value(&task.id).unwrap_or_default().to_string();
        state.claiming = Some(key);
        let account = self.realtime.generation;
        self.run_in_background(
            move |api| {
                crate::rest::referrals::claim_task(&api, &task.id, &task.day)?;
                crate::rest::referrals::summary(&api)
            },
            move |this, result, cx| {
                if account != this.realtime.generation {
                    return;
                }
                if let Some(s) = this.home_dash.as_mut() {
                    s.claiming = None;
                    if let Ok(summary) = result {
                        s.quests_data = serde_json::to_value(summary).unwrap_or_default();
                    }
                }
                cx.notify();
            },
            cx,
        );
    }
    pub(super) fn dashboard_live_widget(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let colors = self.dashboard_colors(ONLINE);
        let rows = self
            .home_dash
            .as_ref()
            .and_then(|s| s.live_data["creators"].as_array().cloned())
            .unwrap_or_default();
        let mut body = div()
            .id("dashboard-live-feed")
            .h_full()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(18.0))
            .text_color(colors.ink);
        if rows.is_empty() {
            body = body
                .items_center()
                .justify_center()
                .child(art::illustration("liveFeed", colors))
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_center()
                        .child(tr("dashboard.design.noStreams")),
                );
        }
        for (index, row) in rows.into_iter().take(6).enumerate() {
            let guild = row["guild_id"].as_str().unwrap_or_default().to_owned();
            let name = row["name"].as_str().unwrap_or_default().to_owned();
            let title = row["stream_title"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(&name)
                .to_owned();
            let url = row["stream_thumbnail_url"].as_str().unwrap_or_default();
            let picture = self.images.get(url, 640, cx);
            let avatar = self.avatar(row["avatar_url"].as_str(), &name, 28.0, 10.0, cx);
            body = body.child(
                div()
                    .id(("dashboard-stream", index))
                    .w_full()
                    .min_w_0()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .cursor_pointer()
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .map(|mut d| {
                                d.style().aspect_ratio = Some(16.0 / 9.0);
                                d
                            })
                            .rounded(px(12.0))
                            .overflow_hidden()
                            .bg(ink_alpha(colors.ink, 0.12))
                            .children(picture.map(|picture| {
                                crate::media::picture(picture, format!("dashboard-stream-{index}"))
                                    .size_full()
                                    .object_fit(gpui::ObjectFit::Cover)
                                    .rounded(px(12.0))
                            }))
                            .child(
                                div()
                                    .absolute()
                                    .top(px(10.0))
                                    .left(px(10.0))
                                    .px(px(7.0))
                                    .py(px(3.0))
                                    .rounded(px(5.0))
                                    .bg(gpui::rgb(0xac3552))
                                    .text_color(gpui::rgb(0xffffff))
                                    .text_size(px(10.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(tr("creatorPanel.liveBadge")),
                            ),
                    )
                    .child(
                        div()
                            .pt(px(12.0))
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(avatar)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(14.0))
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(title),
                                    )
                                    .child(div().truncate().text_size(px(12.0)).child(name)),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.feed_open_guild(guild.clone(), cx))),
            );
        }
        self.dashboard_card(
            colors,
            tr("dashboard.widgets.liveFeed.title"),
            s(""),
            1.0,
            370.0,
            body.into_any_element(),
        )
    }
}

impl HomeView {
    /// The end of a round: a focus round counts as a session and leads to a short break (a long one after every fourth), a break
    /// leads back to focus; the new round waits for its start key (`FocusWidget`'s `setTimer(fresh(next, …))`).
    pub(super) fn dashboard_focus_complete(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.home_dash.as_mut() else { return };
        let Some(end) = s.focus_end else { return };
        if Instant::now() < end {
            return;
        }
        let was_focus = s.focus_mode == 0;
        if was_focus {
            s.focus_sessions += 1;
        }
        let next = if was_focus { if s.focus_sessions % 4 == 0 { 2 } else { 1 } } else { 0 };
        s.focus_mode = next;
        s.focus_end = None;
        s.focus_remaining = s.focus_durations[next] * 60;
        super::focus::save(s.focus_durations, s.focus_sessions);
        self.toast(crate::auth::ToastKind::Info, crate::i18n::tr(if was_focus { "dashboard.focus.doneFocus" } else { "dashboard.focus.doneBreak" }), "", cx);
    }
}
