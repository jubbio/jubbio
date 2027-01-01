//! The Subscription tab of the user settings (`SubscriptionSettings.tsx`): the same plan catalog, checkout and manage
//! views as the Nexus page (`NexusContent.tsx`), inside the settings card — a smaller hero, the back links as text, the
//! gift code as a collapsible row at the end.
use super::*;

impl HomeView {
    pub(crate) fn settings_subscription_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.nexus.is_none() {
            self.message_ui.nexus_embedded = true;
        }
        self.ensure_nexus(cx);
        let (view, plans, current, gift_open, gift_code) = {
            let Some(state) = self.nexus.as_ref() else { return div().into_any_element() };
            let plans = match &state.plans {
                Fetch::Ready(plans) => Some(plans.clone()),
                _ => None,
            };
            (state.view.clone(), plans, state.current.clone(), state.settings_gift_open, state.gift_code.clone())
        };
        let back_link = |id: &'static str, label: SharedString, target: NexusView, cx: &mut Context<Self>| {
            div()
                .id(id)
                .mb(px(24.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .cursor_pointer()
                .text_size(px(14.0))
                .text_color(Theme::text_muted())
                .hover(|s| s.text_color(Theme::text_primary()))
                .child(icon("icons/lucide-arrow-left.svg", 14.0, Theme::text_muted()))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| this.nexus_set_view(target.clone(), cx)))
        };

        let body: AnyElement = match &view {
            NexusView::Checkout { plan_id, pricing_id, is_gift } => {
                let found = plans.as_ref().and_then(|plans| {
                    let plan = plans.iter().find(|plan| &plan.id == plan_id)?;
                    let pricing = plan.pricing.iter().find(|pricing| &pricing.id == pricing_id)?;
                    Some((plan.clone(), pricing.clone()))
                });
                match found {
                    Some((plan, pricing)) => div().w_full().max_w(px(512.0)).mx_auto().child(self.nexus_checkout_body(&plan, &pricing, *is_gift, cx)).into_any_element(),
                    None => self.settings_subscription_plans(plans.as_deref(), current.as_ref(), gift_open, gift_code, window, cx),
                }
            }
            NexusView::Success { plan_id, is_gift } => {
                div().w_full().max_w(px(512.)).mx_auto()
                    .child(self.nexus_success_body(plan_id, *is_gift, cx)).into_any_element()
            }
            NexusView::Manage if current.is_some() => {
                let subscription = current.clone().expect("checked");
                div()
                    .w_full()
                    .max_w(px(512.0))
                    .mx_auto()
                    .child(back_link("settings-nexus-back", tr("nexus.backToPlans"), NexusView::Plans, cx))
                    .child(self.nexus_manage_body(&subscription, cx))
                    .into_any_element()
            }
            _ => self.settings_subscription_plans(plans.as_deref(), current.as_ref(), gift_open, gift_code, window, cx),
        };
        let back_to_manage = (matches!(view, NexusView::Plans) && current.is_some())
            .then(|| back_link("settings-nexus-manage", tr("subscription.backToManage"), NexusView::Manage, cx));
        let prepaid = self.nexus_prepaid_dialog(cx);
        div().w_full().min_w_0().flex().flex_col().children(back_to_manage)
            .when(matches!(view, NexusView::Plans) && !gift_open, |page|
                page.children(self.optional_reward_panel(true, cx).map(|p| div().mb(px(20.0)).child(p))))
            .child(body).children(prepaid).into_any_element()
    }

    /// The plans view of the settings: hero, packages, comparison, gift code.
    fn settings_subscription_plans(
        &mut self,
        plans: Option<&[SubscriptionPlan]>,
        current: Option<&UserSubscription>,
        gift_open: bool,
        gift_code: Entity<TextInput>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let accent = Theme::accent_primary();
        let hero = div()
            .relative()
            .w_full()
            .mb(px(40.0))
            .overflow_hidden()
            .rounded(px(16.0))
            .bg(linear_gradient(
                180.0,
                linear_color_stop(alpha(accent, 0.22), 0.0),
                linear_color_stop(alpha(accent, 0.0), 1.0),
            ))
            .child(div().absolute().top(gpui::relative(0.1)).right(gpui::relative(0.06)).opacity(0.06).child(img(NEXUS_ICON).size(px(128.0))))
            .child(
                div()
                    .relative()
                    .px(px(24.0))
                    .pt(px(48.0))
                    .pb(px(40.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .mb(px(20.0))
                            .px(px(12.0))
                            .py(px(6.0))
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .rounded_full()
                            .bg(alpha(tw::white(), 0.05))
                            .border_1()
                            .border_color(alpha(tw::white(), 0.08))
                            .child(div().size(px(16.0)).child(img(NEXUS_ICON).size(px(16.0))))
                            .child(div().text_size(px(12.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::text_primary()).child("Jubbio Nexus")),
                    )
                    .child(hero::heading(tr("nexus.heroHeadline"), 30.0, None))
                    .child(hero::heading(tr("nexus.heroAccent"), 30.0, Some(accent.into())))
                    .child(
                        div()
                            .debug_selector(|| "nexus-settings-intro".into())
                            .mt(px(12.0))
                            .w(px((self.viewport_w - 392.).clamp(120., 448.)))
                            .max_w(gpui::relative(1.))
                            .min_w_0()
                            .whitespace_normal()
                            .text_center()
                            .text_size(px(14.0))
                            .line_height(px(22.0))
                            .text_color(Theme::text_muted())
                            .child(tr("nexus.heroDescription")),
                    ),
            );

        let content: AnyElement = match plans {
            Some(plans) if !plans.is_empty() => {
                div().w_full().min_w_0().flex().flex_col().gap(px(48.0))
                    .child(self.nexus_packages(plans, current, true, cx))
                    .child(self.settings_gift_code_row(gift_open, gift_code, cx))
                    .into_any_element()
            }
            _ => self.nexus_fallback(cx),
        };
        div().w_full().flex().flex_col().child(hero).child(content).into_any_element()
    }

    /// The collapsible "redeem a gift code" row.
    fn settings_gift_code_row(&mut self, open: bool, code: Entity<TextInput>, cx: &mut Context<Self>) -> AnyElement {
        let header = div()
            .id("settings-gift-toggle")
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(20.0))
            .py(px(16.0))
            .cursor_pointer()
            .border_1()
            .border_color(alpha(tw::white(), if open { 0.1 } else { 0.06 }))
            .bg(alpha(tw::white(), if open { 0.06 } else { 0.03 }))
            .when(open, |row| row.rounded_t(px(16.0)).border_b_0())
            .when(!open, |row| row.rounded(px(16.0)).hover(|s| s.bg(alpha(tw::white(), 0.05))))
            .child(
                div()
                    .size(px(40.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(alpha(tw::white(), 0.08))
                    .bg(if open { alpha(Theme::accent_primary(), 0.12) } else { alpha(tw::white(), 0.06) })
                    .child(icon("icons/solar-gift-bold-duotone.svg", 18.0, if open { Theme::accent_primary_text() } else { Theme::text_muted() })),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(px(14.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::text_primary()).child(tr("subscription.redeemGiftCode")))
                    .child(div().mt(px(2.0)).text_size(px(11.0)).text_color(Theme::text_muted()).child(tr("subscription.giftCodeHint"))),
            )
            .child(
                div()
                    .size(px(24.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(alpha(tw::white(), if open { 0.08 } else { 0.06 }))
                    .child(icon(if open { "icons/lucide-chevron-up.svg" } else { "icons/lucide-chevron-down.svg" }, 14.0, Theme::text_muted())),
            )
            .on_click(cx.listener(|this, _, window, cx| {
                let focus = this.nexus.as_mut().map(|state| {
                    state.settings_gift_open = !state.settings_gift_open;
                    (state.settings_gift_open, state.gift_code.clone())
                });
                if let Some((true, input)) = focus {
                    input.read(cx).focus(window);
                }
                cx.notify();
            }));
        let submit = div()
            .id("settings-gift-redeem")
            .size(px(44.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_r(px(12.0))
            .bg(Theme::accent_primary())
            .cursor_pointer()
            .hover(|s| s.opacity(0.9))
            .child(icon("icons/lucide-arrow-right.svg", 16.0, Theme::text_on_accent()))
            .on_click(cx.listener(|this, _, _, cx| {
                let text = this.nexus.as_ref().map(|state| state.gift_code.read(cx).text().trim().to_uppercase()).unwrap_or_default();
                if !text.is_empty() {
                    this.redeem_gift(&text, true, cx);
                }
            }));
        div()
            .w_full()
            .child(header)
            .when(open, |column| {
                column.child(
                    div()
                        .rounded_b(px(16.0))
                        .border_1()
                        .border_t_0()
                        .border_color(alpha(tw::white(), 0.1))
                        .bg(alpha(tw::white(), 0.04))
                        .p(px(20.0))
                        .child(
                            div()
                                .flex()
                                
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .h(px(44.0))
                                        .flex()
                                        .items_center()
                                        .gap(px(10.0))
                                        .px(px(14.0))
                                        .rounded_l(px(12.0))
                                        .border_1()
                                        .border_r_0()
                                        .border_color(alpha(tw::white(), 0.08))
                                        .bg(alpha(tw::white(), 0.06))
                                        .child(icon("icons/solar-gift-bold-duotone.svg", 16.0, alpha(Theme::text_muted(), 0.5)))
                                        .child(div().flex_1().min_w_0().child(code)),
                                )
                                .child(submit),
                        ),
                )
            })
            .into_any_element()
    }
}
