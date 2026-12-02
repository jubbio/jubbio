//! `FuelPackModal.tsx`: buying fuel. Like the web client on the desktop, the app never takes a card: the pack and the
//! purchase type are chosen here, `openFuelCheckoutInBrowser` opens the web checkout (`type=fuel`) in the browser, and
//! the gateway's `fuel_inventory_updated` refreshes the stock afterwards. No card data is handled here.
use super::HomeView;
use crate::{
    home::Fetch,
    i18n::tr,
    theme::{alpha, tw, Theme},
    ui::{icon, Dialog},
};
use gpui::{div, linear_color_stop, linear_gradient, prelude::*, px, AnyElement, Context, FontWeight, SharedString};
use serde_json::Value;

pub(super) const SIZES: [&str; 3] = ["small", "medium", "large"];

pub(super) struct Pack {
    pub plans: Fetch<Vec<Value>>,
    pub selected: usize,
    pub monthly: bool,
    pub epoch: u64,
}

/// One purchasable pack of the catalog.
#[derive(Debug, Clone, PartialEq)]
pub struct PackInfo {
    pub index: usize,
    pub fuel: i64,
    pub price: String,
    pub available: bool,
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// `getFuelPacks`: the active `fuel-<size>-<onetime|monthly>` plans of the catalog, valid ones only.
pub fn packs(plans: &[Value], monthly: bool) -> Vec<PackInfo> {
    let suffix = if monthly { "monthly" } else { "onetime" };
    let mut found: [Option<PackInfo>; 3] = [None, None, None];
    for plan in plans {
        let slug = plan["slug"].as_str().unwrap_or_default();
        let Some(rest) = slug.strip_prefix("fuel-") else { continue };
        let Some((size, kind)) = rest.split_once('-') else { continue };
        let Some(index) = SIZES.iter().position(|known| *known == size) else { continue };
        if kind != suffix || plan["is_active"].as_bool() != Some(true) || found[index].is_some() {
            continue;
        }
        let interval = plan["interval"].as_str();
        if monthly {
            if interval != Some("MONTHLY") || number(&plan["interval_count"]) != Some(1.0) {
                continue;
            }
        } else if interval.is_some() {
            continue;
        }
        let kind = plan["features"]["type"].as_str();
        if kind.is_some() && kind != Some(if monthly { "fuel" } else { "fuel-onetime" }) {
            continue;
        }
        let fuel = number(&plan["features"]["fuelAmount"]).or_else(|| number(&plan["features"]["fuel_amount"]));
        let price = number(&plan["price"]);
        let currency = plan["currency"].as_str().unwrap_or_default();
        let (Some(fuel), Some(price)) = (fuel, price) else { continue };
        if fuel.fract() != 0.0 || fuel <= 0.0 || !price.is_finite() || price <= 0.0 || currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_uppercase()) {
            continue;
        }
        let formatted = plan["formattedPrice"].as_str().filter(|text| !text.is_empty());
        found[index] = Some(PackInfo {
            index,
            fuel: fuel as i64,
            price: crate::nexus::format_price((price * 100.0).round() as i64, currency, formatted),
            available: !monthly || plan["iyzico_pricing_plan_ref"].as_str().is_some_and(|text| !text.is_empty()),
        });
    }
    found.into_iter().flatten().collect()
}

fn accent(index: usize) -> gpui::Rgba {
    match index {
        0 => tw::emerald_400(),
        1 => tw::amber_400(),
        _ => tw::purple_400(),
    }
}

fn pack_icon(index: usize) -> &'static str {
    match index {
        0 => "icons/solar-bottle-bold-duotone.svg",
        1 => "icons/solar-gas-station-bold-duotone.svg",
        _ => "icons/solar-rocket-2-bold-duotone.svg",
    }
}

impl HomeView {
    /// Opens the pack dialog and loads the fuel catalog (`getPlans('fuel')`).
    pub(crate) fn open_fuel_pack(&mut self, cx: &mut Context<Self>) {
        self.guild_actions.pack = Some(Pack { plans: Fetch::Loading, selected: 1, monthly: false, epoch: crate::navigation::next_request_epoch() });
        self.load_fuel_pack(cx);
        cx.notify();
    }

    fn load_fuel_pack(&mut self, cx: &mut Context<Self>) {
        let Some(pack) = self.guild_actions.pack.as_mut() else { return };
        pack.plans = Fetch::Loading;
        pack.epoch = crate::navigation::next_request_epoch();
        let epoch = pack.epoch;
        self.run_in_background(
            |api| {
                let mut args = serde_json::Map::new();
                args.insert("type".into(), Value::String("fuel".into()));
                let response = api.execute_args_body("subscriptions.getPlans#1", &Value::Object(args), crate::app_api::react::Target::Gateway, None)?;
                let body: Value = response.json()?;
                Ok(body["plans"].as_array().cloned().unwrap_or_default())
            },
            move |this, result, cx| {
                if let Some(pack) = this.guild_actions.pack.as_mut().filter(|pack| pack.epoch == epoch) {
                    pack.plans = match result {
                        Ok(plans) => Fetch::Ready(plans),
                        Err(error) => Fetch::Failed(error.message),
                    };
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(crate) fn close_fuel_pack(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.guild_actions.pack.take().is_some();
        if open {
            cx.notify();
        }
        open
    }

    /// `handlePurchase` on the desktop: the web checkout opens in the browser, the dialog closes.
    fn fuel_pack_buy(&mut self, cx: &mut Context<Self>) {
        if !self.guard_moderation(crate::moderation_ui::Action::PaymentPurchase, None, cx) { return; }
        let Some(pack) = self.guild_actions.pack.as_ref() else { return };
        let Fetch::Ready(plans) = &pack.plans else { return };
        let Some(selected) = packs(plans, pack.monthly).into_iter().find(|info| info.index == pack.selected).filter(|info| info.available) else { return };
        let me = self.data().map(|data| (data.me.id, data.me.username.clone()));
        let url = crate::nexus::checkout::fuel_checkout_url(&crate::nexus::checkout::checkout_base(), SIZES[selected.index], pack.monthly, me.as_ref().map(|(id, name)| (*id, name.as_str())));
        crate::platform::open_url(&url);
        self.close_fuel_pack(cx);
    }

    /// `fuel_inventory_updated` of this account: the open fuel page loads the stock again.
    pub(crate) fn fuel_inventory_event(&mut self, kind: &str, data: &Value, cx: &mut Context<Self>) -> bool {
        if kind != "fuel_inventory_updated" {
            return false;
        }
        let me = self.data().map(|data| data.me.id.to_string());
        if crate::wire::id(&data["user_id"]) != me {
            return false;
        }
        if matches!(self.guild_actions.modal, Some(super::Modal::Fuel(_))) {
            self.load_guild_fuel(cx);
        }
        true
    }

    pub(super) fn fuel_pack_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let pack = self.guild_actions.pack.as_ref()?;
        let (monthly, selected) = (pack.monthly, pack.selected);
        let (loading, failed, list) = match &pack.plans {
            Fetch::Ready(plans) => (false, false, packs(plans, monthly)),
            Fetch::Failed(_) => (false, true, Vec::new()),
            _ => (true, false, Vec::new()),
        };
        let current = list.iter().find(|info| info.index == selected).or_else(|| list.first()).cloned();
        let shown = current.as_ref().map_or(selected, |info| info.index);
        let colour = accent(shown);

        let hero = div()
            .w_full()
            .px(px(24.0))
            .pt(px(32.0))
            .pb(px(24.0))
            .bg(linear_gradient(180.0, linear_color_stop(alpha(colour, 0.18), 0.0), linear_color_stop(alpha(colour, 0.0), 1.0)))
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .size(px(80.0))
                    .mb(px(16.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(24.0))
                    .bg(alpha(colour, 0.1))
                    .child(icon(pack_icon(shown), 40.0, colour)),
            )
            .child(div().text_size(px(20.0)).font(crate::theme::inter(FontWeight::BOLD)).text_color(Theme::text_primary()).child(tr("fuel.packs.title")))
            .child(div().mt(px(4.0)).text_size(px(14.0)).text_color(Theme::text_muted()).child(tr("fuel.packs.description")));

        let mut cards = div().w_full().flex().gap(px(8.0));
        for info in &list {
            let (index, is_selected, colour) = (info.index, info.index == shown, accent(info.index));
            cards = cards.child(
                div()
                    .id(SharedString::from(format!("fuel-pack-{index}")))
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(12.0))
                    .py(px(16.0))
                    .rounded(px(12.0))
                    .border_2()
                    .cursor_pointer()
                    .when(is_selected, |card| card.border_color(alpha(colour, 0.5)).bg(alpha(colour, 0.05)))
                    .when(!is_selected, |card| {
                        card.border_color(Theme::border_subtle()).bg(alpha(Theme::surface_inset(), 0.1)).hover(|s| s.border_color(Theme::border_strong()).bg(alpha(Theme::surface_inset(), 0.2)))
                    })
                    .when(is_selected, |card| {
                        card.child(
                            div()
                                .absolute()
                                .top(px(-6.0))
                                .right(px(-6.0))
                                .size(px(20.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(colour)
                                .child(icon("icons/lucide-check.svg", 12.0, tw::white())),
                        )
                    })
                    .child(icon(pack_icon(index), 28.0, if is_selected { colour } else { Theme::text_muted() }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(
                                div()
                                    .text_size(px(18.0))
                                    .font(crate::theme::tabular(crate::theme::inter(FontWeight::BLACK)))
                                    .text_color(if is_selected { Theme::text_primary() } else { Theme::text_secondary() })
                                    .child(SharedString::from(info.fuel.to_string())),
                            )
                            .child(div().text_size(px(10.0)).text_color(Theme::text_muted()).child(SharedString::from(tr("fuel.fuelUnit").to_uppercase()))),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(if is_selected { colour } else { Theme::text_muted() })
                            .child(SharedString::from(info.price.clone())),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(pack) = this.guild_actions.pack.as_mut() {
                            pack.selected = index;
                        }
                        cx.notify();
                    })),
            );
        }

        let toggle = |id: &'static str, label: &'static str, active: bool, to_monthly: bool, cx: &mut Context<Self>| {
            div()
                .id(id)
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .py(px(10.0))
                .px(px(12.0))
                .rounded(px(8.0))
                .text_size(px(14.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .cursor_pointer()
                .when(active, |tab| tab.bg(Theme::surface_overlay()).text_color(Theme::text_primary()))
                .when(!active, |tab| tab.text_color(Theme::text_muted()).hover(|s| s.text_color(Theme::text_secondary())))
                .child(tr(label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(pack) = this.guild_actions.pack.as_mut() {
                        pack.monthly = to_monthly;
                    }
                    cx.notify();
                }))
        };

        let can_buy = !loading && current.as_ref().is_some_and(|info| info.available);
        let label = if loading {
            tr("common.loading").to_owned()
        } else {
            let mut text = tr("fuel.packs.purchase").to_owned();
            if let Some(info) = &current {
                text.push_str(&format!(" • {}", info.price));
            }
            if monthly {
                text.push_str(&format!("/{}", tr("fuel.packs.mo")));
            }
            text
        };
        let buy = div()
            .id("fuel-pack-buy")
            .w_full()
            .h(px(48.0))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .rounded(px(12.0))
            .bg(colour)
            .text_color(tw::white())
            .text_size(px(16.0))
            .font(crate::theme::inter(FontWeight::BOLD))
            .child(icon("icons/solar-card-bold-duotone.svg", 20.0, tw::white()))
            .child(SharedString::from(label));
        let buy = if can_buy {
            buy.cursor_pointer().hover(|s| s.opacity(0.9)).on_click(cx.listener(|this, _, _, cx| this.fuel_pack_buy(cx)))
        } else {
            buy.opacity(0.7).cursor_not_allowed()
        };

        let close = cx.entity();
        Some(
            Dialog::new("fuel-pack-dialog")
                .plain()
                .priority(250)
                .max_width(420.0)
                .on_dismiss(move |_, cx| {
                    close.update(cx, |this, cx| {
                        this.close_fuel_pack(cx);
                    })
                })
                .child(hero)
                .when(!loading && (failed || list.is_empty()), |dialog| {
                    dialog.child(
                        div()
                            .px(px(20.0))
                            .py(px(12.0))
                            .flex()
                            .flex_col()
                            .items_center()
                            .text_size(px(14.0))
                            .text_color(Theme::text_muted())
                            .child(tr("fuel.packs.plansUnavailable"))
                            .child(
                                div()
                                    .id("fuel-pack-retry")
                                    .mt(px(8.0))
                                    .cursor_pointer()
                                    .text_color(Theme::text_primary())
                                    .child(tr("common.retry"))
                                    .on_click(cx.listener(|this, _, _, cx| this.load_fuel_pack(cx))),
                            ),
                    )
                })
                .child(div().px(px(20.0)).pb(px(8.0)).child(cards))
                .child(
                    div().px(px(20.0)).pt(px(16.0)).child(
                        div()
                            .p(px(4.0))
                            .flex()
                            .gap(px(8.0))
                            .rounded(px(12.0))
                            .bg(alpha(Theme::surface_inset(), 0.2))
                            .border_1()
                            .border_color(Theme::border_subtle())
                            .child(toggle("fuel-pack-one-time", "fuel.packs.oneTime", !monthly, false, cx))
                            .child(toggle("fuel-pack-monthly", "fuel.packs.monthly", monthly, true, cx)),
                    )
                    .when(monthly, |column| {
                        column.child(div().mt(px(8.0)).text_center().text_size(px(12.0)).text_color(Theme::text_muted()).child(tr("fuel.packs.subscriptionNote")))
                    }),
                )
                .child(div().px(px(20.0)).pt(px(16.0)).pb(px(20.0)).child(buy))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn plan(slug: &str, interval: Value, count: i64, fuel: i64, price: f64, reference: Option<&str>) -> Value {
        json!({"slug": slug, "is_active": true, "interval": interval, "interval_count": count, "features": {"fuelAmount": fuel}, "price": price, "currency": "TRY", "iyzico_pricing_plan_ref": reference})
    }

    #[test]
    fn one_time_packs_have_no_interval_and_monthly_ones_need_a_provider_reference() {
        let plans = vec![
            plan("fuel-small-onetime", Value::Null, 1, 10, 49.9, None),
            plan("fuel-medium-onetime", Value::Null, 1, 30, 99.0, None),
            plan("fuel-medium-monthly", json!("MONTHLY"), 1, 30, 89.0, None),
            plan("fuel-large-monthly", json!("MONTHLY"), 1, 90, 199.0, Some("ref")),
            plan("fuel-large-onetime", json!("MONTHLY"), 1, 90, 199.0, None),
        ];
        let one_time = packs(&plans, false);
        assert_eq!(one_time.iter().map(|p| (p.index, p.fuel)).collect::<Vec<_>>(), vec![(0, 10), (1, 30)]);
        assert!(one_time.iter().all(|p| p.available));
        let monthly = packs(&plans, true);
        assert_eq!(monthly.iter().map(|p| (p.index, p.available)).collect::<Vec<_>>(), vec![(1, false), (2, true)]);
    }

    #[test]
    fn broken_plans_are_left_out() {
        let mut inactive = plan("fuel-small-onetime", Value::Null, 1, 10, 49.9, None);
        inactive["is_active"] = json!(false);
        let free = plan("fuel-medium-onetime", Value::Null, 1, 30, 0.0, None);
        let fractional = plan("fuel-large-onetime", Value::Null, 1, 0, 10.0, None);
        assert!(packs(&[inactive, free, fractional], false).is_empty());
    }
}
