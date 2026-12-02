//! Onboarding / join-method settings tab
//! (`components/app/server/settings/OnboardingSettings.tsx`).
//!
//! Picks the guild's join method — invite-only, application, or discoverable — and saves it
//! (`update_general_settings_json` with `is_discoverable` + `join_method`). For the application
//! method, an application-questions editor lists, adds and removes the questions newcomers answer
//! (backed by the application-question REST).
//!
//! Application review reuses guild_actions/applications; questions and discovery use their shared
//! native controls. Requests are scoped to the guild and settings instance.
use crate::home::HomeView;
use crate::input::{Edited, TextInput};
use crate::rest::guilds::ApplicationQuestion;
use crate::theme::{alpha, tw, Theme};
use crate::ui::icon;
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString, Window};

mod questions;
mod questions_view;

const METHODS: &[(&str, &str, &str)] = &[
    (
        "invite_only",
        "icons/solar-lock-bold-duotone.svg",
        "serverSettings.onboarding.inviteOnly",
    ),
    (
        "application",
        "icons/solar-file-check-bold-duotone.svg",
        "serverSettings.onboarding.application",
    ),
    (
        "discoverable",
        "icons/solar-compass-bold-duotone.svg",
        "serverSettings.onboarding.discoverable",
    ),
];

pub struct OnboardingState {
    pub loaded: bool,
    pub error: Option<String>,
    pub request: u64,
    pub question_editor: Option<questions::QuestionEditor>,
    pub question_busy: bool,
    pub deleting_question: Option<String>,
    pub method: &'static str,
    pub base_method: &'static str,
    pub questions: Option<Vec<ApplicationQuestion>>,
    pub saving: bool,
}

impl OnboardingState {
    fn dirty(&self) -> bool {
        self.method != self.base_method
    }
}

fn method_from(is_discoverable: bool, join_method: Option<&str>) -> &'static str {
    if is_discoverable {
        "discoverable"
    } else if join_method == Some("application") {
        "application"
    } else {
        "invite_only"
    }
}

impl HomeView {
    pub(crate) fn bench_application_questions(&mut self, cx: &mut Context<Self>) {
        self.ss_onboarding_ensure_loaded(cx);
        let state = self.server_settings.as_mut().unwrap().onboarding.as_mut().unwrap();
        state.request = crate::navigation::next_request_epoch();
        state.loaded = true;
        state.method = "application";
        state.base_method = "application";
        state.questions = Some(vec![ApplicationQuestion {
            id: "qa-question".into(), guild_id: "qa-guild".into(),
            question: "Topluluğa nasıl katkı sağlamak istersin?".into(), required: true,
            ..Default::default()
        }]);
    }

    pub(crate) fn bench_application_question_editor(&mut self, cx: &mut Context<Self>) {
        self.bench_application_questions(cx);
        let state = self.server_settings.as_mut().unwrap().onboarding.as_mut().unwrap();
        state.question_editor = Some(questions::QuestionEditor {
            id: Some("qa-question".into()),
            question: crate::bench::settings::text("Topluluğa nasıl katkı sağlamak istersin?", cx),
            placeholder: crate::bench::settings::text("İlgi alanların", cx),
            required: true,
        });
    }

    pub(crate) fn ss_onboarding_ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self
            .server_settings
            .as_ref()
            .and_then(|s| s.onboarding.as_ref())
            .is_some()
        {
            return;
        }
        if let Some(ss) = self.server_settings.as_mut() {
            ss.onboarding = Some(OnboardingState {
                loaded: false,
                error: None,
                request: 0,
                question_editor: None,
                question_busy: false,
                deleting_question: None,
                method: "invite_only",
                base_method: "invite_only",
                questions: None,
                saving: false,
            });
        }
        let guild_id = self
            .server_settings
            .as_ref()
            .map(|s| s.guild_id.clone())
            .unwrap_or_default();
        self.ss_load_onboarding(guild_id, cx);
    }

    fn ss_load_onboarding(&mut self, guild: String, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_mut().filter(|s| s.guild_id == guild) else {
            return;
        };
        let instance = state.instance;
        let Some(os) = state.onboarding.as_mut() else { return };
        os.loaded = false;
        os.error = None;
        os.request = crate::navigation::next_request_epoch();
        let request = os.request;
        let target = guild.clone();
        self.run_in_background(
            move |api| {
                let settings = crate::rest::guilds::get_guild_general_settings(&api, &target)?;
                let questions = crate::rest::guilds::get_application_questions(&api, &target)?;
                Ok((settings, questions))
            },
            move |this, result, cx| {
                let Some(os) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.onboarding.as_mut())
                    .filter(|o| o.request == request)
                else {
                    return;
                };
                os.loaded = true;
                match result {
                    Ok((settings, questions)) => {
                        os.method = method_from(settings.is_discoverable, settings.join_method.as_deref());
                        os.base_method = os.method;
                        let mut rows = questions.questions;
                        rows.sort_by_key(|q| q.position);
                        os.questions = Some(rows);
                    }
                    Err(error) => os.error = Some(error.message),
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(crate) fn ss_onboarding_save(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        if !self.resolved_guild_access(&guild).has(crate::permissions::MANAGE_GUILD) {
            return;
        }
        let Some(os) = self
            .server_settings
            .as_mut()
            .and_then(|s| s.onboarding.as_mut())
            .filter(|o| !o.saving && o.dirty())
        else {
            return;
        };
        let method = os.method;
        os.saving = true;
        let mut payload =
            std::collections::HashMap::from([("is_discoverable".into(), serde_json::json!(method == "discoverable"))]);
        if method != "discoverable" {
            payload.insert("join_method".into(), serde_json::json!(method));
        }
        let target = guild.clone();
        self.run_in_background(
            move |api| crate::rest::guilds::update_general_settings_json(&api, &target, &payload),
            move |this, result, cx| {
                let Some(os) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.onboarding.as_mut())
                else {
                    return;
                };
                os.saving = false;
                match result {
                    Ok(_) => os.base_method = method,
                    Err(error) => this.toast(crate::auth::ToastKind::Error, &error.message, "", cx),
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn ss_onboarding_reset(&mut self, cx: &mut Context<Self>) {
        if let Some(os) = self.server_settings.as_mut().and_then(|s| s.onboarding.as_mut()) {
            os.method = os.base_method;
            cx.notify();
        }
    }

    pub(crate) fn ss_onboarding_dirty(&self) -> bool {
        self.server_settings
            .as_ref()
            .and_then(|s| s.onboarding.as_ref())
            .map(|o| o.loaded && o.dirty())
            .unwrap_or(false)
    }
    pub(crate) fn ss_onboarding_saving(&self) -> bool {
        self.server_settings
            .as_ref()
            .and_then(|s| s.onboarding.as_ref())
            .map(|o| o.saving || o.question_busy)
            .unwrap_or(false)
    }

    // -----------------------------------------------------------------------
    // Rendering.
    // -----------------------------------------------------------------------

    pub(crate) fn ss_onboarding(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.ss_onboarding_ensure_loaded(cx);
        let os = self
            .server_settings
            .as_ref()
            .and_then(|s| s.onboarding.as_ref())
            .expect("onboarding");
        if !os.loaded {
            return div()
                .py(px(64.0))
                .flex()
                .justify_center()
                .child(crate::ui::spinner("ss-onb-load", 32.0, Theme::accent_primary()))
                .into_any_element();
        }
        if let Some(error) = &os.error {
            return div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(error.clone())
                .child(
                    crate::ui::Button::new("ss-onboarding-retry", crate::i18n::tr("common.retry")).on_click(
                        cx.listener(|this, _, _, cx| {
                            if let Some(guild) = this.server_settings.as_ref().map(|s| s.guild_id.clone()) {
                                this.ss_load_onboarding(guild, cx);
                            }
                        }),
                    ),
                )
                .into_any_element();
        }
        let method = os.method;
        let tr = crate::i18n::tr;
        let wide = self.viewport_w >= 640.0;

        // Method selector segmented control.
        let mut selector = div()
            .flex()
            .gap(px(8.0))
            .p(px(4.0))
            .rounded(px(14.0))
            .bg(alpha(Theme::surface_overlay(), 0.4))
            .border_1()
            .border_color(Theme::border_default());
        for (id, icon_path, label_key) in METHODS {
            let active = method == *id;
            let id = *id;
            selector = selector.child(
                div()
                    .id(SharedString::from(format!("ss-onb-m-{id}")))
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(10.0))
                    .border_1()
                    .cursor_pointer()
                    .when(active, |d| {
                        d.bg(Theme::accent_subtle())
                            .border_color(alpha(Theme::accent_primary(), 0.3))
                            .text_color(Theme::accent_primary_text())
                            .shadow_sm()
                    })
                    .when(!active, |d| {
                        d.border_color(gpui::rgba(0x00000000)).text_color(Theme::text_tertiary()).hover(|s| {
                            s.text_color(Theme::text_secondary()).bg(alpha(Theme::surface_inset(), 0.4))
                        })
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(os) = this.server_settings.as_mut().and_then(|s| s.onboarding.as_mut()).filter(|o| !o.saving && !o.question_busy) {
                            os.method = id;
                            cx.notify();
                        }
                    }))
                    .child(icon(icon_path, 16.0, if active { Theme::accent_primary_text() } else { Theme::text_tertiary() }))
                    .when(wide, |d| {
                        d.child(
                            div()
                                .text_size(px(14.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .child(SharedString::from(tr(label_key))),
                        )
                    }),
            );
        }

        // the active method's one-line description
        let (active_icon, active_desc) = match method {
            "application" => ("icons/solar-file-check-bold-duotone.svg", tr("serverSettings.onboarding.applicationDesc")),
            "discoverable" => ("icons/solar-compass-bold-duotone.svg", tr("serverSettings.onboarding.discoverableDesc")),
            _ => ("icons/solar-lock-bold-duotone.svg", tr("serverSettings.onboarding.inviteOnlyDesc")),
        };
        let description = div()
            .rounded(px(14.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_raised(), 0.3))
            .px(px(16.0))
            .py(px(12.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .text_size(px(14.0))
            .text_color(Theme::text_secondary())
            .child(icon(active_icon, 16.0, Theme::text_tertiary()))
            .child(SharedString::from(active_desc));

        let show_applications = self.server_settings.as_ref().is_some_and(|s| s.applications_open);
        let content = match if show_applications { "application" } else { method } {
            "application" => self.ss_onboarding_application(cx),
            "discoverable" => self.ss_discovery(cx),
            _ => div()
                .flex()
                .flex_col()
                .items_center()
                .py(px(40.0))
                .text_center()
                .child(
                    div()
                        .mb(px(16.0))
                        .size(px(56.0))
                        .rounded(px(16.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(alpha(Theme::surface_overlay(), 0.6))
                        .border_1()
                        .border_color(Theme::border_default())
                        .child(icon("icons/solar-lock-bold-duotone.svg", 24.0, Theme::text_tertiary())),
                )
                .child(
                    div()
                        .mb(px(4.0))
                        .text_size(px(14.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_secondary())
                        .child(SharedString::from(tr("serverSettings.onboarding.inviteOnly"))),
                )
                .child(
                    div()
                        .max_w(px(384.0))
                        .text_size(px(12.0))
                        .text_color(Theme::text_muted())
                        .child(SharedString::from(tr("serverSettings.onboarding.inviteOnlyInfo"))),
                )
                .into_any_element(),
        };

        div()
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(
                div()
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_secondary())
                            .child(SharedString::from(tr("serverSettings.onboarding.joinMethod"))),
                    )
                    .child(
                        div()
                            .mt(px(2.0))
                            .text_size(px(14.0))
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(tr("serverSettings.onboarding.joinMethodDesc"))),
                    ),
            )
            .child(selector)
            .child(description)
            .child(div().mt(px(8.0)).child(content))
            .into_any_element()
    }
}
