//! Native versions of StageTopicDialog, StageDock and the invitation alert.
use super::*;
use crate::input::{Cancel, Edited, Submit};
use crate::ui::{Btn, Checkbox, ConfirmDialog, Dialog, Field};

impl HomeView {
    pub(super) fn open_stage_editor(&mut self, topic: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| TextInput::new(tr("stage.topicPlaceholder"), false, cx).with_max_len(120));
        input.update(cx, |input, cx| input.set_text(topic.unwrap_or_default(), cx));
        cx.subscribe(&input, |_, _, _: &Edited, cx| cx.notify()).detach();
        cx.subscribe(&input, |this, _, _: &Submit, cx| this.submit_stage_editor(cx))
            .detach();
        cx.subscribe(&input, |this, _, _: &Cancel, cx| this.close_stage_editor(cx))
            .detach();
        input.read(cx).focus(window);
        let ui = &mut self.voice.stage_ui;
        ui.editor = Some((topic.is_none(), input));
        ui.notify = false;
        ui.ending = false;
        cx.notify();
    }

    fn close_stage_editor(&mut self, cx: &mut Context<Self>) {
        let ui = &mut self.voice.stage_ui;
        if ui.sending.is_some() {
            return;
        }
        ui.editor = None;
        ui.ending = false;
        ui.notify = false;
        cx.notify();
    }

    fn submit_stage_editor(&mut self, cx: &mut Context<Self>) {
        let Some((start, input)) = self.voice.stage_ui.editor.clone() else {
            return;
        };
        let text = input.read(cx).text().trim().to_owned();
        if !text.is_empty() {
            self.send_stage(if start { "start" } else { "set_topic" }, None, Some(&text), cx);
        }
    }

    // Render in the window overlay layer so the guild sidebar and chat do not offset the dialog.
    pub(crate) fn stage_editor(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.voice.stage_ui.editor.is_none() && !self.voice.stage_ui.ending {
            return None;
        }
        let active = self
            .voice
            .channel_id
            .as_deref()
            .is_some_and(|id| self.is_stage_channel(id));
        if !active || self.voice.status != VoiceStatus::Joined {
            self.voice.stage_ui.editor = None;
            self.voice.stage_ui.ending = false;
            return None;
        }
        let ui = &self.voice.stage_ui;
        let busy = ui.sending.is_some();
        let view = cx.entity();
        if ui.ending {
            return Some(
                ConfirmDialog::new("stage-end", tr("stage.end"))
                    .danger()
                    .icon(crate::server::channel_type_icon("stage"))
                    .description(tr("stage.endConfirm"))
                    .confirm_label(tr("stage.end"))
                    .loading(busy)
                    .cancel_disabled(busy)
                    .on_confirm(cx.listener(|this, _, _, cx| this.send_stage("end", None, None, cx)))
                    .on_cancel(cx.listener(|this, _, _, cx| this.close_stage_editor(cx)))
                    .on_dismiss(move |_, cx| view.update(cx, |this, cx| this.close_stage_editor(cx)))
                    .into_any_element(),
            );
        }
        let (start, input) = ui.editor.as_ref()?;
        let text = input.read(cx).text();
        let heading = tr(if *start { "stage.start" } else { "stage.editTopic" });
        let mut form = div()
            .debug_selector(|| "stage-topic-dialog".into())
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .pr(px(32.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(mic_badge(44., 24.))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(crate::ui::dialog::dialog_title(heading, 18.))
                            .child(crate::ui::dialog::dialog_description(tr("stage.topicHint"), 14.)),
                    ),
            )
            .child(
                Field::new("stage-topic-field", input)
                    .label(tr("stage.topic"))
                    .label_size(14.)
                    .label_right(
                        div()
                            .text_size(px(12.))
                            .text_color(Theme::text_muted())
                            .child(format!("{}/120", text.chars().count())),
                    ),
            );
        if *start && self.may_announce_stage() {
            form = form.child(
                div()
                    .id("stage-notify")
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(Theme::border_default())
                    .bg(Theme::surface_overlay())
                    .p(px(12.))
                    .text_size(px(14.))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .cursor_pointer()
                    .hover(|s| s.bg(Theme::interactive_hover()))
                    .child(Checkbox::new("stage-notify-check", ui.notify))
                    .child(div().flex_1().child(tr("stage.notifyEveryone")))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.voice.stage_ui.sending.is_none() {
                            this.voice.stage_ui.notify ^= true;
                            cx.notify();
                        }
                    })),
            );
        }
        form = form.child(
            Btn::new("stage-submit", tr(if *start { "stage.start" } else { "stage.save" }))
                .loading(busy)
                .disabled(busy || text.trim().is_empty())
                .on_click(cx.listener(|this, _, _, cx| this.submit_stage_editor(cx))),
        );
        Some(
            Dialog::new("stage-editor")
                .plain()
                .max_width(448.)
                .show_close(!busy)
                .on_dismiss(move |_, cx| view.update(cx, |this, cx| this.close_stage_editor(cx)))
                .child(form)
                .into_any_element(),
        )
    }

    pub(super) fn stage_invitation(cx: &Context<Self>) -> gpui::Div {
        let button = |accept: bool| {
            let (id, action, label) = if accept {
                ("stage-accept-me", "accept", "stage.accept")
            } else {
                ("stage-decline-me", "decline", "stage.decline")
            };
            div()
                .id(id)
                .debug_selector(move || id.to_string())
                .h(px(36.))
                .px(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.))
                .cursor_pointer()
                .when(accept, |d| {
                    d.bg(Theme::accent_primary())
                        .text_color(Theme::text_on_accent())
                        .hover(|s| s.bg(Theme::accent_primary_hover()))
                })
                .when(!accept, |d| {
                    d.bg(Theme::surface_inset())
                        .text_color(Theme::text_secondary())
                        .hover(|s| s.text_color(Theme::text_primary()))
                })
                .child(tr(label))
                .on_click(cx.listener(move |this, _, _, cx| this.send_stage(action, None, None, cx)))
        };
        div()
            .absolute()
            .bottom(px(96.))
            .left(px(12.))
            .right(px(12.))
            .flex()
            .justify_center()
            .child(
                div()
                    .id("stage-invite-alert")
                    .occlude()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_center()
                    .gap_x(px(16.))
                    .gap_y(px(12.))
                    .rounded(px(16.))
                    .border_1()
                    .border_color(alpha(tw::pink_500(), 0.3))
                    .bg(Theme::surface_overlay())
                    .shadow_xl()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_center()
                            .gap_x(px(16.))
                            .gap_y(px(12.))
                            .p(px(12.))
                            .rounded(px(16.))
                            .bg(alpha(tw::pink_500(), 0.08))
                            .text_size(px(14.))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .child(
                                div()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(12.))
                                    .text_color(Theme::text_primary())
                                    .child(center(36.).rounded_full().bg(tw::pink_500()).child(icon(
                                        crate::server::channel_type_icon("stage"),
                                        20.,
                                        tw::white(),
                                    )))
                                    .child(tr("stage.invited")),
                            )
                            .child(div().flex().gap(px(8.)).child(button(true)).child(button(false))),
                    ),
            )
    }

    pub(in crate::voice::panel) fn step_down(floating: bool, cx: &Context<Self>) -> AnyElement {
        let label = tr("stage.stepDown");
        let key = div()
            .id("stage-step-down")
            .debug_selector(|| "stage-step-down".into())
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .cursor_pointer()
            .bg(Theme::surface_inset())
            .text_color(Theme::text_secondary())
            .hover(|s| s.bg(Theme::interactive_hover()))
            .child(icon(
                "icons/solar-users-group-rounded-bold.svg",
                if floating { 16. } else { 22. },
                Theme::text_secondary(),
            ))
            .on_click(cx.listener(|this, _, _, cx| this.send_stage("to_audience", None, None, cx)));
        if floating {
            div()
                .absolute()
                .bottom(px(88.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    key.h(px(32.))
                        .px(px(12.))
                        .rounded_full()
                        .shadow_lg()
                        .text_size(px(12.))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .child(label),
                )
                .into_any_element()
        } else {
            key.size(px(40.))
                .rounded(px(8.))
                .simple_tooltip("stage-down-tip", label)
                .into_any_element()
        }
    }

    pub(super) fn stage_dock(&mut self, me: &Member, live: bool, cx: &mut Context<Self>) -> AnyElement {
        if me.speaker() && live {
            return div()
                .absolute()
                .inset_0()
                .when(self.stage_width() < 480., |d| d.child(Self::step_down(true, cx)))
                .child(self.voice_control_bar(false, cx))
                .into_any_element();
        }
        let lowered = me.hand_raised_at.is_some() && !me.stage_moderator;
        let (action, label, glyph, can_act) = if me.stage_moderator {
            (
                "become_speaker",
                "stage.becomeSpeaker",
                "icons/solar-microphone-bold.svg",
                true,
            )
        } else if lowered {
            (
                "cancel_request",
                "stage.lowerHand",
                "icons/solar-hand-shake-bold-duotone.svg",
                !me.stage_invited,
            )
        } else {
            (
                "request",
                "stage.raiseHand",
                "icons/solar-hand-shake-bold-duotone.svg",
                me.stage_can_request && !me.stage_invited,
            )
        };
        let disabled = !live || !can_act || self.voice.stage_ui.sending.is_some();
        let (bg, fg) = if disabled {
            (Theme::surface_inset(), Theme::text_muted())
        } else if lowered {
            (tw::amber_400(), tw::black())
        } else {
            (Theme::accent_primary(), Theme::text_on_accent())
        };
        let deaf = self.voice.self_deaf;
        let dock = div()
            .id("stage-audience-dock")
            .debug_selector(|| "stage-audience-dock".into())
            .occlude()
            .flex()
            .items_center()
            .gap(px(4.))
            .p(px(6.))
            .rounded(px(16.))
            .border_1()
            .border_color(alpha(Theme::surface_inset(), 0.5))
            .bg(crate::theme::darker(Theme::surface_overlay(), 0.10))
            .shadow_lg()
            .child(
                div()
                    .id(SharedString::from(format!("stage-{action}-me")))
                    .debug_selector(move || {
                        if disabled {
                            format!("stage-{action}-disabled")
                        } else {
                            format!("stage-{action}-me")
                        }
                    })
                    .flex()
                    .min_w_0()
                    .h(px(40.))
                    .items_center()
                    .gap(px(8.))
                    .px(px(16.))
                    .rounded(px(8.))
                    .bg(bg)
                    .text_color(fg)
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_size(px(14.))
                    .child(icon(glyph, 20., fg))
                    .child(div().min_w_0().truncate().child(tr(label)))
                    .when(!disabled, |d| {
                        d.cursor_pointer()
                            .hover(move |s| {
                                s.bg(if lowered {
                                    tw::amber_500()
                                } else {
                                    Theme::accent_primary_hover()
                                })
                            })
                            .on_click(cx.listener(move |this, _, _, cx| this.send_stage(action, None, None, cx)))
                    }),
            )
            .child(
                center(40.)
                    .id("stage-deaf")
                    .rounded(px(8.))
                    .cursor_pointer()
                    .when(deaf, |d| {
                        d.bg(alpha(tw::red_500(), 0.2))
                            .hover(|s| s.bg(alpha(tw::red_500(), 0.3)))
                    })
                    .when(!deaf, |d| {
                        d.bg(Theme::surface_inset()).hover(|s| s.bg(Theme::interactive_hover()))
                    })
                    .child(icon(
                        if deaf {
                            "icons/jubbio-headphones-bold-muted-24.svg"
                        } else {
                            "icons/solar-headphones-round-bold.svg"
                        },
                        24.,
                        if deaf { tw::red_400() } else { Theme::text_secondary() },
                    ))
                    .simple_tooltip("stage-deaf-tip", tr("stage.deafen"))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_self_deaf(cx))),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(1.))
                    .h(px(28.))
                    .mx(px(2.))
                    .bg(Theme::border_strong()),
            )
            .child(
                center(40.)
                    .w(px(64.))
                    .id("stage-leave")
                    .rounded(px(8.))
                    .bg(tw::red_500())
                    .cursor_pointer()
                    .hover(|s| s.bg(tw::red_600()))
                    .child(icon("icons/solar-call-cancel-bold.svg", 24., tw::white()))
                    .simple_tooltip("stage-leave-tip", tr("stage.leaveQuietly"))
                    .on_click(cx.listener(|this, _, _, cx| this.leave_voice(cx))),
            );
        div()
            .absolute()
            .bottom(px(24.))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(dock)
            .into_any_element()
    }
}
