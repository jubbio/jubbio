//! InviteManagement.tsx render: the vanity URL card, the toolbar, the invite table and its states.
use super::*;
use crate::theme::tw;
use crate::ui::{icon, SimpleTooltip as _};
use gpui::FontWeight;

/// `formatDate`: short month, day, year and time.
fn format_date(value: &str) -> String {
    use chrono::Datelike as _;
    let Some(local) = chrono::DateTime::parse_from_rfc3339(value).ok().map(|d| d.with_timezone(&chrono::Local)) else {
        return "-".to_owned();
    };
    let day = crate::dates::Ymd { y: local.year(), m: local.month(), d: local.day() };
    format!("{} {}", crate::dates::label(day, crate::dates::DateStyle::Medium), local.format("%H:%M"))
}

/// `formatExpiryDate`: "n gün n saat ... sonra", `unlimited`, `expired`.
fn format_expiry(value: Option<&str>) -> String {
    let tr = crate::i18n::tr;
    let Some(value) = value else { return tr("serverSettings.invites.unlimited").to_owned() };
    let Some(end) = chrono::DateTime::parse_from_rfc3339(value).ok() else { return tr("serverSettings.invites.unlimited").to_owned() };
    let diff = end.timestamp() - chrono::Utc::now().timestamp();
    if diff <= 0 {
        return tr("serverSettings.invites.expired").to_owned();
    }
    let (minutes, hours) = (diff / 60, diff / 3600);
    let days = hours / 24;
    let mut parts: Vec<String> = Vec::new();
    if days > 0 {
        parts.push(format!("{days} {}", tr("serverSettings.invites.day")));
    }
    let remaining_hours = hours % 24;
    if remaining_hours > 0 {
        parts.push(format!("{remaining_hours} {}", tr("serverSettings.invites.hour")));
    }
    let remaining_minutes = minutes % 60;
    if remaining_minutes > 0 {
        parts.push(format!("{remaining_minutes} {}", tr("serverSettings.invites.minute")));
    }
    if days == 0 && remaining_hours == 0 {
        parts.push(format!("{} {}", diff % 60, tr("serverSettings.invites.second")));
    }
    crate::i18n::format("serverSettings.invites.remaining", &[("time", &parts.join(" "))])
}

fn muted_icon_button(id: SharedString, path: &'static str, ink: gpui::Rgba, tint: Option<(gpui::Rgba, gpui::Rgba)>) -> gpui::Stateful<gpui::Div> {
    let base = Button::frame(id)
        .size(px(32.0))
        .rounded(px(8.0))
        .flex()
        .items_center()
        .justify_center()
        .child(icon(path, 16.0, ink));
    match tint {
        Some((fill, line)) => base
            .bg(alpha(fill, 0.1))
            .border_1()
            .border_color(alpha(line, 0.2))
            .hover(move |s| s.bg(alpha(fill, 0.2))),
        None => base.bg(alpha(Theme::surface_overlay(), 0.4)).hover(|s| s.bg(Theme::surface_inset())),
    }
}

impl HomeView {
    fn ss_invites_vanity_card(&self, tier: bool, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let i = self.server_settings.as_ref().unwrap().invites.as_ref().unwrap();
        let tile = div()
            .size(px(32.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(10.0))
            .bg(alpha(tw::amber_500(), 0.1))
            .child(icon("icons/solar-gas-station-bold-duotone.svg", 16.0, tw::amber_400()));
        let amber_button = |id: &'static str, label: SharedString| {
            Button::frame(id)
                .rounded(px(10.0))
                .border_1()
                .border_color(alpha(tw::amber_500(), 0.3))
                .bg(alpha(tw::amber_500(), 0.2))
                .text_color(tw::amber_200())
                .text_size(px(14.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .flex()
                .items_center()
                .justify_center()
                .hover(|s| s.bg(alpha(tw::amber_500(), 0.3)))
                .child(label)
        };
        let card = div()
            .rounded(px(14.0))
            .bg(alpha(Theme::surface_raised(), 0.5))
            .border_1()
            .border_color(Theme::border_default())
            .overflow_hidden();
        if !tier {
            return card
                .child(
                    div()
                        .px(px(16.0))
                        .py(px(12.0))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(tile)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(Theme::text_secondary())
                                        .child(tr("serverSettings.invites.vanityTierLocked")),
                                )
                                .child(
                                    div()
                                        .mt(px(2.0))
                                        .text_size(px(13.0))
                                        .text_color(Theme::text_tertiary())
                                        .child(tr("serverSettings.invites.vanityTierLockedDesc")),
                                ),
                        )
                        .child({
                            let guild = self.server_settings.as_ref().unwrap().guild_id.clone();
                            amber_button(
                                "ss-vanity-fuel",
                                crate::i18n::format("serverSettings.general.unlockWithTier", &[("tier", "3")]).into(),
                            )
                            .h(px(32.0))
                            .px(px(12.0))
                            .flex_none()
                            .text_size(px(12.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.close_server_settings(cx);
                                this.open_guild_fuel(guild.clone(), cx);
                            }))
                        }),
                )
                .into_any_element();
        }
        let typed = i.vanity.read(cx).text().trim().to_owned();
        let dirty = typed != i.vanity_base;
        let active = !i.vanity_base.is_empty();
        let show_copy = active && typed == i.vanity_base;
        let copied = i.vanity_copied;
        let mut body = div()
            .px(px(16.0))
            .py(px(12.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(tile)
                            .child(
                                div()
                                    .child(
                                        div()
                                            .text_size(px(15.0))
                                            .font(crate::theme::inter(FontWeight::MEDIUM))
                                            .text_color(Theme::text_secondary())
                                            .child(tr("serverSettings.invites.vanityTitle")),
                                    )
                                    .child(div().text_size(px(13.0)).text_color(Theme::text_tertiary()).child("Tier 3")),
                            ),
                    )
                    .when(active, |row| {
                        row.child(
                            div()
                                .px(px(8.0))
                                .py(px(2.0))
                                .rounded(px(6.0))
                                .bg(alpha(tw::emerald_500(), 0.1))
                                .text_size(px(11.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(tw::emerald_400())
                                .child(tr("serverSettings.invites.vanityActiveLabel")),
                        )
                    }),
            )
            .child(
                div()
                    .h(px(40.0))
                    .px(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .rounded(px(10.0))
                    .border_1()
                    .border_color(Theme::border_default())
                    .bg(alpha(Theme::surface_overlay(), 0.5))
                    .child(div().flex_none().text_size(px(14.0)).text_color(Theme::text_muted()).child("jubbio.net/"))
                    .child(div().flex_1().min_w_0().child(i.vanity.clone()))
                    .when(show_copy, |row| {
                        let code = i.vanity_base.clone();
                        row.child(
                            Button::frame("ss-vanity-copy")
                                .flex_none()
                                .child(icon(
                                    if copied { "icons/solar-check-circle-bold-duotone.svg" } else { "icons/solar-copy-bold-duotone.svg" },
                                    16.0,
                                    if copied { tw::emerald_400() } else { Theme::text_tertiary() },
                                ))
                                .on_click(cx.listener(move |this, _, _, cx| this.ss_vanity_copy(code.clone(), cx))),
                        )
                    }),
            );
        if dirty {
            body = body.child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(
                        Button::frame("ss-vanity-cancel")
                            .flex_1()
                            .h(px(36.0))
                            .rounded(px(10.0))
                            .bg(alpha(Theme::surface_inset(), 0.4))
                            .hover(|s| s.bg(Theme::interactive_muted()))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .child(tr("serverSettings.invites.vanityCancel"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(i) = this.server_settings.as_mut().and_then(|s| s.invites.as_mut()) {
                                    let text = i.vanity_base.clone();
                                    i.vanity.update(cx, |input, cx| input.set_text(&text, cx));
                                    cx.notify();
                                }
                            })),
                    )
                    .child({
                        let disabled = i.vanity_busy || typed.is_empty() || typed.chars().count() < 3;
                        let button = amber_button("ss-vanity-save", tr("serverSettings.invites.vanitySave").into())
                            .flex_1()
                            .h(px(36.0));
                        if disabled {
                            button.opacity(0.5).cursor_not_allowed().into_any_element()
                        } else {
                            button.on_click(cx.listener(|this, _, _, cx| this.ss_invites_vanity_save(cx))).into_any_element()
                        }
                    }),
            );
        }
        card.child(body).into_any_element()
    }

    fn ss_invites_empty(&self, searching: bool, query: &str, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let action = if searching {
            div()
                .id("ss-invites-show-all-empty")
                .h(px(32.0))
                .px(px(16.0))
                .flex()
                .items_center()
                .rounded(px(6.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(alpha(Theme::surface_overlay(), 0.6))
                .cursor_pointer()
                .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.6)))
                .text_size(px(12.0))
                .text_color(Theme::text_secondary())
                .child(tr("serverSettings.invites.showAllButton"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.ss_invites_close_search(cx);
                }))
                .into_any_element()
        } else {
            Button::frame("ss-invites-create-empty")
                .h(px(36.0))
                .px(px(16.0))
                .rounded(px(8.0))
                .bg(Theme::accent_primary())
                .text_color(Theme::on_accent_button())
                .text_size(px(14.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .flex()
                .items_center()
                .gap(px(6.0))
                .hover(|s| s.bg(alpha(Theme::accent_primary(), 0.9)))
                .child(icon("icons/lucide-plus.svg", 16.0, Theme::on_accent_button()))
                .child(tr("serverSettings.invites.createInvite"))
                .on_click(cx.listener(|this, _, _, cx| this.ss_invite_share_open(cx)))
                .into_any_element()
        };
        div()
            .p(px(48.0))
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .child(div().mb(px(16.0)).child(icon("icons/solar-ghost-bold-duotone.svg", 64.0, Theme::text_muted())))
            .child(
                div()
                    .mb(px(8.0))
                    .text_size(px(18.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_secondary())
                    .child(tr(if searching { "serverSettings.invites.noResults" } else { "serverSettings.invites.noInvites" })),
            )
            .child(
                div()
                    .max_w(px(448.0))
                    .mb(px(if searching { 16.0 } else { 24.0 }))
                    .text_size(px(14.0))
                    .text_color(Theme::text_tertiary())
                    .child(SharedString::from(if searching {
                        crate::i18n::format("serverSettings.invites.noResultsDesc", &[("query", query)])
                    } else {
                        tr("serverSettings.invites.noInvitesDesc").to_owned()
                    })),
            )
            .child(action)
            .into_any_element()
    }

    pub(crate) fn ss_invites(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.ss_invites_ensure_loaded(cx);
        let tr = crate::i18n::tr;
        let s = self.server_settings.as_ref().unwrap();
        let guild = s.guild_id.clone();
        let scroll = s.content_scroll.clone();
        let tier = self.ss_invites_has_tier(&guild);
        let manage = self.resolved_guild_access(&guild).has(1 << 5);
        let i = s.invites.as_ref().unwrap();
        let loading = i.invites.is_none() && i.error.is_none();
        let total = i.invites.as_ref().map_or(0, Vec::len);
        let (search_open, copied_id) = (i.search_open, i.copied.clone());
        let query = i.search.read(cx).text().trim().to_lowercase();
        let sort = i.sort;

        let vanity_section = div()
            .child(
                div().mb(px(12.0)).child(
                    crate::ui::SectionHeader::new(tr("serverSettings.invites.vanityTitle"))
                        .icon("icons/solar-link-bold-duotone.svg")
                        .description(tr("serverSettings.invites.vanityDesc"))
                        .element(),
                ),
            )
            .child(self.ss_invites_vanity_card(tier, cx));

        // toolbar: search toggle + new invite
        let mut actions = div().flex().flex_none().items_center().gap(px(8.0));
        if !loading && total > 0 {
            if search_open {
                actions = actions
                    .child(
                        div().w(px(208.0)).child(
                            Field::new("ss-invites-search", &self.server_settings.as_ref().unwrap().invites.as_ref().unwrap().search)
                                .icon("icons/solar-magnifer-bold-duotone.svg")
                                .box_height(32.0),
                        ),
                    )
                    .child(
                        Button::new("ss-invites-search-close", "")
                            .icon("icons/lucide-x.svg")
                            .size(crate::ui::ButtonSize::Icon)
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.ss_invites_close_search(cx);
                            })),
                    );
            } else {
                actions = actions.child(
                    Button::new("ss-invites-search-open", "")
                        .icon("icons/solar-magnifer-bold-duotone.svg")
                        .size(crate::ui::ButtonSize::Icon)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(|this, _, window, cx| {
                            let search = this.server_settings.as_mut().and_then(|s| s.invites.as_mut()).map(|i| {
                                i.search_open = true;
                                i.search.clone()
                            });
                            if let Some(search) = search {
                                search.read(cx).focus(window);
                            }
                            cx.notify();
                        })),
                );
            }
        }
        actions = actions.child(
            Button::new("ss-invite-new", tr("serverSettings.invites.newInvite"))
                .size(crate::ui::ButtonSize::Sm)
                .icon("icons/lucide-plus.svg")
                .on_click(cx.listener(|this, _, _, cx| this.ss_invite_share_open(cx))),
        );
        let heading = div()
            .mb(px(16.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .child(
                crate::ui::SectionHeader::new(tr("serverSettings.invites.title"))
                    .icon("icons/solar-link-bold-duotone.svg")
                    .description(tr("serverSettings.invites.description"))
                    .element(),
            )
            .child(actions);

        let mut codes = div().child(heading);
        let s = self.server_settings.as_ref().unwrap();
        let i = s.invites.as_ref().unwrap();
        if !query.is_empty() {
            let shown = i
                .invites
                .iter()
                .flatten()
                .filter(|r| {
                    r.code.to_lowercase().contains(&query)
                        || creator(r).to_lowercase().contains(&query)
                        || r.created_by.username.to_lowercase().contains(&query)
                })
                .count();
            codes = codes.child(
                div()
                    .mb(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .rounded_full()
                            .border_1()
                            .border_color(Theme::border_default())
                            .bg(alpha(Theme::surface_overlay(), 0.6))
                            .px(px(12.0))
                            .py(px(4.0))
                            .text_size(px(12.0))
                            .text_color(Theme::text_secondary())
                            .child(icon("icons/solar-magnifer-bold-duotone.svg", 12.0, Theme::text_tertiary()))
                            .child(div().font(crate::theme::inter(FontWeight::MEDIUM)).child(shown.to_string()))
                            .child(tr("serverSettings.invites.resultsFound")),
                    )
                    .child(
                        div()
                            .id("ss-invites-show-all")
                            .cursor_pointer()
                            .rounded(px(6.0))
                            .px(px(10.0))
                            .py(px(4.0))
                            .text_size(px(12.0))
                            .text_color(Theme::text_tertiary())
                            .hover(|style| style.text_color(Theme::text_secondary()).bg(alpha(Theme::surface_overlay(), 0.6)))
                            .child(tr("serverSettings.invites.showAll"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.ss_invites_close_search(cx);
                            })),
                    ),
            );
        }
        let frame = div()
            .rounded(px(10.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_raised(), 0.4))
            .overflow_hidden();
        if let Some(error) = i.error.clone() {
            return div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(32.0))
                .child(vanity_section)
                .child(div().w_full().h(px(1.0)).bg(alpha(Theme::surface_overlay(), 0.7)))
                .child(
                    codes.child(
                        frame.child(
                            div()
                                .p(px(32.0))
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(12.0))
                                .text_color(Theme::danger())
                                .child(SharedString::from(error))
                                .child(
                                    Button::new("ss-invites-retry", tr("common.retry"))
                                        .variant(ButtonVariant::Outline)
                                        .on_click(cx.listener(|this, _, _, cx| this.ss_invites_load(cx))),
                                ),
                        ),
                    ),
                )
                .into_any_element();
        }
        let Some(rows) = i.invites.as_ref() else {
            return div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(32.0))
                .child(vanity_section)
                .child(div().w_full().h(px(1.0)).bg(alpha(Theme::surface_overlay(), 0.7)))
                .child(codes.child(frame.child(
                    div().p(px(32.0)).flex().justify_center().child(crate::ui::spinner("ss-invites-loading", 24.0, Theme::text_tertiary())),
                )))
                .into_any_element();
        };
        let mut shown: Vec<&Invite> = rows
            .iter()
            .filter(|r| {
                query.is_empty()
                    || r.code.to_lowercase().contains(&query)
                    || creator(r).to_lowercase().contains(&query)
                    || r.created_by.username.to_lowercase().contains(&query)
            })
            .collect();
        shown.sort_by(|a, b| {
            let inactive = (expired(a) || full(a)).cmp(&(expired(b) || full(b)));
            if !inactive.is_eq() {
                return inactive;
            }
            let order = match sort.0 {
                "uses" => uses(a).cmp(&uses(b)),
                "expires_at" => a
                    .expires_at
                    .as_deref()
                    .map_or(i64::MAX, |v| chrono::DateTime::parse_from_rfc3339(v).map_or(i64::MAX, |d| d.timestamp()))
                    .cmp(&b.expires_at.as_deref().map_or(i64::MAX, |v| {
                        chrono::DateTime::parse_from_rfc3339(v).map_or(i64::MAX, |d| d.timestamp())
                    })),
                "creator" => creator(a).to_lowercase().cmp(&creator(b).to_lowercase()),
                _ => a.created_at.cmp(&b.created_at),
            };
            if sort.1 { order.reverse() } else { order }
        });
        let expired_count = rows.iter().filter(|r| expired(r)).count();
        let full_count = rows.iter().filter(|r| !expired(r) && full(r)).count();
        let active_count = rows.len() - expired_count - full_count;

        let table_body: AnyElement = if rows.is_empty() {
            self.ss_invites_empty(false, "", cx)
        } else if shown.is_empty() {
            self.ss_invites_empty(true, &query, cx)
        } else {
            let head = |key: Option<&'static str>, label: &'static str, flex: f32, right: bool, cx: &mut Context<Self>| {
                let mut cell = div()
                    .id(SharedString::from(format!("ss-invite-head-{label}")))
                    .flex_basis(px(0.0))
                    .flex_grow()
                    .flex_shrink()
                    .min_w_0()
                    .px(px(16.0))
                    .py(px(12.0))
                    .flex()
                    .items_center()
                    .when(right, |c| c.justify_end())
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_tertiary())
                    .child(SharedString::from(tr(label).to_uppercase()));
                cell = cell.w(gpui::relative(flex));
                if let Some(key) = key {
                    let (path, ink) = if sort.0 != key {
                        ("icons/solar-sort-bold-duotone.svg", Theme::text_muted())
                    } else if sort.1 {
                        ("icons/solar-alt-arrow-down-bold.svg", Theme::accent_primary_text())
                    } else {
                        ("icons/solar-alt-arrow-up-bold.svg", Theme::accent_primary_text())
                    };
                    cell = cell
                        .cursor_pointer()
                        .hover(|s| s.text_color(Theme::text_secondary()))
                        .child(div().ml(px(4.0)).child(icon(path, 12.0, ink)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(i) = this.server_settings.as_mut().and_then(|s| s.invites.as_mut()) {
                                i.sort = if i.sort.0 == key { (key, !i.sort.1) } else { (key, true) };
                                cx.notify();
                            }
                        }));
                }
                cell
            };
            let header = div()
                .flex()
                .bg(alpha(Theme::surface_overlay(), 0.5))
                .border_b_1()
                .border_color(Theme::border_default())
                .child(head(Some("creator"), "serverSettings.invites.creatorHeader", 2.0, false, cx))
                .child(head(None, "serverSettings.invites.codeHeader", 1.4, false, cx))
                .child(head(Some("uses"), "serverSettings.invites.usageHeader", 1.1, false, cx))
                .child(head(Some("expires_at"), "serverSettings.invites.expiryHeader", 1.5, false, cx))
                .child(head(Some("created_at"), "serverSettings.invites.createdHeader", 1.5, false, cx))
                .child(head(None, "serverSettings.invites.actionsHeader", 1.3, true, cx));
            let mut table = div().flex().flex_col().child(header);
            let count = shown.len();
            let visible_rows: Vec<_> = shown.iter().enumerate().map(|(row_index, invite)| {
                let slot = crate::scroll_cull::cull::probe(
                    window, cx, &scroll,
                    SharedString::from(format!("ss-invite-slot-{guild}-{row_index}")),
                );
                let invite = slot.visible.then(|| (*invite).clone());
                (row_index, slot, invite)
            }).collect();
            for (row_index, slot, invite) in visible_rows {
                let Some(inv) = invite.as_ref() else {
                    table = table.child(slot.wrap(None));
                    continue;
                };
                let (is_expired, is_full) = (expired(inv), full(inv));
                let inactive = is_expired || is_full;
                let (tint, hover) = if is_expired {
                    (alpha(tw::red_500(), 0.05), alpha(tw::red_500(), 0.1))
                } else if is_full {
                    (alpha(tw::amber_500(), 0.05), alpha(tw::amber_500(), 0.1))
                } else {
                    (gpui::rgba(0x00000000), alpha(Theme::surface_overlay(), 0.3))
                };
                let creator_name = if inv.created_by.display_name.is_empty() && inv.created_by.username.is_empty() {
                    tr("serverSettings.invites.unknownUser").to_owned()
                } else {
                    creator(inv)
                };
                let avatar = self.avatar(Some(inv.created_by.avatar_url.as_str()).filter(|u| !u.is_empty()), &creator_name, 32.0, 12.0, cx);
                let copy_code = inv.code.clone();
                let copy_code_cell = inv.code.clone();
                let edit = inv.clone();
                let remove = inv.id.clone();
                let was_copied = copied_id.as_deref() == Some(inv.code.as_str());
                let cell = |flex: f32| {
                    div().w(gpui::relative(flex)).flex_basis(px(0.0)).flex_grow().flex_shrink().min_w_0().px(px(16.0)).py(px(12.0))
                };
                let max = inv.max_uses.filter(|n| *n > 0).map(|n| n.to_string()).unwrap_or_else(|| "∞".into());
                let mut row = div()
                    .id(SharedString::from(format!("ss-invite-row-{}", inv.id)))
                    .flex()
                    .items_center()
                    .bg(tint)
                    .hover(move |s| s.bg(hover));
                if row_index + 1 != count {
                    row = row.border_b_1().border_color(Theme::border_default());
                }
                row = row
                    .child(
                        cell(2.0).child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(12.0))
                                .when(inactive, |d| d.opacity(0.6))
                                .child(avatar)
                                .child(
                                    div()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .truncate()
                                                .text_size(px(14.0))
                                                .line_height(px(16.0))
                                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                                .text_color(Theme::text_primary())
                                                .child(SharedString::from(creator_name.clone())),
                                        )
                                        .child(
                                            div()
                                                .truncate()
                                                .text_size(px(12.0))
                                                .line_height(px(14.0))
                                                .text_color(Theme::text_tertiary())
                                                .child(SharedString::from(format!("@{}", inv.created_by.username))),
                                        ),
                                ),
                        ),
                    )
                    .child(
                        cell(1.4).child(
                            div().flex().child(
                                div()
                                    .id(SharedString::from(format!("ss-invite-code-{}", inv.id)))
                                    .px(px(8.0))
                                    .py(px(4.0))
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .text_size(px(14.0))
                                    .font_family("Consolas")
                                    .bg(alpha(Theme::surface_overlay(), if inactive { 0.3 } else { 0.5 }))
                                    .text_color(if inactive { Theme::text_tertiary() } else { Theme::text_secondary() })
                                    .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.6)).text_color(Theme::text_primary()))
                                    .simple_tooltip(
                                        SharedString::from(format!("ss-invite-code-tip-{}", inv.id)),
                                        tr("serverSettings.invites.copyTooltip"),
                                    )
                                    .child(if was_copied {
                                        div().text_color(tw::green_400()).child(tr("serverSettings.invites.copied")).into_any_element()
                                    } else {
                                        SharedString::from(inv.code.clone()).into_any_element()
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| this.ss_invite_copy(copy_code_cell.clone(), cx))),
                            ),
                        ),
                    )
                    .child(
                        cell(1.1).child(
                            div()
                                .flex()
                                .items_center()
                                .text_size(px(14.0))
                                .text_color(if is_full { tw::amber_400() } else { Theme::text_secondary() })
                                .when(is_full, |d| d.font(crate::theme::inter(FontWeight::MEDIUM)))
                                .child(SharedString::from(format!("{} / {max}", uses(inv))))
                                .when(is_full && !is_expired, |d| {
                                    d.child(
                                        div()
                                            .ml(px(6.0))
                                            .text_size(px(10.0))
                                            .font(crate::theme::inter(FontWeight::NORMAL))
                                            .text_color(alpha(tw::amber_400(), 0.8))
                                            .child(tr("serverSettings.invites.full")),
                                    )
                                }),
                        ),
                    )
                    .child(
                        cell(1.5).child(
                            div()
                                .text_size(px(14.0))
                                .text_color(if is_expired { tw::red_400() } else { Theme::text_tertiary() })
                                .when(is_expired, |d| d.font(crate::theme::inter(FontWeight::MEDIUM)))
                                .child(SharedString::from(format_expiry(inv.expires_at.as_deref()))),
                        ),
                    )
                    .child(
                        cell(1.5).child(
                            div()
                                .text_size(px(14.0))
                                .text_color(Theme::text_tertiary())
                                .child(SharedString::from(format_date(&inv.created_at))),
                        ),
                    )
                    .child(
                        cell(1.3).child(
                            div()
                                .flex()
                                .items_center()
                                .justify_end()
                                .gap(px(8.0))
                                .child(
                                    muted_icon_button(
                                        SharedString::from(format!("ss-invite-copy-{}", inv.id)),
                                        if was_copied { "icons/solar-check-circle-bold-duotone.svg" } else { "icons/solar-copy-bold-duotone.svg" },
                                        if was_copied { tw::green_400() } else { Theme::text_tertiary() },
                                        None,
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| this.ss_invite_copy(copy_code.clone(), cx))),
                                )
                                .when(manage && !inactive, |d| {
                                    d.child(
                                        muted_icon_button(
                                            SharedString::from(format!("ss-invite-edit-{}", inv.id)),
                                            "icons/solar-pen-bold-duotone.svg",
                                            Theme::text_tertiary(),
                                            None,
                                        )
                                        .simple_tooltip(
                                            SharedString::from(format!("ss-invite-edit-tip-{}", inv.id)),
                                            tr("serverSettings.invites.editTooltip"),
                                        )
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.ss_invite_open(Some(edit.clone()), window, cx)
                                        })),
                                    )
                                })
                                .when(manage, |d| {
                                    d.child(
                                        muted_icon_button(
                                            SharedString::from(format!("ss-invite-delete-{}", inv.id)),
                                            "icons/solar-trash-bin-trash-bold-duotone.svg",
                                            Theme::text_secondary(),
                                            Some((tw::red_500(), tw::red_500())),
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(i) = this.server_settings.as_mut().and_then(|s| s.invites.as_mut()) {
                                                i.confirm_delete = Some(remove.clone());
                                                cx.notify();
                                            }
                                        })),
                                    )
                                }),
                        ),
                    );
                table = table.child(slot.wrap_isolated(Some(row.into_any_element())));
            }
            table.into_any_element()
        };
        let mut section = codes.child(frame.child(table_body));
        if total > 0 {
            let mut info = div()
                .mt(px(12.0))
                .flex()
                .items_center()
                .text_size(px(12.0))
                .text_color(Theme::text_muted())
                .child(SharedString::from(crate::i18n::format(
                    "serverSettings.invites.totalInvites",
                    &[("count", &total.to_string())],
                )));
            if expired_count > 0 || full_count > 0 {
                info = info.child(
                    div()
                        .ml(px(6.0))
                        .flex()
                        .child("(")
                        .child(div().text_color(tw::emerald_400()).child(SharedString::from(crate::i18n::format(
                            "serverSettings.invites.activeCount",
                            &[("count", &active_count.to_string())],
                        ))))
                        .when(full_count > 0, |d| {
                            d.child(div().text_color(tw::amber_400()).child(SharedString::from(format!(
                                ", {}",
                                crate::i18n::format("serverSettings.invites.fullCount", &[("count", &full_count.to_string())])
                            ))))
                        })
                        .when(expired_count > 0, |d| {
                            d.child(div().text_color(tw::red_400()).child(SharedString::from(format!(
                                ", {}",
                                crate::i18n::format(
                                    "serverSettings.invites.expiredCount",
                                    &[("count", &expired_count.to_string())]
                                )
                            ))))
                        })
                        .child(")"),
                );
            }
            section = section.child(info);
        }
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(32.0))
            .child(vanity_section)
            .child(div().w_full().h(px(1.0)).bg(alpha(Theme::surface_overlay(), 0.7)))
            .child(section)
            .into_any_element()
    }
}
