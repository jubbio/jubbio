//! Paying for Nexus. The web client on the desktop never takes a card inside the app: `openCheckoutInBrowser`
//! (`utils/checkoutRedirect.ts`) opens `/app/checkout?plan=…&interval=…&uid=…` in the default browser, the page there
//! creates the iyzico checkout and finishes with `jubbio://checkout/success`, which brings the person back
//! (`useDeepLink.ts`). This module is that desktop path: the confirm dialog (`PrepaidNexusDialog`), the gift
//! recipient picker (`GiftRecipientPicker`), the browser address and the return.
//!
//! No card data is ever read, typed or logged here.
use super::*;
use crate::ui::Dialog;
use chrono::{Datelike, Duration, TimeZone, Timelike, Utc};

/// Who a gift goes to: a friend of the list or a typed username.
#[derive(Clone, Default)]
pub struct GiftTarget {
    pub user_id: Option<i64>,
    pub username: String,
}

/// `VITE_APP_URL || 'https://jubbio.com'`
pub(crate) fn checkout_base() -> String {
    crate::platform::env_endpoint("JUBBIO_APP_URL", "https://jubbio.com")
}

fn encode(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push('%');
            out.push(char::from(HEX[(byte >> 4) as usize]));
            out.push(char::from(HEX[(byte & 15) as usize]));
        }
    }
    out
}

/// `openCheckoutInBrowser`: the address of the web checkout page. `uid` / `uname` let that page refuse a different
/// signed-in account.
pub fn checkout_url(base: &str, backend_id: i64, interval: Interval, me: Option<(i64, &str)>, gift: Option<&GiftTarget>) -> String {
    let mut url = format!(
        "{}/app/checkout?plan={backend_id}&interval={}",
        base.trim_end_matches('/'),
        if interval == Interval::Yearly { "yearly" } else { "monthly" }
    );
    if let Some((id, name)) = me {
        url.push_str(&format!("&uid={id}"));
        if !name.is_empty() {
            url.push_str(&format!("&uname={}", encode(name)));
        }
    }
    if let Some(gift) = gift {
        url.push_str("&gift=1");
        if let Some(id) = gift.user_id {
            url.push_str(&format!("&recipientId={id}"));
        }
        if !gift.username.trim().is_empty() {
            url.push_str(&format!("&recipientUsername={}", encode(gift.username.trim())));
        }
    }
    url
}

/// `openFuelCheckoutInBrowser`: the web checkout page in fuel mode (`type=fuel`).
pub fn fuel_checkout_url(base: &str, pack_size: &str, monthly: bool, me: Option<(i64, &str)>) -> String {
    let mut url = format!("{}/app/checkout?type=fuel&packSize={pack_size}&billing={}", base.trim_end_matches('/'), if monthly { "monthly" } else { "one-time" });
    if let Some((id, name)) = me {
        url.push_str(&format!("&uid={id}"));
        if !name.is_empty() {
            url.push_str(&format!("&uname={}", encode(name)));
        }
    }
    url
}

/// `previewNexusEnd`: calendar months added to the current end (or to now), clamped at the month's end.
pub fn preview_end(current_end: Option<&str>, months: i64, now: chrono::DateTime<Utc>) -> chrono::DateTime<Utc> {
    let base = current_end
        .and_then(|end| chrono::DateTime::parse_from_rfc3339(end).ok())
        .map(|end| end.with_timezone(&Utc))
        .filter(|end| *end > now)
        .unwrap_or(now);
    let day = base.day();
    let total = base.year() as i64 * 12 + base.month0() as i64 + months;
    let (year, month) = ((total.div_euclid(12)) as i32, (total.rem_euclid(12)) as u32 + 1);
    let next_first = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    let last_day = chrono::NaiveDate::from_ymd_opt(next_first.0, next_first.1, 1).map(|first| (first - Duration::days(1)).day()).unwrap_or(28);
    let date = chrono::NaiveDate::from_ymd_opt(year, month, day.min(last_day)).unwrap_or_else(|| base.date_naive());
    Utc.from_utc_datetime(&date.and_hms_opt(base.hour(), base.minute(), base.second()).unwrap_or_default())
}

impl HomeView {
    /// The plan and the price the checkout view shows.
    fn nexus_selection(&self) -> Option<(SubscriptionPlan, PlanPricing, bool)> {
        let state = self.nexus.as_ref()?;
        let NexusView::Checkout { plan_id, pricing_id, is_gift } = &state.view else { return None };
        let Fetch::Ready(plans) = &state.plans else { return None };
        let plan = plans.iter().find(|plan| &plan.id == plan_id)?;
        let pricing = plan.pricing.iter().find(|pricing| &pricing.id == pricing_id)?;
        Some((plan.clone(), pricing.clone(), *is_gift))
    }

    /// The buy key: a gift goes straight on, a purchase first shows what it adds (React `onClick`).
    pub(super) fn nexus_buy(&mut self, cx: &mut Context<Self>) {
        let Some((_, _, is_gift)) = self.nexus_selection() else { return };
        if is_gift {
            self.nexus_purchase(cx);
            return;
        }
        if let Some(state) = self.nexus.as_mut() {
            state.checkout_error = None;
            state.prepaid_open = true;
        }
        cx.notify();
    }

    /// `handlePurchase` on the desktop: open the web checkout in the browser.
    pub(super) fn nexus_purchase(&mut self, cx: &mut Context<Self>) {
        if !self.guard_moderation(crate::moderation_ui::Action::PaymentPurchase, None, cx) { return; }
        let Some((plan, pricing, is_gift)) = self.nexus_selection() else { return };
        let gift = is_gift.then(|| {
            let state = self.nexus.as_ref().expect("open");
            GiftTarget {
                user_id: state.gift_recipient.as_ref().map(|(id, _)| *id),
                username: if state.gift_recipient.is_some() {
                    state.gift_recipient.as_ref().map(|(_, name)| name.clone()).unwrap_or_default()
                } else {
                    state.gift_username.read(cx).text().trim().to_owned()
                },
            }
        });
        if let Some(gift) = &gift {
            if gift.user_id.is_none() && gift.username.is_empty() {
                if let Some(state) = self.nexus.as_mut() {
                    state.checkout_error = Some(crate::i18n::tr("subscription.gift.recipientRequired").to_owned());
                }
                cx.notify();
                return;
            }
        }
        let me = self.data().map(|data| (data.me.id, data.me.username.clone()));
        let url = checkout_url(&checkout_base(), pricing.backend_id, pricing.interval, me.as_ref().map(|(id, name)| (*id, name.as_str())), gift.as_ref());
        crate::platform::open_url(&url);
        if let Some(state) = self.nexus.as_mut() {
            state.pending_checkout = Some((plan.id, is_gift));
            state.prepaid_open = false;
            state.checkout_error = None;
        }
        cx.notify();
    }

    /// The browser return opens a receipt. Only an authenticated status response grants access.
    pub(crate) fn nexus_checkout_success(&mut self, cx: &mut Context<Self>) {
        self.refresh_subscription_status(cx);
        if let Some((plan_id, is_gift)) = self.nexus.as_mut().and_then(|s| s.pending_checkout.take()) {
            self.nexus_set_view(NexusView::Success { plan_id, is_gift }, cx);
        } else {
            self.toast(crate::auth::ToastKind::Success, crate::i18n::tr("subscription.checkout.success"), "", cx);
            self.open_home(cx);
        }
    }

    pub(super) fn nexus_success_body(&self, id: &str, gift: bool, cx: &mut Context<Self>) -> AnyElement {
        let Some(state) = self.nexus.as_ref() else { return div().into_any_element() };
        let plan = match &state.plans {
            Fetch::Ready(plans) => plans.iter().find(|p| p.id == id),
            _ => None,
        };
        let manage = !gift && state.current.as_ref().is_some_and(is_active);
        div().w_full().min_w_0().flex().flex_col().gap(px(18.))
            .child(benefits::heading(tr(if gift { "subscription.celebration.giftTitle" } else { "subscription.checkout.success" })))
            .child(div().text_size(px(14.)).whitespace_normal().text_color(Theme::text_secondary())
                .child(tr(if gift { "subscription.celebration.giftMessage" } else { "subscription.checkout.includes" })))
            .children(plan.map(|p| self.nexus_summary(p, state.features_expanded, cx)))
            .child(div().id("nexus-receipt-continue").cursor_pointer().py(px(12.)).rounded(px(10.))
                .text_center().bg(Theme::accent_primary()).text_color(Theme::text_on_accent())
                .child(tr(if manage { "subscription.manage.title" } else { "nexus.backToPlans" }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.nexus_set_view(if manage { NexusView::Manage } else { NexusView::Plans }, cx)
                })))
            .into_any_element()
    }

    /// Refresh the account-wide feature gates, independently of the Nexus page being open.
    pub(crate) fn refresh_subscription_status(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let generation = self.realtime.generation;
        let previous = self.stores.subscription.clone();
        self.run_in_background(
            move |_| {
                let api = crate::app_api::AppApi::for_session(session, 0)?;
                crate::rest::subscriptions::get_subscription_status(&api)
            },
            move |this, result, cx| {
                if this.realtime.generation != generation || this.stores.subscription != previous {
                    return;
                }
                if let Ok(status) = result {
                    this.stores.subscription = status.subscription.and_then(|sub| serde_json::to_value(sub).ok());
                    if let Some(state) = this.nexus.as_mut() {
                        let catalog = match &state.plans {
                            Fetch::Ready(plans) => plans.as_slice(),
                            _ => &[],
                        };
                        let had_membership = state.current.is_some();
                        state.current = stored_membership(this.stores.subscription.as_ref(), catalog);
                        if had_membership != state.current.is_some() && matches!(state.view, NexusView::Manage | NexusView::Plans) {
                            state.view = if state.current.is_some() { NexusView::Manage } else { NexusView::Plans };
                        }
                    }
                    cx.notify();
                }
            },
            cx,
        );
    }

    /// A subscription event of the gateway (`subscription_updated`, a gift): the plan page reloads its status.
    pub(crate) fn nexus_subscription_event(&mut self, kind: &str, cx: &mut Context<Self>) -> bool {
        if !matches!(kind, "subscription_updated" | "subscription_gift_received" | "subscription_gift_delivered") {
            return false;
        }
        // The dispatcher applies this event to the store after calling this hook.
        // Capture the resulting store value, so our own event does not invalidate the refresh.
        let home = cx.entity().downgrade();
        let generation = self.realtime.generation;
        cx.defer(move |cx| {
            let _ = home.update(cx, |this, cx| {
                if this.realtime.generation != generation { return; }
                this.refresh_subscription_status(cx);
                if this.nexus.is_some() {
                    this.load_nexus(cx);
                }
            });
        });
        true
    }

    /// `PrepaidNexusDialog` (the part that asks before paying): what the purchase adds and what it costs.
    pub(super) fn nexus_prepaid_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.nexus.as_ref().filter(|state| state.prepaid_open)?;
        let (_, pricing, is_gift) = self.nexus_selection()?;
        if is_gift {
            return None;
        }
        let error = state.checkout_error.clone();
        let current = state.current.clone();
        let months = pricing_months(&pricing);
        let now = Utc::now();
        let current_end = current
            .as_ref()
            .filter(|sub| sub.plan_id != "free")
            .map(|sub| sub.current_period_end.clone())
            .filter(|end| chrono::DateTime::parse_from_rfc3339(end).is_ok_and(|end| end.with_timezone(&Utc) > now));
        let needs_conversion = current.as_ref().is_some_and(|sub| sub.source == Some(SubSource::Iyzico) && sub.auto_renew != Some(false));
        let recurring = current_end.is_none() && !pricing.is_onetime;
        let end = preview_end(current_end.as_deref(), months, now).to_rfc3339();
        let months_text = months.to_string();
        let tr = |key: &'static str| crate::i18n::tr(key);
        let count = |key: &'static str| crate::i18n::format(key, &[("count", &months_text)]);
        let row = |label: SharedString, value: SharedString, strong: bool, tint: bool| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.0))
                .px(px(14.0))
                .py(px(12.0))
                .text_size(px(13.0))
                .when(tint, |row| row.bg(alpha(Theme::accent_primary(), 0.05)))
                .child(div().text_color(Theme::text_tertiary()).child(label))
                .child(
                    div()
                        .text_right()
                        .font(crate::theme::inter(if strong { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }))
                        .text_color(if tint { Theme::accent_primary_text() } else if strong { Theme::text_primary() } else { Theme::text_secondary() })
                        .child(value),
                )
        };
        let mut details = div()
            .rounded(px(8.0))
            .border_1()
            .border_color(Theme::border_subtle())
            .bg(alpha(Theme::surface_base(), 0.5))
            .overflow_hidden()
            .flex()
            .flex_col();
        if let Some(end) = &current_end {
            details = details.child(row(tr("subscription.prepaid.currentEnd").into(), format_date(end).into(), false, false));
        }
        details = details
            .child(row(
                tr("subscription.prepaid.addedTime").into(),
                SharedString::from(format!("+{}", crate::i18n::format("subscription.packages.months", &[("count", &months_text)]))),
                true,
                false,
            ))
            .child(row(
                tr(if recurring { "subscription.prepaid.nextRenewal" } else { "subscription.prepaid.newEnd" }).into(),
                format_date(&end).into(),
                true,
                true,
            ))
            .child(row(
                tr(if recurring { "subscription.prepaid.recurringPayment" } else { "subscription.prepaid.oneTimePayment" }).into(),
                format_price(pricing.price, &pricing.currency, pricing.formatted_price.as_deref()).into(),
                true,
                false,
            ));

        let title = if current_end.is_some() { "subscription.prepaid.extendTitle" } else { "subscription.prepaid.startTitle" };
        let description = count(if recurring { "subscription.prepaid.recurringDescription" } else { "subscription.prepaid.description" });
        let close = cx.entity();
        Some(
            Dialog::new("nexus-prepaid")
                .priority(262)
                .max_width(448.0)
                .on_dismiss(move |_, cx| {
                    close.update(cx, |this, cx| {
                        if let Some(state) = this.nexus.as_mut() {
                            state.prepaid_open = false;
                        }
                        cx.notify();
                    })
                })
                .child(
                    div()
                        .px(px(20.0))
                        .pt(px(20.0))
                        .pb(px(16.0))
                        .flex()
                        .items_start()
                        .gap(px(12.0))
                        .child(
                            div()
                                .size(px(40.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(8.0))
                                .bg(alpha(Theme::accent_primary(), 0.2))
                                .child(icon("icons/lucide-calendar-plus.svg", 20.0, Theme::accent_primary())),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().text_size(px(16.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::text_primary()).child(tr(title)))
                                .child(div().mt(px(2.0)).text_size(px(14.0)).text_color(Theme::text_muted()).child(SharedString::from(description))),
                        ),
                )
                .child(
                    div()
                        .px(px(20.0))
                        .pb(px(20.0))
                        .flex()
                        .flex_col()
                        .gap(px(16.0))
                        .child(details)
                        .child(
                            div()
                                .flex()
                                .items_start()
                                .gap(px(10.0))
                                .text_size(px(13.0))
                                .line_height(px(20.0))
                                .text_color(Theme::text_tertiary())
                                .child(icon("icons/solar-shield-check-bold-duotone.svg", 16.0, Theme::accent_primary()))
                                .child(div().flex_1().min_w_0().child(SharedString::from(count(if recurring {
                                    "subscription.prepaid.renewalNotice"
                                } else {
                                    "subscription.prepaid.noRenewal"
                                })))),
                        )
                        .when(needs_conversion, |body| {
                            body.child(
                                div()
                                    .p(px(12.0))
                                    .rounded(px(8.0))
                                    .bg(alpha(tw::amber_500(), 0.1))
                                    .text_size(px(13.0))
                                    .line_height(px(20.0))
                                    .text_color(Theme::text_secondary())
                                    .child(tr("subscription.prepaid.conversionNotice")),
                            )
                        })
                        .child(
                            div()
                                .text_size(px(12.0))
                                .line_height(px(18.0))
                                .text_color(Theme::text_muted())
                                .child(tr(if recurring { "subscription.prepaid.recurringPaymentNotice" } else { "subscription.prepaid.paymentNotice" })),
                        )
                        .children(error.map(|message| {
                            div().p(px(12.0)).rounded(px(8.0)).bg(alpha(tw::red_500(), 0.1)).text_size(px(13.0)).text_color(tw::red_400()).child(SharedString::from(message))
                        })),
                )
                .child(
                    div()
                        .px(px(20.0))
                        .py(px(16.0))
                        .border_t_1()
                        .border_color(Theme::border_subtle())
                        .bg(alpha(Theme::surface_base(), 0.5))
                        .flex()
                        .justify_end()
                        .child(
                            div()
                                .id("nexus-prepaid-continue")
                                .h(px(40.0))
                                .px(px(20.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(8.0))
                                .bg(tw::white())
                                .text_color(tw::black())
                                .text_size(px(14.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .cursor_pointer()
                                .hover(|s| s.bg(alpha(tw::white(), 0.9)))
                                .on_click(cx.listener(|this, _, _, cx| this.nexus_purchase(cx)))
                                .child(tr("subscription.prepaid.continue")),
                        ),
                )
                .into_any_element(),
        )
    }

    /// `GiftRecipientPicker`: pick a friend or type a username.
    pub(super) fn nexus_gift_picker(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let tr = |key: &'static str| crate::i18n::tr(key);
        let state = self.nexus.as_ref().expect("open");
        let (by_username, recipient) = (state.gift_by_username, state.gift_recipient.clone());
        let (search_input, username_input) = (state.gift_search.clone(), state.gift_username.clone());
        let query = search_input.read(cx).text().trim().to_lowercase();
        let friends: Vec<(i64, String, String, Option<String>)> = self
            .data()
            .map(|data| {
                data.friends
                    .iter()
                    .filter(|friend| !friend.is_blocked && !friend.is_blocked_by)
                    .map(|friend| (friend.friend_id, friend.friend_metadata.display_name.clone(), friend.friend_metadata.username.clone(), friend.friend_metadata.avatar_url.clone()))
                    .filter(|(_, name, username, _)| query.is_empty() || name.to_lowercase().contains(&query) || username.to_lowercase().contains(&query))
                    .collect()
            })
            .unwrap_or_default();

        let tab = |id: &'static str, label: &'static str, icon_path: &'static str, active: bool, username: bool, cx: &mut Context<Self>| {
            div()
                .id(id)
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .rounded(px(8.0))
                .px(px(12.0))
                .py(px(8.0))
                .text_size(px(13.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .cursor_pointer()
                .when(active, |tab| tab.bg(alpha(tw::pink_500(), 0.15)).text_color(tw::pink_300()))
                .when(!active, |tab| tab.text_color(Theme::text_muted()).hover(|s| s.text_color(Theme::text_tertiary())))
                .child(icon(icon_path, 14.0, if active { tw::pink_300() } else { Theme::text_muted() }))
                .child(tr(label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(state) = this.nexus.as_mut() {
                        state.gift_by_username = username;
                    }
                    cx.notify();
                }))
        };
        let field = |input: Entity<TextInput>, icon_path: &'static str| {
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .rounded(px(12.0))
                .bg(alpha(tw::white(), 0.04))
                .border_1()
                .border_color(alpha(tw::white(), 0.08))
                .px(px(14.0))
                .py(px(10.0))
                .child(icon(icon_path, 14.0, Theme::text_muted()))
                .child(div().flex_1().min_w_0().child(input))
        };

        let content: AnyElement = if by_username {
            field(username_input, "icons/lucide-at-sign.svg").into_any_element()
        } else {
            let mut list = div().id("nexus-gift-friends").max_h(px(176.0)).overflow_y_scroll().flex().flex_col().gap(px(4.0));
            if friends.is_empty() {
                list = list.child(div().py(px(24.0)).text_center().text_size(px(13.0)).text_color(Theme::text_muted()).child(tr("subscription.gift.noFriendsFound")));
            }
            for (id, name, username, avatar) in friends {
                let selected = recipient.as_ref().is_some_and(|(selected, _)| *selected == id);
                let picture = avatar.as_deref().and_then(|url| self.images.get(url, 32, cx));
                let pick = username.clone();
                list = list.child(
                    div()
                        .id(SharedString::from(format!("nexus-gift-friend-{id}")))
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .rounded(px(12.0))
                        .px(px(12.0))
                        .py(px(10.0))
                        .cursor_pointer()
                        .border_1()
                        .border_color(if selected { alpha(tw::pink_500(), 0.25) } else { alpha(tw::white(), 0.0) })
                        .when(selected, |row| row.bg(alpha(tw::pink_500(), 0.12)))
                        .when(!selected, |row| row.hover(|s| s.bg(alpha(tw::white(), 0.04))))
                        .child(
                            div()
                                .size(px(32.0))
                                .flex_none()
                                .rounded_full()
                                .overflow_hidden()
                                .bg(alpha(tw::white(), 0.06))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(match picture {
                                    Some(image) => gpui::img(image).size(px(32.0)).into_any_element(),
                                    None => icon("icons/solar-user-bold-duotone.svg", 16.0, Theme::text_muted()).into_any_element(),
                                }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().truncate().text_size(px(13.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::text_primary()).child(SharedString::from(name)))
                                .child(div().truncate().text_size(px(11.0)).text_color(Theme::text_muted()).child(SharedString::from(format!("@{username}")))),
                        )
                        .when(selected, |row| row.child(icon("icons/lucide-check.svg", 16.0, tw::pink_400())))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(state) = this.nexus.as_mut() {
                                state.gift_recipient = Some((id, pick.clone()));
                            }
                            cx.notify();
                        })),
                );
            }
            div().flex().flex_col().gap(px(10.0)).child(field(search_input, "icons/solar-magnifer-bold-duotone.svg")).child(list).into_any_element()
        };

        div()
            .border_t_1()
            .border_color(alpha(tw::white(), 0.06))
            .px(px(20.0))
            .py(px(16.0))
            .flex()
            .flex_col()
            .child(
                div()
                    .mb(px(16.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .size(px(28.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(8.0))
                            .bg(alpha(tw::pink_500(), 0.15))
                            .child(icon("icons/solar-gift-bold-duotone.svg", 14.0, tw::pink_400())),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(tr("subscription.gift.recipientTitle")),
                    ),
            )
            .child(
                div()
                    .mb(px(16.0))
                    .p(px(4.0))
                    .rounded(px(12.0))
                    .bg(alpha(tw::white(), 0.04))
                    .border_1()
                    .border_color(alpha(tw::white(), 0.06))
                    .flex()
                    .gap(px(4.0))
                    .child(tab("nexus-gift-tab-friends", "subscription.gift.friendsTab", "icons/solar-users-group-rounded-bold.svg", !by_username, false, cx))
                    .child(tab("nexus-gift-tab-username", "subscription.gift.usernameTab", "icons/lucide-at-sign.svg", by_username, true, cx)),
            )
            .child(content)
            .child(div().mt(px(12.0)).text_size(px(11.0)).text_color(Theme::text_muted()).child(tr("subscription.giftNote")))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checkout_address_names_the_plan_the_interval_and_the_account() {
        let url = checkout_url("https://jubbio.com/", 42, Interval::Yearly, Some((7, "ali veli")), None);
        assert_eq!(url, "https://jubbio.com/app/checkout?plan=42&interval=yearly&uid=7&uname=ali%20veli");
    }

    #[test]
    fn the_fuel_checkout_address_carries_the_pack_and_the_billing() {
        assert_eq!(
            fuel_checkout_url("https://jubbio.com", "medium", true, Some((5, "mia"))),
            "https://jubbio.com/app/checkout?type=fuel&packSize=medium&billing=monthly&uid=5&uname=mia"
        );
        assert_eq!(fuel_checkout_url("https://jubbio.com", "small", false, None), "https://jubbio.com/app/checkout?type=fuel&packSize=small&billing=one-time");
    }

    #[test]
    fn a_gift_adds_its_recipient() {
        let gift = GiftTarget { user_id: Some(9), username: " mia ".into() };
        let url = checkout_url("https://jubbio.com", 3, Interval::Monthly, Some((1, "")), Some(&gift));
        assert_eq!(url, "https://jubbio.com/app/checkout?plan=3&interval=monthly&uid=1&gift=1&recipientId=9&recipientUsername=mia");
    }

    #[test]
    fn months_are_added_by_the_calendar_and_clamp_at_the_month_end() {
        let at = |text: &str| chrono::DateTime::parse_from_rfc3339(text).unwrap().with_timezone(&Utc);
        // 31 January + 1 month stays inside February
        assert_eq!(preview_end(None, 1, at("2026-01-31T10:00:00Z")).to_rfc3339(), "2026-02-28T10:00:00+00:00");
        // an end in the future is where the new months start
        assert_eq!(preview_end(Some("2026-06-15T00:00:00Z"), 3, at("2026-01-01T00:00:00Z")).to_rfc3339(), "2026-09-15T00:00:00+00:00");
        // an end in the past counts from now; December rolls the year
        assert_eq!(preview_end(Some("2020-01-01T00:00:00Z"), 12, at("2026-12-20T08:30:00Z")).to_rfc3339(), "2027-12-20T08:30:00+00:00");
    }
}
