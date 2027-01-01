//! "Sunucuyu Güçlendir" (`GuildFuelModal.tsx`, `PlaceFuelModal.tsx`, `BoostersList.tsx`): the full-screen fuel page of a
//! server — level badge with a radial progress, the server in the middle, the fuel stock with its streak tooltip and the
//! buy key, the info panel (my fuel / boosters), the tier hero with the progress bar and its pins, the place key, the tier
//! comparison — and the dialog that places fuel. Buying fuel is `fuel_pack.rs`.
use super::{HomeView, Modal};
use crate::{
    i18n::{format, tr},
    input::{Edited, TextInput},
    rest::types::fuel::*,
    theme::{alpha, Theme},
    ui::{icon, Dialog},
};
use gpui::{
    div, linear_color_stop, linear_gradient, prelude::*, px, relative, AnyElement, Context, Entity, FontWeight, Rgba, SharedString,
};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hover {
    None,
    Level,
    Currency,
}

pub(super) struct Fuel {
    pub guild: String,
    status: Option<GuildFuelStatus>,
    status_failed: bool,
    user: Option<UserFuelState>,
    boosters: Vec<GuildBooster>,
    boosters_loading: bool,
    // the place dialog
    place_open: bool,
    amount: i64,
    custom: bool,
    custom_input: Entity<TextInput>,
    confirmed: bool,
    auto_renew: bool,
    placing: bool,
    // the info panel
    info_open: bool,
    info_top: bool,
    loading_more: bool,
    hover: Hover,
    /// `+N XP` that popped up after the gateway raised the xp.
    xp_gain: Option<(i64, Instant)>,
}

// The service selects a single source, preferring Nexus for amounts it covers.
fn placement_max(user: &UserFuelState) -> i64 {
    user.subscription.available.max(user.inventory.balance)
}

fn rgb(hex: u32) -> Rgba {
    gpui::rgb(hex)
}

/// `TIER_COLORS` and the pin palette: top of the hero, the colour it fades to, the accent, the pin shades.
struct Palette {
    top: Rgba,
    via: Rgba,
    accent: Rgba,
    active: Rgba,
    passed: Rgba,
    locked: Rgba,
    passed_icon: Rgba,
    locked_icon: Rgba,
}

fn palette(tier: i64) -> Palette {
    match tier {
        1 => Palette { top: rgb(0x022c22), via: rgb(0x064e3b), accent: rgb(0x34d399), active: rgb(0x059669), passed: rgb(0x065f46), locked: rgb(0x022c22), passed_icon: rgb(0x6ee7b7), locked_icon: rgb(0x047857) },
        2 => Palette { top: rgb(0x2e1065), via: rgb(0x581c87), accent: rgb(0xa78bfa), active: rgb(0x7c3aed), passed: rgb(0x5b21b6), locked: rgb(0x2e1065), passed_icon: rgb(0xc4b5fd), locked_icon: rgb(0x6d28d9) },
        3 => Palette { top: rgb(0x451a03), via: rgb(0x7c2d12), accent: rgb(0xfbbf24), active: rgb(0xd97706), passed: rgb(0x92400e), locked: rgb(0x451a03), passed_icon: rgb(0xfcd34d), locked_icon: rgb(0xb45309) },
        _ => Palette { top: rgb(0x0f172a), via: rgb(0x1e293b), accent: rgb(0x94a3b8), active: rgb(0x64748b), passed: rgb(0x475569), locked: rgb(0x475569), passed_icon: rgb(0xcbd5e1), locked_icon: rgb(0x94a3b8) },
    }
}

const TIER_ICONS: [&str; 4] = [
    "icons/solar-ghost-bold-duotone.svg",
    "icons/solar-bottle-bold-duotone.svg",
    "icons/solar-gas-station-bold-duotone.svg",
    "icons/solar-rocket-2-bold-duotone.svg",
];

/// `COMPARISON_FEATURES`: a text per tier, or a tick / dash.
enum Cell {
    Text(&'static str),
    Tick(bool),
}

fn comparison() -> Vec<(&'static str, [Cell; 4])> {
    use Cell::{Text, Tick};
    vec![
        ("emoji_slots", [Text("50"), Text("100"), Text("150"), Text("250")]),
        ("animated_emoji_slots", [Text("50"), Text("100"), Text("150"), Text("250")]),
        ("upload_limit", [Text("25MB"), Text("25MB"), Text("50MB"), Text("100MB")]),
        ("server_avatar", [Tick(true), Tick(true), Tick(true), Tick(true)]),
        ("custom_banner", [Tick(true), Tick(true), Tick(true), Tick(true)]),
        ("animated_icon", [Tick(false), Tick(true), Tick(true), Tick(true)]),
        ("server_tag", [Tick(false), Tick(false), Tick(true), Tick(true)]),
        ("animated_banner", [Tick(false), Tick(false), Tick(false), Tick(true)]),
        ("vanity_url", [Tick(false), Tick(false), Tick(false), Tick(true)]),
        ("custom_theme", [Tick(false), Tick(false), Tick(false), Tick(true)]),
    ]
}

fn renewal_summary_key(placement: &FuelPlacement) -> &'static str {
    match (&placement.source, placement.auto_renew) {
        (_, false) => "fuel.management.off",
        (ItemFuelSource::Subscription, true) => "fuel.management.nexusRenewal",
        _ => "fuel.management.inventoryRenewal",
    }
}

/// `formatTimeRemaining`: days, else hours; empty when it is past.
fn time_remaining(date: &str) -> String {
    let Ok(at) = chrono::DateTime::parse_from_rfc3339(date) else { return String::new() };
    let diff = at.timestamp_millis() - chrono::Utc::now().timestamp_millis();
    if diff <= 0 {
        return String::new();
    }
    let days = diff / 86_400_000;
    if days > 0 {
        return format("fuel.time.days", &[("count", &days.to_string())]);
    }
    format("fuel.time.hours", &[("count", &(diff / 3_600_000).to_string())])
}

/// The radial progress of the level (`levelProgress`, clamped to 0..1).
fn level_progress(progress: &LevelProgress) -> f32 {
    let raw = if progress.is_max_level {
        1.0
    } else {
        match progress.xp_needed_for_next {
            Some(needed) if needed != 0 => progress.xp_in_current_level as f32 / (progress.xp_in_current_level + needed) as f32,
            _ => 1.0,
        }
    };
    if raw.is_finite() { raw.clamp(0.0, 1.0) } else { 1.0 }
}

impl HomeView {
    pub(crate) fn open_guild_fuel(&mut self, guild: String, cx: &mut Context<Self>) {
        self.close_guild_action(cx);
        let custom_input = cx.new(|cx| TextInput::new("1", false, cx).with_digits_only().with_max_len(9).with_text_size(12.0));
        cx.subscribe(&custom_input, |this, input, _: &Edited, cx| {
            // `Number(raw)` clamped to the stock; an empty field is 0 until it is left
            let text = input.read(cx).text().to_owned();
            if let Some(Modal::Fuel(state)) = this.guild_actions.modal.as_mut() {
                let max = state.user.as_ref().map_or(0, placement_max);
                state.amount = text.parse::<i64>().unwrap_or(0).clamp(0, max);
            }
            cx.notify();
        })
        .detach();
        self.guild_actions.modal = Some(Modal::Fuel(Fuel {
            guild,
            status: None,
            status_failed: false,
            user: None,
            boosters: Vec::new(),
            boosters_loading: true,
            place_open: false,
            amount: 1,
            custom: false,
            custom_input,
            confirmed: false,
            auto_renew: false,
            placing: false,
            info_open: false,
            info_top: false,
            loading_more: false,
            hover: Hover::None,
            xp_gain: None,
        }));
        self.load_guild_fuel(cx);
    }

    fn fuel_state(&mut self) -> Option<&mut Fuel> {
        match self.guild_actions.modal.as_mut() {
            Some(Modal::Fuel(state)) => Some(state),
            _ => None,
        }
    }

    /// The three fetches of the page: the guild's status, its boosters, the stock of this account.
    pub(super) fn load_guild_fuel(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.fuel_state() else { return };
        state.status_failed = false;
        state.boosters_loading = true;
        let guild = state.guild.clone();
        let serial = self.guild_actions.serial;
        self.run_in_background(
            {
                let guild = guild.clone();
                move |api| crate::rest::fuel::get_guild_fuel_status(&api, &guild)
            },
            move |this, result, cx| {
                if this.guild_actions.serial != serial {
                    return;
                }
                if let Some(state) = this.fuel_state() {
                    match result {
                        Ok(status) => state.status = Some(status),
                        Err(_) => state.status_failed = state.status.is_none(),
                    }
                }
                cx.notify();
            },
            cx,
        );
        self.run_in_background(
            {
                let guild = guild.clone();
                move |api| crate::rest::fuel::get_guild_boosters(&api, &guild)
            },
            move |this, result, cx| {
                if this.guild_actions.serial != serial {
                    return;
                }
                if let Some(state) = this.fuel_state() {
                    state.boosters_loading = false;
                    if let Ok(boosters) = result {
                        state.boosters = boosters;
                    }
                }
                cx.notify();
            },
            cx,
        );
        self.reload_fuel_stock(cx);
    }

    fn reload_fuel_stock(&mut self, cx: &mut Context<Self>) {
        let serial = self.guild_actions.serial;
        self.run_in_background(
            |api| crate::rest::fuel::get_user_fuel(&api, None),
            move |this, result, cx| {
                if this.guild_actions.serial != serial {
                    return;
                }
                if let (Some(state), Ok(user)) = (this.fuel_state(), result) {
                    state.user = Some(user);
                }
                cx.notify();
            },
            cx,
        );
    }

    /// `fetchUserFuelPage`: the next page of my placements, appended without repeats.
    fn fuel_load_more(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.fuel_state() else { return };
        let Some(pagination) = state.user.as_ref().and_then(|user| user.placements_pagination.clone()) else { return };
        if state.loading_more {
            return;
        }
        state.loading_more = true;
        let serial = self.guild_actions.serial;
        self.run_in_background(
            move |api| {
                crate::rest::fuel::get_user_fuel(&api, Some(&crate::rest::fuel::GetUserFuelParams { page: Some(pagination.page + 1), limit: Some(pagination.limit) }))
            },
            move |this, result, cx| {
                if this.guild_actions.serial != serial {
                    return;
                }
                if let Some(state) = this.fuel_state() {
                    state.loading_more = false;
                    if let (Some(user), Ok(page)) = (state.user.as_mut(), result) {
                        for placement in page.placements {
                            if !user.placements.iter().any(|known| known.placement_id == placement.placement_id) {
                                user.placements.push(placement);
                            }
                        }
                        user.placements_pagination = page.placements_pagination;
                    }
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    /// `handlePlace`: the amount goes to the server; the page then shows the new level at once.
    fn place_guild_fuel(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.fuel_state() else { return };
        let max = state.user.as_ref().map_or(0, placement_max);
        if state.placing || !state.confirmed || state.amount <= 0 || state.amount > max {
            return;
        }
        state.placing = true;
        let (guild, amount, auto_renew) = (state.guild.clone(), state.amount, state.auto_renew);
        let source = if state.user.as_ref().is_some_and(|u| u.subscription.available >= amount) {
            ItemFuelSource::Subscription
        } else {
            ItemFuelSource::Purchased
        };
        let serial = self.guild_actions.serial;
        let target_guild = guild.clone();
        self.run_in_background(
            move |api| crate::rest::fuel::place_fuel(&api, &guild, &PlaceFuelPayload { amount, source: Some(source), auto_renew }),
            move |this, result, cx| {
                // The placement still applies if the user closed the fuel dialog meanwhile.
                if result.is_ok() {
                    if let Some(user) = this.data().map(|data| data.me.id) {
                        this.refresh_member_roles(user, &target_guild, None, cx);
                    }
                }
                if this.guild_actions.serial != serial {
                    return;
                }
                match result {
                    Ok(placed) => {
                        if let Some(state) = this.fuel_state() {
                            state.placing = false;
                            state.place_open = false;
                            state.amount = 1;
                            state.custom = false;
                            state.confirmed = false;
                            if let Some(status) = state.status.as_mut() {
                                status.fuel_level = placed.new_fuel_level;
                                status.boost_tier = placed.boost_tier;
                            }
                            if let Some(user) = state.user.as_mut() {
                                user.total_placeable -= amount;
                                if user.subscription.available >= amount {
                                    user.subscription.available -= amount;
                                    user.subscription.placed += amount;
                                } else {
                                    user.inventory.balance -= amount;
                                }
                            }
                        }
                        this.reload_fuel_stock(cx);
                    }
                    Err(_) => {
                        if let Some(state) = this.fuel_state() {
                            state.placing = false;
                        }
                    }
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    /// The fuel of the stock that can still be placed (0 while it loads).
    fn guild_fuel_placeable(&self) -> i64 {
        match &self.guild_actions.modal {
            Some(Modal::Fuel(state)) => state.user.as_ref().map_or(0, |user| user.total_placeable),
            _ => 0,
        }
    }

    /// `onPlaceClick`: nothing in the stock opens the buy dialog, otherwise the place dialog.
    fn fuel_place_clicked(&mut self, cx: &mut Context<Self>) {
        if self.guild_fuel_placeable() <= 0 {
            self.open_fuel_pack(cx);
            return;
        }
        if let Some(state) = self.fuel_state() {
            state.place_open = true;
            state.auto_renew = false;
            state.confirmed = false;
            state.amount = state.amount.clamp(1, state.user.as_ref().map_or(1, |user| placement_max(user).max(1)));
        }
        cx.notify();
    }

    /// Esc: the place dialog, the buy dialog, the info panel, the page.
    pub(crate) fn fuel_escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self.fuel_state().is_none() {
            return false;
        }
        if self.fuel_state().is_some_and(|state| state.place_open) {
            if let Some(state) = self.fuel_state() {
                if !state.placing {
                    state.place_open = false;
                }
            }
        } else if self.close_fuel_pack(cx) {
        } else if self.fuel_state().is_some_and(|state| state.info_open) {
            if let Some(state) = self.fuel_state() {
                state.info_open = false;
            }
        } else {
            self.close_guild_action(cx);
        }
        cx.notify();
        true
    }

    /// The gateway's fuel events (`useGuildFuel`, `useUserFuel`): the page follows them while it is open.
    pub(crate) fn guild_fuel_event(&mut self, kind: &str, data: &serde_json::Value, cx: &mut Context<Self>) -> bool {
        let int = |key: &str| data[key].as_i64();
        let guild = crate::wire::id(&data["guild_id"]);
        if kind.starts_with("fuel_") {
            if let Some(pending) = data["fuel_attention"].as_bool() {
                self.stores.fuel_attention = pending;
                self.refresh_frozen_shell(cx);
                cx.notify();
            }
        }
        match kind {
            "guild_fuel_update" | "guild_boost_tier_change" | "guild_level_up" => {
                let Some(state) = self.fuel_state().filter(|state| Some(&state.guild) == guild.as_ref()) else { return false };
                let Some(status) = state.status.as_mut() else { return false };
                let before = status.guild_xp;
                match kind {
                    "guild_fuel_update" => {
                        status.fuel_level = int("fuel_level").unwrap_or(status.fuel_level);
                        status.boost_tier = int("boost_tier").unwrap_or(status.boost_tier);
                        status.guild_xp = int("guild_xp").unwrap_or(status.guild_xp);
                        status.guild_level = int("guild_level").unwrap_or(status.guild_level);
                    }
                    "guild_boost_tier_change" => {
                        status.boost_tier = int("new_tier").unwrap_or(status.boost_tier);
                        status.fuel_level = int("fuel_level").unwrap_or(status.fuel_level);
                        status.guild_xp = int("guild_xp").unwrap_or(status.guild_xp);
                        status.guild_level = int("guild_level").unwrap_or(status.guild_level);
                    }
                    _ => {
                        status.guild_level = int("new_level").unwrap_or(status.guild_level);
                        status.guild_xp = int("guild_xp").unwrap_or(status.guild_xp);
                        if let Ok(progress) = serde_json::from_value(data["level_progress"].clone()) {
                            status.level_progress = progress;
                        }
                    }
                }
                // the `+N XP` bubble of `GuildLevelBadge`, for 2.5 seconds
                if status.guild_xp > before {
                    state.xp_gain = Some((status.guild_xp - before, Instant::now()));
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(2600)).await;
                        let _ = this.update(cx, |_, cx| cx.notify());
                    })
                    .detach();
                }
                cx.notify();
                true
            }
            "fuel_attention_updated" => {
                self.settings_fetch_fuel(cx);
                true
            }
            "fuel_renewal_failed" | "fuel_renewal_success" => {
                self.settings_fetch_fuel(cx);
                if self.fuel_state().is_some() {
                    self.reload_fuel_stock(cx);
                }
                if kind == "fuel_renewal_failed" {
                    let name = guild.unwrap_or_default();
                    self.toast(
                        crate::auth::ToastKind::Warning,
                        &crate::i18n::format("fuel.refreshFailed", &[("name", &name)]),
                        crate::i18n::tr("fuel.refillWarning"),
                        cx,
                    );
                }
                true
            }
            "fuel_inventory_updated" | "app_resumed" => {
                self.settings_fetch_fuel(cx);
                false
            }
            _ => false,
        }
    }

    // -----------------------------------------------------------------------------------------------------------
    // Rendering
    // -----------------------------------------------------------------------------------------------------------

    pub(super) fn guild_fuel_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(Modal::Fuel(state)) = self.guild_actions.modal.as_ref() else { return div().into_any_element() };
        let guild = state.guild.clone();
        let name_and_avatar = self.data().and_then(|data| data.guilds.iter().find(|g| g.id == guild)).map(|g| (g.name.clone(), g.avatar_url.clone()));
        let (name, avatar_url) = name_and_avatar.unwrap_or_default();
        let (place_open, info_open, hover) = (state.place_open, state.info_open, state.hover);
        let status = state.status.clone();
        let status_failed = state.status_failed;
        let user = state.user.clone();
        let xp_gain = state.xp_gain.filter(|(_, at)| at.elapsed() < Duration::from_millis(2500)).map(|(gain, _)| gain);

        let level_badge = status.as_ref().map(|status| self.fuel_level_badge(status, xp_gain, hover == Hover::Level, cx));
        let guild_chip = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .h(px(44.0))
            .pl(px(8.0))
            .pr(px(16.0))
            .rounded_full()
            .bg(alpha(crate::theme::tw::black(), 0.4))
            .border_1()
            .border_color(alpha(crate::theme::tw::white(), 0.1))
            .child(self.avatar(avatar_url.as_deref(), &name, 28.0, 10.0, cx))
            .child(
                div()
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(alpha(crate::theme::tw::white(), 0.9))
                    .child(SharedString::from(if name.is_empty() { "Guild".to_owned() } else { name.clone() })),
            );
        let currency = user.as_ref().map(|user| self.fuel_currency_badge(user, hover == Hover::Currency, cx));
        let round_key = |id: &'static str, path: &'static str, active: bool| {
            div()
                .id(id)
                .size(px(40.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_1()
                .cursor_pointer()
                .when(active, |key| key.bg(alpha(crate::theme::tw::white(), 0.15)).border_color(alpha(crate::theme::tw::white(), 0.2)))
                .when(!active, |key| {
                    key.bg(alpha(crate::theme::tw::black(), 0.4)).border_color(alpha(crate::theme::tw::white(), 0.1)).hover(|s| s.bg(alpha(crate::theme::tw::black(), 0.6)))
                })
                .child(icon(path, 20.0, if active { crate::theme::tw::white() } else { alpha(crate::theme::tw::white(), 0.7) }))
        };
        let hud = div()
            .absolute()
            .top(px(24.0))
            .left(px(24.0))
            .right(px(24.0))
            .flex()
            .items_start()
            .justify_between()
            .child(div().w(px(220.0)).flex().justify_start().child(level_badge.unwrap_or_else(|| div().into_any_element())))
            .child(guild_chip)
            .child(
                div()
                    .w(px(220.0))
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(4.0))
                    .children(currency)
                    .child(round_key("fuel-info-toggle", "icons/solar-users-group-rounded-bold-duotone.svg", info_open).on_click(cx.listener(|this, _, _, cx| {
                        if let Some(state) = this.fuel_state() {
                            state.info_open = !state.info_open;
                        }
                        cx.notify();
                    })))
                    .child(round_key("fuel-close", "icons/lucide-x.svg", false).on_click(cx.listener(|this, _, _, cx| this.close_guild_action(cx)))),
            );

        let body: AnyElement = match &status {
            Some(status) => self.fuel_page_body(status, user.as_ref(), cx),
            None if status_failed => div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .child(div().text_size(px(14.0)).text_color(Theme::text_muted()).child(tr("common.error")))
                .child(
                    crate::ui::Btn::new("guild-fuel-retry", tr("common.retry")).on_click(cx.listener(|this, _, _, cx| {
                        this.load_guild_fuel(cx);
                        cx.notify();
                    })),
                )
                .into_any_element(),
            None => div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .child(crate::ui::spinner("guild-fuel-loading", 40.0, Theme::accent_primary()))
                .child(div().text_size(px(14.0)).text_color(Theme::text_muted()).child(SharedString::from(format!("{}...", tr("common.loading")))))
                .into_any_element(),
        };

        let panel = info_open.then(|| self.fuel_info_panel(cx));
        let place = place_open.then(|| self.fuel_place_dialog(&name, cx));
        let page = div()
            .id("guild-fuel-page")
            .absolute()
            .inset_0()
            .occlude()
            .bg(Theme::surface_base())
            .flex()
            .flex_col()
            .child(body)
            .child(hud)
            .children(panel);
        // inset_0: the page is sized against this wrapper, a zero-sized one collapses it to the corner it sits in
        div()
            .absolute()
            .inset_0()
            .child(gpui::deferred(page).with_priority(235))
            .children(place)
            .into_any_element()
    }

    /// `GuildLevelBadge`: the level in a ring that fills with the xp, the xp, a tooltip, the `+N XP` bubble.
    fn fuel_level_badge(&mut self, status: &GuildFuelStatus, gain: Option<i64>, hovered: bool, cx: &mut Context<Self>) -> AnyElement {
        let progress = level_progress(&status.level_progress);
        let level = status.guild_level;
        let xp = status.guild_xp;
        let next = (!status.level_progress.is_max_level).then_some(status.level_progress.next_level_xp).flatten();
        let ring = gpui::canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                use gpui::{point, PathBuilder};
                let center = bounds.center();
                // the web draws r=15 in a 36 box shown at 32px, with a 3 stroke
                let radius = 15.0_f32 * 32.0 / 36.0;
                let mut arc = |degrees: f32, color: Rgba| {
                    // from 12 o'clock clockwise
                    let mut path = PathBuilder::stroke(px(3.0 * 32.0 / 36.0));
                    let start = -std::f32::consts::FRAC_PI_2;
                    let point_at = |angle: f32| point(center.x + px(angle.cos() * radius), center.y + px(angle.sin() * radius));
                    let steps = (degrees / 6.0).ceil().max(1.0) as usize;
                    path.move_to(point_at(start));
                    for step in 1..=steps {
                        let angle = start + (degrees * step as f32 / steps as f32).to_radians();
                        path.line_to(point_at(angle));
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, color);
                    }
                };
                arc(359.9, alpha(crate::theme::tw::white(), 0.1));
                if progress > 0.0 {
                    arc((progress * 359.9).max(1.0), rgb(0xa78bfa));
                }
            },
        )
        .absolute()
        .inset_0();
        let badge = div()
            .id("fuel-level-badge")
            .h(px(44.0))
            .pl(px(6.0))
            .pr(px(12.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .rounded_full()
            .bg(alpha(crate::theme::tw::black(), 0.4))
            .border_1()
            .border_color(alpha(crate::theme::tw::white(), 0.1))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if let Some(state) = this.fuel_state() {
                    state.hover = if *hovered { Hover::Level } else if state.hover == Hover::Level { Hover::None } else { state.hover };
                }
                cx.notify();
            }))
            .child(
                div()
                    .relative()
                    .size(px(32.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ring)
                    .child(div().text_size(px(12.0)).font(crate::theme::tabular(crate::theme::inter(FontWeight::BLACK))).text_color(crate::theme::tw::white()).child(SharedString::from(level.to_string()))),
            )
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(4.0))
                    .text_size(px(14.0))
                    .font(crate::theme::tabular(crate::theme::inter(FontWeight::SEMIBOLD)))
                    .text_color(alpha(crate::theme::tw::white(), 0.7))
                    .child(SharedString::from(crate::nexus::locale_number(xp)))
                    .child(div().text_size(px(12.0)).text_color(alpha(crate::theme::tw::white(), 0.4)).child("XP")),
            );
        let tooltip = hovered.then(|| {
            div()
                .absolute()
                .top(px(52.0))
                .left(px(0.0))
                .px(px(16.0))
                .py(px(12.0))
                .rounded(px(12.0))
                .bg(alpha(crate::theme::tw::black(), 0.8))
                .border_1()
                .border_color(alpha(crate::theme::tw::white(), 0.08))
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(div().text_size(px(11.0)).text_color(alpha(crate::theme::tw::white(), 0.5)).child(tr("fuel.level")))
                .child(div().text_size(px(12.0)).font(crate::theme::tabular(crate::theme::inter(FontWeight::BOLD))).text_color(rgb(0xa78bfa)).child(SharedString::from(level.to_string())))
                .child(div().w(px(1.0)).h(px(14.0)).bg(alpha(crate::theme::tw::white(), 0.1)))
                .child(div().text_size(px(11.0)).text_color(alpha(crate::theme::tw::white(), 0.5)).child(tr("fuel.xp")))
                .child(
                    div()
                        .flex()
                        .text_size(px(12.0))
                        .font(crate::theme::tabular(crate::theme::inter(FontWeight::BOLD)))
                        .text_color(crate::theme::tw::white())
                        .child(SharedString::from(crate::nexus::locale_number(xp)))
                        .children(next.map(|next| {
                            div().text_color(alpha(crate::theme::tw::white(), 0.3)).child(SharedString::from(format!(" / {}", crate::nexus::locale_number(next))))
                        })),
                )
        });
        let bubble = gain.map(|gain| {
            div()
                .absolute()
                .top(px(-4.0))
                .right(px(-8.0))
                .px(px(8.0))
                .py(px(2.0))
                .rounded_full()
                .bg(rgb(0x10b981))
                .text_size(px(10.0))
                .font(crate::theme::tabular(crate::theme::inter(FontWeight::BOLD)))
                .text_color(crate::theme::tw::white())
                .child(SharedString::from(format!("+{gain} XP")))
        });
        div().relative().child(badge).children(bubble).children(tooltip).into_any_element()
    }

    /// `FuelCurrencyBadge`: the stock, the buy key and the tooltip with the streak.
    fn fuel_currency_badge(&mut self, user: &UserFuelState, hovered: bool, cx: &mut Context<Self>) -> AnyElement {
        let white = crate::theme::tw::white();
        let streak = user.streak.clone();
        let badge = div()
            .id("fuel-currency")
            .h(px(40.0))
            .flex()
            .items_center()
            .rounded_full()
            .bg(alpha(crate::theme::tw::black(), 0.4))
            .border_1()
            .border_color(alpha(white, 0.1))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if let Some(state) = this.fuel_state() {
                    state.hover = if *hovered { Hover::Currency } else if state.hover == Hover::Currency { Hover::None } else { state.hover };
                }
                cx.notify();
            }))
            .child(
                div()
                    .pl(px(10.0))
                    .pr(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(icon("icons/solar-gas-station-bold-duotone.svg", 20.0, crate::theme::tw::amber_400()))
                    .child(div().text_size(px(14.0)).font(crate::theme::tabular(crate::theme::inter(FontWeight::BOLD))).text_color(white).child(SharedString::from(user.total_placeable.to_string()))),
            )
            .child(div().w(px(1.0)).h(px(20.0)).bg(alpha(white, 0.1)))
            .child(
                div()
                    .id("guild-fuel-buy")
                    .size(px(36.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .hover(|s| s.bg(alpha(white, 0.1)))
                    .child(icon("icons/lucide-plus.svg", 16.0, Theme::accent_primary()))
                    .on_click(cx.listener(|this, _, _, cx| this.open_fuel_pack(cx))),
            );
        let tooltip = hovered.then(|| {
            let row = |path: &'static str, tint: Rgba, label: SharedString, value: SharedString, unit: Option<SharedString>| {
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(icon(path, 14.0, tint))
                            .child(div().text_size(px(11.0)).text_color(alpha(white, 0.5)).child(label)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(4.0))
                            .text_size(px(14.0))
                            .font(crate::theme::tabular(crate::theme::inter(FontWeight::BOLD)))
                            .text_color(white)
                            .child(value)
                            .children(unit.map(|unit| div().text_size(px(10.0)).font(crate::theme::inter(FontWeight::NORMAL)).text_color(alpha(white, 0.3)).child(unit))),
                    )
            };
            let mut weeks = div().flex().items_center().gap(px(4.0));
            for week in 1..=4 {
                weeks = weeks.child(div().flex_1().h(px(6.0)).rounded_full().bg(if streak.current >= week { crate::theme::tw::emerald_400() } else { alpha(white, 0.08) }));
            }
            div()
                .absolute()
                .top(px(48.0))
                .right(px(0.0))
                .w(px(224.0))
                .p(px(14.0))
                .rounded(px(12.0))
                .bg(alpha(crate::theme::tw::black(), 0.8))
                .border_1()
                .border_color(alpha(white, 0.08))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(row("icons/solar-gas-station-bold-duotone.svg", crate::theme::tw::amber_400(), crate::i18n::tr("fuel.tank").into(), user.total_placeable.to_string().into(), None))
                .child(div().h(px(1.0)).bg(alpha(white, 0.06)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(row("icons/solar-graph-up-bold-duotone.svg", crate::theme::tw::emerald_400(), tr("fuel.streak").into(), streak.current.to_string().into(), Some(tr("fuel.streakUnit").into())))
                        .child(weeks)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(div().text_size(px(10.0)).text_color(alpha(white, 0.3)).child(crate::i18n::tr("fuel.weeklyBonus")))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                        .text_color(crate::theme::tw::emerald_400())
                                        .child(SharedString::from(format!("+{} fuel", streak.next_bonus))),
                                ),
                        ),
                )
        });
        div().relative().child(badge).children(tooltip).into_any_element()
    }

    /// The scrolling content: hero, tier bar, place key, comparison.
    fn fuel_page_body(&mut self, status: &GuildFuelStatus, user: Option<&UserFuelState>, cx: &mut Context<Self>) -> AnyElement {
        let tier = status.boost_tier.clamp(0, 3);
        let colors = palette(tier);
        let white = crate::theme::tw::white();
        let viewport = self.viewport_h;
        let viewport_w = self.viewport_w;
        // `text-4xl md:text-6xl lg:text-7xl`
        let heading_size = if self.viewport_w >= 1024.0 { 72.0 } else if self.viewport_w >= 768.0 { 60.0 } else { 36.0 };
        let accent_text: gpui::Hsla = colors.accent.into();

        let place_key = {
            let (bg, fg) = match tier {
                0 => (white, rgb(0x0f172a)),
                1 => (rgb(0x10b981), white),
                2 => (rgb(0x8b5cf6), white),
                _ => (rgb(0xf59e0b), white),
            };
            div()
                .id("fuel-place-key")
                .px(px(40.0))
                .h(px(56.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .rounded(px(16.0))
                .bg(bg)
                .text_color(fg)
                .text_size(px(16.0))
                .font(crate::theme::inter(FontWeight::BOLD))
                .cursor_pointer()
                .hover(|s| s.opacity(0.9))
                .child(icon("icons/solar-gas-station-bold-duotone.svg", 20.0, fg))
                .child(tr("fuel.placeButton"))
                .on_click(cx.listener(|this, _, _, cx| this.fuel_place_clicked(cx)))
        };
        let hero = div()
            .relative()
            .w_full()
            .flex_none()
            .overflow_hidden()
            .bg(linear_gradient(180.0, linear_color_stop(colors.top, 0.0), linear_color_stop(colors.via, 1.0)))
            .child(div().absolute().top(relative(0.08)).left(relative(0.08)).child(icon("icons/solar-gas-station-bold-duotone.svg", 192.0, alpha(white, 0.06))))
            .child(div().absolute().top(relative(0.15)).right(relative(0.12)).child(icon("icons/solar-gas-station-bold-duotone.svg", 144.0, alpha(white, 0.05))))
            .child(div().absolute().bottom(relative(0.2)).left(relative(0.15)).child(icon("icons/solar-rocket-2-bold-duotone.svg", 160.0, alpha(white, 0.04))))
            .child(
                div()
                    .absolute()
                    .bottom(px(0.0))
                    .left(px(0.0))
                    .right(px(0.0))
                    .h(px(160.0))
                    .bg(linear_gradient(0.0, linear_color_stop(Theme::surface_base(), 0.0), linear_color_stop(alpha(Theme::surface_base(), 0.0), 1.0))),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .max_w(px(1024.0))
                    .mx_auto()
                    .px(px(48.0))
                    .pt(px(112.0))
                    .pb(px(112.0))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .w_full()
                            .mb(px(64.0))
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(crate::nexus::hero::heading(tr("fuel.heroHeadline").into(), heading_size, None))
                            .child(crate::nexus::hero::heading(tr("fuel.heroHeadlineAccent").into(), heading_size, Some(accent_text)))
                            .child(
                                div()
                                    .mt(px(16.0))
                                    .w(px((self.viewport_w - 96.0).clamp(200.0, 512.0)))
                                    .flex_none()
                                    .whitespace_normal()
                                    .text_center()
                                    .text_size(px(18.0))
                                    .line_height(px(28.0))
                                    .text_color(alpha(white, 0.5))
                                    .child(tr("fuel.heroDescription")),
                            ),
                    )
                    .child(div().mb(px(64.0)).child(self.fuel_tier_bar(status, tier)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(16.0))
                            .child(place_key)
                            .children(user.and_then(|u| u.recent_renewals.first()).map(|last| {
                                let date = chrono::DateTime::parse_from_rfc3339(&last.created_at)
                                    .map(|d| crate::dates::date(&d.with_timezone(&chrono::Local), crate::dates::DateStyle::Medium))
                                    .unwrap_or_default();
                                let name = if last.guild_name.is_empty() {
                                    format("fuel.management.unknown", &[("id", &last.guild_id)])
                                } else {
                                    last.guild_name.clone()
                                };
                                div().max_w(px((viewport_w - 96.0).max(200.0))).text_center().whitespace_normal()
                                    .text_size(px(14.0)).text_color(alpha(white, 0.8))
                                    .child(format("fuel.management.last", &[("date", &date), ("name", &name), ("amount", &last.amount.to_string())]))
                            }))
                            .children(user.filter(|u| u.subscription.placed > 0).map(|u| {
                                div().text_size(px(14.0)).text_color(alpha(white, 0.8))
                                    .child(format("fuel.management.assigned", &[("placed", &u.subscription.placed.to_string()), ("total", &u.subscription.total_slots.to_string())]))
                            }))
                            .child(
                                div().id("open-fuel-settings").cursor_pointer().text_size(px(14.0)).text_color(alpha(white, 0.85))
                                    .flex().items_center().gap(px(8.0))
                                    .child(div().underline().child(tr("fuel.management.manage")))
                                    .when(self.stores.fuel_attention, |row| {
                                        row.child(jubbio_ui::UnreadBadge::mention(1))
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.close_guild_action(cx);
                                        this.open_settings(cx);
                                        this.settings_select_tab(crate::user_settings::Tab::Fuel, cx);
                                    })),
                            )
                            .child(
                                div()
                                    .flex()
                                    .text_size(px(14.0))
                                    .text_color(alpha(white, 0.4))
                                    .child(format("fuel.fuelActive", &[("count", &status.fuel_level.to_string())]))
                                    .children(user.map(|user| {
                                        div().text_color(alpha(white, 0.3)).child(SharedString::from(format!(
                                            " · {}",
                                            format("fuel.placeable", &[("count", &user.total_placeable.to_string())])
                                        )))
                                    })),
                            ),
                    ),
            );

        let table = self.fuel_comparison(tier, &colors);
        let tag = self.fuel_state().map(|state| state.guild.clone())
            .map(|guild| self.server_tag_fuel_link(guild, cx));
        let content = div()
            .w(px(viewport_w.min(1024.0)))
            .flex_none()
            .mx_auto()
            .px(px(48.0))
            .py(px(40.0))
            .children(tag)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .mb(px(24.0))
                    .child(
                        div()
                            .size(px(32.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(alpha(colors.accent, 0.2))
                            .bg(alpha(colors.accent, 0.1))
                            .child(icon("icons/solar-medal-ribbons-star-bold-duotone.svg", 16.0, colors.accent)),
                    )
                    .child(div().text_size(px(20.0)).font(crate::theme::inter(FontWeight::BOLD)).text_color(Theme::text_primary()).child(tr("fuel.comparison"))),
            )
            .child(table);
        let _ = viewport;
        div()
            .id("guild-fuel-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .child(hero)
            .child(content)
            .into_any_element()
    }

    /// `TierProgressBar`: the bar, its fill and the pins of the tiers with their names and amounts.
    fn fuel_tier_bar(&self, status: &GuildFuelStatus, tier: i64) -> AnyElement {
        let colors = palette(tier);
        let white = crate::theme::tw::white();
        let thresholds = &status.tier_thresholds;
        let max = thresholds.tier3.max(1) as f32;
        let level = status.fuel_level as f32;
        let overflow = level > max;
        let scale = if overflow { 0.82 } else { 1.0 };
        let fill = if overflow { (level / (max * 1.22)).min(1.0) } else { (level / max).min(1.0) };

        let mut pins: Vec<(i64, f32, i64)> = Vec::new();
        if tier == 0 {
            pins.push((0, 0.0, 0));
        }
        pins.push((1, thresholds.tier1 as f32 / max * scale, thresholds.tier1));
        pins.push((2, thresholds.tier2 as f32 / max * scale, thresholds.tier2));
        pins.push((3, thresholds.tier3 as f32 / max * scale, thresholds.tier3));

        let fill_colors = match tier {
            1 => (rgb(0x059669), rgb(0x6ee7b7)),
            2 => (rgb(0x7c3aed), rgb(0xc4b5fd)),
            3 => (rgb(0xd97706), rgb(0xfcd34d)),
            _ => (rgb(0x64748b), rgb(0xcbd5e1)),
        };
        let mut bar = div()
            .relative()
            .flex_1()
            .h(px(10.0))
            .rounded_full()
            .bg(alpha(white, 0.06))
            .child(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .h_full()
                    .w(relative(fill))
                    .rounded_full()
                    .bg(linear_gradient(90.0, linear_color_stop(fill_colors.0, 0.0), linear_color_stop(fill_colors.1, 1.0))),
            );
        for (pin_tier, position, fuel) in pins {
            let reached = tier >= pin_tier;
            let active = tier == pin_tier;
            let size = if active { 48.0 } else if reached { 44.0 } else { 36.0 };
            let background = if active { colors.active } else if reached { colors.passed } else { colors.locked };
            let glyph = if active { white } else if reached { colors.passed_icon } else { colors.locked_icon };
            let name = tr(match pin_tier {
                0 => "fuel.tierName0",
                1 => "fuel.tierName1",
                2 => "fuel.tierName2",
                _ => "fuel.tierName3",
            });
            bar = bar.child(
                div()
                    .absolute()
                    .left(relative(position))
                    .top(px(5.0 - size / 2.0))
                    .ml(px(-48.0))
                    .w(px(96.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .size(px(size))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(background)
                            .when(active, |circle| circle.border_4().border_color(alpha(white, 0.1)))
                            .child(icon(TIER_ICONS[pin_tier.clamp(0, 3) as usize], if active || reached { 20.0 } else { 16.0 }, glyph)),
                    )
                    .child(
                        div()
                            .mt(px(12.0))
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font(crate::theme::inter(FontWeight::BOLD))
                                    .text_color(if active { white } else if reached { alpha(white, 0.6) } else { alpha(white, 0.4) })
                                    .child(name),
                            )
                            .child(
                                div()
                                    .mt(px(2.0))
                                    .text_size(px(10.0))
                                    .font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL)))
                                    .text_color(if reached { alpha(white, 0.4) } else { alpha(white, 0.2) })
                                    .child(SharedString::from(format!("{fuel} {}", tr("fuel.fuelUnit")))),
                            ),
                    ),
            );
        }
        if overflow {
            bar = bar.child(
                div()
                    .absolute()
                    .top(px(18.0))
                    .right(px(0.0))
                    .flex()
                    .items_baseline()
                    .gap(px(4.0))
                    .child(div().text_size(px(12.0)).font(crate::theme::tabular(crate::theme::inter(FontWeight::BOLD))).text_color(alpha(white, 0.7)).child(SharedString::from(status.fuel_level.to_string())))
                    .child(div().text_size(px(10.0)).text_color(alpha(white, 0.4)).child(tr("fuel.fuelUnit"))),
            );
        }
        div()
            .w_full()
            .pb(px(72.0))
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(bar)
            .when(overflow, |row| row.child(icon("icons/solar-rewind-forward-bold-duotone.svg", 20.0, crate::theme::tw::amber_400())))
            .into_any_element()
    }

}

impl HomeView {
    /// `TierComparisonTable`.
    fn fuel_comparison(&self, current: i64, colors: &Palette) -> AnyElement {
        let _ = colors;
        let column = |tier: i64| -> Rgba {
            match tier {
                0 => alpha(crate::theme::tw::white(), 0.04),
                1 => alpha(rgb(0x10b981), 0.08),
                2 => alpha(rgb(0x8b5cf6), 0.08),
                _ => alpha(rgb(0xf59e0b), 0.08),
            }
        };
        let accent = |tier: i64| -> Rgba {
            match tier {
                0 => Theme::text_muted(),
                1 => rgb(0x34d399),
                2 => rgb(0xa78bfa),
                _ => rgb(0xfbbf24),
            }
        };
        let widths = [1.8_f32, 1.0, 1.0, 1.0, 1.0];
        // `grid-cols-[1.8fr_1fr_1fr_1fr_1fr]` inside `max-w-5xl px-12`: the columns get exact widths of the room the table has
        let inner = (self.viewport_w.min(1024.0) - 96.0).max(560.0);
        let total: f32 = widths.iter().sum();
        let weighted = |weight: f32| div().w(px(inner * weight / total)).flex_none();
        let mut header = div().w_full().min_h(px(48.0)).flex().border_b_1().border_color(Theme::border_default()).child(weighted(widths[0]));
        for tier in 0..4i64 {
            let active = tier == current;
            header = header.child(
                weighted(widths[tier as usize + 1]).px(px(4.0)).child(
                    div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(6.0))
                        .rounded_t(px(8.0))
                        .when(active, |cell| cell.bg(column(tier)))
                        .child(icon(TIER_ICONS[tier as usize], 16.0, if active { accent(tier) } else { alpha(Theme::text_muted(), 0.6) }))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font(crate::theme::inter(FontWeight::BOLD))
                                .text_color(if active { accent(tier) } else { Theme::text_muted() })
                                .child(match tier {
                                    0 => tr("fuel.tierName0"),
                                    1 => tr("fuel.tierName1"),
                                    2 => tr("fuel.tierName2"),
                                    _ => tr("fuel.tierName3"),
                                }),
                        ),
                ),
            );
        }
        let rows = comparison();
        let last = rows.len() - 1;
        let mut table = div().w(px(inner)).flex_none().flex().flex_col().child(header);
        for (index, (key, cells)) in rows.into_iter().enumerate() {
            let label = crate::i18n::lookup(&format!("fuel.perks.{key}")).unwrap_or_default().to_owned();
            let mut row = div()
                .w_full()
                .min_h(px(48.0))
                .flex()
                .when(index != last, |row| row.border_b_1().border_color(Theme::border_subtle()))
                .child(
                    weighted(widths[0])
                        .pr(px(16.0))
                        .flex()
                        .items_center()
                        .text_size(px(14.0))
                        .text_color(Theme::text_secondary())
                        .child(SharedString::from(label)),
                );
            for (col, cell) in cells.into_iter().enumerate() {
                let active = col as i64 == current;
                row = row.child(
                    weighted(widths[col + 1]).px(px(4.0)).child(
                        div()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(active, |cell| cell.bg(column(col as i64)))
                            .when(active && index == last, |cell| cell.rounded_b(px(8.0)))
                            .child(match cell {
                                Cell::Tick(false) => div().text_color(alpha(Theme::text_muted(), 0.3)).child("—").into_any_element(),
                                Cell::Tick(true) => icon("icons/lucide-check.svg", 16.0, if active { Theme::accent_primary_text() } else { alpha(rgb(0x34d399), 0.7) }).into_any_element(),
                                Cell::Text(text) => div()
                                    .text_size(px(14.0))
                                    .when(active, |cell| cell.font(crate::theme::tabular(crate::theme::inter(FontWeight::SEMIBOLD))).text_color(Theme::text_primary()))
                                    .when(!active, |cell| cell.font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL))).text_color(Theme::text_tertiary()))
                                    .child(text)
                                    .into_any_element(),
                            }),
                    ),
                );
            }
            table = table.child(row);
        }
        table.into_any_element()
    }

    /// `FuelInfoPanel`: my fuel on one tab, the boosters on the other.
    fn fuel_info_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(Modal::Fuel(state)) = self.guild_actions.modal.as_ref() else { return div().into_any_element() };
        let (top, loading_more, boosters_loading) = (state.info_top, state.loading_more, state.boosters_loading);
        let guild = state.guild.clone();
        let user = state.user.clone();
        let boosters = state.boosters.clone();
        let placements: Vec<FuelPlacement> = user.as_ref().map(|user| user.placements.iter().filter(|p| p.guild_id == guild).cloned().collect()).unwrap_or_default();
        let has_more = user.as_ref().and_then(|user| user.placements_pagination.as_ref()).is_some_and(|p| p.page < p.total_pages);

        let tab = |id: &'static str, path: &'static str, label: &'static str, active: bool, to_top: bool, cx: &mut Context<Self>| {
            div()
                .id(id)
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .py(px(10.0))
                .text_size(px(12.0))
                .cursor_pointer()
                .border_b_2()
                .border_color(if active { Theme::accent_primary() } else { alpha(Theme::accent_primary(), 0.0) })
                .text_color(if active { Theme::text_primary() } else { Theme::text_muted() })
                .when(active, |tab| tab.font(crate::theme::inter(FontWeight::MEDIUM)))
                .child(icon(path, 14.0, if active { Theme::text_primary() } else { Theme::text_muted() }))
                .child(tr(label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(state) = this.fuel_state() {
                        state.info_top = to_top;
                    }
                    cx.notify();
                }))
        };

        let content: AnyElement = if !top {
            if placements.is_empty() {
                div()
                    .py(px(32.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .size(px(32.0))
                            .mb(px(8.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(8.0))
                            .bg(alpha(Theme::surface_overlay(), 0.7))
                            .child(icon("icons/solar-gas-station-bold-duotone.svg", 16.0, Theme::text_muted())),
                    )
                    .child(div().text_size(px(12.0)).text_color(Theme::text_muted()).child(tr("fuel.noFuelYet")))
                    .into_any_element()
            } else {
                let mut list = div().rounded(px(8.0)).border_1().border_color(Theme::border_default()).overflow_hidden().flex().flex_col();
                let count = placements.len();
                for (index, placement) in placements.iter().enumerate() {
                    let tint = Theme::accent_primary_text();
                    let mut caption = tr(renewal_summary_key(placement)).to_owned();
                    if let Some(at) = placement.period_ends_at.as_deref().filter(|_| !placement.in_grace && (placement.source != ItemFuelSource::Subscription || !placement.auto_renew)) {
                        let remaining = time_remaining(at);
                        if !remaining.is_empty() {
                            caption.push_str(&format!(" · {remaining}"));
                        }
                    }
                    let amount = if placement.amount.fract() == 0.0 { format!("{}", placement.amount as i64) } else { placement.amount.to_string() };
                    list = list.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .px(px(12.0))
                            .py(px(8.0))
                            .when(index + 1 != count || has_more, |row| row.border_b_1().border_color(Theme::border_default()))
                            .when(placement.in_grace, |row| row.bg(alpha(rgb(0xef4444), 0.05)))
                            .child(
                                div()
                                    .size(px(24.0))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(6.0))
                                    .bg(alpha(tint, 0.1))
                                    .child(icon("icons/solar-gas-station-bold-duotone.svg", 14.0, tint)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .flex()
                                            .text_size(px(12.0))
                                            .font(crate::theme::inter(FontWeight::MEDIUM))
                                            .text_color(Theme::text_secondary())
                                            .child(SharedString::from(format!("{amount} {}", tr("fuel.fuelUnit"))))
                                            .when(placement.in_grace, |text| text.child(div().ml(px(4.0)).text_size(px(10.0)).text_color(rgb(0xef4444)).child(tr("fuel.management.grace")))),
                                    )
                                    .child(div().text_size(px(11.0)).text_color(Theme::text_tertiary()).child(SharedString::from(caption))),
                            ),
                    );
                }
                if has_more {
                    list = list.child(
                        div()
                            .id("fuel-load-more")
                            .w_full()
                            .py(px(8.0))
                            .flex()
                            .justify_center()
                            .text_size(px(11.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_muted())
                            .cursor_pointer()
                            .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.2)))
                            .child(if loading_more {
                                crate::ui::spinner("fuel-more-spin", 14.0, Theme::text_muted()).into_any_element()
                            } else {
                                div().child(crate::i18n::tr("fuel.loadMore")).into_any_element()
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.fuel_load_more(cx))),
                    );
                }
                list.into_any_element()
            }
        } else {
            div().rounded(px(8.0)).border_1().border_color(Theme::border_default()).p(px(8.0)).child(self.fuel_boosters(&boosters, boosters_loading, cx)).into_any_element()
        };

        div()
            .id("fuel-info-panel")
            .absolute()
            .top(px(72.0))
            .right(px(24.0))
            .w(px(320.0))
            .max_h(px((self.viewport_h * 0.65).max(240.0)))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_raised())
            .child(
                div()
                    .flex()
                    .flex_none()
                    .border_b_1()
                    .border_color(Theme::border_default())
                    .child(tab("fuel-tab-mine", "icons/solar-gas-station-bold-duotone.svg", "fuel.myFuel", !top, false, cx))
                    .child(tab("fuel-tab-top", "icons/solar-users-group-rounded-bold-duotone.svg", "fuel.boosters", top, true, cx)),
            )
            .child(div().id("fuel-info-scroll").flex_1().min_h_0().overflow_y_scroll().p(px(8.0)).child(content))
            .into_any_element()
    }

    /// `BoostersList`: the ranked list, a skeleton while it loads, an empty note.
    fn fuel_boosters(&mut self, boosters: &[GuildBooster], loading: bool, cx: &mut Context<Self>) -> AnyElement {
        if loading {
            let mut list = div().flex().flex_col().gap(px(8.0));
            for _ in 0..3 {
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .px(px(12.0))
                        .py(px(10.0))
                        .rounded(px(12.0))
                        .bg(alpha(Theme::surface_inset(), 0.2))
                        .child(div().size(px(32.0)).rounded_full().bg(alpha(Theme::surface_inset(), 0.6)))
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .child(div().h(px(12.0)).w(px(96.0)).rounded(px(4.0)).bg(alpha(Theme::surface_inset(), 0.6)))
                                .child(div().h(px(10.0)).w(px(64.0)).rounded(px(4.0)).bg(alpha(Theme::surface_inset(), 0.4))),
                        )
                        .child(div().h(px(16.0)).w(px(40.0)).rounded(px(4.0)).bg(alpha(Theme::surface_inset(), 0.4))),
                );
            }
            return list.into_any_element();
        }
        if boosters.is_empty() {
            return div()
                .py(px(32.0))
                .flex()
                .flex_col()
                .items_center()
                .child(
                    div()
                        .size(px(48.0))
                        .mb(px(12.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(alpha(Theme::surface_inset(), 0.3))
                        .child(icon("icons/solar-fire-bold-duotone.svg", 20.0, Theme::text_muted())),
                )
                .child(div().text_size(px(14.0)).text_color(Theme::text_muted()).child(tr("fuel.noBoosters")))
                .child(div().mt(px(2.0)).text_size(px(12.0)).text_color(alpha(Theme::text_muted(), 0.7)).child(tr("fuel.beFirstBooster")))
                .into_any_element();
        }
        let mut list = div().flex().flex_col().gap(px(6.0));
        for (index, booster) in boosters.iter().enumerate() {
            let display = booster
                .display_name
                .clone()
                .filter(|name| !name.is_empty())
                .or_else(|| booster.username.clone().filter(|name| !name.is_empty()))
                .unwrap_or_else(|| crate::i18n::format("chat.userFallback", &[("id", &booster.user_id.to_string())]));
            let rank_colors = match index {
                0 => Some(rgb(0xfbbf24)),
                1 => Some(rgb(0x94a3b8)),
                2 => Some(rgb(0xf97316)),
                _ => None,
            };
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(12.0))
                    .when(index < 3, |row| row.bg(alpha(Theme::surface_inset(), 0.1)))
                    .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.2)))
                    .child(
                        div()
                            .size(px(28.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(rank_colors.map_or(Theme::border_subtle(), |color| alpha(color, 0.2)))
                            .bg(rank_colors.map_or(alpha(Theme::surface_inset(), 0.2), |color| alpha(color, 0.1)))
                            .child(match rank_colors {
                                Some(color) => icon("icons/lucide-trophy.svg", 14.0, color).into_any_element(),
                                None => div().text_size(px(12.0)).font(crate::theme::tabular(crate::theme::inter(FontWeight::BOLD))).text_color(Theme::text_muted()).child(SharedString::from((index + 1).to_string())).into_any_element(),
                            }),
                    )
                    .child(self.avatar(booster.avatar_url.as_deref(), &display, 32.0, 11.0, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().text_size(px(14.0)).line_height(px(20.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::text_primary()).child(crate::name_style::name(booster.user_id, display)))
                            .children(booster.username.clone().filter(|name| !name.is_empty()).map(|name| {
                                div().truncate().text_size(px(12.0)).text_color(Theme::text_muted()).child(SharedString::from(format!("@{name}")))
                            })),
                    )
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .flex_col()
                            .items_end()
                            .child(div().text_size(px(14.0)).font(crate::theme::tabular(crate::theme::inter(FontWeight::BOLD))).text_color(Theme::text_primary()).child(SharedString::from(booster.active_fuel.to_string())))
                            .child(div().text_size(px(10.0)).text_color(Theme::text_muted()).child(tr("fuel.fuelUnit"))),
                    ),
            );
        }
        list.into_any_element()
    }

    /// `PlaceFuelModal`.
    fn fuel_place_dialog(&mut self, guild_name: &str, cx: &mut Context<Self>) -> AnyElement {
        let Some(Modal::Fuel(state)) = self.guild_actions.modal.as_ref() else { return div().into_any_element() };
        let max = state.user.as_ref().map_or(0, placement_max);
        let (amount, custom, confirmed, placing) = (state.amount, state.custom, state.confirmed, state.placing);
        let custom_input = state.custom_input.clone();
        let can_place = amount > 0 && amount <= max && !placing;

        let quick: Vec<i64> = {
            let mut values: Vec<i64> = Vec::new();
            for value in [1, 5, 10, max] {
                if value > 0 && !values.contains(&value) {
                    values.push(value);
                }
            }
            values
        };
        let mut grid = div().flex().gap(px(6.0));
        for value in quick {
            let active = amount == value && !custom;
            grid = grid.child(
                div()
                    .id(SharedString::from(format!("fuel-quick-{value}")))
                    .flex_1()
                    .py(px(8.0))
                    .flex()
                    .justify_center()
                    .rounded(px(8.0))
                    .border_1()
                    .text_size(px(12.0))
                    .font(crate::theme::tabular(crate::theme::inter(FontWeight::BOLD)))
                    .cursor_pointer()
                    .when(active, |key| key.bg(alpha(Theme::accent_primary(), 0.1)).border_color(alpha(Theme::accent_border(), 0.5)).text_color(Theme::accent_primary_text()))
                    .when(!active, |key| {
                        key.bg(alpha(Theme::surface_inset(), 0.2)).border_color(alpha(Theme::accent_primary(), 0.0)).text_color(Theme::text_muted()).hover(|s| s.bg(alpha(Theme::surface_inset(), 0.4)).text_color(Theme::text_secondary()))
                    })
                    .child(SharedString::from(if value == max { "MAX".to_owned() } else { value.to_string() }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(state) = this.fuel_state() {
                            state.amount = value.min(state.user.as_ref().map_or(0, |user| user.total_placeable));
                            state.custom = false;
                        }
                        cx.notify();
                    })),
            );
        }
        grid = grid.child(
            div()
                .id("fuel-quick-custom")
                .flex_1()
                .rounded(px(8.0))
                .border_1()
                .overflow_hidden()
                .when(custom, |cell| cell.border_color(alpha(Theme::accent_border(), 0.5)).bg(alpha(Theme::accent_primary(), 0.1)))
                .when(!custom, |cell| cell.border_color(alpha(Theme::accent_primary(), 0.0)).bg(alpha(Theme::surface_inset(), 0.2)))
                .child(if custom {
                    div().size_full().px(px(4.0)).py(px(8.0)).flex().justify_center().child(custom_input.clone()).into_any_element()
                } else {
                    div()
                        .id("fuel-custom-open")
                        .size_full()
                        .py(px(8.0))
                        .flex()
                        .justify_center()
                        .text_size(px(12.0))
                        .font(crate::theme::inter(FontWeight::BOLD))
                        .text_color(Theme::text_muted())
                        .cursor_pointer()
                        .child("#")
                        .on_click(cx.listener(|this, _, window, cx| {
                            let input = this.fuel_state().map(|state| {
                                state.custom = true;
                                state.custom_input.clone()
                            });
                            if let Some(input) = input {
                                let amount = this.fuel_state().map_or(1, |state| state.amount);
                                input.update(cx, |input, cx| input.set_text(&amount.to_string(), cx));
                                input.read(cx).focus(window);
                            }
                            cx.notify();
                        }))
                        .into_any_element()
                }),
        );

        let auto_renew = state.auto_renew;
        let nexus = state.user.as_ref().is_some_and(|u| u.subscription.available >= amount);
        let note = match (nexus, auto_renew) {
            (true, true) => "fuel.management.newReserved",
            (true, false) => "fuel.management.newReleased",
            (false, true) => "fuel.management.newRecurring",
            (false, false) => "fuel.management.newOnce",
        };
        let toggle = cx.listener(|this: &mut Self, _: &gpui::ClickEvent, _: &mut gpui::Window, cx: &mut Context<Self>| {
            if let Some(state) = this.fuel_state().filter(|s| !s.placing) {
                state.auto_renew = !state.auto_renew;
                state.confirmed = false;
                cx.notify();
            }
        });
        let renewal = div().flex().flex_col().gap(px(4.0)).p(px(12.0)).rounded(px(12.0)).bg(alpha(Theme::surface_inset(), 0.4))
            .child(div().flex().items_center().justify_between().text_size(px(14.0)).text_color(Theme::text_primary())
                .child(tr("fuel.management.auto"))
                .child(crate::ui::IosSwitch::new("place-fuel-renew", auto_renew).size(crate::ui::SwitchSize::Sm)
                    .disabled(placing).on_toggle(move |e, w, c| toggle(e, w, c))))
            .child(div().text_size(px(12.0)).text_color(Theme::text_secondary()).child(format(note, &[("amount", &amount.to_string())])));
        let checkbox = div()
            .id("fuel-confirm")
            .flex()
            .items_center()
            .gap(px(12.0))
            .py(px(4.0))
            .cursor_pointer()
            .child(
                div()
                    .size(px(20.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.0))
                    .border_2()
                    .border_color(if confirmed { Theme::accent_primary() } else { Theme::border_strong() })
                    .when(confirmed, |box_| box_.bg(Theme::accent_primary()))
                    .when(confirmed, |box_| box_.child(icon("icons/lucide-check.svg", 12.0, Theme::text_on_accent()))),
            )
            .child(div().text_size(px(12.0)).text_color(Theme::text_muted()).child(tr("fuel.placeModal.irreversible")))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(state) = this.fuel_state() {
                    state.confirmed = !state.confirmed;
                }
                cx.notify();
            }));
        let place = div()
            .id("fuel-place-confirm")
            .w_full()
            .h(px(44.0))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .rounded(px(12.0))
            .bg(Theme::accent_primary())
            .text_color(Theme::text_on_accent())
            .text_size(px(14.0))
            .font(crate::theme::inter(FontWeight::BOLD))
            .child(if placing {
                crate::ui::spinner("fuel-placing", 16.0, Theme::text_on_accent()).into_any_element()
            } else {
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(icon("icons/solar-gas-station-bold-duotone.svg", 16.0, Theme::text_on_accent()))
                    .child(tr("fuel.placeModal.confirm"))
                    .into_any_element()
            });
        let place = if can_place && confirmed {
            place.cursor_pointer().hover(|s| s.bg(Theme::accent_primary_hover())).on_click(cx.listener(|this, _, _, cx| this.place_guild_fuel(cx)))
        } else {
            place.opacity(0.4).cursor_not_allowed()
        };

        let slider = jubbio_ui::Slider::new("fuel-amount", amount.max(1) as f32)
            .range(1.0, max.max(1) as f32)
            .step(1.0)
            .disabled(max == 0)
            .on_change({
                let view = cx.entity();
                move |value: &f32, _, cx| {
                    let value = value.round() as i64;
                    view.update(cx, |this, cx| {
                        if let Some(state) = this.fuel_state() {
                            state.amount = value;
                            state.custom = false;
                        }
                        cx.notify();
                    });
                }
            });
        let close = cx.entity();
        let description = if guild_name.is_empty() { tr("fuel.placeModal.descriptionGeneric").to_owned() } else { format("fuel.placeModal.description", &[("guild", guild_name)]) };
        Dialog::new("fuel-place-dialog")
            .plain()
            .priority(250)
            .max_width(380.0)
            .on_dismiss(move |_, cx| {
                close.update(cx, |this, cx| {
                    if let Some(state) = this.fuel_state() {
                        if !state.placing {
                            state.place_open = false;
                        }
                    }
                    cx.notify();
                })
            })
            .child(
                div()
                    .w_full()
                    .px(px(24.0))
                    .pt(px(28.0))
                    .pb(px(20.0))
                    .bg(linear_gradient(180.0, linear_color_stop(alpha(Theme::accent_primary(), 0.12), 0.0), linear_color_stop(alpha(Theme::accent_primary(), 0.0), 1.0)))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .size(px(56.0))
                            .mb(px(12.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(16.0))
                            .bg(alpha(Theme::accent_primary(), 0.1))
                            .child(icon("icons/solar-gas-station-bold-duotone.svg", 28.0, Theme::accent_primary())),
                    )
                    .child(div().text_size(px(18.0)).font(crate::theme::inter(FontWeight::BOLD)).text_color(Theme::text_primary()).child(tr("fuel.placeModal.title")))
                    .child(div().mt(px(4.0)).text_size(px(12.0)).text_color(Theme::text_muted()).child(SharedString::from(description))),
            )
            .child(
                div()
                    .px(px(20.0))
                    .pb(px(20.0))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(
                        div()
                            .py(px(8.0))
                            .flex()
                            .items_baseline()
                            .justify_center()
                            .gap(px(8.0))
                            .child(div().text_size(px(36.0)).font(crate::theme::tabular(crate::theme::inter(FontWeight::BLACK))).text_color(Theme::text_primary()).child(SharedString::from(amount.to_string())))
                            .child(div().text_size(px(18.0)).text_color(Theme::text_muted()).child(tr("fuel.fuelUnit"))),
                    )
                    .child(slider)
                    .child(grid)
                    .child(div().text_center().text_size(px(12.0)).text_color(Theme::text_muted()).child(format("fuel.placeable", &[("count", &max.to_string())])))
                    .child(renewal)
                    .child(checkbox)
                    .child(place),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_ring_follows_the_xp_of_the_level_and_stays_inside_zero_to_one() {
        let progress = |inside: i64, needed: Option<i64>, max: bool| LevelProgress { xp_in_current_level: inside, xp_needed_for_next: needed, is_max_level: max, ..Default::default() };
        assert_eq!(level_progress(&progress(30, Some(70), false)), 0.3);
        assert_eq!(level_progress(&progress(0, Some(100), false)), 0.0);
        assert_eq!(level_progress(&progress(5, None, true)), 1.0);
        assert_eq!(level_progress(&progress(5, Some(0), false)), 1.0);
    }

    #[test]
    fn fuel_source_only_affects_the_renewal_explanation() {
        for source in [ItemFuelSource::Purchased, ItemFuelSource::Bonus, ItemFuelSource::Subscription] {
            let mut p = FuelPlacement { source, ..Default::default() };
            assert_eq!(renewal_summary_key(&p), "fuel.management.off");
            p.auto_renew = true;
            let expected = if p.source == ItemFuelSource::Subscription { "fuel.management.nexusRenewal" } else { "fuel.management.inventoryRenewal" };
            assert_eq!(renewal_summary_key(&p), expected);
        }
    }

    #[test]
    fn a_passed_date_has_no_time_remaining() {
        assert_eq!(time_remaining("2020-01-01T00:00:00Z"), "");
        assert_eq!(time_remaining("not a date"), "");
        let soon = (chrono::Utc::now() + chrono::Duration::hours(5) + chrono::Duration::minutes(30)).to_rfc3339();
        assert_eq!(time_remaining(&soon), format("fuel.time.hours", &[("count", "5")]));
    }
}
