use super::*;

const PATH: &str = "/api/v1/auth/me/reward-offers";

#[derive(Default)]
pub(crate) struct RewardUi {
    request: Option<Request>,
    loading: bool,
    visible: bool,
    submitting: Option<&'static str>,
    catalog: Offers,
    notice: Option<&'static str>,
}

impl RewardUi {
    fn begin_read(&mut self, owner: Owner) -> Option<Request> {
        if self.request.is_none_or(|r| r.owner != owner) {
            *self = Self::default();
        }
        // A balance change invalidates even a GET already in flight. A POST
        // performs its own read after its receipt, so it must retain its token.
        if self.catalog.processing {
            return None;
        }
        let request = Request::new(owner);
        self.request = Some(request);
        self.loading = true;
        self.visible = !self.catalog.current.is_empty() || self.notice.is_some();
        self.catalog.current.clear();
        self.catalog.selected = None;
        Some(request)
    }
}

impl HomeView {
    #[cfg(any(test, debug_assertions))]
    pub(crate) fn bench_offers(&mut self, case: &str, cx: &mut Context<Self>) {
        let trial = case == "trial";
        use serde_json::json;
        let Some(owner) = self.account_owner() else { return };
        if !trial {
            self.open_tasks(cx);
            let mut tasks = crate::tasks::TasksState::default();
            tasks.tab = crate::tasks::Tab::Tasks;
            tasks.data = crate::home::Fetch::Ready(crate::rest::referrals::ReferralSummary {
                balance: 385,
                ..Default::default()
            });
            self.tasks = Some(tasks);
        }
        let Some(ui) = self.rewards_mut(trial) else { return };
        let today = chrono::Utc::now().date_naive();
        let offers = json!({"balance":385,"offers":[
            {"product":"trial","period":"once","cost":0,"stock":0,"quantity":3,
                "progress":1,"target":1,"ready":true,"pending":false,"claimed":false},
            {"product":"badge","period":"once","cost":100,"stock":14,"quantity":1,
                "progress":1,"target":1,"ready":true,"pending":false,"claimed":false},
            {"product":"fuel","period":today.to_string(),"cost":30,"stock":0,"quantity":10,
                "progress":1,"target":1,"ready":true,"pending":true,"claimed":true},
            {"product":"daily-mix","period":today.to_string(),"cost":0,"stock":0,"quantity":5,
                "progress":4,"target":10,"ready":false,"pending":false,"claimed":false},
            {"product":"daily-streak","period":today.to_string(),"cost":0,"stock":0,"quantity":5,
                "progress":3,"target":3,"ready":true,"pending":false,"claimed":false},
            {"product":"monthly","period":today.format("%Y-%m").to_string(),"cost":0,"stock":0,"quantity":10,
                "progress":1,"target":1,"ready":false,"pending":false,"claimed":true},
        ]});
        ui.request = Some(Request::new(owner));
        ui.loading = false;
        ui.catalog.replace(&offers, trial, today);
        match case {
            "rewards-loading" => {
                ui.begin_read(owner);
            }
            "rewards-confirm" => {
                if let Some(offer) = ui.catalog.current.first().cloned() {
                    ui.catalog.select(&offer);
                }
            }
            "rewards-error" => {
                ui.catalog.current.clear();
                ui.notice = Some("profileRewards.failed");
            }
            _ => {}
        }
    }

    fn rewards_mut(&mut self, trial: bool) -> Option<&mut RewardUi> {
        if trial {
            Some(&mut self.settings.as_mut()?.account_options.trial)
        } else {
            Some(&mut self.tasks.as_mut()?.optional_rewards)
        }
    }
    fn rewards(&self, trial: bool) -> Option<&RewardUi> {
        let owner = self.account_owner()?;
        let slot = if trial {
            &self.settings.as_ref()?.account_options.trial
        } else {
            &self.tasks.as_ref()?.optional_rewards
        };
        slot.request.is_some_and(|r| r.owner == owner).then_some(slot)
    }

    pub(crate) fn reward_wallet_changed(&mut self, cx: &mut Context<Self>) {
        for trial in [false, true] {
            if trial
                && !self
                    .settings
                    .as_ref()
                    .is_some_and(|s| s.active == crate::user_settings::Tab::Subscription)
            {
                continue;
            }
            let Some(state) = self.rewards_mut(trial) else { continue };
            state.notice = None;
            self.fetch_optional_rewards(trial, cx);
        }
    }

    pub(crate) fn fetch_optional_rewards(&mut self, trial: bool, cx: &mut Context<Self>) {
        let Some(owner) = self.account_owner() else { return };
        let Some(state) = self.rewards_mut(trial) else { return };
        let Some(request) = state.begin_read(owner) else { return };
        self.run_in_background(
            |api| api.silent_json::<Value>(Method::GET, PATH, None),
            move |this, result, cx| {
                let current = this.account_owner();
                let Some(state) = this.rewards_mut(trial) else { return };
                if !request.accepts(current, state.request) {
                    return;
                }
                state.loading = false;
                if let Ok(response) = result {
                    state.catalog.replace(&response, trial, chrono::Utc::now().date_naive());
                } else if state.visible && state.notice.is_none() {
                    state.notice = Some("profileRewards.failed");
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    fn review_reward(&mut self, trial: bool, displayed: Request, choice: Option<Offer>, cx: &mut Context<Self>) {
        if self.rewards(trial).and_then(|s| s.request) != Some(displayed) {
            return;
        }
        let Some(state) = self.rewards_mut(trial) else { return };
        if state.loading || state.catalog.processing {
            return;
        }
        state.notice = None;
        if let Some(offer) = choice {
            state.catalog.select(&offer);
        } else {
            state.catalog.selected = None;
        }
        cx.notify();
    }

    fn confirm_reward(&mut self, trial: bool, displayed: Request, choice: Offer, cx: &mut Context<Self>) {
        if self.bench.is_some() {
            return;
        }
        let Some(owner) = self.account_owner() else { return };
        if self.rewards(trial).and_then(|s| s.request) != Some(displayed) {
            return;
        }
        let Some(state) = self.rewards_mut(trial) else { return };
        if state.loading || state.catalog.processing {
            return;
        }
        let Some(body) = state
            .catalog
            .confirm(owner, &choice, chrono::Utc::now().date_naive(), rand::random())
        else {
            state.notice = Some("profileRewards.failed");
            self.fetch_optional_rewards(trial, cx);
            return;
        };
        let request = Request::new(owner);
        state.request = Some(request);
        state.submitting = Some(choice.product);
        state.notice = None;
        // AppApi::json_request adds the installation header. The server rechecks
        // session, device, debt, offer period, eligibility, stock and balance atomically.
        self.run_in_background(
            move |api| api.silent_json::<Value>(Method::POST, PATH, Some(&body)),
            move |this, result, cx| {
                let current = this.account_owner();
                if current != Some(owner) {
                    return;
                }
                let accepted = result.is_ok_and(|response| choice.receipt(&response));
                if accepted {
                    this.forget_profile_card(owner.id);
                    if trial {
                        this.refresh_subscription_status(cx);
                    }
                }
                let Some(state) = this.rewards_mut(trial) else { return };
                if !request.accepts(current, state.request) {
                    return;
                }
                state.catalog.finish(accepted);
                state.submitting = None;
                state.notice = Some(if !accepted {
                    "profileRewards.failed"
                } else if choice.product == "fuel" {
                    "profileRewards.pending"
                } else {
                    "profileRewards.complete"
                });
                this.fetch_optional_rewards(trial, cx);
                if !trial {
                    this.load_tasks(cx);
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn optional_reward_panel(&self, trial: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.rewards(trial)?;
        let displayed = state.request?;
        let refreshing = state.loading && state.visible;
        if state.catalog.current.is_empty() && state.notice.is_none() && !refreshing {
            return None;
        }
        let busy = state.loading || state.catalog.processing;
        let rtl = crate::i18n::rtl();
        // The scroll column has an indefinite cross size during the first
        // measurement pass. Give task text a definite width on *that* pass
        // instead of letting the intrinsic width of its shortest word win.
        let width = self.tasks_content_width();
        let columns: usize = if trial || width < 620. { 1 } else { 2 };
        let gap = 12.;
        let card_width = if columns == 2 {
            ((width - gap) * 0.5).floor()
        } else {
            width
        };
        let narrow = !trial && width < 390.;
        let inset = if narrow { 12. } else { 16. };
        let content_width = (card_width - inset * 2. - 2.).max(1.);
        let bounded = |el: gpui::Div, width: f32| {
            if trial {
                el.w_full()
            } else {
                el.w(px(width))
            }
        };
        let heading = bounded(div(), width)
            .debug_selector(|| "reward-heading".into())
            .min_w_0()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.))
            .justify_between()
            .when(rtl, |d| d.flex_row_reverse())
            .child(
                div()
                    .debug_selector(|| "reward-title".into())
                    .min_w_0()
                    .when(trial, |d| d.flex_1())
                    .when(!trial, |d| d.w(px((width - 104.).max(1.))))
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .font(crate::theme::inter(gpui::FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .whitespace_normal()
                    .when(rtl, |d| d.text_right())
                    .child(tr(if trial {
                        "profileRewards.trialTitle"
                    } else {
                        "profileRewards.title"
                    })),
            )
            .child(outline(
                "reward-refresh",
                tr("profileShare.reload"),
                !busy,
                cx,
                move |this, cx| {
                    this.fetch_optional_rewards(trial, cx);
                    if let Some(ui) = this.rewards_mut(trial) {
                        ui.notice = None;
                    }
                },
            ));
        let mut list = bounded(div(), width)
            .debug_selector(|| "reward-panel".into())
            .min_w_0()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(gap))
            .child(heading);
        if refreshing {
            list = list.child(
                bounded(div(), width)
                    .debug_selector(|| "reward-loading".into())
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .py(px(12.))
                    .when(rtl, |d| d.flex_row_reverse())
                    .child(crate::ui::spinner(
                        "reward-loading-spinner",
                        16.,
                        Theme::accent_primary(),
                    ))
                    .child(note(tr("common.loading"))),
            );
        }
        for entries in state.catalog.current.chunks(columns) {
            let mut row_of_cards = bounded(div(), width)
                .flex_none()
                .min_w_0()
                .flex()
                .gap(px(gap))
                .when(rtl, |d| d.flex_row_reverse());
            for item in entries {
                let key = item.product;
                let label = crate::i18n::format(
                    item.label(),
                    &[
                        ("quantity", &item.quantity.to_string()),
                        ("cost", &item.cost.to_string()),
                        ("stock", &item.stock.to_string()),
                    ],
                );
                let symbol = match key {
                    "badge" => "icons/solar-medal-ribbons-star-bold-duotone.svg",
                    "fuel" => "icons/solar-gas-station-bold-duotone.svg",
                    "trial" => crate::ui::action_icons::WHATS_NEW,
                    _ => crate::ui::action_icons::EVENT,
                };
                let selected = state.catalog.selected.as_ref() == Some(item);
                let mut card = bounded(div(), card_width)
                    .id(SharedString::from(format!("reward-box-{key}")))
                    .debug_selector(move || format!("reward-card-{key}"))
                    .min_w_0()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .p(px(inset))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(Theme::border_default())
                    .when(rtl, |d| d.text_right())
                    .child(
                        bounded(div(), content_width)
                            .flex_none()
                            .min_w_0()
                            .flex()
                            .items_start()
                            .gap(px(8.))
                            .when(rtl, |d| d.flex_row_reverse())
                            .child(crate::ui::icon(symbol, 20., Theme::accent_primary()).flex_none())
                            .child(
                                note(label)
                                    .debug_selector(move || format!("reward-label-{key}"))
                                    .when(trial, |d| d.flex_1())
                                    .when(!trial, |d| d.w(px((content_width - 28.).max(1.))).flex_none())
                                    .text_size(px(14.))
                                    .line_height(px(20.)),
                            ),
                    );
                if item.target > 1 {
                    card = card.child(
                        bounded(div(), content_width)
                            .debug_selector(move || format!("reward-progress-{key}"))
                            .child(note(format!("{} / {}", item.progress, item.target)).whitespace_nowrap()),
                    );
                }
                let choice = item.clone();
                let controls = || {
                    bounded(div(), content_width)
                        .flex_none()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.))
                        .when(rtl, |d| d.flex_row_reverse())
                };
                if item.claimed {
                    let key_name = if item.pending {
                        "profileRewards.pending"
                    } else {
                        "profileRewards.claimed"
                    };
                    let status = if item.pending { "pending" } else { "claimed" };
                    card = card.child(
                        bounded(div(), content_width)
                            .debug_selector(move || format!("reward-{status}-{key}"))
                            .child(note(tr(key_name)).text_size(px(14.)).line_height(px(20.))),
                    );
                } else if state.submitting == Some(key) {
                    card = card.child(
                        controls()
                            .debug_selector(move || format!("reward-submitting-{key}"))
                            .min_h(px(33.))
                            .child(crate::ui::spinner("reward-submitting", 16., Theme::accent_primary()))
                            .child(note(tr("common.loading"))),
                    );
                } else if selected {
                    card = card
                        .child(
                            bounded(note(tr("profileRewards.ask")), content_width)
                                .debug_selector(move || format!("reward-question-{key}"))
                                .text_size(px(14.))
                                .line_height(px(20.)),
                        )
                        .child(
                            controls()
                                .child(action(
                                    format!("reward-confirm-{key}"),
                                    tr("profileRewards.confirm"),
                                    true,
                                    !busy,
                                    cx,
                                    move |this, cx| this.confirm_reward(trial, displayed, choice.clone(), cx),
                                ))
                                .child(outline(
                                    format!("reward-cancel-{key}"),
                                    tr("userProfileMenu.cancel"),
                                    !busy,
                                    cx,
                                    move |this, cx| this.review_reward(trial, displayed, None, cx),
                                )),
                        );
                } else {
                    let title = if item.ready {
                        "profileRewards.select"
                    } else {
                        "profileRewards.locked"
                    };
                    card = card.child(controls().child(outline(
                        format!("reward-select-{key}"),
                        tr(title),
                        item.ready && !busy,
                        cx,
                        move |this, cx| this.review_reward(trial, displayed, Some(choice.clone()), cx),
                    )));
                }
                row_of_cards = row_of_cards.child(card);
            }
            list = list.child(row_of_cards);
        }
        if let Some(message) = state.notice {
            list = list.child(
                bounded(note(tr(message)), width)
                    .debug_selector(|| "reward-notice".into())
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .when(rtl, |d| d.text_right()),
            );
        }
        Some(list.into_any_element())
    }
}

/// `outline` of profileSharing.ts: a bordered button without a fill.
fn outline(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    enabled: bool,
    cx: &mut Context<HomeView>,
    call: impl Fn(&mut HomeView, &mut Context<HomeView>) + 'static,
) -> AnyElement {
    let id = id.into();
    div()
        .id(id.clone())
        .debug_selector(move || id.to_string())
        .flex_none()
        .rounded(px(8.))
        .border_1()
        .border_color(Theme::border_default())
        .px(px(12.))
        .py(px(8.))
        .text_size(px(12.))
        .line_height(px(16.))
        .font(crate::theme::inter(gpui::FontWeight::SEMIBOLD))
        .text_color(Theme::text_primary())
        .child(label.into())
        .when(enabled, |d| {
            d.cursor_pointer()
                .hover(|s| s.bg(Theme::interactive_hover()))
                .on_click(cx.listener(move |this, _, _, cx| call(this, cx)))
        })
        .when(!enabled, |d| d.opacity(0.5))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn wallet_changes_supersede_older_reads_and_unlock_the_third_login() {
        let owner = Owner { id: 12, generation: 4 };
        let mut ui = RewardUi::default();
        let day = chrono::NaiveDate::from_ymd_opt(2026, 11, 28).unwrap();
        let response = |streak, balance| {
            json!({
                "balance":balance, "offers":[
                    {"product":"daily-streak","period":"2026-11-28","cost":0,"quantity":5,
                     "stock":0,"progress":streak,"target":3,"ready":streak == 3,"claimed":false,"pending":false},
                    {"product":"badge","period":"once","cost":100,"quantity":1,
                     "stock":1,"progress":1,"target":1,"ready":true,"claimed":false,"pending":false}
                ]
            })
        };
        let first = ui.begin_read(owner).unwrap();
        ui.catalog.replace(&response(2, 99), false, day);
        ui.loading = false;
        assert_eq!(ui.catalog.current.len(), 2);
        assert!(ui.catalog.current.iter().all(|item| !item.ready));
        let stale = ui.begin_read(owner).unwrap();
        let latest = ui.begin_read(owner).unwrap();
        assert!(!first.accepts(Some(owner), ui.request));
        assert!(!stale.accepts(Some(owner), ui.request));
        assert!(latest.accepts(Some(owner), ui.request));
        ui.catalog.replace(&response(3, 100), false, day);
        assert_eq!(ui.catalog.current.len(), 2);
        assert!(ui.catalog.current.iter().all(|item| item.ready));
    }

    #[test]
    fn refreshing_a_trial_revokes_old_consent_and_preserves_an_in_flight_claim() {
        let owner = Owner { id: 12, generation: 4 };
        let day = chrono::NaiveDate::from_ymd_opt(2026, 11, 28).unwrap();
        let data = json!({"balance":0,"offers":[{
            "product":"trial","period":"once","cost":0,"quantity":3,"stock":0,
            "progress":1,"target":1,"ready":true,"claimed":false,"pending":false
        }]});
        let mut ui = RewardUi::default();
        let displayed = ui.begin_read(owner).unwrap();
        ui.catalog.replace(&data, true, day);
        ui.loading = false;
        let trial = ui.catalog.current[0].clone();
        ui.catalog.select(&trial);
        let refreshed = ui.begin_read(owner).unwrap();
        assert!(ui.catalog.current.is_empty() && ui.catalog.selected.is_none());
        assert!(!displayed.accepts(Some(owner), ui.request));
        ui.catalog.replace(&json!({"offers":[]}), true, day);
        assert!(ui.catalog.confirm(owner, &trial, day, [1; 16]).is_none());
        ui.catalog.replace(&data, true, day);
        ui.loading = false;
        assert!(ui.catalog.confirm(owner, &trial, day, [1; 16]).is_none());
        ui.catalog.select(&trial);
        assert!(ui.catalog.confirm(owner, &trial, day, [1; 16]).is_some());
        assert!(ui.begin_read(owner).is_none());
        assert!(refreshed.accepts(Some(owner), ui.request));
    }
}
