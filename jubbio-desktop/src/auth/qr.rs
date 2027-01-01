//! Native desktop end of the one-use, phone-approved login flow.
use super::{open, Api, ApiError, HomeView, Next, Step};
use crate::i18n::{format, tr};
use crate::theme::{alpha, inter, Theme};
use crate::ui::{icon, spinner, Btn, Button, ButtonSize, ButtonVariant};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use gpui::{
    div, img, linear_color_stop, linear_gradient, prelude::*, px, AnyElement, Context, FontWeight, Image, ImageFormat,
};
use serde::{Deserialize, Serialize};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Start {
    id: String,
    proof: String,
    image: String,
    number: String,
    expires_in: u64,
}

// Keep credentials out of the persisted auth UI and URL, even after a refresh.
// Serialize only these two fields. Neither the image nor the number is a proof.
struct Grant {
    id: String,
    proof: Zeroizing<String>,
}

#[derive(Serialize)]
struct Pair<'a> {
    id: &'a str,
    proof: &'a str,
}

impl Grant {
    fn pair(&self) -> Pair<'_> {
        Pair {
            id: &self.id,
            proof: &self.proof,
        }
    }

    fn cancel(self: Arc<Self>, cx: &mut Context<HomeView>) {
        if self.id.is_empty() {
            return;
        }
        cx.background_spawn(async move {
            if let Ok(api) = Api::new() {
                let _ = api.qr_request::<serde_json::Value>("cancel", &self.pair());
            }
        })
        .detach();
    }
}

#[derive(Deserialize, PartialEq)]
#[serde(tag = "status", rename_all = "lowercase")]
enum Phase {
    Waiting,
    Viewed,
    Rejected,
    Approved { username: String },
}

struct Screen {
    grant: Arc<Grant>,
    image: Arc<Image>,
    number: String,
    deadline: Instant,
    phase: Phase,
    polling: bool,
    next_poll: Instant,
}

fn valid_hex(value: &str) -> bool {
    value.len() == 64 && value.as_bytes().iter().all(u8::is_ascii_hexdigit)
}

impl Start {
    fn screen(self, issued: Instant) -> Option<Screen> {
        let proof = Zeroizing::new(self.proof);
        if !valid_hex(&self.id)
            || !valid_hex(&proof)
            || *proof == self.id
            || self.number.len() != 6
            || !self.number.bytes().all(|b| b.is_ascii_digit())
            || self.image.len() > 1024 * 1024
            || !(1..=120).contains(&self.expires_in)
        {
            return None;
        }
        let bytes = STANDARD
            .decode(self.image.strip_prefix("data:image/png;base64,")?)
            .ok()?;
        if bytes.get(..8)? != b"\x89PNG\r\n\x1a\n" || bytes.get(12..16)? != b"IHDR" {
            return None;
        }
        let side = u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?);
        if !(64..=2048).contains(&side) || &bytes[16..20] != bytes.get(20..24)? {
            return None;
        }
        Some(Screen {
            image: Arc::new(Image::from_bytes(ImageFormat::Png, bytes)),
            grant: Arc::new(Grant { id: self.id, proof }),
            number: self.number,
            deadline: issued + Duration::from_secs(self.expires_in),
            phase: Phase::Waiting,
            polling: false,
            next_poll: issued + Duration::from_millis(2500),
        })
    }
}

impl Screen {
    fn approved(&self, now: Instant) -> bool {
        self.deadline > now && matches!(&self.phase, Phase::Approved { username } if !username.trim().is_empty())
    }

    fn accept(&mut self, next: Phase, now: Instant) -> Result<(), &'static str> {
        if self.deadline <= now {
            return Err("qrLogin.expired");
        }
        match &next {
            Phase::Approved { username } if username.trim().is_empty() => return Err("qrLogin.failed"),
            Phase::Rejected => return Err("qrLogin.rejected"),
            _ => {}
        }
        self.phase = next;
        self.polling = false;
        self.next_poll = now + Duration::from_millis(2500);
        Ok(())
    }
}

fn failure(err: ApiError) -> &'static str {
    match err.status {
        Some(410) => "qrLogin.expired",
        Some(429) => "qrLogin.limited",
        Some(401 | 403) => "qrLogin.denied",
        _ => "qrLogin.failed",
    }
}

#[derive(Default)]
pub(super) struct Flow {
    // Identity remains unique even if the auth UI is recreated on logout.
    request: Option<Arc<()>>,
    screen: Option<Screen>,
    error: Option<&'static str>,
    pub(super) completing: bool,
}

impl Flow {
    fn owns(&self, request: &Arc<()>) -> bool {
        self.request
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, request))
    }

    pub(super) fn clear(&mut self, cx: &mut Context<HomeView>) {
        if let Some(screen) = self.screen.take() {
            screen.grant.cancel(cx);
        }
        *self = Self::default();
    }

    fn fail(&mut self, key: &'static str, cx: &mut Context<HomeView>) {
        self.clear(cx);
        self.error = Some(key);
        cx.notify();
    }
}

impl HomeView {
    /// No challenge request, session, private key or saved account is used.
    /// The QR payload is plain "Jubbio offline preview" text, never a URL.
    #[cfg(any(test, debug_assertions))]
    pub(crate) fn bench_login_qr(&mut self, case: &str) {
        if self.bench.is_none() {
            return;
        }
        self.load = crate::home::Load::SignedOut;
        self.auth.accounts.clear();
        self.auth.open_login_form();
        let mut flow = Flow::default();
        if case == "qr-expired" {
            flow.error = Some("qrLogin.expired");
        } else {
            flow.request = Some(Arc::new(()));
            if case != "qr-loading" {
                let now = Instant::now();
                flow.screen = Some(Screen {
                    image: Arc::new(Image::from_bytes(
                        ImageFormat::Png,
                        include_bytes!("qr/preview.png").to_vec(),
                    )),
                    grant: Arc::new(Grant {
                        id: String::new(),
                        proof: Zeroizing::new(String::new()),
                    }),
                    number: "001208".to_owned(),
                    deadline: now + Duration::from_secs(120),
                    phase: match case {
                        "qr-viewed" => Phase::Viewed,
                        "qr-approved" => Phase::Approved {
                            username: "deniz".into(),
                        },
                        _ => Phase::Waiting,
                    },
                    polling: false,
                    next_poll: now,
                });
            }
        }
        self.auth.qr = flow;
    }

    pub(super) fn begin_qr(&mut self, cx: &mut Context<Self>) {
        if self.bench.is_some() {
            return;
        }
        if self.auth.busy || !matches!(self.auth.step, Step::Form | Step::Accounts) {
            return;
        }
        self.auth.qr.clear(cx);
        let generation = Arc::new(());
        self.auth.qr.request = Some(generation.clone());
        let issued = Instant::now();
        self.auth_bg(
            || {
                let api = Api::new().map_err(|_| "qrLogin.failed")?;
                api.qr_request::<Start>("start", &serde_json::json!({}))
                    .map_err(failure)
            },
            move |this, result, cx| {
                let screen = result.and_then(|data| data.screen(issued).ok_or("qrLogin.failed"));
                if !this.auth.qr.owns(&generation) {
                    if let Ok(old) = screen {
                        old.grant.cancel(cx);
                    }
                    return;
                }
                match screen {
                    Err(message) => this.auth.qr.fail(message, cx),
                    Ok(screen) => {
                        this.auth.qr.screen = Some(screen);
                        cx.spawn(async move |this, cx| loop {
                            cx.background_executor().timer(Duration::from_millis(1000)).await;
                            if !this
                                .update(cx, |this, cx| this.qr_tick(&generation, cx))
                                .unwrap_or(false)
                            {
                                break;
                            }
                        })
                        .detach();
                        cx.notify();
                    }
                }
            },
            cx,
        );
        cx.notify();
    }

    fn qr_tick(&mut self, generation: &Arc<()>, cx: &mut Context<Self>) -> bool {
        if !self.auth.qr.owns(generation) || self.auth.qr.completing {
            return false;
        }
        let Some(screen) = self.auth.qr.screen.as_mut() else {
            return false;
        };
        let now = Instant::now();
        if now >= screen.deadline {
            self.auth.qr.fail("qrLogin.expired", cx);
            return false;
        }
        cx.notify();
        if screen.approved(now) || screen.polling || now < screen.next_poll {
            return true;
        }
        screen.polling = true;
        let grant = screen.grant.clone();
        let generation = generation.clone();
        self.auth_bg(
            move || {
                let api = Api::new().map_err(|_| "qrLogin.failed")?;
                api.qr_request::<Phase>("status", &grant.pair()).map_err(failure)
            },
            move |this, result, cx| {
                if !this.auth.qr.owns(&generation) || this.auth.qr.completing {
                    return;
                }
                let Some(current) = this.auth.qr.screen.as_mut() else {
                    return;
                };
                if let Err(key) = result.and_then(|phase| current.accept(phase, Instant::now())) {
                    this.auth.qr.fail(key, cx);
                }
                cx.notify();
            },
            cx,
        );
        true
    }

    // Explicit local confirmation is required, even after approval on the phone.
    fn complete_qr(&mut self, generation: &Arc<()>, cx: &mut Context<Self>) {
        if self.bench.is_some() || self.auth.busy || !self.auth.qr.owns(generation) {
            return;
        }
        let Some(screen) = &self.auth.qr.screen else { return };
        if !screen.approved(Instant::now()) {
            return;
        }
        let grant = screen.grant.clone();
        let generation = generation.clone();
        self.auth.cancel_google();
        self.auth.qr.completing = true;
        self.auth.busy = true;
        self.auth_bg(
            move || {
                let api = Api::new().map_err(|_| "qrLogin.failed")?;
                let auth = api.qr_request("complete", &grant.pair()).map_err(failure)?;
                match open(api, auth, "", false) {
                    Next::Failed(err) => Err(failure(err)),
                    next => Ok(next),
                }
            },
            move |this, result, cx| {
                if !this.auth.qr.owns(&generation) || !this.auth.qr.completing {
                    return;
                }
                this.auth.busy = false;
                match result {
                    Ok(next) => {
                        this.auth.qr = Flow::default();
                        this.auth_next(next, cx);
                    }
                    Err(key) => this.auth.qr.fail(key, cx),
                }
            },
            cx,
        );
        cx.notify();
    }

    pub(super) fn qr_login_view(&self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.auth.qr;
        let accent = Theme::accent_primary_text();
        let mut body = div()
            .w_full()
            .max_w(px(304.0))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .text_size(px(14.0))
            .line_height(px(20.0))
            .text_color(Theme::text_secondary())
            .child(
                div()
                    .flex()
                    .items_center()
                    .mb(px(28.0))
                    .child(img("icons/jubbio-logo.svg").size(px(30.0)))
                    .child(
                        div()
                            .ml(px(-2.0))
                            .mt(px(4.0))
                            .text_size(px(23.0))
                            .font(inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child("ubbio"),
                    ),
            );
        let message;
        let mut action = None;
        if let (Some(screen), Some(active)) = (&state.screen, &state.request) {
            if let Phase::Approved { username } = &screen.phase {
                let generation = active.clone();
                body = body.child(symbol("icons/solar-check-circle-bold-duotone.svg"));
                message = format("qrLogin.approved", &[("username", username)]);
                action = Some(
                    Btn::new("login-qr-complete", tr("qrLogin.continue"))
                        .disabled(self.auth.busy)
                        .loading(state.completing)
                        .on_click(cx.listener(move |this, _, _, cx| this.complete_qr(&generation, cx))),
                );
            } else {
                let viewed = screen.phase == Phase::Viewed;
                body = body.child(qr_image(screen.image.clone())).child(
                    div()
                        .mt(px(16.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .text_color(if viewed { accent } else { Theme::text_primary() })
                        .text_size(px(24.0))
                        .line_height(px(30.0))
                        .font(inter(FontWeight::BOLD))
                        .children(
                            screen
                                .number
                                .chars()
                                .map(|digit| div().w(px(15.0)).child(digit.to_string())),
                        ),
                );
                message = if viewed {
                    tr("qrLogin.viewed").to_owned()
                } else {
                    format!("{} {}", tr("qrLogin.instructions"), tr("qrLogin.waiting"))
                };
            }
        } else if state.request.is_some() {
            body = body.child(
                div()
                    .size(px(224.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(spinner("qr-preparing", 32.0, accent)),
            );
            message = tr("qrLogin.preparing").to_owned();
        } else {
            let path = match state.error {
                None => "icons/solar-qr-code-bold-duotone.svg",
                Some("qrLogin.expired") => "icons/solar-clock-circle-bold-duotone.svg",
                _ => "icons/solar-danger-triangle-bold-duotone.svg",
            };
            body = body.child(symbol(path));
            message = tr(state.error.unwrap_or("qrLogin.instructions")).to_owned();
            action = Some(
                Btn::new("login-qr-renew", tr("qrLogin.retry"))
                    .icon("icons/solar-refresh-bold-duotone.svg")
                    .disabled(self.auth.busy)
                    .on_click(cx.listener(|this, _, _, cx| this.begin_qr(cx))),
            );
        }
        body = body
            .child(
                div()
                    .mt(px(18.0))
                    .w_full()
                    .text_size(px(22.0))
                    .line_height(px(28.0))
                    .font(inter(FontWeight::BOLD))
                    .text_color(Theme::text_primary())
                    .child(tr("qrLogin.start")),
            )
            .child(div().w_full().mt(px(8.0)).child(message))
            .children(action.map(|button| div().w_full().mt(px(20.0)).child(button)));
        if state.request.is_some() && !state.completing {
            let time = state.screen.as_ref().map(|screen| {
                let left = screen
                    .deadline
                    .saturating_duration_since(Instant::now())
                    .as_secs_f32()
                    .ceil() as u64;
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(icon(
                        "icons/solar-clock-circle-linear.svg",
                        16.0,
                        Theme::text_secondary(),
                    ))
                    .child(format("qrLogin.time", &[("seconds", &left.to_string())]))
                    .child(div().ml(px(8.0)).w(px(1.0)).h(px(14.0)).bg(Theme::border_strong()))
            });
            body = body.child(
                div()
                    .mt(px(16.0))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .text_size(px(13.0))
                    .children(time)
                    .child(
                        div().debug_selector(|| "login-qr-cancel".to_owned()).child(
                            Button::new("login-qr-cancel", tr("qrLogin.cancel"))
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if !this.auth.qr.completing {
                                        this.auth.qr.clear(cx);
                                        cx.notify();
                                    }
                                })),
                        ),
                    ),
            );
        }
        div()
            .id("login-qr-scroll")
            .w(px(width))
            .h_full()
            .flex_none()
            .overflow_y_scroll()
            .map(|panel| {
                if crate::i18n::rtl() {
                    panel.border_l_1()
                } else {
                    panel.border_r_1()
                }
            })
            .border_color(Theme::border_default())
            .bg(linear_gradient(
                155.0,
                linear_color_stop(alpha(Theme::accent_primary(), 0.12), 0.0),
                linear_color_stop(alpha(Theme::surface_base(), 0.5), 1.0),
            ))
            .child(
                div()
                    .w_full()
                    .min_h(gpui::relative(1.0))
                    .p(px(20.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(body),
            )
            .into_any_element()
    }
}

fn symbol(path: &'static str) -> impl IntoElement {
    div()
        .size(px(96.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(alpha(Theme::accent_primary(), 0.10))
        .child(icon(path, 48.0, Theme::accent_primary_text()))
}

fn qr_image(image: Arc<Image>) -> impl IntoElement {
    let corner = || div().absolute().size(px(34.0)).border_color(Theme::accent_primary());
    let radius = px(20.0);
    div()
        .relative()
        .size(px(224.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .debug_selector(|| "login-qr-image".to_owned())
        .child(corner().top_0().left_0().border_l_2().border_t_2().rounded_tl(radius))
        .child(corner().top_0().right_0().border_r_2().border_t_2().rounded_tr(radius))
        .child(
            corner()
                .bottom_0()
                .left_0()
                .border_l_2()
                .border_b_2()
                .rounded_bl(radius),
        )
        .child(
            corner()
                .bottom_0()
                .right_0()
                .border_r_2()
                .border_b_2()
                .rounded_br(radius),
        )
        .child(
            div()
                .p(px(8.0))
                .rounded(px(14.0))
                .bg(gpui::rgb(0xffffff))
                .child(img(image).size(px(196.0))),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Start {
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_luma8(96, 96)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        Start {
            id: "e".repeat(64),
            proof: "a".repeat(64),
            number: "001208".into(),
            image: format!("data:image/png;base64,{}", STANDARD.encode(png.into_inner())),
            expires_in: 120,
        }
    }

    #[gpui::test]
    fn desktop_qr_requires_user_action_after_phone_approval(cx: &mut gpui::TestAppContext) {
        fn paint(cx: &mut gpui::VisualTestContext) {
            cx.run_until_parked();
            cx.update(|window, app| {
                window.refresh();
                window.draw(app).clear();
            });
        }
        cx.update(|app| {
            jubbio_ui::init(app);
            crate::input::bind_keys(app);
        });
        let (home, cx) = cx.add_window_view(|_, cx| {
            let mut view = HomeView::create(cx, false);
            view.load = crate::home::Load::SignedOut;
            view.auth.open_login_form();
            view.auth.qr.screen = fixture().screen(Instant::now());
            view.auth.qr.request = Some(Arc::new(()));
            view
        });
        cx.simulate_resize(gpui::size(px(1000.0), px(740.0)));
        paint(cx);
        let code = cx.debug_bounds("login-qr-image").expect("QR code");
        let submit = cx.debug_bounds("submit-login-submit").expect("password form");
        if crate::i18n::rtl() {
            assert!(submit.right() < code.left());
        } else {
            assert!(code.right() < submit.left());
        }
        assert!(cx.debug_bounds("login-qr-cancel").is_some());
        assert!(cx.debug_bounds("submit-login-qr-complete").is_none());
        cx.simulate_resize(gpui::size(px(800.0), px(600.0)));
        paint(cx);
        let code = cx.debug_bounds("login-qr-image").unwrap();
        assert!(code.top() >= px(0.) && code.bottom() <= px(600.));
        let submit = cx.debug_bounds("submit-login-submit").unwrap();
        assert!(submit.bottom() <= px(600.));
        home.update(cx, |v, cx| {
            v.auth
                .qr
                .screen
                .as_mut()
                .unwrap()
                .accept(Phase::Viewed, Instant::now())
                .unwrap();
            cx.notify();
        });
        paint(cx);
        assert!(cx.debug_bounds("submit-login-qr-complete").is_none());
        home.update(cx, |v, cx| {
            v.auth
                .qr
                .screen
                .as_mut()
                .unwrap()
                .accept(
                    Phase::Approved {
                        username: "local".into(),
                    },
                    Instant::now(),
                )
                .unwrap();
            cx.notify();
        });
        paint(cx);
        let button = cx
            .debug_bounds("submit-login-qr-complete")
            .expect("second confirmation");
        assert!(button.center().y > px(0.) && button.center().y < px(600.));
        // A stale click cannot use a renewed grant. Never contact an auth service.
        home.update(cx, |v, cx| {
            v.complete_qr(&Arc::new(()), cx);
            assert!(!v.auth.busy);
            assert!(v.auth.step == Step::Form);
            // Simulate a pending replacement without issuing or cancelling a real grant.
            v.auth.qr.screen = None;
            v.auth.qr.request = Some(Arc::new(()));
            cx.notify();
        });
        paint(cx);
        assert!(cx.debug_bounds("submit-login-qr-complete").is_none());
        let cancel = cx.debug_bounds("login-qr-cancel").unwrap();
        assert!(cancel.size.width > px(0.) && cancel.size.height > px(0.));
        assert!(cancel.center().y > px(0.) && cancel.center().y < px(600.));
        cx.simulate_click(cancel.center(), gpui::Modifiers::none());
        paint(cx);
        home.update(cx, |v, _| {
            assert!(v.auth.step == Step::Form);
            assert!(v.auth.qr.request.is_none());
            assert!(!v.auth.busy);
        });
        assert!(cx.debug_bounds("login-qr-cancel").is_none());
        assert!(cx.debug_bounds("submit-login-qr-renew").is_some());
        assert!(cx.debug_bounds("submit-login-submit").is_some());
    }

    #[test]
    fn only_current_explicitly_approved_screen_can_continue() {
        let issued = Instant::now();
        let mut screen = fixture().screen(issued).unwrap();
        assert!(!screen.approved(issued));
        screen.accept(Phase::Viewed, issued).unwrap();
        assert!(!screen.approved(issued));
        assert!(screen.accept(Phase::Approved { username: "".into() }, issued).is_err());
        screen
            .accept(
                Phase::Approved {
                    username: "test".into(),
                },
                issued,
            )
            .unwrap();
        assert!(screen.approved(issued));
        assert!(!screen.approved(issued + Duration::from_secs(120)));
        let old = Arc::new(());
        let mut flow = Flow {
            request: Some(old.clone()),
            screen: Some(screen),
            ..Flow::default()
        };
        assert!(flow.owns(&old));
        flow.request = Some(Arc::new(()));
        assert!(!flow.owns(&old));
    }

    #[test]
    fn rejected_expired_or_malformed_grants_fail_closed() {
        let now = Instant::now();
        let mut screen = fixture().screen(now).unwrap();
        assert_eq!(screen.accept(Phase::Rejected, now), Err("qrLogin.rejected"));
        assert_eq!(
            screen.accept(Phase::Viewed, now + Duration::from_secs(121)),
            Err("qrLogin.expired")
        );
        assert!(Start {
            expires_in: 0,
            ..fixture()
        }
        .screen(now)
        .is_none());
        assert!(Start {
            expires_in: 121,
            ..fixture()
        }
        .screen(now)
        .is_none());
        assert!(Start {
            image: "https://example.invalid".into(),
            ..fixture()
        }
        .screen(now)
        .is_none());
        assert!(Start {
            number: "12".into(),
            ..fixture()
        }
        .screen(now)
        .is_none());
        assert!(Start {
            proof: "e".repeat(64),
            ..fixture()
        }
        .screen(now)
        .is_none());
    }

    #[test]
    fn only_grant_pair_goes_back_to_api_and_number_preserves_leading_zero() {
        let screen = fixture().screen(Instant::now()).unwrap();
        let body = serde_json::to_value(screen.grant.pair()).unwrap();
        assert_eq!(body, serde_json::json!({"id": "e".repeat(64), "proof":"a".repeat(64)}));
        assert_eq!(screen.number, "001208");
        assert!(matches!(
            serde_json::from_str::<Phase>(r#"{"status":"approved","username":"test"}"#),
            Ok(Phase::Approved { .. })
        ));
        assert!(serde_json::from_str::<Phase>(r#"{"status":"approved"}"#).is_err());
    }
}
