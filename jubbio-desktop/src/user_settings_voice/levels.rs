//! Local signal levels for the active call. The separate microphone test
//! loops back to this device and must never be labelled as transmitted audio.
use super::{trs, Theme};
use gpui::{div, prelude::*, px, AnyElement, App, FontWeight, Window};
use webrtc_sys::audio_track::microphone_levels::{Levels, Meter};

struct Status {
    meter: Meter,
    levels: Option<Levels>,
}

pub(super) fn live(window: &mut Window, cx: &mut App) -> Option<Levels> {
    let state = window.use_keyed_state(
        "voice-live-levels",
        cx,
        |_, cx: &mut gpui::Context<Status>| {
            // The window only retains this state for consecutive visible frames.
            // A weak reference lets the task stop as soon as the panel disappears.
            cx.spawn(async move |weak, cx| loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(200))
                    .await;
                if weak
                    .update(cx, |state, cx| {
                        let next = state.meter.read();
                        if state.levels != next {
                            state.levels = next;
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            })
            .detach();
            Status {
                meter: Meter::listen(),
                levels: None,
            }
        },
    );
    state.read(cx).levels
}

fn display(db: f32) -> (String, f32) {
    let db = if db.is_finite() {
        db.clamp(-100., 0.)
    } else {
        -100.
    };
    let text = if db <= -100. {
        "—".to_string()
    } else {
        format!("{db:.1} dBFS")
    };
    (text, ((db + 60.) / 60.).clamp(0., 1.))
}

fn meter(label: &'static str, db: f32) -> gpui::Div {
    let (value, width) = display(db);
    div()
        .debug_selector(|| label.into())
        .w_full()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap_x(px(8.))
                .justify_between()
                .text_color(Theme::text_muted())
                .child(trs(label))
                .child(
                    div()
                        .font(crate::theme::tabular(crate::theme::inter(
                            FontWeight::NORMAL,
                        )))
                        .child(value),
                ),
        )
        .child(
            div()
                .w_full()
                .h(px(6.))
                .rounded_full()
                .bg(Theme::surface_inset())
                .overflow_hidden()
                .child(div().h_full().w(gpui::relative(width)).bg(if db > -1. {
                    Theme::danger()
                } else {
                    Theme::accent_primary()
                })),
        )
}

pub(super) fn row(measurement: Option<Levels>) -> AnyElement {
    let mut body = div()
        .w_full()
        .px(px(16.))
        .py(px(14.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .text_size(px(12.))
        .line_height(px(16.))
        .text_color(Theme::text_tertiary())
        .child(
            div()
                .text_size(px(13.))
                .line_height(px(19.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(Theme::text_primary())
                .child(trs("voice.signalLevels")),
        );
    if let Some(measured) = measurement {
        body = body
            .child(trs("voice.signalLevelsDesc"))
            .child(meter("voice.signalBefore", measured.input_db))
            .child(meter("voice.signalAfter", measured.output_db))
            // The capture adapter always delivers mono blocks at 48 kHz.
            .child(div().text_color(Theme::text_muted()).child("48 kHz"))
            .when(measured.clipping, |d| {
                d.child(
                    div()
                        .debug_selector(|| "voice-signal-clipping".into())
                        .text_color(Theme::status_warning())
                        .child(trs("voice.signalClipping")),
                )
            });
    } else {
        body = body.child(
            div()
                .debug_selector(|| "voice-signal-inactive".into())
                .child(trs("voice.signalInactive")),
        );
    }
    body.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silent_overrange_and_non_finite_levels_stay_within_the_track() {
        for value in [-101., -100., f32::NEG_INFINITY, f32::NAN] {
            assert_eq!(display(value), ("—".to_string(), 0.));
        }
        assert_eq!(display(-30.), ("-30.0 dBFS".to_string(), 0.5));
        assert_eq!(display(1.), ("0.0 dBFS".to_string(), 1.));
    }

    #[gpui::test]
    fn both_signal_bars_fit_and_disappear_together_when_capture_ends(
        cx: &mut gpui::TestAppContext,
    ) {
        #[derive(Default)]
        struct Preview(Option<Levels>);
        impl Render for Preview {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                div().w(px(218.)).child(row(self.0))
            }
        }
        cx.update(jubbio_ui::init);
        let (view, cx) = cx.add_window_view(|_, _| {
            Preview(Some(Levels {
                input_db: -0.1,
                output_db: -15.2,
                clipping: true,
            }))
        });
        cx.update(|window, cx| window.draw(cx).clear());
        for selector in [
            "voice.signalBefore",
            "voice.signalAfter",
            "voice-signal-clipping",
        ] {
            assert!(cx.debug_bounds(selector).unwrap().right() <= px(218.));
        }
        view.update(cx, |view, cx| {
            view.0 = None;
            cx.notify();
        });
        cx.update(|window, cx| window.draw(cx).clear());
        assert!(cx.debug_bounds("voice-signal-inactive").is_some());
        assert!(cx.debug_bounds("voice.signalAfter").is_none());
        assert!(cx.debug_bounds("voice-signal-clipping").is_none());
    }
}
