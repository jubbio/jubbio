use super::*;
use crate::rest::types::discovery::{DiscoveryCategory, DiscoveryEligibility};
use crate::theme::tw;
use crate::ui::{icon, Button, Select};
use gpui::FontWeight;

pub struct DiscoveryState {
    loading: bool,
    error: Option<String>,
    request: u64,
    eligibility: Option<DiscoveryEligibility>,
    categories: Vec<DiscoveryCategory>,
    selected: Option<String>,
    saving: bool,
}

impl HomeView {
    fn ss_discovery_load(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_mut() else {
            return;
        };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        let request = crate::navigation::next_request_epoch();
        state.discovery = Some(DiscoveryState {
            loading: true,
            error: None,
            request,
            eligibility: None,
            categories: Vec::new(),
            selected: None,
            saving: false,
        });
        let target = guild.clone();
        self.run_in_background(
            move |api| {
                let eligibility = crate::rest::discovery::get_guild_discovery_eligibility(&api, &target)?;
                let settings = crate::rest::discovery::get_guild_discovery_settings(&api, &target)?;
                let categories = crate::rest::discovery::get_discovery_categories(
                    &api,
                    Some(&crate::rest::discovery::GetDiscoveryCategoriesOptions { selectable: Some(true) }),
                )?;
                Ok((eligibility, settings, categories))
            },
            move |this, result, cx| {
                let Some(d) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.discovery.as_mut())
                    .filter(|d| d.request == request)
                else {
                    return;
                };
                d.loading = false;
                match result {
                    Ok((eligibility, settings, categories)) => {
                        d.eligibility = Some(eligibility);
                        d.selected = settings.primary_category_id;
                        d.categories = categories.into_iter().filter(|c| c.key != "CREATOR").collect();
                    }
                    Err(error) => d.error = Some(error.message),
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(crate) fn ss_discovery(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.server_settings.as_ref().is_some_and(|s| s.discovery.is_none()) {
            self.ss_discovery_load(cx);
        }
        let state = self.server_settings.as_ref().unwrap();
        let tr = crate::i18n::tr;
        if !self.resolved_guild_access(&state.guild_id).has(crate::permissions::MANAGE_GUILD) {
            return div()
                .py(px(64.0))
                .flex()
                .flex_col()
                .items_center()
                .text_center()
                .child(div().mb(px(16.0)).child(icon("icons/solar-shield-warning-bold-duotone.svg", 48.0, Theme::text_muted())))
                .child(
                    div()
                        .mb(px(8.0))
                        .text_size(px(18.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(Theme::text_secondary())
                        .child(tr("discoverySettings.noPermission")),
                )
                .child(div().max_w(px(448.0)).text_size(px(14.0)).text_color(Theme::text_tertiary()).child(tr("discoverySettings.noPermissionDesc")))
                .into_any_element();
        }
        let d = state.discovery.as_ref().unwrap();
        if d.loading {
            return div()
                .py(px(64.0))
                .flex()
                .justify_center()
                .child(crate::ui::spinner("ss-discovery-loading", 32.0, Theme::accent_primary_text()))
                .into_any_element();
        }
        if let Some(error) = &d.error {
            return div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(error.clone())
                .child(Button::new("ss-discovery-retry", tr("common.retry")).on_click(cx.listener(|this, _, _, cx| this.ss_discovery_load(cx))))
                .into_any_element();
        }
        let mut page = div().flex().flex_col().gap(px(24.0));
        if let Some(e) = &d.eligibility {
            let eligible = e.is_eligible || e.eligible == Some(true);
            let passed = e.checks.iter().filter(|c| c.passed).count();
            let total = e.checks.len();
            let percent = if total > 0 { ((passed as f32 / total as f32) * 100.0).round() as u32 } else { 0 };
            let (teal_text, teal_fill) = (tw::teal_300(), tw::teal_400());
            let tone = if eligible { teal_text } else if percent >= 50 { tw::amber_300() } else { tw::rose_300() };
            let bar = if eligible { teal_fill } else if percent >= 50 { tw::amber_400() } else { tw::rose_400() };
            let mut overview = div()
                .p(px(24.0))
                .rounded(px(16.0))
                .border_1()
                .flex()
                .flex_col()
                .when(eligible, |d| d.bg(alpha(tw::teal_950(), 0.3)).border_color(alpha(tw::teal_800(), 0.25)))
                .when(!eligible, |d| d.bg(alpha(Theme::surface_overlay(), 0.2)).border_color(Theme::border_default()))
                .child(
                    div()
                        .mb(px(20.0))
                        .flex()
                        .items_center()
                        .gap(px(16.0))
                        .child(
                            div()
                                .size(px(56.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(16.0))
                                .when(eligible, |d| d.bg(alpha(tw::teal_900(), 0.4)))
                                .when(!eligible, |d| d.bg(Theme::accent_subtle()))
                                .child(icon(
                                    "icons/solar-compass-bold-duotone.svg",
                                    28.0,
                                    if eligible { teal_text } else { Theme::accent_primary_text() },
                                )),
                        )
                        .child(
                            div()
                                .flex_1()
                                .child(
                                    div()
                                        .text_size(px(18.0))
                                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                        .text_color(if eligible { tw::teal_200() } else { Theme::text_primary() })
                                        .child(tr(if eligible { "discoverySettings.eligible" } else { "discoverySettings.notEligible" })),
                                )
                                .child(
                                    div()
                                        .mt(px(2.0))
                                        .text_size(px(14.0))
                                        .text_color(Theme::text_tertiary())
                                        .child(tr(if eligible { "discoverySettings.eligibleDesc" } else { "discoverySettings.notEligibleDesc" })),
                                ),
                        ),
                );
            if total > 0 {
                let mut progress = div()
                    .mb(px(20.0))
                    .child(
                        div()
                            .mb(px(8.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_tertiary())
                                    .child(crate::i18n::format(
                                        "discoverySettings.checksProgress",
                                        &[("passed", &passed.to_string()), ("total", &total.to_string())],
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(tone)
                                    .child(format!("%{percent}")),
                            ),
                    )
                    .child(
                        div()
                            .h(px(10.0))
                            .w_full()
                            .rounded_full()
                            .bg(alpha(Theme::surface_inset(), 0.3))
                            .overflow_hidden()
                            .child(div().h_full().w(gpui::relative(percent as f32 / 100.0)).rounded_full().bg(bar)),
                    );
                if let Some(at) = e.last_calculated_at.as_ref().filter(|a| !a.is_empty()) {
                    progress = progress.child(
                        div()
                            .mt(px(8.0))
                            .text_size(px(11.0))
                            .text_color(Theme::text_muted())
                            .child(crate::i18n::format("discoverySettings.lastChecked", &[("date", &crate::dates::timestamp(at))])),
                    );
                }
                overview = overview.child(progress);
            }
            let mut list = div().flex().flex_col().gap(px(8.0));
            for check in e.checks.iter().filter(|c| !c.passed).chain(e.checks.iter().filter(|c| c.passed)) {
                let title = crate::i18n::lookup(&format!("discoverySettings.checks.{}.title", check.name)).unwrap_or(&check.name).to_owned();
                let description = crate::i18n::lookup(&format!("discoverySettings.checks.{}.desc", check.name)).unwrap_or_default().to_owned();
                let ok = check.passed;
                let (ink, tile_fill, card_fill, card_border, badge_fill) = if ok {
                    (tw::teal_300(), alpha(tw::teal_900(), 0.4), alpha(tw::teal_950(), 0.3), alpha(tw::teal_800(), 0.25), alpha(tw::teal_900(), 0.4))
                } else {
                    (tw::rose_300(), alpha(tw::rose_900(), 0.3), alpha(tw::rose_950(), 0.2), alpha(tw::rose_800(), 0.2), alpha(tw::rose_900(), 0.3))
                };
                let check_icon = match check.name.as_str() {
                    "minimum_members" => "icons/solar-users-group-rounded-bold-duotone.svg",
                    "description_required" => "icons/solar-file-text-bold-duotone.svg",
                    "avatar_required" => "icons/solar-gallery-bold-duotone.svg",
                    "rules_channel_required" => "icons/solar-document-text-bold-duotone.svg",
                    "server_age" => "icons/solar-clock-circle-bold-duotone.svg",
                    "activity_score" => "icons/solar-chat-square-bold-duotone.svg",
                    "community_enabled" => "icons/solar-global-bold-duotone.svg",
                    "not_nsfw" => "icons/solar-shield-check-bold-duotone.svg",
                    _ => "icons/solar-check-circle-bold-duotone.svg",
                };
                let status_ink = if ok { tw::teal_400() } else { tw::rose_400() };
                let value = |label: &'static str, text: &str| {
                    div()
                        .flex()
                        .gap(px(4.0))
                        .text_size(px(12.0))
                        .text_color(Theme::text_muted())
                        .child(tr(label))
                        .child(":")
                        .child(div().text_color(Theme::text_tertiary()).child(SharedString::from(text.to_owned())))
                };
                list = list.child(
                    div()
                        .px(px(16.0))
                        .py(px(14.0))
                        .flex()
                        .items_start()
                        .gap(px(14.0))
                        .rounded(px(12.0))
                        .border_1()
                        .bg(card_fill)
                        .border_color(card_border)
                        .child(
                            div()
                                .mt(px(2.0))
                                .size(px(36.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(12.0))
                                .bg(tile_fill)
                                .child(icon(check_icon, 18.0, ink)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .text_size(px(14.0))
                                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                                .text_color(Theme::text_secondary())
                                                .child(SharedString::from(title)),
                                        )
                                        .child(icon(
                                            if ok { "icons/solar-check-circle-bold-duotone.svg" } else { "icons/solar-close-circle-bold-duotone.svg" },
                                            14.0,
                                            status_ink,
                                        )),
                                )
                                .child(
                                    div()
                                        .mt(px(2.0))
                                        .text_size(px(12.0))
                                        .text_color(Theme::text_tertiary())
                                        .child(SharedString::from(description)),
                                )
                                .child(
                                    div()
                                        .mt(px(8.0))
                                        .flex()
                                        .flex_wrap()
                                        .gap_x(px(12.0))
                                        .gap_y(px(4.0))
                                        .child(value("discoverySettings.requiredLabel", &check.required))
                                        .child(value("discoverySettings.currentStatus", &check.current)),
                                )
                                .child(
                                    div()
                                        .mt(px(8.0))
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .px(px(8.0))
                                                .py(px(2.0))
                                                .rounded(px(6.0))
                                                .bg(badge_fill)
                                                .text_size(px(12.0))
                                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                                .text_color(ink)
                                                .child(tr(if ok { "discoverySettings.checkPassed" } else { "discoverySettings.checkFailed" })),
                                        )
                                        .when(!ok && check.name == "community_enabled", |row| {
                                            row.child(
                                                div()
                                                    .id("ss-discovery-enable-community")
                                                    .px(px(10.0))
                                                    .py(px(2.0))
                                                    .rounded(px(6.0))
                                                    .bg(Theme::accent_subtle())
                                                    .border_1()
                                                    .border_color(Theme::accent_border())
                                                    .text_size(px(12.0))
                                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                                    .text_color(Theme::accent_primary_text())
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|this, _, _, cx| this.select_server_tab("community", cx)))
                                                    .child(tr("discoverySettings.enableCommunity")),
                                            )
                                        }),
                                ),
                        ),
                );
            }
            if total > 0 {
                overview = overview.child(list);
            }
            page = page.child(overview);
        }
        page = page.child(separator());

        let selected_label = d
            .selected
            .as_ref()
            .and_then(|id| d.categories.iter().find(|c| c.id.to_string() == *id))
            .map(|c| c.name.clone().unwrap_or_else(|| c.key.clone()));
        let mut select = Select::new("ss-discovery-category", d.selected.clone().map(SharedString::from))
            .width(384.0)
            .placeholder(tr("discoverySettings.category.placeholder"));
        for category in &d.categories {
            select = select
                .option(category.id.to_string(), category.name.clone().unwrap_or_else(|| category.key.clone()))
                .option_visual(crate::ui::SelectLeading::Tile { icon: "icons/solar-folder-bold-duotone.svg", size: 32.0 });
        }
        let _ = selected_label;
        let view = cx.entity();
        let select = select.on_change(move |value, _, cx| {
            view.update(cx, |this, cx| {
                let Some(state) = this.server_settings.as_ref() else {
                    return;
                };
                let (guild, instance) = (state.guild_id.clone(), state.instance);
                if !this.resolved_guild_access(&guild).has(crate::permissions::MANAGE_GUILD) {
                    return;
                }
                let Some(d) = this.server_settings.as_mut().and_then(|s| s.discovery.as_mut()).filter(|d| !d.saving) else {
                    return;
                };
                let selected = value.to_string();
                if d.selected.as_ref() == Some(&selected) {
                    return;
                }
                let previous = d.selected.clone();
                d.selected = Some(selected.clone());
                d.saving = true;
                let target = guild.clone();
                let submitted = selected.clone();
                this.run_in_background(
                    move |api| crate::rest::discovery::update_guild_discovery_category(&api, &target, Some(&submitted)),
                    move |this, result, cx| {
                        let Some(d) = this
                            .server_settings
                            .as_mut()
                            .filter(|s| s.guild_id == guild && s.instance == instance)
                            .and_then(|s| s.discovery.as_mut())
                        else {
                            return;
                        };
                        d.saving = false;
                        if result.is_err() {
                            // React restores the saved category when the request fails
                            d.selected = previous;
                        }
                        cx.notify();
                    },
                    cx,
                );
                cx.notify();
            })
        });
        page.child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(icon("icons/solar-folder-bold-duotone.svg", 16.0, Theme::text_tertiary()))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::text_secondary())
                                .child(tr("discoverySettings.category.title")),
                        ),
                )
                .child(select)
                .when(d.saving, |d| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_size(px(12.0))
                            .text_color(Theme::text_tertiary())
                            .child(crate::ui::spinner("ss-discovery-saving", 12.0, Theme::text_tertiary()))
                            .child(tr("discoverySettings.category.saving")),
                    )
                }),
        )
        .into_any_element()
    }
}
