use super::*;
use crate::profile_suggestions::{ReviewAccess, ReviewTarget, review_access, valid_proof};

/// Owned by the sharing form so identity review reuses the same owner/revision checks,
/// request result and data fetch as domain review.
pub(crate) struct Identity {
    eligible: bool,
    pub(crate) consent: bool,
    proof: Entity<TextInput>,
    review: Option<Value>,
}
impl Identity {
    pub(crate) fn load(raw: &Value, cx: &mut Context<HomeView>) -> Self {
        let proof = input("profileShare.proofUrl", 320, cx);
        cx.subscribe(&proof, |this, input, _: &crate::input::Edited, cx| {
            this.reset_identity_consent(&input, cx)
        })
        .detach();
        cx.subscribe(&proof, |this, input, _: &crate::input::Submit, cx| {
            this.submit_identity_proof(&input, cx)
        })
        .detach();
        Self {
            eligible: raw["eligible"] == true,
            consent: false,
            proof,
            review: raw["reviews"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|r| r["kind"] == "identity")
                .cloned(),
        }
    }
    pub(crate) fn review(&self) -> Option<&Value> {
        self.review.as_ref()
    }
    pub(crate) fn access(&self) -> ReviewAccess {
        review_access(
            self.review(),
            ReviewTarget::Identity {
                eligible: self.eligible,
            },
            chrono::Utc::now(),
        )
    }
    pub(crate) fn owns_input(&self, input: &Entity<TextInput>) -> bool {
        &self.proof == input
    }
    pub(crate) fn proof_field(&self) -> AnyElement {
        ProofField { input: self.proof.clone() }.into_any_element()
    }
    pub(crate) fn clear(&mut self, cx: &mut Context<HomeView>) {
        self.consent = false;
        self.proof.update(cx, |field, cx| field.set_text("", cx));
    }
    pub(crate) fn cancel_path(kind: &str, review: &Value) -> Option<String> {
        review_cancel_path(kind, review)
    }
    pub(crate) fn request(&self, dirty: bool, cx: &Context<HomeView>) -> Option<(Method, String, Option<Value>)> {
        const PATH: &str = "/api/v1/auth/me/profile-review/identity";
        if dirty {
            return None;
        }
        if self.access() == ReviewAccess::Active {
            return Some((
                Method::DELETE,
                review_cancel_path("identity", self.review.as_ref()?)?,
                None,
            ));
        }
        let proof = self.proof.read(cx).text();
        if self.access() != ReviewAccess::Ready || !valid_proof(proof) {
            return None;
        }
        let body = identity_proof(self.eligible, self.consent, dirty, proof)?;
        Some((Method::POST, PATH.to_owned(), Some(body)))
    }
}

/// The public proof link. A wrong link is pointed out once the field was left, not while it is being typed.
#[derive(gpui::IntoElement)]
struct ProofField {
    input: Entity<TextInput>,
}

impl gpui::RenderOnce for ProofField {
    fn render(self, window: &mut gpui::Window, cx: &mut gpui::App) -> impl IntoElement {
        let focused = self.input.read(cx).is_focused(window);
        // (had the focus on the last frame, was left once)
        let visit = window.use_keyed_state("identity-proof-visit", cx, |_, _| (false, false));
        let left = visit.update(cx, |visit, _| {
            *visit = (focused, visit.1 || (visit.0 && !focused));
            visit.1
        });
        let proof = self.input.read(cx).text();
        let invalid = left && !proof.trim().is_empty() && !valid_proof(proof);
        let target = self.input.clone();
        div()
            .w_full()
            .min_w_0()
            .debug_selector(|| "identity-proof-entry".into())
            .child(
                jubbio_ui::Input::new("identity-proof")
                    .height(40.)
                    .focused(focused)
                    .invalid(invalid)
                    .icon("icons/solar-link-bold-duotone.svg")
                    .on_press(move |_, window, cx| target.read(cx).focus(window))
                    .child(self.input)
                    .into_div()
                    .when(!focused, |field| field.bg(crate::theme::alpha(Theme::surface_inset(), 0.6))),
            )
            .when(invalid, |field| {
                field.child(
                    div()
                        .mt(px(8.))
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(Theme::text_danger())
                        .child(tr("profileShare.invalidLink")),
                )
            })
    }
}
