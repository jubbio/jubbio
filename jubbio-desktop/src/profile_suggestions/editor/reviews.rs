//! Domain and identity applications share the same states, proof code and
//! cancellation rules. Exactly one new application may be edited at once.
use super::*;
use crate::{
    theme::{alpha, tw},
    ui::{action_icons, icon},
};
use gpui::FontWeight;
use crate::account_suggestions::Identity;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ReviewKind {
    Domain,
    Identity,
}

impl Form {
    pub(super) fn access(&self, kind: ReviewKind) -> ReviewAccess {
        match kind {
            ReviewKind::Domain => review_access(
                self.review.as_ref(),
                ReviewTarget::Domain {
                    email_verified: self.email_verified,
                    has_site: self.website().is_some(),
                },
                chrono::Utc::now(),
            ),
            ReviewKind::Identity => self.identity.access(),
        }
    }

    pub(super) fn can_apply_domain(&self) -> bool {
        self.expanded == Some(ReviewKind::Domain)
            && self.consent
            && self.draft == self.original
            && self.access(ReviewKind::Domain) == ReviewAccess::Ready
    }
}

fn state_badge(state: &str) -> Option<AnyElement> {
    let dark = Theme::is_dark();
    let (label, ink, fill) = match state {
        "approved" => (
            "profileShare.states.approved",
            if dark { tw::emerald_400() } else { tw::emerald_600() },
            alpha(tw::emerald_500(), 0.1),
        ),
        "pending" => (
            "profileShare.states.pending",
            if dark { tw::amber_300() } else { tw::amber_700() },
            alpha(tw::amber_500(), 0.1),
        ),
        "rejected" => ("profileShare.states.rejected", Theme::text_tertiary(), Theme::surface_overlay()),
        "expired" => ("profileShare.states.expired", Theme::text_tertiary(), Theme::surface_overlay()),
        "revoked" => ("profileShare.states.revoked", Theme::text_tertiary(), Theme::surface_overlay()),
        _ => return None,
    };
    Some(
        div()
            .rounded(px(8.))
            .px(px(6.))
            .py(px(2.))
            .bg(fill)
            .text_color(ink)
            .text_size(px(11.))
            .line_height(px(16.5))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .child(tr(label))
            .into_any_element(),
    )
}

/// The shape every button of these cards shares; colours come from the call site.
fn key(id: &'static str, height: f32) -> gpui::Stateful<gpui::Div> {
    jubbio_ui::Button::frame(id)
        .debug_selector(move || id.into())
        .flex_none()
        .h(px(height))
        .px(px(10.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .rounded(px(10.))
        .text_size(px(13.))
        .line_height(px(19.5))
        .font(crate::theme::inter(FontWeight::MEDIUM))
        .whitespace_nowrap()
}

fn clickable(key: gpui::Stateful<gpui::Div>) -> gpui::Stateful<gpui::Div> {
    jubbio_ui::focus::tabbable(key).cursor_pointer()
}

/// `variant="outline"`: the thin light frame of Apply, Cancel and Add.
fn outline_key(id: &'static str) -> gpui::Stateful<gpui::Div> {
    let (edge, fill, hover) = if Theme::is_dark() {
        // `--input` is white at 15% in the dark theme and the strong border in the other one.
        let input = if Theme::kind() == crate::theme::ThemeKind::DarkV2 {
            Theme::border_strong()
        } else {
            alpha(tw::white(), 0.15)
        };
        (input, alpha(input, 0.3), alpha(input, 0.5))
    } else {
        (Theme::border_default(), alpha(Theme::surface_overlay(), 0.5), Theme::surface_overlay())
    };
    clickable(key(id, 32.))
        .border_1()
        .border_flat()
        .border_color(edge)
        .bg(fill)
        .text_color(Theme::text_secondary())
        .hover(move |s| s.bg(hover).text_color(Theme::text_primary()))
}

fn chevron(open: bool, ink: gpui::Rgba) -> gpui::Svg {
    let path = if open { "icons/lucide-chevron-up.svg" } else { "icons/lucide-chevron-down.svg" };
    icon(path, 14., ink)
}

/// The green Apply under a form; grey until the form is complete.
fn submit_key(id: &'static str, enabled: bool) -> gpui::Stateful<gpui::Div> {
    let base = key(id, 36.).px(px(16.)).text_size(px(14.)).line_height(px(20.)).child(tr("profileShare.apply"));
    if enabled {
        clickable(base)
            .bg(Theme::accent_primary())
            .text_color(Theme::text_on_accent())
            .hover(|s| s.bg(alpha(Theme::accent_primary(), 0.9)))
    } else {
        base.bg(Theme::surface_overlay()).text_color(Theme::text_tertiary())
    }
}

impl HomeView {
    /// "Verification applications": the requirements sit in the title row and open as the card's first row.
    pub(super) fn reviews_section(
        &self,
        f: &Form,
        requirements: bool,
        request: u64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ink = Theme::text_tertiary();
        let toggle = clickable(key("sharing-criteria", 28.))
            .text_color(ink)
            .hover(|s| s.bg(Theme::surface_overlay()).text_color(Theme::text_primary()))
            .child(icon(action_icons::HELP, 16., ink))
            .child(tr("profileShare.requirements"))
            .child(chevron(requirements, ink))
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.sharing_response_visible(request) {
                    if let Some(settings) = this.settings.as_mut() {
                        settings.sharing.requirements_open = !settings.sharing.requirements_open;
                        cx.notify();
                    }
                }
            }));
        let save_first = f.original != f.draft
            && (f.expanded.is_some()
                || f.access(ReviewKind::Domain) == ReviewAccess::Active
                || f.access(ReviewKind::Identity) == ReviewAccess::Active);
        let card = crate::user_settings::connection_surface()
            .when(requirements, |card| {
                card.child(
                    hint(tr("profileShare.criteria"))
                        .id("sharing-criteria-text")
                        .debug_selector(|| "sharing-criteria-text".into())
                        .px(px(16.))
                        .py(px(12.))
                        .rounded_t(px(13.))
                        .bg(alpha(Theme::surface_inset(), 0.3)),
                )
            })
            .child(
                div()
                    .when(requirements, |row| row.border_t_1().border_color(Theme::border_default()))
                    .child(self.review_section(f, ReviewKind::Domain, request, cx)),
            )
            .child(divider().child(self.review_section(f, ReviewKind::Identity, request, cx)))
            .when(save_first, |card| {
                card.child(divider().px(px(16.)).py(px(12.)).child(hint(tr("profileShare.saveFirst"))))
            });
        div()
            .child(
                crate::ui::SectionHeader::new(tr("profileShare.reviews"))
                    .icon("icons/solar-verified-check-bold.svg")
                    .action(toggle)
                    .mb(20.)
                    .element(),
            )
            .child(card)
            .into_any_element()
    }

    fn toggle_review(&mut self, request: u64, kind: ReviewKind, cx: &mut Context<Self>) {
        if !self.sharing_response_visible(request) {
            return;
        }
        let Some(form) = self.settings.as_mut().and_then(|s| s.sharing.form.as_mut()) else {
            return;
        };
        if form.access(kind) != ReviewAccess::Ready {
            return;
        }
        form.expanded = (form.expanded != Some(kind)).then_some(kind);
        form.website = 0;
        form.consent = false;
        form.identity.clear(cx);
        cx.notify();
    }

    pub(super) fn review_section(
        &self,
        f: &Form,
        kind: ReviewKind,
        request: u64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let identity = kind == ReviewKind::Identity;
        let (slug, title, glyph, submit_id, toggle_id, copy_id, review) = match kind {
            ReviewKind::Domain => (
                "domain",
                "profileShare.domain",
                "icons/solar-global-bold-duotone.svg",
                "sharing-review",
                "sharing-review-open",
                "sharing-proof-copy",
                f.review.as_ref(),
            ),
            ReviewKind::Identity => (
                "identity",
                "profileShare.identity",
                "icons/solar-verified-check-bold.svg",
                "identity-review",
                "identity-review-open",
                "identity-copy",
                f.identity.review(),
            ),
        };
        let access = f.access(kind);
        let active = access == ReviewAccess::Active;
        let open = f.expanded == Some(kind) && access == ReviewAccess::Ready;
        let state = review.and_then(|r| r["state"].as_str()).unwrap_or_default();
        let valid_id = active && review.and_then(|r| Identity::cancel_path(slug, r)).is_some();
        let at_limit = f.original.links.len() >= MAX_LINKS;
        let dirty = f.original != f.draft;
        let description = if active {
            hint(review.and_then(|r| r["url"].as_str()).unwrap_or_default().to_owned()).truncate()
        } else if access != ReviewAccess::Ready {
            hint(access.hint(at_limit))
        } else if identity {
            hint(tr("profileShare.identityHint"))
        } else if f.original.websites().count() > 1 {
            hint(tr("profileShare.domainHint"))
        } else {
            hint(f.website().unwrap_or_default().to_owned()).truncate()
        };
        let action = match access {
            ReviewAccess::Active => {
                let label = if state == "pending" {
                    "profileShare.cancelReview"
                } else {
                    "profileShare.removeVerification"
                };
                let enabled = valid_id && !dirty;
                key(submit_id, 32.)
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(Theme::text_danger())
                    .child(icon(action_icons::REMOVE, 16., Theme::text_danger()))
                    .child(tr(label))
                    .when(!enabled, |button| button.opacity(0.5))
                    .when(enabled, |button| {
                        clickable(button).hover(|s| s.bg(alpha(tw::red_500(), 0.1))).on_click(cx.listener(move |this, _, _, cx| {
                            if this.sharing_response_visible(request) {
                                this.profile_share_request(
                                    if identity { Request::Identity } else { Request::Withdraw },
                                    cx,
                                );
                            }
                        }))
                    })
                    .into_any_element()
            }
            ReviewAccess::Ready => outline_key(toggle_id)
                .child(tr(if open { "common.cancel" } else { "profileShare.apply" }))
                .child(chevron(open, Theme::text_secondary()))
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_review(request, kind, cx)))
                .into_any_element(),
            ReviewAccess::Website if !at_limit => outline_key("review-add-site")
                .child(icon("icons/lucide-plus.svg", 16., Theme::text_secondary()))
                .child(tr("profileShare.add"))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if !this.sharing_response_visible(request) {
                        return;
                    }
                    if this
                        .settings
                        .as_ref()
                        .and_then(|s| s.sharing.form.as_ref())
                        .is_some_and(|f| f.editing.is_some())
                    {
                        this.manage_site(request, None, cx);
                    }
                    if let Some(form) = this.settings.as_ref().and_then(|s| s.sharing.form.as_ref()) {
                        form.url.read(cx).focus(window);
                    }
                }))
                .into_any_element(),
            _ => icon(action_icons::LOCK, 16., Theme::text_muted()).into_any_element(),
        };
        let (ink, tile) = if identity {
            let ink = if Theme::is_dark() { tw::sky_400() } else { tw::sky_600() };
            (ink, alpha(tw::sky_500(), 0.15))
        } else {
            (Theme::text_secondary(), Theme::surface_inset())
        };
        let name = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(8.))
            .gap_y(px(4.))
            .child(
                div()
                    .text_size(px(15.))
                    .line_height(px(22.5))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .child(tr(title)),
            )
            .children(state_badge(state));
        let head = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_1()
                    .min_w(px(160.))
                    .gap(px(12.))
                    .child(
                        div()
                            .size(px(32.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(10.))
                            .bg(tile)
                            .child(icon(glyph, 18., ink)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(name)
                            .child(description.mt(px(2.)).line_height(px(19.5))),
                    ),
            )
            .child(action);
        let proof = (state == "pending" && valid_id)
            .then(|| review.and_then(|r| r["id"].as_str()))
            .flatten()
            .map(|id| proof_code(copy_id, id, cx));
        let form = open.then(|| self.review_form(f, kind, submit_id, request, cx));
        div()
            .w_full()
            .min_w_0()
            .px(px(16.))
            .py(px(12.))
            .child(head)
            .children(form)
            .children(proof)
            .into_any_element()
    }

    /// The open application: its proof or site, the consent and Apply on one line.
    fn review_form(
        &self,
        f: &Form,
        kind: ReviewKind,
        submit_id: &'static str,
        request: u64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let identity = kind == ReviewKind::Identity;
        let (consent_id, consent, allowed) = if identity {
            let allowed = f.identity.request(f.original != f.draft, cx).is_some();
            ("identity-consent", f.identity.consent, allowed)
        } else {
            ("sharing-consent", f.consent, f.can_apply_domain())
        };
        let source = if identity {
            Some(f.identity.proof_field())
        } else if f.original.websites().count() > 1 {
            Some(self.site_picker(f, request, cx))
        } else {
            None
        };
        let consent = div()
            .id(consent_id)
            .debug_selector(move || consent_id.into())
            .flex_1()
            .min_w(px(256.))
            .flex()
            .items_start()
            .gap(px(10.))
            .cursor_pointer()
            .child(
                div().mt(px(2.)).child(
                    jubbio_ui::Checkbox::new(SharedString::from(format!("{consent_id}-box")), consent)
                        .accent()
                        .on_change(cx.listener(move |this, _: &bool, _, cx| {
                            cx.stop_propagation();
                            this.toggle_review_consent(request, kind, cx)
                        })),
                ),
            )
            .child(hint(tr("profileShare.consent")).text_color(Theme::text_secondary()))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_review_consent(request, kind, cx)));
        let submit = submit_key(submit_id, allowed).when(allowed, |button| {
            button.on_click(cx.listener(move |this, _, _, cx| {
                if this.sharing_response_visible(request) {
                    this.profile_share_request(if identity { Request::Identity } else { Request::Apply }, cx);
                }
            }))
        });
        divider()
            .mt(px(12.))
            .pt(px(12.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .children(source)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_end()
                    .gap(px(12.))
                    .child(consent)
                    .child(submit),
            )
            .into_any_element()
    }

    fn toggle_review_consent(&mut self, request: u64, kind: ReviewKind, cx: &mut Context<Self>) {
        if !self.sharing_response_visible(request) {
            return;
        }
        if kind == ReviewKind::Identity {
            self.toggle_identity_consent(cx);
            return;
        }
        self.edit_sharing(
            |form| {
                if form.expanded == Some(ReviewKind::Domain) {
                    form.consent = !form.consent;
                }
            },
            cx,
        );
    }

    /// Which of the saved sites the domain application is about. Another site needs a new consent.
    fn site_picker(&self, f: &Form, request: u64, cx: &mut Context<Self>) -> AnyElement {
        let mut select = crate::ui::Select::new("review-site", f.website().map(|url| SharedString::from(url.to_owned())))
            .full_width()
            .height(40.)
            .surface(alpha(Theme::surface_inset(), 0.6), Theme::border_strong());
        for url in f.original.websites() {
            select = select.option(url.to_owned(), url.to_owned());
        }
        let select = select.on_change(cx.listener(move |this, url: &SharedString, _, cx| {
            if !this.sharing_response_visible(request) {
                return;
            }
            this.edit_sharing(
                |form| {
                    let index = form.original.websites().position(|site| site == url.as_ref());
                    if let Some(index) = index.filter(|_| form.expanded == Some(ReviewKind::Domain)) {
                        form.website = index;
                        form.consent = false;
                    }
                },
                cx,
            )
        }));
        div().w_full().debug_selector(|| "review-site".into()).child(select).into_any_element()
    }
}

/// The code to publish on the proof page, with a copy key.
fn proof_code(copy_id: &'static str, id: &str, cx: &mut Context<HomeView>) -> AnyElement {
    let code = format!("jubbio-verification={id}");
    let ink = Theme::text_tertiary();
    div()
        .mt(px(12.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(hint(tr("profileShare.proofGuide")))
        .child(
            div()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(px(10.))
                .border_1()
                .border_flat()
                .border_color(Theme::border_default())
                .bg(alpha(Theme::surface_inset(), 0.5))
                .py(px(4.))
                .pr(px(4.))
                .pl(px(12.))
                .child(note(code.clone()).flex_1().line_height(px(16.)))
                .child(
                    clickable(key(copy_id, 32.))
                        .w(px(32.))
                        .px_0()
                        .rounded(px(8.))
                        .hover(|s| s.bg(Theme::surface_overlay()))
                        .child(icon(action_icons::COPY, 16., ink))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(code.clone()));
                            this.toast(crate::auth::ToastKind::Success, tr("common.copied").as_ref(), "", cx);
                        })),
                ),
        )
        .into_any_element()
}
