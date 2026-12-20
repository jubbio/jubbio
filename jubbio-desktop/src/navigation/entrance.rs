//! Web Chat.tsx / onboarding.module.css: one entrance clock per navigation, shared by
//! every guide row. The current page stays mounted, with no per-message animation state.
use super::Route;
use gpui::{px, AnyElement, IntoElement, Styled};
use std::time::{Duration, Instant};

const PAGE: Duration = Duration::from_millis(280);
const CARD: Duration = Duration::from_millis(380);
const STAGGER: Duration = Duration::from_millis(45);

#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Waiting,
    Playing(Instant),
}

#[derive(Default)]
pub(crate) struct RouteMotion {
    phase: Phase,
    next_frame: bool,
}

impl RouteMotion {
    pub(super) fn navigate(&mut self, route: &Route) {
        self.phase = if matches!(
            route,
            Route::Guild(_, Some(_)) | Route::Dm(_) | Route::GuildOrientation(..)
        ) && animations_enabled()
        {
            Phase::Waiting
        } else {
            Phase::Idle
        };
    }

    // Start on the first frame of real content, even if the network took longer than
    // the progress bar. Reading history, typing and switching tabs don't reset this.
    fn elapsed(&mut self, duration: Duration) -> Option<Duration> {
        if matches!(self.phase, Phase::Idle) {
            return None;
        }
        self.advance(Instant::now(), duration)
    }

    fn advance(&mut self, now: Instant, duration: Duration) -> Option<Duration> {
        let elapsed = match self.phase {
            Phase::Idle => return None,
            Phase::Waiting => {
                self.phase = Phase::Playing(now);
                Duration::ZERO
            }
            Phase::Playing(start) => now.saturating_duration_since(start),
        };
        if elapsed >= duration {
            self.phase = Phase::Idle;
            return None;
        }
        self.next_frame = true;
        Some(elapsed)
    }

    pub(crate) fn page(&mut self, element: impl Styled + IntoElement) -> AnyElement {
        match self.elapsed(PAGE) {
            Some(elapsed) => enter(element, elapsed, PAGE, 1.0),
            None => element.into_any_element(),
        }
    }

    pub(crate) fn guide(&mut self, rows: usize) -> GuideFrame {
        let duration = guide_duration(rows);
        GuideFrame(self.elapsed(duration))
    }

    pub(super) fn progress_visible(&mut self) {
        self.next_frame = true;
    }

    // Coalesce progress bar + content into the same frame request. No timer or
    // animation wrapper remains active once the last pending frame has painted.
    pub(crate) fn schedule(&mut self, window: &gpui::Window) {
        if std::mem::take(&mut self.next_frame) {
            window.request_animation_frame();
        }
    }
}

fn guide_duration(rows: usize) -> Duration {
    if rows == 0 {
        Duration::ZERO
    } else {
        CARD + STAGGER * (rows - 1) as u32
    }
}

pub(crate) struct GuideFrame(Option<Duration>);

impl GuideFrame {
    pub(crate) fn item(&self, index: usize, element: impl Styled + IntoElement) -> AnyElement {
        if let Some(elapsed) = self.0 {
            let local = elapsed.saturating_sub(STAGGER * index as u32);
            if local < CARD {
                return enter(element, local, CARD, 0.97);
            }
        }
        element.into_any_element()
    }
}

fn progress(elapsed: Duration, duration: Duration) -> f32 {
    crate::voice::motion::cubic_bezier(0.2, 0.8, 0.2, 1.0, elapsed.as_secs_f32() / duration.as_secs_f32())
}

fn enter(mut element: impl Styled + IntoElement, elapsed: Duration, duration: Duration, from_scale: f32) -> AnyElement {
    let t = progress(elapsed, duration);
    let opacity = element.style().opacity.unwrap_or(1.0);
    let scale = from_scale + (1.0 - from_scale) * t;
    gpui::uniform_scale(element.opacity(opacity * t), scale)
        .translate_y(px(8.0 * (1.0 - t)))
        .into_any_element()
}

#[cfg(windows)]
fn animations_enabled() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION};
    let mut enabled: windows_sys::core::BOOL = 1;
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL. Query only on navigation.
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            std::ptr::from_mut(&mut enabled).cast(),
            0,
        )
    };
    enabled != 0
}

#[cfg(not(windows))]
fn animations_enabled() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_web_easing_and_timing() {
        assert_eq!(PAGE, Duration::from_millis(280));
        for duration in [PAGE, CARD] {
            for (step, expected) in [(0, 0.), (1, 0.7672843), (2, 0.9460795), (3, 0.9911082), (4, 1.)] {
                let t = progress(duration * step / 4, duration);
                assert!((t - expected).abs() < 0.0001);
            }
        }
    }

    #[gpui::test]
    fn entrance_keeps_layout_and_moves_click_targets_with_paint(cx: &mut gpui::TestAppContext) {
        use gpui::{canvas, div, point, size, HitboxBehavior, ParentElement};

        let cx = cx.add_empty_window();
        let space = size(px(200.), px(100.));
        // At 45 ms card two is just starting and card one has already moved.
        for (card, expected_width, expected_dy) in [
            (None, 200., 8.),
            (Some(1), 194., 8.),
            (
                Some(0),
                194. + 6. * progress(STAGGER, CARD),
                8. * (1. - progress(STAGGER, CARD)),
            ),
        ] {
            cx.draw(point(px(10.), px(20.)), space, |_, _| {
                let probe = canvas(
                    move |bounds, window, _| {
                        assert_eq!(bounds.size, space);
                        assert_eq!(bounds.origin, point(px(10.), px(20.)));
                        let hit = window.insert_hitbox(bounds, HitboxBehavior::Normal);
                        assert!((f32::from(hit.bounds.size.width) - expected_width).abs() < 0.001);
                        assert!((f32::from(hit.center().x - bounds.center().x)).abs() < 0.001);
                        assert!((f32::from(hit.center().y - bounds.center().y) - expected_dy).abs() < 0.001);
                    },
                    |_, _, _, _| {},
                )
                .size_full();
                let body = div().size_full().child(probe);
                match card {
                    Some(index) => GuideFrame(Some(STAGGER)).item(index, body),
                    None => enter(body, Duration::ZERO, PAGE, 1.0),
                }
            });
        }
    }

    #[test]
    fn first_ready_frame_starts_once_and_stops_requesting_frames() {
        let now = Instant::now();
        let mut motion = RouteMotion {
            phase: Phase::Waiting,
            ..Default::default()
        };
        assert!(!motion.next_frame);
        assert_eq!(motion.advance(now, PAGE), Some(Duration::ZERO));
        assert!(std::mem::take(&mut motion.next_frame));
        assert_eq!(motion.advance(now + PAGE / 2, PAGE), Some(PAGE / 2));
        assert!(std::mem::take(&mut motion.next_frame));
        assert_eq!(motion.advance(now + PAGE, PAGE), None);
        assert_eq!(motion.advance(now + PAGE * 2, PAGE), None);
        assert!(!motion.next_frame);
    }

    #[test]
    fn stagger_ends_with_last_card_and_navigation_cancels_it() {
        let mut motion = RouteMotion {
            phase: Phase::Waiting,
            ..Default::default()
        };
        let now = Instant::now();
        assert_eq!(guide_duration(0), Duration::ZERO);
        assert_eq!(guide_duration(1), Duration::from_millis(380));
        let total = guide_duration(5);
        assert_eq!(total, Duration::from_millis(560));
        assert!(motion.advance(now, total).is_some());
        assert!(motion.advance(now + Duration::from_millis(501), total).is_some());
        motion.navigate(&Route::Friends);
        assert_eq!(motion.advance(now + Duration::from_millis(520), total), None);
    }
}
