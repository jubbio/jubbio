//! Partnership settings tab of the server settings panel
//! (`components/app/server/settings/PartnershipSettings.tsx`).
//!
//! If an application already exists, its status (pending / approved / rejected) and submitted
//! details are shown (with a re-apply action when rejected). Otherwise an apply form collects the
//! partner type, the platforms, the follower range, a contact email and an optional reason, then
//! submits via the partnership REST.
//!
//! The application follows React’s three steps and keeps up to ten social links.
use crate::home::HomeView;
use crate::input::{Edited, TextInput};
use crate::rest::partnership::PartnershipStatusResponseApplicationPartnerType as PTypeApp;
use crate::rest::partnership::{
    PartnershipApplyRequest, PartnershipApplyRequestPartnerType as PType, PartnershipApplyRequestPlatforms as Platform,
    PartnershipStatusResponseApplication as App, PartnershipStatusResponseApplicationStatus as Status,
};
use crate::theme::{alpha, Theme};
use crate::ui::{icon, Button, Field};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, Rgba, SharedString, Window};

const PARTNER_TYPES: &[(&str, &str, u32, u32)] = &[
    ("content_creator", "icons/solar-clapperboard-play-bold-duotone.svg", 0xa855f7, 0xec4899),
    ("community", "icons/solar-users-group-rounded-bold-duotone.svg", 0x3b82f6, 0x06b6d4),
    ("corporate", "icons/solar-buildings-bold-duotone.svg", 0xf59e0b, 0x22c55e),
];
/// (id, label, brand colour, icon).
const PLATFORMS: &[(&str, &str, u32, &str)] = &[
    ("youtube", "YouTube", 0xFF0000, "icons/simple-youtube.svg"),
    ("twitch", "Twitch", 0x9146FF, "icons/simple-twitch.svg"),
    ("kick", "Kick", 0x53FC18, "icons/simple-kick.svg"),
    ("instagram", "Instagram", 0xE4405F, "icons/simple-instagram.svg"),
    ("tiktok", "TikTok", 0x00F2EA, "icons/simple-tiktok.svg"),
    ("twitter", "X (Twitter)", 0xFFFFFF, "icons/simple-x.svg"),
    ("discord", "Discord", 0x5865F2, "icons/simple-discord.svg"),
    ("other", "moderation.other", 0x94A3B8, "icons/solar-global-bold.svg"),
];
/// A platform's label: brand names stay as they are, "other" comes from the catalog.
fn platform_label(id: &str, name: &'static str) -> String {
    if id == "other" { crate::i18n::tr(name).to_owned() } else { name.to_owned() }
}

/// (label, avg follower count sent as `follower_count`).
const FOLLOWER_RANGES: &[(&str, i64)] = &[
    ("1.000 - 5.000", 3000),
    ("5.000 - 10.000", 7500),
    ("10.000 - 50.000", 30000),
    ("50.000 - 100.000", 75000),
    ("100.000 - 500.000", 300000),
    ("500.000+", 500000),
];

/// Partnership tab state.
pub struct PartnershipState {
    pub loaded: bool,
    pub error: Option<String>,
    pub step: u8,
    pub social: Vec<Entity<TextInput>>,
    pub existing: Option<App>,
    pub submitting: bool,
    pub done: bool,
    // Form.
    pub partner_type: Option<String>,
    pub platforms: Vec<String>,
    pub follower_count: Option<i64>,
    pub email: Entity<TextInput>,
    pub reason: Entity<TextInput>,
}

fn platform_to_enum(p: &str) -> Platform {
    match p {
        "youtube" => Platform::Youtube,
        "twitch" => Platform::Twitch,
        "discord" => Platform::Discord,
        "twitter" => Platform::Twitter,
        "instagram" => Platform::Instagram,
        "tiktok" => Platform::Tiktok,
        "kick" => Platform::Kick,
        _ => Platform::Other,
    }
}
fn type_to_enum(t: &str) -> PType {
    match t {
        "content_creator" => PType::ContentCreator,
        "community" => PType::Community,
        "corporate" => PType::Corporate,
        _ => PType::Other,
    }
}

impl HomeView {
    pub(crate) fn ss_partnership_ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self
            .server_settings
            .as_ref()
            .and_then(|s| s.partnership.as_ref())
            .is_some()
        {
            return;
        }
        let email = cx.new(|cx| {
            let mut t = TextInput::new("ornek@mail.com", false, cx).with_placeholder_alpha(1.0);
            if let Some(me_email) = self.data().and_then(|d| d.me.email.clone()) {
                t.set_text(&me_email, cx);
            }
            t
        });
        let reason = cx.new(|cx| {
            TextInput::new(
                crate::i18n::tr("partnership.settings.reasonPlaceholder"),
                false,
                cx,
            )
            .with_placeholder_alpha(1.0)
            .with_multiline()
            .with_max_len(2000)
            .with_max_bytes(8000)
        });
        for input in [&email, &reason] {
            cx.subscribe(input, |this, _, _: &Edited, cx| {
                if this.server_settings.is_some() {
                    cx.notify();
                }
            })
            .detach();
        }
        let social = self.ss_part_social_input(cx);
        if let Some(ss) = self.server_settings.as_mut() {
            ss.partnership = Some(PartnershipState {
                loaded: false,
                error: None,
                step: 0,
                social: vec![social],
                existing: None,
                submitting: false,
                done: false,
                partner_type: None,
                platforms: Vec::new(),
                follower_count: None,
                email,
                reason,
            });
        }
        if std::env::var("JUBBIO_BENCH").is_ok_and(|case| {
            case == "server-settings"
                || matches!(case.as_str(), "server-settings/partnership-loaded" | "server-settings/partnership-platforms" | "server-settings/partnership-details")
        })
            && self.server_settings.as_ref().is_some_and(|s| s.guild_id == "qa-guild")
        {
            self.server_settings
                .as_mut()
                .unwrap()
                .partnership
                .as_mut()
                .unwrap()
                .loaded = true;
            return;
        }
        let guild_id = self
            .server_settings
            .as_ref()
            .map(|s| s.guild_id.clone())
            .unwrap_or_default();
        self.ss_load_partnership(guild_id, cx);
    }

    fn ss_load_partnership(&mut self, guild: String, cx: &mut Context<Self>) {
        let Some(instance) = self.server_settings.as_ref().map(|s| s.instance) else {
            return;
        };
        let target = guild.clone();
        self.run_in_background(
            move |api| crate::rest::partnership::get_status(&api, &target),
            move |this, result, cx| {
                let Some(ps) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.partnership.as_mut())
                else {
                    return;
                };
                ps.loaded = true;
                match result {
                    Ok(response) => {
                        ps.existing = if response.has_application {
                            response.application
                        } else {
                            None
                        };
                        ps.error = None;
                    }
                    Err(error) => ps.error = Some(error.message),
                }
                cx.notify();
            },
            cx,
        );
    }

    fn ss_part_social_input(&self, cx: &mut Context<Self>) -> Entity<TextInput> {
        let input = cx.new(|cx| TextInput::new(crate::i18n::tr("partnership.settings.socialLabel"), false, cx));
        cx.subscribe(&input, |this, _, _: &Edited, cx| {
            let add = this
                .server_settings
                .as_ref()
                .and_then(|s| s.partnership.as_ref())
                .is_some_and(|p| {
                    p.social.len() < 10 && p.social.last().is_some_and(|input| !input.read(cx).text().is_empty())
                });
            if add {
                let input = this.ss_part_social_input(cx);
                if let Some(p) = this.server_settings.as_mut().and_then(|s| s.partnership.as_mut()) {
                    p.social.push(input);
                }
            }
            cx.notify();
        })
        .detach();
        input
    }

    fn ss_partnership_submit(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        let access = self.resolved_guild_access(&guild);
        if !(access.owner || access.owner_bypass) {
            return;
        }
        let Some(ps) = state.partnership.as_ref().filter(|p| !p.submitting && p.step == 2) else {
            return;
        };
        let (Some(kind), Some(follower)) = (&ps.partner_type, ps.follower_count) else {
            return;
        };
        let email = ps.email.read(cx).text().trim().to_owned();
        if ps.platforms.is_empty() || email.is_empty() {
            return;
        }
        let reason = ps.reason.read(cx).text().trim().to_owned();
        let links = ps
            .social
            .iter()
            .map(|i| i.read(cx).text().to_owned())
            .filter(|v| !v.trim().is_empty())
            .take(10)
            .collect::<Vec<_>>();
        let payload = PartnershipApplyRequest {
            partner_type: type_to_enum(kind),
            platforms: ps.platforms.iter().map(|p| platform_to_enum(p)).collect(),
            follower_count: follower,
            has_jubbio_guild: true,
            guild_id: Some(guild.clone()),
            email,
            social_links: (!links.is_empty()).then_some(links),
            reason: (!reason.is_empty()).then_some(reason),
        };
        self.server_settings
            .as_mut()
            .unwrap()
            .partnership
            .as_mut()
            .unwrap()
            .submitting = true;
        self.run_in_background(
            move |api| crate::rest::partnership::apply(&api, &payload),
            move |this, result, cx| {
                let Some(ps) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.partnership.as_mut())
                else {
                    return;
                };
                ps.submitting = false;
                match result {
                    Ok(_) => ps.done = true,
                    Err(_) => {
                        ps.step = 2;
                        this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("partnership.settings.error"), "", cx);
                    }
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    // -----------------------------------------------------------------------
    // Rendering.
    // -----------------------------------------------------------------------

    pub(crate) fn ss_partnership(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.ss_partnership_ensure_loaded(cx);
        let ps = self
            .server_settings
            .as_ref()
            .and_then(|s| s.partnership.as_ref())
            .expect("partnership");
        let centered = || div().min_h(px(400.0)).flex().flex_col().items_center().justify_center();
        if !ps.loaded {
            return centered()
                .child(crate::ui::spinner("ss-part-load", 32.0, Theme::accent_primary()))
                .into_any_element();
        }
        if let Some(error) = &ps.error {
            return div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(error.clone())
                .child(
                    Button::new("ss-partnership-retry", crate::i18n::tr("common.retry")).on_click(cx.listener(
                        |this, _, _, cx| {
                            if let Some(guild) = this.server_settings.as_ref().map(|s| s.guild_id.clone()) {
                                this.ss_load_partnership(guild, cx);
                            }
                        },
                    )),
                )
                .into_any_element();
        }
        if ps.done {
            return self.ss_partnership_done();
        }
        if ps.submitting {
            return centered()
                .child(div().mb(px(16.0)).child(crate::ui::spinner("ss-part-sub", 40.0, Theme::accent_primary())))
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(Theme::text_tertiary())
                        .child(crate::i18n::tr("partnership.settings.sending")),
                )
                .into_any_element();
        }
        if ps.existing.is_some() {
            return self.ss_partnership_status(cx);
        }
        self.ss_partnership_form(_window, cx)
    }

    fn ss_partnership_done(&self) -> AnyElement {
        div()
            .min_h(px(400.0))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .text_center()
            .child(
                div()
                    .mb(px(20.0))
                    .size(px(64.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(alpha(Theme::status_success(), 0.1))
                    .border_1()
                    .border_color(alpha(Theme::status_success(), 0.2))
                    .child(icon("icons/lucide-check.svg", 32.0, Theme::status_success())),
            )
            .child(
                div()
                    .mb(px(8.0))
                    .text_size(px(20.0))
                    .font(crate::theme::inter(FontWeight::BOLD))
                    .text_color(Theme::text_primary())
                    .child(crate::i18n::tr("partnership.settings.doneTitle")),
            )
            .child(
                div()
                    .max_w(px(320.0))
                    .text_size(px(14.0))
                    .line_height(px(23.0))
                    .text_color(Theme::text_tertiary())
                    .child(crate::i18n::tr("partnership.settings.doneDesc")),
            )
            .into_any_element()
    }

    fn ss_partnership_status(&self, cx: &mut Context<Self>) -> AnyElement {
        let ps = self
            .server_settings
            .as_ref()
            .and_then(|s| s.partnership.as_ref())
            .expect("partnership");
        let app = ps.existing.as_ref().expect("existing");
        let (icon_path, color, fill, label) = match app.status {
            Status::Pending => (
                "icons/solar-clock-circle-bold-duotone.svg",
                Theme::status_warning(),
                Theme::status_warning_subtle(),
                crate::i18n::tr("partnership.settings.status.pending"),
            ),
            Status::Approved => (
                "icons/solar-check-circle-bold-duotone.svg",
                Theme::status_success(),
                Theme::status_success_subtle(),
                crate::i18n::tr("partnership.settings.status.approved"),
            ),
            _ => (
                "icons/solar-close-circle-bold-duotone.svg",
                Theme::status_error(),
                Theme::status_error_subtle(),
                crate::i18n::tr("partnership.settings.status.rejected"),
            ),
        };
        let rejected = matches!(app.status, Status::Rejected);
        let created = chrono::DateTime::parse_from_rfc3339(&app.created_at).ok().map(|d| {
            use chrono::Datelike as _;
            let d = d.with_timezone(&chrono::Local);
            crate::dates::label(crate::dates::Ymd { y: d.year(), m: d.month(), d: d.day() }, crate::dates::DateStyle::Short)
        });
        let divider = alpha(Theme::border_default(), 0.3);
        let caption = |key: &'static str| {
            div()
                .text_size(px(10.0))
                .line_height(px(14.0))
                .text_color(Theme::text_muted())
                .child(crate::i18n::tr(key).to_uppercase())
        };

        let type_info = match app.partner_type {
            PTypeApp::ContentCreator => Some(("partnership.settings.typeCreator", "icons/solar-clapperboard-play-bold-duotone.svg", gpui::rgb(0xa855f7), gpui::rgb(0xec4899))),
            PTypeApp::Community => Some(("partnership.settings.typeCommunity", "icons/solar-users-group-rounded-bold-duotone.svg", gpui::rgb(0x3b82f6), gpui::rgb(0x06b6d4))),
            PTypeApp::Corporate => Some(("partnership.settings.typeCorporate", "icons/solar-buildings-bold-duotone.svg", gpui::rgb(0xf59e0b), gpui::rgb(0x22c55e))),
            _ => None,
        };
        let mut card = div()
            .w_full()
            .rounded(px(12.0))
            .border_1()
            .border_color(divider)
            .bg(alpha(Theme::surface_raised(), 0.5))
            .overflow_hidden()
            .flex()
            .flex_col();
        if let Some((key, path, from, to)) = type_info {
            card = card.child(
                div()
                    .px(px(16.0))
                    .py(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(gradient_tile(path, 32.0, 16.0, 8.0, from, to))
                    .child(
                        div()
                            .child(caption("partnership.settings.typeTitle"))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_primary())
                                    .child(crate::i18n::tr(key)),
                            ),
                    ),
            );
        }
        if !app.platforms.is_empty() {
            let mut chips = div().flex().flex_wrap().gap(px(6.0));
            for p in &app.platforms {
                let meta = PLATFORMS.iter().find(|m| m.0 == p.as_str());
                chips = chips.child(
                    div()
                        .px(px(10.0))
                        .py(px(4.0))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .rounded_full()
                        .bg(alpha(Theme::surface_overlay(), 0.4))
                        .text_size(px(11.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_secondary())
                        .children(meta.map(|m| icon(m.3, 14.0, gpui::rgb(m.2))))
                        .child(SharedString::from(meta.map(|m| m.1).unwrap_or(p.as_str()).to_owned())),
                );
            }
            card = card.child(
                div()
                    .px(px(16.0))
                    .py(px(12.0))
                    .border_t_1()
                    .border_color(divider)
                    .child(div().mb(px(8.0)).child(caption("partnership.settings.platformTitle")))
                    .child(chips),
            );
        }
        let has_followers = app.follower_count > 0;
        let has_email = !app.email.is_empty();
        if has_followers || has_email {
            let mut row = div().flex().border_t_1().border_color(divider);
            if has_followers {
                row = row.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .px(px(16.0))
                        .py(px(12.0))
                        .child(div().mb(px(2.0)).child(caption("partnership.settings.followerLabel")))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::text_primary())
                                .child(group_digits(app.follower_count)),
                        ),
                );
            }
            if has_email {
                row = row.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .px(px(16.0))
                        .py(px(12.0))
                        .when(has_followers, |d| d.border_l_1().border_color(divider))
                        .child(div().mb(px(2.0)).child(caption("partnership.settings.emailLabel")))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(14.0))
                                .text_color(Theme::text_primary())
                                .child(SharedString::from(app.email.clone())),
                        ),
                );
            }
            card = card.child(row);
        }
        if !app.social_links.is_empty() {
            let mut links = div().flex().flex_col().gap(px(6.0));
            for (index, link) in app.social_links.iter().enumerate() {
                let target = link.clone();
                let shown = link.trim_start_matches("https://").trim_start_matches("http://").to_owned();
                links = links.child(
                    div()
                        .id(SharedString::from(format!("ss-part-link-{index}")))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .cursor_pointer()
                        .text_size(px(12.0))
                        .text_color(Theme::accent_primary_text())
                        .opacity(0.85)
                        .hover(|s| s.opacity(1.0))
                        .on_click(move |_, _, cx| {
                            if target.starts_with("https://") || target.starts_with("http://") {
                                cx.open_url(&target);
                            }
                        })
                        .child(div().flex_none().child(icon("icons/solar-link-bold-duotone.svg", 14.0, Theme::accent_primary_text())))
                        .child(div().flex_1().min_w_0().truncate().child(SharedString::from(shown))),
                );
            }
            card = card.child(
                div()
                    .px(px(16.0))
                    .py(px(12.0))
                    .border_t_1()
                    .border_color(divider)
                    .child(div().mb(px(8.0)).child(caption("partnership.settings.socialLabel")))
                    .child(links),
            );
        }
        if let Some(reason) = app.reason.as_ref().filter(|text| !text.is_empty()) {
            card = card.child(
                div()
                    .px(px(16.0))
                    .py(px(12.0))
                    .border_t_1()
                    .border_color(divider)
                    .child(div().mb(px(4.0)).child(caption("partnership.settings.reasonLabel")))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .line_height(px(19.5))
                            .text_color(Theme::text_secondary())
                            .child(SharedString::from(reason.clone())),
                    ),
            );
        }

        let mut root = div()
            .min_h(px(400.0))
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .mt(px(24.0))
                    .mb(px(32.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .text_center()
                    .child(
                        div()
                            .mb(px(16.0))
                            .size(px(64.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(fill)
                            .child(icon(icon_path, 32.0, color)),
                    )
                    .child(
                        div()
                            .mb(px(4.0))
                            .text_size(px(20.0))
                            .font(crate::theme::inter(FontWeight::BOLD))
                            .text_color(Theme::text_primary())
                            .child(crate::i18n::tr("partnership.settings.existingTitle")),
                    )
                    .child(
                        div()
                            .mt(px(8.0))
                            .px(px(12.0))
                            .py(px(6.0))
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .rounded_full()
                            .bg(fill)
                            .child(icon(icon_path, 14.0, color))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(color)
                                    .child(label),
                            ),
                    )
                    .children(created.map(|date| {
                        div().mt(px(8.0)).text_size(px(11.0)).text_color(Theme::text_muted()).child(SharedString::from(date))
                    })),
            )
            .child(card);
        if rejected {
            root = root.child(
                div()
                    .id("ss-part-reapply")
                    .mt(px(20.0))
                    .w_full()
                    .h(px(40.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(12.0))
                    .bg(alpha(Theme::surface_overlay(), 0.4))
                    .cursor_pointer()
                    .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.6)))
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(ps) = this.server_settings.as_mut().and_then(|s| s.partnership.as_mut()) {
                            ps.existing = None;
                            ps.step = 0;
                            cx.notify();
                        }
                    }))
                    .child(crate::i18n::tr("partnership.settings.reapply")),
            );
        }
        root.into_any_element()
    }

    fn ss_partnership_form(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let ps = self
            .server_settings
            .as_ref()
            .and_then(|s| s.partnership.as_ref())
            .expect("partnership");
        let step = ps.step;
        let tr = crate::i18n::tr;
        let sel_type = ps.partner_type.clone();
        let sel_platforms = ps.platforms.clone();
        let sel_follower = ps.follower_count;
        let email_text = ps.email.read(cx).text().trim().to_owned();
        let email_ok = email_text.contains('@') && email_text.split('@').nth(1).is_some_and(|d| d.contains('.'));
        let can_submit = sel_type.is_some() && !sel_platforms.is_empty() && sel_follower.is_some() && email_ok;

        // progress bar: completed text-secondary, current text-muted/50, rest surface-overlay
        let progress = div().mb(px(24.0)).flex().items_center().gap(px(6.0)).children((0..3u8).map(|index| {
            div().flex_1().child(div().h(px(6.0)).rounded_full().bg(if index < step {
                Theme::text_secondary()
            } else if index == step {
                alpha(Theme::text_muted(), 0.5)
            } else {
                Theme::surface_overlay()
            }))
        }));
        let heading = |key: &'static str, sub: &'static str, mb: f32| {
            div()
                .child(
                    div()
                        .mb(px(4.0))
                        .text_size(px(18.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(Theme::text_primary())
                        .child(tr(key)),
                )
                .child(div().mb(px(mb)).text_size(px(12.0)).text_color(Theme::text_muted()).child(tr(sub)))
        };
        let back = |cx: &mut Context<Self>| {
            div().mb(px(16.0)).flex().child(div()
                .id("ss-part-back")
                .flex()
                .items_center()
                .gap(px(4.0))
                .cursor_pointer()
                .text_size(px(12.0))
                .text_color(Theme::text_muted())
                .hover(|s| s.text_color(Theme::text_secondary()))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(ps) = this.server_settings.as_mut().and_then(|s| s.partnership.as_mut()) {
                        ps.step = ps.step.saturating_sub(1);
                        cx.notify();
                    }
                }))
                .child(icon("icons/lucide-arrow-left.svg", 14.0, Theme::text_muted()))
                .child(crate::i18n::tr("common.back")))
        };
        let label = |text: SharedString, required: bool, optional: bool| {
            div()
                .mb(px(6.0))
                .flex()
                .gap(px(4.0))
                .text_size(px(12.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_secondary())
                .child(text)
                .when(required, |d| d.child(div().text_color(Theme::status_error()).child("*")))
                .when(optional, |d| {
                    d.child(
                        div()
                            .font(crate::theme::inter(FontWeight::NORMAL))
                            .text_color(Theme::text_muted())
                            .child(format!("({})", crate::i18n::tr("common.optional"))),
                    )
                })
        };

        let body: AnyElement = match step {
            0 => {
                let mut types = div().mb(px(0.0)).flex().flex_col().gap(px(12.0));
                for (id, path, from, to) in PARTNER_TYPES {
                    let (name, desc) = match *id {
                        "content_creator" => ("partnership.settings.typeCreator", "partnership.settings.typeCreatorDesc"),
                        "community" => ("partnership.settings.typeCommunity", "partnership.settings.typeCommunityDesc"),
                        _ => ("partnership.settings.typeCorporate", "partnership.settings.typeCorporateDesc"),
                    };
                    let active = sel_type.as_deref() == Some(*id);
                    let id = *id;
                    types = types.child(
                        div()
                            .id(SharedString::from(format!("ss-part-type-{id}")))
                            .w_full()
                            .p(px(16.0))
                            .flex()
                            .items_center()
                            .gap(px(16.0))
                            .rounded(px(12.0))
                            .border_1()
                            .cursor_pointer()
                            .when(active, |d| d.border_color(Theme::border_default()).bg(alpha(Theme::surface_overlay(), 0.35)))
                            .when(!active, |d| {
                                d.border_color(alpha(Theme::border_default(), 0.5))
                                    .bg(alpha(Theme::surface_overlay(), 0.2))
                                    .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.5)).border_color(alpha(Theme::border_strong(), 0.5)))
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(ps) = this.server_settings.as_mut().and_then(|s| s.partnership.as_mut()) {
                                    ps.partner_type = Some(id.to_owned());
                                    ps.step = 1;
                                    cx.notify();
                                }
                            }))
                            .child(gradient_tile(path, 44.0, 22.0, 12.0, gpui::rgb(*from), gpui::rgb(*to)))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_size(px(14.0))
                                            .font(crate::theme::inter(FontWeight::MEDIUM))
                                            .text_color(Theme::text_primary())
                                            .child(tr(name)),
                                    )
                                    .child(div().mt(px(2.0)).text_size(px(11.0)).text_color(Theme::text_muted()).child(tr(desc))),
                            )
                            .child(div().flex_none().child(icon("icons/lucide-chevron-right.svg", 16.0, Theme::text_muted()))),
                    );
                }
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(heading("partnership.settings.typeTitle", "partnership.settings.typeSubtitle", 24.0))
                    .child(types)
                    .into_any_element()
            }
            1 => {
                let mut pills = div().mb(px(24.0)).flex().flex_wrap().gap(px(8.0));
                for (id, name, color, path) in PLATFORMS {
                    let name = &platform_label(id, name);
                    let active = sel_platforms.iter().any(|p| p == id);
                    let id = *id;
                    pills = pills.child(
                        div()
                            .id(SharedString::from(format!("ss-part-plat-{id}")))
                            .px(px(12.0))
                            .py(px(6.0))
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .rounded_full()
                            .cursor_pointer()
                            .text_size(px(12.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .when(active, |d| {
                                d.bg(alpha(Theme::surface_overlay(), 0.5))
                                    .border_1()
                                    .border_color(Theme::border_strong())
                                    .text_color(Theme::text_primary())
                            })
                            .when(!active, |d| {
                                d.bg(alpha(Theme::surface_overlay(), 0.2))
                                    .border_1()
                                    .border_color(gpui::rgba(0x00000000))
                                    .text_color(Theme::text_tertiary())
                                    .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.4)).text_color(Theme::text_secondary()))
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(ps) = this.server_settings.as_mut().and_then(|s| s.partnership.as_mut()) {
                                    if let Some(pos) = ps.platforms.iter().position(|p| p == id) {
                                        ps.platforms.remove(pos);
                                    } else {
                                        ps.platforms.push(id.to_owned());
                                    }
                                    cx.notify();
                                }
                            }))
                            .child(icon(path, 14.0, if active { gpui::rgb(*color) } else { Theme::text_tertiary() }))
                            .child(SharedString::from(name.to_owned()))
                            .when(active, |d| d.child(div().ml(px(2.0)).child(icon("icons/lucide-check.svg", 12.0, Theme::text_primary())))),
                    );
                }
                let mut grid = div().mb(px(24.0)).grid().grid_cols(2).gap(px(8.0));
                for (name, avg) in FOLLOWER_RANGES {
                    let active = sel_follower == Some(*avg);
                    let avg = *avg;
                    grid = grid.child(
                        div().min_w_0().child(
                            div()
                                .id(SharedString::from(format!("ss-part-fol-{avg}")))
                                .relative()
                                .w_full()
                                .px(px(12.0))
                                .py(px(10.0))
                                .rounded(px(8.0))
                                .border_1()
                                .cursor_pointer()
                                .text_size(px(12.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .when(active, |d| {
                                    d.border_color(Theme::border_strong())
                                        .bg(alpha(Theme::surface_overlay(), 0.6))
                                        .text_color(Theme::text_primary())
                                })
                                .when(!active, |d| {
                                    d.border_color(alpha(Theme::border_default(), 0.4))
                                        .bg(alpha(Theme::surface_overlay(), 0.2))
                                        .text_color(Theme::text_tertiary())
                                        .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.4)))
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(ps) = this.server_settings.as_mut().and_then(|s| s.partnership.as_mut()) {
                                        ps.follower_count = Some(avg);
                                        cx.notify();
                                    }
                                }))
                                .child(SharedString::from(name.to_owned()))
                                .when(active, |d| {
                                    d.child(
                                        div()
                                            .absolute()
                                            .right(px(10.0))
                                            .top(px(9.0))
                                            .size(px(16.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded_full()
                                            .bg(Theme::text_secondary())
                                            .child(icon("icons/lucide-check.svg", 10.0, Theme::surface_base())),
                                    )
                                }),
                        ),
                    );
                }
                let ready = !sel_platforms.is_empty() && sel_follower.is_some();
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(back(cx))
                    .child(heading("partnership.settings.platformTitle", "partnership.settings.platformSubtitle", 20.0))
                    .child(pills)
                    .child(
                        div()
                            .mb(px(12.0))
                            .flex()
                            .gap(px(4.0))
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .child(tr("partnership.settings.followerLabel"))
                            .child(div().text_color(Theme::status_error()).child("*")),
                    )
                    .child(grid)
                    .child(
                        div().mt_auto().child(
                            crate::ui::Btn::new("ss-part-next", tr("common.next"))
                                .disabled(!ready)
                                .disabled_reason(if sel_platforms.is_empty() {
                                    tr_reason("reasonPlatform")
                                } else {
                                    tr_reason("reasonFollower")
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(ps) = this
                                        .server_settings
                                        .as_mut()
                                        .and_then(|s| s.partnership.as_mut())
                                        .filter(|p| !p.platforms.is_empty() && p.follower_count.is_some())
                                    {
                                        ps.step = 2;
                                        cx.notify();
                                    }
                                })),
                        ),
                    )
                    .into_any_element()
            }
            _ => {
                let email_input = ps.email.clone();
                let reason_input = ps.reason.clone();
                let mut links = div().flex().flex_col().gap(px(8.0));
                let count = ps.social.len();
                for (index, input) in ps.social.iter().enumerate() {
                    links = links.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div().flex_1().min_w_0().child(
                                    Field::new(SharedString::from(format!("ss-part-social-{index}")), input)
                                        .icon("icons/solar-link-bold-duotone.svg")
                                        .box_height(40.0),
                                ),
                            )
                            .when(count > 1 && index + 1 < count, |d| {
                                d.child(
                                    div()
                                        .id(SharedString::from(format!("ss-part-social-remove-{index}")))
                                        .size(px(32.0))
                                        .flex_none()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(8.0))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(Theme::status_error_subtle()))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(ps) = this
                                                .server_settings
                                                .as_mut()
                                                .and_then(|s| s.partnership.as_mut())
                                                .filter(|p| !p.submitting && index < p.social.len() && p.social.len() > 1)
                                            {
                                                ps.social.remove(index);
                                                cx.notify();
                                            }
                                        }))
                                        .child(icon("icons/lucide-x.svg", 14.0, Theme::text_muted())),
                                )
                            }),
                    );
                }
                let _ = window;
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(back(cx))
                    .child(heading("partnership.settings.detailsTitle", "partnership.settings.detailsSubtitle", 20.0))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(16.0))
                            .child(
                                div()
                                    .child(label(tr("partnership.settings.emailLabel").into(), true, false))
                                    .child(Field::new("ss-part-email", &email_input).icon("icons/solar-letter-bold-duotone.svg").box_height(40.0))
                                    .when(!email_text.is_empty() && !email_ok, |d| {
                                        d.child(
                                            div()
                                                .mt(px(6.0))
                                                .text_size(px(11.0))
                                                .text_color(Theme::status_error())
                                                .child(crate::i18n::tr("auth.invalidEmail")),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .child(label(tr("partnership.settings.socialLabel").into(), false, false))
                                    .child(links)
                                    .child(
                                        div()
                                            .mt(px(6.0))
                                            .flex()
                                            .items_center()
                                            .gap(px(4.0))
                                            .text_size(px(10.0))
                                            .text_color(Theme::text_muted())
                                            .child(icon("icons/lucide-plus.svg", 12.0, Theme::text_muted()))
                                            .child(tr("partnership.settings.socialHint")),
                                    ),
                            )
                            .child(
                                div()
                                    .child(label(tr("partnership.settings.reasonLabel").into(), false, true))
                                    .child(Field::new("ss-part-reason", &reason_input).icon("icons/solar-pen-new-round-bold.svg").box_height(84.0)),
                            ),
                    )
                    .child(
                        div().mt(px(20.0)).child(
                            crate::ui::Btn::new("ss-part-submit", crate::i18n::tr("partnership.settings.submit"))
                                .disabled(!can_submit)
                                .disabled_reason(tr_reason("reasonEmail"))
                                .on_click(cx.listener(move |this, _, _, cx| this.ss_partnership_submit(cx))),
                        ),
                    )
                    .into_any_element()
            }
        };
        div().min_h(px(400.0)).flex().flex_col().child(progress).child(body).into_any_element()
    }
}

/// `size-N rounded-xl bg-gradient-to-br from-X to-Y` tile with a white icon.
fn gradient_tile(path: &'static str, size: f32, icon_size: f32, radius: f32, from: Rgba, to: Rgba) -> AnyElement {
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(radius))
        .bg(gpui::linear_gradient(135.0, gpui::linear_color_stop(from, 0.0), gpui::linear_color_stop(to, 1.0)))
        .child(icon(path, icon_size, gpui::white()))
        .into_any_element()
}

/// `toLocaleString()` thousands grouping of the follower count.
fn group_digits(value: i64) -> String {
    let digits = value.abs().to_string();
    let mut out = String::new();
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    if value < 0 {
        out.insert(0, '-');
    }
    out
}

/// The reason a disabled button shows on hover (`partnership.settings.<key>`).
fn tr_reason(key: &str) -> &'static str {
    crate::i18n::tr_dynamic(&format!("partnership.settings.{key}"))
}
