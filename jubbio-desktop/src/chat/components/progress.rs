//! A mounted clock owns its repaint. The audio player remains authoritative on seek.
use super::*;
use crate::rest::components::app::message::message_components::{seek_progress, ComponentTarget};
use gpui::{App, Window};
use std::cell::Cell;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug)]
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
            updated_at: node["updated_at"].as_u64()?,
        };
        let max = (1u64 << 53) - 1;
        (sample.duration > 0.0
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
        Some((ratio * self.duration).floor().min(self.duration.ceil() - 1.0) as u64)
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
            && !target.channel_id.is_empty()
            && !self.message_ui.components.pending.contains(&key);
        let identity = format!("bar-{key}-{sample:?}-{accent:?}-{interactive}-{}", target.custom_id);
        let view = ProgressView {
            key,
            sample,
            accent,
            home: cx.entity().downgrade(),
            target: interactive.then_some(target),
            tick_pending: false,
        };
        Some(Progress { identity, view }.into_any_element())
    }

    fn submit_seek(&mut self, key: String, target: ComponentTarget, position: u64, cx: &mut Context<Self>) {
        let components = &mut self.message_ui.components;
        if self.message_ui.read_only
            || components
                .last_seek
                .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
            || !components.pending.insert(key.clone())
        {
            return;
        }
        components.last_seek = Some(Instant::now());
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
        let slot = window.use_keyed_state(SharedString::from(self.identity), cx, |_, cx| cx.new(|_| self.view));
        slot.read(cx).clone()
    }
}

struct ProgressView {
    sample: Sample,
    key: String,
    accent: Option<u32>,
    home: gpui::WeakEntity<HomeView>,
    target: Option<ComponentTarget>,
    tick_pending: bool,
}

impl Render for ProgressView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        let sample = self.sample;
        let elapsed = sample.at(now);
        if !self.tick_pending && sample.playing && elapsed < sample.duration {
            self.tick_pending = true;
            let next = (elapsed.floor() + 1.0).min(sample.duration);
            let delay = sample.updated_at.saturating_sub(now) + ((next - elapsed) * 1000.0).ceil() as u64;
            cx.spawn(async move |view, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(delay.clamp(1, 86_400_000)))
                    .await;
                let _ = view.update(cx, |view, cx| {
                    view.tick_pending = false;
                    cx.notify();
                });
            })
            .detach();
        }
        let key = self.key.clone();
        let color = self.accent.map(gpui::rgb).unwrap_or(tw::indigo_500());
        let track = div()
            .id(SharedString::from(format!("seek-{key}")))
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
                    .bg(alpha(Theme::text_tertiary(), 0.2))
                    .child(
                        div()
                            .h_full()
                            .rounded_full()
                            .w(gpui::relative((elapsed / sample.duration) as f32))
                            .bg(color),
                    ),
            )
            .when_some(self.target.clone(), |track, target| {
                let bounds = Rc::new(Cell::new(None));
                let measure = bounds.clone();
                let home = self.home.clone();
                track
                    .cursor_pointer()
                    .child(
                        gpui::canvas(move |area, _, _| measure.set(Some(area)), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .on_click(move |event, _, cx| {
                        cx.stop_propagation();
                        let Some(area) = bounds.get() else { return };
                        let x = f32::from(event.position().x - area.left());
                        if let Some(position) = sample.seek(x, f32::from(area.size.width)) {
                            let _ = home.update(cx, |this, cx| {
                                this.submit_seek(key.clone(), target.clone(), position, cx)
                            });
                        }
                    })
            });
        let selector = self.key.clone();
        div()
            .debug_selector(move || format!("message-progress-{selector}"))
            .flex()
            .flex_none()
            .w_full()
            .min_w_0()
            .items_center()
            .gap(px(12.0))
            .text_size(px(12.0))
            .line_height(px(16.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(Theme::text_secondary())
            .child(clock(elapsed))
            .child(track)
            .child(div().text_color(Theme::text_tertiary()).child(clock(sample.duration)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
