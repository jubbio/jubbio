//! The "kibar" (thin, overlay, hover-brightening) scrollbar shared by every long scrollable area.
//!
//! The visual reference is Slint's chat scrollbar (`jubbio-native/ui/chat.slint`): a 5px-wide track
//! inset 7px from the right edge / 4px from the top and bottom, a rounded thumb `max(24px, …)`, idle
//! colour `surface_inset`, hover/scroll colour `border_strong`, and nothing drawn when the content
//! fits. React's `.scrollbar-thin` / `.sidebar-scrollbar` CSS describes the same thing: a 5–6px
//! transparent-until-hover rounded thumb (`rgba(100,116,139,0.4→0.5)` ≈ slate-500).
//!
//! GPUI has no built-in scrollbar primitive and the vendored `div`/`uniform_list`/`list` elements do
//! not draw one, so this is a custom overlay: a tiny absolutely-positioned thumb whose size and offset
//! are derived from a scroll handle's `(viewport, content, scrolled)` geometry. A call site drops
//! `.child(scrollbar(id, metrics, target))` into a `relative()` container; the thumb reflects the live
//! scroll position and brightens on `hover`. The geometry a scroll handle reports is captured during
//! layout, so on the very first frame (before any layout) the area reads as "fits" and no thumb shows;
//! it appears on the next paint, which is how Slint's timer-fed scrollbar behaves too.
//!
//! Thumb drags use window capture listeners, including release outside the pane. Wheel easing is
//! cancelled on grab; the grab-time mapping and thumb geometry stay fixed until release.
use crate::theme::Theme;
use gpui::{
    canvas, div, fill, point, prelude::*, px, size, AnyElement, Bounds, CursorStyle, DispatchPhase,
    HitboxBehavior, ListState, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ScrollHandle, SharedString, UniformListScrollHandle,
};
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    /// Whether the mouse was over the scroll area of each scrollbar at the last paint. The thumb is only shown while
    /// it is (web: the thin scrollbar is transparent until its scroll area is hovered).
    static AREA_HOVER: RefCell<HashMap<SharedString, bool>> = RefCell::new(HashMap::new());
}

fn area_hovered(id: &SharedString) -> bool {
    AREA_HOVER.with(|map| map.borrow().get(id).copied().unwrap_or(false))
}

/// Records whether the mouse is over `area` and asks for a frame when that changes (the thumb appears / goes).
fn track_area(id: SharedString, area: Bounds<gpui::Pixels>, window: &mut gpui::Window) {
    let inside = area.contains(&window.mouse_position());
    AREA_HOVER.with(|map| map.borrow_mut().insert(id.clone(), inside));
    let view = window.current_view();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        let inside = area.contains(&event.position);
        // (read first: `area_hovered` borrows the same map that `insert` needs mutably)
        if inside != area_hovered(&id) {
            AREA_HOVER.with(|map| map.borrow_mut().insert(id.clone(), inside));
            cx.notify(view);
        }
    });
}

/// Track geometry constants (Slint chat scrollbar).
const WIDTH: f32 = 5.0;
/// Inset from the right edge.
const RIGHT: f32 = 2.0;
/// Inset from the top and bottom (track = viewport − 2·INSET_Y).
const INSET_Y: f32 = 4.0;
/// Minimum thumb height so a very long list still shows a grabbable thumb.
const MIN_THUMB: f32 = 24.0;

#[derive(Clone)]
struct Drag {
    id: SharedString,
    target: ScrollTarget,
    start_y: f32,
    start_scrolled: f32,
    ratio: f32,
    travel: f32,
    position: f32,
    thumb: f32,
}
thread_local! { static DRAG:RefCell<Option<Drag>>=const{RefCell::new(None)}; }
pub fn cancel_drag() {
    let drag = DRAG.with(|s| s.borrow_mut().take());
    if let Some(drag) = drag {
        drag.target.drag_ended();
    }
}
/// Attached once to the app root, so removing a pane cannot strand its drag.
pub fn drag_guard() -> AnyElement {
    gpui::canvas(
        |_, _, _| (),
        |_, _, window, _| {
            let view = window.current_view();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase != gpui::DispatchPhase::Capture {
                    return;
                }
                let grab = DRAG.with(|s| s.borrow().clone());
                let Some(grab) = grab else { return };
                if event.pressed_button != Some(MouseButton::Left) {
                    cancel_drag();
                    cx.notify(view);
                    return;
                }
                let at = (grab.start_scrolled + (f32::from(event.position.y) - grab.start_y) * grab.ratio)
                    .clamp(0.0, grab.travel);
                if at != grab.position {
                    DRAG.with(|s| {
                        if let Some(drag) = s.borrow_mut().as_mut() {
                            drag.position = at;
                        }
                    });
                    grab.target.set_scrolled(at);
                    cx.notify(view);
                }
                cx.stop_propagation();
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase != gpui::DispatchPhase::Capture || event.button != MouseButton::Left {
                    return;
                }
                let grab = DRAG.with(|s| s.borrow_mut().take());
                if let Some(grab) = grab {
                    let at = (grab.start_scrolled + (f32::from(event.position.y) - grab.start_y) * grab.ratio)
                        .clamp(0.0, grab.travel);
                    grab.target.set_scrolled(at);
                    grab.target.drag_ended();
                    cx.notify(view);
                    cx.stop_propagation();
                }
            });
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

/// The scrollable element a dragged thumb writes its new offset back into. One variant per scroll
/// primitive the kit wraps; all three ultimately set a pixel scroll offset.
#[derive(Clone)]
pub enum ScrollTarget {
    /// A `div().overflow_y_scroll()` area.
    Div(ScrollHandle),
    /// A `uniform_list`.
    Uniform(UniformListScrollHandle),
    /// A variable-height `list()`.
    List(ListState),
}

impl ScrollTarget {
    /// The visible rectangle of the scroll area.
    fn viewport(&self) -> Bounds<gpui::Pixels> {
        match self {
            ScrollTarget::Div(handle) => handle.bounds(),
            ScrollTarget::Uniform(handle) => handle.0.borrow().base_handle.bounds(),
            ScrollTarget::List(state) => state.viewport_bounds(),
        }
    }

    /// Freeze the measured content height for the duration of a drag so the thumb does not jump as
    /// `list()` measures more items (no-op for the pixel-exact div/uniform handles).
    fn drag_started(&self) {
        if let ScrollTarget::List(state) = self {
            state.scrollbar_drag_started();
        }
    }

    /// Release the drag-time height freeze (no-op for div/uniform).
    fn drag_ended(&self) {
        if let ScrollTarget::List(state) = self {
            state.scrollbar_drag_ended();
        }
    }

    /// Scroll so that `scrolled` pixels are above the top of the viewport. `div`/`uniform` keep the
    /// offset in the negative convention (offset.y = −scroll_top); `list()` has its own setter.
    fn set_scrolled(&self, scrolled: f32) {
        let scrolled = scrolled.max(0.0);
        match self {
            ScrollTarget::Div(handle) => {
                // eased, like the wheel: the page glides to where the thumb is
                let offset = handle.offset();
                handle.smooth_scroll_to(point(offset.x, px(-scrolled)));
            }
            ScrollTarget::Uniform(handle) => {
                let base = handle.0.borrow().base_handle.clone();
                let offset = base.offset();
                base.smooth_scroll_to(point(offset.x, px(-scrolled)));
            }
            ScrollTarget::List(state) => {
                state.set_offset_from_scrollbar(point(px(0.0), px(-scrolled)));
            }
        }
    }
}

/// The measured scroll state a thumb needs: visible height, total content height, pixels scrolled
/// past the top. All in px. `scrolled` is clamped into `0..=(content-viewport)` by the drawer.
#[derive(Clone, Copy)]
pub struct ScrollMetrics {
    pub viewport: f32,
    pub content: f32,
    pub scrolled: f32,
}

impl ScrollMetrics {
    /// Metrics for a `div().overflow_y_scroll()` area via its [`ScrollHandle`].
    pub fn from_div(handle: &ScrollHandle) -> Self {
        let viewport = f32::from(handle.bounds().size.height);
        let max = f32::from(handle.max_offset().height);
        Self {
            viewport,
            content: viewport + max,
            scrolled: -f32::from(handle.offset().y),
        }
    }

    /// Metrics for a `uniform_list` via its [`UniformListScrollHandle`].
    pub fn from_uniform(handle: &UniformListScrollHandle) -> Self {
        let state = handle.0.borrow();
        let (viewport, content) = state
            .last_item_size
            .map(|size| (f32::from(size.item.height), f32::from(size.contents.height)))
            .unwrap_or((0.0, 0.0));
        Self {
            viewport,
            content,
            scrolled: -f32::from(state.base_handle.offset().y),
        }
    }

    /// Metrics for a `list()` via its [`ListState`].
    pub fn from_list(state: &ListState) -> Self {
        let viewport = f32::from(state.viewport_bounds().size.height);
        let max = f32::from(state.max_offset_for_scrollbar().height);
        Self {
            viewport,
            content: viewport + max,
            scrolled: -f32::from(state.scroll_px_offset_for_scrollbar().y),
        }
    }
}

/// Place after the scrollable div so the thumb reads its current frame's bounds and clamped offset.
pub fn div_scrollbar(id: impl Into<SharedString>, handle: &ScrollHandle) -> impl IntoElement {
    let id = id.into();
    let measure_id = id.clone();
    let handle = handle.clone();
    let handle_for_area = handle.clone();
    canvas(
        move |_, window, _| {
            let viewport = handle.bounds();
            let thumb = Thumb::measure(&measure_id, ScrollMetrics::from_div(&handle))?;
            let bounds = Bounds::new(
                point(viewport.right() - px(RIGHT + WIDTH), viewport.top() + px(thumb.y)),
                size(px(WIDTH), px(thumb.height)),
            );
            let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
            Some((thumb, hitbox, ScrollTarget::Div(handle)))
        },
        move |_, state, window, _| {
            let Some((thumb, hitbox, target)) = state else { return };
            let hovered = hitbox.is_hovered(window);
            track_area(id.clone(), ScrollTarget::Div(handle_for_area.clone()).viewport(), window);
            let shown = hovered || thumb.dragging || area_hovered(&id);
            if shown {
                let color = if hovered || thumb.dragging { Theme::border_strong() } else { Theme::surface_inset() };
                window.paint_quad(fill(hitbox.bounds, color).corner_radii(px(WIDTH / 2.0)));
                window.set_cursor_style(CursorStyle::PointingHand, &hitbox);
            }
            let view = window.current_view();
            let hover_hitbox = hitbox.clone();
            window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && hovered != hover_hitbox.is_hovered(window) {
                    cx.notify(view);
                }
            });
            let drag_id = id.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && event.button == MouseButton::Left && hitbox.is_hovered(window) {
                    thumb.grab(drag_id.clone(), target.clone(), f32::from(event.position.y));
                    cx.notify(view);
                    cx.stop_propagation();
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

/// Draw the thin overlay thumb for `metrics`, or nothing when the content fits (or geometry has not
/// been measured yet). Place it as a child of a `relative()` container that wraps the scroll area:
/// it pins itself to the right edge and does not take layout space. `id` must be unique in the view
/// so the thumb's own hover state tracks correctly.
///
/// `target` is the scroll element this scrollbar controls; dragging the thumb writes the mapped
/// offset back into it.
pub fn scrollbar(id: &'static str, metrics: ScrollMetrics, target: ScrollTarget) -> AnyElement {
    let key = SharedString::from(id);
    let Some(thumb) = Thumb::measure(&key, metrics) else { return div().into_any_element() };
    let shown = thumb.dragging || area_hovered(&key);
    let area = target.clone();
    let area_key = key.clone();
    div().absolute().top_0().h_full().right(px(RIGHT)).w(px(WIDTH)).when(!shown, |track| track.opacity(0.0)).child(
        canvas(move |_, _, _| (), move |_, _, window, _| track_area(area_key, area.viewport(), window)).absolute().size_0(),
    ).child(
        div().id(id).absolute().top(px(thumb.y)).right_0().w(px(WIDTH)).h(px(thumb.height))
            .rounded(px(WIDTH / 2.0)).cursor_pointer()
            .when(thumb.dragging, |s| s.bg(Theme::border_strong()))
            .when(!thumb.dragging, |s| s.bg(Theme::surface_inset()).hover(|s| s.bg(Theme::border_strong())))
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                thumb.grab(key.clone(), target.clone(), f32::from(event.position.y));
                cx.stop_propagation();
                window.refresh();
            }),
    ).into_any_element()
}

#[derive(Clone, Copy)]
struct Thumb {
    y: f32,
    height: f32,
    scrolled: f32,
    travel: f32,
    free: f32,
    dragging: bool,
}

impl Thumb {
    fn measure(id: &SharedString, metrics: ScrollMetrics) -> Option<Self> {
        let ScrollMetrics {
            viewport,
            content,
            scrolled,
        } = metrics;
        let travel = content - viewport;
        // Whether this scrollbar is the one being dragged right now.
        let grab = DRAG.with(|drag| drag.borrow().as_ref().filter(|drag| &drag.id == id).cloned());
        let dragging = grab.is_some();
        // Nothing to scroll (or not laid out yet) → no scrollbar, exactly like Slint's `if travel > 0`.
        if viewport <= 0.0 || travel <= 0.5 {
            // If the area stopped overflowing mid-drag (e.g. it shrank), release the stale drag so a
            // later real drag is not ignored.
            if dragging {
                cancel_drag();
            }
            return None;
        }

        let track = (viewport - 2.0 * INSET_Y).max(0.0);
        // Thumb height proportional to the visible fraction, floored at MIN_THUMB.
        let thumb = grab
            .as_ref()
            .map(|drag| drag.thumb)
            .unwrap_or((track * viewport / content).max(MIN_THUMB).min(track));
        let scrolled = grab
            .as_ref()
            .map(|drag| drag.position)
            .unwrap_or(scrolled)
            .clamp(0.0, grab.as_ref().map_or(travel, |drag| drag.travel));
        let travel = grab.as_ref().map_or(travel, |drag| drag.travel);
        // Free pixel travel of the thumb inside the track. The drag maps it onto the content travel:
        // moving the thumb `free` px scrolls the content `travel` px.
        let free = (track - thumb).max(0.0);
        // Map scroll position onto the free travel of the thumb within the track.
        let thumb_y = if travel > 0.0 {
            INSET_Y + free * (scrolled / travel)
        } else {
            INSET_Y
        };

        Some(Self { y: thumb_y, height: thumb, scrolled, travel, free, dragging })
    }

    fn grab(self, id: SharedString, target: ScrollTarget, start_y: f32) {
        cancel_drag();
        target.drag_started();
        DRAG.with(|drag| {
            *drag.borrow_mut() = Some(Drag {
                id,
                target,
                start_y,
                start_scrolled: self.scrolled,
                ratio: if self.free > 0.0 { self.travel / self.free } else { 0.0 },
                travel: self.travel,
                position: self.scrolled,
                thumb: self.height,
            });
        });
    }
}
