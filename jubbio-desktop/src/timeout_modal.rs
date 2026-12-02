//! `TimeoutModal.tsx`: the dialog of the "you are timed out" banner (remaining time, end, reason, restrictions).
use crate::{
    home::HomeView,
    theme::{alpha, tw, Theme},
    ui::{icon, Dialog},
};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};

/// Compact time format of the banner: `1g 2s`, `5dk 3sn`.
pub(crate) fn compact_time(remaining: u64) -> String {
    let tr = crate::i18n::tr;
    let (days, hours, minutes, seconds) = (remaining / 86400, remaining / 3600, remaining / 60, remaining);
    if days > 0 {
        let h = hours - days * 24;
        if h > 0 { format!("{days}{} {h}{}", tr("time.daysShort"), tr("time.hoursShort")) } else { format!("{days}{}", tr("time.daysShort")) }
    } else if hours > 0 {
        let m = minutes - hours * 60;
        if m > 0 { format!("{hours}{} {m}{}", tr("time.hoursShort"), tr("time.minutesShort")) } else { format!("{hours}{}", tr("time.hoursShort")) }
    } else if minutes > 0 {
        format!("{minutes}{} {}{}", tr("time.minutesShort"), seconds - minutes * 60, tr("time.secondsShort"))
    } else {
        format!("{seconds}{}", tr("time.secondsShort"))
    }
}

impl HomeView {
    pub(crate) fn active_guild_timeout(&self, guild: &str) -> Option<&crate::gw_stores::MemberTimeout> {
        self.stores.member_timeouts.get(guild).filter(|timeout| timeout.until > chrono::Utc::now().timestamp().max(0) as u64)
    }

    pub(crate) fn guard_guild_timeout(&mut self, guild: Option<&str>, cx: &mut Context<Self>) -> bool {
        if let Some(guild) = guild.filter(|guild| self.active_guild_timeout(guild).is_some()) {
            self.open_timeout_modal(guild.to_owned(), cx);
            return false;
        }
        true
    }
    /// Opens a server's timeout dialog and ticks it once a second.
    pub(crate) fn open_timeout_modal(&mut self, guild: String, cx: &mut Context<Self>) {
        let already_open = self.timeout_modal.replace(guild).is_some();
        cx.notify();
        if already_open { return; }
        self.timeout_modal_timer = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(std::time::Duration::from_secs(1)).await;
            let alive = this
                .update(cx, |this, cx| {
                    let open = this.timeout_modal.is_some();
                    if open {
                        cx.notify();
                    }
                    open
                })
                .unwrap_or(false);
            if !alive {
                break;
            }
        }));
    }

    pub(crate) fn close_timeout_modal(&mut self, cx: &mut Context<Self>) -> bool {
        let was = self.timeout_modal.take().is_some();
        self.timeout_modal_timer = None;
        if was {
            cx.notify();
        }
        was
    }

    pub(crate) fn timeout_modal_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        use chrono::TimeZone as _;
        let guild = self.timeout_modal.as_deref()?;
        let Some(timeout) = self.active_guild_timeout(guild) else {
            self.timeout_modal = None;
            self.timeout_modal_timer = None;
            return None;
        };
        let (until, reason) = (timeout.until, timeout.reason.clone());
        let tr = crate::i18n::tr;
        // the backend may send seconds or milliseconds
        let until_ms = if until > 9_999_999_999 { until } else { until * 1000 };
        let remaining = (until_ms as i64 - chrono::Utc::now().timestamp_millis()).max(0) as u64 / 1000;
        let ends = chrono::Local
            .timestamp_millis_opt(until_ms as i64)
            .single()
            .map(|d| crate::dates::date_time(&d, crate::dates::DateStyle::DayMonth))
            .unwrap_or_default();
        let stat = |label: SharedString, value: String, fill: gpui::Rgba, ink: gpui::Rgba| {
            div()
                .flex_1()
                .py(px(12.0))
                .flex()
                .flex_col()
                .items_center()
                .rounded(px(14.0))
                .bg(fill)
                .child(div().mb(px(2.0)).text_size(px(11.0)).text_color(Theme::text_tertiary()).child(label))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(ink)
                        .child(SharedString::from(value)),
                )
        };
        let mut body = div()
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .size(px(40.0))
                            .flex_none()
                            .rounded(px(14.0))
                            .bg(alpha(tw::red_500(), 0.15))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon("icons/lucide-clock-tooltip.svg", 20.0, tw::red_400())),
                    )
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(tr("timeout.modalTitle")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(stat(tr("timeout.remaining").into(), compact_time(remaining), alpha(tw::red_500(), 0.1), tw::red_400()))
                    .child(stat(tr("timeout.endsAt").into(), ends, alpha(Theme::surface_inset(), 0.5), Theme::text_primary())),
            );
        if let Some(reason) = reason.filter(|r| !r.is_empty()) {
            body = body.child(
                div()
                    .child(div().mb(px(2.0)).text_size(px(11.0)).text_color(Theme::text_tertiary()).child(tr("timeout.reason")))
                    .child(div().text_size(px(14.0)).text_color(Theme::text_secondary()).child(SharedString::from(reason))),
            );
        }
        body = body.child(
            div()
                .flex()
                .items_start()
                .gap(px(8.0))
                .child(div().mt(px(2.0)).flex_none().child(icon("icons/solar-danger-circle-bold.svg", 16.0, Theme::text_tertiary())))
                .child(
                    div().text_size(px(12.0)).line_height(px(20.0)).text_color(Theme::text_tertiary()).child(tr(
                        "timeout.restrictions",
                    )),
                ),
        );
        let close = cx.entity();
        Some(
            Dialog::new("timeout-modal")
                .priority(240)
                .max_width(384.0)
                .show_close(false)
                .on_dismiss(move |_, cx| {
                    close.update(cx, |this, cx| {
                        this.close_timeout_modal(cx);
                    })
                })
                .child(body)
                .into_any_element(),
        )
    }
}
