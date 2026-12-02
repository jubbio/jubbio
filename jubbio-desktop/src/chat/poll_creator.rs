use crate::{
    home::HomeView, i18n::tr, input::{Edited, TextInput},
    rest::message::{PollPayload, PollPayloadAnswers, SendMessagePayload},
    theme::Theme, ui::{Btn, Dialog, Select, Switch}};
use crate::theme::{alpha, tw};
use crate::ui::icon;
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString, Window};

const DURATIONS: [i64; 9] = [5, 15, 30, 60, 360, 720, 1440, 4320, 10080];
const SEND_POLLS: u64 = 1 << 50;

pub(super) struct PollCreator {
    scope: (String, String),
    question: Entity<TextInput>,
    answers: Vec<Entity<TextInput>>,
    duration: i64,
    options: [bool; 3],
    request: u64,
    busy: bool,
    focus_question: std::cell::Cell<bool>,
}

fn valid_text(text: &str, limit: usize) -> bool {
    !text.is_empty() && text.chars().count() <= limit && text.len() <= limit * 4
}

impl HomeView {
    pub(super) fn can_create_poll(&self) -> bool {
        self.open_scope().is_some_and(|(guild, _)| guild.is_some())
            && self.message_channel_permission(SEND_POLLS)
            && !self.composer_is_restricted()
    }

    fn poll_input(&self, placeholder: impl Into<SharedString>, limit: usize, cx: &mut Context<Self>) -> Entity<TextInput> {
        let placeholder = placeholder.into();
        let input = cx.new(|cx| TextInput::new(placeholder, false, cx).with_max_len(limit).with_text_size(14.0));
        cx.subscribe(&input, |_, _, _: &Edited, cx| cx.notify()).detach();
        input
    }

    fn poll_answer_input(&self, index: usize, cx: &mut Context<Self>) -> Entity<TextInput> {
        self.poll_input(format!("{} {}", tr("poll.option"), index + 1), 100, cx)
    }

    pub(super) fn open_poll_creator(&mut self, cx: &mut Context<Self>) {
        if !self.can_create_poll() { return; }
        let Some((Some(guild), channel)) = self.open_scope() else { return };
        self.message_ui.poll_creator = Some(PollCreator {
            scope: (guild, channel),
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
        let Some(creator) = &self.message_ui.poll_creator else { return false };
        if !creator.busy {
            self.message_ui.poll_creator = None;
            cx.notify();
        }
        true
    }

    fn poll_payload(&self, creator: &PollCreator, cx: &Context<Self>) -> Option<PollPayload> {
        let question = creator.question.read(cx).text().trim();
        if !valid_text(question, 300) { return None; }
        let answers = creator.answers.iter().map(|input| input.read(cx).text().trim())
            .filter(|answer| !answer.is_empty()).collect::<Vec<_>>();
        if answers.len() < 2 || answers.iter().any(|answer| !valid_text(answer, 100)) {
            return None;
        }
        Some(PollPayload {
            question: question.to_owned(),
            answers: answers.into_iter().map(|answer| PollPayloadAnswers { text: answer.to_owned(), ..Default::default() }).collect(),
            duration_minutes: creator.duration,
            allow_multiselect: Some(creator.options[0]),
            is_anonymous: Some(creator.options[1]),
            hide_results_until_vote: Some(creator.options[2]),
            ..Default::default()
        })
    }

    fn submit_poll(&mut self, cx: &mut Context<Self>) {
        if !self.can_create_poll() || self.composer_retry_remaining().is_some() { return; }
        let Some(creator) = self.message_ui.poll_creator.as_ref().filter(|creator| !creator.busy) else { return };
        let (guild, channel) = creator.scope.clone();
        if self.open_scope() != Some((Some(guild.clone()), channel.clone())) { return; }
        let Some(poll) = self.poll_payload(creator, cx) else { return };
        let request = creator.request;
        let generation = self.realtime.generation;
        if let Some(creator) = &mut self.message_ui.poll_creator { creator.busy = true; }
        self.run_in_background(
            move |api| crate::rest::message::send_channel_message(&api, &guild, &channel, &SendMessagePayload {
                poll: Some(poll), ..Default::default()
            }),
            move |this, result, cx| {
                if this.realtime.generation != generation { return; }
                let same_dialog = this.message_ui.poll_creator.as_ref().is_some_and(|creator| creator.request == request);
                match result {
                    Ok(message) => {
                        if same_dialog { this.message_ui.poll_creator = None; }
                        if let Ok(value) = serde_json::to_value(message) {
                            this.apply(vec![crate::gateway::parse_event("message_created", value)], cx);
                        }
                    }
                    Err(_) if same_dialog => {
                        if let Some(creator) = &mut this.message_ui.poll_creator { creator.busy = false; }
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
        let (guild, channel) = &creator.scope;
        if self.open_scope().as_ref() != Some(&(Some(guild.clone()), channel.clone())) { return None; }
        if creator.focus_question.replace(false) {
            let view = cx.entity().downgrade();
            let question = creator.question.clone();
            window.on_next_frame(move |window, cx| {
                let Some(view) = view.upgrade() else { return };
                if view.read(cx).message_ui.poll_creator.as_ref().is_some_and(|open| open.question == question) {
                    question.read(cx).focus(window);
                }
            });
        }
        let question_ok = valid_text(creator.question.read(cx).text().trim(), 300);
        let filled = creator.answers.iter().filter(|input| !input.read(cx).text().trim().is_empty()).count();
        let answers_ok = filled >= 2
            && creator.answers.iter().all(|input| {
                let text = input.read(cx).text().trim();
                text.is_empty() || valid_text(text, 100)
            });
        let valid = self.poll_payload(creator, cx).is_some() && self.composer_retry_remaining().is_none();
        let reason = if !question_ok {
            SharedString::from(tr("poll.reasonQuestion"))
        } else if !answers_ok {
            SharedString::from(tr("poll.reasonOptions"))
        } else {
            SharedString::default()
        };
        let busy = creator.busy;
        let view = cx.entity();
        let caption = |text: &str| div().mb(px(6.0)).text_size(px(12.0)).line_height(px(16.0)).text_color(Theme::text_muted()).child(SharedString::from(text.to_owned()));
        let counter = |chars: usize, limit: usize| {
            SharedString::from(format!("{chars}/{limit} {}", tr("poll.characterUnit")))
        };
        // `h-11 rounded-xl bg-surface-inset/40 border border-border-subtle`, the border turning accent while it is typed in
        let shell = |input: &Entity<TextInput>, height: f32, window: &Window, cx: &Context<Self>| {
            let focused = input.read(cx).is_focused(window);
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .h(px(height))
                .px(px(if height > 40.0 { 16.0 } else { 12.0 }))
                .rounded(px(12.0))
                .border_1()
                .border_color(if focused { alpha(Theme::accent_primary(), 0.5) } else { Theme::border_subtle() })
                .bg(alpha(Theme::surface_inset(), 0.4))
        };

        // the counter sits inside the field's right edge and warns near the limit
        let counter_tag = |chars: usize, limit: usize| {
            div()
                .flex_none()
                .whitespace_nowrap()
                .text_size(px(10.0))
                .line_height(px(14.0))
                .text_color(if chars * 10 >= limit * 9 { Theme::danger() } else { Theme::text_muted() })
                .child(counter(chars, limit))
        };

        // ── Question ──
        let question_chars = creator.question.read(cx).text().trim().chars().count();
        let question = div()
            .child(caption(tr("poll.question")))
            .child(
                shell(&creator.question, 48.0, window, cx)
                    .child(div().flex_1().min_w_0().child(creator.question.clone()))
                    .child(counter_tag(question_chars, 300)),
            );

        // ── Answers ──
        let mut rows = div().flex().flex_col().gap(px(8.0));
        for (index, answer) in creator.answers.iter().enumerate() {
            let chars = answer.read(cx).text().trim().chars().count();
            let removable = creator.answers.len() > 2;
            rows = rows.child(
                shell(answer, 44.0, window, cx)
                    .w_full()
                    .pl(px(10.0))
                    .pr(px(if removable { 6.0 } else { 12.0 }))
                    .child(
                        div()
                            .size(px(22.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(alpha(Theme::surface_overlay(), 0.7))
                            .text_size(px(11.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_tertiary())
                            .child(SharedString::from((index + 1).to_string())),
                    )
                    .child(div().flex_1().min_w_0().child(answer.clone()))
                    .child(counter_tag(chars, 100))
                    .when(removable, |row| {
                        row.child(
                            div()
                                .id(("poll-remove", index))
                                .size(px(28.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(8.0))
                                .when(!busy, |button| {
                                    button
                                        .cursor_pointer()
                                        .hover(|style| style.bg(alpha(tw::red_500(), 0.1)))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(creator) = &mut this.message_ui.poll_creator {
                                                if !creator.busy && creator.answers.len() > 2 && index < creator.answers.len() {
                                                    creator.answers.remove(index);
                                                }
                                            }
                                            cx.notify();
                                        }))
                                })
                                .child(icon("icons/lucide-x.svg", 14.0, Theme::text_muted())),
                        )
                    }),
            );
        }
        let count = creator.answers.len();
        let answers = div()
            .child(div().mb(px(6.0)).flex().items_center().gap(px(4.0)).text_size(px(12.0)).line_height(px(16.0)).text_color(Theme::text_muted())
                .child(tr("poll.options"))
                .child(div().text_color(alpha(Theme::text_muted(), 0.4)).child(SharedString::from(format!("({count}/10)")))))
            .child(rows)
            .when(count < 10, |block| {
                block.child(
                    div()
                        .id("poll-add-option")
                        .mt(px(8.0))
                        .w_full()
                        .h(px(40.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(6.0))
                        .rounded(px(12.0))
                        .border_1()
                        .border_dashed()
                        .border_color(Theme::border_default())
                        .text_size(px(13.0))
                        .line_height(px(18.0))
                        .text_color(Theme::text_muted())
                        .when(!busy, |button| {
                            button
                                .cursor_pointer()
                                .hover(|style| {
                                    style
                                        .text_color(Theme::accent_primary_text())
                                        .border_color(alpha(Theme::accent_primary(), 0.5))
                                        .bg(Theme::accent_subtle())
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let answer = this.poll_answer_input(count, cx);
                                    if let Some(creator) = &mut this.message_ui.poll_creator {
                                        if !creator.busy && creator.answers.len() < 10 { creator.answers.push(answer); }
                                    }
                                    cx.notify();
                                }))
                        })
                        .child(icon("icons/lucide-plus.svg", 14.0, Theme::text_muted()))
                        .child(tr("poll.addOption")),
                )
            });

        // ── Duration ──
        let format_duration = |minutes: i64| -> String {
            if minutes < 60 {
                return format!("{minutes} {}", tr("time.minutes"));
            }
            let hours = minutes / 60;
            if hours < 24 {
                return format!("{hours} {}", tr("time.hours"));
            }
            let (days, rest) = (hours / 24, hours % 24);
            if rest == 0 {
                format!("{days} {}", tr("time.days"))
            } else {
                format!("{days} {} {rest} {}", tr("time.days"), tr("time.hours"))
            }
        };
        let mut duration = Select::new("poll-duration", Some(SharedString::from(creator.duration.to_string())))
            .full_width()
            .height(44.0)
            .disabled(busy)
            .on_change({
                let view = view.clone();
                move |value, _, cx| view.update(cx, |this, cx| {
                    if let Some(creator) = &mut this.message_ui.poll_creator {
                        if let Ok(duration) = value.as_str().parse::<i64>() {
                            if DURATIONS.contains(&duration) && !creator.busy { creator.duration = duration; }
                        }
                    }
                    cx.notify();
                })
            });
        for minutes in DURATIONS {
            duration = duration.option(minutes.to_string(), format_duration(minutes)).option_icon("icons/lucide-clock.svg");
        }
        let duration = div().child(caption(tr("poll.duration"))).child(duration);

        // ── Settings: clickable rows ──
        let settings = [
            ("icons/lucide-list-checks.svg", tr("poll.multiselect"), tr("poll.multiselectDesc")),
            ("icons/lucide-lock.svg", tr("poll.anonymousLabel"), tr("poll.anonymousDesc")),
            ("icons/lucide-eye-off.svg", tr("poll.hideResults"), tr("poll.hideResultsDesc")),
        ];
        let mut list = div().flex().flex_col().rounded(px(12.0)).border_1().border_color(Theme::border_default()).bg(alpha(Theme::surface_overlay(), 0.3)).overflow_hidden();
        for (index, (path, title, description)) in settings.into_iter().enumerate() {
            let checked = creator.options[index];
            list = list.child(
                div()
                    .id(("poll-option-row", index))
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(12.0))
                    .py(px(12.0))
                    .when(index < 2, |row| row.border_b_1().border_color(Theme::border_default()))
                    .when(!busy, |row| {
                        row.cursor_pointer()
                            .hover(|style| style.bg(Theme::interactive_muted()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(creator) = &mut this.message_ui.poll_creator {
                                    if !creator.busy { creator.options[index] = !creator.options[index]; }
                                }
                                cx.notify();
                            }))
                    })
                    .child(
                        div().size(px(32.0)).flex_none().flex().items_center().justify_center().rounded(px(8.0)).bg(alpha(Theme::surface_overlay(), 0.7))
                            .child(icon(path, 16.0, Theme::text_secondary())),
                    )
                    .child(
                        div().flex_1().min_w_0()
                            .child(div().text_size(px(13.0)).line_height(px(19.5)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::text_secondary()).child(title))
                            .child(div().text_size(px(11.0)).line_height(px(16.5)).text_color(Theme::text_muted()).child(description)),
                    )
                    // a click on the switch is a click on the row
                    .child(Switch::new(("poll-option", index), checked).disabled(busy)),
            );
        }
        let settings = div().child(caption(tr("nav.settings"))).child(list);

        let header = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(16.0))
            .border_b_1()
            .border_color(Theme::border_subtle())
            .child(
                div().size(px(40.0)).flex_none().flex().items_center().justify_center().rounded(px(12.0)).bg(Theme::accent_subtle())
                    .child(icon("icons/lucide-bar-chart-3.svg", 20.0, Theme::accent_primary_text())),
            )
            .child(
                div().flex_1().min_w_0()
                    .child(div().text_size(px(18.0)).line_height(px(28.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::text_primary()).child(tr("poll.createTitle")))
                    .child(div().mt(px(2.0)).text_size(px(14.0)).line_height(px(20.0)).text_color(Theme::text_muted()).child(tr("poll.createDescription"))),
            );
        let body = div()
            .id("poll-creator-fields")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(16.0))
            .py(px(16.0))
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(question)
            .child(answers)
            .child(duration)
            .child(settings);
        // the submit button of the kit, with the reason it is off on hover
        let footer = div()
            .flex_none()
            .px(px(16.0))
            .py(px(12.0))
            .border_t_1()
            .border_color(Theme::border_subtle())
            .child(
                Btn::new("poll-submit", tr(if busy { "common.creating" } else { "server.create" }))
                    .icon("icons/lucide-bar-chart-3.svg")
                    .loading(busy)
                    .disabled(!valid)
                    .disabled_reason(reason)
                    .on_click(cx.listener(|this, _, _, cx| this.submit_poll(cx))),
            );
        let dismiss = cx.entity();
        Some(Dialog::new("poll-creator")
            .max_width(448.0)
            .on_dismiss(move |_, cx| dismiss.update(cx, |this, cx| { this.dismiss_poll_creator(cx); }))
            .child(div().flex().flex_col().max_h(gpui::relative(0.85)).child(header).child(body).child(footer))
            .into_any_element())
    }
}
