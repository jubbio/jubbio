//! The Jubbio Nexus subscription page (React `NexusContent.tsx` / `NexusModal.tsx`, which both
//! render the same `subscription/*` building blocks: `PackageGrid`+`PlanCard`, `ComparisonTable`,
//! `SubscriptionManageView`, `NexusSkeleton`, and the `CheckoutPlaceholder` summary). React is the
//! single source of truth; the Slint client is the secondary reference.
//!
//! Entry point: the sidebar "Nexus" row (`sidebar.rs`) opens this page in-app (React
//! navigates to `/app/nexus`). The page shares the home sidebar with friends and tasks.
//!
//! PAYMENT: the catalog, the status, gift codes and cancellation are the real calls. Paying never happens in the
//! app (the web client does the same on the desktop): the buy key opens the web checkout in the browser
//! (`checkout.rs`) and `jubbio://checkout/success` brings the person back. No card data is handled here.
use crate::home::{Fetch, HomeView};
use crate::input::TextInput;
use crate::rest::subscriptions::{self, ApiPlan, ApiPlanInterval, ApiSubscriptionSource, ApiSubscriptionStatus};
use crate::theme::{alpha, tw, Theme};
use crate::ui::icon;
use gpui::{
    div, img, linear_color_stop, linear_gradient, prelude::*, px, AnyElement, Context, Entity, FontWeight,
    ScrollHandle, SharedString, Window,
};

const MAX_CONTENT_W: f32 = 1024.0; // React `max-w-5xl` (64rem).
const NEXUS_ICON: &str = "icons/nexus.png";
const HUD_TOP: f32 = 24.0;
const HUD_HEIGHT: f32 = 44.0;

pub(crate) mod checkout;
pub(crate) mod hero;
mod settings;

// ---------------------------------------------------------------------------
// Domain model (React `src/types/subscription.ts`).
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct PlanFeature {
    pub key: String,
    /// i18n label key (`subscription.feature.<key>`).
    pub label: String,
    pub value: FeatureValue,
}

#[derive(Clone, PartialEq)]
pub enum FeatureValue {
    Bool(bool),
    Number(i64),
    Text(String),
}

#[derive(Clone)]
pub struct PlanPricing {
    pub id: String,
    pub backend_id: i64,
    pub interval: Interval,
    pub interval_count: i64,
    pub is_onetime: bool,
    pub available: bool,
    /// Price in minor units (kuruş/cents).
    pub price: i64,
    pub monthly_price: Option<i64>,
    pub currency: String,
    pub discount_percentage: Option<i64>,
    pub formatted_price: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Interval {
    Monthly,
    Yearly,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    Free,
    Plus,
    Pro,
}

#[derive(Clone)]
pub struct SubscriptionPlan {
    pub id: String,
    pub name: String,
    pub tier: Tier,
    /// i18n description key (`subscription.<tier>Desc`).
    pub description: String,
    pub features: Vec<PlanFeature>,
    pub pricing: Vec<PlanPricing>,
    /// `emerald` / `violet` / `slate` (drives the accent, like React `colorConfig`).
    pub color: String,
}

#[derive(Clone)]
pub struct UserSubscription {
    pub plan_id: String,
    pub pricing_id: String,
    pub plan: SubscriptionPlan,
    pub status: SubStatus,
    pub source: Option<SubSource>,
    pub current_period_start: String,
    pub current_period_end: String,
    pub auto_renew: Option<bool>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SubStatus {
    Active,
    Cancelled,
    Expired,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SubSource {
    Iyzico,
    Gift,
    GiftPurchase,
    Admin,
    Free,
    GooglePlay,
    AppStore,
}

/// Which sub-page of the Nexus flow is open (React `SubscriptionView`).
#[derive(Clone, PartialEq, Eq)]
pub enum NexusView {
    Plans,
    /// Checkout for a plan + pricing id, with a gift flag.
    Checkout {
        plan_id: String,
        pricing_id: String,
        is_gift: bool,
    },
    Manage,
}

// ---------------------------------------------------------------------------
// Utils (React `src/utils/subscription.ts`).
// ---------------------------------------------------------------------------

/// React `getPricingMonths`.
pub fn pricing_months(pricing: &PlanPricing) -> i64 {
    (if pricing.interval == Interval::Yearly { 12 } else { 1 }) * pricing.interval_count.max(1)
}

/// React `getPricingForMonths`.
pub fn pricing_for_months(plan: &SubscriptionPlan, months: i64) -> Option<&PlanPricing> {
    plan.pricing.iter().find(|p| pricing_months(p) == months)
}

/// React `getSubscriptionMonths` (pricing match, else day-based estimate).
fn subscription_months(sub: &UserSubscription) -> i64 {
    if let Some(p) = sub.plan.pricing.iter().find(|p| p.id == sub.pricing_id) {
        return pricing_months(p);
    }
    let days = (parse_ms(&sub.current_period_end) - parse_ms(&sub.current_period_start)) / 86_400_000.0;
    if !days.is_finite() || days <= 0.0 {
        return 1;
    }
    (days / 30.0).round().max(1.0) as i64
}

/// React `isSubscriptionActive`.
fn is_active(sub: &UserSubscription) -> bool {
    match sub.status {
        SubStatus::Active => true,
        SubStatus::Cancelled => !sub.current_period_end.is_empty() && parse_ms(&sub.current_period_end) > now_ms(),
        SubStatus::Expired => false,
    }
}

/// React `formatPrice` (minor units -> localized currency string). Handles negative amounts and
/// locale thousands/decimal separators like the web's `Intl.NumberFormat`.
pub fn format_price(price_minor: i64, currency: &str, formatted: Option<&str>) -> String {
    if let Some(f) = formatted {
        if !f.is_empty() {
            return f.to_owned();
        }
    }
    let upper = currency.to_uppercase();
    let symbol = match upper.as_str() {
        "TRY" => "₺",
        "USD" => "$",
        "EUR" => "€",
        "GBP" => "£",
        other => other,
    };
    if price_minor == 0 {
        return format!("{symbol}0");
    }
    let sign = if price_minor < 0 { "-" } else { "" };
    let abs = price_minor.unsigned_abs();
    let major = abs / 100;
    let minor = abs % 100;
    let (_, decimal) = locale_seps();
    format!(
        "{sign}{symbol}{}{decimal}{minor:02}",
        group_thousands(major)
    )
}

/// Locale thousand-group and decimal separators (web `Intl.NumberFormat` for the app language).
fn locale_seps() -> (char, char) {
    seps_for(crate::i18n::language())
}

fn seps_for(language: &str) -> (char, char) {
    match language {
        "en" => (',', '.'),
        "fr" => ('\u{202f}', ','),
        "ru" | "uk" | "pl" | "uz" => ('\u{a0}', ','),
        _ => ('.', ','),
    }
}

fn group_thousands(n: u64) -> String {
    group_thousands_with(n, locale_seps().0)
}

fn group_thousands_with(n: u64, sep: char) -> String {
    let digits = n.to_string();
    let len = digits.len();
    let mut out = String::with_capacity(len + len / 3);
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (len - index) % 3 == 0 {
            out.push(sep);
        }
        out.push(ch);
    }
    out
}

/// React `value.toLocaleString(locale)` for the comparison-table number cells.
pub(crate) fn locale_number(n: i64) -> String {
    if n < 0 {
        format!("-{}", group_thousands(n.unsigned_abs()))
    } else {
        group_thousands(n as u64)
    }
}

/// React `colorConfig` accent: `emerald` plan → emerald, `violet` → violet, `slate` → tertiary.
fn plan_accent(color: &str) -> gpui::Rgba {
    match color {
        "emerald" => tw::emerald_400(),
        "violet" => tw::violet_400(),
        "slate" => Theme::text_tertiary(),
        _ => Theme::accent_primary_text(),
    }
}

/// React `planColorConfig[color].iconBg`.
fn plan_icon_bg(color: &str) -> gpui::Rgba {
    match color {
        "emerald" => alpha(tw::emerald_500(), 0.15),
        "violet" => alpha(tw::violet_500(), 0.15),
        _ => alpha(Theme::surface_overlay(), 0.8),
    }
}

fn tr(key: &'static str) -> SharedString {
    SharedString::from(crate::i18n::tr(key))
}

fn trf(key: &str, args: &[(&str, &str)]) -> SharedString {
    SharedString::from(crate::i18n::format(key, args))
}

// ---------------------------------------------------------------------------
// API mapping (React `subscriptionStore.ts` `mapApiPlan` / `groupPlans`).
// ---------------------------------------------------------------------------

fn interval_of(api: &ApiPlan) -> Interval {
    match api.interval {
        Some(ApiPlanInterval::YEARLY) => Interval::Yearly,
        _ => Interval::Monthly,
    }
}

fn base_slug(slug: &str) -> String {
    for suffix in ["-monthly", "-quarterly", "-yearly"] {
        if let Some(stripped) = slug.strip_suffix(suffix) {
            return stripped.to_owned();
        }
    }
    slug.to_owned()
}

fn minor_units(price: f64) -> i64 {
    (price * 100.0).round() as i64
}

fn plan_color(base: &str) -> String {
    match base {
        "nexus-basic" => "emerald",
        "free" => "slate",
        _ => "violet",
    }
    .to_owned()
}

fn plan_tier(base: &str) -> Tier {
    match base {
        "free" => Tier::Free,
        "nexus-basic" => Tier::Plus,
        _ => Tier::Pro,
    }
}

fn tier_desc(tier: Tier) -> String {
    match tier {
        Tier::Free => "subscription.freeDesc",
        Tier::Plus => "subscription.plusDesc",
        Tier::Pro => "subscription.proDesc",
    }
    .to_owned()
}

fn feature_list(features: &std::collections::HashMap<String, serde_json::Value>) -> Vec<PlanFeature> {
    let mut list: Vec<PlanFeature> = features
        .iter()
        .map(|(key, value)| PlanFeature {
            key: key.clone(),
            label: format!("subscription.feature.{key}"),
            value: feature_value(value),
        })
        .collect();
    // HashMap has no stable order; sort by key so the comparison table and feature chips are stable.
    list.sort_by(|a, b| a.key.cmp(&b.key));
    list
}

fn feature_value(value: &serde_json::Value) -> FeatureValue {
    if let Some(b) = value.as_bool() {
        FeatureValue::Bool(b)
    } else if let Some(n) = value.as_i64() {
        FeatureValue::Number(n)
    } else if let Some(f) = value.as_f64() {
        FeatureValue::Number(f.round() as i64)
    } else {
        FeatureValue::Text(value.as_str().unwrap_or_default().to_owned())
    }
}

fn pricing_from(api: &ApiPlan) -> Option<PlanPricing> {
    let base = base_slug(&api.slug);
    if base == "free" {
        return None;
    }
    let price = minor_units(api.price);
    if api.price == 0.0 && api.formatted_price.is_none() {
        // A paid plan with no price yet — React keeps `pricing` empty in that case.
    }
    if price < 0 {
        return None;
    }
    Some(PlanPricing {
        id: api.slug.clone(),
        backend_id: api.id,
        interval: interval_of(api),
        interval_count: api.interval_count.unwrap_or(1).max(1),
        is_onetime: api.is_onetime.unwrap_or(false),
        available: true, // React: iyzico ref check removed; backend validates.
        price,
        monthly_price: api
            .monthly_price
            .as_ref()
            .and_then(|s| s.parse::<f64>().ok())
            .map(minor_units),
        currency: if api.currency.is_empty() {
            "USD".to_owned()
        } else {
            api.currency.clone()
        },
        discount_percentage: None,
        formatted_price: api.formatted_price.clone(),
    })
}

/// React `groupPlans`: merge the monthly/yearly/quarterly rows of the same base slug into one plan,
/// then compute per-package discount vs the 1-month price, and sort free→nexus→nexus-basic.
fn group_plans(api_plans: &[ApiPlan]) -> Vec<SubscriptionPlan> {
    use std::collections::HashMap;
    let mut map: HashMap<String, SubscriptionPlan> = HashMap::new();
    let mut order: Vec<String> = Vec::new();

    for api in api_plans {
        if !api.is_active {
            continue;
        }
        let base = base_slug(&api.slug);
        let is_free = base == "free";
        let tier = plan_tier(&base);
        let entry = map.entry(base.clone()).or_insert_with(|| {
            order.push(base.clone());
            SubscriptionPlan {
                id: if is_free { "free".to_owned() } else { base.clone() },
                name: api.name.clone(),
                tier,
                description: tier_desc(tier),
                features: feature_list(&api.features),
                pricing: Vec::new(),
                color: plan_color(&base),
            }
        });
        if let Some(pricing) = pricing_from(api) {
            entry.pricing.push(pricing);
        }
        // Keep the richer feature set (React merges toward more features).
        let candidate = feature_list(&api.features);
        if candidate.len() > entry.features.len() {
            entry.features = candidate;
        }
    }

    // Per-package discount vs the 1-month price (React loop).
    for plan in map.values_mut() {
        let monthly = plan
            .pricing
            .iter()
            .find(|p| p.interval == Interval::Monthly && p.interval_count == 1)
            .map(|p| (p.price, p.currency.clone()));
        let Some((monthly_price, monthly_currency)) = monthly else {
            continue;
        };
        if monthly_price <= 0 {
            continue;
        }
        for pricing in &mut plan.pricing {
            let months = pricing_months(pricing);
            let full = monthly_price * months;
            if months > 1 && pricing.currency == monthly_currency && pricing.price < full {
                pricing.discount_percentage = Some(((1.0 - pricing.price as f64 / full as f64) * 100.0).floor() as i64);
            }
        }
    }

    // Sort: free (0), nexus (1), nexus-basic (2), else 9 — React `order`.
    let rank = |id: &str| match id {
        "free" => 0,
        "nexus" => 1,
        "nexus-basic" => 2,
        _ => 9,
    };
    let mut plans: Vec<SubscriptionPlan> = order.into_iter().filter_map(|k| map.remove(&k)).collect();
    plans.sort_by_key(|p| rank(&p.id));
    plans
}

fn map_source(source: &ApiSubscriptionSource) -> SubSource {
    match source {
        ApiSubscriptionSource::Iyzico => SubSource::Iyzico,
        ApiSubscriptionSource::Gift => SubSource::Gift,
        ApiSubscriptionSource::GiftPurchase => SubSource::GiftPurchase,
        ApiSubscriptionSource::Admin => SubSource::Admin,
        ApiSubscriptionSource::Free => SubSource::Free,
        ApiSubscriptionSource::GooglePlay => SubSource::GooglePlay,
        ApiSubscriptionSource::AppStore => SubSource::AppStore,
        ApiSubscriptionSource::Other => SubSource::Iyzico,
    }
}

fn map_status(status: &ApiSubscriptionStatus) -> SubStatus {
    match status {
        ApiSubscriptionStatus::Active => SubStatus::Active,
        ApiSubscriptionStatus::Cancelled => SubStatus::Cancelled,
        ApiSubscriptionStatus::Expired | ApiSubscriptionStatus::Other => SubStatus::Expired,
    }
}

/// React `fetchSubscriptionStatus`: resolve the active subscription to a known plan from the
/// catalog so the manage view has plan name / color / pricing.
fn map_subscription(api: &subscriptions::ApiSubscription, plans: &[SubscriptionPlan]) -> Option<UserSubscription> {
    let base = base_slug(&api.plan.slug);
    let plan = plans
        .iter()
        .find(|p| p.id == base)
        .or_else(|| plans.iter().find(|p| p.name == api.plan.name))?
        .clone();
    let pricing_id = plan
        .pricing
        .iter()
        .find(|p| p.backend_id == api.plan.id)
        .map(|p| p.id.clone())
        .unwrap_or_default();
    Some(UserSubscription {
        plan_id: plan.id.clone(),
        pricing_id,
        plan,
        status: map_status(&api.status),
        source: Some(map_source(&api.source)),
        current_period_start: api.current_period_start.clone(),
        current_period_end: api.current_period_end.clone(),
        auto_renew: api.auto_renew,
    })
}

// ---------------------------------------------------------------------------
// State + open / load (GET only).
// ---------------------------------------------------------------------------

pub struct NexusState {
    pub plans: Fetch<Vec<SubscriptionPlan>>,
    pub current: Option<UserSubscription>,
    pub view: NexusView,
    pub scroll: ScrollHandle,
    /// Bumped on open so a late response from a previous open is dropped.
    pub epoch: u64,
    /// Cancel-confirm dialog shown in the manage view (React `showCancelDialog`).
    pub cancel_confirm: bool,
    /// Gift-code popover (React `showGiftCode`).
    pub gift_open: bool,
    pub gift_code: Entity<TextInput>,
    pub redeem_code: Entity<TextInput>,
    /// Checkout feature chips expanded past the first four (React `ExpandableFeatures`).
    pub features_expanded: bool,
    /// The "what this purchase adds" dialog of `PrepaidNexusDialog`.
    pub prepaid_open: bool,
    pub checkout_error: Option<String>,
    /// `GiftRecipientPicker`: the chosen friend, the username tab, the two inputs.
    pub gift_recipient: Option<(i64, String)>,
    pub gift_by_username: bool,
    pub gift_search: Entity<TextInput>,
    pub gift_username: Entity<TextInput>,
    /// The gift-code row of the settings page (`giftOpen`).
    pub settings_gift_open: bool,
}

impl HomeView {
    /// Account-wide Nexus access. All local feature gates use this store, never the login snapshot.
    pub(crate) fn has_nexus(&self) -> bool {
        Self::nexus_active(self.stores.subscription.as_ref())
    }

    /// The banner can use a cached value for display. Access checks always call has_nexus.
    pub(crate) fn nexus_active(subscription: Option<&serde_json::Value>) -> bool {
        let Some(subscription) = subscription else { return false };
        let slug = subscription["plan"]["slug"]
            .as_str()
            .or_else(|| subscription["plan_id"].as_str())
            .or_else(|| subscription["planId"].as_str())
            .unwrap_or("");
        if slug == "free" { return false; }
        match subscription["status"].as_str() {
            Some("active") => true,
            Some("cancelled") => subscription["current_period_end"]
                .as_str()
                .or_else(|| subscription["currentPeriodEnd"].as_str())
                .and_then(|end| chrono::DateTime::parse_from_rfc3339(end).ok())
                .is_some_and(|end| end > chrono::Utc::now()),
            _ => false,
        }
    }

    /// Opens the Nexus page and loads the plan catalog + subscription status if not already open.
    /// Mutually exclusive with the other body pages, matching `open_store`.
    pub fn open_nexus(&mut self, cx: &mut Context<Self>) {
        self.message_ui.nexus_from_upload = false;
        self.message_ui.nexus_embedded = false;
        self.prepare_route(&crate::navigation::Route::Nexus, cx);
        self.ensure_nexus(cx);
        self.sync_gateway_subscriptions();
        cx.notify();
    }

    /// Whether the Nexus page itself is showing (the state also exists for the upload dialog and for the settings'
    /// Subscription tab, which must not open the page).
    pub(crate) fn nexus_page_open(&self) -> bool {
        self.nexus.is_some() && !self.message_ui.nexus_from_upload && !self.message_ui.nexus_embedded
    }

    pub(crate) fn open_upload_nexus(&mut self, cx: &mut Context<Self>) {
        self.message_ui.nexus_from_upload = true;
        self.ensure_nexus(cx);
        cx.notify();
    }

    pub(crate) fn close_upload_nexus(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.message_ui.nexus_from_upload { return false; }
        self.message_ui.nexus_from_upload = false;
        self.nexus = None;
        cx.notify();
        true
    }

    pub(crate) fn upload_nexus_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.message_ui.nexus_from_upload { return None; }
        let dismiss = cx.entity();
        let height = (f32::from(window.viewport_size().height) - 100.0).clamp(300.0, 800.0);
        let page = self.nexus_page(window, cx);
        Some(crate::ui::Dialog::new("upload-nexus").plain().max_width(960.0)
            .on_dismiss(move |_, cx| dismiss.update(cx, |this, cx| { this.close_upload_nexus(cx); }))
            .child(div().h(px(height)).w_full().child(page)).into_any_element())
    }

    fn ensure_nexus(&mut self, cx: &mut Context<Self>) {
        if self.nexus.is_none() {
            let gift_code = cx.new(|cx| {
                TextInput::new("GIFT-XXXX-XXXX", false, cx)
                    .with_text_size(14.0)
                    .with_colors(Theme::text_primary(), Theme::text_muted())
            });
            let redeem_code = cx.new(|cx| {
                TextInput::new(
                    crate::i18n::tr("subscription.giftCodePlaceholder"),
                    false,
                    cx,
                )
                .with_text_size(14.0)
                .with_colors(Theme::text_primary(), Theme::text_muted())
            });
            let gift_search = cx.new(|cx| {
                TextInput::new(crate::i18n::tr("subscription.gift.searchFriends"), false, cx)
                    .with_text_size(14.0)
                    .with_colors(Theme::text_primary(), Theme::text_muted())
            });
            let gift_username = cx.new(|cx| {
                TextInput::new(crate::i18n::tr("subscription.giftRecipientPlaceholder"), false, cx)
                    .with_text_size(14.0)
                    .with_colors(Theme::text_primary(), Theme::text_muted())
            });
            cx.subscribe(&gift_search, |_, _, _: &crate::input::Edited, cx| cx.notify()).detach();
            // typing a username drops the friend that was picked (`setGiftRecipientUserId(null)`)
            cx.subscribe(&gift_username, |this, _, _: &crate::input::Edited, cx| {
                if let Some(state) = this.nexus.as_mut() {
                    state.gift_recipient = None;
                }
                cx.notify();
            })
            .detach();
            self.nexus = Some(NexusState {
                plans: Fetch::Loading,
                current: None,
                view: NexusView::Plans,
                scroll: ScrollHandle::new(),
                epoch: 0,
                cancel_confirm: false,
                gift_open: false,
                gift_code,
                redeem_code,
                features_expanded: false,
                prepaid_open: false,
                checkout_error: None,
                gift_recipient: None,
                gift_by_username: false,
                gift_search,
                gift_username,
                settings_gift_open: false,
            });
            self.load_nexus(cx);
        }
    }

    /// React mount effect: `fetchPlans()` then `fetchSubscriptionStatus()` (both GET, read-only).
    fn load_nexus(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let generation = self.realtime.generation;
        let previous = self.stores.subscription.clone();
        let epoch = {
            let Some(state) = self.nexus.as_mut() else { return };
            state.epoch = crate::navigation::next_request_epoch();
            state.plans = Fetch::Loading;
            state.epoch
        };
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            let plans = subscriptions::get_plans(&api, None)?;
            let status = subscriptions::get_subscription_status(&api).ok();
            Ok::<_, crate::app_api::ApiError>((plans, status))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.nexus.as_mut() else { return };
                if state.epoch != epoch {
                    return;
                }
                match result {
                    Ok((plans_resp, status)) => {
                        // Keep settings/upload/emoji gates in sync with the subscription page.
                        // A newer gateway update takes precedence over this REST response.
                        if this.realtime.generation == generation && this.stores.subscription == previous {
                            if let Some(status) = &status {
                                this.stores.subscription = status.subscription.as_ref().and_then(|sub| serde_json::to_value(sub).ok());
                            }
                        }
                        // `getPlans` returns the raw `ApiPlan` catalog; group it like the store.
                        let api_plans: Vec<ApiPlan> = plans_resp.plans.into_iter().map(plans_item_to_api).collect();
                        let plans = group_plans(&api_plans);
                        state.current = status
                            .and_then(|s| s.subscription)
                            .and_then(|sub| map_subscription(&sub, &plans))
                            .filter(|sub| is_active(sub) || matches!(sub.status, SubStatus::Cancelled));
                        state.view = if state.current.is_some() {
                            NexusView::Manage
                        } else {
                            NexusView::Plans
                        };
                        state.plans = Fetch::Ready(plans);
                    }
                    Err(error) => state.plans = Fetch::Failed(error.message),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// React `redeemGiftCode`: redeem, then refetch the status (the store awaits
    /// `fetchSubscriptionStatus`). Failures leave the view untouched.
    fn redeem_gift(&mut self, code: &str, close_popover: bool, cx: &mut Context<Self>) {
        let code = code.trim().to_owned();
        if code.is_empty() {
            return;
        }
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let (epoch, plans, input) = {
            let Some(state) = self.nexus.as_ref() else { return };
            let Fetch::Ready(plans) = &state.plans else { return };
            let input = if close_popover {
                state.gift_code.clone()
            } else {
                state.redeem_code.clone()
            };
            (state.epoch, plans.clone(), input)
        };
        let generation = self.realtime.generation;
        let previous = self.stores.subscription.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            subscriptions::redeem_gift_code(&api, &code)?;
            Ok::<_, crate::app_api::ApiError>(subscriptions::get_subscription_status(&api).ok())
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation { return; }
                let Ok(status) = result else { return };
                if this.stores.subscription == previous {
                    if let Some(status) = &status {
                        this.stores.subscription = status.subscription.as_ref().and_then(|sub| serde_json::to_value(sub).ok());
                    }
                }
                if status.is_none() { this.refresh_subscription_status(cx); }
                // Updating the account store must not depend on the gift dialog staying open.
                cx.notify();
                let Some(state) = this.nexus.as_mut() else { return };
                if state.epoch != epoch {
                    return;
                }
                if let Some(sub) = status
                    .and_then(|s| s.subscription)
                    .and_then(|sub| map_subscription(&sub, &plans))
                {
                    state.current = Some(sub);
                    state.view = NexusView::Manage;
                }
                if close_popover {
                    state.gift_open = false;
                    state.settings_gift_open = false;
                }
                input.update(cx, |input, cx| input.clear(cx));
                cx.notify();
            });
        })
        .detach();
    }

    /// Update the shared account status as well as the subscription page after cancellation.
    fn cancel_nexus_subscription(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let Some(epoch) = self.nexus.as_ref().map(|state| state.epoch) else {
            return;
        };
        let generation = self.realtime.generation;
        let previous = self.stores.subscription.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            subscriptions::cancel_subscription(&api, None)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation || result.is_err() { return; }
                if this.stores.subscription == previous {
                    if let Some(subscription) = this.stores.subscription.as_mut() {
                        subscription["status"] = serde_json::json!("cancelled");
                        subscription["autoRenew"] = serde_json::json!(false);
                    }
                }
                this.refresh_subscription_status(cx);
                cx.notify();
                let Some(state) = this.nexus.as_mut() else { return };
                if state.epoch != epoch {
                    return;
                }
                if let Some(sub) = state.current.as_mut() {
                    sub.status = SubStatus::Cancelled;
                }
                cx.notify();
            });
        })
        .detach();
    }
}

/// `getPlans` deserializes into `GetPlansResponsePlansItem` (a flattened shape); bridge it back to
/// the `ApiPlan` struct the grouping expects. Only the fields the mapping reads are carried.
fn plans_item_to_api(item: subscriptions::GetPlansResponsePlansItem) -> ApiPlan {
    let mut features = std::collections::HashMap::new();
    let f = &item.features;
    features.insert("profileBanner".into(), serde_json::Value::Bool(f.profile_banner));
    features.insert("serverProfile".into(), serde_json::Value::Bool(f.server_profile));
    features.insert("crossGuildEmoji".into(), serde_json::Value::Bool(f.cross_guild_emoji));
    features.insert("badge".into(), serde_json::Value::Bool(f.badge));
    features.insert("customTheme".into(), serde_json::Value::Bool(f.custom_theme));
    features.insert("profileTheme".into(), serde_json::Value::Bool(f.profile_theme));
    features.insert("animatedAvatar".into(), serde_json::Value::Bool(f.animated_avatar));
    features.insert("uploadLimit".into(), serde_json::Value::String(f.upload_limit.clone()));
    features.insert("maxGuilds".into(), serde_json::json!(f.max_guilds));
    features.insert("maxOwnedGuilds".into(), serde_json::json!(f.max_owned_guilds));
    features.insert("maxDMs".into(), serde_json::json!(f.max_d_ms));
    features.insert("maxMessageLength".into(), serde_json::json!(f.max_message_length));
    features.insert("emojiSlots".into(), serde_json::json!(f.emoji_slots));
    features.insert("fuelAmount".into(), serde_json::json!(f.fuel_amount));
    ApiPlan {
        id: item.id,
        name: item.name,
        slug: item.slug,
        description: item.description,
        // `GetPlansResponsePlansItem.price` is an integer in major units from the catalog endpoint
        // (React multiplies by 100). Keep it as-is; `minor_units` applies the ×100.
        price: item.price as f64,
        currency: item.currency,
        interval: Some(match item.interval.to_uppercase().as_str() {
            "YEARLY" => ApiPlanInterval::YEARLY,
            _ => ApiPlanInterval::MONTHLY,
        }),
        interval_count: Some(item.interval_count),
        is_onetime: Some(item.is_onetime),
        is_active: item.is_active,
        monthly_price: (item.monthly_price != 0.0).then(|| item.monthly_price.to_string()),
        features,
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------
// Render.
// ---------------------------------------------------------------------------

impl HomeView {
    pub fn nexus_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (view, plans, current) = {
            let Some(state) = self.nexus.as_ref() else {
                return div().into_any_element();
            };
            let plans = match &state.plans {
                Fetch::Ready(plans) => Some(plans.clone()),
                _ => None,
            };
            (state.view.clone(), plans, state.current.clone())
        };

        let body: AnyElement = match &view {
            NexusView::Checkout {
                plan_id,
                pricing_id,
                is_gift,
            } => {
                let found = plans.as_ref().and_then(|plans| {
                    let plan = plans.iter().find(|p| &p.id == plan_id)?;
                    let pricing = plan.pricing.iter().find(|p| &p.id == pricing_id)?;
                    Some((plan.clone(), pricing.clone()))
                });
                if let Some((plan, pricing)) = found {
                    self.nexus_checkout(&plan, &pricing, *is_gift, cx)
                } else {
                    // Fallback to plans if the selection vanished.
                    self.nexus_plans(plans.as_deref(), current.as_ref(), window, cx)
                }
            }
            NexusView::Manage => {
                if let Some(sub) = current.clone() {
                    self.nexus_manage(&sub, cx)
                } else {
                    self.nexus_plans(plans.as_deref(), current.as_ref(), window, cx)
                }
            }
            NexusView::Plans => self.nexus_plans(plans.as_deref(), current.as_ref(), window, cx),
        };

        // React: back pill only outside the default view, or to the manage view when a
        // subscription exists.
        let back: Option<(SharedString, NexusView)> = match &view {
            NexusView::Plans if current.is_some() => {
                Some((tr("subscription.backToManage"), NexusView::Manage))
            }
            NexusView::Plans => None,
            _ => Some((tr("nexus.backToPlans"), NexusView::Plans)),
        };
        let hud = self.nexus_hud(back, cx);
        let popover = self.nexus_gift_popover(cx);
        let prepaid = self.nexus_prepaid_dialog(cx);

        let scroll = self.nexus.as_ref().map(|s| s.scroll.clone()).unwrap_or_default();
        let column = div()
            .id("nexus-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .bg(Theme::surface_base())
            .flex()
            .flex_col()
            .child(body);

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .relative()
            .bg(Theme::surface_base())
            .child(column)
            .children(popover)
            .child(hud)
            .children(prepaid)
            .child(crate::ui::scrollbar::div_scrollbar("nexus-scrollbar", &scroll))
            .into_any_element()
    }

    /// The top HUD: fixed badge, optional back pill and the gift-code button (React
    /// `NexusContent` fixed header). Rendered above the scrolling column so it never scrolls.
    fn nexus_hud(&self, back: Option<(SharedString, NexusView)>, cx: &mut Context<Self>) -> AnyElement {
        let icon_size = HUD_HEIGHT / 2.0;
        let badge = div()
            .absolute()
            .top(px(HUD_TOP))
            .left(px(24.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .h(px(HUD_HEIGHT))
            .pl(px(10.0))
            .pr(px(16.0))
            .rounded_full()
            .bg(alpha(tw::black(), 0.4))
            .border_1()
            .border_color(alpha(tw::white(), 0.1))
            .child(
                div()
                    .size(px(icon_size))
                    .flex_none()
                    .overflow_hidden()
                    .rounded_full()
                    .child(img(NEXUS_ICON).size(px(icon_size))),
            )
            .child(
                div()
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(alpha(tw::white(), 0.9))
                    .child("Jubbio Nexus"),
            );

        let back = back.map(|(label, target)| {
            div()
                .id("nexus-back")
                .absolute()
                .top(px(HUD_TOP))
                .left(px(208.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .h(px(HUD_HEIGHT))
                .px(px(12.0))
                .rounded_full()
                .bg(alpha(tw::black(), 0.4))
                .border_1()
                .border_color(alpha(tw::white(), 0.1))
                .text_size(px(12.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(alpha(tw::white(), 0.7))
                .cursor_pointer()
                .hover(|s| s.bg(alpha(tw::black(), 0.6)).text_color(tw::white()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.nexus_set_view(target.clone(), cx);
                }))
                .child(icon("icons/lucide-arrow-left.svg", icon_size, alpha(tw::white(), 0.7)))
                .child(label)
        });

        let gift_open = self.nexus.as_ref().map(|s| s.gift_open).unwrap_or(false);
        let (gift_bg, gift_border, gift_ink) = if gift_open {
            (alpha(tw::white(), 0.15), alpha(tw::white(), 0.2), tw::white())
        } else {
            (
                alpha(tw::black(), 0.4),
                alpha(tw::white(), 0.1),
                alpha(tw::white(), 0.7),
            )
        };
        let gift_button = div()
            .id("nexus-gift-toggle")
            .absolute()
            .top(px(HUD_TOP))
            .right(px(24.0))
            .size(px(HUD_HEIGHT))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(gift_bg)
            .border_1()
            .border_color(gift_border)
            .cursor_pointer()
            .hover(|s| {
                if gift_open {
                    s.bg(alpha(tw::white(), 0.15))
                } else {
                    s.bg(alpha(tw::black(), 0.6)).text_color(tw::white())
                }
            })
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(state) = this.nexus.as_mut() {
                    state.gift_open = !state.gift_open;
                    cx.notify();
                }
            }))
            .child(icon("icons/solar-gift-bold-duotone.svg", icon_size, gift_ink));

        div()
            .absolute()
            .inset_0()
            .child(badge)
            .children(back)
            .child(gift_button)
            .into_any_element()
    }

    /// Gift-code popover: full-page dimmer + the panel under the gift button (React
    /// `NexusContent` gift-code block).
    fn nexus_gift_popover(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.nexus.as_ref()?;
        if !state.gift_open {
            return None;
        }
        let input = state.gift_code.clone();

        let dimmer = div()
            .id("nexus-gift-dimmer")
            .absolute()
            .inset_0()
            .bg(alpha(tw::black(), 0.8))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(state) = this.nexus.as_mut() {
                    state.gift_open = false;
                    cx.notify();
                }
            }));

        let header = div()
            .px(px(16.0))
            .pt(px(16.0))
            .pb(px(12.0))
            .child(
                div()
                    .mb(px(4.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .size(px(32.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(8.0))
                            .bg(alpha(Theme::accent_primary(), 0.15))
                            .border_1()
                            .border_color(alpha(Theme::accent_primary(), 0.2))
                            .child(icon(
                                "icons/solar-gift-bold-duotone.svg",
                                16.0,
                                Theme::accent_primary_text(),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(tw::white())
                                    .child(tr("subscription.redeemGiftCode")),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(alpha(tw::white(), 0.4))
                                    .child(tr("subscription.giftCodeHint")),
                            ),
                    ),
            );

        let submit = div()
            .id("nexus-gift-submit")
            .size(px(40.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.0))
            .bg(Theme::accent_primary())
            .cursor_pointer()
            .hover(|s| s.bg(Theme::accent_primary_hover()))
            .on_click(cx.listener({
                let input = input.clone();
                move |this, _, _, cx| {
                    let code = input.read(cx).text().to_owned();
                    this.redeem_gift(&code, true, cx);
                }
            }))
            .child(icon(
                "icons/lucide-arrow-right.svg",
                16.0,
                Theme::on_accent_button(),
            ));

        let body = div().px(px(16.0)).pb(px(16.0)).child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h(px(40.0))
                        .flex()
                        .items_center()
                        .px(px(12.0))
                        .rounded(px(8.0))
                        .bg(alpha(tw::white(), 0.06))
                        .border_1()
                        .border_color(alpha(tw::white(), 0.08))
                        .child(input),
                )
                .child(submit),
        );

        let panel = div()
            .id("nexus-gift-panel")
            .absolute()
            .top(px(HUD_TOP + HUD_HEIGHT + 8.0))
            .right(px(24.0))
            .w(px(320.0))
            .rounded(px(12.0))
            .bg(tw::black())
            .border_1()
            .border_raised()
            .border_color(tw::gray_700())
            // Swallow clicks so they do not reach the dimmer behind the panel.
            .on_click(cx.listener(|_this, _, _, _cx| {}))
            .child(header)
            .child(body);

        Some(div().absolute().inset_0().child(dimmer).child(panel).into_any_element())
    }

    fn nexus_set_view(&mut self, view: NexusView, cx: &mut Context<Self>) {
        if let Some(state) = self.nexus.as_mut() {
            state.view = view;
            state.cancel_confirm = false;
            cx.notify();
        }
    }

    /// The plans view: hero + package grid + comparison table (React default view).
    fn nexus_plans(
        &mut self,
        plans: Option<&[SubscriptionPlan]>,
        current: Option<&UserSubscription>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let accent = Theme::accent_primary();
        // React's md/lg media queries use the window width, rather than the sidebar's width.
        let viewport_width = f32::from(window.viewport_size().width);
        let medium = viewport_width >= 768.0;
        let headline_size = if viewport_width >= 1024.0 { 60.0 } else if medium { 48.0 } else { 30.0 };
        let padding_x = if medium { 48.0 } else { 32.0 };

        // Hero band: React's gradient is `color-mix(in oklch, accent 30%, black)` at the top. GPUI
        // gradients are sRGB, so the OKLCH mix is precomputed (accent #78E609 * 0.3 in OKLCH).
        // The middle stop (`accent 12% + surface-base`) is within 12/255 of the surface colour, so
        // the 2-stop gradient plus the bottom fade is visually identical.
        let hero = div()
            .relative()
            .w_full()
            .overflow_hidden()
            .bg(linear_gradient(
                180.0,
                linear_color_stop(gpui::rgba(0x102800FF), 0.0),
                linear_color_stop(Theme::surface_base(), 1.0),
            ))
            // Faint Nexus watermarks (React rotates them; GPUI's raster image cannot rotate).
            .child(
                div()
                    .absolute()
                    .top(gpui::relative(0.12))
                    .left(gpui::relative(0.03))
                    .opacity(0.08)
                    .child(img(NEXUS_ICON).size(px(208.0))),
            )
            .child(
                div()
                    .absolute()
                    .bottom(gpui::relative(0.15))
                    .right(gpui::relative(0.05))
                    .opacity(0.05)
                    .child(img(NEXUS_ICON).size(px(160.0))),
            )
            // Bottom fade into the page surface.
            .child(
                div()
                    .absolute()
                    .bottom(px(0.0))
                    .left(px(0.0))
                    .right(px(0.0))
                    .h(px(160.0))
                    .bg(linear_gradient(
                        0.0,
                        linear_color_stop(Theme::surface_base(), 0.0),
                        linear_color_stop(alpha(Theme::surface_base(), 0.0), 1.0),
                    )),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .max_w(px(MAX_CONTENT_W))
                    .mx_auto()
                    .px(px(padding_x))
                    .pt(px(if medium { 112.0 } else { 96.0 }))
                    .pb(px(if medium { 80.0 } else { 64.0 }))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .w_full()
                            .mb(px(if medium { 48.0 } else { 40.0 }))
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(hero::heading(tr("nexus.heroHeadline"), headline_size, None))
                            .child(hero::heading(tr("nexus.heroAccent"), headline_size, Some(accent.into())))
                            .child(
                                div()
                                    .mt(px(16.0))
                                    // `max-w-lg mx-auto`: an exact width, so the text wraps inside it and is centred in it
                                    .w(px((self.viewport_w - 2.0 * padding_x).clamp(200.0, 512.0)))
                                    .flex_none()
                                    .whitespace_normal()
                                    .text_center()
                                    .font(crate::theme::inter(FontWeight::NORMAL))
                                    .text_size(px(if medium { 16.0 } else { 14.0 }))
                                    .line_height(px(if medium { 24.0 } else { 21.0 }))
                                    .text_color(alpha(tw::white(), 0.5))
                                    .child(tr("nexus.heroDescription")),
                            ),
                    ),
            );

        let content: AnyElement = match plans {
            Some(plans) if !plans.is_empty() => {
                let grid = self.nexus_package_grid(plans, current, cx);
                let table = self.nexus_comparison_table(plans, current);
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(40.0))
                    .child(grid)
                    .children(table)
                    .into_any_element()
            }
            _ => self.nexus_skeleton(),
        };

        div()
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .child(hero)
            .child(
                div()
                    .w_full()
                    .max_w(px(MAX_CONTENT_W))
                    .mx_auto()
                    .px(px(padding_x))
                    .py(px(32.0))
                    .child(content),
            )
            .into_any_element()
    }

    /// React `PackageGrid` + `PlanCard`: the 1 / 3 / 12-month cards for the `nexus` (pro) plan.
    fn nexus_package_grid(
        &mut self,
        plans: &[SubscriptionPlan],
        current: Option<&UserSubscription>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(plan) = plans
            .iter()
            .find(|p| p.id == "nexus")
            .or_else(|| plans.iter().find(|p| p.tier == Tier::Pro))
        else {
            return div().into_any_element();
        };
        let plan = plan.clone();

        let active_sub = current.filter(|c| is_active(c) && c.plan_id == plan.id);

        let cards: Vec<AnyElement> = [1_i64, 3, 12]
            .into_iter()
            .map(|months| {
                let pricing = pricing_for_months(&plan, months).cloned();
                let is_current = active_sub.map(|c| subscription_months(c) == months).unwrap_or(false);
                let can_extend = current.map(|c| is_active(c) && c.plan_id != "free").unwrap_or(false);
                let is_popular = months == 12;
                self.nexus_plan_card(&plan, pricing, months, is_current, can_extend, is_popular, cx)
            })
            .collect();

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(tr("subscription.packages.title")),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(Theme::text_muted())
                            .child(tr("subscription.packages.description")),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .gap(px(20.0))
                    .children(cards.into_iter().map(|card| div().flex_1().min_w_0().child(card))),
            )
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn nexus_plan_card(
        &self,
        plan: &SubscriptionPlan,
        pricing: Option<PlanPricing>,
        months: i64,
        is_current: bool,
        can_extend: bool,
        is_popular: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let months_str = months.to_string();
        let duration = if months == 12 {
            tr("subscription.packages.year")
        } else {
            trf("subscription.packages.months", &[("count", &months_str)])
        };
        let unavailable = pricing.as_ref().map(|p| !p.available).unwrap_or(true);

        // Savings vs monthly (React PlanCard).
        let monthly_per_month = pricing_for_months(plan, 1).map(|p| p.monthly_price.unwrap_or(p.price));
        let current_per_month = pricing.as_ref().map(|p| {
            p.monthly_price
                .unwrap_or_else(|| (p.price as f64 / months as f64).round() as i64)
        });
        let savings_per_month = match (monthly_per_month, current_per_month) {
            (Some(m), Some(c)) if months > 1 => Some(m - c),
            _ => None,
        };
        let total_savings = savings_per_month.map(|s| s * months);

        let highlighted = is_popular || is_current;

        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .min_h(px(24.0))
            .mb(px(20.0))
            .child(
                div()
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .child(duration.clone()),
            )
            .when(is_current || is_popular, |b| {
                let label = if is_current {
                    tr("subscription.currentPlan")
                } else {
                    tr("subscription.packages.bestValue")
                };
                b.child(
                    div()
                        .px(px(8.0))
                        .py(px(2.0))
                        .rounded_full()
                        .bg(alpha(Theme::accent_primary(), 0.08))
                        .border_1()
                        .border_color(alpha(Theme::accent_primary(), 0.15))
                        .text_size(px(10.0))
                        .text_color(Theme::accent_primary_text())
                        .child(label),
                )
            });

        let price_block = {
            let per_month = pricing.as_ref().map(|p| {
                let value = p
                    .monthly_price
                    .unwrap_or_else(|| (p.price as f64 / months as f64).round() as i64);
                format_price(value, &p.currency, None)
            });
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_baseline()
                .gap_x(px(4.0))
                .child(
                    div()
                        .text_size(px(30.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(Theme::text_primary())
                        .child(
                            per_month
                                .map(SharedString::from)
                                .unwrap_or_else(|| SharedString::from("—")),
                        ),
                )
                .when(pricing.is_some(), |b| {
                    b.child(
                        div()
                            .text_size(px(12.0))
                            .text_color(Theme::text_muted())
                            .child(tr("subscription.perMonth")),
                    )
                })
        };

        let multiplier = if pricing.is_some() {
            trf("subscription.packages.multiplier", &[("count", &months_str)])
        } else {
            tr("subscription.packages.unavailable")
        };

        // Savings / no-commitment badge.
        let savings_badge: Option<AnyElement> = if let Some(total) = total_savings.filter(|t| *t > 0) {
            let currency = pricing.as_ref().map(|p| p.currency.clone()).unwrap_or_default();
            Some(
                div()
                    .mt(px(12.0))
                    .flex()
                    .flex_row()
                    .child(
                        div().px(px(10.0)).py(px(6.0)).rounded(px(8.0)).bg(tw::white()).child(
                            div()
                                .text_size(px(12.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(tw::black())
                                .child(SharedString::from(format!(
                                    "{} {}",
                                    format_price(total, &currency, None),
                                    crate::i18n::tr("subscription.packages.savings")
                                ))),
                        ),
                    )
                    .into_any_element(),
            )
        } else if months == 1 && pricing.is_some() {
            Some(
                div()
                    .mt(px(12.0))
                    .flex()
                    .flex_row()
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(6.0))
                            .rounded(px(8.0))
                            .bg(alpha(tw::white(), 0.1))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_muted())
                                    .child(tr("subscription.packages.noCommitment")),
                            ),
                    )
                    .into_any_element(),
            )
        } else {
            None
        };

        // Total price row + discount.
        let total_row = {
            let total_label = if let Some(p) = &pricing {
                trf(
                    "subscription.packages.totalPrice",
                    &[(
                        "price",
                        &format_price(p.price, &p.currency, p.formatted_price.as_deref()),
                    )],
                )
            } else {
                SharedString::from("—")
            };
            let discount = pricing.as_ref().and_then(|p| p.discount_percentage).filter(|d| *d > 0);
            div()
                .mt(px(12.0))
                .mb(px(20.0))
                .min_h(px(20.0))
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .text_size(px(12.0))
                .child(div().text_color(Theme::text_secondary()).child(total_label))
                .when_some(discount, |b, d| {
                    b.child(
                        div()
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::accent_primary_text())
                            .child(trf("subscription.discount", &[("percent", &d.to_string())])),
                    )
                })
        };

        // Buttons.
        let select_label = if unavailable {
            tr("subscription.packages.unavailable")
        } else if can_extend {
            tr("subscription.prepaid.addTime")
        } else {
            tr("subscription.selectPlan")
        };
        let disabled = unavailable;
        let plan_id = plan.id.clone();
        let pricing_id = pricing.as_ref().map(|p| p.id.clone());
        let pricing_id_gift = pricing_id.clone();

        let select_button = {
            let pid = plan_id.clone();
            let prid = pricing_id.clone();
            let mut b = div()
                .id(SharedString::from(format!("nexus-select-{months}")))
                .flex_1()
                .min_w_0()
                .min_h(px(40.0))
                .px(px(12.0))
                .py(px(8.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.0))
                .border_1()
                .text_size(px(12.0))
                .when(can_extend && !disabled, |b| b.font(crate::theme::inter(FontWeight::SEMIBOLD)))
                .text_center();
            if is_popular {
                b = b
                    .bg(Theme::accent_primary())
                    .border_color(alpha(Theme::text_on_accent(), 0.18))
                    .text_color(Theme::text_on_accent());
            } else {
                b = b
                    .bg(alpha(Theme::surface_overlay(), 0.6))
                    .border_color(Theme::border_subtle())
                    .text_color(Theme::text_primary());
            }
            if disabled {
                b = b.opacity(0.4);
            } else {
                b = b.cursor_pointer();
                if is_popular {
                    b = b.hover(|s| s.bg(alpha(Theme::accent_primary(), 0.9)));
                } else {
                    b = b.hover(|s| s.bg(Theme::surface_overlay()));
                }
                b = b.on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(prid) = prid.clone() {
                        this.nexus_set_view(
                            NexusView::Checkout {
                                plan_id: pid.clone(),
                                pricing_id: prid,
                                is_gift: false,
                            },
                            cx,
                        );
                    }
                }));
            }
            b.child(select_label)
        };

        let gift_button = pricing_id_gift.clone().map(|prid| {
            let pid = plan_id.clone();
            let mut b = div()
                .id(SharedString::from(format!("nexus-gift-{months}")))
                .w(px(40.0))
                .min_h(px(40.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.0))
                .bg(alpha(Theme::surface_overlay(), 0.6))
                .border_1()
                .border_color(Theme::border_subtle())
                .text_color(Theme::text_muted());
            if disabled {
                b = b.opacity(0.4);
            } else {
                b = b
                    .cursor_pointer()
                    .hover(|s| s.bg(Theme::surface_overlay()).text_color(Theme::text_primary()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.nexus_set_view(
                            NexusView::Checkout {
                                plan_id: pid.clone(),
                                pricing_id: prid.clone(),
                                is_gift: true,
                            },
                            cx,
                        );
                    }));
            }
            b.child(icon("icons/solar-gift-bold-duotone.svg", 14.0, Theme::text_muted()))
        });

        // Renewal note.
        let no_renewal = can_extend || pricing.as_ref().map(|p| p.is_onetime || months == 3).unwrap_or(false);
        let renewal_note = if pricing.is_some() {
            let key = if no_renewal {
                "subscription.prepaid.noRenewal"
            } else {
                "subscription.prepaid.renewalNotice"
            };
            trf(key, &[("count", &months_str)])
        } else {
            tr("subscription.packages.unavailable")
        };

        let dark = Theme::is_dark();
        let card = div()
            .flex()
            .flex_col()
            .size_full()
            .rounded(px(16.0))
            .p(px(20.0))
            .bg(Theme::surface_raised())
            .border_1()
            .border_color(if highlighted {
                alpha(Theme::accent_primary(), if dark { 0.36 } else { 0.20 })
            } else {
                Theme::border_default()
            })
            .when(highlighted && dark, |card| card.border_raised())
            .when(!highlighted, |card| {
                card.hover(|s| s.border_color(alpha(Theme::accent_primary(), 0.18)))
            });
        card.child(header)
            .child(price_block)
            .child(
                div()
                    .mt(px(4.0))
                    .text_size(px(12.0))
                    .text_color(Theme::text_muted())
                    .child(multiplier),
            )
            .children(savings_badge)
            .child(total_row)
            .child(
                div()
                    .mt_auto()
                    .flex()
                    .flex_row()
                    .gap(px(8.0))
                    .child(select_button)
                    .children(gift_button),
            )
            .child(
                div()
                    .mt(px(12.0))
                    .text_size(px(10.0))
                    .line_height(px(15.0))
                    .text_color(Theme::text_muted())
                    .child(renewal_note),
            )
            .into_any_element()
    }

    /// React `ComparisonTable`: feature rows grouped into appearance / media / community, with a
    /// highlighted recommended column. Free vs the highlighted (pro) plan.
    fn nexus_comparison_table(
        &self,
        plans: &[SubscriptionPlan],
        current: Option<&UserSubscription>,
    ) -> Option<AnyElement> {
        // React filters `nexus-test`; the parent already dropped `plus`.
        let plans: Vec<&SubscriptionPlan> = plans.iter().filter(|p| p.id != "nexus-test").collect();
        if plans.is_empty() {
            return None;
        }
        let highlighted = plans.iter().find(|p| p.id == "pro" || p.tier == Tier::Pro).copied();
        let free = plans.iter().find(|p| p.tier == Tier::Free).copied();

        // Feature keys in first-seen order (React `Map` insertion order, last value wins).
        let mut keys: Vec<String> = Vec::new();
        for plan in &plans {
            for feature in &plan.features {
                if !keys.iter().any(|key| key == &feature.key) {
                    keys.push(feature.key.clone());
                }
            }
        }
        let differences = match (highlighted, free) {
            (Some(h), Some(f)) => keys
                .iter()
                .filter(|key| plan_feature(h, key) != plan_feature(f, key))
                .count(),
            _ => keys.len(),
        };

        let border = Theme::border_default();
        let accent = Theme::accent_primary();
        let dark = Theme::is_dark();
        let col_w = 170.0;

        let title = match highlighted {
            Some(plan) => {
                let count = differences.to_string();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .size(px(24.0))
                                    .flex_none()
                                    .overflow_hidden()
                                    .rounded_full()
                                    .child(img(NEXUS_ICON).size(px(24.0))),
                            )
                            .child(
                                div()
                                    .text_size(px(18.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_primary())
                                    .child(trf(
                                        "subscription.comparison.title",
                                        &[("plan", plan.name.as_str()), ("count", &count)],
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .max_w(px(512.0))
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .text_color(Theme::text_muted())
                            .child(trf(
                                "subscription.comparison.description",
                                &[("plan", plan.name.as_str())],
                            )),
                    )
                    .into_any_element()
            }
            None => div().into_any_element(),
        };

        let name_row = |plan: &SubscriptionPlan| {
            let premium = plan.tier != Tier::Free;
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .text_size(px(14.0))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(Theme::text_primary())
                .when(premium, |b| {
                    b.child(
                        div()
                            .size(px(16.0))
                            .flex_none()
                            .overflow_hidden()
                            .rounded_full()
                            .child(img(NEXUS_ICON).size(px(16.0))),
                    )
                })
                .child(if premium {
                    SharedString::from(plan.name.clone())
                } else {
                    tr("subscription.free")
                })
        };

        // Header row: 128px tall, labels bottom-aligned, recommended badge pinned to the top.
        let mut header = div().flex().flex_row().child(
            div()
                .flex_1()
                .min_w_0()
                .h(px(128.0))
                .pt(px(64.0))
                .pb(px(20.0))
                .border_b_1()
                .border_color(border)
                .flex()
                .flex_col()
                .justify_end()
                .child(
                    div()
                        .text_size(px(14.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(Theme::text_primary())
                        .child(tr("subscription.comparison.features")),
                ),
        );
        for plan in &plans {
            let premium = plan.tier != Tier::Free;
            let is_hl = highlighted.map(|h| h.id == plan.id).unwrap_or(false);
            let months_currency = plan.pricing.first().map(|p| p.currency.clone()).unwrap_or_else(|| "TRY".to_owned());
            let monthly = plan
                .pricing
                .iter()
                .map(|p| p.monthly_price.unwrap_or_else(|| (p.price as f64 / pricing_months(p) as f64).round() as i64))
                .min();
            let price_label: SharedString = if premium {
                match monthly {
                    Some(m) => SharedString::from(format!(
                        "{}{}",
                        format_price(m, &months_currency, None),
                        crate::i18n::tr("subscription.perMonth")
                    )),
                    None => SharedString::from("—"),
                }
            } else {
                SharedString::from(format_price(0, &months_currency, None))
            };
            let is_current = current.map(|c| c.plan_id == plan.id).unwrap_or(false);

            header = header.child(
                div()
                    .relative()
                    .w(px(col_w))
                    .flex_none()
                    .h(px(128.0))
                    .px(px(12.0))
                    .pt(px(48.0))
                    .pb(px(20.0))
                    .border_b_1()
                    .border_color(border)
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_end()
                    .children(is_hl.then(|| {
                        div()
                            .absolute()
                            .top(px(8.0))
                            .left(px(0.0))
                            .right(px(0.0))
                            .flex()
                            .justify_center()
                            .child(
                                div()
                                    .px(px(12.0))
                                    .py(px(4.0))
                                    .rounded_full()
                                    .bg(accent)
                                    .text_size(px(10.0))
                                    .text_color(Theme::text_on_accent())
                                    .child(tr("subscription.comparison.recommended")),
                            )
                    }))
                    .child(name_row(plan))
                    .child(
                        div()
                            .mt(px(8.0))
                            .text_size(px(12.0))
                            .text_color(Theme::text_secondary())
                            .child(price_label),
                    )
                    .when(is_current, |b| {
                        b.child(
                            div()
                                .mt(px(4.0))
                                .text_size(px(10.0))
                                .text_color(Theme::text_muted())
                                .child(tr("subscription.currentPlan")),
                        )
                    }),
            );
        }

        // Groups: appearance / media, then community + any unknown feature keys.
        const APPEARANCE: [&str; 6] = [
            "badge",
            "animatedAvatar",
            "profileBanner",
            "profileTheme",
            "customTheme",
            "serverProfile",
        ];
        const MEDIA: [&str; 5] = [
            "maxMessageLength",
            "uploadLimit",
            "crossGuildEmoji",
            "emojiSlots",
            "maxDMs",
        ];
        const COMMUNITY: [&str; 3] = ["maxGuilds", "maxOwnedGuilds", "fuelAmount"];

        let present = |list: &[&str]| -> Vec<String> {
            list.iter()
                .filter(|key| keys.iter().any(|k| k == *key))
                .map(|key| (*key).to_owned())
                .collect()
        };
        let mut community = present(&COMMUNITY);
        for key in &keys {
            if !APPEARANCE.contains(&key.as_str())
                && !MEDIA.contains(&key.as_str())
                && !COMMUNITY.contains(&key.as_str())
            {
                community.push(key.clone());
            }
        }
        let groups: Vec<(&'static str, Vec<String>)> = vec![
            ("appearance", present(&APPEARANCE)),
            ("media", present(&MEDIA)),
            ("community", community),
        ]
        .into_iter()
        .filter(|(_, members)| !members.is_empty())
        .collect();

        let mut body = div().flex().flex_col();
        for (group_key, members) in groups {
            body = body.child(
                div()
                    .pt(px(36.0))
                    .pb(px(12.0))
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .child(SharedString::from(
                        crate::i18n::tr_dynamic(&format!("subscription.comparison.{group_key}")).to_owned(),
                    )),
            );
            for key in members {
                let mut row = div()
                    .flex()
                    .flex_row()
                    .py(px(12.0))
                    .border_b_1()
                    .border_color(alpha(border, 0.8))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .pr(px(20.0))
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .text_color(Theme::text_secondary())
                            .child(feature_label(&plans, &key)),
                    );
                for plan in &plans {
                    let is_hl = highlighted.map(|h| h.id == plan.id).unwrap_or(false);
                    let value = plan_feature(plan, &key);
                    let cell: AnyElement = match value {
                        None | Some(FeatureValue::Bool(_)) => {
                            let included = matches!(value, Some(FeatureValue::Bool(true)));
                            div()
                                .flex()
                                .justify_center()
                                .child(if included {
                                    icon("icons/lucide-check.svg", 16.0, Theme::text_primary()).into_any_element()
                                } else {
                                    icon("icons/lucide-x.svg", 16.0, alpha(Theme::text_muted(), 0.6))
                                        .into_any_element()
                                })
                                .into_any_element()
                        }
                        Some(FeatureValue::Number(n)) => {
                            div().font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL))).child(SharedString::from(locale_number(*n))).into_any_element()
                        }
                        Some(FeatureValue::Text(t)) => {
                            div().child(SharedString::from(humanize_size(t))).into_any_element()
                        }
                    };
                    let mut col = div().w(px(col_w)).flex_none().flex().justify_center().text_size(px(12.0));
                    if is_hl {
                        col = col
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary());
                    } else {
                        col = col.text_color(Theme::text_secondary());
                    }
                    row = row.child(col.child(cell));
                }
                body = body.child(row);
            }
        }

        // Recommended-column backdrop: an absolute rounded panel aligned to the plan column (the
        // plan columns are the last `n` x 170px of the table, so offset from the right).
        let n = plans.len();
        let mut table = div()
            .relative()
            .min_w(px(230.0 + n as f32 * col_w))
            .flex()
            .flex_col();
        for (index, plan) in plans.iter().enumerate() {
            if highlighted.map(|h| h.id == plan.id).unwrap_or(false) {
                table = table.child(
                    div()
                        .absolute()
                        .top(px(20.0))
                        .bottom(px(0.0))
                        .right(px(((n - 1 - index) as f32) * col_w))
                        .w(px(col_w))
                        .rounded(px(16.0))
                        .border_1()
                        .when(dark, |column| column.border_raised())
                        .border_color(alpha(accent, if dark { 0.44 } else { 0.25 }))
                        .bg(linear_gradient(
                            180.0,
                            linear_color_stop(alpha(accent, 0.10), 0.0),
                            linear_color_stop(alpha(accent, 0.03), 1.0),
                        )),
                );
            }
        }

        Some(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(20.0))
                .child(title)
                .child(
                    div()
                        .w_full()
                        .overflow_x_hidden()
                        .child(table.child(header).child(body)),
                )
                .into_any_element(),
        )
    }

    /// React `SubscriptionManageView`: status / period / interval + add-time / cancel actions.
    /// The add-time button returns to Plans; cancel opens a confirm that POSTs the cancellation.
    /// The standalone Nexus page: the manage body inside the page column.
    fn nexus_manage(&mut self, sub: &UserSubscription, cx: &mut Context<Self>) -> AnyElement {
        let inner = self.nexus_manage_body(sub, cx);
        // React: `<div className="max-w-lg mx-auto px-6 pt-24 pb-12">` (NexusContent): the top padding clears the
        // fixed HUD pills (top 24, 44 high).
        div().w_full().max_w(px(512.0)).mx_auto().px(px(24.0)).pt(px(96.0)).pb(px(48.0)).child(inner).into_any_element()
    }

    /// The manage cards without a page column (also used by the settings tab, which supplies its own).
    pub(crate) fn nexus_manage_body(&mut self, sub: &UserSubscription, cx: &mut Context<Self>) -> AnyElement {
        let accent = plan_accent(&sub.plan.color);
        let is_cancelled = sub.status == SubStatus::Cancelled;
        let is_expired = sub.status == SubStatus::Expired;
        let is_mobile = matches!(sub.source, Some(SubSource::GooglePlay) | Some(SubSource::AppStore));
        let is_gift = sub.source == Some(SubSource::Gift);
        let can_manage = !is_mobile;
        let is_prepaid = sub.auto_renew == Some(false)
            || is_gift
            || matches!(sub.source, Some(SubSource::GiftPurchase) | Some(SubSource::Admin));
        let border = Theme::border_default();

        // React maps the backend `plan.icon` (User / Zap / Crown).
        let plan_icon = match sub.plan.tier {
            Tier::Free => "icons/lucide-user.svg",
            Tier::Plus => "icons/lucide-zap.svg",
            Tier::Pro => "icons/lucide-crown.svg",
        };

        let status_label = match sub.status {
            SubStatus::Active => tr("subscription.manage.statusActive"),
            SubStatus::Cancelled => tr("subscription.manage.statusCancelled"),
            SubStatus::Expired => tr("subscription.manage.statusExpired"),
        };
        let status_color = match sub.status {
            SubStatus::Active => tw::emerald_400(),
            SubStatus::Cancelled => tw::amber_400(),
            SubStatus::Expired => tw::red_400(),
        };

        let row = |icon_path: &'static str, label: SharedString, value: AnyElement| -> AnyElement {
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_none()
                        .child(icon(icon_path, 16.0, Theme::text_muted()))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .text_color(Theme::text_tertiary())
                                .child(label),
                        ),
                )
                .gap(px(16.0))
                .child(div().min_w_0().flex().justify_end().text_align(gpui::TextAlign::Right).child(value))
                .into_any_element()
        };
        let value_text = |text: SharedString| {
            div()
                .text_size(px(14.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_secondary())
                .child(text)
                .into_any_element()
        };

        let status_pill = div()
            .px(px(12.0))
            .py(px(4.0))
            .rounded_full()
            .bg(alpha(status_color, 0.2))
            .border_1()
            .border_color(alpha(status_color, 0.2))
            .text_size(px(12.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(status_color)
            .child(status_label)
            .into_any_element();

        // Share of the current period already used, for the progress bar under the hero (None when a date
        // does not parse or the period is empty).
        let day = |value: &str| split_datetime(value).map(|((y, m, d), ())| days_from_civil(y, m, d));
        let today = {
            use chrono::Datelike;
            let now = chrono::Local::now();
            days_from_civil(now.year() as i64, now.month() as i64, now.day() as i64)
        };
        let used = match (day(&sub.current_period_start), day(&sub.current_period_end)) {
            (Some(start), Some(end)) if end > start => Some(((today - start) as f32 / (end - start) as f32).clamp(0.0, 1.0)),
            _ => None,
        };

        // Hero: the plan tile, title and plan name, the status pill, and the period as a progress bar.
        let header = div()
            .rounded(px(20.0))
            .border_1()
            .border_raised()
            .border_color(alpha(accent, 0.42))
            .bg(linear_gradient(
                160.0,
                linear_color_stop(alpha(accent, 0.12), 0.0),
                linear_color_stop(alpha(Theme::surface_overlay(), 0.2), 1.0),
            ))
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.0))
                    .child(
                        div()
                            .size(px(52.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(16.0))
                            .border_1()
                            .border_color(alpha(accent, 0.3))
                            .bg(plan_icon_bg(&sub.plan.color))
                            .child(icon(plan_icon, 24.0, accent)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(20.0))
                                    .line_height(px(28.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_primary())
                                    .child(tr("subscription.manage.title")),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(14.0))
                                    .text_color(Theme::text_muted())
                                    .child(SharedString::from(sub.plan.name.clone())),
                            ),
                    )
                    .child(div().flex_none().child(status_pill)),
            )
            .when_some(used, |hero, used| {
                hero.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div().h(px(6.0)).w_full().rounded_full().bg(alpha(Theme::surface_overlay(), 0.8)).child(
                                div().h_full().w(gpui::relative(used)).rounded_full().bg(accent),
                            ),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .gap(px(12.0))
                                .text_size(px(12.0))
                                .text_color(Theme::text_muted())
                                .child(SharedString::from(format_date(&sub.current_period_start)))
                                .child(SharedString::from(format_date(&sub.current_period_end))),
                        ),
                )
            });


        let mut card = div()
            .rounded(px(16.0))
            .border_1()
            .border_color(border)
            .bg(linear_gradient(
                180.0,
                linear_color_stop(alpha(Theme::surface_overlay(), 0.3), 0.0),
                linear_color_stop(alpha(Theme::surface_base(), 0.6), 1.0),
            ))
            .p(px(24.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(row(
                "icons/lucide-calendar-days.svg",
                tr("subscription.manage.periodLabel"),
                value_text(SharedString::from(format!(
                    "{} – {}",
                    format_date(&sub.current_period_start),
                    format_date(&sub.current_period_end)
                ))),
            ));
        if !is_prepaid {
            let months = subscription_months(sub);
            let months_str = months.to_string();
            let interval = if months == 12 {
                tr("subscription.packages.year")
            } else {
                trf("subscription.packages.months", &[("count", &months_str)])
            };
            card = card.child(fade_divider()).child(row(
                "icons/lucide-arrow-up-down.svg",
                SharedString::from(
                    crate::i18n::tr("subscription.manage.intervalLabel").to_owned(),
                ),
                value_text(interval),
            ));
        }

        // Info banners (React: prepaid, cancelled, mobile store, gift).
        let mut banners: Vec<AnyElement> = Vec::new();
        if is_prepaid {
            banners.push(info_banner(
                "icons/lucide-calendar-days.svg",
                Theme::accent_primary_text(),
                Theme::text_secondary(),
                trf(
                    "subscription.prepaid.accessUntil",
                    &[("date", &format_date(&sub.current_period_end))],
                ),
            ));
        }
        if is_cancelled && !is_prepaid {
            banners.push(info_banner(
                "icons/lucide-triangle-alert.svg",
                tw::amber_400(),
                alpha(tw::amber_300(), 0.9),
                tr("subscription.manage.cancelledInfo"),
            ));
        }
        if is_mobile {
            let key = if sub.source == Some(SubSource::GooglePlay) {
                "subscription.manage.googlePlayInfo"
            } else {
                "subscription.manage.appStoreInfo"
            };
            banners.push(info_banner(
                "icons/lucide-shield.svg",
                tw::blue_400(),
                alpha(tw::blue_300(), 0.9),
                SharedString::from(crate::i18n::tr(key).to_owned()),
            ));
        }
        if is_gift {
            banners.push(info_banner(
                "icons/lucide-shield.svg",
                tw::violet_400(),
                alpha(tw::violet_300(), 0.9),
                SharedString::from(
                    crate::i18n::tr("subscription.manage.giftInfo")
                    .to_owned(),
                ),
            ));
        }

        // Actions.
        let add_time: Option<AnyElement> = can_manage.then(|| {
            div()
                .id("nexus-add-time")
                .flex()
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .rounded(px(12.0))
                .bg(alpha(Theme::surface_overlay(), 0.6))
                .border_1()
                .border_color(border)
                .px(px(16.0))
                .py(px(12.0))
                .text_size(px(14.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_secondary())
                .cursor_pointer()
                .hover(|s| s.bg(Theme::interactive_active()))
                .on_click(cx.listener(|this, _, _, cx| this.nexus_set_view(NexusView::Plans, cx)))
                .child(tr("subscription.prepaid.addTime"))
                .child(icon("icons/lucide-arrow-right.svg", 16.0, Theme::text_secondary()))
                .into_any_element()
        });

        let cancel_btn: Option<AnyElement> = (can_manage && !is_prepaid && !is_cancelled && !is_expired).then(|| {
            div()
                .id("nexus-cancel")
                .flex()
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .rounded(px(12.0))
                .px(px(16.0))
                .py(px(12.0))
                .text_size(px(14.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(alpha(tw::red_400(), 0.8))
                .cursor_pointer()
                .hover(|s| s.bg(alpha(tw::red_500(), 0.1)))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(state) = this.nexus.as_mut() {
                        state.cancel_confirm = true;
                        cx.notify();
                    }
                }))
                .child(icon(
                    "icons/lucide-circle-x.svg",
                    16.0,
                    alpha(tw::red_400(), 0.8),
                ))
                .child(tr("subscription.manage.cancel"))
                .into_any_element()
        });

        // React `GiftCodeRedeemSection`: shown once the subscription is cancelled or expired.
        let redeem_input = self.nexus.as_ref().map(|s| s.redeem_code.clone());
        let gift_redeem: Option<AnyElement> = (is_cancelled || is_expired).then(|| {
            div()
                .rounded(px(12.0))
                .border_1()
                .border_color(border)
                .bg(alpha(Theme::surface_overlay(), 0.3))
                .p(px(16.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            icon("icons/solar-gift-bold-duotone.svg", 16.0, Theme::accent_primary_text())
                                .into_any_element(),
                        )
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_secondary())
                                .child(tr("subscription.redeemGiftCode")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .h(px(38.0))
                                .flex()
                                .items_center()
                                .px(px(12.0))
                                .rounded(px(8.0))
                                .border_1()
                                .border_color(border)
                                .bg(alpha(Theme::surface_base(), 0.6))
                                .children(redeem_input.clone()),
                        )
                        .child(
                            div()
                                .id("nexus-redeem")
                                .flex_none()
                                .px(px(16.0))
                                .py(px(8.0))
                                .rounded(px(8.0))
                                .bg(Theme::accent_primary())
                                .on_click(cx.listener({
                                    let input = redeem_input.clone();
                                    move |this, _, _, cx| {
                                        let code = input
                                            .as_ref()
                                            .map(|input| input.read(cx).text().to_owned())
                                            .unwrap_or_default();
                                        this.redeem_gift(&code, false, cx);
                                    }
                                }))
                                .cursor_pointer()
                                .hover(|s| s.bg(Theme::accent_primary_hover()))
                                .text_size(px(14.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_on_accent())
                                .child(SharedString::from(
                                    crate::i18n::tr("subscription.redeem").to_owned(),
                                )),
                        ),
                )
                .into_any_element()
        });

        let cancel_confirm = self.nexus.as_ref().map(|s| s.cancel_confirm).unwrap_or(false);
        let confirm_dialog: Option<AnyElement> = cancel_confirm.then(|| {
            div()
                .rounded(px(16.0))
                .border_1()
                .border_color(alpha(tw::red_500(), 0.2))
                .bg(alpha(Theme::surface_raised(), 0.9))
                .p(px(24.0))
                .flex()
                .flex_col()
                .gap(px(20.0))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(12.0))
                        .child(
                            div()
                                .size(px(36.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(12.0))
                                .bg(alpha(tw::red_500(), 0.15))
                                .child(icon("icons/lucide-triangle-alert.svg", 16.0, tw::red_400())),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                        .text_color(Theme::text_primary())
                                        .child(tr("subscription.manage.cancelConfirmTitle")),
                                )
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .text_color(Theme::text_tertiary())
                                        .child(tr("subscription.manage.cancelConfirmMessage")),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(12.0))
                        .child(
                            div()
                                .id("nexus-cancel-no")
                                .flex_1()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(12.0))
                                .bg(alpha(Theme::surface_overlay(), 0.6))
                                .border_1()
                                .border_color(border)
                                .px(px(16.0))
                                .py(px(10.0))
                                .text_size(px(14.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_secondary())
                                .cursor_pointer()
                                .hover(|s| s.bg(Theme::interactive_active()))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(state) = this.nexus.as_mut() {
                                        state.cancel_confirm = false;
                                        cx.notify();
                                    }
                                }))
                                .child(tr("subscription.manage.cancelConfirmNo")),
                        )
                        .child(
                            div()
                                .id("nexus-cancel-yes")
                                .flex_1()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(12.0))
                                .bg(tw::red_600())
                                .px(px(16.0))
                                .py(px(10.0))
                                .text_size(px(14.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_primary())
                                .cursor_pointer()
                                .hover(|s| s.bg(tw::red_500()))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(state) = this.nexus.as_mut() {
                                        state.cancel_confirm = false;
                                    }
                                    this.cancel_nexus_subscription(cx);
                                    cx.notify();
                                }))
                                .child(tr("subscription.manage.cancelConfirmYes")),
                        ),
                )
                .into_any_element()
        });

        let inner = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(header)
            .child(card)
            .children(banners)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .children(add_time)
                    .children(cancel_btn),
            )
            .children(gift_redeem)
            .children(confirm_dialog);

        inner.into_any_element()
    }

    /// React `CheckoutPlaceholder`: the order summary + features + buy button. The buy button is a
    /// NO-OP (TODO) — it never calls `subscribe`/`subscribeGift`, so checkout spends no money.
    /// The standalone Nexus page: the checkout body inside the page column.
    fn nexus_checkout(&mut self, plan: &SubscriptionPlan, pricing: &PlanPricing, is_gift: bool, cx: &mut Context<Self>) -> AnyElement {
        let inner = self.nexus_checkout_body(plan, pricing, is_gift, cx);
        div().w_full().max_w(px(512.0)).mx_auto().px(px(24.0)).pt(px(96.0)).pb(px(48.0)).child(inner).into_any_element()
    }

    /// The checkout cards without a page column (the settings tab supplies its own).
    pub(crate) fn nexus_checkout_body(
        &mut self,
        plan: &SubscriptionPlan,
        pricing: &PlanPricing,
        is_gift: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let months = pricing_months(pricing);
        let months_str = months.to_string();
        let accent = plan_accent(&plan.color);
        let border = alpha(tw::white(), 0.08);
        let expanded = self.nexus.as_ref().map(|s| s.features_expanded).unwrap_or(false);

        let title = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .id("nexus-checkout-back")
                    .size(px(32.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.0))
                    .bg(alpha(Theme::surface_overlay(), 0.5))
                    .text_color(Theme::text_tertiary())
                    .cursor_pointer()
                    .hover(|s| {
                        s.bg(alpha(Theme::surface_overlay(), 0.8))
                            .text_color(Theme::text_secondary())
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.nexus_set_view(NexusView::Plans, cx)))
                    .child(icon("icons/lucide-arrow-left.svg", 18.0, Theme::text_tertiary())),
            )
            .child(
                div()
                    .text_size(px(20.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .child(if is_gift {
                        tr("subscription.giftCheckoutTitle")
                    } else {
                        tr("subscription.checkout.title")
                    }),
            );

        let months_label = if months == 12 {
            tr("subscription.packages.year")
        } else {
            trf("subscription.packages.months", &[("count", &months_str)])
        };
        let price_str = format_price(pricing.price, &pricing.currency, pricing.formatted_price.as_deref());
        let interval_label = trf("subscription.packages.period", &[("count", &months_str)]);
        let monthly_equiv = (months > 1).then(|| {
            let value = pricing
                .monthly_price
                .unwrap_or_else(|| (pricing.price as f64 / months as f64).round() as i64);
            format!(
                "~{}{}",
                format_price(value, &pricing.currency, None),
                crate::i18n::tr("subscription.perMonth")
            )
        });

        let discount_badge = pricing
            .discount_percentage
            .filter(|d| *d > 0)
            .map(|discount| {
                div()
                    .px(px(8.0))
                    .py(px(2.0))
                    .rounded_full()
                    .bg(Theme::accent_subtle())
                    .text_size(px(10.0))
                    .font(crate::theme::inter(FontWeight::BOLD))
                    .text_color(Theme::accent_primary_text())
                    .child(SharedString::from(format!("{}% {}", discount, crate::i18n::tr("subscription.checkout.off"))))
            });

        let plan_header = div()
            .p(px(16.0))
            .bg(linear_gradient(
                135.0,
                linear_color_stop(alpha(tw::white(), 0.06), 0.0),
                linear_color_stop(alpha(tw::white(), 0.0), 1.0),
            ))
            .flex()
            .items_center()
            .gap(px(14.0))
            .child(
                div()
                    .size(px(40.0))
                    .flex_none()
                    .overflow_hidden()
                    .rounded_full()
                    .child(img(NEXUS_ICON).size(px(40.0))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(18.0))
                                    .font(crate::theme::inter(FontWeight::BOLD))
                                    .text_color(Theme::text_primary())
                                    .child(SharedString::from(plan.name.clone())),
                            )
                            .children(discount_badge),
                    )
                    .child(
                        div()
                            .mt(px(2.0))
                            .text_size(px(12.0))
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(crate::i18n::tr_dynamic(&plan.description).to_owned())),
                    ),
            );

        let price_row = |label: SharedString, value: AnyElement| -> AnyElement {
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(Theme::text_tertiary())
                        .child(label),
                )
                .child(value)
                .into_any_element()
        };
        let plain_value = |text: SharedString, size: f32, weight: FontWeight, color: gpui::Rgba| {
            div()
                .text_size(px(size))
                .font(crate::theme::inter(weight))
                .text_color(color)
                .child(text)
                .into_any_element()
        };

        let price_rows = div()
            .px(px(20.0))
            .py(px(16.0))
            .border_t_1()
            .border_color(alpha(tw::white(), 0.06))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(price_row(
                tr("subscription.checkout.plan"),
                plain_value(
                    SharedString::from(format!("{} ({})", plan.name, months_label)),
                    14.0,
                    FontWeight::MEDIUM,
                    Theme::text_secondary(),
                ),
            ))
            .child(price_row(
                tr("subscription.checkout.price"),
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(SharedString::from(price_str.clone())),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font(crate::theme::inter(FontWeight::NORMAL))
                            .text_color(Theme::text_muted())
                            .child(interval_label),
                    )
                    .into_any_element(),
            ))
            .children(monthly_equiv.map(|value| {
                price_row(
                    tr("subscription.checkout.monthlyEquivalent"),
                    plain_value(
                        SharedString::from(value),
                        14.0,
                        FontWeight::NORMAL,
                        Theme::text_tertiary(),
                    ),
                )
            }));

        let total = div()
            .px(px(20.0))
            .py(px(16.0))
            .border_t_1()
            .border_color(alpha(tw::white(), 0.06))
            .bg(alpha(tw::white(), 0.02))
            .flex()
            .items_baseline()
            .justify_between()
            .child(
                div()
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_secondary())
                    .child(tr("subscription.checkout.total")),
            )
            .child(
                div()
                    .text_size(px(24.0))
                    .font(crate::theme::inter(FontWeight::BLACK))
                    .text_color(accent)
                    .child(SharedString::from(price_str.clone())),
            );

        let summary_card = div()
            .rounded(px(16.0))
            .border_1()
            .border_color(border)
            .overflow_hidden()
            .child(plan_header)
            .child(price_rows)
            .child(total);

        // Feature chips: first four, then a "+N more" pill that expands (React `ExpandableFeatures`).
        let features: Vec<&PlanFeature> = plan
            .features
            .iter()
            .filter(|f| !matches!(f.value, FeatureValue::Bool(false)))
            .collect();
        let visible = if expanded { features.len() } else { features.len().min(4) };
        let hidden = features.len().saturating_sub(4);
        let mut chip_row = div().flex().flex_row().flex_wrap().gap(px(8.0));
        for feature in features.iter().take(visible) {
            let mut chip = div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .rounded_full()
                .bg(alpha(tw::white(), 0.05))
                .border_1()
                .border_color(alpha(tw::white(), 0.08))
                .px(px(12.0))
                .py(px(6.0))
                .text_size(px(12.0))
                .text_color(Theme::text_secondary())
                .child(icon("icons/lucide-check.svg", 12.0, accent))
                .child(SharedString::from(crate::i18n::tr_dynamic(&feature.label).to_owned()));
            match &feature.value {
                FeatureValue::Number(n) => {
                    chip = chip.child(
                        div()
                            .ml(px(2.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_primary())
                            .child(SharedString::from(locale_number(*n))),
                    );
                }
                FeatureValue::Text(t) => {
                    chip = chip.child(
                        div()
                            .ml(px(2.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_primary())
                            .child(SharedString::from(t.clone())),
                    );
                }
                FeatureValue::Bool(_) => {}
            }
            chip_row = chip_row.child(chip);
        }
        if !expanded && hidden > 0 {
            chip_row = chip_row.child(
                div()
                    .id("nexus-more-features")
                    .rounded_full()
                    .bg(alpha(tw::white(), 0.03))
                    .border_1()
                    .border_color(alpha(tw::white(), 0.06))
                    .px(px(12.0))
                    .py(px(6.0))
                    .text_size(px(12.0))
                    .text_color(Theme::text_muted())
                    .cursor_pointer()
                    .hover(|s| s.bg(alpha(tw::white(), 0.06)).text_color(Theme::text_secondary()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(state) = this.nexus.as_mut() {
                            state.features_expanded = true;
                            cx.notify();
                        }
                    }))
                    .child(SharedString::from(format!(
                        "+{hidden} {}",
                        crate::i18n::tr("subscription.checkout.moreFeatures")
                    ))),
            );
        }

        let features_section = div()
            .px(px(20.0))
            .pt(px(16.0))
            .pb(px(16.0))
            .child(
                div()
                    .mb(px(12.0))
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_muted())
                    .child(tr("subscription.checkout.includes")),
            )
            .child(chip_row);

        let gift_section: Option<AnyElement> = if is_gift { Some(self.nexus_gift_picker(cx)) } else { None };

        let combined_card = div()
            .rounded(px(16.0))
            .border_1()
            .border_color(border)
            .overflow_hidden()
            .child(features_section)
            .children(gift_section);

        // Security badges.
        let badges = div()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(16.0))
            .py(px(4.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_color(Theme::text_muted())
                    .child(icon("icons/solar-shield-bold-duotone.svg", 14.0, Theme::text_muted()))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .child(tr("subscription.checkout.securePayment")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_color(Theme::text_muted())
                    .child(icon("icons/solar-lock-bold-duotone.svg", 14.0, Theme::text_muted()))
                    .child(div().text_size(px(12.0)).child(tr("subscription.checkout.encrypted"))),
            );

        // Buy button: a gift opens the web checkout, a purchase asks first (`PrepaidNexusDialog`).
        let buy = div()
            .id("nexus-buy")
            .w_full()
            .rounded(px(12.0))
            .px(px(16.0))
            .py(px(14.0))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .bg(linear_gradient(
                90.0,
                linear_color_stop(alpha(Theme::accent_primary(), 0.8), 0.0),
                linear_color_stop(Theme::accent_primary(), 1.0),
            ))
            .text_size(px(14.0))
            .font(crate::theme::inter(FontWeight::SEMIBOLD))
            .text_color(Theme::text_on_accent())
            .cursor_pointer()
            .hover(|s| {
                s.bg(linear_gradient(
                    90.0,
                    linear_color_stop(alpha(Theme::accent_primary(), 0.9), 0.0),
                    linear_color_stop(Theme::accent_primary(), 1.0),
                ))
            })
            // the desktop path of `handlePurchase`: the web checkout opens in the browser
            .on_click(cx.listener(|this, _, _, cx| this.nexus_buy(cx)))
            .child(if is_gift {
                tr("subscription.giftNow")
            } else {
                tr("subscription.checkout.buy")
            });

        // Terms note with the linked fragments (React splits it into prefix/link/and/link/suffix).
        let link = |text: SharedString| {
            div()
                .text_color(Theme::text_tertiary())
                .border_b_1()
                .border_color(Theme::text_tertiary())
                .child(text)
        };
        let terms = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .justify_center()
            .text_center()
            .text_size(px(11.0))
            .line_height(px(18.0))
            .text_color(Theme::text_muted())
            .child(tr("subscription.checkout.termsPrefix"))
            .child(SharedString::from(" "))
            .child(link(tr("subscription.checkout.termsLink")))
            .child(SharedString::from(" "))
            .child(tr("subscription.checkout.termsAnd"))
            .child(SharedString::from(" "))
            .child(link(tr("subscription.checkout.privacyLink")))
            .child(tr("subscription.checkout.termsSuffix"));

        let inner = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(title)
            .child(summary_card)
            .child(combined_card)
            .child(badges)
            .child(buy)
            .child(terms);

        inner.into_any_element()
    }

    /// React `NexusSkeleton`: three package card placeholders + a comparison-table placeholder.
    fn nexus_skeleton(&self) -> AnyElement {
        let card = || {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .rounded(px(16.0))
                .border_1()
                .border_color(alpha(Theme::border_default(), 0.4))
                .bg(alpha(Theme::surface_overlay(), 0.2))
                .p(px(24.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            div()
                                .size(px(40.0))
                                .flex_none()
                                .rounded(px(12.0))
                                .bg(alpha(Theme::surface_overlay(), 0.5)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .h(px(16.0))
                                        .w(px(96.0))
                                        .rounded(px(4.0))
                                        .bg(alpha(Theme::surface_overlay(), 0.5)),
                                )
                                .child(
                                    div()
                                        .h(px(12.0))
                                        .w(px(144.0))
                                        .rounded(px(4.0))
                                        .bg(alpha(Theme::surface_overlay(), 0.3)),
                                ),
                        ),
                )
                .child(
                    div()
                        .h(px(32.0))
                        .w(px(112.0))
                        .rounded(px(6.0))
                        .bg(alpha(Theme::surface_overlay(), 0.5)),
                )
                .child(
                    div()
                        .h(px(16.0))
                        .w(px(80.0))
                        .rounded(px(4.0))
                        .bg(alpha(Theme::surface_overlay(), 0.3)),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .h(px(40.0))
                        .w_full()
                        .rounded(px(12.0))
                        .bg(alpha(Theme::surface_overlay(), 0.4)),
                )
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(32.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .gap(px(16.0))
                    .child(card())
                    .child(card())
                    .child(card()),
            )
            .child(
                div()
                    .rounded(px(16.0))
                    .border_1()
                    .border_color(alpha(Theme::border_default(), 0.4))
                    .bg(alpha(Theme::surface_overlay(), 0.1))
                    .p(px(20.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .h(px(20.0))
                            .w(px(144.0))
                            .rounded(px(4.0))
                            .bg(alpha(Theme::surface_overlay(), 0.4)),
                    )
                    .children((0..5).map(|_| {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(16.0))
                            .child(
                                div()
                                    .flex_1()
                                    .h(px(16.0))
                                    .rounded(px(4.0))
                                    .bg(alpha(Theme::surface_overlay(), 0.25)),
                            )
                            .child(
                                div()
                                    .w(px(64.0))
                                    .h(px(16.0))
                                    .rounded(px(4.0))
                                    .bg(alpha(Theme::surface_overlay(), 0.25)),
                            )
                            .child(
                                div()
                                    .w(px(64.0))
                                    .h(px(16.0))
                                    .rounded(px(4.0))
                                    .bg(alpha(Theme::surface_overlay(), 0.25)),
                            )
                    })),
            )
            .into_any_element()
    }
}

// ---------------------------------------------------------------------------
// Small render helpers + time utilities.
// ---------------------------------------------------------------------------

/// React's `from-transparent via-border-default to-transparent` 1px divider: two fading halves.
fn fade_divider() -> AnyElement {
    let border = Theme::border_default();
    let half = |from: gpui::Rgba, to: gpui::Rgba| {
        div().flex_1().h_full().bg(linear_gradient(
            90.0,
            linear_color_stop(from, 0.0),
            linear_color_stop(to, 1.0),
        ))
    };
    div()
        .w_full()
        .h(px(1.0))
        .flex()
        .flex_row()
        .child(half(alpha(border, 0.0), border))
        .child(half(border, alpha(border, 0.0)))
        .into_any_element()
}

fn info_banner(
    icon_path: &'static str,
    color: gpui::Rgba,
    text_color: gpui::Rgba,
    text: SharedString,
) -> AnyElement {
    div()
        .flex()
        .items_start()
        .gap(px(12.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(alpha(color, 0.2))
        .bg(alpha(color, 0.05))
        .p(px(16.0))
        .child(div().mt(px(2.0)).flex_none().child(icon(icon_path, 16.0, color)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(14.0))
                .line_height(px(20.0))
                .text_color(text_color)
                .child(text),
        )
        .into_any_element()
}

/// Feature lookup for the comparison table (React `plan.features.find(...)`).
fn plan_feature<'a>(plan: &'a SubscriptionPlan, key: &str) -> Option<&'a FeatureValue> {
    plan.features.iter().find(|f| f.key == key).map(|f| &f.value)
}

/// Localized feature label; like React's `Map`, the last plan that declares the key wins.
fn feature_label(plans: &[&SubscriptionPlan], key: &str) -> SharedString {
    for plan in plans.iter().rev() {
        if let Some(feature) = plan.features.iter().find(|f| f.key == key) {
            // `t(feature.label, { defaultValue: key })`
            let label = crate::i18n::lookup(&feature.label)
                .map(str::to_owned)
                .unwrap_or_else(|| key.to_owned());
            return SharedString::from(label);
        }
    }
    SharedString::from(key.to_owned())
}

/// React: `"123MB"` → `"123 MB"`.
fn humanize_size(value: &str) -> String {
    for unit in ["MB", "GB"] {
        if let Some(prefix) = value.strip_suffix(unit) {
            if prefix.ends_with(|c: char| c.is_ascii_digit()) {
                return format!("{prefix} {unit}");
            }
        }
    }
    value.to_owned()
}

/// Current wall-clock in epoch milliseconds.
fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as f64)
        .unwrap_or(0.0)
}

/// Parse an ISO-8601 timestamp (`YYYY-MM-DDTHH:MM:SS...`) to epoch milliseconds. Returns 0 when it
/// cannot be parsed; only the date part is needed for the manage view, so a lenient parse is fine.
fn parse_ms(value: &str) -> f64 {
    let Some((date, _)) = split_datetime(value) else {
        return 0.0;
    };
    let (y, m, d) = date;
    days_from_civil(y, m, d) as f64 * 86_400_000.0
}

/// Formats an ISO date as `d MMMM yyyy` in the interface language.
fn format_date(value: &str) -> String {
    match split_datetime(value) {
        Some(((y, m, d), _)) => crate::dates::label(
            crate::dates::Ymd { y: y as i32, m: m.clamp(1, 12) as u32, d: d.clamp(1, 31) as u32 },
            crate::dates::DateStyle::Long,
        ),
        None => value.to_owned(),
    }
}

fn split_datetime(value: &str) -> Option<((i64, i64, i64), ())> {
    let date_part = value.split(['T', ' ']).next()?;
    let mut it = date_part.split('-');
    let y = it.next()?.parse::<i64>().ok()?;
    let m = it.next()?.parse::<i64>().ok()?;
    let d = it.next()?.parse::<i64>().ok()?;
    Some(((y, m, d), ()))
}

/// Days since 1970-01-01 (Howard Hinnant's civil-from-days inverse).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localized_formatting_matches_the_web() {
        // Thousands grouping per locale (Intl.NumberFormat).
        assert_eq!(group_thousands_with(1_234_567, '.'), "1.234.567");
        assert_eq!(group_thousands_with(1_234_567, ','), "1,234,567");
        assert_eq!(group_thousands_with(999, '.'), "999");
        assert_eq!(locale_number(-2_000), "-2.000");
        assert_eq!(seps_for("en"), (',', '.'));
        assert_eq!(seps_for("tr"), ('.', ','));
        assert_eq!(seps_for("fr"), ('\u{202f}', ','));

        // The manage view writes the date out in the interface language.
        let long = |y, m, d| crate::dates::label(crate::dates::Ymd { y, m, d }, crate::dates::DateStyle::Long);
        assert_eq!(format_date("2026-01-14T00:00:00Z"), long(2026, 1, 14));
        assert_eq!(format_date("2027-12-03"), long(2027, 12, 3));
        assert_eq!(format_date(""), "");

        assert_eq!(humanize_size("2GB"), "2 GB");
        assert_eq!(humanize_size("512MB"), "512 MB");
        assert_eq!(humanize_size("unlimited"), "unlimited");
    }
}
