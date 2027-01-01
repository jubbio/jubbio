use super::{policy::PinUnit, Duration, HomeView};
use crate::{
    dates::{date_time, DateStyle},
    i18n::{format as translate, tr},
    input::{Cancel, Edited, Submit, TextInput},
    theme::{alpha, inter, Theme},
    ui::{
        action_icons,
        dialog::{dialog_footer, dialog_header, dialog_title},
        icon, Btn, BtnKind, Dialog, Field,
    },
};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, Window};

pub(super) struct CustomPin {
    amount: Entity<TextInput>,
    unit: PinUnit,
    _clock: gpui::Task<()>,
}

impl HomeView {
    pub(super) fn start_custom_pin(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        if !self.pin_choice_allowed() {
            return;
        }
        let amount = cx.new(|cx| {
            let mut field = TextInput::new("30", false, cx).with_text_size(15.);
            field.set_text("30", cx);
            field
        });
        cx.subscribe(&amount, |_, _, _: &Edited, cx| cx.notify()).detach();
        cx.subscribe(&amount, |this, _, _: &Cancel, cx| {
            this.cancel_pin_duration(cx);
        })
        .detach();
        cx.subscribe(&amount, |this, _, _: &Submit, cx| this.submit_custom_pin(cx))
            .detach();
        if let Some(window) = window {
            amount.read(cx).focus(window);
        }
        let clock = cx.spawn(async move |view, cx| loop {
            let next = 60_000 - super::policy::now().rem_euclid(60_000);
            cx.background_executor()
                .timer(std::time::Duration::from_millis(next as u64))
                .await;
            if view.update(cx, |_, cx| cx.notify()).is_err() {
                break;
            }
        });
        self.message_ui.timed.custom = Some(CustomPin {
            amount,
            unit: PinUnit::Minutes,
            _clock: clock,
        });
        cx.notify();
    }

    fn pin_choice_allowed(&self) -> bool {
        self.message_ui.timed.choosing.as_ref().is_some_and(|(scope, _)| {
            self.open_scope().as_ref() == Some(scope) && self.message_can_pin() && self.can_read_chat_history()
        })
    }

    fn submit_custom_pin(&mut self, cx: &mut Context<Self>) {
        let Some(custom) = self.message_ui.timed.custom.as_ref() else {
            return;
        };
        if let Some(duration) = Duration::from_input(custom.amount.read(cx).text(), custom.unit) {
            self.finish_pin_choice(duration, cx);
        }
    }

    fn finish_pin_choice(&mut self, duration: Duration, cx: &mut Context<Self>) {
        if !self.pin_choice_allowed() {
            self.cancel_pin_duration(cx);
            return;
        }
        let Some((scope, id)) = self.message_ui.timed.choosing.take() else {
            return;
        };
        self.message_ui.timed.custom = None;
        self.change_pin(scope, id, Some(duration), cx);
        cx.notify();
    }

    pub(crate) fn pin_duration_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.pin_choice_allowed() {
            return None;
        }
        let dismiss = cx.entity();
        let dialog = Dialog::new("pin-duration").on_dismiss(move |_, cx| {
            dismiss.update(cx, |view, cx| {
                view.cancel_pin_duration(cx);
            });
        });
        if let Some(custom) = &self.message_ui.timed.custom {
            return Some(self.custom_pin_dialog(dialog, custom, cx));
        }
        let mut list = div().flex().flex_col().gap(px(3.)).px(px(16.)).pb(px(16.));
        let labels = [
            tr("timedPins.permanent").to_owned(),
            translate("common.minutes", &[("count", "15")]),
            tr("timedPins.hour").to_owned(),
            translate("common.hours", &[("count", "6")]),
            tr("timedPins.day").to_owned(),
            translate("common.days", &[("count", "7")]),
            tr("timedPins.custom").to_owned(),
        ];
        for (i, label) in labels.into_iter().enumerate() {
            let duration = Duration::PRESETS.get(i).copied();
            let symbol = match duration {
                None => action_icons::EVENT,
                Some(value) if value.seconds() == 0 => action_icons::PIN,
                _ => action_icons::DURATION,
            };
            if duration.is_none() {
                list = list.child(div().my(px(4.)).h(px(1.)).bg(Theme::border_subtle()));
            }
            list = list.child(
                div()
                    .id(("pin-duration", i))
                    .debug_selector(move || format!("pin-duration-{i}"))
                    .rounded(px(8.))
                    .px(px(12.))
                    .h(px(40.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .text_size(px(14.))
                    .font(inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_primary())
                    .cursor_pointer()
                    .hover(|s| s.bg(Theme::interactive_hover()))
                    .child(icon(
                        symbol,
                        17.,
                        if duration.is_some() {
                            Theme::text_tertiary()
                        } else {
                            Theme::accent_primary_text()
                        },
                    ))
                    .child(label)
                    .on_click(cx.listener(move |view, _, window, cx| match duration {
                        Some(value) => view.finish_pin_choice(value, cx),
                        None => view.start_custom_pin(Some(window), cx),
                    })),
            );
        }
        Some(
            dialog
                .max_width(352.)
                .header(
                    dialog_header()
                        .pr(px(52.))
                        .child(dialog_title(tr("chat.pinMessageCtx"), 18.)),
                )
                .child(list)
                .into_any_element(),
        )
    }

    fn custom_pin_dialog(&self, dialog: Dialog, state: &CustomPin, cx: &mut Context<Self>) -> AnyElement {
        let duration = Duration::from_input(state.amount.read(cx).text(), state.unit);
        let mut units = div()
            .flex()
            .items_center()
            .gap(px(3.))
            .p(px(4.))
            .rounded(px(10.))
            .bg(Theme::surface_inset());
        for (i, unit) in [PinUnit::Minutes, PinUnit::Hours, PinUnit::Days]
            .into_iter()
            .enumerate()
        {
            let selected = state.unit == unit;
            units = units.child(
                div()
                    .id(("custom-pin-unit", i))
                    .debug_selector(move || format!("custom-pin-unit-{i}"))
                    .flex_1()
                    .min_w_0()
                    .h(px(36.))
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .text_size(px(14.))
                    .font(inter(FontWeight::MEDIUM))
                    .text_color(if selected {
                        Theme::accent_primary_text()
                    } else {
                        Theme::text_secondary()
                    })
                    .when(selected, |el| el.bg(alpha(Theme::accent_primary(), 0.13)))
                    .when(!selected, |el| el.hover(|s| s.bg(Theme::interactive_hover())))
                    .child(tr(unit.label()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(custom) = &mut this.message_ui.timed.custom {
                            custom.unit = unit;
                            custom.amount.read(cx).focus(window);
                            cx.notify();
                        }
                    })),
            );
        }
        let header = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(icon(action_icons::PIN, 22., Theme::accent_primary_text()))
            .child(dialog_title(tr("timedPins.duration"), 18.));
        let mut content = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .px(px(24.))
            .pb(px(20.))
            .text_size(px(13.))
            .text_color(Theme::text_secondary())
            .child(
                div()
                    .when(duration.is_none(), |d| d.text_color(Theme::status_error()))
                    .child(tr("timedPins.range")),
            )
            .child(
                div()
                    .debug_selector(|| "custom-pin-amount".into())
                    .child(Field::new("custom-pin-amount", &state.amount).box_height(44.)),
            )
            .child(units);
        if let Some(value) = duration {
            let end = chrono::Local::now() + chrono::Duration::seconds(i64::from(value.seconds()));
            let label = date_time(&end, DateStyle::Medium);
            content = content.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .p(px(12.))
                    .rounded(px(10.))
                    .bg(Theme::surface_overlay())
                    .child(icon(action_icons::DURATION, 16., Theme::text_tertiary()))
                    .child(div().flex_1().min_w_0().child(tr("timeout.endsAt")))
                    .child(
                        div()
                            .font(inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_primary())
                            .child(label),
                    ),
            );
        }
        let footer = dialog_footer()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .debug_selector(|| "custom-pin-cancel".into())
                    .child(
                        Btn::new("custom-pin-cancel", tr("common.cancel"))
                            .height(40.)
                            .kind(BtnKind::Secondary)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cancel_pin_duration(cx);
                            })),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .debug_selector(|| "custom-pin-submit".into())
                    .child(
                        Btn::new("custom-pin-confirm", tr("chat.pinMessageCtx"))
                            .height(40.)
                            .icon(action_icons::PIN)
                            .disabled(duration.is_none())
                            .on_click(cx.listener(|this, _, _, cx| this.submit_custom_pin(cx))),
                    ),
            );
        dialog
            .max_width(448.)
            .header(dialog_header().pr(px(52.)).child(header))
            .child(content)
            .footer(footer)
            .into_any_element()
    }
}
