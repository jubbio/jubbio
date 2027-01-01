//! A server may allow applying even when it cannot admit the applicant yet.
//! These notices are informational. The join endpoint remains authoritative.
use crate::{
    api::ApiError,
    dates::{date, time, DateStyle},
    home::HomeView,
    i18n::{rtl, tr},
    rest::guilds::JoinRequirements,
    theme::{alpha, tw, Theme},
    ui::icon,
    user_settings::Tab,
};
use gpui::{div, prelude::*, px, AnyElement, Context, Div, FontWeight};

const SHIELD: &str = "icons/solar-shield-keyhole-bold-duotone.svg";
const CHECKS: [&str; 3] = ["email", "account_age", "two_factor"];

// Chrono also accepts spaces and lowercase t/z. The web client only
// displays strict ISO timestamps with an explicit zone and seconds.
fn eligible_time(value: &str) -> Option<chrono::DateTime<chrono::FixedOffset>> {
    static ISO: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-5][0-9](?:\.[0-9]+)?(?:Z|[+-][0-9]{2}:[0-9]{2})$").unwrap()
    });
    ISO.is_match(value).then(|| chrono::DateTime::parse_from_rfc3339(value).ok()).flatten()
}

struct Item {
    icon: &'static str,
    label: &'static str,
    tint: gpui::Rgba,
    background: gpui::Rgba,
    detail: Option<String>,
    target: Option<(Tab, &'static str)>,
}

pub(super) fn header_light() -> gpui::Img {
    crate::ui::accent_light(true, false)
}

fn eligible_clock(local: &chrono::DateTime<chrono::Local>, language: &str) -> String {
    if language == "ar" {
        use chrono::Timelike;
        format!("{} {}", local.format("%-I:%M"), if local.hour() < 12 { "ص" } else { "م" })
    } else {
        time(local)
    }
}

/// The 160 × 64 decoration behind the shield in JoinRequirementsNotice.
fn shield_decoration(accent: gpui::Rgba) -> impl IntoElement {
    use gpui::{canvas, point, PathBuilder};
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let xy = |x, y| point(bounds.origin.x + px(x), bounds.origin.y + px(y));
            for (rx, ry, angle, opacity) in [(74., 18., -11_f32, 0.15), (64., 23., 15., 0.09)] {
                let (sin, cos) = angle.to_radians().sin_cos();
                let ellipse = |x: f32, y: f32| {
                    xy(80. + rx * x * cos - ry * y * sin, 32. + rx * x * sin + ry * y * cos)
                };
                let mut ring = PathBuilder::stroke(px(1.));
                let k = 0.552285;
                ring.move_to(ellipse(1., 0.));
                ring.cubic_bezier_to(ellipse(0., 1.), ellipse(1., k), ellipse(k, 1.));
                ring.cubic_bezier_to(ellipse(-1., 0.), ellipse(-k, 1.), ellipse(-1., k));
                ring.cubic_bezier_to(ellipse(0., -1.), ellipse(-1., -k), ellipse(-k, -1.));
                ring.cubic_bezier_to(ellipse(1., 0.), ellipse(k, -1.), ellipse(1., -k));
                ring.close();
                if let Ok(path) = ring.build() {
                    window.paint_path(path, alpha(accent, opacity));
                }
            }
            for (x, y, r) in [(25., 12., 7.), (137., 43., 6.)] {
                let mut star = PathBuilder::fill();
                star.move_to(xy(x, y - r));
                for end in [xy(x + r, y), xy(x, y + r), xy(x - r, y), xy(x, y - r)] {
                    star.curve_to(end, xy(x, y));
                }
                star.close();
                if let Ok(path) = star.build() {
                    window.paint_path(path, accent);
                }
            }
        },
    )
    .absolute()
    .inset_0()
}

impl Item {
    fn new(icon: &'static str, key: &'static str, tint: gpui::Rgba, background: gpui::Rgba) -> Self {
        Self {
            icon,
            label: tr(key),
            tint,
            background: alpha(background, 0.10),
            detail: None,
            target: None,
        }
    }

    fn link(mut self, tab: Tab, section: &'static str) -> Self {
        self.target = Some((tab, section));
        self
    }

    fn row(self, first: bool, standalone: bool, cx: &mut Context<HomeView>) -> AnyElement {
        let accent = Theme::accent_primary_text();
        let row = div()
            .w_full()
            .min_w_0()
            .flex()
            .when(rtl(), |row| row.flex_row_reverse().text_right())
            .items_center()
            .gap(px(if standalone { 12. } else { 10. }))
            .px(px(14.))
            .py(px(if standalone { 14. } else { 10. }))
            .when(!first, |row| row.border_t_1().border_color(Theme::border_subtle()))
            .child(
                div()
                    .size(px(if standalone { 36. } else { 28. }))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(if standalone { 12. } else { 8. }))
                    .bg(self.background)
                    .child(icon(self.icon, if standalone { 20. } else { 16. }, self.tint)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .min_h(px(28.))
                    .gap(px(4.))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(Theme::text_primary())
                            .child(self.label),
                    )
                    .children(self.detail.map(|detail| {
                        div()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(Theme::text_tertiary())
                            .child(detail)
                    })),
            );
        let Some((tab, section)) = self.target else {
            return row.into_any_element();
        };
        let chevron = if rtl() { "icons/lucide-chevron-left.svg" } else { "icons/lucide-chevron-right.svg" };
        jubbio_ui::focus::tabbable(row.id(section))
            .debug_selector(move || format!("join-open-{section}"))
            .group(section)
            .cursor_pointer()
            .hover(|row| row.bg(Theme::interactive_hover()))
            .active(|row| row.bg(Theme::interactive_active()))
            .child(div().flex_none().size(px(if standalone { 28. } else { 24. })).rounded_full()
                .flex().items_center().justify_center().bg(Theme::accent_subtle())
                .group_hover(section, |arrow| arrow.bg(Theme::accent_primary()))
                .child(icon(chevron, 16., accent)
                    .group_hover(section, |arrow| arrow.text_color(Theme::on_accent_button()))))
            .on_click(cx.listener(move |home, _, _, cx| {
                cx.stop_propagation();
                // The caller keeps its invite or form draft while settings are in front.
                if home.settings.is_some() || home.data().is_none() {
                    return;
                }
                let discovery = home.discovery_requirements_epoch();
                home.open_settings(cx);
                home.settings_select_tab(tab, cx);
                if let Some(settings) = home.settings.as_mut().filter(|s| s.active == tab) {
                    settings.jump_to_section = Some(section);
                    settings.discovery_return = discovery;
                }
            }))
            .into_any_element()
    }
}

impl JoinRequirements {
    pub(crate) fn is_error(status: u16, code: Option<&str>) -> bool {
        matches!(
            (status, code),
            (403, Some("GUILD_JOIN_REQUIREMENTS")) | (503, Some("GUILD_JOIN_CHECK_UNAVAILABLE"))
        )
    }

    pub(crate) fn from_error(error: &ApiError) -> Option<Self> {
        let code = error.code.as_deref()?;
        if !Self::is_error(error.status?, Some(code)) {
            return None;
        }
        let mut requirements = Self { code: code.to_owned(), ..Default::default() };
        if requirements.unavailable() {
            return Some(requirements);
        }
        if let Some(raw) = error.details["missing"].as_array() {
            requirements.missing = CHECKS.into_iter()
                .filter(|field| raw.iter().any(|item| item.as_str() == Some(*field)))
                .map(str::to_owned)
                .collect();
        }
        if requirements.missing.iter().any(|item| item == "account_age") {
            requirements.eligible_at = error.details["eligible_at"].as_str()
                .filter(|value| eligible_time(value).is_some()).map(str::to_owned);
        }
        Some(requirements)
    }

    fn unavailable(&self) -> bool {
        self.code == "GUILD_JOIN_CHECK_UNAVAILABLE"
    }

    // A reviewer must never see the applicant's account/security details.
    pub(crate) fn reviewer_message(&self) -> &'static str {
        tr(if self.unavailable() {
            "guildTools.joinUnavailable"
        } else {
            "guildTools.joinOther"
        })
    }

    fn items(&self) -> Vec<Item> {
        if self.code != "GUILD_JOIN_REQUIREMENTS" {
            return Vec::new();
        }
        let mut rows = Vec::new();
        let missing = |item: &str| self.missing.iter().any(|id| id == item);
        if missing("email") {
            rows.push(
                Item::new("icons/solar-letter-bold-duotone.svg", "guildTools.joinEmail", tw::sky_400(), tw::sky_500())
                    .link(Tab::Profile, "email-verification"),
            );
        }
        if missing("account_age") {
            let mut age = Item::new("icons/solar-clock-circle-bold-duotone.svg", "guildTools.joinAge", tw::amber_400(), tw::amber_500());
            age.detail = self
                .eligible_at
                .as_deref()
                .and_then(eligible_time)
                .map(|when| {
                    let local = when.with_timezone(&chrono::Local);
                    format!("{} · {}", date(&local, DateStyle::Long), eligible_clock(&local, crate::i18n::language()))
                });
            rows.push(age);
        }
        if missing("two_factor") {
            rows.push(
                Item::new(SHIELD, "guildTools.joinTwoFactor", tw::violet_400(), tw::violet_500())
                    .link(Tab::Privacy, "two-factor"),
            );
        }
        rows
    }

    pub(super) fn standalone_header(&self) -> Div {
        let accent = Theme::accent_primary_text();
        let primary = Theme::accent_primary();
        div().flex().flex_col().items_center().gap(px(12.))
            .child(div().w(px(160.)).h(px(64.)).relative().flex().items_center().justify_center()
                .child(shield_decoration(accent))
                .child(div().absolute().top(px(52.)).left(px(33.)).size(px(4.)).rounded_full().bg(alpha(accent, 0.55)))
                .child(div().absolute().top(px(5.5)).left(px(122.5)).size(px(5.)).rounded_full().bg(alpha(accent, 0.8)))
                .child(div().size(px(64.)).flex().items_center().justify_center().rounded(px(22.))
                    .border_1().border_color(alpha(primary, 0.2)).bg(Theme::surface_raised())
                    .child(div().size_full().rounded(px(21.)).flex().items_center().justify_center()
                        .bg(gpui::linear_gradient(180.,
                            gpui::linear_color_stop(alpha(primary, 0.15), 0.),
                            gpui::linear_color_stop(alpha(primary, 0.05), 1.)))
                        .child(icon(SHIELD, 40., accent)))))
            .child(div().text_center().text_size(px(20.)).line_height(px(28.))
                .font_weight(FontWeight::SEMIBOLD).text_color(Theme::text_primary())
                .child(tr("guildTools.joinTitle")))
    }

    pub(super) fn checklist(&self, standalone: bool, cx: &mut Context<HomeView>) -> Div {
        // A failed check carries no verified personal details. Keep the
        // recovery message separate from individual, actionable checks.
        if self.code != "GUILD_JOIN_REQUIREMENTS" && !self.unavailable() {
            return div().hidden();
        }
        let items = self.items();
        let status = items.is_empty().then(|| {
            div().debug_selector(|| "join-check-status".into())
                .text_size(px(14.)).line_height(px(23.)).text_color(Theme::text_tertiary())
                .when(!standalone, |row| row.px(px(14.)).py(px(12.)))
                .child(tr(if self.unavailable() { "guildTools.joinUnavailable" } else { "guildTools.joinSelf" }))
        });
        if standalone && status.is_some() {
            return div().debug_selector(|| "guild-join-requirements".into())
                .w_full().min_w_0().flex_none().text_center()
                .children(status);
        }
        div()
            .debug_selector(|| "guild-join-requirements".into())
            .w_full()
            .min_w_0()
            .flex_none()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(12.))
            .border_1()
            .border_color(Theme::border_subtle())
            .bg(Theme::surface_base())
            .text_left()
            .when(rtl(), |card| card.text_right())
            .text_size(px(if standalone { 14. } else { 13. }))
            .line_height(px(20.))
            .when(!standalone, |card| card.child(
                div().flex().items_center().gap(px(8.))
                    .when(rtl(), |header| header.flex_row_reverse())
                    .px(px(14.)).py(px(12.))
                    .border_b_1().border_color(Theme::border_subtle())
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(Theme::text_primary())
                    .child(icon(SHIELD, 20., Theme::accent_primary_text()))
                    .child(tr("guildTools.joinTitle")),
            ))
            .children(status)
            .children(
                items
                    .into_iter()
                    .enumerate()
                    .map(|(i, row)| row.row(i == 0, standalone, cx)),
            )
    }

    pub(crate) fn panel(&self, cx: &mut Context<HomeView>) -> Div {
        self.checklist(false, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rest::{
        guilds::{ApplyToGuildResponse, JoinGuildResponse},
        invites::JoinGuildByInviteCodeResponse,
    };
    use serde_json::json;

    #[test]
    fn eligible_clock_keeps_arabic_meridiem_and_local_time() {
        use chrono::TimeZone;
        let at = |hour| chrono::Local.with_ymd_and_hms(2031, 4, 15, hour, 3, 0).unwrap();
        assert_eq!(eligible_clock(&at(0), "ar"), "12:03 ص");
        assert_eq!(eligible_clock(&at(12), "ar"), "12:03 م");
        assert_eq!(eligible_clock(&at(18), "ar"), "6:03 م");
        assert_eq!(eligible_clock(&at(18), "tr"), "18:03");
    }

    #[test]
    fn missing_items_are_localized_once_and_private_to_the_applicant() {
        let mut error = ApiError::local("");
        error.status = Some(403);
        error.code = Some("GUILD_JOIN_REQUIREMENTS".into());
        error.details = json!({
            "missing": ["two_factor", "email", "account_age", "email"],
            "eligible_at": "2031-04-15T23:30:00Z"
        });
        let notice = JoinRequirements::from_error(&error).unwrap();
        let at = chrono::DateTime::parse_from_rfc3339("2031-04-15T23:30:00Z").unwrap();
        let local = at.with_timezone(&chrono::Local);
        let items = notice.items();
        assert_eq!(
            items.iter().map(|r| r.label).collect::<Vec<_>>(),
            [
                tr("guildTools.joinEmail"),
                tr("guildTools.joinAge"),
                tr("guildTools.joinTwoFactor")
            ]
        );
        assert_eq!(
            items[1].detail,
            Some(format!("{} · {}", date(&local, DateStyle::Long), eligible_clock(&local, crate::i18n::language())))
        );
        assert!(items[0].detail.is_none() && items[2].detail.is_none());
        assert_eq!(notice.reviewer_message(), tr("guildTools.joinOther"));
        error.details = json!({"missing":["account_age"],"eligible_at":"bad date"});
        let age = JoinRequirements::from_error(&error).unwrap().items();
        assert_eq!(age[0].label, tr("guildTools.joinAge"));
        assert!(age[0].detail.is_none());
        error.details = json!({});
        assert!(JoinRequirements::from_error(&error).unwrap().items().is_empty());
    }

    #[test]
    fn only_actionable_conditions_link_to_settings() {
        let notice = JoinRequirements {
            code: "GUILD_JOIN_REQUIREMENTS".into(),
            missing: vec!["email".into(), "account_age".into(), "two_factor".into()],
            ..Default::default()
        };
        let rows = notice.items();
        assert!(matches!(rows[0].target, Some((Tab::Profile, "email-verification"))));
        assert!(rows[1].target.is_none());
        assert!(matches!(rows[2].target, Some((Tab::Privacy, "two-factor"))));
        assert!(JoinRequirements { code: "UNKNOWN".into(), ..notice }.items().is_empty());
    }

    #[test]
    fn malformed_fields_do_not_hide_known_checks_or_create_a_deadline() {
        let mut error = ApiError::local("");
        error.status = Some(403);
        error.code = Some("GUILD_JOIN_REQUIREMENTS".into());
        for invalid in [json!(5), json!("2031-04-15 23:30:00Z"), json!("2031-04-15T23:30:00z")] {
            error.details = json!({
                "missing": ["account_age", null, false, "future_check", "email", "email"],
                "eligible_at": invalid
            });
            let notice = JoinRequirements::from_error(&error).unwrap();
            assert_eq!(notice.missing, ["email", "account_age"]);
            assert!(notice.eligible_at.is_none());
            assert!(notice.items()[1].detail.is_none());
        }
        assert!(eligible_time("2031-04-15T23:30:00.123+03:00").is_some());
        error.details = json!({"missing":["email"], "eligible_at":"2031-04-15T23:30:00Z"});
        assert!(JoinRequirements::from_error(&error).unwrap().eligible_at.is_none());
    }

    #[test]
    fn unavailable_is_retryable_and_distinct_from_ordinary_access_errors() {
        let mut error = ApiError::local("");
        error.status = Some(403);
        error.code = Some("DISCOVERY_GUILD_BANNED".into());
        assert!(JoinRequirements::from_error(&error).is_none());
        error.code = Some("GUILD_JOIN_CHECK_UNAVAILABLE".into());
        assert!(JoinRequirements::from_error(&error).is_none());
        error.status = Some(503);
        error.details = json!({"missing":["email", "account_age"], "eligible_at":"2031-04-15T23:30:00Z"});
        let notice = JoinRequirements::from_error(&error).unwrap();
        assert!(notice.items().is_empty() && notice.missing.is_empty() && notice.eligible_at.is_none());
        assert_eq!(notice.reviewer_message(), tr("guildTools.joinUnavailable"));
    }

    #[test]
    fn application_and_pending_replies_preserve_advisory_conditions() {
        let reply = json!({
            "application_required":true, "application_pending":true,
            "join_requirements":{"code":"GUILD_JOIN_REQUIREMENTS","missing":["email"]}
        });
        let invite: JoinGuildByInviteCodeResponse = serde_json::from_value(reply.clone()).unwrap();
        let join: JoinGuildResponse = serde_json::from_value(reply.clone()).unwrap();
        let sent: ApplyToGuildResponse = serde_json::from_value(reply).unwrap();
        assert_eq!(invite.application_pending, Some(true));
        for notice in [invite.join_requirements, join.join_requirements, sent.join_requirements] {
            assert_eq!(notice.unwrap().items()[0].label, tr("guildTools.joinEmail"));
        }
        let legacy: JoinGuildResponse = serde_json::from_value(json!({"application_required":true})).unwrap();
        assert!(legacy.join_requirements.is_none());
    }
}
