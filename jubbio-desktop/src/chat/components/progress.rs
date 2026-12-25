//! A mounted clock owns its repaint. The audio player remains authoritative on seek.
use super::*;
use crate::rest::components::app::message::message_components::{seek_progress, ComponentTarget};
use gpui::{App, Window};
use std::cell::Cell;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Sample {
    position: f64,
    duration: f64,
    playing: bool,
    updated_at: u64,
}

impl Sample {
    fn parse(node: &Value) -> Option<Self> {
        let sample = Self {
            position: node["position"].as_f64()?,
            duration: node["duration"].as_f64()?,
            playing: node["playing"].as_bool()?,
            // The gateway sends JSON numbers as MessagePack doubles, including
            // integral timestamps. Accept exactly the same safe integers as JS.
            updated_at: crate::wire::uint(&node["updated_at"])?,
        };
        let max = (1u64 << 53) - 1;
        (node["updated_at"].is_number()
            && sample.duration > 0.0
            && sample.duration <= max as f64 / 1000.0
            && (0.0..=sample.duration).contains(&sample.position)
            && sample.updated_at <= max)
            .then_some(sample)
    }

    fn at(self, now: u64) -> f64 {
        let seconds = if self.playing {
            now.saturating_sub(self.updated_at) as f64 / 1000.0
        } else {
            0.0
        };
        (self.position + seconds).min(self.duration)
    }

    fn seek(self, x: f32, width: f32) -> Option<u64> {
        if !width.is_finite() || width <= 0.0 || !x.is_finite() {
            return None;
        }
        let ratio = (x as f64 / width as f64).clamp(0.0, 1.0);
        Some(self.limit(ratio * self.duration))
    }

    fn limit(self, seconds: f64) -> u64 {
        seconds.floor().clamp(0.0, self.duration.ceil() - 1.0) as u64
    }

    fn key_position(self, key: &str, elapsed: f64) -> Option<u64> {
        Some(self.limit(match key {
            "left" | "down" => elapsed - 5.0,
            "right" | "up" => elapsed + 5.0,
            "home" => 0.0,
            "end" => self.duration,
            _ => return None,
        }))
    }
}

fn clock(time: f64) -> String {
    let s = time as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

impl HomeView {
    pub(super) fn message_progress_bar(
        &self,
        message: &Message,
        node: &Value,
        key: String,
        accent: Option<u32>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let sample = Sample::parse(node)?;
        let target = component_target(message, node);
        let interactive = node["seekable"] == true
            && node["disabled"] != true
            && !self.message_ui.read_only
            && !target.custom_id.is_empty()
            && !target.message_id.starts_with("ephemeral-")
            && !target.channel_id.is_empty();
        let identity = format!("bar-{key}-{accent:?}-{interactive}-{}", target.custom_id);
        let view = ProgressView {
            key,
            sample,
            accent,
            home: cx.entity().downgrade(),
            target: interactive.then_some(target),
            tick: None,
            preview: None,
            focus: None,
        };
        Some(Progress { identity, view }.into_any_element())
    }

    fn submit_seek(&mut self, key: String, target: ComponentTarget, position: u64, cx: &mut Context<Self>) {
        let components = &mut self.message_ui.components;
        // Rate-limit each slider independently. A pending seek never changes
        // the displayed position until a new sample arrives from the bot.
        components.last_seek.retain(|_, t| t.elapsed() < Duration::from_secs(1));
        if self.message_ui.read_only || components.last_seek.contains_key(&key) || !components.pending.insert(key.clone()) {
            return;
        }
        components.last_seek.insert(key.clone(), Instant::now());
        self.run_in_background(
            move |api| seek_progress(&api, &target, position),
            move |this, result, cx| {
                this.message_ui.components.pending.remove(&key);
                if let Err(error) = result {
                    this.interaction_failure(&error, cx);
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }
}

#[derive(IntoElement)]
struct Progress {
    identity: String,
    view: ProgressView,
}

impl RenderOnce for Progress {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // Preserve keyboard focus and pointer position across edits of this track.
        let sample = self.view.sample;
        let slot = window.use_keyed_state(SharedString::from(self.identity), cx, |_, cx| cx.new(|_| self.view));
        let view = slot.read(cx).clone();
        if view.read(cx).sample != sample {
            view.update(cx, |state, _| {
                state.sample = sample;
                state.tick = None;
            });
        }
        view
    }
}

struct ProgressView {
    sample: Sample,
    key: String,
    accent: Option<u32>,
    home: gpui::WeakEntity<HomeView>,
    target: Option<ComponentTarget>,
    tick: Option<gpui::Task<()>>,
    preview: Option<f32>,
    focus: Option<gpui::FocusHandle>,
}

impl ProgressView {
    fn submit(&self, position: u64, cx: &mut Context<Self>) {
        let Some(target) = self.target.clone() else { return };
        let _ = self.home.update(cx, |home, cx| {
            home.submit_seek(self.key.clone(), target, position, cx)
        });
    }
}

impl Render for ProgressView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        let sample = self.sample;
        let elapsed = sample.at(now);
        if self.tick.is_none() && sample.playing && elapsed < sample.duration {
            let next = (elapsed.floor() + 1.0).min(sample.duration);
            // Interpolate from the original timestamp. A short clip needs more
            // frequent updates than a long track, where a pixel can last seconds.
            let mut delay = ((next - elapsed) * 1000.0).ceil() as u64;
            if window.is_window_active() {
                let step = (sample.duration * 1000.0 / (448.0 * 2.0)).ceil() as u64;
                delay = delay.min(step.max(16));
            }
            delay += sample.updated_at.saturating_sub(now);
            self.tick = Some(cx.spawn(async move |view, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(delay.clamp(1, 86_400_000)))
                    .await;
                let _ = view.update(cx, |view, cx| {
                    view.tick = None;
                    cx.notify();
                });
            }));
        }
        let key = self.key.clone();
        let color = self.accent.map(gpui::rgb).unwrap_or_else(Theme::accent_primary);
        let track = div()
            .id(SharedString::from(format!("seek-{key}")))
            .debug_selector({ let key = key.clone(); move || format!("progress-track-{key}") })
            .flex_1()
            .min_w_0()
            .h(px(24.0))
            .relative()
            .flex()
            .items_center()
            .child(
                div()
                    .w_full()
                    .h(px(6.0))
                    .rounded_full()
                    .overflow_hidden()
                    .bg(alpha(Theme::text_tertiary(), 0.2))
                    .child(
                        div()
                            .debug_selector({ let key = key.clone(); move || format!("progress-fill-{key}") })
                            .h_full()
                            .rounded_full()
                            .w(gpui::relative((elapsed / sample.duration) as f32))
                            .bg(color),
                    ),
            )
            .when(self.target.is_some(), |track| {
                let bounds = Rc::new(Cell::new(None::<gpui::Bounds<gpui::Pixels>>));
                let measure = bounds.clone();
                let hover = bounds.clone();
                track
                    .cursor_pointer()
                    .child(
                        gpui::canvas(move |area, _, _| measure.set(Some(area)), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .on_mouse_move(cx.listener(move |view, event: &gpui::MouseMoveEvent, _, cx| {
                        let Some(area) = hover.get() else { return };
                        if area.size.width <= px(0.0) { return; }
                        let fraction = (f32::from(event.position.x - area.left()) / f32::from(area.size.width)).clamp(0.0, 1.0);
                        if view.preview != Some(fraction) {
                            view.preview = Some(fraction);
                            cx.notify();
                        }
                    }))
                    .on_hover(cx.listener(|view, over: &bool, _, cx| {
                        if !over && view.preview.take().is_some() { cx.notify(); }
                    }))
                    .on_click(cx.listener(move |view, event: &gpui::ClickEvent, _, cx| {
                        cx.stop_propagation();
                        let Some(area) = bounds.get() else { return };
                        let x = f32::from(event.position().x - area.left());
                        if let Some(position) = sample.seek(x, f32::from(area.size.width)) {
                            view.submit(position, cx);
                        }
                    }))
                    .when_some(self.preview, |track, fraction| {
                        let label = clock(sample.limit(fraction as f64 * sample.duration) as f64);
                        track.child(
                            div().absolute().bottom(px(24.0)).left(gpui::relative(fraction))
                                .w(px(0.0)).flex().justify_center()
                                .child(div().flex_none().whitespace_nowrap().rounded(px(4.0))
                                    .debug_selector({ let label = label.clone(); move || format!("progress-preview-{label}") })
                                    .px(px(8.0)).py(px(4.0)).shadow_sm()
                                    .bg(Theme::surface_inset()).text_color(Theme::text_primary()).child(label)),
                        )
                    })
            });
        div()
            .id(SharedString::from(format!("progress-{key}")))
            .debug_selector(move || format!("message-progress-{key}"))
            .flex()
            .flex_none()
            .w_full()
            .max_w(px(448.0))
            .min_w_0()
            .h(px(24.0))
            .items_center()
            .gap(px(12.0))
            .rounded(px(4.0))
            .text_size(px(12.0))
            .line_height(px(16.0))
            .font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM)))
            .text_color(Theme::text_secondary())
            .when(self.target.is_some(), |row| {
                let focus = self.focus.get_or_insert_with(|| cx.focus_handle().tab_stop(true)).clone();
                row.track_focus(&focus).tab_index(0)
                    // The chat background normally takes focus on mouse-down.
                    .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                        window.focus(&focus);
                        cx.stop_propagation();
                    })
                    .focus(|style| style.shadow(vec![gpui::BoxShadow {
                        color: Theme::accent_primary().into(),
                        offset: gpui::point(px(0.0), px(0.0)),
                        blur_radius: px(0.0),
                        spread_radius: px(2.0),
                    }]))
                    .on_key_down(cx.listener(move |view, event: &gpui::KeyDownEvent, window, cx| {
                        let Some(position) = sample.key_position(&event.keystroke.key, elapsed) else { return };
                        window.prevent_default();
                        cx.stop_propagation();
                        if !event.is_held { view.submit(position, cx); }
                    }))
            })
            .child(div().flex_none().child(clock(elapsed)))
            .child(track)
            .child(div().flex_none().text_color(Theme::text_tertiary()).child(clock(sample.duration)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn progress_accepts_gateway_milliseconds_without_accepting_invalid_samples() {
        let mut node = serde_json::json!({
            "duration": 211.0, "position": 123.5, "updated_at": 1700000000000.0, "playing": true
        });
        let sample = Sample::parse(&node).unwrap();
        assert_eq!(clock(sample.at(1700000000000)), "2:03");
        assert_eq!(clock(sample.duration), "3:31");
        assert_eq!(sample.at(1700000004500), 128.0);
        for value in [serde_json::json!(-1), serde_json::json!(10.5), serde_json::json!("1000"),
                      serde_json::json!(9007199254740992u64), Value::Null] {
            node["updated_at"] = value;
            assert!(Sample::parse(&node).is_none());
        }
    }

    #[test]
    fn progress_keyboard_seeks_are_bounded_whole_seconds() {
        let sample = Sample { position: 123.5, duration: 211.0, playing: false, updated_at: 0 };
        for (key, seconds) in [("home", 0), ("left", 118), ("down", 118), ("up", 128), ("right", 128), ("end", 210)] {
            assert_eq!(sample.key_position(key, sample.position), Some(seconds));
        }
        assert_eq!(sample.key_position("right", 210.0), Some(210));
        assert_eq!(sample.key_position("left", 1.0), Some(0));
        assert_eq!(sample.key_position("enter", 0.0), None);
        assert_eq!(Sample { duration: 0.25, ..sample }.key_position("end", 0.0), Some(0));
    }

    #[test]
    fn progress_clock_and_seek_bounds() {
        let data = serde_json::json!({"duration":253,"position":106.5,"updated_at":10000,"playing":true});
        let sample = Sample::parse(&data).unwrap();
        assert_eq!(sample.at(100), 106.5);
        assert_eq!(sample.at(13500), 110.0);
        assert_eq!(sample.at(500000), 253.0);
        assert_eq!(
            Sample {
                playing: false,
                ..sample
            }
            .at(500000),
            106.5
        );
        assert_eq!(sample.seek(0.0, 100.0), Some(0));
        assert_eq!(sample.seek(50.0, 100.0), Some(126));
        assert_eq!(sample.seek(100.0, 100.0), Some(252));
        assert_eq!(sample.seek(1.0, 0.0), None);
        assert_eq!(clock(3601.9), "1:00:01");
        assert!(Sample::parse(&serde_json::json!({"duration":0})).is_none());
    }
}
