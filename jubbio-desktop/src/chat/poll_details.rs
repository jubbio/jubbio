use crate::{app_api::Message, home::HomeView, i18n::{tr}, rest::polls::{self, GetPollVotersParams, PollVoter}, theme::{alpha, inter, Theme}, ui::{ConfirmDialog, Dialog}};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, ScrollHandle, SharedString};

#[derive(Clone)]
pub(super) struct PollDetails {
    message: Message,
    request: u64,
    busy: bool,
    mode: Mode,
}

#[derive(Clone)]
enum Mode {
    End,
    Voters {
        answers: Vec<(String, String, i64)>,
        selected: String,
        rows: Vec<PollVoter>,
        total: i64,
        failed: bool,
        left_scroll: ScrollHandle,
        right_scroll: ScrollHandle,
    },
}

fn is_active(poll: &serde_json::Value) -> bool {
    poll["is_finalized"] != true && !poll["expires_at"].as_str()
        .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
        .is_some_and(|date| date <= chrono::Utc::now())
}

impl HomeView {
    fn is_open_poll(&self, message: &Message) -> bool {
        self.open_scope().is_some_and(|(guild, channel)| guild.as_deref() == Some(&message.guild_id)
            && channel == message.channel_id)
    }

    pub(super) fn confirm_poll_end(&mut self, message: Message, cx: &mut Context<Self>) {
        if !self.is_open_poll(&message) || !self.message_own(&message) || !message.poll.as_ref().is_some_and(is_active) {
            return;
        }
        self.message_ui.poll_details = Some(PollDetails {
            message, request: crate::navigation::next_request_epoch(), busy: false, mode: Mode::End,
        });
        cx.notify();
    }

    pub(super) fn show_poll_voters(&mut self, message: Message, cx: &mut Context<Self>) {
        let Some(poll) = &message.poll else { return };
        if !self.is_open_poll(&message) || poll["is_anonymous"] == true || poll["total_votes"].as_i64().unwrap_or(0) <= 0 {
            return;
        }
        let mut answers = poll["answers"].as_array().into_iter().flatten().collect::<Vec<_>>();
        answers.sort_by_key(|answer| answer["position"].as_i64().unwrap_or(0));
        let answers = answers.into_iter().filter_map(|answer| Some((
            crate::wire::id(&answer["id"])?,
            answer["text"].as_str()?.to_owned(),
            answer["vote_count"].as_i64().unwrap_or(0),
        ))).collect::<Vec<_>>();
        // React opens on the answer with the most votes
        let Some((selected, _, _)) = answers.iter().max_by_key(|(_, _, count)| *count) else { return };
        let selected = selected.clone();
        self.message_ui.poll_details = Some(PollDetails {
            message, request: crate::navigation::next_request_epoch(), busy: false,
            mode: Mode::Voters {
                answers, selected, rows: Vec::new(), total: 0, failed: false,
                left_scroll: ScrollHandle::new(), right_scroll: ScrollHandle::new(),
            },
        });
        self.load_poll_voters(cx);
    }

    pub(super) fn dismiss_poll_details(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(details) = &self.message_ui.poll_details else { return false };
        if !matches!(details.mode, Mode::End) || !details.busy {
            self.message_ui.poll_details = None;
            cx.notify();
        }
        true
    }

    fn finish_poll(&mut self, cx: &mut Context<Self>) {
        let Some(details) = self.message_ui.poll_details.as_ref().filter(|details| !details.busy && matches!(details.mode, Mode::End)) else { return };
        if !self.is_open_poll(&details.message) || !self.message_own(&details.message) { return; }
        let request = details.request;
        let message = details.message.clone();
        let (guild, channel, id) = (message.guild_id.clone(), message.channel_id.clone(), message.id.clone());
        let generation = self.realtime.generation;
        self.message_ui.poll_details.as_mut().unwrap().busy = true;
        self.run_in_background(
            move |api| polls::end_poll(&api, &guild, &channel, &id),
            move |this, response, cx| {
                if this.realtime.generation != generation { return; }
                if this.message_ui.poll_details.as_ref().is_some_and(|details| details.request == request) {
                    this.message_ui.poll_details = None;
                }
                if this.is_open_poll(&message) {
                    if let Some(poll) = response.ok().and_then(|poll| serde_json::to_value(poll).ok()) {
                        if let Some(row) = this.open_rows_mut().and_then(|rows| rows.iter_mut().find(|row| row.id == message.id)) {
                            row.poll = Some(poll);
                        }
                    }
                }
                cx.notify();
            }, cx,
        );
        cx.notify();
    }

    fn load_poll_voters(&mut self, cx: &mut Context<Self>) {
        let Some(details) = self.message_ui.poll_details.as_mut().filter(|details| !details.busy) else { return };
        let Mode::Voters { selected, rows, failed, .. } = &mut details.mode else { return };
        *failed = false;
        details.busy = true;
        let (guild, channel, id, answer) = (details.message.guild_id.clone(), details.message.channel_id.clone(), details.message.id.clone(), selected.clone());
        let offset = rows.len() as i64;
        let request = details.request;
        let generation = self.realtime.generation;
        self.run_in_background(
            move |api| polls::get_poll_voters(&api, &guild, &channel, &id, &answer, Some(&GetPollVotersParams { limit: Some(20), offset: Some(offset) })),
            move |this, response, cx| {
                if this.realtime.generation != generation { return; }
                let Some(details) = this.message_ui.poll_details.as_mut().filter(|details| details.request == request) else { return };
                details.busy = false;
                let Mode::Voters { rows, total, failed, .. } = &mut details.mode else { return };
                match response {
                    Ok(page) => {
                        for voter in page.voters {
                            if !rows.iter().any(|row| row.user_id == voter.user_id) { rows.push(voter); }
                        }
                        *total = page.total;
                    }
                    Err(_) => *failed = true,
                }
                cx.notify();
            }, cx,
        );
        cx.notify();
    }

    fn choose_poll_answer(&mut self, answer: &str, cx: &mut Context<Self>) {
        let Some(details) = self.message_ui.poll_details.as_mut() else { return };
        let Mode::Voters { answers, selected, rows, total, .. } = &mut details.mode else { return };
        if selected == answer || !answers.iter().any(|(id, ..)| id == answer) { return; }
        *selected = answer.to_owned();
        rows.clear();
        *total = 0;
        details.busy = false;
        details.request = crate::navigation::next_request_epoch();
        self.load_poll_voters(cx);
    }

    pub(super) fn poll_details_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let details = self.message_ui.poll_details.clone()?;
        if !self.is_open_poll(&details.message) { return None; }
        let busy = details.busy;
        let dismiss = cx.entity();
        match &details.mode {
            Mode::End => Some(ConfirmDialog::new("poll-end", tr("poll.endConfirmTitle"))
                .description(tr("poll.endConfirmDesc"))
                .confirm_label(tr("poll.endPoll"))
                .danger().loading(busy).cancel_disabled(busy)
                .on_dismiss(move |_, cx| dismiss.update(cx, |this, cx| { this.dismiss_poll_details(cx); }))
                .on_cancel(cx.listener(|this, _, _, cx| { this.dismiss_poll_details(cx); }))
                .on_confirm(cx.listener(|this, _, _, cx| this.finish_poll(cx)))
                .into_any_element()),
            Mode::Voters { answers, selected, rows, total, failed, left_scroll, right_scroll } => {
                let question = details.message.poll.as_ref().and_then(|poll| poll["question"].as_str()).unwrap_or("").to_owned();
                // left column: the answer list (React w-28 sidebar with per-answer counts)
                let mut answers_list = div().id("poll-voters-answers").flex_1().min_h_0().overflow_y_scroll().track_scroll(left_scroll);
                for (id, label, count) in answers.clone() {
                    let active = *selected == id;
                    answers_list = answers_list.child(
                        div().id(SharedString::from(format!("poll-voters-answer-{id}")))
                            .w_full().flex_none().flex().items_center().gap(px(8.0))
                            .px(px(12.0)).py(px(10.0))
                            .border_l_2().border_color(if active { Theme::accent_primary() } else { alpha(Theme::accent_primary(), 0.0) })
                            .when(active, |row| row.bg(Theme::accent_subtle()))
                            .when(!active, |row| row.cursor_pointer().hover(|s| s.bg(Theme::interactive_hover()))
                                .on_click(cx.listener(move |this, _, _, cx| this.choose_poll_answer(&id, cx))))
                            .child(div().flex_1().min_w_0().truncate().text_size(px(12.0))
                                .when(active, |t| t.font(inter(FontWeight::MEDIUM)).text_color(Theme::text_secondary()))
                                .when(!active, |t| t.text_color(Theme::text_tertiary()))
                                .child(SharedString::from(label)))
                            .child(div().flex_none().text_size(px(11.0)).font(inter(FontWeight::MEDIUM))
                                .text_color(if active { Theme::accent_primary_text() } else { Theme::text_muted() })
                                .child(SharedString::from(count.to_string()))),
                    );
                }
                // right column header: "{answer} · {total} oy"
                let answer_text = answers.iter().find(|(id, ..)| id == selected).map(|(_, text, _)| text.clone()).unwrap_or_default();
                let right_head = div().h(px(36.0)).flex_none().px(px(12.0)).flex().items_center()
                    .border_b_1().border_color(Theme::border_subtle())
                    .child(div().text_size(px(11.0)).text_color(Theme::text_muted()).flex().items_center().gap(px(4.0))
                        .child(div().font(inter(FontWeight::MEDIUM)).text_color(Theme::text_secondary()).child(SharedString::from(answer_text)))
                        .child("·")
                        .child(SharedString::from(format!("{} {}", total, tr("poll.totalVotes")))));
                // right column body: skeletons / empty / voter rows (+ load more)
                let empty = rows.is_empty();
                let can_load = (rows.len() as i64) < *total || *failed;
                let more = (can_load || busy).then(|| {
                    let label = if busy {
                        tr("common.loading").to_owned()
                    } else if *failed {
                        tr("common.retry").to_owned()
                    } else {
                        tr("poll.showMore").to_owned()
                    };
                    div().id("poll-voters-more").w_full().flex_none().py(px(10.0))
                        .text_size(px(12.0)).font(inter(FontWeight::MEDIUM)).text_color(Theme::text_muted())
                        .when(busy, |b| b.opacity(0.5))
                        .when(!busy, |b| b.cursor_pointer().hover(|s| s.bg(Theme::interactive_hover()).text_color(Theme::text_secondary())))
                        .child(SharedString::from(label))
                        .on_click(cx.listener(|this, _, _, cx| this.load_poll_voters(cx)))
                        .into_any_element()
                });
                let voters_area = if empty && busy {
                    // React VoterSkeleton: five pulsing placeholder rows
                    let mut skeletons = div().flex_1().min_h_0().p(px(8.0)).flex().flex_col().gap(px(2.0));
                    for _ in 0..5 {
                        skeletons = skeletons.child(
                            div().flex().items_center().gap(px(12.0)).px(px(16.0)).py(px(10.0)).flex_none()
                                .child(div().size(px(36.0)).flex_none().rounded_full().bg(alpha(Theme::surface_inset(), 0.4)))
                                .child(div().flex_1().flex().flex_col().gap(px(6.0))
                                    .child(div().h(px(12.0)).w(px(96.0)).rounded(px(4.0)).bg(alpha(Theme::surface_inset(), 0.4)))
                                    .child(div().h(px(10.0)).w(px(64.0)).rounded(px(4.0)).bg(alpha(Theme::surface_inset(), 0.4)))),
                        );
                    }
                    skeletons.into_any_element()
                } else if empty {
                    div().flex_1().flex().flex_col().items_center().justify_center()
                        .text_size(px(14.0)).text_color(Theme::text_muted())
                        .child(tr("poll.noVoters"))
                        .children(more)
                        .into_any_element()
                } else {
                    let mut list = div().id("poll-voters-rows").flex_1().min_h_0().overflow_y_scroll().track_scroll(right_scroll);
                    for voter in rows.clone() {
                        let name = if voter.display_name.is_empty() { voter.username.clone() } else { voter.display_name.clone() };
                        let username = voter.username.clone();
                        let avatar = self.avatar(voter.avatar_url.as_deref(), &name, 36.0, 14.0, cx);
                        list = list.child(
                            div().flex().items_center().gap(px(12.0)).px(px(16.0)).py(px(10.0)).flex_none()
                                .hover(|s| s.bg(Theme::interactive_hover()))
                                .child(avatar)
                                .child(div().flex_1().min_w_0().flex().flex_col()
                                    .child(div().text_size(px(14.0)).font(inter(FontWeight::MEDIUM)).text_color(Theme::text_secondary()).truncate().child(name))
                                    .child(div().text_size(px(12.0)).text_color(Theme::text_muted()).truncate().child(SharedString::from(format!("@{username}"))))),
                        );
                    }
                    list.children(more).into_any_element()
                };
                Some(Dialog::new("poll-voters").bare().max_width(512.0)
                    .on_dismiss(move |_, cx| dismiss.update(cx, |this, cx| { this.dismiss_poll_details(cx); }))
                    // React: a p-px gradient ring (border-strong/40 → border-default/20) around a
                    // surface-raised/95 rounded-2xl card; the visible header is the poll question.
                    .child(
                        div().p(px(1.0)).rounded(px(16.0)).shadow_lg()
                            .bg(gpui::linear_gradient(
                                135.0,
                                gpui::linear_color_stop(alpha(Theme::border_strong(), 0.4), 0.0),
                                gpui::linear_color_stop(alpha(Theme::border_default(), 0.2), 1.0),
                            ))
                            .child(
                                div().rounded(px(16.0)).overflow_hidden().bg(alpha(Theme::surface_raised(), 0.95)).flex().flex_col()
                                    .child(div().px(px(16.0)).pt(px(16.0)).pb(px(12.0)).border_b_1().border_color(Theme::border_subtle())
                                        .child(div().text_size(px(15.0)).font(inter(FontWeight::SEMIBOLD)).text_color(Theme::text_primary())
                                            .child(SharedString::from(question.clone()))))
                                    .child(div().h(px(320.0)).flex()
                                        .child(div().w(px(112.0)).flex_none().flex().flex_col().border_r_1().border_color(Theme::border_subtle())
                                            .child(div().h(px(36.0)).flex_none().flex().items_center().justify_center().border_b_1().border_color(Theme::border_subtle())
                                                .child(div().text_size(px(11.0)).font(inter(FontWeight::MEDIUM)).text_color(Theme::text_muted())
                                                    .child(tr("poll.options"))))
                                            .child(answers_list))
                                        .child(div().flex_1().min_w_0().flex().flex_col()
                                            .child(right_head)
                                            .child(voters_area)),
                                    ),
                            ),
                    )
                    .into_any_element())
            }
        }
    }
}
