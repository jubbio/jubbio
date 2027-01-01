use crate::{app_api::Message, home::HomeView, i18n::tr, rest::polls::PollVoter, theme::{alpha, inter, Theme}, ui::{ConfirmDialog, Dialog}};
use super::suggestions::poll_wire;
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, ScrollHandle, SharedString};
use std::rc::Rc;

#[derive(Clone)]
pub(super) struct PollDetails {
    // Opening the dialog takes a snapshot. Keep that one copy of inline
    // pictures across repaints and page requests.
    message: Rc<Message>,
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
        offset: i64,
        total: i64,
        failed: bool,
        left_scroll: ScrollHandle,
        right_scroll: ScrollHandle,
    },
}

impl HomeView {
    fn is_open_poll(&self, message: &Message) -> bool {
        self.poll_in_scope(message) && !self.message_ui.read_only && self.open_rows().is_some_and(|rows|
            rows.iter().any(|row| row.id == message.id && row.poll.as_ref().is_some_and(|poll|
                message.poll.as_ref().is_some_and(|initial| initial["id"] == poll["id"]))))
    }

    pub(super) fn poll_ending(&self, id: &str) -> bool {
        self.message_ui.poll_details.as_ref().is_some_and(|details|
            details.busy && matches!(details.mode, Mode::End) && details.message.id == id)
    }

    fn can_end_poll(&self, message: &Message) -> bool {
        self.is_open_poll(message) && !self.message_ui.polls_voting.contains_key(&message.id)
            && self.open_rows().is_some_and(|rows| rows.iter().any(|row|
                row.id == message.id && self.message_own(row) && row.poll.as_ref().is_some_and(|poll|
                    poll_wire::active(poll, chrono::Utc::now().timestamp_millis()))))
    }

    pub(super) fn discard_stale_poll_details(&mut self) {
        if self.message_ui.poll_details.as_ref().is_some_and(|details|
            !self.is_open_poll(&details.message) ||
            match details.mode {
                Mode::End => !self.can_end_poll(&details.message),
                Mode::Voters { .. } => !self.poll_voters_allowed(&details.message),
            }) {
            self.message_ui.poll_details = None;
        }
    }

    pub(super) fn confirm_poll_end(&mut self, message: Message, cx: &mut Context<Self>) {
        if !self.can_end_poll(&message) {
            return;
        }
        self.message_ui.poll_details = Some(PollDetails {
            message: Rc::new(message), request: crate::navigation::next_request_epoch(), busy: false, mode: Mode::End,
        });
        cx.notify();
    }

    pub(super) fn show_poll_voters(&mut self, message: Message, cx: &mut Context<Self>) {
        let Some(poll) = &message.poll else { return };
        if self.message_ui.read_only || !self.poll_voters_allowed(&message) {
            return;
        }
        let answers = poll_wire::tallies(poll);
        let Some(selected) = poll_wire::first_leader(&answers) else { return };
        self.message_ui.poll_details = Some(PollDetails {
            message: Rc::new(message), request: crate::navigation::next_request_epoch(), busy: false,
            mode: Mode::Voters {
                answers, selected, rows: Vec::new(), offset: 0, total: 0, failed: false,
                left_scroll: ScrollHandle::new(), right_scroll: ScrollHandle::new(),
            },
        });
        self.load_poll_voters(cx);
    }

    /// Keep the selected answer across live updates. If its vote count changes,
    /// drop any pending page so a late response cannot put previous voters back.
    pub(crate) fn sync_poll_voter_counts(&mut self, id: &str, cx: &mut Context<Self>) {
        self.discard_stale_poll_details();
        if !self.message_ui.poll_details.as_ref()
            .is_some_and(|d| d.message.id == id && matches!(d.mode, Mode::Voters { .. })) { return; }
        let Some(poll) = self.open_rows().and_then(|rows| rows.iter().find(|r| r.id == id))
            .and_then(|row| row.poll.as_ref()) else { return };
        let updated = poll_wire::tallies(poll);
        let Some(details) = self.message_ui.poll_details.as_mut() else { return };
        let Mode::Voters { answers, selected, rows, offset, total, right_scroll, .. } = &mut details.mode else { return };
        let selected_count = |list: &[(String, String, i64)]| list.iter()
            .find(|(answer, ..)| answer == selected).map(|(_, _, count)| *count);
        let next = selected_count(&updated);
        let reload = next != selected_count(answers);
        *answers = updated;
        if next.is_none() {
            let Some(best) = poll_wire::first_leader(answers) else { self.message_ui.poll_details = None; return };
            *selected = best;
        }
        if reload {
            rows.clear();
            *offset = 0;
            *total = 0;
            *right_scroll = ScrollHandle::new();
            details.busy = false;
            details.request = crate::navigation::next_request_epoch();
            self.load_poll_voters(cx);
        }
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
        if !self.can_end_poll(&details.message) { self.discard_stale_poll_details(); cx.notify(); return; }
        let request = details.request;
        let message = details.message.clone();
        let (guild, channel, id) = (message.guild_id.clone(), message.channel_id.clone(), message.id.clone());
        let generation = self.realtime.generation;
        self.message_ui.poll_details.as_mut().unwrap().busy = true;
        self.run_in_background(
            move |api| super::suggestions::end_poll(&api, &guild, &channel, &id),
            move |this, response, cx| {
                if this.realtime.generation != generation { return; }
                if this.message_ui.poll_details.as_ref().is_some_and(|details| details.request == request) {
                    this.message_ui.poll_details = None;
                }
                if this.is_open_poll(&message) {
                    this.receive_poll_write(&message.id, response, false, cx);
                }
                cx.notify();
            }, cx,
        );
        cx.notify();
    }

    fn load_poll_voters(&mut self, cx: &mut Context<Self>) {
        self.discard_stale_poll_details();
        let Some(details) = self.message_ui.poll_details.as_mut().filter(|details| !details.busy) else { return };
        let Mode::Voters { selected, offset, failed, .. } = &mut details.mode else { return };
        *failed = false;
        details.busy = true;
        let (guild, channel, id, answer) = (details.message.guild_id.clone(), details.message.channel_id.clone(), details.message.id.clone(), selected.clone());
        let offset = *offset;
        let request = details.request;
        let generation = self.realtime.generation;
        self.run_in_background(
            move |api| super::suggestions::voters(&api, &guild, &channel, &id, &answer, offset),
            move |this, response, cx| {
                if this.realtime.generation != generation { return; }
                this.discard_stale_poll_details();
                let Some(details) = this.message_ui.poll_details.as_mut().filter(|details| details.request == request) else { return };
                if response.as_ref().is_err_and(|e| matches!(e.status, Some(403 | 404))) {
                    let id = details.message.id.clone();
                    this.message_ui.poll_details = None;
                    this.refresh_open_poll(&id, true, cx);
                    cx.notify();
                    return;
                }
                details.busy = false;
                let Mode::Voters { rows, total, offset, failed, .. } = &mut details.mode else { return };
                match response {
                    Ok(page) => {
                        *offset = if page.voters.is_empty() { page.total } else { *offset + page.voters.len() as i64 };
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
        let Mode::Voters { answers, selected, rows, offset, total, right_scroll, .. } = &mut details.mode else { return };
        if selected == answer || !answers.iter().any(|(id, ..)| id == answer) { return; }
        *selected = answer.to_owned();
        rows.clear();
        *offset = 0;
        *right_scroll = ScrollHandle::new();
        *total = 0;
        details.busy = false;
        details.request = crate::navigation::next_request_epoch();
        self.load_poll_voters(cx);
    }

    pub(super) fn poll_details_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.discard_stale_poll_details();
        let details = self.message_ui.poll_details.clone()?;
        if !self.is_open_poll(&details.message) { return None; }
        let busy = details.busy;
        let dismiss = cx.entity();
        match &details.mode {
            Mode::End => Some(ConfirmDialog::new("poll-end", tr("poll.endConfirmTitle"))
                .description(tr("poll.endConfirmDesc"))
                .confirm_label(tr("poll.endConfirmButton"))
                .danger().loading(busy).cancel_disabled(busy)
                .on_dismiss(move |_, cx| dismiss.update(cx, |this, cx| { this.dismiss_poll_details(cx); }))
                .on_cancel(cx.listener(|this, _, _, cx| { this.dismiss_poll_details(cx); }))
                .on_confirm(cx.listener(|this, _, _, cx| this.finish_poll(cx)))
                .into_any_element()),
            Mode::Voters { answers, selected, rows, offset, total, failed, left_scroll, right_scroll } => {
                let question = details.message.poll.as_ref().and_then(|poll| poll["question"].as_str()).unwrap_or("").to_owned();
                // left column: the answer list (React w-28 sidebar with per-answer counts)
                let mut answers_list = div().id("poll-voters-answers").flex_1().min_h_0().overflow_y_scroll().track_scroll(left_scroll);
                for (id, label, count) in answers.clone() {
                    let active = *selected == id;
                    answers_list = answers_list.child(
                        div().id(SharedString::from(format!("poll-voters-answer-{id}")))
                            .debug_selector(|| format!("poll-voters-answer-{id}"))
                            .w_full().flex_none().flex().items_center().gap(px(8.0))
                            .px(px(12.0)).py(px(10.0))
                            .border_l_2().border_color(if active { Theme::accent_primary() } else { alpha(Theme::accent_primary(), 0.0) })
                            .when(active, |row| row.bg(Theme::accent_subtle()))
                            .when(!active, |row| row.cursor_pointer().tab_index(0)
                                .focus(|s| s.bg(Theme::interactive_hover()))
                                .hover(|s| s.bg(Theme::interactive_hover()))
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
                    .child(div().min_w_0().text_size(px(11.0)).text_color(Theme::text_muted()).flex().items_center().gap(px(4.0))
                        .child(div().min_w_0().truncate().font(inter(FontWeight::MEDIUM)).text_color(Theme::text_secondary()).child(SharedString::from(answer_text)))
                        .child("·")
                        .child(SharedString::from(format!("{} {}", total, tr("poll.totalVotes")))));
                // right column body: skeletons / empty / voter rows (+ load more)
                let empty = rows.is_empty();
                let can_load = *offset < *total || *failed;
                let more = (can_load || busy).then(|| {
                    let label = if busy {
                        tr("common.loading").to_owned()
                    } else if *failed {
                        tr("common.retry").to_owned()
                    } else {
                        tr("poll.showMore").to_owned()
                    };
                    div().id("poll-voters-more").w_full().flex_none().py(px(10.0))
                        .debug_selector(|| "poll-voters-more".into())
                        .text_size(px(12.0)).font(inter(FontWeight::MEDIUM)).text_color(Theme::text_muted())
                        .when(busy, |b| b.opacity(0.5))
                        .when(!busy, |b| b.cursor_pointer().tab_index(0)
                            .focus(|s| s.bg(Theme::interactive_hover()).text_color(Theme::text_secondary()))
                            .hover(|s| s.bg(Theme::interactive_hover()).text_color(Theme::text_secondary())))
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
                        .when(!*failed, |area| area.child(tr("poll.noVoters")))
                        .children(more)
                        .into_any_element()
                } else {
                    let mut list = div().id("poll-voters-rows").flex_1().min_h_0().overflow_y_scroll().track_scroll(right_scroll);
                    for voter in rows {
                        let member = self.data().and_then(|data| data.dms.iter().find(|dm| dm.channel_id == details.message.channel_id))
                            .and_then(|dm| dm.participants.iter().find(|person| person.user_id == voter.user_id));
                        let name = [voter.display_name.as_str(), member.map_or("", |p| p.display_name.as_str()),
                            voter.username.as_str(), member.map_or("", |p| p.username.as_str())]
                            .into_iter().find(|name| !name.trim().is_empty()).map(str::to_owned)
                            .unwrap_or_else(|| format!("#{}", voter.user_id));
                        let username = if voter.username.trim().is_empty() {
                            member.map_or(String::new(), |p|p.username.clone())
                        } else { voter.username.clone() };
                        let avatar_url = voter.avatar_url.as_ref().filter(|url| !url.trim().is_empty())
                            .or_else(|| member.and_then(|p| p.avatar_url.as_ref())).cloned();
                        let avatar = self.avatar(avatar_url.as_deref(), &name, 36.0, 14.0, cx);
                        let avatar = crate::profile_effects::avatar(voter.user_id, 36., avatar, false);
                        list = list.child(
                            div().debug_selector(|| format!("poll-voter-{}", voter.user_id))
                                .flex().items_center().gap(px(12.0)).px(px(16.0)).py(px(10.0)).flex_none()
                                .hover(|s| s.bg(Theme::interactive_hover()))
                                .child(avatar)
                                .child(div().flex_1().min_w_0().flex().flex_col()
                                    .child(div().text_size(px(14.0)).font(inter(FontWeight::MEDIUM)).text_color(Theme::text_secondary()).truncate().child(name))
                                    .when(!username.is_empty(), |row| row.child(div().text_size(px(12.0)).text_color(Theme::text_muted())
                                        .truncate().child(SharedString::from(format!("@{username}")))))),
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
                                div().rounded(px(16.0)).overflow_hidden().bg(Theme::surface_raised()).flex().flex_col()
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
