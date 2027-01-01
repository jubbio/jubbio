//! The "Channels & Roles" page of `GuildOnboarding.tsx` (`page`): the tab strip, `CustomizeView` with the answers of every
//! question, `BrowseChannels` with a follow switch per channel. Changes are saved on their own a moment after the last one.
use super::*;
use crate::theme::tw;
use crate::ui::SwitchSize;

fn type_icon(kind: &str) -> &'static str {
    match kind {
        "stage" | "announcement" => crate::server::channel_type_icon(kind),
        "voice" => "icons/solar-volume-loud-bold-duotone.svg",
        "url" => crate::url_channel::ICON,
        "forum" => "icons/solar-chat-round-dots-bold-duotone.svg",
        "rules" => "icons/solar-checklist-minimalistic-bold-duotone.svg",
        _ => "icons/lucide-hash.svg",
    }
}

/// Channel ids are snowflakes: the last message id says when the channel was last active.
fn last_active(message_id: &str) -> Option<i64> {
    let id: u64 = message_id.parse().ok()?;
    Some(((id >> 22) as i64) + 1_640_995_200_000)
}

fn relative(timestamp: i64) -> String {
    let seconds = ((chrono::Utc::now().timestamp_millis() - timestamp) / 1000).max(0);
    let (n, unit) = [(31_536_000, "year"), (2_592_000, "month"), (86_400, "day"), (3_600, "hour"), (60, "minute")]
        .iter()
        .find(|(size, _)| seconds >= *size)
        .map(|(size, unit)| (seconds / size, *unit))
        .unwrap_or((0, "second"));
    let key = match unit {
        "year" => "time.yearsAgo",
        "month" => "time.monthsAgo",
        "day" => "time.daysAgo",
        "hour" => "time.hoursAgo",
        "minute" => "time.minutesAgo",
        _ => "time.justNow",
    };
    crate::i18n::format(key, &[("count", &n.to_string())])
}

/// `ChannelsIllustration`: a channel list with some channels picked.
fn channels_art() -> AnyElement {
    use std::{cell::RefCell, collections::HashMap, sync::Arc};
    thread_local! {
        static CACHE: RefCell<HashMap<String, Arc<gpui::RenderImage>>> = RefCell::new(HashMap::new());
    }
    let hex = |color: gpui::Rgba| format!("#{:02x}{:02x}{:02x}", (color.r * 255.0) as u8, (color.g * 255.0) as u8, (color.b * 255.0) as u8);
    let (raised, border, inset, overlay, strong, secondary, muted) = (
        hex(Theme::surface_raised()),
        hex(Theme::border_default()),
        hex(Theme::surface_inset()),
        hex(Theme::surface_overlay()),
        hex(Theme::border_strong()),
        hex(Theme::text_secondary()),
        hex(Theme::text_muted()),
    );
    let key = format!("{raised}{secondary}{inset}");
    let image = CACHE.with(|cache| {
        if let Some(image) = cache.borrow().get(&key) {
            return Some(image.clone());
        }
        let mut rows = String::new();
        for i in 0..4 {
            let on = i != 2;
            let y = 30 + i * 15;
            rows.push_str(&format!(
                r##"<g opacity="{o}"><rect x="18" y="{y}" width="74" height="11" rx="5" fill="{f}" {s} stroke-width="1"/><path d="M26 {a}v6M30 {a}v6M23.5 {b}h9M23.5 {c}h9" stroke="{t}" stroke-width="1.1" stroke-linecap="round"/><rect x="34" y="{by}" width="{w}" height="4" rx="2" fill="{t}" opacity="{bo}"/></g>"##,
                o = if on { 1.0 } else { 0.45 },
                f = if on { &overlay } else { &inset },
                s = if on { format!(r#"stroke="{strong}""#) } else { String::new() },
                a = y + 2,
                b = y + 4,
                c = y + 7,
                t = if on { &secondary } else { &muted },
                by = y as f32 + 3.5,
                w = 34 - i * 4,
                bo = if on { 0.8 } else { 0.5 },
            ));
        }
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 100" width="160" height="100" fill="none"><rect x="10" y="8" width="90" height="84" rx="10" fill="{raised}" stroke="{border}" stroke-width="1.5"/><rect x="18" y="16" width="34" height="6" rx="3" fill="{inset}"/>{rows}<circle cx="126" cy="38" r="16" fill="{overlay}" stroke="{strong}" stroke-width="1.5"/><path d="M118 38.5l5.5 5.5L135 32" stroke="{muted}" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"/><rect x="108" y="62" width="36" height="6" rx="3" fill="{inset}"/><rect x="114" y="73" width="24" height="6" rx="3" fill="{inset}" opacity=".6"/></svg>"##
        );
        let mut pixels = crate::media::rasterize_svg(svg.as_bytes(), 600)?;
        for pixel in pixels.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        let image = Arc::new(gpui::RenderImage::new([image::Frame::new(pixels)]));
        cache.borrow_mut().insert(key, image.clone());
        Some(image)
    });
    div()
        .w(px(170.0))
        .h(px(110.0))
        .flex_none()
        .children(image.map(|image| gpui::img(image).size_full().object_fit(gpui::ObjectFit::Contain)))
        .into_any_element()
}

impl HomeView {
    fn member_role_chip(&self, guild: &str, id: &str) -> AnyElement {
        let role = self.stores.guild_roles.get(guild).and_then(|roles| roles.get(id));
        let name = role.and_then(|r| r["name"].as_str()).map(str::to_owned);
        let color = role.and_then(|r| r["color"].as_i64()).filter(|c| *c != 0);
        div()
            .max_w_full()
            .px(px(8.0))
            .py(px(2.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .rounded_full()
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_inset(), 0.5))
            .text_size(px(11.0))
            .line_height(px(16.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(Theme::text_secondary())
            .child(div().size(px(8.0)).flex_none().rounded_full().bg(color.map(|c| gpui::rgb(c as u32)).unwrap_or_else(Theme::text_muted)))
            .child(div().truncate().child(SharedString::from(name.unwrap_or_else(|| crate::i18n::format("orientation.unavailableOption", &[("id", id)])))))
            .into_any_element()
    }

    /// Debounced save: 700 ms after the last change (React `setTimeout(save, 700)`).
    fn schedule_orientation_save(&mut self, cx: &mut Context<Self>) {
        let Some(panel) = self.server.as_mut().and_then(|s| s.orientation.as_mut()) else { return };
        panel.save_token += 1;
        let token = panel.save_token;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(700)).await;
            let _ = this.update(cx, |this, cx| {
                let current = this.server.as_ref().and_then(|s| s.orientation.as_ref()).is_some_and(|p| p.save_token == token && !p.saving);
                if current {
                    this.save_sidebar_orientation(cx);
                }
            });
        })
        .detach();
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn member_channels_page(
        &mut self,
        guild: &str,
        data: &onboarding::OnboardingData,
        categories: Vec<crate::app_api::ChannelCategory>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(panel) = self.server.as_ref().and_then(|s| s.orientation.as_ref()) else { return div().into_any_element() };
        let enabled = data.config.enabled;
        let browse = panel.browse || !enabled;
        let (answers, selected, hidden, saving) = (panel.answers.clone(), panel.selected.clone(), panel.hidden.clone(), panel.saving);
        let search = panel.search.clone();
        let banner_open = !panel.banner_closed;
        let scroll = panel.scroll.clone();
        let t = tr;
        let accent_hex = data.config.accent_color.as_deref().and_then(|v| v.strip_prefix('#')).and_then(|v| u32::from_str_radix(v, 16).ok()).unwrap_or(0x78e609);
        let brand = gpui::rgb(accent_hex);
        let brand_ink = {
            let lin = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
            if lin(brand.r) * 0.2126 + lin(brand.g) * 0.7152 + lin(brand.b) * 0.0722 > 0.179 { gpui::rgb(0x000000) } else { gpui::rgb(0xffffff) }
        };
        let all_channels: Vec<crate::app_api::Channel> = categories.iter().flat_map(|c| c.channels.clone()).collect();
        let resource_ids: std::collections::HashSet<String> =
            if data.config.guide.enabled { data.config.guide.resource_channel_ids.iter().cloned().collect() } else { Default::default() };

        // the channels of the member's own list
        let mut visible: std::collections::HashSet<String> = std::collections::HashSet::new();
        if !enabled {
            visible.extend(all_channels.iter().map(|c| c.id.clone()));
        }
        visible.extend(data.config.default_channel_ids.iter().cloned());
        visible.extend(selected.iter().cloned());
        for prompt in &data.config.prompts {
            let chosen = answers.get(&prompt.id).cloned().unwrap_or_default();
            for option in prompt.options.iter().filter(|o| chosen.contains(&o.id)) {
                visible.extend(option.channel_ids.iter().cloned());
            }
        }
        visible.retain(|id| !hidden.contains(id));

        // ---- tabs ----
        let mut tabs = div().mx(px(20.0)).min_w_0().flex().gap(px(24.0)).border_b_1().border_color(Theme::border_default());
        let tab_defs: Vec<(bool, &str)> = if enabled { vec![(false, t("orientation.overviewTab")), (true, t("orientation.browse"))] } else { vec![(true, t("orientation.browse"))] };
        for (target, label) in tab_defs {
            let active = browse == target;
            tabs = tabs.child(
                div()
                    .id(SharedString::from(format!("cr-tab-{target}")))
                    .debug_selector(|| format!("orientation-tab-{target}-active-{active}"))
                    .pt(px(18.0))
                    .pb(px(12.0))
                    .mb(px(-1.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .border_b_2()
                    .border_color(if active { Theme::text_primary() } else { gpui::rgba(0x00000000).into() })
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(if active { Theme::text_primary() } else { Theme::text_muted() })
                    .cursor_pointer()
                    .hover(|s| s.text_color(if active { Theme::text_primary() } else { Theme::text_secondary() }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(panel) = this.server.as_mut().and_then(|s| s.orientation.as_mut()) {
                            panel.browse = target;
                            panel.scroll.set_offset(gpui::point(px(0.0), px(0.0)));
                            cx.notify();
                        }
                    }))
                    .child(SharedString::from(label.to_owned()))
                    .when(target && enabled, |d| {
                        d.child(
                            div()
                                .px(px(7.0))
                                .py(px(1.0))
                                .rounded_full()
                                .bg(Theme::surface_inset())
                                .text_size(px(11.0))
                                .font(crate::theme::tabular(crate::theme::inter(FontWeight::BOLD)))
                                .text_color(Theme::text_secondary())
                                .child(visible.len().to_string()),
                        )
                    }),
            );
        }

        // ---- the admin promo of a server without onboarding ----
        let is_admin = {
            let access = self.resolved_guild_access(guild);
            access.owner || access.owner_bypass || access.has(crate::permissions::ADMINISTRATOR) || (access.has(crate::permissions::MANAGE_GUILD) && access.has(1 << 41))
        };
        let promo = (!enabled && is_admin).then(|| {
            let target = guild.to_owned();
            div()
                .w_full()
                .min_w_0()
                .mb(px(20.0))
                .p(px(28.0))
                .rounded(px(14.0))
                .border_1()
                .border_color(mix_color(brand, Theme::border_default(), 0.30))
                .bg(mix_color(brand, Theme::surface_raised(), 0.12))
                .child(div().text_size(px(18.0)).line_height(px(24.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::text_primary()).child(t("orientation.adminPromoTitle")))
                .child(div().mt(px(8.0)).text_size(px(13.0)).line_height(px(21.0)).text_color(Theme::text_secondary()).child(t("orientation.adminPromoDesc")))
                .child(
                    div()
                        .id("cr-promo-button")
                        .mt(px(18.0))
                        .px(px(20.0))
                        .py(px(10.0))
                        .rounded(px(10.0))
                        .bg(brand)
                        .text_size(px(14.0))
                        .font(crate::theme::inter(FontWeight::BOLD))
                        .text_color(brand_ink)
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.92))
                        .w_auto()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_server_settings(target.clone(), cx);
                            this.select_server_tab("orientation", cx);
                        }))
                        .child(t("orientation.adminPromoAction")),
                )
        });

        let content: AnyElement = if !browse {
            // ---- CustomizeView ----
            let answered = data.config.prompts.iter().filter(|p| answers.get(&p.id).is_some_and(|a| !a.is_empty())).count();
            let mut page = div().w_full().max_w(px(760.0)).mx_auto().flex().flex_col().gap(px(16.0)).child(
                div()
                    .child(div().text_size(px(16.0)).line_height(px(24.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::text_primary()).child(t("orientation.customizeTitle")))
                    .child(div().mt(px(4.0)).text_size(px(14.0)).line_height(px(23.0)).text_color(Theme::text_muted()).child(t("orientation.customizeIntro")))
                    .when(!data.config.prompts.is_empty(), |d| {
                        d.child(
                            div().mt(px(8.0)).text_size(px(12.0)).font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM))).text_color(Theme::text_tertiary()).child(crate::i18n::format(
                                "orientation.answeredOf",
                                &[("done", &answered.to_string()), ("total", &data.config.prompts.len().to_string())],
                            )),
                        )
                    }),
            );
            if data.config.prompts.is_empty() {
                page = page.child(div().py(px(40.0)).text_center().text_size(px(14.0)).text_color(Theme::text_muted()).child(t("orientation.noQuestions")));
            }
            for (index, prompt) in data.config.prompts.iter().enumerate() {
                let chosen = answers.get(&prompt.id).cloned().unwrap_or_default();
                let is_new = data.state.answers.get(&prompt.id).is_none_or(|a| a.is_empty());
                let mut grid = div().w_full().min_w_0().grid().grid_cols(2).gap(px(10.0));
                for option in &prompt.options {
                    let checked = chosen.contains(&option.id);
                    let names: Vec<String> = all_channels.iter().filter(|c| option.channel_ids.contains(&c.id)).map(|c| c.name.clone()).collect();
                    let (pid, oid, single) = (prompt.id.clone(), option.id.clone(), prompt.single_select);
                    grid = grid.child(
                        div()
                            .id(SharedString::from(format!("cr-option-{pid}-{oid}")))
                            .min_w_0()
                            .p(px(12.0))
                            .flex()
                            .items_start()
                            .gap(px(12.0))
                            .rounded(px(10.0))
                            .border_1()
                            .cursor_pointer()
                            .when(checked, |d| d.border_color(Theme::accent_primary()).bg(Theme::accent_subtle()))
                            .when(!checked, |d| d.border_color(Theme::border_default()).bg(Theme::surface_raised()).hover(|s| s.bg(Theme::surface_inset())))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(panel) = this.server.as_mut().and_then(|s| s.orientation.as_mut()).filter(|p| !p.saving) {
                                    let list = panel.answers.entry(pid.clone()).or_default();
                                    if list.contains(&oid) {
                                        list.retain(|i| i != &oid);
                                    } else {
                                        if single {
                                            list.clear();
                                        }
                                        list.push(oid.clone());
                                    }
                                    this.schedule_orientation_save(cx);
                                }
                            }))
                            .child(
                                div()
                                    .size(px(36.0))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(9.0))
                                    .bg(Theme::surface_inset())
                                    .child(if option.emoji.is_empty() {
                                        crate::ui::icon("icons/solar-stars-bold-duotone.svg", 20.0, Theme::text_tertiary()).into_any_element()
                                    } else {
                                        self.emoji_picture(&option.emoji, 20.0, cx)
                                    }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().text_size(px(14.0)).line_height(px(20.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::text_primary()).child(SharedString::from(option.title.clone())))
                                    .when(!option.description.is_empty(), |d| {
                                        d.child(div().mt(px(2.0)).text_size(px(12.0)).line_height(px(18.0)).text_color(Theme::text_muted()).child(SharedString::from(option.description.clone())))
                                    })
                                    .when(!names.is_empty() || !option.role_ids.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .mt(px(8.0))
                                                .flex()
                                                .flex_wrap()
                                                .items_center()
                                                .gap(px(6.0))
                                                .children(names.iter().take(3).map(|name| {
                                                    div().px(px(7.0)).py(px(2.0)).rounded(px(6.0)).bg(Theme::surface_inset()).text_size(px(11.0)).text_color(Theme::text_secondary()).child(SharedString::from(format!("# {name}")))
                                                }))
                                                .when(names.len() > 3, |d| {
                                                    d.child(div().px(px(7.0)).py(px(2.0)).rounded(px(6.0)).bg(Theme::surface_inset()).text_size(px(11.0)).text_color(Theme::text_secondary()).child(format!("+{}", names.len() - 3)))
                                                })
                                                .children(option.role_ids.iter().map(|id| self.member_role_chip(guild, id))),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .mt(px(2.0))
                                    .size(px(20.0))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(single, |d| d.rounded_full())
                                    .when(!single, |d| d.rounded(px(6.0)))
                                    .border_1()
                                    .when(checked, |d| d.border_color(Theme::accent_primary()).bg(Theme::accent_primary()))
                                    .when(!checked, |d| d.border_color(Theme::border_strong()).bg(alpha(Theme::surface_inset(), 0.4)))
                                    .children(checked.then(|| crate::ui::icon("icons/lucide-check.svg", 14.0, Theme::on_accent_button()))),
                            ),
                    );
                }
                // a column, so the grid gets the card's definite width instead of its content's
                page = page.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .p(px(16.0))
                        .rounded(px(10.0))
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(Theme::surface_overlay())
                        .child(
                            div()
                                .mb(px(12.0))
                                .flex()
                                .items_start()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .size(px(24.0))
                                        .flex_none()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(7.0))
                                        .bg(Theme::surface_inset())
                                        .text_size(px(12.0))
                                        .font(crate::theme::inter(FontWeight::BOLD))
                                        .text_color(Theme::text_secondary())
                                        .child((index + 1).to_string()),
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
                                                .child(div().min_w_0().text_size(px(14.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::text_primary()).child(SharedString::from(prompt.title.clone())))
                                                .when(is_new, |d| {
                                                    d.child(
                                                        div()
                                                            .px(px(8.0))
                                                            .py(px(2.0))
                                                            .rounded(px(6.0))
                                                            .bg(Theme::accent_primary())
                                                            .text_size(px(10.0))
                                                            .font(crate::theme::inter(FontWeight::EXTRA_BOLD))
                                                            .text_color(Theme::on_accent_button())
                                                            .child(t("orientation.newBadge")),
                                                    )
                                                }),
                                        )
                                        .child(div().mt(px(2.0)).text_size(px(12.0)).text_color(Theme::text_muted()).child(t(if prompt.single_select { "orientation.pickOne" } else { "orientation.selectAllThatApply" }))),
                                ),
                        )
                        .child(grid),
                );
            }
            page.into_any_element()
        } else {
            // ---- BrowseChannels ----
            let term = search.read(cx).text().trim().to_lowercase();
            let mut groups = div().flex().flex_col().gap(px(20.0));
            let mut any = false;
            for category in &categories {
                let channels: Vec<&crate::app_api::Channel> = category.channels.iter().filter(|c| c.channel_type != "category" && c.name.to_lowercase().contains(&term)).collect();
                if channels.is_empty() {
                    continue;
                }
                any = true;
                let ids: Vec<String> = channels.iter().filter(|c| !resource_ids.contains(&c.id)).map(|c| c.id.clone()).collect();
                let all = ids.iter().all(|id| visible.contains(id));
                let group_ids = ids.clone();
                let mut list = div().flex().flex_col().rounded(px(10.0)).border_1().border_color(Theme::border_default()).bg(Theme::surface_overlay());
                let count = channels.len();
                for (index, channel) in channels.iter().enumerate() {
                    let checked = visible.contains(&channel.id);
                    let resource = resource_ids.contains(&channel.id);
                    let avatar = (resource.then(|| data.config.guide.resources.iter().find(|r| r.channel_id == channel.id).and_then(|r| r.icon_url.clone())).flatten())
                        .filter(|u| !u.is_empty())
                        .or_else(|| channel.avatar_url.clone().filter(|u| !u.is_empty()));
                    let row_id = SharedString::from(format!("cr-channel-{}", channel.id));
                    let (toggle_id, open_id, settings_channel) = (channel.id.clone(), channel.id.clone(), (*channel).clone());
                    let active = channel.last_message_id.as_deref().and_then(last_active);
                    let subtitle = {
                        let mut text = String::new();
                        if let Some(at) = active {
                            text.push_str(&crate::i18n::format("orientation.wasActive", &[("when", &relative(at))]));
                        }
                        if let Some(topic) = channel.topic.as_deref().filter(|t| !t.is_empty()) {
                            if !text.is_empty() {
                                text.push_str(" · ");
                            }
                            text.push_str(topic);
                        }
                        text
                    };
                    let voice = matches!(channel.channel_type.as_str(), "voice" | "stage");
                    let guild_id = guild.to_owned();
                    let can_settings = {
                        let access = self.resolved_guild_access(guild);
                        access.owner || access.owner_bypass || access.has(crate::permissions::ADMINISTRATOR) || access.has(crate::permissions::MANAGE_CHANNELS)
                    };
                    let mut row = div()
                        .id(row_id.clone())
                        .group(row_id.clone())
                        .h(px(56.0))
                        .px(px(14.0))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .when(index + 1 != count, |d| d.border_b_1().border_color(Theme::border_subtle()))
                        .when(index == 0, |d| d.rounded_t(px(9.0)))
                        .when(index + 1 == count, |d| d.rounded_b(px(9.0)))
                        .hover(|s| s.bg(Theme::surface_inset()));
                    if !resource {
                        row = row.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| this.member_toggle_channels(&[toggle_id.clone()], !checked, cx)));
                    }
                    list = list.child(
                        row.child(
                            div()
                                .size(px(32.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(4.0))
                                .overflow_hidden()
                                .when(avatar.is_some(), |tile| tile.bg(alpha(Theme::surface_inset(), 0.5)))
                                .child(match avatar.and_then(|url| self.remote_picture(&url, 64, None, 0.0, cx)) {
                                    Some(picture) => picture,
                                    None => crate::ui::icon(if resource { "icons/solar-book-bookmark-bold-duotone.svg" } else { type_icon(&channel.channel_type) }, 22.0, Theme::text_tertiary()).into_any_element(),
                                }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().truncate().text_size(px(14.0)).line_height(px(20.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::text_primary()).child(SharedString::from(channel.name.clone())))
                                .when(resource, |d| d.child(div().mt(px(2.0)).text_size(px(11.0)).text_color(Theme::text_muted()).child(t("orientation.resourcePageLabel"))))
                                .when(!subtitle.is_empty(), |d| {
                                    d.child(div().mt(px(2.0)).truncate().text_size(px(11.0)).line_height(px(14.0)).text_color(Theme::text_muted()).child(SharedString::from(subtitle.clone())))
                                }),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("cr-open-{}", channel.id)))
                                .flex_none()
                                .px(px(12.0))
                                .py(px(5.0))
                                .rounded(px(8.0))
                                .bg(Theme::text_primary())
                                .text_size(px(12.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::surface_raised())
                                .cursor_pointer()
                                .when(!resource, |d| d.opacity(0.0).group_hover(row_id.clone(), |s| s.opacity(1.0)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.open_orientation_channel(&open_id, cx)
                                }))
                                .child(t(if voice { "orientation.joinChannel" } else { "orientation.viewChannel" })),
                        )
                        .when(can_settings, |d| {
                            d.child(
                                div()
                                    .id(SharedString::from(format!("cr-settings-{}", channel.id)))
                                    .flex_none()
                                    .p(px(6.0))
                                    .rounded(px(8.0))
                                    .bg(Theme::text_primary())
                                    .cursor_pointer()
                                    .opacity(0.0)
                                    .group_hover(row_id.clone(), |s| s.opacity(1.0))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        let c = settings_channel.clone();
                                        this.open_channel_settings(guild_id.clone(), c.id, c.name, c.channel_type, cx);
                                    }))
                                    .child(crate::ui::icon("icons/solar-settings-bold.svg", 16.0, Theme::surface_raised())),
                            )
                        })
                        .when(!resource, |d| {
                            d.child(
                                div()
                                    .size(px(18.0))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(5.0))
                                    .border_1()
                                    .when(checked, |d| d.border_color(Theme::accent_primary()).bg(Theme::accent_primary()))
                                    .when(!checked, |d| d.border_color(Theme::border_strong()).bg(Theme::surface_inset()))
                                    .children(checked.then(|| crate::ui::icon("icons/lucide-check.svg", 13.0, Theme::on_accent_button()))),
                            )
                        }),
                    );
                }
                groups = groups.child(
                    div()
                        .child(
                            div()
                                .mb(px(10.0))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(12.0))
                                .child(div().text_size(px(13.0)).line_height(px(18.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::text_secondary()).child(SharedString::from(category.category_name.clone())))
                                .when(!ids.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(10.0))
                                            .text_size(px(12.0))
                                            .font(crate::theme::inter(FontWeight::MEDIUM))
                                            .text_color(Theme::text_secondary())
                                            .child(t("orientation.followCategory"))
                                            .child(Switch::new(SharedString::from(format!("cr-group-{}", category.category_id)), all).size(SwitchSize::Sm).disabled(saving).on_toggle(
                                                cx.listener(move |this, _, _, cx| this.member_toggle_channels(&group_ids, !all, cx)),
                                            )),
                                    )
                                }),
                        )
                        .child(list),
                );
            }
            let mut stack = div().min_w_0().flex().flex_col().gap(px(20.0)).child(crate::ui::Field::new("cr-search", &search).icon("icons/solar-magnifer-bold.svg").box_height(44.0));
            if banner_open {
                stack = stack.child(
                    div()
                        .relative()
                        .py(px(14.0))
                        .pl(px(14.0))
                        .pr(px(40.0))
                        .flex()
                        .items_center()
                        .gap(px(20.0))
                        .rounded(px(10.0))
                        .bg(Theme::surface_overlay())
                        .child(channels_art())
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().text_size(px(14.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::text_primary()).child(t("orientation.pickChannelsTitle")))
                                .child(div().mt(px(4.0)).text_size(px(12.0)).line_height(px(19.0)).text_color(Theme::text_secondary()).child(t("orientation.pickChannelsDesc")))
                                .child(
                                    div()
                                        .mt(px(4.0))
                                        .flex()
                                        .gap(px(4.0))
                                        .text_size(px(12.0))
                                        .line_height(px(19.0))
                                        .text_color(Theme::text_secondary())
                                        .child(div().font(crate::theme::inter(FontWeight::BOLD)).child(t("orientation.noteLabel")))
                                        .child(t("orientation.mentionsAlwaysShown")),
                                ),
                        )
                        .child(
                            div()
                                .id("cr-banner-close")
                                .absolute()
                                .top(px(12.0))
                                .right(px(12.0))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(panel) = this.server.as_mut().and_then(|s| s.orientation.as_mut()) {
                                        panel.banner_closed = true;
                                        cx.notify();
                                    }
                                }))
                                .child(crate::ui::icon("icons/lucide-x.svg", 20.0, Theme::text_muted())),
                        ),
                );
            }
            stack
                .child(if any {
                    groups.into_any_element()
                } else {
                    div().py(px(32.0)).text_center().text_size(px(14.0)).text_color(Theme::text_muted()).child(t("orientation.noChannels")).into_any_element()
                })
                .into_any_element()
        };

        // `min_w_0`: a flex child is as wide as its content at least; without it the page grew past the window and ran off to the right
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .child(tabs)
            .child(
                div()
                    .id("guild-orientation-page")
                    .flex_1()
                    .w_full()
                    .min_w_0()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .px(px(20.0))
                    .pt(px(16.0))
                    .pb(px(24.0))
                    .child(div().w_full().min_w_0().flex().flex_col().children(promo).child(div().w_full().min_w_0().child(content))),
            )
            .child(crate::ui::scrollbar::div_scrollbar("orientation-page-scroll", &scroll))
            .map(|page| self.route_motion.page(page))
    }

    /// `toggleChannels`: following puts the channels in the list, unfollowing hides them.
    fn member_toggle_channels(&mut self, ids: &[String], follow: bool, cx: &mut Context<Self>) {
        let Some(panel) = self.server.as_mut().and_then(|s| s.orientation.as_mut()).filter(|p| !p.saving) else { return };
        for id in ids {
            if follow {
                panel.hidden.remove(id);
                panel.selected.insert(id.clone());
            } else {
                panel.hidden.insert(id.clone());
                panel.selected.remove(id);
            }
        }
        self.schedule_orientation_save(cx);
    }
}

fn mix_color(a: gpui::Rgba, b: gpui::Rgba, t: f32) -> gpui::Rgba {
    gpui::Rgba { r: a.r * t + b.r * (1.0 - t), g: a.g * t + b.g * (1.0 - t), b: a.b * t + b.b * (1.0 - t), a: 1.0 }
}

#[allow(dead_code)]
fn _unused() {
    let _ = tw::amber_500;
}

