//! `layout/EmailVerificationBanner.tsx` and `layout/NexusPromoBanner.tsx`: the strips above the app content.
use crate::{
    home::HomeView,
    theme::{alpha, tw, Theme},
    ui::icon,
};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight};

const NEXUS_DISMISS_SECONDS: u64 = 3 * 24 * 60 * 60;

fn dismissed_path(user: i64) -> Option<std::path::PathBuf> {
    Some(crate::platform::prefs_dir()?.join(format!("nexus-promo-{user}.json")))
}

fn dismissed_at(user: i64) -> Option<u64> {
    std::fs::read_to_string(dismissed_path(user)?).ok()?.trim().parse().ok()
}

fn accent_strip(icon_path: &'static str, label: &'static str) -> gpui::Div {
    accent_message(icon_path, crate::i18n::tr(label).into())
}

fn accent_message(icon_path: &'static str, label: gpui::SharedString) -> gpui::Div {
    div()
        .relative().w_full().flex_none().px(px(16.0)).py(px(6.0))
        .flex().items_center().justify_center().gap(px(12.0))
        .bg(alpha(Theme::accent_primary(), 0.15))
        .child(icon(icon_path, 16.0, Theme::text_primary()))
        .child(div()
            .min_w_0().truncate()
            .text_size(px(13.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(alpha(Theme::accent_primary_text(), 0.9))
            .child(label))
}

pub(crate) fn banner_action(label: &'static str) -> gpui::Div {
    div()
        .flex_none().px(px(10.0)).py(px(2.0)).rounded_full()
        .bg(Theme::accent_primary())
        .text_size(px(12.0))
        .font(crate::theme::inter(FontWeight::SEMIBOLD))
        .text_color(Theme::on_accent_button())
        .child(crate::i18n::tr(label))
}

impl HomeView {
    /// Account notices stay visible when browsing a public server.
    pub(crate) fn top_banners(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        // A language preview takes precedence until reset or save. A redraw of
        // the shell must not reapply the old account preference over the draft.
        let preview = self.settings.as_ref()
            .filter(|state| state.active == crate::user_settings::Tab::LanguageTime
                && state.language_time.language != state.language_time.orig_language)
            .map(|state| state.language_time.language.as_str());
        let language = preview.or_else(|| {
            self.display_me().and_then(|me| me.settings.pointer("/appearance/language")?.as_str())
        });
        if language.is_some_and(crate::i18n::set_language) {
            cx.notify();
        }
        let Some((user, unverified)) = self.display_me().map(|me| (me.id, me.email_verified == Some(false))) else {
            return out;
        };
        #[cfg(debug_assertions)]
        if self.bench.is_some() {
            if let Ok(case) = std::env::var("JUBBIO_BENCH_ACCOUNT") {
                if let Some(card) = self.bench_direct_notice(&case, cx) {
                    out.push(gpui::deferred(card).with_priority(100).into_any_element());
                }
            }
        }
        let device_alert = self.device_alert_banner(cx);
        let showing_alert = device_alert.is_some();
        if let Some(alert) = device_alert {
            out.push(alert);
        }
        if unverified {
            let sending = self.email_verification_sending;
            out.push(
                div()
                    .w_full()
                    .flex_none()
                    .px(px(12.0))
                    .py(px(8.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(alpha(tw::amber_500(), 0.1))
                    .child(
                        div()
                            .flex()
                            .gap(px(4.0))
                            .text_size(px(12.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(tw::amber_300())
                            .child(crate::i18n::tr("app.emailNotVerified"))
                            .child({
                                let link = div()
                                    .id("email-verify-link")
                                    .underline()
                                    .child(crate::i18n::tr(if sending { "app.verifying" } else { "app.verify" }));
                                if sending {
                                    link.opacity(0.5).cursor_not_allowed().into_any_element()
                                } else {
                                    link.cursor_pointer()
                                        .hover(|s| s.text_color(tw::amber_200()))
                                        .on_click(cx.listener(|this, _, _, cx| this.send_email_verification(cx)))
                                        .into_any_element()
                                }
                            }),
                    )
                    .into_any_element(),
            );
        }
        if let Some(role_bar) = self.role_preview_bar(cx) {
            out.push(
                role_bar
                    .debug_selector(|| "role-preview-banner".into())
                    .child(
                        div()
                            .flex_none().min_h(px(28.0)).px(px(12.0)).py(px(2.0)).rounded_full()
                            .flex().items_center().gap(px(6.0))
                            .bg(Theme::accent_primary())
                            .text_size(px(12.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::on_accent_button())
                            .child(icon("icons/solar-exit-bold-duotone.svg", 16.0, Theme::on_accent_button()))
                            .child(crate::i18n::tr("roleView.exit"))
                            .id("role-preview-exit")
                            .debug_selector(|| "role-preview-exit".into())
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.9))
                            .on_click(cx.listener(|this, _, _, cx| this.close_role_preview(cx))),
                    )
                    .into_any_element(),
            );
            return out;
        }
        if self.has_discovery_guest() {
            out.push(
                div()
                    .mx(px(8.0)).mb(px(8.0)).rounded(px(8.0)).flex_none().px(px(16.0)).py(px(6.0))
                    .flex().items_center().justify_center().gap(px(12.0))
                    .bg(Theme::accent_subtle())
                    .child(icon("icons/solar-eye-bold-duotone.svg", 16.0, Theme::accent_primary_text()))
                    .child(div().min_w_0().truncate().text_size(px(13.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::accent_primary_text())
                        .child(crate::i18n::tr("discoverGuest.preview")))
                    .debug_selector(|| "guest-banner".into())
                    .children(self.discovery_join_action(cx))
                    .into_any_element(),
            );
        }
        let now = chrono::Utc::now().timestamp().max(0) as u64;
        // Give the security notice priority, even while the initial read is pending.
        if showing_alert || Self::nexus_active(self.display_stores().subscription.as_ref()) {
            return out;
        }
        let can_show = self.allow_optional_banners();
        // Between the cached shell and the first server response, retain the
        // space already painted for this account without showing a clickable ad.
        if !can_show && !self.checking_device_alerts()
            && !self.promo_dismissed.is_some_and(|(id, _)| id == user) {
            return out;
        }
        // Dismissal is local to this account. Avoid disk I/O on every frame.
        let last = match self.promo_dismissed {
            Some((owner, at)) if owner == user => at,
            _ => {
                let at = dismissed_at(user);
                self.promo_dismissed = Some((user, at));
                at
            }
        };
        if !last.is_some_and(|at| now.saturating_sub(at) < NEXUS_DISMISS_SECONDS) {
            if !can_show {
                out.push(div().w_full().h(px(self.notice_height())).flex_none().into_any_element());
                return out;
            }
            out.push(
                accent_strip("icons/solar-crown-bold.svg", "nexus.promoBanner")
                    .id("nexus-promo-banner")
                    .debug_selector(|| "nexus-promo-banner".into())
                    .min_h(px(self.notice_height()))
                    .cursor_pointer()
                    .hover(|s| s.bg(alpha(Theme::accent_primary(), 0.2)))
                    .child(banner_action("nexus.upgrade"))
                    .child(
                        div()
                            .id("nexus-promo-dismiss")
                            .absolute()
                            .right(px(8.0))
                            .p(px(4.0))
                            .cursor_pointer()
                            .child(icon("icons/lucide-x.svg", 14.0, alpha(Theme::accent_primary_text(), 0.5)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                let now = chrono::Utc::now().timestamp().max(0) as u64;
                                this.promo_dismissed = Some((user, Some(now)));
                                if let Some(path) = dismissed_path(user) {
                                    if let Some(parent) = path.parent() {
                                        let _ = std::fs::create_dir_all(parent);
                                    }
                                    let _ = std::fs::write(path, now.to_string());
                                }
                                cx.notify();
                            })),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.open_nexus_by_user(cx)))
                    .into_any_element(),
            );
        }
        out
    }

    fn send_email_verification(&mut self, cx: &mut Context<Self>) {
        if self.email_verification_sending {
            return;
        }
        self.email_verification_sending = true;
        cx.notify();
        self.run_in_background(
            |api| crate::rest::auth::send_email_verification(&api).map(|_| ()),
            |this, result, cx| {
                this.email_verification_sending = false;
                if let Err(_) = result {
                }
                cx.notify();
            },
            cx,
        );
    }
}
