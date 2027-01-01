use crate::theme::{alpha, tw};
use crate::ui::{action_icons, icon, SimpleTooltip, SwitchSize};
use crate::{
    home::HomeView,
    i18n::tr,
    input::{Edited, TextInput},
    theme::Theme,
    ui::{Btn, Dialog, Select, Switch},
};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString, Window};

use super::suggestions::poll_wire::{group_message_matches, permitted, DURATIONS};
const SEND_POLLS: u64 = 1 << 50;

#[cfg(debug_assertions)]
mod bench;

pub(super) struct PollCreator {
    scope: (Option<String>, String),
    pub(super) pictures: super::suggestions::PollPictures,
    question: Entity<TextInput>,
    pub(super) answers: Vec<Entity<TextInput>>,
    duration: i64,
    options: [bool; 3],
    pub(super) request: u64,
    pub(super) busy: bool,
    focus_question: std::cell::Cell<bool>,
}

impl HomeView {
    pub(super) fn can_create_poll(&self) -> bool {
        self.open_scope().is_some_and(|(guild, channel)| {
            permitted(
                guild.as_deref(),
                self.message_channel_permission(SEND_POLLS),
                self.group_poll_channel(&channel),
                self.composer_is_restricted(),
            )
        })
    }

    fn poll_input(
        &self,
        placeholder: impl Into<SharedString>,
        limit: usize,
        cx: &mut Context<Self>,
    ) -> Entity<TextInput> {
        let placeholder = placeholder.into();
        let input = cx.new(|cx| {
            TextInput::new(placeholder, false, cx)
                .with_max_len(limit)
                .with_text_size(14.0)
                .with_multiline()
                .with_colors(Theme::text_primary(), Theme::text_tertiary())
        });
        cx.subscribe(&input, |_, _, _: &Edited, cx| cx.notify()).detach();
        input
    }

    fn poll_answer_input(&self, index: usize, cx: &mut Context<Self>) -> Entity<TextInput> {
        self.poll_input(format!("{} {}", tr("poll.option"), index + 1), 100, cx)
    }

    pub(super) fn open_poll_creator(&mut self, cx: &mut Context<Self>) {
        if !self.can_create_poll() {
            return;
        }
        let Some(scope) = self.open_scope() else { return };
        self.message_ui.poll_creator = Some(PollCreator {
            scope,
            pictures: Default::default(),
            question: self.poll_input(tr("poll.questionPlaceholder"), 300, cx),
            answers: vec![self.poll_answer_input(0, cx), self.poll_answer_input(1, cx)],
            duration: 1440,
            options: [false; 3],
            request: crate::navigation::next_request_epoch(),
            busy: false,
            focus_question: std::cell::Cell::new(true),
        });
        cx.notify();
    }

    pub(super) fn dismiss_poll_creator(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(creator) = &self.message_ui.poll_creator else {
            return false;
        };
        if !creator.busy {
            self.message_ui.poll_creator = None;
            cx.notify();
        }
        true
    }

    fn poll_payload(&self, creator: &PollCreator, cx: &Context<Self>) -> Option<serde_json::Value> {
        creator.pictures.payload(
            creator.question.read(cx).text(),
            &creator.answers,
            creator.duration,
            creator.options,
            cx,
        )
    }

    fn submit_poll(&mut self, cx: &mut Context<Self>) {
        if !self.can_create_poll() || self.composer_retry_remaining().is_some() {
            return;
        }
        let Some(creator) = self.message_ui.poll_creator.as_ref().filter(|creator| !creator.busy) else {
            return;
        };
        let scope = creator.scope.clone();
        if self.open_scope().as_ref() != Some(&scope) {
            return;
        }
        let Some(poll) = self.poll_payload(creator, cx) else {
            return;
        };
        let request = creator.request;
        if !self.guard_message_moderation(scope.0.as_deref(), cx) {
            return;
        }
        let origin = scope.clone();
        let generation = self.realtime.generation;
        if let Some(creator) = &mut self.message_ui.poll_creator {
            creator.busy = true;
        }
        self.run_in_background(
            move |api| super::suggestions::create_poll(&api, &scope, poll),
            move |this, result, cx| {
                if this.realtime.generation != generation {
                    return;
                }
                let same_dialog = this
                    .message_ui
                    .poll_creator
                    .as_ref()
                    .is_some_and(|creator| creator.request == request);
                match result {
                    Ok(message) => {
                        let matches = if origin.0.is_some() {
                            crate::wire::id(&message["channel_id"]).as_ref() == Some(&origin.1)
                        } else {
                            this.group_poll_channel(&origin.1) && group_message_matches(&message, &origin.1)
                        };
                        if matches {
                            if same_dialog {
                                this.message_ui.poll_creator = None;
                            }
                            this.apply(vec![crate::gateway::parse_event("message_created", message)], cx);
                        } else if same_dialog {
                            if let Some(creator) = &mut this.message_ui.poll_creator {
                                creator.busy = false;
                            }
                            this.toast(crate::auth::ToastKind::Error, tr("common.error"), "", cx);
                        }
                    }
                    Err(_) if same_dialog => {
                        if let Some(creator) = &mut this.message_ui.poll_creator {
                            creator.busy = false;
                        }
                    }
                    Err(_) => {}
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    /// `CreatePollDialog.tsx`.
    pub(super) fn poll_creator_layer(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let creator = self.message_ui.poll_creator.as_ref()?;
        if self.open_scope().as_ref() != Some(&creator.scope) || !self.can_create_poll() {
            return None;
        }
        if creator.focus_question.replace(false) {
            let view = cx.entity().downgrade();
            let question = creator.question.clone();
            window.on_next_frame(move |window, cx| {
                let Some(view) = view.upgrade() else { return };
                if view
                    .read(cx)
                    .message_ui
                    .poll_creator
                    .as_ref()
                    .is_some_and(|open| open.question == question)
                {
                    question.read(cx).focus(window);
                }
            });
        }
        let reason = creator.pictures.invalid_reason(
            creator.question.read(cx).text(), &creator.answers, creator.duration, cx,
        );
        let valid = reason.is_none() && self.composer_retry_remaining().is_none();
        let reason = reason.map(|key| SharedString::from(tr(key))).unwrap_or_default();
        let busy = creator.busy;
        let view = cx.entity();
        let width = (f32::from(window.viewport_size().width) - 32.).clamp(200., 500.);
        let compact = f32::from(window.viewport_size().width) < 640.;
        let short = f32::from(window.viewport_size().height) <= 480.;
        let inset = if compact { 16. } else { 20. };
        let content_width = width - 2. * inset;
        let measured = |input: &Entity<TextInput>, size: f32, line: f32, room: f32, cx: &Context<Self>| {
            let text = input.read(cx).text();
            if text.is_empty() {
                return line;
            }
            crate::ui::wrapped_height(
                window,
                &SharedString::from(text.to_owned()),
                size,
                line,
                room.max(40.),
                if size == 14. { FontWeight::MEDIUM } else { FontWeight::NORMAL },
            )
            .clamp(line, line * 6.)
        };
        let count_label = |chars: usize, limit: usize| {
            div()
                .flex_none()
                .whitespace_nowrap()
                .font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL)))
                .text_size(px(11.))
                .line_height(px(16.))
                .text_color(Theme::text_tertiary())
                .child(format!("{chars}/{limit}"))
        };
        let caption = |text: &'static str, chars: usize, limit: usize| {
            div()
                .mb(px(6.))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(13.))
                        .line_height(px(19.5))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(Theme::text_primary())
                        .child(text),
                )
                .child(count_label(chars, limit))
        };
        let shell = |focused: bool| {
            div()
                .w_full()
                .min_w_0()
                .flex()
                .items_center()
                .rounded(px(12.))
                .border_1()
                .border_color(if focused {
                    alpha(Theme::accent_primary(), 0.65)
                } else {
                    Theme::border_default()
                })
                .bg(alpha(Theme::surface_inset(), 0.4))
        };

        let input = creator.question.clone();
        let question_height = measured(&input, 14., 20., content_width - 26., cx);
        let question = div()
            .flex_none()
            .child(caption(
                tr("poll.question"),
                input.read(cx).text().trim().chars().count(),
                300,
            ))
            .child(
                shell(input.read(cx).is_focused(window))
                    .id("poll-question")
                    .debug_selector(|| "poll-question-input".into())
                    .px(px(12.))
                    .py(px(11.))
                    .when(!input.read(cx).text().is_empty(), |d| d.font(crate::theme::inter(FontWeight::MEDIUM)))
                    .child(div().flex_1().min_w_0().h(px(question_height)).child(input.clone()))
                    .on_click(move |_, window, cx| input.read(cx).focus(window)),
            );

        let count = creator.answers.len();
        let mut rows = div().w_full().flex().flex_col().gap(px(8.));
        for (index, answer) in creator.answers.iter().enumerate() {
            let chars = answer.read(cx).text().trim().chars().count();
            let removable = count > 2;
            let (picker, description) = self.poll_picture_controls(answer, index, compact, cx);
            let focused = answer.read(cx).is_focused(window)
                || description
                    .as_ref()
                    .is_some_and(|input| input.read(cx).is_focused(window));
            let preview_width = if description.is_none() {
                36.
            } else if compact {
                76.
            } else {
                96.
            };
            let room = content_width - preview_width - 28. - if removable { 38. } else { 0. };
            let text_height = measured(answer, 14., 20., room - if chars >= 80 { 52. } else { 0. }, cx);
            let title = answer.clone();
            let mut fields = div().flex_1().min_w_0().flex().flex_col().child(
                div()
                    .id(("poll-answer", index))
                    .debug_selector(|| format!("poll-answer-input-{index}"))
                    .w_full()
                    .min_w_0()
                    .py(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .when(chars > 0, |d| d.font(crate::theme::inter(FontWeight::MEDIUM)))
                    .child(div().flex_1().min_w_0().h(px(text_height)).child(title.clone()))
                    .when(chars >= 80, |field| field.child(count_label(chars, 100)))
                    .on_click(move |_, window, cx| title.read(cx).focus(window)),
            );
            if let Some(input) = description {
                let height = measured(&input, 12., 16., room, cx);
                fields = fields.child(
                    div()
                        .id(("image-alt", index))
                        .debug_selector(|| format!("poll-image-alt-{index}"))
                        .w_full()
                        .min_w_0()
                        .border_t_1()
                        .border_color(Theme::border_default())
                        .pt(px(7.))
                        .pb(px(8.))
                        .child(div().w_full().min_w_0().h(px(height)).child(input.clone()))
                        .on_click(move |_, window, cx| input.read(cx).focus(window)),
                );
            }
            let row =
                shell(focused)
                    .debug_selector(|| format!("poll-option-{index}"))
                    .flex_none()
                    .p(px(6.))
                    .pr(px(10.))
                    .gap(px(10.))
                    .child(picker)
                    .child(fields)
                    .when(removable, |row| {
                        row.child(
                            div()
                                .id(("poll-remove", index))
                                .debug_selector(|| format!("poll-remove-{index}"))
                                .size(px(28.))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(8.))
                                .child(icon(action_icons::REMOVE, 17., Theme::text_tertiary()))
                                .simple_tooltip(format!("poll-remove-option-{index}"), tr("common.delete"))
                                .when(!busy, |button| {
                                    let removed_answer = answer.clone();
                                    button
                                        .cursor_pointer()
                                        .tab_index(0)
                                        .focus(|style| style.bg(alpha(tw::red_500(), 0.1)))
                                        .hover(|style| style.bg(alpha(tw::red_500(), 0.1)))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(creator) = &mut this.message_ui.poll_creator {
                                                if !creator.busy
                                                    && creator.answers.len() > 2
                                                    && creator.answers.get(index) == Some(&removed_answer)
                                                {
                                                    let removed = creator.answers.remove(index);
                                                    creator.pictures.remove(&removed);
                                                    for (i, input) in creator.answers.iter().enumerate().skip(index) {
                                                        input.update(cx, |input, cx| {
                                                            input.set_placeholder(
                                                                format!("{} {}", tr("poll.option"), i + 1),
                                                                cx,
                                                            )
                                                        });
                                                    }
                                                }
                                            }
                                            cx.notify();
                                        }))
                                }),
                        )
                    });
            rows = rows.child(
                div().w_full().flex_none().child(row)
                    .when(creator.pictures.failed(answer), |item| {
                        item.child(div().debug_selector(|| format!("poll-image-error-{index}"))
                            .mt(px(4.)).text_size(px(12.)).line_height(px(16.))
                            .text_color(Theme::status_error()).child(tr("conversation.imageFailed")))
                    }),
            );
        }
        let answers = div()
            .flex_none()
            .child(caption(tr("poll.answers"), count, 10))
            .child(rows)
            .when(count < 10, |block| {
                block.child(
                    div()
                        .id("poll-add-option")
                        .debug_selector(|| "poll-add-option".into())
                        .mt(px(8.))
                        .w_full()
                        .h(px(36.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(6.))
                        .rounded(px(12.))
                        .border_1()
                        .border_dashed()
                        .border_color(Theme::border_strong())
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_size(px(13.))
                        .line_height(px(18.))
                        .text_color(Theme::text_secondary())
                        .when(!busy, |button| {
                            button
                                .cursor_pointer()
                                .tab_index(0)
                                .focus(|style| style.border_color(Theme::accent_primary()))
                                .hover(|style| {
                                    style
                                        .text_color(Theme::accent_primary_text())
                                        .border_color(alpha(Theme::accent_primary(), 0.5))
                                        .bg(Theme::accent_subtle())
                                })
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    let answer = this.poll_answer_input(count, cx);
                                    if let Some(creator) = &mut this.message_ui.poll_creator {
                                        if !creator.busy && creator.answers.len() < 10 {
                                            answer.read(cx).focus(window);
                                            creator.answers.push(answer);
                                        }
                                    }
                                    cx.notify();
                                }))
                        })
                        .child(icon("icons/lucide-plus.svg", 16., Theme::text_secondary()))
                        .child(tr("poll.addOption")),
                )
            });

        // ── Duration ──
        let format_duration = |minutes: i64| -> String {
            if minutes < 60 {
                return format!("{minutes} {}", tr("poll.minutesFull"));
            }
            let hours = minutes / 60;
            if hours < 24 {
                return format!("{hours} {}", tr("poll.hours"));
            }
            let (days, rest) = (hours / 24, hours % 24);
            if rest == 0 {
                format!("{days} {}", tr("poll.days"))
            } else {
                format!("{days} {} {rest} {}", tr("poll.days"), tr("poll.hours"))
            }
        };
        let mut duration = Select::new("poll-duration", Some(SharedString::from(creator.duration.to_string())))
            .min_width(112.)
            .small()
            .height(32.)
            .disabled(busy)
            .on_change({
                let view = view.clone();
                move |value, _, cx| {
                    view.update(cx, |this, cx| {
                        if let Some(creator) = &mut this.message_ui.poll_creator {
                            if let Ok(duration) = value.as_str().parse::<i64>() {
                                if DURATIONS.contains(&duration) && !creator.busy {
                                    creator.duration = duration;
                                }
                            }
                        }
                        cx.notify();
                    })
                }
            });
        for minutes in DURATIONS {
            duration = duration.option(minutes.to_string(), format_duration(minutes));
        }
        let duration = div()
            .flex_none()
            .w_full()
            .pt(px(14.))
            .border_t_1()
            .border_color(Theme::border_default())
            .flex()
            .items_center()
            .gap(px(10.))
            .child(icon(action_icons::DURATION, 18., Theme::text_tertiary()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_size(px(13.))
                    .text_color(Theme::text_primary())
                    .child(tr("poll.duration")),
            )
            .child(duration);

        let settings = [
            (
                action_icons::CHECKLIST,
                tr("poll.multiselect"),
                tr("poll.multiselectDesc"),
            ),
            (action_icons::LOCK, tr("poll.anonymousLabel"), tr("poll.anonymousDesc")),
            (action_icons::HIDDEN, tr("poll.hideResults"), tr("poll.hideResultsDesc")),
        ];
        let mut list = div().flex_none().w_full().flex().flex_col();
        for (index, (path, title, description)) in settings.into_iter().enumerate() {
            let checked = creator.options[index];
            list = list.child(
                div()
                    .id(("poll-option-row", index))
                    .debug_selector(|| format!("poll-setting-{index}"))
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .py(px(6.))
                    .rounded(px(8.))
                    .when(!busy, |row| {
                        row.cursor_pointer()
                            .tab_index(0)
                            .focus(|style| style.bg(Theme::interactive_hover()))
                            .hover(|style| style.bg(Theme::interactive_muted()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(creator) = &mut this.message_ui.poll_creator {
                                    if !creator.busy {
                                        creator.options[index] = !creator.options[index];
                                    }
                                }
                                cx.notify();
                            }))
                    })
                    .child(icon(path, 18., Theme::text_tertiary()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .line_height(px(18.))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_primary())
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .line_height(px(16.))
                                    .text_color(Theme::text_tertiary())
                                    .child(description),
                            ),
                    )
                    .child(
                        Switch::new(("poll-option", index), checked)
                            .size(SwitchSize::Sm)
                            .pressed(false)
                            .disabled(busy),
                    ),
            );
        }

        let header = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .pl(px(inset))
            .pr(px(56.))
            .py(px(if short { 10. } else { 17. }))
            .border_b_1()
            .border_color(Theme::border_subtle())
            .child(
                div()
                    .size(px(40.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(12.))
                    .bg(Theme::accent_subtle())
                    .child(icon(action_icons::POLL, 22., Theme::accent_primary_text())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(17.))
                            .line_height(px(24.))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(tr("poll.createTitle")),
                    )
                    .when(!compact && !short, |s| {
                        s.child(
                            div()
                                .mt(px(2.))
                                .text_size(px(12.))
                                .line_height(px(16.))
                                .text_color(Theme::text_tertiary())
                                .child(tr("poll.createDescription")),
                        )
                    }),
            );
        let body = div()
            .id("poll-creator-fields")
            .w_full()
            .flex_none()
            .px(px(inset))
            .py(px(16.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(question)
            .child(answers)
            .child(div().flex().flex_col().gap(px(10.)).child(duration).child(list));

        let submit_width = (crate::ui::tooltip::text_width(window, tr("poll.create"), 14., FontWeight::SEMIBOLD)
            + 48.)
            .max(112.).min(content_width * 0.6);
        let footer = div()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(8.))
            .px(px(inset))
            .py(px(if short { 8. } else { 12. }))
            .border_t_1()
            .border_color(Theme::border_default())
            .child(
                div()
                    .id("poll-cancel")
                    .debug_selector(|| "poll-cancel".into())
                    .h(px(40.))
                    .when(compact, |button| button.flex_1())
                    .px(px(if compact { 12. } else { 20. }))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(12.))
                    .text_size(px(14.))
                    .text_color(Theme::text_secondary())
                    .child(tr("poll.cancel"))
                    .when(!busy, |button| {
                        button
                            .cursor_pointer()
                            .tab_index(0)
                            .focus(|style| style.bg(Theme::interactive_hover()))
                            .hover(|style| style.bg(Theme::interactive_muted()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.dismiss_poll_creator(cx);
                            }))
                    }),
            )
            .child(
                div()
                    .debug_selector(|| "poll-submit-area".into())
                    .map(|s| if compact { s.flex_1() } else { s.w(px(submit_width)) })
                    .child(
                        Btn::new("poll-submit", tr(if busy { "poll.creating" } else { "poll.create" }))
                            .height(40.)
                            .loading(busy)
                            .disabled(!valid)
                            .disabled_reason(reason)
                            .on_click(cx.listener(|this, _, _, cx| this.submit_poll(cx))),
                    ),
            );
        let dismiss = cx.entity();
        Some(
            Dialog::new("poll-creator")
                .max_width(500.)
                .corner_radius(16.)
                .show_close(!busy)
                .on_dismiss(move |_, cx| {
                    dismiss.update(cx, |this, cx| {
                        this.dismiss_poll_creator(cx);
                    })
                })
                .header(header)
                .child(body)
                .footer(footer)
                .into_any_element(),
        )
    }
}
