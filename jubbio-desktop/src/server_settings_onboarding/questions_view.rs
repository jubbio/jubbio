//! OnboardingSettings.tsx `ApplicationContent`, questions tab: the accordion list and the add card.
use super::*;
use crate::ui::{icon, Switch};

fn chevron(open: bool) -> gpui::Svg {
    let svg = icon("icons/lucide-chevron-right.svg", 16.0, Theme::text_tertiary());
    if open {
        svg.with_transformation(gpui::Transformation::rotate(gpui::percentage(0.125)))
    } else {
        svg
    }
}

fn field_label(key: &'static str) -> gpui::Div {
    div()
        .text_size(px(12.0))
        .font(crate::theme::inter(FontWeight::MEDIUM))
        .text_color(Theme::text_tertiary())
        .child(crate::i18n::tr(key))
}

/// A bordered h-9 text box around a `TextInput`.
fn input_box(input: &Entity<TextInput>, muted: bool) -> gpui::Div {
    div()
        .h(px(36.0))
        .px(px(12.0))
        .flex()
        .items_center()
        .rounded(px(10.0))
        .bg(alpha(Theme::surface_overlay(), 0.4))
        .border_1()
        .border_color(Theme::border_default())
        .text_color(if muted { Theme::text_muted() } else { Theme::text_primary() })
        .child(div().flex_1().min_w_0().child(input.clone()))
}

impl HomeView {
    /// Fields + required row (+ buttons) shared by the edit panel and the add panel.
    fn ss_question_form(&self, is_new: bool, cx: &mut Context<Self>) -> AnyElement {
        let os = self.server_settings.as_ref().unwrap().onboarding.as_ref().unwrap();
        let editor = os.question_editor.as_ref().unwrap();
        let busy = os.question_busy;
        let empty = editor.question.read(cx).text().trim().is_empty();
        let tr = crate::i18n::tr;
        let accent_button = |id: &'static str, label: SharedString, disabled: bool| {
            let base = div()
                .id(id)
                .h(px(36.0))
                .px(px(12.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(10.0))
                .bg(alpha(Theme::accent_primary(), 0.15))
                .border_1()
                .border_color(alpha(Theme::accent_primary(), 0.3))
                .text_size(px(14.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::accent_primary_text())
                .child(label);
            if disabled {
                base.opacity(0.4).cursor_not_allowed()
            } else {
                base.cursor_pointer().hover(|s| s.bg(alpha(Theme::accent_primary(), 0.25)))
            }
        };
        let mut form = div()
            .px(px(16.0))
            .pb(px(16.0))
            .pt(px(12.0))
            .border_t_1()
            .border_color(Theme::border_default())
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(field_label("serverSettings.onboarding.questionLabel"))
                    .child(input_box(&editor.question, false)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(field_label("serverSettings.onboarding.placeholderLabel"))
                    .child(input_box(&editor.placeholder, true)),
            )
            .child(
                div()
                    .id(if is_new { "ss-question-required-row-new" } else { "ss-question-required-row" })
                    .py(px(4.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(e) = this
                            .server_settings
                            .as_mut()
                            .and_then(|s| s.onboarding.as_mut())
                            .filter(|o| !o.question_busy)
                            .and_then(|o| o.question_editor.as_mut())
                        {
                            e.required = !e.required;
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(Theme::text_secondary())
                            .child(tr("serverSettings.onboarding.required")),
                    )
                    .child(Switch::new("ss-question-required", editor.required).disabled(busy)),
            );
        if is_new {
            form = form.child(
                accent_button(
                    "ss-question-add",
                    crate::i18n::tr("serverSettings.onboarding.addQuestion").into(),
                    empty || busy,
                )
                .w_full()
                .on_click(cx.listener(|this, _, _, cx| this.ss_question_commit(cx))),
            );
        } else {
            let id = editor.id.clone().unwrap_or_default();
            form = form.child(
                div()
                    .pt(px(4.0))
                    .flex()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("ss-question-delete")
                            .h(px(36.0))
                            .px(px(12.0))
                            .flex()
                            .items_center()
                            .rounded(px(10.0))
                            .bg(alpha(tw::red_500(), 0.1))
                            .border_1()
                            .border_color(alpha(tw::red_500(), 0.2))
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(tw::red_300())
                            .cursor_pointer()
                            .hover(|s| s.bg(alpha(tw::red_500(), 0.2)))
                            .child(crate::i18n::tr("serverSettings.onboarding.deleteQuestion"))
                            .on_click(cx.listener(move |this, _, _, cx| this.ss_question_delete(id.clone(), cx))),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("ss-question-cancel")
                            .h(px(36.0))
                            .px(px(12.0))
                            .flex()
                            .items_center()
                            .rounded(px(10.0))
                            .bg(alpha(Theme::surface_inset(), 0.4))
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .cursor_pointer()
                            .hover(|s| s.bg(Theme::interactive_muted()))
                            .child(crate::i18n::tr("serverSettings.onboarding.cancelEdit"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(os) = this.server_settings.as_mut().and_then(|s| s.onboarding.as_mut()) {
                                    os.question_editor = None;
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        accent_button(
                            "ss-question-save",
                            crate::i18n::tr("serverSettings.onboarding.saveEdit").into(),
                            empty || busy,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.ss_question_commit(cx))),
                    ),
            );
        }
        form.into_any_element()
    }

    pub(crate) fn ss_onboarding_questions(&self, cx: &mut Context<Self>) -> AnyElement {
        let os = self.server_settings.as_ref().unwrap().onboarding.as_ref().unwrap();
        let tr = crate::i18n::tr;
        let rows = os.questions.clone().unwrap_or_default();
        let adding = os.question_editor.as_ref().is_some_and(|e| e.id.is_none());
        let mut page = div().flex().flex_col().gap(px(12.0));

        if !rows.is_empty() {
            let mut list = div()
                .rounded(px(14.0))
                .bg(alpha(Theme::surface_overlay(), 0.4))
                .border_1()
                .border_color(Theme::border_default())
                .overflow_hidden()
                .flex()
                .flex_col();
            let count = rows.len();
            for (index, question) in rows.iter().enumerate() {
                let q = question.clone();
                let editing = os.question_editor.as_ref().is_some_and(|e| e.id.as_ref() == Some(&q.id));
                let sub = match question.placeholder.as_deref().filter(|p| !p.is_empty()) {
                    Some(placeholder) => format!("↳ {placeholder}"),
                    None if question.required => tr("serverSettings.onboarding.required").to_owned(),
                    None => crate::i18n::tr("serverSettings.onboarding.optional").to_owned(),
                };
                let mut item = div().flex().flex_col();
                if index + 1 != count {
                    item = item.border_b_1().border_color(Theme::border_default());
                }
                item = item.child(
                    div()
                        .id(SharedString::from(format!("ss-question-{}", q.id)))
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .px(px(16.0))
                        .py(px(12.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.5)))
                        .child(
                            div()
                                .size(px(32.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(10.0))
                                .bg(alpha(Theme::surface_overlay(), 0.7))
                                .text_size(px(12.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::text_secondary())
                                .child((index + 1).to_string()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(15.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(Theme::text_secondary())
                                        .child(SharedString::from(question.question.clone())),
                                )
                                .child(
                                    div()
                                        .mt(px(2.0))
                                        .truncate()
                                        .text_size(px(13.0))
                                        .text_color(Theme::text_tertiary())
                                        .child(SharedString::from(sub)),
                                ),
                        )
                        .when(question.required, |row| {
                            row.child(
                                div()
                                    .flex_none()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(alpha(tw::amber_500(), 0.1))
                                    .text_size(px(10.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(tw::amber_500())
                                    .child(tr("serverSettings.onboarding.required")),
                            )
                        })
                        .child(div().flex_none().child(chevron(editing)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let same = this
                                .server_settings
                                .as_ref()
                                .and_then(|s| s.onboarding.as_ref())
                                .and_then(|o| o.question_editor.as_ref())
                                .is_some_and(|e| e.id.as_ref() == Some(&q.id));
                            if same {
                                if let Some(os) = this.server_settings.as_mut().and_then(|s| s.onboarding.as_mut()) {
                                    os.question_editor = None;
                                    cx.notify();
                                }
                            } else {
                                this.ss_question_edit(Some(q.clone()), window, cx);
                            }
                        })),
                );
                if editing {
                    item = item.child(self.ss_question_form(false, cx));
                }
                list = list.child(item);
            }
            page = page.child(list);
        } else if !adding {
            page = page.child(
                div()
                    .py(px(40.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .text_center()
                    .child(
                        div()
                            .mb(px(12.0))
                            .size(px(48.0))
                            .rounded(px(14.0))
                            .bg(alpha(Theme::surface_inset(), 0.4))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon("icons/solar-document-add-bold-duotone.svg", 24.0, Theme::text_muted())),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(Theme::text_muted())
                            .child(crate::i18n::tr("serverSettings.onboarding.noQuestions")),
                    )
                    .child(
                        div()
                            .mt(px(2.0))
                            .text_size(px(12.0))
                            .text_color(alpha(Theme::text_muted(), 0.7))
                            .child(crate::i18n::tr("serverSettings.onboarding.noQuestionsDesc")),
                    ),
            );
        }

        if rows.len() < 5 {
            let mut card = div()
                .rounded(px(14.0))
                .bg(alpha(Theme::surface_overlay(), 0.4))
                .border_1()
                .border_color(Theme::border_default())
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(
                    div()
                        .id("ss-question-new")
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .px(px(16.0))
                        .py(px(12.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.5)))
                        .child(
                            div()
                                .size(px(32.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(10.0))
                                .bg(alpha(Theme::accent_primary(), 0.1))
                                .child(icon("icons/lucide-plus.svg", 16.0, Theme::accent_primary_text())),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(Theme::text_secondary())
                                        .child(tr("serverSettings.onboarding.newQuestion")),
                                )
                                .child(
                                    div().mt(px(2.0)).text_size(px(13.0)).text_color(Theme::text_tertiary()).child(
                                        SharedString::from(format!(
                                            "{}/5 {}",
                                            rows.len(),
                                            crate::i18n::tr("serverSettings.onboarding.questionsCount")
                                        )),
                                    ),
                                ),
                        )
                        .child(div().flex_none().child(chevron(adding)))
                        .on_click(cx.listener(|this, _, window, cx| {
                            let open = this
                                .server_settings
                                .as_ref()
                                .and_then(|s| s.onboarding.as_ref())
                                .and_then(|o| o.question_editor.as_ref())
                                .is_some_and(|e| e.id.is_none());
                            if open {
                                if let Some(os) = this.server_settings.as_mut().and_then(|s| s.onboarding.as_mut()) {
                                    os.question_editor = None;
                                    cx.notify();
                                }
                            } else {
                                this.ss_question_edit(None, window, cx);
                            }
                        })),
                );
            if adding {
                card = card.child(self.ss_question_form(true, cx));
            }
            page = page.child(card);
        } else {
            page = page.child(
                div()
                    .px(px(12.0))
                    .py(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .rounded(px(10.0))
                    .bg(alpha(tw::amber_500(), 0.05))
                    .border_1()
                    .border_color(alpha(tw::amber_500(), 0.1))
                    .child(icon("icons/solar-info-circle-bold-duotone.svg", 16.0, tw::amber_500()))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(tw::amber_400())
                            .child(tr("serverSettings.onboarding.maxQuestionsReached")),
                    ),
            );
        }
        page.into_any_element()
    }
}
