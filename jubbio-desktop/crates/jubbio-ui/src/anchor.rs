//! Trigger-bounds capture for `DropdownMenu` (ui/dropdown-menu.tsx) parity.
//!
//! React's Radix `DropdownMenu` anchors its content to the TRIGGER element (default
//! `side="bottom"`, `align="start"`, `sideOffset=4`) and never uses the cursor. GPUI click
//! events only carry the cursor position, so to open a dropdown under its button we must know the
//! button's real bounds. `anchored` embeds a zero-size `gpui::canvas` in the trigger that records
//! its layout bounds (window coordinates) into a thread-local map keyed by a stable string; the
//! click handler then reads them back with [`bounds`] and calls `Menu::open_below`.
use gpui::{canvas, prelude::*, px, Bounds, Pixels, SharedString};
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    static BOUNDS: RefCell<HashMap<SharedString, Bounds<Pixels>>> = RefCell::new(HashMap::new());
}

thread_local! {
    static MUTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// While muted, new probes record nothing: a second chat on screen draws the same triggers, and popovers must
/// stay with the chat in use. Returns the previous state.
pub fn mute(muted: bool) -> bool {
    MUTED.with(|state| state.replace(muted))
}

/// Whether the element being built belongs to a chat that is on screen but not in use.
pub fn muted() -> bool {
    MUTED.with(std::cell::Cell::get)
}

/// A zero-size, absolutely-positioned bounds probe recording its parent's bounds under `key`. Add
/// it as a child of the trigger (the trigger must be positioned so `size_full` matches it); read
/// the bounds back later with [`bounds`]. Use [`anchored`] to attach it in one call.
pub fn probe(key: impl Into<SharedString>) -> impl gpui::IntoElement {
    capture(key).absolute().size_full()
}

/// Capture an unpadded surface, using all four edges instead of a flex child's static position.
pub fn surface_probe(key: impl Into<SharedString>) -> impl gpui::IntoElement {
    capture(key).absolute().inset_0()
}

fn capture(key: impl Into<SharedString>) -> gpui::Canvas<()> {
    let key: SharedString = key.into();
    let muted = muted();
    canvas(
        move |b, _, _| {
            if muted {
                return;
            }
            BOUNDS.with(|map| map.borrow_mut().insert(key.clone(), b));
        },
        |_, _, _, _| {},
    )
}

/// Attaches a zero-size bounds probe to `element` so its painted bounds are recorded under `key`.
/// The element must be positioned (the probe is `absolute().size_full()`), which every menu
/// trigger here already is (a flex row child). Read the bounds later with [`bounds`].
pub fn anchored<E: ParentElement>(key: impl Into<SharedString>, element: E) -> E {
    element.child(probe(key))
}

/// The last painted bounds of the trigger recorded under `key`, or `None` if it has not been
/// painted yet this session (fall back to the cursor position in that case).
pub fn bounds(key: &str) -> Option<Bounds<Pixels>> {
    BOUNDS.with(|map| map.borrow().get(key).copied())
}

// ---------------------------------------------------------------------------
// Click triggers
// ---------------------------------------------------------------------------
//
// React anchors every Popover / DropdownMenu to its trigger, never to the cursor. GPUI clicks only carry the cursor
// position, so call sites used to open overlays "at the pointer". Clickable kit buttons record their bounds here
// (`trigger_probe`), and the overlay kit (`popover`, `Menu`) snaps a position that lies inside such a button to the
// button's edge: below it, aligned to the side with more room. Positions that do not lie inside a recorded button
// (right-click menus, already trigger-aligned points) are left alone.

thread_local! {
    static TRIGGERS: RefCell<(Vec<Bounds<Pixels>>, Vec<Bounds<Pixels>>)> = const { RefCell::new((Vec::new(), Vec::new())) };
}

/// Called once per frame (by `occluder::begin_frame`): this frame's triggers become the lookup set.
pub(crate) fn rotate_triggers() {
    TRIGGERS.with(|t| {
        let mut t = t.borrow_mut();
        let current = std::mem::take(&mut t.0);
        t.1 = current;
    });
}

/// A zero-cost absolute child recording its parent's bounds as a click trigger. The parent must be positioned.
pub fn trigger_probe() -> impl gpui::IntoElement {
    canvas(
        |bounds, _, _| {
            TRIGGERS.with(|t| t.borrow_mut().0.push(bounds));
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

/// The smallest recorded trigger containing `point` (the last painted frame, else the one being built).
pub fn trigger_at(point: gpui::Point<Pixels>) -> Option<Bounds<Pixels>> {
    TRIGGERS.with(|t| {
        let t = t.borrow();
        t.1.iter()
            .chain(t.0.iter())
            .filter(|b| b.contains(&point))
            .min_by(|a, b| {
                let area = |r: &Bounds<Pixels>| f32::from(r.size.width) * f32::from(r.size.height);
                area(a).total_cmp(&area(b))
            })
            .copied()
    })
}

/// Where an overlay of `width` opened by a click at `point` belongs: `(top-left corner, right aligned)`. Below the
/// trigger with `gap`, left edge aligned when the trigger sits in the left half of the window, right edges otherwise.
pub fn snap_below(point: gpui::Point<Pixels>, width: Pixels, gap: f32, window_width: Pixels) -> Option<(gpui::Point<Pixels>, bool)> {
    let trigger = trigger_at(point)?;
    let end = trigger.center().x > window_width / 2.0 && trigger.right() - width >= px(8.0);
    let x = if end { trigger.right() - width } else { trigger.left() };
    Some((gpui::point(x, trigger.bottom() + px(gap)), end))
}
