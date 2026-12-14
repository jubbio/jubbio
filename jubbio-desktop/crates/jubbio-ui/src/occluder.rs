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

/// Native media windows use rectangular cutouts. Follow the rounded silhouette
/// of a floating control without exposing the underlying panel at its corners.
pub fn rounded_probe(radius: f32) -> impl IntoElement {
    canvas(
        move |bounds, _, _| {
            RECTS.with(|rects| rounded_rows(&mut rects.borrow_mut(), bounds, radius));
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

fn rounded_rows(rects: &mut Vec<Bounds<Pixels>>, bounds: Bounds<Pixels>, radius: f32) {
    use gpui::{point, px, size};
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    let r = radius.min(width * 0.5).min(height * 0.5).max(0.).floor();
    let mut strip = |inset: f32, y: f32, h: f32| {
        if h > 0. {
            rects.push(Bounds::new(
                bounds.origin + point(px(inset), px(y)),
                size(px(width - 2. * inset), px(h)),
            ));
        }
    };
    let mut top = 0.;
    while top < r {
        // Combine adjacent scanlines with the same horizontal inset.
        let offset = |y: f32| (r - (r * r - (r - y - 0.5).powi(2)).sqrt()).round();
        let inset = offset(top);
        let mut end = top + 1.;
        while end < r && offset(end) == inset {
            end += 1.;
        }
        strip(inset, top, end - top);
        strip(inset, height - end, end - top);
        top = end;
    }
    strip(0., r, height - 2. * r);
}

#[test]
fn rounded_cutout_leaves_corners_visible_and_controls_clickable() {
    use gpui::{point, px, size};
    let mut rows = Vec::new();
    let bar = Bounds::new(point(px(120.), px(600.)), size(px(320.), px(54.)));
    rounded_rows(&mut rows, bar, 16.);
    let cut = |x, y| rows.iter().any(|rect| rect.contains(&point(px(x), px(y))));
    assert!(!cut(121., 601.) && !cut(439., 653.));
    assert!(cut(121., 627.) && cut(439., 627.));
    assert!(cut(280., 601.) && cut(280., 653.));
}
