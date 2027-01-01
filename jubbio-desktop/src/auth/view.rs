//! The auth screens: AuthLayout (doodles, glows, card) with the login, register and forgot-password
//! content. Mirrors `auth_layout.slint`, `login_view.slint`, `register_view.slint`, `recovery_view.slint`.
use super::{Field as Which, Step};
use crate::home::HomeView;
use crate::theme::{alpha, tw, Theme};
use crate::ui::{icon, spinner, Btn, BtnKind, Field, Link};
use gpui::{
    div, img, linear_color_stop, linear_gradient, prelude::*, px, svg, AnyElement, BoxShadow, Context,
    FontWeight, MouseButton, SharedString, Transformation, Window,
};

const DOODLE_ICONS: [&str; 32] = [
    "icons/lucide-message-circle.svg",
    "icons/lucide-heart.svg",
    "icons/lucide-star.svg",
    "icons/lucide-smile.svg",
    "icons/lucide-music.svg",
    "icons/lucide-camera.svg",
    "icons/lucide-gamepad-2.svg",
    "icons/lucide-headphones.svg",
    "icons/lucide-mic.svg",
    "icons/lucide-send.svg",
    "icons/lucide-thumbs-up.svg",
    "icons/lucide-zap.svg",
    "icons/lucide-coffee.svg",
    "icons/lucide-gift.svg",
    "icons/lucide-sparkles.svg",
    "icons/lucide-party-popper.svg",
    "icons/lucide-users.svg",
    "icons/lucide-video.svg",
    "icons/lucide-phone.svg",
    "icons/lucide-globe.svg",
    "icons/lucide-hash.svg",
    "icons/lucide-at-sign.svg",
    "icons/lucide-bookmark.svg",
    "icons/lucide-bell.svg",
    "icons/lucide-settings.svg",
    "icons/lucide-image.svg",
    "icons/lucide-film.svg",
    "icons/lucide-palette.svg",
    "icons/lucide-trophy.svg",
    "icons/lucide-crown.svg",
    "icons/lucide-gem.svg",
    "icons/lucide-rocket.svg",
];

fn s(text: &str) -> SharedString {
    SharedString::from(text.to_owned())
}

/// A radial glow (`@radial-gradient(circle, c 0%, transparent 70%)`) as stacked discs.
fn glow(center_x: f32, center_y: f32, radius: f32, color: gpui::Rgba) -> impl IntoElement {
    const STEPS: usize = 18;
    let reach = radius * 0.7;
    let mut layer = div().absolute().top_0().left_0().size_full();
    for step in 0..STEPS {
        let t = step as f32 / STEPS as f32;
        let r = reach * (1.0 - t);
        // Each disc adds a slice of the linear falloff 1 → 0.
        layer = layer.child(
            div()
                .absolute()
                .left(px(center_x - r))
                .top(px(center_y - r))
                .size(px(r * 2.0))
                .rounded_full()
                .bg(alpha(color, 1.0 / STEPS as f32 * 1.6)),
        );
    }
    layer
}


fn auth_header(title: &str, description: &str) -> impl IntoElement {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .w_full()
                .text_center()
                .text_size(px(30.0))
                .line_height(px(36.0))
                .font(crate::theme::inter(FontWeight::BOLD))
                .text_color(Theme::text_primary())
                .child(s(title)),
        )
        .child(
            div()
                .w_full()
                .text_center()
                .text_size(px(16.0))
                .text_color(Theme::muted_foreground())
                .child(s(description)),
        )
}

fn or_divider() -> impl IntoElement {
    div()
        .relative()
        .w_full()
        .h(px(16.0))
        .flex_none()
        .child(
            div()
                .absolute()
                .top(px(7.5))
                .left_0()
                .w_full()
                .h(px(1.0))
                .bg(Theme::border_strong()),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w_full()
                .flex()
                .justify_center()
                .child(
                    div()
                        .w(px(40.0))
                        .h(px(16.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(Theme::surface_raised())
                        .text_size(px(12.0))
                        .text_color(Theme::muted_foreground())
                        .child(s(crate::i18n::tr("auth.google.orDivider"))),
                ),
        )
}

fn form_error(message: &str) -> AnyElement {
    div()
        .w_full()
        .text_size(px(14.0))
        .text_color(Theme::destructive())
        .child(s(message))
        .into_any_element()
}

fn pw_rule(ok: bool, label: &str) -> impl IntoElement {
    let color = if ok { tw::emerald_500() } else { Theme::muted_foreground() };
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(icon(
            if ok {
                "icons/solar-check-circle-bold-duotone.svg"
            } else {
                "icons/lucide-x.svg"
            },
            16.0,
            color,
        ))
        .child(div().text_size(px(12.0)).text_color(color).child(s(label)))
}

/// The password requirements card shown under the password field while it is focused.
pub(crate) fn password_rules(password: &str) -> AnyElement {
    let checks = crate::rules::password_checks(password);
    div()
        .relative()
        .w_full()
        .h(px(0.0))
        .child(gpui::deferred(
            div()
                .absolute()
                .top(px(6.0))
                .left_0()
                .w_full()
                .p(px(16.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(Theme::surface_overlay())
                .shadow_lg()
                .child(
                    div()
                        .text_size(px(14.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(Theme::text_primary())
                        .child(s(crate::i18n::tr("auth.passwordStrength.title"))),
                )
                .child(pw_rule(checks[0], crate::i18n::tr("auth.passwordStrength.minLength")))
                .child(pw_rule(checks[1], crate::i18n::tr("auth.passwordStrength.hasLetter")))
                .child(pw_rule(checks[2], crate::i18n::tr("auth.passwordStrength.hasNumber")))
                .child(pw_rule(checks[3], crate::i18n::tr("auth.passwordStrength.hasSpecialChar"))),
        ).with_priority(15))
        .into_any_element()
}

impl HomeView {
    pub fn login_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.auth_sync(window, cx);
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));

        let card_w = 896.0_f32.min(vw - 32.0);
        let login = matches!(self.auth.step, Step::Form | Step::Accounts);
        let form_padding = if login { 32.0 } else { 40.0 };
        let form_w = (card_w * 0.55 - 2.0 * form_padding - 2.0).min(if login { 384.0 } else { 440.0 });
        let card_h = if self.auth.step == Step::Register {
            562.0_f32.max((vh * 0.8).min(vh - 32.0))
        } else {
            562.0_f32.min(vh - 32.0)
        };

        let content = match self.auth.step {
            Step::Accounts => self.saved_accounts_view(cx),
            Step::Form => self.login_form_view(window, cx),
            Step::Register => self.register_view(window, cx),
            Step::ForgotPassword => self.forgot_view(window, cx),
        };

        // Static decoration lives in its own view, repainted only when the window size changes
        // (moving the window or typing does not rebuild its ~700 icons).
        let size = (vw, vh);
        self.auth.backdrop.update(cx, |backdrop, cx| {
            if backdrop.size != size {
                backdrop.size = size;
                cx.notify();
            }
        });
        let backdrop = div().absolute().top_0().left_0().size_full().overflow_hidden().child(
            gpui::AnyView::from(self.auth.backdrop.clone()).cached(gpui::StyleRefinement::default().size_full()),
        );

        let branding = div()
            .relative()
            .w(px(card_w * 0.45))
            .h_full()
            .flex_none()
            .p(px(24.0))
            .flex()
            .flex_col()
            .justify_between()
            .overflow_hidden()
            .bg(linear_gradient(
                135.0,
                linear_color_stop(alpha(tw::lime_500(), 0.10), 0.0),
                linear_color_stop(alpha(Theme::surface_base(), 0.5), 1.0),
            ))
            .child(img("icons/jubbio-logo.svg").w(px(32.0)).h(px(32.0)).flex_none())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .text_size(px(30.0))
                            .line_height(px(36.0))
                            .font(crate::theme::inter(FontWeight::BOLD))
                            .text_color(Theme::text_primary())
                            .child(s(crate::i18n::tr("footer.tagline"))),
                    )
                    .child(
                        div()
                            .text_size(px(15.0))
                            .text_color(Theme::text_secondary())
                            .child(s(crate::i18n::tr("download.descriptionDesktop"))),
                    ),
            );

        let side = if login {
            self.qr_login_view(card_w * 0.45, cx)
        } else {
            branding.into_any_element()
        };
        let form = div()
            .id("auth-form-scroll")
            .flex_1()
            .h_full()
            .overflow_y_scroll()
            .child(
                div()
                    .w_full()
                    .flex()
                    .justify_center()
                    .when(login, |form| form.min_h(px(card_h - 2.0)).items_center())
                    .p(px(form_padding))
                    .child(div().w(px(form_w)).flex().flex_col().gap(px(24.0)).child(content)),
            );

        let card = div()
            .w(px(card_w))
            .h(px(card_h))
            .flex_none()
            .flex()
            .overflow_hidden()
            .rounded(px(16.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_raised(), 0.8))
            .shadow(vec![BoxShadow {
                color: alpha(tw::black(), 0.2).into(),
                offset: gpui::point(px(0.0), px(25.0)),
                blur_radius: px(50.0),
                spread_radius: px(0.0),
            }])
            .when(login && crate::i18n::rtl(), |card| card.flex_row_reverse())
            .child(side)
            .child(form);

        div()
            .size_full()
            .pt(px(32.0))
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .font(crate::theme::inter(gpui::FontWeight::NORMAL))
            .bg(Theme::surface_base())
            .text_color(Theme::text_primary())
            .child(backdrop)
            .child(card)
            .children(self.auth_dialogs(window, cx))
            .child(self.auth_toasts(cx))
            .into_any_element()
    }

    fn google_button(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let pending = self.auth.google_attempt.is_some();
        let label = if pending {
            crate::i18n::tr("auth.google.cancelSignIn")
        } else {
            crate::i18n::tr("auth.google.continueWith")
        };
        Btn::new("google-btn", label)
            .kind(BtnKind::Google)
            .muted(pending)
            .disabled(self.auth.busy && !pending)
            .disabled_reason(crate::i18n::tr("auth.pleaseWait"))
            .on_click(cx.listener(|this, _, _, cx| this.google_start_or_cancel(cx)))
            .into_any_element()
    }

    // ---------------------------------------------------------------- login: form -------------

    fn login_form_view(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let errors = self.auth.login_errors(cx);
        let google = self.google_button(cx);
        let header = div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .when(self.auth.add_account_from.is_some() || !self.auth.accounts.is_empty(), |header| {
                header.child(
                    div().flex().child(
                        crate::ui::Button::new("login-back-to-accounts", crate::i18n::tr("common.back"))
                            .variant(crate::ui::ButtonVariant::Ghost)
                            .size(crate::ui::ButtonSize::Sm)
                            .icon("icons/lucide-arrow-left.svg")
                            .disabled(self.auth.busy)
                            .on_click(cx.listener(|this, _, window, cx| this.login_form_back(window, cx))),
                    ),
                )
            })
            .child(auth_header(crate::i18n::tr("auth.login"), crate::i18n::tr("auth.loginDescription")));
        let forgot = Link::new("forgot", crate::i18n::tr("auth.forgotPasswordLink")).on_click(cx.listener(
            |this, _, _, cx| {
                if this.auth.busy {
                    return;
                }
                this.auth.qr.clear(cx);
                this.auth.cancel_google();
                this.auth.f_submitted = false;
                this.auth.step = Step::ForgotPassword;
                this.auth.focus_next = Some(Which::FEmail);
                cx.notify();
            },
        ));
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(header)
            .child(google)
            .child(or_divider())
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(
                        Field::new("l-email", &self.auth.l_email)
                            .label(crate::i18n::tr("auth.email"))
                            .required()
                            .icon("icons/solar-letter-bold-duotone.svg")
                            .error(self.auth.l_email_error.clone()),
                    )
                    .child(
                        Field::new("l-password", &self.auth.l_password)
                            .label(crate::i18n::tr("auth.password"))
                            .required()
                            .label_right(forgot)
                            .icon("icons/solar-lock-password-bold-duotone.svg")
                            .password(),
                    )
                    .children((!self.auth_form_error().is_empty()).then(|| form_error(&self.auth_form_error())))
                    .child(
                        Btn::new("login-submit", crate::i18n::tr("auth.login"))
                            .disabled(self.auth.busy || !errors.is_empty())
                            .disabled_reason(crate::i18n::tr("auth.loginFormErrorDesc"))
                            .loading(self.auth.busy && !self.auth.qr.completing)
                            .errors(
                                crate::i18n::tr("auth.completeForm"),
                                crate::i18n::tr("auth.loginFormErrorDesc"),
                                errors.iter().map(|e| s(e)).collect(),
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.login_submit(cx))),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(4.0))
                    .text_size(px(14.0))
                    .child(s(crate::i18n::tr("auth.noAccount")))
                    .child(Link::new("go-register", crate::i18n::tr("auth.register")).on_click(cx.listener(
                        |this, _, _, cx| {
                            if this.auth.busy {
                                return;
                            }
                            this.auth.qr.clear(cx);
                            this.auth.cancel_google();
                            this.auth.step = Step::Register;
                            cx.notify();
                        },
                    ))),
            )
            .into_any_element()
    }

    fn auth_form_error(&self) -> String {
        String::new()
    }

    // ---------------------------------------------------------------- login: saved accounts ---

    fn saved_accounts_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let accounts = self.auth.accounts.clone();
        let busy = self.auth.busy;
        let relogin_empty = self.auth.relogin.read(cx).text().is_empty();
        let mut rows = div()
            .w_full()
            .flex()
            .flex_col()
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_inset(), 0.3))
            .overflow_hidden();

        // The password field belongs to one expired account at a time (the shared `relogin` input): the one the
        // user clicked, else the first expired account, so an expired row is never left without a way in.
        let relogin_for = self.auth.relogin_account.or_else(|| {
            accounts.iter().find(|account| self.auth.is_expired(account)).map(|account| account.user_id)
        });
        for (index, account) in accounts.iter().enumerate() {
            let user = account.user_id;
            let expired = self.auth.is_expired(account);
            let open = expired && relogin_for == Some(user);
            let row_busy = self.auth.busy_account == Some(user);
            let name = account.title();
            let face = self.avatar(account.avatar_url.as_deref(), &name, 44.0, 14.0, cx);
            let background = if expired {
                alpha(tw::amber_500(), 0.05)
            } else if row_busy {
                alpha(Theme::surface_overlay(), 0.4)
            } else {
                gpui::Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }
            };
            if index > 0 {
                rows = rows.child(div().h(px(1.0)).w_full().bg(alpha(Theme::surface_inset(), 0.5)));
            }
            rows = rows.child(
                div()
                    .id(("account-row", user as u64))
                    .w_full()
                    .h(px(if expired { 84.0 } else { 72.0 }))
                    .flex_none()
                    .px(px(16.0))
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .bg(background)
                    .when(!busy, |r| {
                        r.cursor_pointer().hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.6)))
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if expired {
                            // Reveal the re-login field for THIS account only.
                            this.begin_relogin(user, window, cx);
                        } else {
                            this.pick_account(user, cx);
                        }
                    }))
                    .child(
                        div()
                            .size(px(48.0))
                            .flex_none()
                            .rounded_full()
                            .bg(Theme::border_default())
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(face),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .justify_center()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(15.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_primary())
                                    .child(s(&name)),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(13.0))
                                    .text_color(Theme::text_tertiary())
                                    .child(s(&format!("@{}", account.username))),
                            )
                            .when(expired, |c| {
                                c.child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(tw::amber_500())
                                        .child(s(crate::i18n::tr("auth.sessionExpired"))),
                                )
                            }),
                    )
                    // remove is offered on every row, expired ones included (a single expired account too)
                    .when(!row_busy, |r| {
                        r.child(
                            div()
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .id(("account-remove", user as u64))
                                        .size(px(28.0))
                                        .rounded(px(6.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(alpha(tw::red_500(), 0.1)))
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.remove_account(user, cx);
                                        }))
                                        .child(icon(
                                            "icons/solar-trash-bin-trash-bold.svg",
                                            16.0,
                                            Theme::text_tertiary(),
                                        )),
                                )
                                .when(!open, |actions| {
                                    actions.child(icon("icons/lucide-arrow-right.svg", 16.0, Theme::text_tertiary()))
                                }),
                        )
                    })
                    .when(row_busy, |r| r.child(spinner(format!("account-spin-{user}"), 20.0, Theme::text_tertiary()))),
            );
            // the single shared `relogin` input is never mounted under two rows at once
            if open {
                rows = rows.child(
                    div()
                        .w_full()
                        .px(px(16.0))
                        .pt(px(12.0))
                        .pb(px(14.0))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(Field::new(("relogin-field", user as u64), &self.auth.relogin).icon("icons/solar-lock-password-bold-duotone.svg").password())
                        .child(
                            Btn::new(SharedString::from(format!("relogin-submit-{user}")), crate::i18n::tr("auth.login"))
                                .disabled(busy || relogin_empty)
                                .disabled_reason(crate::i18n::tr("auth.passwordRequired"))
                                .loading(busy && !self.auth.qr.completing)
                                .on_click(cx.listener(move |this, _, _, cx| this.relogin_submit(user, cx))),
                        ),
                );
            }
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(auth_header(crate::i18n::tr("auth.login"), crate::i18n::tr("auth.savedAccountsDesc")))
            .child(rows)
            .child(
                div()
                    .w_full()
                    .mt(px(-4.0))
                    .pt(px(16.0))
                    .border_t_1()
                    .border_color(alpha(Theme::surface_inset(), 0.5))
                    .child(
                        Btn::new("other-account", crate::i18n::tr("auth.loginWithDifferentAccount"))
                            .kind(BtnKind::Secondary)
                            .disabled(busy)
                            .disabled_reason(crate::i18n::tr("auth.pleaseWait"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.auth.open_login_form();
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    // ---------------------------------------------------------------- register ----------------

    fn register_view(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if let Some(code) = self.auth.hosted.clone() {
            return div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(24.0))
                .child(auth_header(
                    crate::i18n::tr("referrals.hostedTitle"),
                    crate::i18n::tr("referrals.hostedDescription"),
                ))
                .child(
                    div()
                        .w_full()
                        .text_center()
                        .text_size(px(14.0))
                        .text_color(Theme::muted_foreground())
                        .child(s(&code)),
                )
                .child(
                    Btn::new("hosted-continue", crate::i18n::tr("referrals.continueInBrowser")).on_click(cx.listener(
                        move |this, _, _, cx| {
                            let url = format!("https://jubbio.com/register?ref={code}");
                            if crate::google::open_in_browser(&url).is_err() {
                                this.auth.r_referral_error = crate::i18n::tr("referrals.openFailed").to_owned();
                            }
                            cx.notify();
                        },
                    )),
                )
                .children((!self.auth.r_referral_error.is_empty()).then(|| form_error(&self.auth.r_referral_error)))
                .child(
                    Btn::new("hosted-skip", crate::i18n::tr("referrals.withoutReferral"))
                        .kind(BtnKind::Secondary)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.auth.hosted = None;
                            this.auth.r_referral.update(cx, |i, cx| i.clear(cx));
                            this.auth.r_referral_error.clear();
                            cx.notify();
                        })),
                )
                .into_any_element();
        }

        let (errors, disabled) = self.auth.register_errors(cx);
        let password = self.auth.r_password.read(cx).text().to_owned();
        let show_rules = self.auth.focus.r_password && !password.is_empty();
        let date_text = self.auth.reg_date.map(crate::dates::long_label);
        let google = self.google_button(cx);
        let newsletter = self.auth.newsletter;

        let birth = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_primary())
                    .child(s(crate::i18n::tr("auth.birthDateRequired"))),
            )
            .child(
                div()
                    .id("birth-date")
                    .relative()
                    .child(crate::ui::anchor::surface_probe("birth-date"))
                    .w_full()
                    .h(px(48.0))
                    .px(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .rounded(px(10.0))
                    .border_1()
                    .border_color(Theme::border_subtle())
                    .bg(alpha(Theme::surface_inset(), 0.3))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| this.open_calendar(0, cx)))
                    .child(icon("icons/solar-calendar-bold-duotone.svg", 20.0, Theme::muted_foreground()))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(if date_text.is_some() {
                                Theme::text_primary()
                            } else {
                                alpha(Theme::text_muted(), 0.6)
                            })
                            .child(match date_text {
                                Some(text) => SharedString::from(text),
                                None => s(crate::i18n::tr("auth.selectDate")),
                            }),
                    ),
            )
            .children(self.auth.reg_date.and_then(crate::dates::birth_error).map(|message| form_error(&message)));

        let newsletter_row = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(
                crate::ui::Switch::new("newsletter", newsletter)
                    .size(crate::ui::SwitchSize::Sm)
                    .on_toggle(cx.listener(|this, _, _, cx| {
                        this.auth.newsletter = !this.auth.newsletter;
                        cx.notify();
                    })),
            )
            .child(
                // min_w_0: without it the text keeps its one-line width and runs past the card edge
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(14.0))
                    .line_height(px(20.0))
                    .text_color(Theme::muted_foreground())
                    .child(s(crate::i18n::tr("auth.newsletterConsent"))),
            );

        let legal_link = |id: &'static str, text: &'static str, which: i32, cx: &mut Context<Self>| {
            Link::new(id, text)
                .size(12.0)
                .color(Theme::muted_foreground())
                .on_click(cx.listener(move |this, _, _, cx| {
                    let (title, body) = crate::content::legal(which);
                    this.auth.legal = Some((title, body));
                    cx.notify();
                }))
        };
        let legal = div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(2.0))
            .text_size(px(12.0))
            .text_color(Theme::muted_foreground())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(s(crate::i18n::tr("auth.termsPrefix")))
                    .child(legal_link("legal-terms", crate::i18n::tr("auth.termsOfService"), 0, cx)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(s(crate::i18n::tr("auth.and")))
                    .child(legal_link("legal-privacy", crate::i18n::tr("auth.privacyPolicy"), 1, cx))
                    .child(s(crate::i18n::tr("auth.termsSuffix"))),
            );

        let r_display_info = if self.auth.focus.r_display {
            crate::i18n::tr("auth.displayNameInfo")
        } else {
            ""
        };
        let r_username_info = if self.auth.focus.r_username && self.auth.r_username_error.is_empty() {
            crate::i18n::tr("auth.usernameInfo")
        } else {
            ""
        };

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(auth_header(
                crate::i18n::tr("auth.createAccount"),
                crate::i18n::tr("auth.registerDescription"),
            ))
            .child(google)
            .child(or_divider())
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(
                        Field::new("r-referral", &self.auth.r_referral)
                            .label(crate::i18n::tr("referrals.registrationCode"))
                            .info(crate::i18n::tr("referrals.registrationHint"))
                            .error(self.auth.r_referral_error.clone()),
                    )
                    .child(
                        Field::new("r-email", &self.auth.r_email)
                            .label(crate::i18n::tr("auth.email"))
                            .required()
                            .icon("icons/solar-letter-bold-duotone.svg")
                            .error(self.auth.r_email_error.clone()),
                    )
                    .child(
                        Field::new("r-display", &self.auth.r_display)
                            .label(crate::i18n::tr("auth.displayName"))
                            .icon("icons/solar-user-bold-duotone.svg")
                            .info(r_display_info),
                    )
                    .child(
                        Field::new("r-username", &self.auth.r_username)
                            .label(crate::i18n::tr("friends.usernameLabel"))
                            .required()
                            .icon("icons/solar-user-bold-duotone.svg")
                            .error(self.auth.r_username_error.clone())
                            .info(r_username_info),
                    )
                    .child(
                        Field::new("r-password", &self.auth.r_password)
                            .label(crate::i18n::tr("auth.password"))
                            .required()
                            .box_height(44.0)
                            .label_size(13.0)
                            .icon("icons/solar-lock-password-bold-duotone.svg")
                            .password(),
                    )
                    .children(show_rules.then(|| password_rules(&password)))
                    .child(birth)
                    .child(newsletter_row)
                    .child(legal)
                    .child(
                        Btn::new("register-submit", crate::i18n::tr("auth.createAccount"))
                            .disabled(disabled)
                            .disabled_reason(crate::i18n::tr("auth.registerFormErrorDesc"))
                            .loading(self.auth.busy)
                            .errors(
                                crate::i18n::tr("auth.cannotCreateAccount"),
                                crate::i18n::tr("auth.registerFormErrorDesc"),
                                errors.iter().map(|e| s(e)).collect(),
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.register_submit(cx))),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(4.0))
                    .text_size(px(14.0))
                    .child(s(crate::i18n::tr("auth.hasAccount")))
                    .child(Link::new("go-login", crate::i18n::tr("auth.login")).on_click(cx.listener(|this, _, _, cx| {
                        this.show_login(cx);
                        cx.notify();
                    }))),
            )
            .into_any_element()
    }

    // ---------------------------------------------------------------- forgot password ---------

    fn forgot_view(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let errors = self.auth.forgot_errors(cx);
        let submitted = self.auth.f_submitted;
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(auth_header(
                crate::i18n::tr("auth.forgotPasswordLink"),
                if submitted {
                    crate::i18n::tr("auth.forgotPasswordSubmittedDesc")
                } else {
                    crate::i18n::tr("auth.forgotPasswordDesc")
                },
            ))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(
                        Field::new("f-email", &self.auth.f_email)
                            .label(crate::i18n::tr("auth.email"))
                            .required()
                            .icon("icons/solar-letter-bold-duotone.svg"),
                    )
                    .child(
                        Btn::new(
                            "forgot-submit",
                            if submitted { crate::i18n::tr("auth.sent") } else { crate::i18n::tr("auth.sendResetLink") },
                        )
                        .disabled(!errors.is_empty() || submitted)
                        .disabled_reason(if submitted {
                            crate::i18n::tr("auth.forgotPasswordSubmittedDesc")
                        } else {
                            crate::i18n::tr("auth.invalidEmail")
                        })
                        .loading(self.auth.busy)
                        .errors(
                            crate::i18n::tr("auth.completeForm"),
                            crate::i18n::tr("auth.forgotPasswordFormErrorDesc"),
                            errors.iter().map(|e| s(e)).collect(),
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.forgot_submit(cx))),
                    ),
            )
            .child(
                div().w_full().flex().justify_center().child(
                    Link::new("forgot-back", crate::i18n::tr("auth.backToLogin")).on_click(cx.listener(|this, _, _, cx| {
                        this.show_login(cx);
                        cx.notify();
                    })),
                ),
            )
            .into_any_element()
    }
}

/// The doodle pattern and the two glows behind the card.
pub(super) struct Backdrop {
    pub size: (f32, f32),
    pub doodles: Vec<crate::content::DoodleSpot>,
}

impl Render for Backdrop {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let (vw, vh) = self.size;
        let mut layer = div().absolute().top_0().left_0().size_full().overflow_hidden();
        for doodle in &self.doodles {
            layer = layer.child(
                svg()
                    .path(DOODLE_ICONS[doodle.idx as usize % DOODLE_ICONS.len()])
                    .absolute()
                    .left(px(vw.max(1152.0) * doodle.xp / 100.0))
                    .top(px(vh.max(760.0) * doodle.yp / 100.0))
                    .size(px(32.0))
                    .text_color(alpha(Theme::text_primary(), 0.08))
                    .with_transformation(Transformation::rotate(gpui::radians(doodle.rot.to_radians()))),
            );
        }
        layer
            .child(glow(vw * 0.25, vh * 0.25, 250.0, alpha(tw::lime_500(), 0.09)))
            .child(glow(vw * 0.75, vh * 0.75, 200.0, alpha(tw::purple_500(), 0.08)))
    }
}
