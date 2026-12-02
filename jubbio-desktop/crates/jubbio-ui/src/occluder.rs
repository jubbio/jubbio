//! Rectangles of overlays (menus, popovers) painted this frame.
//!
//! The video player is a native window drawn above everything GPUI paints. To keep a menu or popover visible over
//! it, the player cuts these rectangles out of its window instead of hiding. Overlays add [`probe`] to their panel;
//! the frame's owner calls [`begin_frame`] before building the view tree, and the player reads [`rects`] while painting
//! (prepaint of every overlay has run by then).
use gpui::{canvas, prelude::*, Bounds, Pixels};
use std::cell::RefCell;

thread_local! {
    static RECTS: RefCell<Vec<Bounds<Pixels>>> = const { RefCell::new(Vec::new()) };
}

/// Forget last frame's rectangles.
pub fn begin_frame() {
    RECTS.with(|rects| rects.borrow_mut().clear());
    crate::anchor::rotate_triggers();
}

/// The overlay rectangles recorded so far this frame (window coordinates).
pub fn rects() -> Vec<Bounds<Pixels>> {
    RECTS.with(|rects| rects.borrow().clone())
}

/// A zero-cost absolute child recording its parent's bounds. The parent must be positioned.
pub fn probe() -> impl IntoElement {
    canvas(
        |bounds, _, _| {
            RECTS.with(|rects| rects.borrow_mut().push(bounds));
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}
