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

impl HomeView {
    /// `EmailVerificationBanner` first, then `NexusPromoBanner`.
    pub(crate) fn top_banners(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        // the language saved on the account (login, another device) drives the running UI
        if let Some(saved) = self.display_me().and_then(|me| me.settings.pointer("/appearance/language")?.as_str()) {
            if crate::i18n::set_language(saved) {
                cx.notify();
            }
        }
        let Some((user, unverified)) = self.display_me().map(|me| (me.id, me.email_verified == Some(false))) else {
            return out;
        };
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
        let now = chrono::Utc::now().timestamp().max(0) as u64;
        if Self::nexus_active(self.display_stores().subscription.as_ref()) {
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
            out.push(
                div()
                    .id("nexus-promo-banner")
                    .relative()
                    .w_full()
                    .flex_none()
                    .px(px(16.0))
                    .py(px(6.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(12.0))
                    .bg(alpha(Theme::accent_primary(), 0.15))
                    .cursor_pointer()
                    .hover(|s| s.bg(alpha(Theme::accent_primary(), 0.2)))
                    .child(icon("icons/solar-crown-bold.svg", 16.0, Theme::text_primary()))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(alpha(Theme::accent_primary_text(), 0.9))
                            .child(crate::i18n::tr("nexus.promoBanner")),
                    )
                    .child(
                        div()
                            .flex_none()
                            .px(px(10.0))
                            .py(px(2.0))
                            .rounded_full()
                            .bg(Theme::accent_primary())
                            .text_size(px(12.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::on_accent_button())
                            .child(crate::i18n::tr("nexus.upgrade")),
                    )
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
