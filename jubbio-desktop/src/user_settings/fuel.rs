//! Account-wide support and actual inventory renewals, including servers the user left.
use super::*;
use crate::home::Fetch;
use crate::i18n::format;
use crate::menus::Owner;
use crate::rest::fuel::{dismiss_fuel_reminder, get_user_fuel, set_fuel_auto_renew, GetUserFuelParams};
use crate::rest::types::fuel::{FuelPlacement, ItemFuelSource, UserFuelState};
use crate::ui::{anchor, tooltip::SimpleTooltip, Button, ButtonSize, ConfirmDialog, MenuEntry};
use chrono::{DateTime, Local, Utc};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct FuelSettings {
    overview: Option<Fetch<UserFuelState>>,
    saving: Option<String>,
    confirming: Option<String>,
    destination: Option<(String, String)>,
    deadline: Option<gpui::Task<()>>,
    request: u64,
}

enum FuelAction {
    Renew(bool),
    Dismiss,
    Withdraw,
    Transfer(String),
}

fn overview(api: &crate::app_api::AppApi) -> Result<UserFuelState, crate::api::ApiError> {
    let page = |page| {
        get_user_fuel(
            api,
            Some(&GetUserFuelParams {
                page: Some(page),
                limit: Some(50),
            }),
        )
    };
    let mut fuel = page(1)?;
    let pages = fuel.placements_pagination.as_ref().map_or(1, |p| p.total_pages);
    let mut ids: HashSet<_> = fuel.placements.iter().map(|p| p.placement_id.clone()).collect();
    for number in 2..=pages {
        fuel.placements.extend(
            page(number)?
                .placements
                .into_iter()
                .filter(|p| ids.insert(p.placement_id.clone())),
        );
    }
    Ok(fuel)
}

fn server_name(id: &str, name: &str) -> String {
    if name.is_empty() {
        format("fuel.management.unknown", &[("id", id)])
    } else {
        name.to_owned()
    }
}

#[derive(Clone, Copy)]
enum ServerIcon {
    Support,
    Reminder,
    History,
}

fn server_icon(url: Option<&str>, name: &str, kind: ServerIcon, cx: &mut Context<HomeView>) -> AnyElement {
    let size = if matches!(kind, ServerIcon::History) {
        24.0
    } else {
        32.0
    };
    let radius = px(size / 4.0);
    let image = url
        .filter(|url| !url.is_empty())
        .and_then(|url| crate::media::Images.get_playing(url, 32, false, cx));
    let face = if let Some(image) = image {
        gpui::img(image)
            .size(px(size))
            .rounded(radius)
            .object_fit(gpui::ObjectFit::Cover)
            .into_any_element()
    } else {
        let initials: String = name
            .split_whitespace()
            .filter_map(|w| w.chars().next())
            .take(2)
            .collect();
        div()
            .size(px(size))
            .rounded(radius)
            .bg(alpha(Theme::accent_primary(), 0.10))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(size * 0.375))
            .font(crate::theme::inter(FontWeight::SEMIBOLD))
            .text_color(Theme::text_primary())
            .child(if initials.is_empty() {
                "?".into()
            } else {
                initials.to_uppercase()
            })
            .into_any_element()
    };
    div()
        .relative()
        .size(px(size))
        .flex_none()
        .child(face)
        .when(matches!(kind, ServerIcon::Reminder), |icon| {
            icon.child(super::settings_indicator())
        })
        .into_any_element()
}

fn date(stamp: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(stamp)
        .map(|d| crate::dates::date(&d.with_timezone(&chrono::Local), crate::dates::DateStyle::Medium))
        .unwrap_or_else(|_| "—".into())
}

fn instant(stamp: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(stamp).ok().map(|d| d.with_timezone(&Utc))
}

fn local_time(at: DateTime<Utc>) -> String {
    crate::dates::date_time(&at.with_timezone(&Local), crate::dates::DateStyle::Medium)
}

// The regular tooltip renders each line without wrapping. Let GPUI measure
// the localized explanation and the user's date format at the available width.
fn withdrawal_tooltip(hint: String) -> crate::ui::tooltip::RichLabel {
    let hint = SharedString::from(hint);
    std::rc::Rc::new(move |window| {
        let width = (f32::from(window.viewport_size().width) - 16.0).clamp(48.0, 320.0);
        let height = 12.0 + crate::ui::wrapped_height(window, &hint, 13.0, 18.0, width - 24.0, FontWeight::MEDIUM);
        let bubble = div()
            .w(px(width))
            .h(px(height))
            .px(px(12.0))
            .py(px(6.0))
            .rounded(px(6.0))
            .shadow_md()
            .bg(crate::theme::popup_surface())
            .text_color(Theme::text_primary())
            .text_size(px(13.0))
            .line_height(px(18.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .whitespace_normal()
            .child(hint.clone());
        (bubble.into_any_element(), width, height)
    })
}

fn withdrawal(p: &FuelPlacement, now: DateTime<Utc>) -> (bool, String) {
    if let (Some(unlock), Some(end)) = (
        p.withdrawable_at.as_deref().and_then(instant),
        p.period_ends_at.as_deref().and_then(instant),
    ) {
        if !p.in_grace && now < end {
            if now >= unlock {
                return (
                    true,
                    format("fuel.management.withdrawNotice", &[("date", &local_time(end))]),
                );
            }
            if unlock < end {
                return (
                    false,
                    format("fuel.management.withdrawLocked", &[("date", &local_time(unlock))]),
                );
            }
        }
    }
    (false, tr("fuel.management.withdrawUnavailable").to_string())
}

fn fuel_amount(amount: impl std::fmt::Display) -> String {
    format!("{amount} {}", tr("fuel.fuelUnit"))
}

impl FuelSettings {
    fn menu_entries(&self, guild: &str, now: DateTime<Utc>) -> Vec<MenuEntry> {
        let Some(Fetch::Ready(fuel)) = &self.overview else {
            return Vec::new();
        };
        let rows: Vec<_> = fuel.placements.iter().filter(|p| p.guild_id == guild).collect();
        rows.iter()
            .map(|p| {
                let (enabled, hint) = withdrawal(p, now);
                let entry = MenuEntry::item(p.placement_id.clone(), tr("fuel.management.withdraw"))
                    .icon("icons/lucide-rotate-ccw.svg")
                    .disabled(!enabled || self.saving.is_some())
                    .rich_tooltip(withdrawal_tooltip(hint));
                if rows.len() > 1 {
                    let stamp = p
                        .period_ends_at
                        .as_deref()
                        .and_then(instant)
                        .map(local_time)
                        .unwrap_or_else(|| "—".into());
                    entry.description(format!("{} · {stamp}", fuel_amount(p.amount)))
                } else {
                    entry
                }
            })
            .collect()
    }
}

fn next_change(fuel: &UserFuelState) -> Option<std::time::Duration> {
    let now = Utc::now();
    fuel.placements
        .iter()
        .flat_map(|p| [p.withdrawable_at.as_deref(), p.period_ends_at.as_deref()])
        .flatten()
        .chain(fuel.transfers.iter().map(|p| p.expires_at.as_str()))
        .filter_map(instant)
        .filter(|date| *date > now)
        .min()
        .and_then(|time| (time - now).to_std().ok())
}

fn period_label(p: &FuelPlacement) -> &'static str {
    match (&p.source, p.auto_renew, p.in_grace) {
        (ItemFuelSource::Subscription, true, _) => "fuel.management.continue",
        (ItemFuelSource::Subscription, false, _) => "fuel.management.release",
        (_, false, _) => "fuel.management.end",
        (_, true, true) => "fuel.management.retry",
        _ => "fuel.management.renew",
    }
}

fn grouped(fuel: &UserFuelState) -> (Vec<Vec<&FuelPlacement>>, i64) {
    let mut groups: Vec<Vec<&FuelPlacement>> = Vec::new();
    let mut by_server = HashMap::new();
    let mut next = 0;
    for p in &fuel.placements {
        let index = *by_server.entry(&p.guild_id).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[index].push(p);
        if p.auto_renew && p.source != ItemFuelSource::Subscription {
            next += p.amount as i64;
        }
    }
    (groups, next)
}

impl HomeView {
    #[cfg(debug_assertions)]
    pub(crate) fn bench_fuel_summary(&mut self) {
        if let Some(state) = self.settings.as_mut().filter(|s| s.active == Tab::Fuel) {
            state.fuel.request += 1;
            let mut fuel = UserFuelState { total_placeable: 90, ..Default::default() };
            fuel.inventory.balance = 90;
            state.fuel.overview = Some(Fetch::Ready(fuel));
        }
    }

    pub(crate) fn settings_fetch_fuel(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.settings.as_mut().filter(|s| s.active == Tab::Fuel) else {
            return;
        };
        state.fuel.request += 1;
        let (request, instance) = (state.fuel.request, state.page_instance);
        if !matches!(state.fuel.overview, Some(Fetch::Ready(_))) {
            state.fuel.overview = Some(Fetch::Loading);
        }
        self.run_in_background(
            |api| overview(&api),
            move |this, result, cx| {
                let Some(state) = this
                    .settings
                    .as_mut()
                    .filter(|s| s.page_instance == instance && s.fuel.request == request)
                else {
                    return;
                };
                state.fuel.overview = Some(match result {
                    Ok(value) => {
                        this.stores.fuel_attention = !value.refill_reminders.is_empty();
                        state.fuel.deadline = next_change(&value).map(|delay| {
                            cx.spawn(async move |view, cx| {
                                cx.background_executor().timer(delay).await;
                                let _ = view.update(cx, |this, cx| {
                                    if this
                                        .settings
                                        .as_ref()
                                        .is_some_and(|s| s.page_instance == instance && s.fuel.request == request)
                                    {
                                        this.settings_fetch_fuel(cx);
                                    }
                                });
                            })
                        });
                        Fetch::Ready(value)
                    }
                    Err(error) => Fetch::Failed(error.message),
                });
                state.fuel.saving = None;
                // The 15-day lock can expire while the dropdown is open.
                if let Some(open) = &this.open_menu {
                    if let Owner::Fuel(guild) = &open.owner {
                        let entries = state.fuel.menu_entries(guild, Utc::now());
                        if entries.is_empty() {
                            this.open_menu = None;
                        } else {
                            open.menu.update(cx, |menu, cx| menu.refresh_entries(entries, cx));
                        }
                    }
                }
                this.refresh_frozen_shell(cx);
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    fn save_fuel_preference(&mut self, id: String, action: FuelAction, cx: &mut Context<Self>) {
        let Some(state) = self
            .settings
            .as_mut()
            .filter(|s| s.active == Tab::Fuel && s.fuel.saving.is_none())
        else {
            return;
        };
        let error_key = if matches!(&action, FuelAction::Withdraw | FuelAction::Transfer(_)) {
            "fuel.management.moveFailed"
        } else {
            "fuel.management.saveFailed"
        };
        state.fuel.confirming = None;
        state.fuel.saving = Some(id.clone());
        state.fuel.request += 1;
        self.run_in_background(
            move |api| match action {
                FuelAction::Renew(enabled) => set_fuel_auto_renew(&api, &id, enabled),
                FuelAction::Dismiss => dismiss_fuel_reminder(&api, &id),
                FuelAction::Withdraw => crate::rest::fuel::withdraw_fuel(&api, &id),
                FuelAction::Transfer(guild) => crate::rest::fuel::transfer_fuel(&api, &id, &guild),
            },
            move |this, result, cx| {
                if result.is_err() {
                    this.toast(crate::auth::ToastKind::Error, crate::i18n::tr(error_key), "", cx);
                }
                this.settings_fetch_fuel(cx);
            },
            cx,
        );
        cx.notify();
    }

    fn fuel_menu_button(&self, guild: &str, disabled: bool, cx: &mut Context<Self>) -> AnyElement {
        let key = SharedString::from(format!("fuel-actions-{guild}"));
        let guild = guild.to_owned();
        let open = self
            .open_menu
            .as_ref()
            .is_some_and(|m| matches!(&m.owner, Owner::Fuel(id) if id == &guild));
        div()
            .id(key.clone())
            .relative()
            .size(px(32.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.0))
            .child(anchor::surface_probe(key.clone()))
            .child(icon(
                "icons/lucide-ellipsis-vertical.svg",
                18.0,
                Theme::text_secondary(),
            ))
            .when(open, |button| button.bg(Theme::interactive_hover()))
            .when(disabled, |button| button.opacity(0.5))
            .when(!disabled, |button| {
                button
                    .cursor_pointer()
                    .hover(|style| style.bg(Theme::interactive_hover()))
                    .simple_tooltip(key.clone(), tr("friends.moreOptions"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if open {
                            this.open_menu = None;
                            cx.notify();
                            return;
                        }
                        let Some(anchor) = anchor::bounds(&key) else { return };
                        let Some(state) = this.settings.as_ref().filter(|s| s.active == Tab::Fuel) else {
                            return;
                        };
                        let entries = state.fuel.menu_entries(&guild, Utc::now());
                        if entries.is_empty() {
                            return;
                        }
                        let width = if entries.len() > 1 { 288.0 } else { 212.0 };
                        this.show_menu(
                            Owner::Fuel(guild.clone()),
                            entries,
                            Vec::new(),
                            anchor.origin,
                            window,
                            cx,
                        );
                        if let Some(open) = &this.open_menu {
                            open.menu.update(cx, |menu, _| {
                                menu.set_width(width);
                                menu.set_toggle_trigger(anchor);
                                menu.place_dropdown_end(anchor, 4.0, window);
                            });
                        }
                    }))
            })
            .into_any_element()
    }

    pub(crate) fn fuel_menu_picked(&mut self, guild: &str, id: String, cx: &mut Context<Self>) {
        let Some(state) = self
            .settings
            .as_mut()
            .filter(|s| s.active == Tab::Fuel && s.fuel.saving.is_none())
        else {
            return;
        };
        let Some(Fetch::Ready(fuel)) = &state.fuel.overview else {
            return;
        };
        if fuel
            .placements
            .iter()
            .any(|p| p.guild_id == guild && p.placement_id == id && withdrawal(p, Utc::now()).0)
        {
            state.fuel.confirming = Some(id);
            cx.notify();
        }
    }

    pub(super) fn settings_fuel_escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self
            .open_menu
            .as_ref()
            .is_some_and(|open| matches!(open.owner, Owner::Fuel(_)))
        {
            self.open_menu = None;
            cx.notify();
            return true;
        }
        if self
            .settings
            .as_ref()
            .is_some_and(|state| state.fuel.confirming.is_some())
        {
            self.cancel_fuel_withdrawal(cx);
            return true;
        }
        false
    }

    fn cancel_fuel_withdrawal(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.settings.as_mut() {
            state.fuel.confirming = None;
        }
        cx.notify();
    }

    pub(super) fn fuel_withdrawal_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = &self.settings.as_ref().filter(|s| s.active == Tab::Fuel)?.fuel;
        let id = state.confirming.as_ref()?;
        let Fetch::Ready(fuel) = state.overview.as_ref()? else {
            return None;
        };
        let p = fuel.placements.iter().find(|p| &p.placement_id == id)?;
        let (enabled, hint) = withdrawal(p, Utc::now());
        if !enabled {
            return None;
        }
        let id = id.clone();
        let subtitle = format!(
            "{} · {}",
            fuel_amount(p.amount),
            server_name(&p.guild_id, &p.guild_name)
        );
        let view = cx.entity();
        Some(
            ConfirmDialog::new("fuel-withdraw-confirm", tr("fuel.management.withdraw"))
                .icon("icons/lucide-rotate-ccw.svg")
                .subtitle(subtitle)
                .description(hint)
                .confirm_label(tr("fuel.management.withdraw"))
                .danger()
                .on_cancel(cx.listener(|this, _, _, cx| this.cancel_fuel_withdrawal(cx)))
                .on_dismiss(move |_, cx| view.update(cx, |this, cx| this.cancel_fuel_withdrawal(cx)))
                .on_confirm(cx.listener(move |this, _, _, cx| {
                    this.save_fuel_preference(id.clone(), FuelAction::Withdraw, cx);
                }))
                .into_any_element(),
        )
    }

    pub(super) fn settings_fuel_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(state) = self.settings.as_ref() else {
            return div().into_any_element();
        };
        let fuel = match &state.fuel.overview {
            Some(Fetch::Ready(value)) => value,
            Some(Fetch::Failed(_)) => {
                return div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(tr("fuel.management.loadFailed"))
                    .child(
                        crate::ui::Btn::new("reload-fuel", tr("common.retry"))
                            .on_click(cx.listener(|this, _, _, cx| this.settings_fetch_fuel(cx))),
                    )
                    .into_any_element();
            }
            _ => return crate::ui::spinner("fuel-settings-loading", 24.0, Theme::accent_primary()).into_any_element(),
        };
        let saving = state.fuel.saving.as_deref();
        let (groups, next) = grouped(fuel);
        let servers: HashMap<_, _> = self
            .data()
            .into_iter()
            .flat_map(|data| &data.guilds)
            .map(|g| (g.id.as_str(), g.avatar_url.as_deref()))
            .collect();
        let avatar = |id: &str, name: &str, kind, cx: &mut Context<Self>| {
            server_icon(servers.get(id).copied().flatten(), name, kind, cx)
        };
        let stats = [
            ("fuel.management.available", fuel.total_placeable.to_string()),
            ("fuel.management.inventory", fuel.inventory.balance.to_string()),
            (
                "fuel.management.reserved",
                format!("{} / {}", fuel.subscription.placed, fuel.subscription.total_slots),
            ),
        ];
        let summary = div()
            .flex()
            .gap(px(12.0))
            .p(px(16.0))
            .children(stats.into_iter().map(|(key, value)| {
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .justify_between()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(Theme::text_secondary())
                            .child(tr(key)),
                    )
                    .child(
                        div()
                            .text_size(px(20.0))
                            .font(crate::theme::inter(FontWeight::BOLD))
                            .child(value),
                    )
            }));
        let note = if next > 0 {
            format("fuel.management.next", &[("amount", &next.to_string())])
        } else {
            tr("fuel.management.none").to_string()
        };
        let heading = || {
            div()
                .text_size(px(16.0))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
        };
        let mut body = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .text_color(Theme::text_primary())
            .text_size(px(14.0))
            .child(card(vec![
                summary.into_any_element(),
                div()
                    .px(px(16.0))
                    .py(px(12.0))
                    // GPUI clips overflow to a rectangle. Match the card's inner radius.
                    .rounded_b(px(11.0))
                    .bg(alpha(Theme::accent_primary(), 0.10))
                    .child(note)
                    .into_any_element(),
            ]));
        let now = Utc::now();
        if !fuel.transfers.is_empty() {
            body = body.child(heading().mt(px(12.0)).child(tr("fuel.management.transferable")));
            for item in &fuel.transfers {
                let Some(end) = instant(&item.expires_at).filter(|end| *end > now) else {
                    continue;
                };
                let id = item.placement_id.clone();
                let selected = state
                    .fuel
                    .destination
                    .as_ref()
                    .filter(|(key, guild)| {
                        key == &id && guild != &item.guild_id && servers.contains_key(guild.as_str())
                    })
                    .map(|(_, guild)| guild.clone());
                let has_target = servers.keys().any(|guild| *guild != item.guild_id.as_str());
                let mut select = crate::ui::Select::new(
                    SharedString::from(format!("fuel-target-{id}")),
                    selected.clone().map(SharedString::from),
                )
                .placeholder(tr(if has_target {
                    "fuel.management.chooseServer"
                } else {
                    "fuel.management.noDestination"
                }))
                .full_width()
                .small()
                .disabled(saving.is_some() || !has_target);
                for guild in self
                    .data()
                    .into_iter()
                    .flat_map(|data| &data.guilds)
                    .filter(|g| g.id != item.guild_id)
                {
                    select = select.option(guild.id.clone(), guild.name.clone());
                }
                let key = id.clone();
                let select = select.on_change(cx.listener(move |this, value: &SharedString, _, cx| {
                    if let Some(state) = this.settings.as_mut() {
                        state.fuel.destination = Some((key.clone(), value.to_string()));
                    }
                    cx.notify();
                }));
                let apply = Button::new(
                    SharedString::from(format!("fuel-transfer-{id}")),
                    tr("fuel.management.transfer"),
                )
                .size(ButtonSize::Sm)
                .disabled(saving.is_some() || selected.is_none())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(guild) = &selected {
                        this.save_fuel_preference(id.clone(), FuelAction::Transfer(guild.clone()), cx);
                    }
                }));
                let title = format!(
                    "{} · {}",
                    fuel_amount(item.amount),
                    server_name(&item.guild_id, &item.guild_name)
                );
                let row = div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .p(px(16.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(avatar(&item.guild_id, &item.guild_name, ServerIcon::Support, cx))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(div().truncate().child(title))
                                    .child(div().text_size(px(12.0)).text_color(Theme::text_secondary()).child(
                                        format("fuel.management.transferExpires", &[("date", &local_time(end))]),
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(div().flex_1().min_w_0().child(select))
                            .child(apply),
                    );
                body = body.child(card(vec![row.into_any_element()]));
            }
        }
        if !fuel.refill_reminders.is_empty() {
            body = body.child(heading().mt(px(12.0)).child(tr("fuel.management.reminders")));
            for reminder in &fuel.refill_reminders {
                let id = reminder.placement_id.clone();
                let guild = reminder.guild_id.clone();
                let can_refill = !reminder.in_grace && servers.contains_key(guild.as_str());
                let message = format(
                    if reminder.in_grace {
                        "fuel.management.insufficient"
                    } else {
                        "fuel.management.expired"
                    },
                    &[("amount", &reminder.amount.to_string())],
                );
                let row = div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .p(px(16.0))
                    .child(avatar(&guild, &reminder.guild_name, ServerIcon::Reminder, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(div().truncate().child(server_name(&guild, &reminder.guild_name)))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(Theme::text_secondary())
                                    .child(message),
                            ),
                    )
                    .when(can_refill, |row| {
                        row.child(
                            crate::ui::Btn::new(
                                SharedString::from(format!("refill-{id}")),
                                tr("fuel.management.refill"),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.close_settings(cx);
                                this.open_guild_fuel(guild.clone(), cx);
                            })),
                        )
                    })
                    .child(
                        crate::ui::Btn::new(
                            SharedString::from(format!("dismiss-{id}")),
                            tr("fuel.management.dismiss"),
                        )
                        .disabled(saving.is_some())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.save_fuel_preference(id.clone(), FuelAction::Dismiss, cx);
                        })),
                    );
                body = body.child(card(vec![row.into_any_element()]));
            }
        }
        body = body.child(heading().mt(px(12.0)).child(format!(
            "{} ({})",
            tr("fuel.management.servers"),
            groups.len()
        )));
        if groups.is_empty() {
            body = body.child(
                div()
                    .p(px(20.0))
                    .text_center()
                    .text_color(Theme::text_muted())
                    .child(tr("fuel.noFuelPlaced")),
            );
        } else {
            body = body.child(
                div()
                    .text_color(Theme::text_secondary())
                    .child(tr("fuel.management.help")),
            );
        }
        for rows in groups {
            let title = server_name(&rows[0].guild_id, &rows[0].guild_name);
            let total: i64 = rows.iter().map(|p| p.amount as i64).sum();
            let mut items = vec![div()
                .pl(px(16.0))
                .pr(px(8.0))
                .py(px(12.0))
                .flex()
                .items_center()
                .gap(px(12.0))
                .bg(alpha(Theme::surface_inset(), 0.3))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .child(avatar(&rows[0].guild_id, &rows[0].guild_name, ServerIcon::Support, cx))
                .child(div().flex_1().min_w_0().truncate().child(title))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(fuel_amount(total))
                        .child(self.fuel_menu_button(&rows[0].guild_id, saving.is_some(), cx)),
                )
                .into_any_element()];
            for p in rows {
                let id = p.placement_id.clone();
                let enabled = p.auto_renew;
                let listener = cx.listener(
                    move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                        this.save_fuel_preference(id.clone(), FuelAction::Renew(!enabled), cx);
                    },
                );
                let stamp = date(p.period_ends_at.as_deref().unwrap_or_default());
                let description = format(period_label(p), &[("date", &stamp), ("amount", &p.amount.to_string())]);
                items.push(
                    div()
                        .px(px(16.0))
                        .py(px(12.0))
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(fuel_amount(p.amount))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(if p.in_grace && enabled {
                                            crate::theme::tw::amber_400()
                                        } else {
                                            Theme::text_secondary()
                                        })
                                        .child(description),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(Theme::text_secondary())
                                .child(tr("fuel.management.auto")),
                        )
                        .child(
                            IosSwitch::new(SharedString::from(format!("fuel-renew-{}", p.placement_id)), enabled)
                                .size(crate::ui::SwitchSize::Sm)
                                .disabled(saving.is_some())
                                .on_toggle(move |e, w, c| listener(e, w, c)),
                        )
                        .into_any_element(),
                );
            }
            body = body.child(card(items));
        }
        if !fuel.recent_renewals.is_empty() {
            body = body
                .child(heading().mt(px(12.0)).child(tr("fuel.management.recent")))
                .child(card(
                    fuel.recent_renewals
                        .iter()
                        .map(|r| {
                            div()
                                .flex()
                                .gap(px(12.0))
                                .items_center()
                                .px(px(16.0))
                                .py(px(12.0))
                                .child(avatar(&r.guild_id, &r.guild_name, ServerIcon::History, cx))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .child(server_name(&r.guild_id, &r.guild_name)),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(Theme::text_muted())
                                        .child(date(&r.created_at)),
                                )
                                .child(format!("−{} {}", r.amount, tr("fuel.fuelUnit")))
                                .into_any_element()
                        })
                        .collect(),
                ));
        }
        body.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuel_menu_lists_only_this_server_and_marks_locked_entries() {
        let fuel: UserFuelState = serde_json::from_value(serde_json::json!({
            "placements": [
                {"guild_id":"1","placement_id":"first","source":"purchased","amount":1,
                    "withdrawable_at":"2027-01-10T12:00:00Z","period_ends_at":"2027-01-25T12:00:00Z"},
                {"guild_id":"2","placement_id":"other","source":"bonus","amount":2},
                {"guild_id":"1","placement_id":"last","source":"subscription","amount":3,
                    "withdrawable_at":"2027-01-16T12:00:00Z","period_ends_at":"2027-01-31T12:00:00Z"}
            ]
        }))
        .unwrap();
        let state = FuelSettings {
            overview: Some(Fetch::Ready(fuel)),
            ..Default::default()
        };
        let before = instant("2027-01-16T11:59:59Z").unwrap();
        let entries = state.menu_entries("1", before);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].action.as_ref(), "first");
        assert_eq!(
            entries[0].description.as_ref(),
            format!(
                "{} · {}",
                fuel_amount(1),
                local_time(instant("2027-01-25T12:00:00Z").unwrap())
            )
        );
        assert!(!entries[0].disabled);
        assert_eq!(entries[1].action.as_ref(), "last");
        assert_eq!(
            entries[1].description.as_ref(),
            format!(
                "{} · {}",
                fuel_amount(3),
                local_time(instant("2027-01-31T12:00:00Z").unwrap())
            )
        );
        assert!(entries[1].disabled && entries[1].tooltip.is_some());
        assert!(!state.menu_entries("1", before + chrono::Duration::seconds(1))[1].disabled);
        assert!(state.menu_entries("2", before)[0].description.is_empty());
    }

    #[test]
    fn fuel_withdrawal_unlocks_only_with_paid_time_remaining() {
        let mut p = FuelPlacement {
            withdrawable_at: Some("2027-01-16T12:00:00Z".into()),
            period_ends_at: Some("2027-01-31T12:00:00Z".into()),
            ..Default::default()
        };
        let before = instant("2027-01-16T11:59:59Z").unwrap();
        let unlock = instant("2027-01-16T12:00:00Z").unwrap();
        let end = instant("2027-01-31T12:00:00Z").unwrap();
        let (enabled, hint) = withdrawal(&p, before);
        assert!(!enabled && hint.contains(&local_time(unlock)));
        assert!(withdrawal(&p, unlock).0);
        assert!(!withdrawal(&p, end).0);
        p.in_grace = true;
        assert!(!withdrawal(&p, unlock).0);
    }

    #[test]
    fn fuel_settings_separate_nexus_and_grace_from_inventory_deductions() {
        let fuel: UserFuelState = serde_json::from_value(serde_json::json!({
            "placements": [
                {"guild_id":"1","source":"subscription","amount":6,"auto_renew":true},
                {"guild_id":"2","source":"bonus","amount":4,"auto_renew":false},
                {"guild_id":"1","source":"purchased","amount":2,"auto_renew":true,"in_grace":true}
            ]
        }))
        .unwrap();
        let (groups, total) = grouped(&fuel);
        assert_eq!((groups.len(), groups[0].len(), total), (2, 2, 2));
        assert_eq!(period_label(groups[0][0]), "fuel.management.continue");
        assert_eq!(period_label(groups[0][1]), "fuel.management.retry");
        assert_eq!(period_label(groups[1][0]), "fuel.management.end");
    }
}
