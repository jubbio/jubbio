//! `QuestionCard.tsx`, `AnswerDialog.tsx`, `ChipSelect.tsx`: the question cards and the dialog of one answer.
use super::chrome::*;
use super::*;
use crate::i18n::{format as t_format, tr};
use crate::theme::tw;
use crate::ui::{Checkbox, Dialog};

const MAX_ANSWERS: usize = 50;
const EXAMPLES: [&str; 4] = ["orientation.exampleQuestion1", "orientation.exampleQuestion2", "orientation.exampleQuestion3", "orientation.exampleQuestion4"];
/// Roles with these permissions are never assignable by an answer; they stay selectable only to explain why.
const RISKY: [u64; 12] = [
    1 << 3,
    1 << 5,
    1 << 41,
    1 << 4,
    1 << 1,
    1 << 2,
    1 << 40,
    1 << 46,
    1 << 13,
    1 << 22,
    1 << 23,
    1 << 24,
];

/// The catalog label of the permission with this bit (`roles.permLabel.*`).
fn permission_label(bit: u64) -> String {
    crate::server_settings_perms::PERMS
        .iter()
        .find(|perm| perm.bit == bit)
        .map(crate::server_settings_perms::label)
        .unwrap_or_default()
}

/// One answer being edited (a local copy until it is saved).
pub(super) struct AnswerDraft {
    pub question: String,
    pub existing: bool,
    pub option: OnboardingOption,
    pub title: Entity<TextInput>,
    pub description: Entity<TextInput>,
    pub channel_query: Entity<TextInput>,
    pub role_query: Entity<TextInput>,
    pub emoji: Entity<TextInput>,
}

struct Item {
    icon: &'static str,
    id: String,
    name: String,
    /// Role colour (`None` for a channel).
    color: Option<i64>,
    dangerous: Vec<String>,
}

fn input(placeholder: &str, max: usize, cx: &mut Context<HomeView>) -> Entity<TextInput> {
    let placeholder = placeholder.to_owned();
    cx.new(|cx| TextInput::new(placeholder, false, cx).with_max_len(max).with_text_size(14.0))
}

impl HomeView {
    fn answer_mut(&mut self) -> Option<&mut AnswerDraft> {
        self.server_settings.as_mut()?.orientation.as_mut()?.answer.as_mut()
    }

    fn orientation_role_items(&self) -> Vec<Item> {
        let Some(o) = self.server_settings.as_ref().and_then(|s| s.orientation.as_ref()) else { return Vec::new() };
        o.roles
            .iter()
            .filter(|r| !r.managed && !r.is_default)
            .map(|r| Item {
                icon: "icons/solar-hashtag-linear.svg",
                id: r.id.clone(),
                name: r.name.clone(),
                color: Some(r.color),
                dangerous: RISKY.iter().filter(|bit| r.permissions as u64 & **bit != 0).map(|bit| permission_label(*bit)).collect(),
            })
            .collect()
    }

    fn orientation_channel_items(&self) -> Vec<Item> {
        let blocks = self.server_settings.as_ref().and_then(|s| s.orientation.as_ref()).and_then(|o| o.blocks.clone());
        self.ss_orientation_channels()
            .into_iter()
            .filter(|c| !blocks.as_ref().is_some_and(|b| matches!(b.get(&c.0).map(String::as_str), Some("view" | "unknown"))))
            .map(|c| Item { icon: crate::server::channel_type_icon(&c.2), id: c.0, name: c.1, color: None, dangerous: Vec::new() })
            .collect()
    }

    /// The cards of the pre-join (`inside` = true) or the post-join questions, then the add button.
    pub(super) fn orientation_question_list(&mut self, c: &OnboardingConfig, inside: bool, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.ss_orientation_saving();
        let list: Vec<(usize, OnboardingPrompt)> = c.prompts.iter().filter(|p| p.in_onboarding == inside).cloned().enumerate().collect();
        let mut stack = stack(12.0);
        if list.is_empty() {
            stack = stack.child(
                div()
                    .mb(px(14.0))
                    .px(px(16.0))
                    .py(px(28.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .text_center()
                    .rounded(px(14.0))
                    .bg(Theme::surface_inset())
                    .child(
                        div()
                            .mb(px(12.0))
                            .size(px(48.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(14.0))
                            .bg(Theme::surface_overlay())
                            .child(icon("icons/solar-question-circle-bold-duotone.svg", 24.0, Theme::text_muted())),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .child(tr("orientation.noQuestions")),
                    )
                    .child(
                        div()
                            .mt(px(4.0))
                            .max_w(px(384.0))
                            .text_size(px(12.0))
                            .line_height(px(19.5))
                            .text_color(Theme::text_muted())
                            .child(tr("orientation.noQuestionsDesc")),
                    ),
            );
        }
        for (index, question) in list {
            stack = stack.child(self.orientation_question_card(index, &question, busy, cx));
        }
        stack
            .child({
                let disabled = busy || c.prompts.len() >= 20;
                let button = add_button(
                    if inside { "ss-orientation-add-pre" } else { "ss-orientation-add-post" },
                    tr("orientation.addQuestion"),
                    disabled,
                );
                if disabled {
                    button
                } else {
                    button.on_click(cx.listener(move |this, _, _, cx| {
                        let id = new_id();
                        let created = id.clone();
                        this.ss_orientation_change(
                            move |c| {
                                if c.prompts.len() < 20 {
                                    c.prompts.push(OnboardingPrompt { id: created, single_select: true, in_onboarding: inside, ..Default::default() });
                                }
                            },
                            cx,
                        );
                        if let Some(o) = this.server_settings.as_mut().and_then(|s| s.orientation.as_mut()) {
                            o.question_open.insert(id, true);
                        }
                    }))
                }
            })
            .into_any_element()
    }

    fn orientation_question_card(&mut self, index: usize, q: &OnboardingPrompt, busy: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = q.id.clone();
        let open = self
            .server_settings
            .as_ref()
            .and_then(|s| s.orientation.as_ref())
            .and_then(|o| o.question_open.get(&id).copied())
            .unwrap_or(q.title.is_empty());
        let toggle_id = id.clone();
        let header = div()
            .id(SharedString::from(format!("ss-question-toggle-{id}")))
            .w_full()
            .flex()
            .items_center()
            .gap(px(10.0))
            .cursor_pointer()
            .text_size(px(14.0))
            .line_height(px(20.0))
            .font(crate::theme::inter(FontWeight::SEMIBOLD))
            .text_color(Theme::text_primary())
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(o) = this.server_settings.as_mut().and_then(|s| s.orientation.as_mut()) {
                    let current = o.question_open.get(&toggle_id).copied().unwrap_or_else(|| {
                        o.config.prompts.iter().find(|p| p.id == toggle_id).is_some_and(|p| p.title.is_empty())
                    });
                    o.question_open.insert(toggle_id.clone(), !current);
                    cx.notify();
                }
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(t_format("orientation.questionNumber", &[("n", &(index + 1).to_string())]))
                    .when(!open && !q.title.is_empty(), |d| {
                        d.child(
                            div()
                                .ml(px(8.0))
                                .font(crate::theme::inter(FontWeight::NORMAL))
                                .text_color(Theme::text_muted())
                                .child(SharedString::from(q.title.clone())),
                        )
                    }),
            )
            .child(icon(if open { "icons/lucide-chevron-up.svg" } else { "icons/lucide-chevron-down.svg" }, 16.0, Theme::text_primary()));
        let mut card = div()
            .w_full()
            .p(px(16.0))
            .rounded(px(14.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_overlay())
            .child(header);
        if !open {
            return card.into_any_element();
        }
        let title_id = id.clone();
        let title_input = self.ss_orientation_input(
            format!("q/{id}"),
            &q.title,
            100,
            false,
            move |c, text| {
                if let Some(p) = c.prompts.iter_mut().find(|p| p.id == title_id) {
                    p.title = text;
                }
            },
            cx,
        );
        let mut examples = div().w_full().flex().flex_wrap().gap(px(8.0));
        for (n, key) in EXAMPLES.iter().enumerate() {
            let target = id.clone();
            examples = examples.child(
                div()
                    .id(SharedString::from(format!("ss-question-example-{id}-{n}")))
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded_full()
                    .bg(Theme::surface_inset())
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .cursor_pointer()
                    .hover(|s| s.bg(Theme::interactive_hover()).text_color(Theme::text_primary()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let text = tr(key).to_owned();
                        let field = text.clone();
                        let target = target.clone();
                        let input = this.server_settings.as_ref().and_then(|s| s.orientation.as_ref()).and_then(|o| o.inputs.get(&format!("q/{target}")).cloned());
                        this.ss_orientation_change(
                            move |c| {
                                if let Some(p) = c.prompts.iter_mut().find(|p| p.id == target) {
                                    p.title = text;
                                }
                            },
                            cx,
                        );
                        if let Some(input) = input {
                            input.update(cx, |i, cx| i.set_text(&field, cx));
                        }
                    }))
                    .child(tr(key)),
            );
        }
        let mut answers = div().w_full().flex().flex_col().gap(px(10.0)).child(
            div()
                .text_size(px(13.0))
                .line_height(px(18.0))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(Theme::text_primary())
                .child(t_format(
                    "orientation.currentAnswers",
                    &[("count", &q.options.len().to_string()), ("max", &MAX_ANSWERS.to_string())],
                )),
        );
        if !q.options.is_empty() {
            let mut rows = div().flex().flex_col().gap(px(6.0));
            for option in &q.options {
                let (qid, oid, snapshot) = (id.clone(), option.id.clone(), option.clone());
                let counts = {
                    let mut text = String::new();
                    if !option.channel_ids.is_empty() {
                        text.push_str(&format!("#{}", option.channel_ids.len()));
                    }
                    if !option.channel_ids.is_empty() && !option.role_ids.is_empty() {
                        text.push_str(" · ");
                    }
                    if !option.role_ids.is_empty() {
                        text.push_str(&format!("@{}", option.role_ids.len()));
                    }
                    text
                };
                rows = rows.child(
                    div()
                        .id(SharedString::from(format!("ss-answer-{oid}")))
                        .w_full()
                        .px(px(12.0))
                        .py(px(10.0))
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .rounded(px(10.0))
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(Theme::surface_raised())
                        .text_size(px(13.0))
                        .text_color(Theme::text_primary())
                        .cursor_pointer()
                        .hover(|s| s.bg(Theme::surface_inset()).border_color(Theme::border_strong()))
                        .on_click(cx.listener(move |this, _, window, cx| this.ss_answer_open(qid.clone(), Some(snapshot.clone()), window, cx)))
                        .child(if option.emoji.is_empty() {
                            icon("icons/solar-chat-round-dots-linear.svg", 20.0, Theme::text_muted()).into_any_element()
                        } else {
                            self.emoji_picture(&option.emoji, 20.0, cx)
                        })
                        .child(div().flex_1().min_w_0().truncate().child(SharedString::from(option.title.clone())))
                        .when(!counts.is_empty(), |d| {
                            d.child(div().flex_none().text_size(px(11.0)).text_color(Theme::text_muted()).child(SharedString::from(counts)))
                        })
                        .child(icon("icons/solar-pen-bold-duotone.svg", 16.0, Theme::text_muted())),
                );
            }
            answers = answers.child(rows);
        }
        let qid = id.clone();
        let add_disabled = busy || q.options.len() >= MAX_ANSWERS;
        answers = answers.child({
            let button = div()
                .id(SharedString::from(format!("ss-answer-add-{id}")))
                .w_full()
                .min_h(px(44.0))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .rounded(px(10.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(Theme::surface_raised())
                .text_size(px(13.0))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(Theme::text_secondary())
                .when(add_disabled, |d| d.opacity(0.4).cursor_not_allowed())
                .when(!add_disabled, |d| d.cursor_pointer().hover(|s| s.bg(Theme::surface_inset()).text_color(Theme::text_primary())))
                .child(icon("icons/lucide-plus.svg", 20.0, Theme::text_secondary()))
                .child(tr("orientation.addAnswerButton"));
            if add_disabled {
                button.into_any_element()
            } else {
                button.on_click(cx.listener(move |this, _, window, cx| this.ss_answer_open(qid.clone(), None, window, cx))).into_any_element()
            }
        });

        let mut checks = div().flex().flex_wrap().items_center().gap_x(px(20.0)).gap_y(px(8.0));
        for (n, (label, checked)) in [
            ("orientation.allowMultiple", !q.single_select),
            ("orientation.required", q.required),
            ("orientation.dropdown", q.r#type == 1),
        ]
        .into_iter()
        .enumerate()
        {
            if n == 1 && !q.in_onboarding {
                continue;
            }
            let target = id.clone();
            checks = checks.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(px(13.0))
                    .text_color(Theme::text_secondary())
                    .child(
                        Checkbox::new(SharedString::from(format!("ss-question-check-{id}-{n}")), checked)
                            .disabled(busy)
                            .on_change(cx.listener(move |this, value: &bool, _, cx| {
                                let value = *value;
                                let target = target.clone();
                                this.ss_orientation_change(
                                    move |c| {
                                        if let Some(p) = c.prompts.iter_mut().find(|p| p.id == target) {
                                            match n {
                                                0 => p.single_select = !value,
                                                1 => p.required = value,
                                                _ => p.r#type = if value { 1 } else { 0 },
                                            }
                                        }
                                    },
                                    cx,
                                )
                            })),
                    )
                    .child(tr(label)),
            );
        }
        let remove_id = id.clone();
        card = card.child(
            div()
                .w_full()
                .mt(px(14.0))
                .flex()
                .flex_col()
                .gap(px(20.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(crate::ui::Field::new(SharedString::from(format!("ss-question-title-{id}")), &title_input).box_height(44.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(div().text_size(px(12.0)).text_color(Theme::text_muted()).child(tr("orientation.questionExamples")))
                                .child(examples),
                        ),
                )
                .child(answers)
                .child(
                    div()
                        .pt(px(14.0))
                        .border_t_1()
                        .border_color(Theme::border_default())
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .child(checks)
                        .child(
                            div()
                                .id(SharedString::from(format!("ss-question-remove-{id}")))
                                .size(px(36.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(8.0))
                                .cursor_pointer()
                                .hover(|s| s.bg(alpha(RED, 0.13)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let target = remove_id.clone();
                                    this.ss_orientation_change(move |c| c.prompts.retain(|p| p.id != target), cx)
                                }))
                                .child(icon("icons/solar-trash-bin-trash-bold-duotone.svg", 20.0, Theme::text_muted())),
                        ),
                ),
        );
        card.into_any_element()
    }

    // ---- the answer dialog ----

    fn ss_answer_open(&mut self, question: String, option: Option<OnboardingOption>, window: &mut Window, cx: &mut Context<Self>) {
        let existing = option.is_some();
        let option = option.unwrap_or_else(|| OnboardingOption { id: new_id(), ..Default::default() });
        let title = input(tr("orientation.answerPlaceholder"), 100, cx);
        title.update(cx, |i, cx| i.set_text(&option.title, cx));
        let description = input(tr("orientation.answerDescriptionPlaceholder"), 100, cx);
        description.update(cx, |i, cx| i.set_text(&option.description, cx));
        let channel_query = input(tr("orientation.channelsPlaceholder"), 100, cx);
        let role_query = input(tr("orientation.rolesPlaceholder"), 100, cx);
        let emoji = input("", 64, cx);
        emoji.update(cx, |i, cx| i.set_text(&option.emoji, cx));
        for (field, which) in [(&title, 0), (&description, 1), (&emoji, 2), (&channel_query, 3), (&role_query, 4)] {
            cx.subscribe(field, move |this, input, _: &Edited, cx| {
                let text = input.read(cx).text().to_owned();
                if let Some(a) = this.answer_mut() {
                    match which {
                        0 => a.option.title = text,
                        1 => a.option.description = text,
                        2 => a.option.emoji = text,
                        _ => {}
                    }
                }
                cx.notify();
            })
            .detach();
        }
        title.read(cx).focus(window);
        if let Some(o) = self.server_settings.as_mut().and_then(|s| s.orientation.as_mut()) {
            o.answer = Some(AnswerDraft { question, existing, option, title, description, channel_query, role_query, emoji });
            cx.notify();
        }
    }

    pub(crate) fn ss_answer_close(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(o) = self.server_settings.as_mut().and_then(|s| s.orientation.as_mut()).filter(|o| o.answer.is_some()) else { return false };
        o.answer = None;
        cx.notify();
        true
    }

    fn ss_answer_save(&mut self, cx: &mut Context<Self>) {
        let Some(a) = self.server_settings.as_ref().and_then(|s| s.orientation.as_ref()).and_then(|o| o.answer.as_ref()) else { return };
        let roles = self.orientation_role_items();
        let risky = roles.iter().any(|r| !r.dangerous.is_empty() && a.option.role_ids.contains(&r.id));
        if a.option.title.trim().is_empty() || risky {
            return;
        }
        let (question, mut option) = (a.question.clone(), a.option.clone());
        option.title = option.title.trim().to_owned();
        option.description = option.description.trim().to_owned();
        self.ss_orientation_change(
            move |c| {
                if let Some(p) = c.prompts.iter_mut().find(|p| p.id == question) {
                    match p.options.iter_mut().find(|o| o.id == option.id) {
                        Some(slot) => *slot = option,
                        None => p.options.push(option),
                    }
                }
            },
            cx,
        );
        self.ss_answer_close(cx);
    }

    fn ss_answer_remove(&mut self, cx: &mut Context<Self>) {
        let Some(a) = self.server_settings.as_ref().and_then(|s| s.orientation.as_ref()).and_then(|o| o.answer.as_ref()) else { return };
        let (question, id) = (a.question.clone(), a.option.id.clone());
        self.ss_orientation_change(
            move |c| {
                if let Some(p) = c.prompts.iter_mut().find(|p| p.id == question) {
                    p.options.retain(|o| o.id != id);
                }
            },
            cx,
        );
        self.ss_answer_close(cx);
    }

    /// A type-ahead multi-select: the chosen values are chips in the field, the options drop down while it has focus.
    fn orientation_chip_select(
        &self,
        id: &'static str,
        items: Vec<Item>,
        selected: Vec<String>,
        query: &Entity<TextInput>,
        empty: &'static str,
        roles: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focused = query.read(cx).is_focused(window);
        let term = query.read(cx).text().trim().to_lowercase();
        let lookup = |value: &str| -> (String, Option<i64>, bool) {
            match items.iter().find(|i| i.id == value) {
                Some(item) => (item.name.clone(), item.color, !item.dangerous.is_empty()),
                None => (t_format("orientation.unavailableOption", &[("id", value)]), if roles { Some(0) } else { None }, false),
            }
        };
        let apply = |roles: bool, ids: Vec<String>, cx: &mut Context<Self>, this: &mut Self| {
            if let Some(a) = this.answer_mut() {
                if roles {
                    a.option.role_ids = ids;
                } else {
                    a.option.channel_ids = ids;
                }
            }
            cx.notify();
        };
        let mut field = div()
            .id(id)
            .relative()
            .min_h(px(44.0))
            .px(px(10.0))
            .py(px(6.0))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.0))
            .rounded(px(10.0))
            .border_1()
            .border_color(if focused { Theme::text_secondary() } else { Theme::border_default() })
            .bg(Theme::surface_inset())
            .cursor_text()
            .child(crate::ui::anchor::surface_probe(id));
        for value in &selected {
            let (name, color, dangerous) = lookup(value);
            let (remove_value, current) = (value.clone(), selected.clone());
            field = field.child(
                div()
                    .max_w_full()
                    .pl(px(8.0))
                    .pr(px(4.0))
                    .py(px(3.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .rounded(px(6.0))
                    .bg(Theme::surface_overlay())
                    .when(dangerous, |d| d.border_1().border_color(AMBER))
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_primary())
                    .child(match color {
                        Some(color) => div()
                            .size(px(10.0))
                            .flex_none()
                            .rounded_full()
                            .bg(if color != 0 { gpui::rgb(color as u32) } else { Theme::text_muted() })
                            .into_any_element(),
                        None => icon(items.iter().find(|i| &i.id == value).map_or("icons/solar-hashtag-linear.svg", |i| i.icon), 14.0, Theme::text_primary()).into_any_element(),
                    })
                    .child(div().truncate().child(SharedString::from(name)))
                    .child(
                        div()
                            .id(SharedString::from(format!("{id}-remove-{value}")))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let ids = current.iter().filter(|v| **v != remove_value).cloned().collect();
                                apply(roles, ids, cx, this)
                            }))
                            .child(icon("icons/lucide-x.svg", 16.0, Theme::text_muted())),
                    ),
            );
        }
        field = field.child(div().flex_1().min_w(px(90.0)).child(query.clone()));
        let options: Vec<&Item> = items.iter().filter(|i| !selected.contains(&i.id) && i.name.to_lowercase().contains(&term)).collect();
        let list = (focused).then(|| {
            let mut list = div()
                .absolute()
                .top(px(48.0))
                .left_0()
                .right_0()
                .max_h(px(200.0))
                .p(px(4.0))
                .flex()
                .flex_col()
                .rounded(px(10.0))
                .border_1()
                .border_color(Theme::border_strong())
                .bg(Theme::surface_raised())
                .shadow(vec![gpui::BoxShadow {
                    color: gpui::hsla(0.0, 0.0, 0.0, 0.19),
                    offset: gpui::point(px(0.0), px(8.0)),
                    blur_radius: px(24.0),
                    spread_radius: px(0.0),
                }]);
            if options.is_empty() {
                list = list.child(div().p(px(10.0)).text_size(px(12.0)).text_color(Theme::text_muted()).child(if items.is_empty() { empty } else { tr("orientation.noResults") }));
            }
            for item in options.into_iter().take(40) {
                let (value, current) = (item.id.clone(), selected.clone());
                list = list.child(
                    div()
                        .id(SharedString::from(format!("{id}-option-{}", item.id)))
                        .w_full()
                        .px(px(10.0))
                        .py(px(8.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .rounded(px(6.0))
                        .text_size(px(13.0))
                        .text_color(Theme::text_primary())
                        .cursor_pointer()
                        .hover(|s| s.bg(Theme::surface_inset()))
                        .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, _, _, cx| {
                            let mut ids = current.clone();
                            ids.push(value.clone());
                            apply(roles, ids, cx, this);
                        }))
                        .child(match item.color {
                            Some(color) => div()
                                .size(px(10.0))
                                .flex_none()
                                .rounded_full()
                                .bg(if color != 0 { gpui::rgb(color as u32) } else { Theme::text_muted() })
                                .into_any_element(),
                            None => icon(item.icon, 16.0, Theme::text_tertiary()).into_any_element(),
                        })
                        .child(div().flex_1().min_w_0().truncate().child(SharedString::from(item.name.clone())))
                        .when(!item.dangerous.is_empty(), |d| {
                            d.child(icon("icons/solar-danger-triangle-bold-duotone.svg", 16.0, tw::amber_500()))
                        }),
                );
            }
            gpui::deferred(list).with_priority(300)
        });
        div().relative().child(field).children(list).into_any_element()
    }

    pub(crate) fn ss_answer_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let a = self.server_settings.as_ref()?.orientation.as_ref()?.answer.as_ref()?;
        let (question_id, existing, option) = (a.question.clone(), a.existing, a.option.clone());
        let (title_input, desc_input, channel_query, role_query, emoji_input) =
            (a.title.clone(), a.description.clone(), a.channel_query.clone(), a.role_query.clone(), a.emoji.clone());
        let o = self.server_settings.as_ref()?.orientation.as_ref()?;
        let (number, question_title) = {
            let all: Vec<&OnboardingPrompt> = o.config.prompts.iter().collect();
            let position = all.iter().filter(|p| p.in_onboarding == all.iter().find(|q| q.id == question_id).map(|q| q.in_onboarding).unwrap_or(true)).position(|p| p.id == question_id).unwrap_or(0);
            (position + 1, all.iter().find(|q| q.id == question_id).map(|q| q.title.clone()).unwrap_or_default())
        };
        let roles = self.orientation_role_items();
        let channels = self.orientation_channel_items();
        let risky: Vec<String> = {
            let mut names: Vec<String> = Vec::new();
            for role in roles.iter().filter(|r| option.role_ids.contains(&r.id)) {
                for label in &role.dangerous {
                    if !names.contains(label) {
                        names.push(label.clone());
                    }
                }
            }
            names
        };
        let valid = !option.title.trim().is_empty() && risky.is_empty();
        let section_title = |n: usize, key: &'static str, required: bool| {
            div()
                .flex()
                .gap(px(4.0))
                .text_size(px(13.0))
                .line_height(px(18.0))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(Theme::text_primary())
                .child(format!("{n}. {}", tr(key)))
                .when(required, |d| d.child(div().text_color(tw::red_400()).child("*")))
        };
        let note = |key: &'static str| div().text_size(px(11.0)).line_height(px(16.0)).text_color(Theme::text_muted()).child(tr(key));
        let channel_select = self.orientation_chip_select("ss-answer-channels", channels, option.channel_ids.clone(), &channel_query, tr("orientation.noChannels"), false, window, cx);
        let role_select = self.orientation_chip_select("ss-answer-roles", roles, option.role_ids.clone(), &role_query, tr("orientation.noAssignableRoles"), true, window, cx);

        let emoji_button = div()
            .id("ss-answer-emoji")
            .relative()
            .size(px(48.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(10.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_inset())
            .cursor_pointer()
            .hover(|s| s.border_color(Theme::border_strong()))
            .child(crate::ui::anchor::probe("ss-answer-emoji"))
            .on_click(cx.listener({
                let emoji_input = emoji_input.clone();
                move |this, _, _, cx| {
                    if let Some(anchor) = crate::ui::anchor::bounds("ss-answer-emoji") {
                        // the picker inserts into the field: start from an empty one so the choice replaces the old emoji
                        emoji_input.update(cx, |i, cx| i.set_text("", cx));
                        this.open_field_emoji_picker(emoji_input.clone(), anchor, cx);
                    }
                }
            }))
            .child(if option.emoji.is_empty() {
                icon("icons/solar-emoji-funny-circle-bold.svg", 24.0, Theme::text_muted()).into_any_element()
            } else {
                self.emoji_picture(&option.emoji, 24.0, cx)
            });

        let view = cx.entity().downgrade();
        let body = div()
            .id("ss-answer-body")
            .min_h(px(240.0))
            .max_h(px(520.0))
            .overflow_y_scroll()
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(section_title(1, "orientation.answerStepTitle", true))
                    .child(crate::ui::Field::new("ss-answer-title", &title_input).box_height(44.0))
                    .child(crate::ui::Field::new("ss-answer-description", &desc_input).box_height(44.0)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(section_title(2, "orientation.assignStepTitle", false))
                    .child(div().flex().flex_col().gap(px(6.0)).child(channel_select).child(note("orientation.channelsNote")))
                    .child(div().flex().flex_col().gap(px(6.0)).child(role_select).child(note("orientation.rolesNote")))
                    .when(!risky.is_empty(), |d| {
                        d.child(
                            div()
                                .px(px(14.0))
                                .py(px(12.0))
                                .flex()
                                .gap(px(10.0))
                                .rounded(px(10.0))
                                .border_1()
                                .border_color(alpha(AMBER, 0.4))
                                .bg(alpha(AMBER, 0.1))
                                .text_size(px(13.0))
                                .line_height(px(20.0))
                                .text_color(AMBER)
                                .child(div().mt(px(2.0)).flex_none().child(icon("icons/solar-danger-circle-bold-duotone.svg", 20.0, AMBER)))
                                .child(div().flex_1().child(t_format("orientation.dangerousRole", &[("permissions", &risky.join(", "))]))),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(section_title(3, "orientation.emojiStepTitle", false))
                    .child(note("orientation.emojiNote"))
                    .child(div().flex().child(emoji_button)),
            );
        let footer = div()
            .px(px(20.0))
            .py(px(16.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .border_t_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_overlay())
            .child(div().children(existing.then(|| {
                div()
                    .id("ss-answer-remove")
                    .text_size(px(13.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(RED)
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.8))
                    .on_click(cx.listener(|this, _, _, cx| this.ss_answer_remove(cx)))
                    .child(tr("orientation.removeAnswer"))
            })))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("ss-answer-cancel")
                            .min_h(px(40.0))
                            .px(px(12.0))
                            .flex()
                            .items_center()
                            .rounded(px(12.0))
                            .border_1()
                            .border_color(Theme::border_default())
                            .text_size(px(14.0))
                            .text_color(Theme::text_secondary())
                            .cursor_pointer()
                            .hover(|s| s.bg(Theme::surface_overlay()).text_color(Theme::text_primary()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.ss_answer_close(cx);
                            }))
                            .child(tr("common.cancel")),
                    )
                    .child({
                        let button = primary_button("ss-answer-save", tr("common.save"), None, None, !valid);
                        if valid {
                            button.on_click(cx.listener(|this, _, _, cx| this.ss_answer_save(cx)))
                        } else {
                            button
                        }
                    }),
            );
        Some(
            Dialog::new("ss-answer-dialog")
                .priority(230)
                .max_width(512.0)
                .show_close(false)
                .on_dismiss(move |_, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.ss_answer_close(cx);
                    });
                })
                .child(
                    div()
                        .child(
                            div()
                                .p(px(20.0))
                                .bg(mix(rgb_u(0xa5afd0), Theme::surface_raised(), 0.14))
                                .child(
                                    div()
                                        .pr(px(24.0))
                                        .text_size(px(21.0))
                                        .line_height(px(28.0))
                                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                        .text_color(Theme::text_primary())
                                        .child(t_format("orientation.questionNumber", &[("n", &number.to_string())])),
                                )
                                .child(
                                    div()
                                        .mt(px(4.0))
                                        .text_size(px(13.0))
                                        .line_height(px(22.0))
                                        .text_color(Theme::text_secondary())
                                        .child(SharedString::from(if question_title.is_empty() { tr("orientation.questionTitle").to_owned() } else { question_title })),
                                ),
                        )
                        .child(body)
                        .child(footer),
                )
                .into_any_element(),
        )
    }
}

fn rgb_u(value: u32) -> gpui::Rgba {
    gpui::rgb(value)
}
