use super::*;

mod links;
mod reviews;

use reviews::ReviewKind;

const SETTINGS: &str = "/api/v1/auth/me/sharing";
const DOMAIN: &str = "/api/v1/auth/me/profile-review/domain";

#[derive(Clone, Copy, PartialEq, Eq)]
struct EditorScope {
    user: i64,
    generation: u64,
    tab: u64,
}

#[derive(Default)]
pub(crate) struct SharingEditor {
    scope: Option<EditorScope>,
    request: u64,
    pending: bool,
    failure: bool,
    /// A write did not go through; the page keeps showing what it had.
    write_failed: bool,
    /// The running request is the save bar's.
    saving: bool,
    form: Option<Form>,
    requirements_open: bool,
}

impl SharingEditor {
    pub(crate) fn dirty(&self) -> bool {
        self.form.as_ref().is_some_and(|form| form.draft != form.original)
    }

    pub(crate) fn saving(&self) -> bool {
        self.pending && self.saving
    }

    pub(crate) fn revert(&mut self) {
        if self.pending {
            return;
        }
        if let Some(form) = self.form.as_mut() {
            form.draft = form.original.clone();
        }
        self.write_failed = false;
    }
}

struct Form {
    original: Preferences,
    draft: Preferences,
    editing: Option<usize>,
    url: Entity<TextInput>,
    preview: SitePreview,
    link_visible: bool,
    confirm_remove: bool,
    website: usize,
    expanded: Option<ReviewKind>,
    email_verified: bool,
    consent: bool,
    review: Option<Value>,
    identity: crate::account_suggestions::Identity,
}

fn field(placeholder: &'static str, existing: &str, limit: usize, cx: &mut Context<HomeView>) -> Entity<TextInput> {
    let input = cx.new(|cx| {
        let mut i = TextInput::new(placeholder, false, cx).with_max_len(limit);
        i.set_text(existing, cx);
        i
    });
    cx.subscribe(&input, |this, input, _: &crate::input::Edited, cx| {
        this.edit_sharing(
            |form| {
                if form.url == input {
                    form.confirm_remove = false;
                }
            },
            cx,
        );
    })
    .detach();
    cx.subscribe(&input, |this, input, _: &crate::input::Submit, cx| {
        if this
            .settings
            .as_ref()
            .and_then(|s| s.sharing.form.as_ref())
            .is_some_and(|f| f.url == input)
        {
            this.profile_share_request(Request::Link(false), cx);
        }
    })
    .detach();
    cx.subscribe(&input, |this, input, _: &crate::input::Cancel, cx| {
        if let Some(ui) = this
            .settings
            .as_ref()
            .map(|s| &s.sharing)
            .filter(|s| s.form.as_ref().is_some_and(|f| f.url == input && f.editing.is_some()))
        {
            this.manage_site(ui.request, None, cx);
        }
    })
    .detach();
    input
}

impl Form {
    fn load(data: &Value, cx: &mut Context<HomeView>) -> Option<Self> {
        let original = Preferences::parse(data)?;
        let review = data["reviews"]
            .as_array()?
            .iter()
            .find(|r| r["kind"] == "domain")
            .cloned();
        let form = Self {
            draft: original.clone(),
            original,
            editing: None,
            url: field("https://…", "", 320, cx),
            preview: SitePreview::default(),
            link_visible: false,
            confirm_remove: false,
            website: 0,
            expanded: None,
            email_verified: data["domainEligible"] != false,
            consent: false,
            identity: crate::account_suggestions::Identity::load(data, cx),
            review,
        };
        // An open page becomes eligible without a manual refresh. The permission
        // is re-evaluated on submission even if a timer is delayed.
        for kind in [ReviewKind::Domain, ReviewKind::Identity] {
            if let ReviewAccess::Wait(retry) = form.access(kind) {
                let delay = (retry - chrono::Utc::now()).to_std().unwrap_or_default();
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(delay + Duration::from_millis(50)).await;
                    let _ = this.update(cx, |_, cx| cx.notify());
                })
                .detach();
            }
        }
        Some(form)
    }
    fn website(&self) -> Option<&str> {
        self.original.websites().nth(self.website)
    }
}

#[derive(Clone, Copy)]
enum Request {
    Load,
    Save,
    Link(bool),
    Apply,
    Withdraw,
    Identity,
}
fn note(label: impl Into<SharedString>) -> gpui::Div {
    div()
        .min_w_0()
        .whitespace_normal()
        .text_size(px(12.0))
        .line_height(px(18.0))
        .text_color(Theme::text_secondary())
        .child(label.into())
}

impl HomeView {
    fn sharing_scope(&self) -> Option<EditorScope> {
        let settings = self.settings.as_ref()?;
        let user = self.data()?.me.id;
        (user > 0 && settings.active == crate::user_settings::Tab::Connections).then_some(EditorScope {
            user,
            generation: self.realtime.generation,
            tab: settings.fetch_epoch,
        })
    }

    pub(crate) fn sharing_response_visible(&self, request: u64) -> bool {
        let Some(scope) = self.sharing_scope() else {
            return false;
        };
        self.settings.as_ref().is_some_and(|state| {
            let ui = &state.sharing;
            ui.scope == Some(scope) && ui.request == request && !ui.pending && !ui.failure && ui.form.is_some()
        })
    }

    pub(crate) fn reset_identity_consent(&mut self, input: &Entity<TextInput>, cx: &mut Context<Self>) {
        self.edit_sharing(
            |form| {
                if form.identity.owns_input(input) {
                    form.identity.consent = false;
                }
            },
            cx,
        );
    }

    pub(crate) fn submit_identity_proof(&mut self, input: &Entity<TextInput>, cx: &mut Context<Self>) {
        if self
            .settings
            .as_ref()
            .and_then(|s| s.sharing.form.as_ref())
            .is_some_and(|form| form.expanded == Some(ReviewKind::Identity) && form.identity.owns_input(input))
        {
            self.send_identity_review(cx);
        }
    }

    pub(crate) fn toggle_identity_consent(&mut self, cx: &mut Context<Self>) {
        self.edit_sharing(
            |form| {
                if form.expanded == Some(ReviewKind::Identity) {
                    form.identity.consent = !form.identity.consent;
                }
            },
            cx,
        );
    }
    pub(crate) fn send_identity_review(&mut self, cx: &mut Context<Self>) {
        self.profile_share_request(Request::Identity, cx);
    }

    pub(crate) fn load_profile_sharing(&mut self, cx: &mut Context<Self>) {
        self.profile_share_request(Request::Load, cx)
    }

    fn profile_share_request(&mut self, change: Request, cx: &mut Context<Self>) {
        if !matches!(change, Request::Load)
            && !self.guard_moderation(crate::moderation_ui::Action::ProfileEdit, None, cx)
        {
            return;
        }
        let Some(scope) = self.sharing_scope() else {
            return;
        };
        let Some(ui) = self.settings.as_ref().map(|s| &s.sharing) else {
            return;
        };
        if (ui.scope == Some(scope) && ui.pending)
            || (!matches!(change, Request::Load) && !self.sharing_response_visible(ui.request))
        {
            return;
        }
        let (method, path, body) = match change {
            Request::Load => (Method::GET, SETTINGS.to_owned(), None),
            Request::Identity => {
                let Some(form) = ui.form.as_ref() else { return };
                if form.identity.access() != ReviewAccess::Active && form.expanded != Some(ReviewKind::Identity) {
                    return;
                }
                let Some(request) = form.identity.request(form.draft != form.original, cx) else {
                    return;
                };
                request
            }
            Request::Save => {
                let Some(form) = ui.form.as_ref() else { return };
                if form.draft == form.original {
                    return;
                }
                let Some(body) = form.draft.request() else { return };
                (Method::PUT, SETTINGS.to_owned(), Some(body))
            }
            Request::Link(remove) => {
                let Some(form) = ui.form.as_ref() else { return };
                let Some(body) = form.link_payload(remove, cx) else {
                    return;
                };
                (Method::PUT, SETTINGS.to_owned(), Some(body))
            }
            Request::Apply | Request::Withdraw => {
                let Some(form) = ui.form.as_ref() else { return };
                if form.draft != form.original {
                    return;
                }
                if matches!(change, Request::Apply) {
                    if !form.can_apply_domain() {
                        return;
                    }
                    (
                        Method::POST,
                        DOMAIN.to_owned(),
                        Some(json!({"consent":true,"website":form.website()})),
                    )
                } else {
                    let Some(path) = form
                        .review
                        .as_ref()
                        .and_then(|r| crate::account_suggestions::Identity::cancel_path("domain", r))
                    else {
                        return;
                    };
                    (Method::DELETE, path, None)
                }
            }
        };
        let request = self.profile_suggestions.next();
        let ui = &mut self.settings.as_mut().unwrap().sharing;
        let activity_draft = ui
            .form
            .as_ref()
            .filter(|f| matches!(change, Request::Link(_)) && f.draft != f.original)
            .map(|f| (f.draft.history, f.draft.seen));
        // While a write runs the page keeps its rows; nothing on them answers until the new snapshot arrives.
        if matches!(change, Request::Load) {
            ui.form = None;
        }
        ui.scope = Some(scope);
        ui.request = request;
        ui.pending = true;
        ui.failure = false;
        ui.write_failed = false;
        ui.saving = matches!(change, Request::Save);
        self.run_in_background(
            move |api| api.silent_json::<Value>(method, &path, body.as_ref()),
            move |this, result, cx| {
                if this.sharing_scope() != Some(scope) {
                    return;
                }
                let Some(ui) = this
                    .settings
                    .as_mut()
                    .map(|s| &mut s.sharing)
                    .filter(|ui| ui.request == request && ui.scope == Some(scope))
                else {
                    return;
                };
                ui.pending = false;
                if !matches!(change, Request::Load) && result.as_ref().is_err_and(|e| e.status == Some(409)) {
                    this.load_profile_sharing(cx);
                    if let Some(state) = this.settings.as_mut() {
                        // A replaced application only needs the new state, as on the web.
                        state.sharing.write_failed = matches!(change, Request::Save | Request::Link(_));
                    }
                    return;
                }
                if let Some(mut form) = result.ok().and_then(|v| Form::load(&v, cx)) {
                    if let Some((history, seen)) = activity_draft.filter(|_| !form.original.restricted) {
                        form.draft.history = history;
                        form.draft.seen = seen;
                    }
                    ui.form = Some(form);
                    if !matches!(change, Request::Load) {
                        this.forget_profile_card(scope.user);
                        this.profile_suggestions.reported = None;
                        this.record_profile_activity(cx);
                    }
                } else if matches!(change, Request::Load) {
                    ui.failure = true;
                } else {
                    ui.write_failed = true;
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    fn edit_sharing(&mut self, change: impl FnOnce(&mut Form), cx: &mut Context<Self>) {
        let Some(scope) = self.sharing_scope() else { return };
        let Some(ui) = self
            .settings
            .as_mut()
            .map(|s| &mut s.sharing)
            .filter(|e| e.scope == Some(scope) && !e.pending && !e.failure)
        else {
            return;
        };
        if let Some(f) = &mut ui.form {
            change(f);
            ui.write_failed = false;
            cx.notify();
        }
    }

    /// Whether the link being edited shows on the public profile.
    fn link_switch(&self, checked: bool, cx: &mut Context<Self>) -> AnyElement {
        let request = self.settings.as_ref().map_or(0, |s| s.sharing.request);
        self.settings_toggle_row(
            "sharing-visible",
            crate::ui::action_icons::PREVIEW,
            tr("profileShare.publish"),
            "".into(),
            checked,
            false,
            move |this, cx| {
                if this.sharing_response_visible(request) {
                    this.edit_sharing(|form| form.link_visible = !checked, cx)
                }
            },
            cx,
        )
    }

    /// The page's save bar stores the two activity switches; links and applications have their own buttons.
    pub(crate) fn save_profile_sharing(&mut self, cx: &mut Context<Self>) {
        self.profile_share_request(Request::Save, cx);
    }

    /// Everything under the account lists: nothing until the first answer, like the web.
    pub(crate) fn profile_sharing_settings(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(ui) = self.settings.as_ref().map(|s| &s.sharing) else {
            return Vec::new();
        };
        let mut page = Vec::new();
        if ui.failure || ui.write_failed {
            page.push(reload_notice(cx));
        }
        let Some(f) = ui.form.as_ref().filter(|_| ui.scope.is_some() && ui.scope == self.sharing_scope()) else {
            return page;
        };
        let request = ui.request;
        let values = &f.draft;
        let activity = crate::user_settings::connection_surface()
            .child(self.activity_switch("sharing-history", values.history, values.restricted, true, cx))
            .child(divider().child(self.activity_switch(
                "sharing-seen",
                values.seen,
                values.restricted,
                false,
                cx,
            )))
            .when(values.restricted, |card| {
                card.child(
                    divider()
                        .px(px(16.))
                        .py(px(12.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(crate::ui::icon(crate::ui::action_icons::LOCK, 16., Theme::text_tertiary()).flex_none())
                        .child(hint(tr("profileShare.restricted"))),
                )
            });
        page.push(separator());
        page.push(
            div()
                .child(
                    crate::ui::SectionHeader::new(tr("profileShare.title"))
                        .icon(crate::ui::action_icons::PREVIEW)
                        .mb(20.)
                        .element(),
                )
                .child(activity)
                .into_any_element(),
        );
        page.push(separator());
        page.push(self.reviews_section(f, ui.requirements_open, request, cx));
        page
    }

    /// One row of the activity card (`Preference`): the change waits in the draft for the save bar.
    fn activity_switch(
        &self,
        id: &'static str,
        checked: bool,
        disabled: bool,
        history: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let request = self.settings.as_ref().map_or(0, |s| s.sharing.request);
        let (title, description, icon) = if history {
            ("profileShare.historyTitle", "profileShare.history", "icons/solar-gamepad-bold.svg")
        } else {
            ("profileShare.lastSeenTitle", "profileShare.lastSeen", crate::ui::action_icons::DURATION)
        };
        jubbio_ui::SwitchCard::new(id, tr(title), checked)
            .description(tr(description))
            .icon_tile(icon, Theme::text_secondary(), Theme::surface_inset(), 32.)
            .row()
            .roomy()
            .corners(history, !history && !disabled)
            .disabled(disabled)
            .on_toggle(cx.listener(move |this, _, _, cx| {
                if !this.sharing_response_visible(request) {
                    return;
                }
                this.edit_sharing(
                    |form| {
                        if form.draft.restricted {
                            return;
                        }
                        if history {
                            form.draft.history = !checked;
                        } else {
                            form.draft.seen = !checked;
                        }
                    },
                    cx,
                )
            }))
            .into_any_element()
    }
}

/// A card row with the web's `divide-y` line above it.
fn divider() -> gpui::Div {
    div().w_full().min_w_0().border_t_1().border_color(Theme::border_default())
}

fn separator() -> AnyElement {
    crate::ui::Separator::horizontal()
        .color(crate::theme::alpha(Theme::surface_overlay(), 0.7))
        .into_any_element()
}

/// `text-[13px] leading-5 text-text-tertiary`
fn hint(label: impl Into<SharedString>) -> gpui::Div {
    note(label)
        .text_size(px(13.))
        .line_height(px(20.))
        .text_color(Theme::text_tertiary())
}

/// The failed request in red, with the key that reads the settings again.
fn reload_notice(cx: &mut Context<HomeView>) -> AnyElement {
    let red = crate::theme::tw::red_500();
    div()
        .w_full()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.))
        .rounded(px(14.))
        .border_1()
        .border_color(crate::theme::alpha(red, 0.2))
        .bg(crate::theme::alpha(red, 0.05))
        .px(px(16.))
        .py(px(12.))
        .child(
            note(tr("profileShare.error"))
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(Theme::text_danger()),
        )
        .child(
            div().id("sharing-reload-target").debug_selector(|| "sharing-reload".into()).child(
                crate::ui::Button::new("sharing-reload", tr("profileShare.reload"))
                    .variant(crate::ui::ButtonVariant::Ghost)
                    .size(crate::ui::ButtonSize::Sm)
                    .on_click(cx.listener(|this, _, _, cx| this.load_profile_sharing(cx))),
            ),
        )
        .into_any_element()
}

#[cfg(debug_assertions)]
impl HomeView {
    pub(super) fn bench_profile_form(&mut self, case: &str, links: Value, cx: &mut Context<Self>) {
        let mut raw = json!({"links":links,"revision":1,"eligible":true,"reviews":[],"history":true,
            "lastSeen":true,"restricted":case == "restricted","domainEligible":case != "retry"});
        match case {
            "pending" => {
                raw["reviews"] = json!([
                    {"kind":"identity","id":"10000000-0000-4000-8000-000000000001","state":"pending","url":"https://example.org/deniz"},
                    {"kind":"domain","id":"10000000-0000-4000-8000-000000000002","state":"approved","url":"https://example.org"}
                ])
            }
            "retry" => {
                raw["reviews"] = json!([{"kind":"identity","state":"rejected",
                "retryAt":(chrono::Utc::now() + chrono::Duration::days(3)).to_rfc3339()}])
            }
            "domain" => {
                if let Some(sites) = raw["links"].as_array_mut() {
                    sites.push(json!({"provider":"website","url":"https://example.net/deniz","visible":true}));
                }
            }
            _ => {}
        }
        let mut form = Form::load(&raw, cx);
        if matches!(case, "identity" | "domain") {
            if let Some(f) = &mut form {
                f.expanded = Some(if case == "identity" {
                    ReviewKind::Identity
                } else {
                    ReviewKind::Domain
                });
            }
        }
        if case == "connections" {
            if let Some(f) = &mut form {
                f.url
                    .update(cx, |input, cx| input.set_text("https://example.net/profil", cx));
            }
        }
        let editor = SharingEditor {
            form,
            scope: self.sharing_scope(),
            request: self.profile_suggestions.next(),
            failure: case == "error",
            pending: case == "loading",
            ..Default::default()
        };
        if let Some(settings) = self.settings.as_mut() {
            settings.sharing = editor;
        }
    }
}
