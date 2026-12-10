//! The "Arkadaşlarını davet et" tab (web `user/settings/ReferralSettings.tsx`): description, the
//! invitation link, the Jubit balance with its four counters, the rules note, the "view rewards"
//! button and the Jubit history; sections separated by hairlines (`space-y-8`).
use super::{tr, HomeView};
use crate::rest::referrals::{ItemDailyTaskId, ReferralSummaryEntriesKind};
use crate::theme::{alpha, Theme};
use crate::ui::icon;
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};

/// `referralLink(code)`: the desktop never copies its own origin.
fn referral_link(code: &str) -> String {
    format!("https://jubbio.com/register?ref={code}")
}

fn separator() -> AnyElement {
    crate::ui::Separator::horizontal().color(alpha(Theme::surface_overlay(), 0.7)).into_any_element()
}

impl HomeView {
    pub(crate) fn settings_refresh_referral(&mut self, cx: &mut Context<Self>) {
        let Some(data) = self.data() else { return };
        let (session, owner, generation) = (data.session.clone(), data.me.id, self.realtime.generation);
        let Some(state) = self.settings.as_mut() else { return };
        state.referral_request += 1;
        let request = state.referral_request;
        let epoch = state.fetch_epoch;
        let instance = state.page_instance;
        state.referral_error = None;
        if !matches!(state.referral, Some(crate::home::Fetch::Ready(_))) {
            state.referral = Some(crate::home::Fetch::Loading);
        }
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::referrals::summary(&api)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.data().map(|d| d.me.id) != Some(owner) || this.realtime.generation != generation { return; }
                let Some(state) = this.settings.as_mut().filter(|s| s.page_instance == instance && s.fetch_epoch == epoch && s.referral_request == request) else { return };
                match result {
                    Ok(summary) => {
                        state.referral = Some(crate::home::Fetch::Ready(summary.clone()));
                        this.publish_sidebar_wallet(summary);
                    }
                    Err(error) => {
                        let code = error.code.as_deref().unwrap_or("REFERRAL_UNAVAILABLE");
                        let message = crate::i18n::lookup(&format!("referrals.errors.{code}")).unwrap_or_else(|| crate::i18n::tr("referrals.errors.REFERRAL_UNAVAILABLE")).to_owned();
                        state.referral_error = Some(message.clone());
                        if !matches!(state.referral, Some(crate::home::Fetch::Ready(_))) {
                            state.referral = Some(crate::home::Fetch::Failed(message));
                        }
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn settings_referral_page(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) -> AnyElement {
        let state = self.settings.as_ref().unwrap();
        let notice = state.referral_notice.clone();
        let error = state.referral_error.clone();
        let narrow = f32::from(state.content_scroll.bounds().size.width) < 640.0;
        let summary = match state.referral.as_ref() {
            Some(crate::home::Fetch::Ready(summary)) => Some(summary.clone()),
            Some(crate::home::Fetch::Failed(message)) => {
                return div()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .py(px(24.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(message.clone())),
                    )
                    .child(
                        crate::ui::Btn::new("referral-retry", tr("referrals.retry"))
                            .kind(crate::ui::BtnKind::Secondary)
                            .on_click(cx.listener(|this, _, _, cx| this.settings_retry_referral(cx))),
                    )
                    .into_any_element();
            }
            _ => None,
        };
        let Some(summary) = summary else {
            return div()
                .flex()
                .items_center()
                .justify_center()
                .py(px(80.0))
                .child(crate::ui::spinner("referral-spinner", 32.0, Theme::accent_primary()))
                .into_any_element();
        };
        let code = summary.code.clone();

        // `Input` (h-12, rounded-lg, ring-1 border-subtle) with the ticket icon, read-only.
        let link_section = {
            let block = crate::user_settings::page::cull(window, cx, "referral-link_section");
            let body = block.visible.then(|| {
            // The copy action lives inside the box as an icon-only button, same height as the input.
            let code_box = div()
                .flex_1()
                .when(narrow, |d| d.w_full().flex_none())
                .min_w_0()
                .h(px(48.0))
                .pl(px(12.0))
                .pr(px(8.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(Theme::border_subtle())
                .bg(alpha(Theme::surface_inset(), 0.3))
                .child(icon("icons/solar-ticket-bold-duotone.svg", 20.0, Theme::text_muted()))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(14.0))
                        .text_color(Theme::text_primary())
                        .truncate()
                        .child(SharedString::from(code.clone())),
                )
                .child(
                    div()
                        .id("referral-copy")
                        .size(px(32.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .hover(|style| style.bg(Theme::interactive_hover()))
                        .child(icon("icons/solar-copy-bold-duotone.svg", 16.0, Theme::text_secondary()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(referral_link(&code)));
                            if let Some(state) = this.settings.as_mut() {
                                state.referral_notice = Some(crate::i18n::tr("referrals.copied").to_owned());
                            }
                            cx.notify();
                        })),
                );

            let link_section = div().w_full().min_w_0()
                .child(crate::ui::SectionHeader::new(tr("referrals.yourLink")).icon("icons/solar-link-bold-duotone.svg").description_opt(Some(tr("referrals.linkHint")).filter(|text| !text.is_empty())).mb(20.0).desc_gap(2.0).element())
                .child(div().w_full().min_w_0().flex().when(narrow, |d| d.flex_col()).when(!narrow, |d| d.items_center()).gap(px(12.0)).child(code_box));

            // Balance card: coin + points, then four equal counters.
                link_section.into_any_element()
            });
            block.wrap(body)
        };
        let balance_section = {
            let block = crate::user_settings::page::cull(window, cx, "referral-balance_section");
            let body = block.visible.then(|| {
            let counter = |key: &'static str, label: &'static str| {
                div()
                    .flex_1()
                    .when(narrow, |d| d.flex_none().w(gpui::relative(0.45)))
                    .min_w_0()
                    .child(div().text_size(px(12.0)).line_height(px(16.0)).text_color(Theme::text_muted()).child(tr(label)))
                    .child(
                        div()
                            .mt(px(4.0))
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM)))
                            .text_color(Theme::text_secondary())
                            .child(SharedString::from(summary.counts.get(key).copied().unwrap_or(0).to_string())),
                    )
            };
            let balance_card = div()
                .w_full()
                .rounded(px(12.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(alpha(Theme::surface_overlay(), 0.4))
                .overflow_hidden()
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .px(px(16.0))
                        .py(px(14.0))
                        .child(crate::ui::JubitIcon::new().size(36.0))
                        .child(
                            div()
                                .text_size(px(20.0))
                                .line_height(px(28.0))
                                .font(crate::theme::tabular(crate::theme::inter(FontWeight::SEMIBOLD)))
                                .text_color(Theme::text_primary())
                                .child(SharedString::from(crate::tasks::points(summary.balance as i64))),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .when(narrow, |d| d.flex_wrap())
                        .gap(px(16.0))
                        .px(px(16.0))
                        .py(px(14.0))
                        .border_t_1()
                        .border_color(Theme::border_default())
                        .child(counter("qualified", "referrals.qualified"))
                        .child(counter("pending", "referrals.pending"))
                        .child(counter("review", "referrals.review"))
                        .child(counter("rejected", "referrals.rejected")),
                );
            let rules = crate::i18n::format(
                "referrals.rules",
                &[("days", &summary.rules.min_age_days.to_string()), ("activeDays", &summary.rules.min_active_days.to_string())],
            );
            let balance_section = div().w_full().min_w_0()
                .child(crate::ui::SectionHeader::new(tr("referrals.balance")).icon("icons/solar-wallet-bold-duotone.svg").description_opt(None::<&str>).mb(20.0).desc_gap(2.0).element())
                .child(balance_card)
                .child(div().mt(px(12.0)).text_size(px(14.0)).line_height(px(20.0)).text_color(Theme::text_muted()).child(SharedString::from(rules)))
                .child(
                    div()
                        .mt(px(12.0))
                        .px(px(4.0))
                        .flex()
                        .items_start()
                        .gap(px(8.0))
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .text_color(Theme::text_muted())
                        .child(div().flex_none().child(icon("icons/solar-shield-check-bold-duotone.svg", 16.0, Theme::text_tertiary())))
                        .child(div().flex_1().min_w_0().child(tr("referrals.securityNote"))),
                );

            // History: one bordered list, a row per entry.
                balance_section.into_any_element()
            });
            block.wrap(body)
        };
        let history_section = {
            let block = crate::user_settings::page::cull(window, cx, "referral-history_section");
            let body = block.visible.then(|| {
            let history_body: AnyElement = if summary.entries.is_empty() {
                div().text_size(px(14.0)).text_color(Theme::text_muted()).child(tr("referrals.noHistory")).into_any_element()
            } else {
                let mut list = div()
                    .w_full()
                    .min_w_0()
                    .flex_none()
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(Theme::border_default())
                    .bg(alpha(Theme::surface_overlay(), 0.4))
                    .overflow_hidden()
                    .flex()
                    .flex_col();
                for (index, entry) in summary.entries.iter().enumerate() {
                    let gain = entry.amount > 0.0;
                    let label: String = if gain {
                        match entry.kind {
                            Some(ReferralSummaryEntriesKind::Task) => match &entry.task_id {
                                Some(id) if *id != ItemDailyTaskId::Other => {
                                    crate::i18n::format(&format!("tasks.daily.{}.title", crate::tasks::daily_key(id)), &[])
                                }
                                _ => crate::i18n::tr("tasks.dailyReward").to_owned(),
                            },
                            Some(ReferralSummaryEntriesKind::Signup) => crate::i18n::tr("referrals.signupReward").to_owned(),
                            _ => crate::i18n::tr("referrals.earned").to_owned(),
                        }
                    } else {
                        crate::i18n::tr("referrals.spent").to_owned()
                    };
                    let amount = format!("{}{}", if gain { "+" } else { "" }, entry.amount);
                    list = list.child(
                        div()
                            .w_full()
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .px(px(16.0))
                            .py(px(14.0))
                            .when(index > 0, |row| row.border_t_1().border_color(Theme::border_default()))
                            .child(
                                div()
                                    .size(px(36.0))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(12.0))
                                    .bg(alpha(Theme::surface_overlay(), 0.7))
                                    .child(icon(
                                        if gain { "icons/solar-arrow-left-down-bold-duotone.svg" } else { "icons/solar-arrow-right-up-bold-duotone.svg" },
                                        16.0,
                                        Theme::text_secondary(),
                                    )),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(px(14.0))
                                            .line_height(px(20.0))
                                            .font(crate::theme::inter(FontWeight::MEDIUM))
                                            .text_color(Theme::text_secondary())
                                            .child(SharedString::from(label)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .line_height(px(16.0))
                                            .text_color(Theme::text_muted())
                                            .child(SharedString::from(crate::tasks::format_day(&entry.created_at))),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(px(14.0))
                                    .font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM)))
                                    .text_color(Theme::text_secondary())
                                    .child(SharedString::from(amount)),
                            ),
                    );
                }
                list.into_any_element()
            };
            let history_section = div()
                .w_full()
                .min_w_0()
                .flex_none()
                .flex()
                .flex_col()
                .child(crate::ui::SectionHeader::new(tr("referrals.history")).icon("icons/solar-history-bold-duotone.svg").description_opt(None::<&str>).mb(20.0).desc_gap(2.0).element())
                .child(history_body);
                history_section.into_any_element()
            });
            block.wrap(body)
        };

        super::page::page()
            .child(div().text_size(px(14.0)).line_height(px(20.0)).text_color(Theme::text_muted()).child(tr("referrals.description")))
            .culled(link_section)
            .child(separator())
            .culled(balance_section)
            .child(separator())
            .child(
                div().flex().child(
                    crate::ui::Btn::new("referral-view-rewards", tr("tasks.viewRewards"))
                        .kind(crate::ui::BtnKind::Secondary)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.settings_close_for_navigation(cx);
                            this.open_tasks_by_user(cx);
                        })),
                ),
            )
            .children(notice.map(|text| {
                div().text_size(px(14.0)).line_height(px(20.0)).text_color(Theme::text_secondary()).child(SharedString::from(text))
            }))
            .children(error.map(|text| div().w_full().text_size(px(14.0)).text_color(Theme::destructive()).child(SharedString::from(text))))
            .child(separator())
            .culled(history_section)
            .into_any_element()
    }
}

impl HomeView {
    /// `retry`: reload the summary.
    fn settings_retry_referral(&mut self, cx: &mut Context<Self>) {
        self.settings_refresh_referral(cx);
    }

    /// `closeUserSettings()` before navigating away.
    fn settings_close_for_navigation(&mut self, cx: &mut Context<Self>) {
        self.close_settings(cx);
    }
}
