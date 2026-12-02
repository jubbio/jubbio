//! Sliding active-tab pill shared by the friends tab strip and the discover/store filter bars.
//! Only one highlight box exists; it sits absolutely behind the buttons and slides (x + width) from
//! the old active tab to the new one when the selection changes. `with_animation` replays its 0 -> 1
//! delta on every (re)mount, so the gate must stay true across the whole window — otherwise a scroll
//! / data refresh on the same tab would restart the slide, or a one-render gate would drop the
//! wrapper before the tween is visible. `target(...)` is called once per render with the freshly
//! measured rect of the active tab; it returns the rect the pill should paint (`Phase::Animate` from
//! `prev` to `curr` during the window, `Phase::Static` otherwise) and never animates on first mount.
//! Render-thread only, so a thread-local is enough.
use std::cell::RefCell;
use std::time::{Duration, Instant};

pub const DURATION: Duration = Duration::from_millis(190);

/// `(x, width)` in pixels, relative to the tab-strip content box.
pub type Rect = (f32, f32);

#[derive(Clone)]
struct State {
    /// Page/component this state belongs to; a change resets instead of sliding across pages.
    scope: String,
    tab: String,
    /// Settled rect of the current active tab (updated every render so resizes track).
    curr: Rect,
    /// Rect the pill is sliding from (the previous active tab's rect at switch time).
    prev: Rect,
    since: Instant,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

pub enum Phase {
    /// Paint statically at this rect (no animation element).
    Static(Rect),
    /// Tween from `from` to `to` over DURATION; caller drives it with `with_animation`.
    Animate { from: Rect, to: Rect },
}

fn target_inner(scope: &str, tab: &str, curr: Rect) -> Phase {
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        match state.as_ref() {
            // First render for this scope: settle in place, no slide.
            None => {
                *state = Some(State {
                    scope: scope.to_owned(),
                    tab: tab.to_owned(),
                    curr,
                    prev: curr,
                    since: Instant::now(),
                });
                Phase::Static(curr)
            }
            // Another page/bar: reset rather than sliding over from its coordinates.
            Some(s) if s.scope != scope => {
                *state = Some(State {
                    scope: scope.to_owned(),
                    tab: tab.to_owned(),
                    curr,
                    prev: curr,
                    since: Instant::now(),
                });
                Phase::Static(curr)
            }
            // Tab switched: slide from the old active rect to the new one.
            Some(s) if s.tab != tab => {
                let from = s.curr;
                *state = Some(State {
                    scope: scope.to_owned(),
                    tab: tab.to_owned(),
                    curr,
                    prev: from,
                    since: Instant::now(),
                });
                Phase::Animate { from, to: curr }
            }
            // Same tab, still inside the window: keep tweening toward the (possibly
            // re-measured) current rect so the slide completes.
            Some(s) if s.since.elapsed() < DURATION => {
                let from = s.prev;
                // Keep prev fixed, refresh curr so a width change mid-window is honoured.
                *state = Some(State {
                    scope: scope.to_owned(),
                    tab: tab.to_owned(),
                    curr,
                    prev: from,
                    since: s.since,
                });
                Phase::Animate { from, to: curr }
            }
            // Same tab, window elapsed: settle at the current rect.
            Some(_) => {
                *state = Some(State {
                    scope: scope.to_owned(),
                    tab: tab.to_owned(),
                    curr,
                    prev: curr,
                    since: Instant::now(),
                });
                Phase::Static(curr)
            }
        }
    })
}

/// Friends tab strip (kept as the original single-scope entry point).
pub fn target(tab: &str, curr: Rect) -> Phase {
    target_inner("friends", tab, curr)
}

/// Shared by discover/store filter bars; each `scope` keeps its own slide state.
pub fn target_scoped(scope: &str, tab: &str, curr: Rect) -> Phase {
    target_inner(scope, tab, curr)
}

/// Linear interpolate a rect; `with_animation`'s easing already shapes `t`.
pub fn lerp(from: Rect, to: Rect, t: f32) -> Rect {
    (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)
}
