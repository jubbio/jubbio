//! Middle click locks vertical autoscroll to the innermost scrollable under the pointer.
use super::*;
use crate::{MouseDownEvent, fill, rgba};

const DEAD_ZONE: f32 = 8.;

pub(super) struct MiddleScroll {
    target: usize,
    origin: Point<Pixels>,
    last_tick: Instant,
    seen: bool,
}

impl Window {
    pub(super) fn handle_middle_scroll_event(&mut self, event: &PlatformInput) -> bool {
        let Some(scroll) = &self.middle_scroll else {
            return false;
        };
        let consume = match event {
            PlatformInput::MouseMove(_) => {
                self.refresh();
                return false;
            }
            PlatformInput::MouseDown(e) => e.button == MouseButton::Middle,
            PlatformInput::KeyDown(e) => e.keystroke.key == "escape",
            PlatformInput::ScrollWheel(_) | PlatformInput::FileDrop(_) | PlatformInput::MouseExited(_) => false,
            // A click latches, while holding the button and dragging scrolls until release.
            PlatformInput::MouseUp(e)
                if e.button == MouseButton::Middle && (e.position.y - scroll.origin.y).abs() > px(DEAD_ZONE) =>
            {
                false
            }
            _ => return false,
        };
        self.middle_scroll = None;
        self.refresh();
        consume
    }

    /// Use the scroll state's identity across frames, since hitbox IDs change on redraw.
    pub(crate) fn track_middle_scroll(&mut self, target: usize, hitbox: HitboxId) {
        self.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble
                && e.button == MouseButton::Middle
                && !e.modifiers.modified()
                && window.middle_scroll.is_none()
                && hitbox.should_handle_scroll(window)
                && !cx.has_active_drag()
            {
                window.middle_scroll = Some(MiddleScroll {
                    target,
                    origin: e.position,
                    last_tick: Instant::now(),
                    seen: false,
                });
                window.refresh();
            }
        });
        if let Some(scroll) = &mut self.middle_scroll {
            if scroll.target == target && self.next_frame.hit_test(scroll.origin).ids.contains(&hitbox) {
                scroll.seen = true;
            }
        }
    }

    pub(crate) fn middle_scroll_delta(&mut self, target: usize) -> Pixels {
        let Some(scroll) = &mut self.middle_scroll else {
            return Pixels::ZERO;
        };
        if scroll.target != target {
            return Pixels::ZERO;
        }
        let now = Instant::now();
        let elapsed = now.duration_since(scroll.last_tick).as_secs_f32().min(0.05);
        scroll.last_tick = now;
        let dy = f32::from(self.mouse_position.y - scroll.origin.y);
        let distance = (dy.abs() - DEAD_ZONE).max(0.);
        let speed = (distance * (3. + 0.035 * distance)).min(2400.);
        px(dy.signum() * speed * elapsed)
    }

    pub(super) fn paint_middle_scroll(&mut self) {
        let Some(scroll) = &mut self.middle_scroll else { return };
        if !scroll.seen {
            // A route change or overlay removed/covered the original scroll area.
            self.middle_scroll = None;
            return;
        }
        scroll.seen = false;
        let origin = scroll.origin;
        self.paint_quad(
            fill(
                Bounds::new(origin - point(px(13.), px(13.)), size(px(26.), px(26.))),
                rgba(0x252832ed),
            )
            .corner_radii(px(13.)),
        );
        self.paint_quad(
            fill(
                Bounds::new(origin - point(px(2.), px(2.)), size(px(4.), px(4.))),
                rgba(0xffffffff),
            )
            .corner_radii(px(2.)),
        );
        for direction in [-1., 1.] {
            for row in 0..4 {
                let half = px(row as f32 + 0.5);
                let y = px(direction * (9. - row as f32) - 0.5);
                self.paint_quad(fill(
                    Bounds::new(origin + point(-half, y), size(half * 2., px(1.))),
                    rgba(0xffffffff),
                ));
            }
        }
    }
}
