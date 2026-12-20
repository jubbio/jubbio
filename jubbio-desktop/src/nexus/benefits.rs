//! Original Nexus comparison and order chips, backed by the same catalog as membership management.
use super::*;
use crate::ui::tooltip::{RichLabel, Side, SimpleTooltip};

pub(super) struct Group {
    name: &'static str,
    pub(super) keys: &'static [&'static str],
}

pub(super) const GROUPS: &[Group] = &[
    Group {
        name: "subscription.comparison.appearance",
        keys: &[
            "badge",
            "animatedAvatar",
            "profileBanner",
            "profileTheme",
            "nameStyles",
            "customTheme",
            "serverProfile",
        ],
    },
    Group {
        name: "subscription.comparison.media",
        keys: &["maxMessageLength", "uploadLimit", "crossGuildEmoji", "maxDMs"],
    },
    Group {
        name: "subscription.comparison.community",
        keys: &["maxGuilds", "maxOwnedGuilds", "fuelAmount"],
    },
    Group {
        name: "subscription.comparison.video",
        keys: &["screenShareQuality", "cameraQuality"],
    },
    Group {
        name: "subscription.comparison.stickers",
        keys: &[
            "createdStickerPacks",
            "installedStickerPacks",
            "stickersPerPack",
            "personalStickers",
            "nexusStickers",
        ],
    },
    Group {
        name: "subscription.comparison.characters",
        keys: &["companionDiscountPercent", "exclusiveCompanionItems"],
    },
];

const HIGHLIGHTS: &[&str] = &["screenShareQuality", "uploadLimit", "maxMessageLength", "fuelAmount"];

pub(crate) fn percentage(n: i64, language: &str) -> String {
    match language {
        "tr" => format!("%{n}"),
        "de" | "fr" | "ru" | "uk" | "es" => format!("{n}\u{a0}%"),
        _ => format!("{n}%"),
    }
}

fn display(key: &str, value: &FeatureValue) -> String {
    match value {
        FeatureValue::Number(n) if key == "companionDiscountPercent" => percentage(*n, crate::i18n::language()),
        FeatureValue::Number(n) => locale_number(*n),
        FeatureValue::Text(text) => humanize_size(text),
        FeatureValue::Bool(included) => crate::i18n::tr(if *included {
            "subscription.comparison.included"
        } else {
            "subscription.comparison.notIncluded"
        })
        .to_owned(),
    }
}

pub(super) fn visible(feature: &PlanFeature) -> bool {
    match &feature.value {
        FeatureValue::Bool(b) => *b,
        FeatureValue::Number(n) => *n > 0,
        FeatureValue::Text(s) => !s.is_empty(),
    }
}

fn feature<'a>(plan: &'a SubscriptionPlan, key: &str) -> Option<&'a PlanFeature> {
    plan.features.iter().find(|f| f.key == key)
}

fn label(f: &PlanFeature) -> SharedString {
    SharedString::from(crate::i18n::tr_dynamic(&f.label))
}

pub(super) fn heading(text: SharedString) -> gpui::Div {
    div()
        .min_w_0()
        .whitespace_normal()
        .text_size(px(18.))
        .line_height(px(25.))
        .font(crate::theme::inter(FontWeight::SEMIBOLD))
        .text_color(Theme::text_primary())
        .child(text)
}

fn note(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .w_full()
        .min_w_0()
        .whitespace_normal()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(Theme::text_secondary())
        .child(text.into())
}

fn shop_line(item: &subscriptions::NexusShopItem) -> String {
    let name = crate::i18n::lookup(&format!("characters.items.{}", item.id))
        .map(str::to_owned)
        .unwrap_or_else(|| item.id.clone());
    let price = locale_number(item.price);
    if item.characters.is_empty() {
        format!("{name} · {price} Jubit")
    } else {
        format!("{name} · {price} Jubit ({})", item.characters.join(", "))
    }
}

fn hint_text(f: &PlanFeature, plan: &SubscriptionPlan) -> Option<String> {
    let mut hint = crate::i18n::lookup(&format!("subscription.perks.notes.{}", f.key))?.to_owned();
    if f.key == "exclusiveCompanionItems" && visible(f) {
        for item in &plan.exclusive_items {
            hint.push('\n');
            hint.push_str(&shop_line(item));
        }
    }
    Some(hint)
}

// The standard one-line tooltip would clip localized conditions in narrow panes.
fn perk_hint(hint: String) -> RichLabel {
    let hint = SharedString::from(hint);
    std::rc::Rc::new(move |window| {
        let width = (f32::from(window.viewport_size().width) - 16.).clamp(48., 320.);
        let height = 12. + crate::ui::wrapped_height(window, &hint, 13., 18., width - 24., FontWeight::MEDIUM);
        let bubble = div()
            .w(px(width))
            .h(px(height))
            .px(px(12.))
            .py(px(6.))
            .rounded(px(6.))
            .shadow_md()
            .bg(crate::theme::popup_surface())
            .text_color(Theme::text_primary())
            .text_size(px(13.))
            .line_height(px(18.))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .whitespace_normal()
            .child(hint.clone());
        (bubble.into_any_element(), width, height)
    })
}

fn with_hint(row: gpui::Div, f: &PlanFeature, plan: &SubscriptionPlan, prefix: &str) -> AnyElement {
    let Some(hint) = hint_text(f, plan) else {
        return row.into_any_element();
    };
    let id = SharedString::from(format!("nexus-{prefix}-{}", f.key));
    row.id(id.clone())
        .relative()
        .child(icon("icons/lucide-info.svg", 13., Theme::text_muted()))
        .rich_tooltip(id, label(f), Side::Top, perk_hint(hint))
        .into_any_element()
}

// The header, cells and backdrop share the original 170 px column. On narrow
// panes it shrinks along with the title column, keeping both values in view.
fn column() -> gpui::Div {
    div().w(gpui::relative(0.27)).max_w(px(170.)).flex_none().min_w_0()
}

fn value_cell(f: Option<&PlanFeature>, paid: bool) -> gpui::Div {
    let cell = column()
        .flex()
        .justify_center()
        .px(px(3.))
        .text_center()
        .whitespace_normal()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(if paid {
            Theme::text_primary()
        } else {
            Theme::text_secondary()
        })
        .font(crate::theme::tabular(crate::theme::inter(if paid {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })));
    match f {
        Some(PlanFeature {
            value: FeatureValue::Bool(enabled),
            ..
        }) => cell.child(if *enabled {
            icon("icons/lucide-check.svg", 16., Theme::text_primary())
        } else {
            icon("icons/lucide-x.svg", 16., alpha(Theme::text_muted(), 0.6))
        }),
        Some(f) => cell.child(display(&f.key, &f.value)),
        None => cell.child("—"),
    }
}

fn badge_icon(size: f32) -> gpui::Div {
    div()
        .size(px(size))
        .flex_none()
        .overflow_hidden()
        .rounded_full()
        .child(img(NEXUS_ICON).size(px(size)))
}

fn comparison_header(plan: &SubscriptionPlan, free: &SubscriptionPlan, current: Option<&str>) -> gpui::Div {
    let best = plan
        .pricing
        .iter()
        .map(|p| {
            let monthly = p
                .monthly_price
                .unwrap_or_else(|| (p.price as f64 / pricing_months(p) as f64).round() as i64);
            (monthly, p.currency.as_str())
        })
        .min_by_key(|(amount, _)| *amount);
    let free_price = format_price(0, best.map_or("TRY", |(_, currency)| currency), None);
    let paid_price = best
        .map(|(amount, currency)| {
            format!(
                "{}{}",
                format_price(amount, currency, None),
                tr("subscription.perMonth")
            )
        })
        .unwrap_or_else(|| "—".to_owned());
    let mut header = div()
        .w_full()
        .flex()
        .min_h(px(128.))
        .border_b_1()
        .border_color(Theme::border_default())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .pt(px(64.))
                .pb(px(20.))
                .pr(px(6.))
                .flex()
                .flex_col()
                .justify_end()
                .text_size(px(14.))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .whitespace_normal()
                .text_color(Theme::text_primary())
                .child(tr("subscription.comparison.features")),
        );
    for (p, paid, price) in [(free, false, free_price), (plan, true, paid_price)] {
        let title = if paid {
            SharedString::from(p.name.clone())
        } else {
            tr("subscription.free")
        };
        header = header.child(
            column()
                .debug_selector(|| {
                    if paid {
                        "nexus-paid-heading".to_owned()
                    } else {
                        "nexus-free-heading".to_owned()
                    }
                })
                .flex()
                .flex_col()
                .items_center()
                .px(px(3.))
                .pt(px(8.))
                .pb(px(20.))
                .text_center()
                .whitespace_normal()
                .when(paid, |d| {
                    d.child(
                        div()
                            .max_w_full()
                            .rounded_full()
                            .bg(Theme::accent_primary())
                            .px(px(9.))
                            .py(px(4.))
                            .text_size(px(10.))
                            .line_height(px(14.))
                            .text_color(Theme::text_on_accent())
                            .child(tr("subscription.comparison.recommended")),
                    )
                })
                .child(
                    div()
                        .mt_auto()
                        .pt(px(10.))
                        .min_w_0()
                        .max_w_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(8.))
                        .text_size(px(14.))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(Theme::text_primary())
                        .when(paid, |d| d.child(badge_icon(16.)))
                        .child(title),
                )
                .child(
                    div()
                        .mt(px(8.))
                        .text_size(px(12.))
                        .text_color(Theme::text_secondary())
                        .child(price),
                )
                .when(current == Some(p.id.as_str()), |d| {
                    d.child(
                        div()
                            .mt(px(4.))
                            .text_size(px(10.))
                            .text_color(Theme::text_muted())
                            .child(tr("subscription.currentPlan")),
                    )
                }),
        );
    }
    header
}

pub(super) fn table(plan: &SubscriptionPlan, free: Option<&SubscriptionPlan>, current: Option<&str>) -> AnyElement {
    let mut table = div().relative().w_full().min_w_0().flex().flex_col();
    if let Some(free) = free {
        let accent = Theme::accent_primary();
        let dark = Theme::is_dark();
        table = table
            .child(
                column()
                    .debug_selector(|| "nexus-column".to_owned())
                    .absolute()
                    .top(px(20.))
                    .bottom(px(0.))
                    .right(px(0.))
                    .rounded(px(16.))
                    .border_1()
                    .when(dark, |d| d.border_raised())
                    .border_color(alpha(accent, if dark { 0.44 } else { 0.25 }))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(alpha(accent, 0.10), 0.),
                        linear_color_stop(alpha(accent, 0.03), 1.),
                    )),
            )
            .child(comparison_header(plan, free, current));
    }
    for group in GROUPS {
        let mut rows = group
            .keys
            .iter()
            .filter_map(|key| feature(plan, key))
            .filter(|f| free.is_some() || visible(f))
            .peekable();
        if rows.peek().is_none() {
            continue;
        }
        table = table.child(
            div()
                .pt(px(36.))
                .pb(px(12.))
                .text_size(px(14.))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(Theme::text_primary())
                .child(tr(group.name)),
        );
        for f in rows {
            let mut title = div()
                .flex_1()
                .min_w_0()
                .pr(px(10.))
                .text_size(px(12.))
                .line_height(px(18.))
                .whitespace_normal()
                .text_color(Theme::text_secondary());
            if free.is_some() {
                let text = div()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(div().min_w_0().whitespace_normal().child(label(f)));
                title = title.child(with_hint(text, f, plan, "compare"));
                if f.key == "exclusiveCompanionItems" && visible(f) {
                    for item in &plan.exclusive_items {
                        title = title.child(note(shop_line(item)).mt(px(3.)));
                    }
                }
            } else {
                title = title.child(label(f));
                if let Some(hint) = hint_text(f, plan) {
                    title = title.child(note(hint).mt(px(4.)));
                }
            }
            let row = div()
                .debug_selector(|| f.key.clone())
                .w_full()
                .flex()
                .items_center()
                .py(px(12.))
                .border_b_1()
                .border_color(alpha(Theme::border_default(), 0.8))
                .child(title)
                .children(free.map(|p| value_cell(feature(p, &f.key), false)))
                .child(value_cell(Some(f), true).debug_selector(|| format!("nexus-paid-{}", f.key)));
            table = table.child(row);
        }
    }
    let Some(free) = free else {
        return table.into_any_element();
    };
    let count = plan
        .features
        .iter()
        .filter(|f| feature(free, &f.key).is_some_and(|other| other.value != f.value))
        .count()
        .to_string();
    let title = div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(badge_icon(24.))
                .child(heading(trf(
                    "subscription.comparison.title",
                    &[("plan", &plan.name), ("count", &count)],
                ))),
        )
        .child(
            note(trf("subscription.comparison.description", &[("plan", &plan.name)]))
                .max_w(px(512.))
                .text_color(Theme::text_muted()),
        );
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(20.))
        .child(title)
        .child(table)
        .into_any_element()
}

pub(super) fn order_features(plan: &SubscriptionPlan, expanded: bool) -> (gpui::Div, usize) {
    let highlights = HIGHLIGHTS
        .iter()
        .filter_map(|key| feature(plan, key))
        .filter(|f| visible(f));
    let others = plan
        .features
        .iter()
        .filter(|f| visible(f) && !HIGHLIGHTS.contains(&f.key.as_str()));
    let hidden = others.clone().count();
    let mut chips = div().w_full().min_w_0().flex().flex_wrap().gap(px(8.));
    for f in highlights.chain(others.take(if expanded { hidden } else { 0 })) {
        let mut chip = div()
            .max_w_full()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded_full()
            .bg(alpha(tw::white(), 0.05))
            .border_1()
            .border_color(alpha(tw::white(), 0.08))
            .px(px(12.))
            .py(px(6.))
            .text_size(px(12.))
            .line_height(px(18.))
            .text_color(Theme::text_secondary())
            .child(icon("icons/lucide-check.svg", 12., plan_accent(&plan.color)))
            .child(div().min_w_0().whitespace_normal().child(label(f)));
        if !matches!(f.value, FeatureValue::Bool(_)) {
            chip = chip.child(
                div()
                    .ml(px(2.))
                    .whitespace_normal()
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_primary())
                    .child(display(&f.key, &f.value)),
            );
        }
        chips = chips.child(
            div()
                .debug_selector(|| f.key.clone())
                .min_w_0()
                .max_w_full()
                .child(with_hint(chip, f, plan, "chip")),
        );
    }
    (chips, hidden)
}

impl HomeView {
    pub(super) fn nexus_fallback(&self, cx: &mut Context<Self>) -> AnyElement {
        if !matches!(self.nexus.as_ref().map(|s| &s.plans), Some(Fetch::Failed(_))) {
            return self.nexus_skeleton();
        }
        div()
            .w_full()
            .p(px(16.))
            .rounded(px(12.))
            .bg(Theme::surface_raised())
            .child(note(tr("subscription.checkout.planNotFound")))
            .child(
                div()
                    .id("nexus-retry")
                    .mt(px(10.))
                    .cursor_pointer()
                    .text_color(Theme::accent_primary_text())
                    .child(tr("common.retry"))
                    .on_click(cx.listener(|this, _, _, cx| this.load_nexus(cx))),
            )
            .into_any_element()
    }

    pub(super) fn nexus_packages(
        &mut self,
        plans: &[SubscriptionPlan],
        current: Option<&UserSubscription>,
        embedded: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let grid = self.nexus_package_grid(plans, current, cx);
        let plan = plans
            .iter()
            .find(|p| p.id == "nexus")
            .or_else(|| plans.iter().find(|p| p.tier == Tier::Pro && p.id != "nexus-test"));
        let free = plans.iter().find(|p| p.tier == Tier::Free);
        let current = current.filter(|s| is_active(s)).map(|s| s.plan_id.as_str());
        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(if embedded { 48. } else { 40. }))
            .child(grid)
            .children(plan.filter(|p| !p.features.is_empty()).map(|p| table(p, free, current)))
            .into_any_element()
    }
    pub(super) fn nexus_summary(&self, plan: &SubscriptionPlan, expanded: bool, cx: &mut Context<Self>) -> AnyElement {
        let (mut chips, hidden) = order_features(plan, expanded);
        if !expanded && hidden > 0 {
            chips = chips.child(
                div()
                    .id("nexus-more-features")
                    .rounded_full()
                    .bg(alpha(tw::white(), 0.03))
                    .border_1()
                    .border_color(alpha(tw::white(), 0.06))
                    .px(px(12.))
                    .py(px(6.))
                    .text_size(px(12.))
                    .text_color(Theme::text_muted())
                    .cursor_pointer()
                    .hover(|s| s.bg(alpha(tw::white(), 0.06)).text_color(Theme::text_secondary()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(state) = this.nexus.as_mut() {
                            state.features_expanded = true;
                            cx.notify();
                        }
                    }))
                    .child(format!(
                        "+{hidden} {}",
                        crate::i18n::tr("subscription.checkout.moreFeatures")
                    )),
            );
        }
        chips.into_any_element()
    }
}
