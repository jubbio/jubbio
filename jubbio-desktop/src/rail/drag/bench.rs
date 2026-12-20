//! JUBBIO_RAIL_CHECK drives only the offline bench window, never the system cursor.
use super::*;
use gpui::{InputEvent, PlatformInput};
use std::{
    sync::atomic::{AtomicU64, AtomicUsize, Ordering},
    time::Duration,
};

impl HomeView {
    pub(crate) fn rail_bench_check(&self, window: &Window, elapsed: Duration) {
        static STEP: AtomicUsize = AtomicUsize::new(0);
        static NEXT_MS: AtomicU64 = AtomicU64::new(800);
        let step = STEP.load(Ordering::Relaxed);
        let now = elapsed.as_millis() as u64;
        if now < NEXT_MS.load(Ordering::Relaxed) || step > 36 || !self.rail_drag.pending.is_empty() {
            return;
        }
        // Compute coordinates only after the source folder's collapsed layout has painted.
        if matches!(step, 14 | 23 | 29 | 34) && self.rail_drag.slots.iter().any(|s| s.source.parent.is_some()) {
            return;
        }
        NEXT_MS.store(now + 250, Ordering::Relaxed);
        STEP.fetch_add(1, Ordering::Relaxed);
        let rail = &self.rail_drag;
        let ids: Vec<_> = rail.slots.iter().map(|slot| slot.source.id.as_str()).collect();
        let lookup = |id: &str, delta: f32| {
            let index = ids.iter().position(|name| *name == id)?;
            let mut pos = rail.slots[index].bounds.get().center();
            if rail.horizontal {
                pos.x += px(delta);
            } else {
                pos.y += px(delta);
            }
            Some(pos)
        };
        let down = |id| {
            Some(
                MouseDownEvent {
                    position: lookup(id, 0.)?,
                    button: MouseButton::Left,
                    click_count: 1,
                    ..Default::default()
                }
                .to_platform_input(),
            )
        };
        let drag = |id, delta| {
            Some(
                MouseMoveEvent {
                    position: lookup(id, delta)?,
                    pressed_button: Some(MouseButton::Left),
                    ..Default::default()
                }
                .to_platform_input(),
            )
        };
        let up = || {
            Some(
                MouseUpEvent {
                    position: rail.gesture.as_ref()?.current,
                    button: MouseButton::Left,
                    click_count: 1,
                    ..Default::default()
                }
                .to_platform_input(),
            )
        };
        let ev: Option<PlatformInput> = match step {
            0 => {
                eprintln!(
                    "rail window {:?} viewport {:?} cells {:?}",
                    window.bounds(),
                    rail.slots.len(),
                    rail.slots.iter().take(8).map(|s| s.bounds.get()).collect::<Vec<_>>()
                );
                down("1")
            }
            1 => drag("1", 8.),
            2 => drag("5", 17.),
            3 | 6 | 9 | 11 | 15 | 18 | 20 | 24 | 26 | 30 => up(),
            4 => down("91"),
            5 => drag("2", -17.),
            7 => down("2"),
            8 => drag("90", 0.),
            10 => down("91"),
            12 => down("6"),
            13 => drag("6", -10.),
            14 => drag("90", 19.),
            16 => down("1"),
            17 => drag("5", 0.),
            19 => down("90"),
            21 => down("3"),
            22 => drag("3", 10.),
            23 => drag("92", 0.),
            25 => down("90"),
            27 => down("90"),
            28 => drag("90", -12.),
            29 => drag("92", -16.),
            31 => down("4"),
            32 => drag("4", 12.),
            33 => Some(
                KeyDownEvent {
                    keystroke: gpui::Keystroke::parse("escape").unwrap(),
                    is_held: false,
                }
                .to_platform_input(),
            ),
            34 => down("7"),
            35 => {
                let mut position = rail.slots.first().unwrap().bounds.get().center();
                if rail.horizontal {
                    position.x = self.rail_scroll.bounds().right() - px(2.);
                } else {
                    position.y = self.rail_scroll.bounds().bottom() - px(2.);
                }
                Some(
                    MouseMoveEvent {
                        position,
                        pressed_button: Some(MouseButton::Left),
                        ..Default::default()
                    }
                    .to_platform_input(),
                )
            }
            _ => Some(MouseMoveEvent::default().to_platform_input()),
        };
        eprintln!(
            "rail step {step} focus={} active={} target={:?} event={} pending={} offset={:?} ids={ids:?}",
            window.is_window_active(),
            rail.active(),
            rail.gesture.as_ref().and_then(|g| g.target.as_ref()),
            ev.is_some(),
            rail.pending.len(),
            self.rail_scroll.offset()
        );
        if let Some(event) = ev {
            window.on_next_frame(move |window, cx| {
                window.dispatch_event(event, cx);
            });
        }
    }
}
