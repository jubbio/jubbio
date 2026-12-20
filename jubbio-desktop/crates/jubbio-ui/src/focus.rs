//! Keyboard focus: `Tab` / `Shift+Tab` move through the controls in the order they are drawn, and an open dialog keeps the
//! focus inside itself.
//!
//! * a control that can be reached with Tab is wrapped in [`tabbable`] (a focus ring shows while it has the keyboard focus; a
//!   click does not move the focus to it, so it behaves as before)
//! * the window's root handles [`TabNext`] / [`TabPrev`] with [`cycle`]
//! * a dialog registers its card with [`register_trap`]: while one is open, [`cycle`] only visits the controls inside the
//!   newest one
use crate::theme::{alpha, Theme};
use gpui::{actions, point, px, App, BoxShadow, FocusHandle, KeyBinding, MouseButton, StatefulInteractiveElement, Styled, WeakFocusHandle, Window};
use std::cell::RefCell;

actions!(jubbio_focus, [TabNext, TabPrev]);

/// Tab and Shift+Tab, except in the chat composer (it keeps Tab for the suggestions of its autocomplete).
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("tab", TabNext, Some("!Composer")), KeyBinding::new("shift-tab", TabPrev, Some("!Composer"))]);
}

thread_local! {
    static TRAPS: RefCell<Vec<WeakFocusHandle>> = const { RefCell::new(Vec::new()) };
}

/// A dialog's card: while it exists the Tab key stays inside it. Later dialogs sit above earlier ones.
pub fn register_trap(handle: &FocusHandle) {
    TRAPS.with(|traps| {
        let mut traps = traps.borrow_mut();
        traps.retain(|weak| weak.upgrade().is_some());
        if !traps.iter().any(|weak| weak.upgrade().is_some_and(|known| known == *handle)) {
            traps.push(handle.downgrade());
        }
    });
}

/// The newest dialog card that is in the drawn frame (one that was just closed is ignored).
fn topmost_trap(window: &Window) -> Option<FocusHandle> {
    TRAPS.with(|traps| traps.borrow().iter().rev().filter_map(|weak| weak.upgrade()).find(|handle| handle.is_rendered(window)))
}

/// Whether a dialog is blocking keyboard input to the page behind it.
pub fn dialog_open(window: &Window) -> bool {
    topmost_trap(window).is_some()
}

/// Whether the keyboard focus is inside the newest open dialog.
pub fn in_dialog(window: &Window, cx: &App) -> bool {
    topmost_trap(window).is_some_and(|trap| trap.contains_focused(window, cx))
}

/// Moves the focus to the next (or previous) control, inside the open dialog when there is one.
pub fn cycle(window: &mut Window, cx: &App, forward: bool) {
    let step = |window: &mut Window| if forward { window.focus_next() } else { window.focus_prev() };
    let Some(trap) = topmost_trap(window) else {
        step(window);
        return;
    };
    let before = window.focused(cx);
    // the stops are visited in a ring: the loop comes back into the dialog when a step leaves it
    for _ in 0..512 {
        step(window);
        if trap.contains_focused(window, cx) {
            return;
        }
    }
    // a dialog without a single control: the focus stays where it was
    if let Some(before) = before {
        window.focus(&before);
    }
}

/// The ring that shows which control has the keyboard focus.
fn ring() -> Vec<BoxShadow> {
    vec![BoxShadow { color: alpha(Theme::accent_primary(), 0.65).into(), offset: point(px(0.0), px(0.0)), blur_radius: px(0.0), spread_radius: px(2.0) }]
}

/// Makes a control a tab stop: Tab reaches it, Enter and Space click it (GPUI does that for a focusable element with a click
/// handler) and the ring shows while it has the focus. A mouse press does not take the focus to it.
pub fn tabbable<E: StatefulInteractiveElement>(element: E) -> E {
    element.tab_index(0).focus(|style| style.shadow(ring())).on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
}
