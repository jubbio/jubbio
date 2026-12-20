//! A list element that can be used to render a large number of differently sized elements
//! efficiently. Clients of this API need to ensure that elements outside of the scrolled
//! area do not change their height for this element to function correctly. If your elements
//! do change height, notify the list element via [`ListState::splice`] or [`ListState::reset`].
//! In order to minimize re-renders, this element's state is stored intrusively
//! on your own views, so that your code can coordinate directly with the list element's cached state.
//!
//! If all of your elements are the same height, see [`crate::UniformList`] for a simpler API

use crate::{
    AnyElement, App, AvailableSpace, Bounds, ContentMask, DispatchPhase, Edges, Element, EntityId,
    FocusHandle, GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId, IntoElement,
    Overflow, Pixels, Point, ScrollWheelEvent, Size, Style, StyleRefinement, Styled,
    Window, point, px, size,
};
use collections::VecDeque;
use refineable::Refineable as _;
use std::{cell::RefCell, ops::Range, rc::Rc};
use sum_tree::{Bias, Dimensions, SumTree};
use super::scroll_physics::{
    snap_to_device_pixel, spring_scroll_step, DEFAULT_TIME_CONSTANT, SCROLL_EPSILON,
};

type RenderItemFn = dyn FnMut(usize, &mut Window, &mut App) -> AnyElement + 'static;

/// Construct a new list element
pub fn list(
    state: ListState,
    render_item: impl FnMut(usize, &mut Window, &mut App) -> AnyElement + 'static,
) -> List {
    List {
        state,
        render_item: Box::new(render_item),
        style: StyleRefinement::default(),
        sizing_behavior: ListSizingBehavior::default(),
    }
}

/// A list element
pub struct List {
    state: ListState,
    render_item: Box<RenderItemFn>,
    style: StyleRefinement,
    sizing_behavior: ListSizingBehavior,
}

impl List {
    /// Set the sizing behavior for the list.
    pub fn with_sizing_behavior(mut self, behavior: ListSizingBehavior) -> Self {
        self.sizing_behavior = behavior;
        self
    }
}

/// The list state that views must hold on behalf of the list element.
#[derive(Clone)]
pub struct ListState(Rc<RefCell<StateInner>>);

impl std::fmt::Debug for ListState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ListState")
    }
}

struct StateInner {
    last_layout_bounds: Option<Bounds<Pixels>>,
    last_padding: Option<Edges<Pixels>>,
    items: SumTree<ListItem>,
    logical_scroll_top: Option<ListOffset>,
    alignment: ListAlignment,
    overdraw: Pixels,
    reset: bool,
    #[allow(clippy::type_complexity)]
    scroll_handler: Option<Box<dyn FnMut(&ListScrollEvent, &mut Window, &mut App)>>,
    scrollbar_drag_start_height: Option<Pixels>,
    measuring_behavior: ListMeasuringBehavior,
    // JUBBIO PATCH: item-anchored smooth wheel scroll. A wheel notch adds to `pending_scroll`
    // (pixels still to travel; negative = up); each frame eases a fraction of it onto the list via
    // relative `scroll_by`, which moves from the current `logical_scroll_top` item. Driving it
    // RELATIVE (not toward an absolute pixel target) is what prevents the Bottom-list jump: when
    // scrolling up measures earlier items, the measured content above grows, so any absolute
    // target shifts under the view -- but a relative step from the anchor item does not.
    pending_scroll: Pixels,
    pending_scroll_last_step: Option<std::time::Instant>,
    wheel_time_constant: f32,
    wheel_spring: bool,
    wheel_velocity: Pixels,
    snap_scroll_to_pixels: bool,
}

/// Whether the list is scrolling from top to bottom or bottom to top.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ListAlignment {
    /// The list is scrolling from top to bottom, like most lists.
    Top,
    /// The list is scrolling from bottom to top, like a chat log.
    Bottom,
}

/// A scroll event that has been converted to be in terms of the list's items.
pub struct ListScrollEvent {
    /// The range of items currently visible in the list, after applying the scroll event.
    pub visible_range: Range<usize>,

    /// The number of items that are currently visible in the list, after applying the scroll event.
    pub count: usize,

    /// Whether the list has been scrolled.
    pub is_scrolled: bool,
}

/// The sizing behavior to apply during layout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ListSizingBehavior {
    /// The list should calculate its size based on the size of its items.
    Infer,
    /// The list should not calculate a fixed size.
    #[default]
    Auto,
}

/// The measuring behavior to apply during layout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ListMeasuringBehavior {
    /// Measure all items in the list.
    /// Note: This can be expensive for the first frame in a large list.
    Measure(bool),
    /// Only measure visible items
    #[default]
    Visible,
}

impl ListMeasuringBehavior {
    fn reset(&mut self) {
        match self {
            ListMeasuringBehavior::Measure(has_measured) => *has_measured = false,
            ListMeasuringBehavior::Visible => {}
        }
    }
}

/// The horizontal sizing behavior to apply during layout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ListHorizontalSizingBehavior {
    /// List items' width can never exceed the width of the list.
    #[default]
    FitList,
    /// List items' width may go over the width of the list, if any item is wider.
    Unconstrained,
}

struct LayoutItemsResponse {
    max_item_width: Pixels,
    scroll_top: ListOffset,
    item_layouts: VecDeque<ItemLayout>,
}

struct ItemLayout {
    index: usize,
    element: AnyElement,
    size: Size<Pixels>,
}

/// Frame state used by the [List] element after layout.
pub struct ListPrepaintState {
    hitbox: Hitbox,
    layout: LayoutItemsResponse,
}

#[derive(Clone)]
enum ListItem {
    Unmeasured {
        focus_handle: Option<FocusHandle>,
    },
    Measured {
        size: Size<Pixels>,
        focus_handle: Option<FocusHandle>,
    },
}

impl ListItem {
    fn size(&self) -> Option<Size<Pixels>> {
        if let ListItem::Measured { size, .. } = self {
            Some(*size)
        } else {
            None
        }
    }

    fn focus_handle(&self) -> Option<FocusHandle> {
        match self {
            ListItem::Unmeasured { focus_handle } | ListItem::Measured { focus_handle, .. } => {
                focus_handle.clone()
            }
        }
    }

    fn contains_focused(&self, window: &Window, cx: &App) -> bool {
        match self {
            ListItem::Unmeasured { focus_handle } | ListItem::Measured { focus_handle, .. } => {
                focus_handle
                    .as_ref()
                    .is_some_and(|handle| handle.contains_focused(window, cx))
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct ListItemSummary {
    count: usize,
    rendered_count: usize,
    unrendered_count: usize,
    height: Pixels,
    has_focus_handles: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Count(usize);

#[derive(Clone, Debug, Default)]
struct Height(Pixels);

impl ListState {
    /// Construct a new list state, for storage on a view.
    ///
    /// The overdraw parameter controls how much extra space is rendered
    /// above and below the visible area. Elements within this area will
    /// be measured even though they are not visible. This can help ensure
    /// that the list doesn't flicker or pop in when scrolling.
    pub fn new(item_count: usize, alignment: ListAlignment, overdraw: Pixels) -> Self {
        let this = Self(Rc::new(RefCell::new(StateInner {
            last_layout_bounds: None,
            last_padding: None,
            items: SumTree::default(),
            logical_scroll_top: None,
            alignment,
            overdraw,
            scroll_handler: None,
            reset: false,
            scrollbar_drag_start_height: None,
            measuring_behavior: ListMeasuringBehavior::default(),
            pending_scroll: px(0.),
            pending_scroll_last_step: None,
            wheel_time_constant: DEFAULT_TIME_CONSTANT,
            wheel_spring: true,
            wheel_velocity: px(0.),
            snap_scroll_to_pixels: false,
        })));
        this.splice(0..0, item_count);
        this
    }

    /// Set the list to measure all items in the list in the first layout phase.
    ///
    /// This is useful for ensuring that the scrollbar size is correct instead of based on only rendered elements.
    pub fn measure_all(self) -> Self {
        self.0.borrow_mut().measuring_behavior = ListMeasuringBehavior::Measure(false);
        self
    }

    /// Reset this instantiation of the list state.
    ///
    /// Note that this will cause scroll events to be dropped until the next paint.
    pub fn reset(&self, element_count: usize) {
        let old_count = {
            let state = &mut *self.0.borrow_mut();
            state.reset = true;
            state.measuring_behavior.reset();
            state.logical_scroll_top = None;
            state.scrollbar_drag_start_height = None;
            state.items.summary().count
        };

        self.splice(0..old_count, element_count);
    }

    /// The number of items in this list.
    pub fn item_count(&self) -> usize {
        self.0.borrow().items.summary().count
    }

    /// Inform the list state that the items in `old_range` have been replaced
    /// by `count` new items that must be recalculated.
    pub fn splice(&self, old_range: Range<usize>, count: usize) {
        self.splice_focusable(old_range, (0..count).map(|_| None))
    }

    /// Register with the list state that the items in `old_range` have been replaced
    /// by new items. As opposed to [`Self::splice`], this method allows an iterator of optional focus handles
    /// to be supplied to properly integrate with items in the list that can be focused. If a focused item
    /// is scrolled out of view, the list will continue to render it to allow keyboard interaction.
    pub fn splice_focusable(
        &self,
        old_range: Range<usize>,
        focus_handles: impl IntoIterator<Item = Option<FocusHandle>>,
    ) {
        let state = &mut *self.0.borrow_mut();

        let mut old_items = state.items.cursor::<Count>(());
        let mut new_items = old_items.slice(&Count(old_range.start), Bias::Right);
        old_items.seek_forward(&Count(old_range.end), Bias::Right);

        let mut spliced_count = 0;
        new_items.extend(
            focus_handles.into_iter().map(|focus_handle| {
                spliced_count += 1;
                ListItem::Unmeasured { focus_handle }
            }),
            (),
        );
        new_items.append(old_items.suffix(), ());
        drop(old_items);
        state.items = new_items;

        if let Some(ListOffset {
            item_ix,
            offset_in_item,
        }) = state.logical_scroll_top.as_mut()
        {
            if old_range.contains(item_ix) {
                *item_ix = old_range.start;
                *offset_in_item = px(0.);
            } else if old_range.end <= *item_ix {
                *item_ix = *item_ix - (old_range.end - old_range.start) + spliced_count;
            }
        }
    }

    /// Set a handler that will be called when the list is scrolled.
    pub fn set_scroll_handler(
        &self,
        handler: impl FnMut(&ListScrollEvent, &mut Window, &mut App) + 'static,
    ) {
        self.0.borrow_mut().scroll_handler = Some(Box::new(handler))
    }

    /// Sets the easing time constant for wheel notches on this list. Precise deltas stay direct.
    pub fn with_wheel_easing(self, time_constant: std::time::Duration) -> Self {
        {
            let mut state = self.0.borrow_mut();
            state.wheel_spring = false;
            state.wheel_time_constant = time_constant.as_secs_f32().max(0.001);
        }
        self
    }

    /// Use a critically damped wheel response. Consecutive notches preserve velocity
    /// instead of immediately changing speed when another event adds distance.
    pub fn with_wheel_spring(self, time_constant: std::time::Duration) -> Self {
        {
            let mut state = self.0.borrow_mut();
            state.wheel_spring = true;
            state.wheel_time_constant = time_constant.as_secs_f32().max(0.001);
        }
        self
    }

    /// Preserve fractional row positions during scrolling rather than snapping each frame.
    pub fn with_subpixel_scroll(self) -> Self {
        self.0.borrow_mut().snap_scroll_to_pixels = false;
        self
    }

    /// Get the current scroll offset, in terms of the list's items.
    pub fn logical_scroll_top(&self) -> ListOffset {
        self.0.borrow().logical_scroll_top()
    }

    /// Whether the reader is at the bottom, including queued upward wheel movement.
    pub fn is_at_bottom(&self, tolerance: Pixels) -> bool {
        let state = self.0.borrow();
        if state.pending_scroll < px(0.) { return false; }
        let Some(bounds) = state.last_layout_bounds else { return state.logical_scroll_top.is_none(); };
        state.measured_scroll_max(bounds.size.height) - state.current_scroll_top_px(bounds.size.height) <= tolerance
    }

    /// Follow the newest item, cancelling any queued wheel animation.
    pub fn scroll_to_bottom(&self) {
        let mut state = self.0.borrow_mut();
        state.logical_scroll_top = None;
        state.pending_scroll = px(0.);
        state.pending_scroll_last_step = None;
        state.wheel_velocity = px(0.);
    }

    /// Scroll the list by the given offset
    pub fn scroll_by(&self, distance: Pixels) {
        if distance == px(0.) {
            return;
        }

        let current_offset = self.logical_scroll_top();
        let state = &mut *self.0.borrow_mut();
        let mut cursor = state.items.cursor::<ListItemSummary>(());
        cursor.seek(&Count(current_offset.item_ix), Bias::Right);

        let start_pixel_offset = cursor.start().height + current_offset.offset_in_item;
        let new_pixel_offset = (start_pixel_offset + distance).max(px(0.));
        if new_pixel_offset > start_pixel_offset {
            cursor.seek_forward(&Height(new_pixel_offset), Bias::Right);
        } else {
            cursor.seek(&Height(new_pixel_offset), Bias::Right);
        }

        state.logical_scroll_top = Some(ListOffset {
            item_ix: cursor.start().count,
            offset_in_item: new_pixel_offset - cursor.start().height,
        });
    }

    /// Scroll the list to the given offset
    pub fn scroll_to(&self, mut scroll_top: ListOffset) {
        let state = &mut *self.0.borrow_mut();
        let item_count = state.items.summary().count;
        if scroll_top.item_ix >= item_count {
            scroll_top.item_ix = item_count;
            scroll_top.offset_in_item = px(0.);
        }

        state.logical_scroll_top = Some(scroll_top);
    }

    /// Scroll the list to the given item, such that the item is fully visible.
    pub fn scroll_to_reveal_item(&self, ix: usize) {
        let state = &mut *self.0.borrow_mut();

        let mut scroll_top = state.logical_scroll_top();
        let height = state
            .last_layout_bounds
            .map_or(px(0.), |bounds| bounds.size.height);
        let padding = state.last_padding.unwrap_or_default();

        if ix <= scroll_top.item_ix {
            scroll_top.item_ix = ix;
            scroll_top.offset_in_item = px(0.);
        } else {
            let mut cursor = state.items.cursor::<ListItemSummary>(());
            cursor.seek(&Count(ix + 1), Bias::Right);
            let bottom = cursor.start().height + padding.top;
            let goal_top = px(0.).max(bottom - height + padding.bottom);

            cursor.seek(&Height(goal_top), Bias::Left);
            let start_ix = cursor.start().count;
            let start_item_top = cursor.start().height;

            if start_ix >= scroll_top.item_ix {
                scroll_top.item_ix = start_ix;
                scroll_top.offset_in_item = goal_top - start_item_top;
            }
        }

        state.logical_scroll_top = Some(scroll_top);
    }

    /// Get the bounds for the given item in window coordinates, if it's
    /// been rendered.
    pub fn bounds_for_item(&self, ix: usize) -> Option<Bounds<Pixels>> {
        let state = &*self.0.borrow();

        let bounds = state.last_layout_bounds.unwrap_or_default();
        let scroll_top = state.logical_scroll_top();
        if ix < scroll_top.item_ix {
            return None;
        }

        let mut cursor = state.items.cursor::<Dimensions<Count, Height>>(());
        cursor.seek(&Count(scroll_top.item_ix), Bias::Right);

        let scroll_top = cursor.start().1.0 + scroll_top.offset_in_item;

        cursor.seek_forward(&Count(ix), Bias::Right);
        if let Some(&ListItem::Measured { size, .. }) = cursor.item() {
            let &Dimensions(Count(count), Height(top), _) = cursor.start();
            if count == ix {
                let top = bounds.top() + top - scroll_top;
                return Some(Bounds::from_corners(
                    point(bounds.left(), top),
                    point(bounds.right(), top + size.height),
                ));
            }
        }
        None
    }

    /// Call this method when the user starts dragging the scrollbar.
    ///
    /// This will prevent the height reported to the scrollbar from changing during the drag
    /// as items in the overdraw get measured, and help offset scroll position changes accordingly.
    pub fn scrollbar_drag_started(&self) {
        let mut state = self.0.borrow_mut();
        state.pending_scroll = px(0.);
        state.pending_scroll_last_step = None;
        state.wheel_velocity = px(0.);
        // JUBBIO PATCH: freeze the ESTIMATED content height, matching the thumb's estimated-space
        // visual (see `max_offset_for_scrollbar`), so the thumb size/position stays put during the
        // drag even as rows get measured.
        state.scrollbar_drag_start_height = Some(state.estimated_content_height());
    }

    /// Called when the user stops dragging the scrollbar.
    ///
    /// See `scrollbar_drag_started`.
    pub fn scrollbar_drag_ended(&self) {
        self.0.borrow_mut().scrollbar_drag_start_height.take();
    }

    /// Set the offset from the scrollbar
    pub fn set_offset_from_scrollbar(&self, point: Point<Pixels>) {
        self.0.borrow_mut().set_offset_from_scrollbar(point);
    }

    /// Returns the maximum scroll offset for the scrollbar thumb.
    ///
    /// JUBBIO PATCH: use the ESTIMATED full content height (all items, unmeasured ones priced at
    /// the average measured row) rather than the measured-tail height. `list()` only measures the
    /// viewport + overdraw, so `summary().height` grows every frame as the user scrolls into fresh
    /// territory; sizing the thumb off that made the thumb SHRINK/JUMP while scrolling. The
    /// estimate is stable across frames, so the thumb keeps a constant size proportional to the
    /// whole content -- while the scroll BEHAVIOUR stays in measured space (see
    /// `current_scroll_top_px`). During a scrollbar drag the height is frozen (see
    /// `scrollbar_drag_started`) so the thumb does not move out from under the cursor.
    pub fn max_offset_for_scrollbar(&self) -> Size<Pixels> {
        let state = self.0.borrow();
        let bounds = state.last_layout_bounds.unwrap_or_default();

        let height = state
            .scrollbar_drag_start_height
            .unwrap_or_else(|| state.estimated_content_height());

        Size::new(Pixels::ZERO, Pixels::ZERO.max(height - bounds.size.height))
    }

    /// Returns the current scroll offset adjusted for the scrollbar, in the SAME estimated space as
    /// `max_offset_for_scrollbar`, so thumb position and size share one stable scale.
    ///
    /// JUBBIO PATCH: the offset above the viewport is the measured height of the items above the
    /// current top PLUS the average measured row for each unmeasured item above it. Using the raw
    /// measured prefix (which omits unmeasured rows) against an estimated max would misplace the
    /// thumb; estimating both keeps the thumb proportional and steady.
    pub fn scroll_px_offset_for_scrollbar(&self) -> Point<Pixels> {
        let state = &self.0.borrow();
        let logical_scroll_top = state.logical_scroll_top();

        let mut cursor = state.items.cursor::<ListItemSummary>(());
        let summary: ListItemSummary =
            cursor.summary(&Count(logical_scroll_top.item_ix), Bias::Right);
        // Estimated height of everything above the current top: measured prefix + avg * the
        // unmeasured rows in that prefix.
        let avg = state.average_item_height();
        let estimated_above =
            summary.height + avg * (summary.unrendered_count as f32) + logical_scroll_top.offset_in_item;

        let content_height = state.estimated_content_height();
        let drag_offset =
            // if dragging the scrollbar, we want to offset the point if the height changed
            content_height - state.scrollbar_drag_start_height.unwrap_or(content_height);
        let offset = estimated_above - drag_offset;

        Point::new(px(0.), -offset)
    }

    /// Return the bounds of the viewport in pixels.
    pub fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.0.borrow().last_layout_bounds.unwrap_or_default()
    }
}

impl StateInner {
    fn visible_range(&self, height: Pixels, scroll_top: &ListOffset) -> Range<usize> {
        let mut cursor = self.items.cursor::<ListItemSummary>(());
        cursor.seek(&Count(scroll_top.item_ix), Bias::Right);
        let start_y = cursor.start().height + scroll_top.offset_in_item;
        cursor.seek_forward(&Height(start_y + height), Bias::Left);
        scroll_top.item_ix..cursor.start().count + 1
    }

    fn scroll(
        &mut self,
        height: Pixels,
        delta: Point<Pixels>,
        current_view: EntityId,
        window: &mut Window,
        cx: &mut App,
    ) {
        // Drop scroll events after a reset, since we can't calculate
        // the new logical scroll top without the item heights
        if self.reset {
            return;
        }

        // JUBBIO PATCH: apply the precise (touchpad) delta in MEASURED pixel space (see
        // `current_scroll_top_px`). The resting position is the measured content bottom for a
        // Bottom list; a wheel/touchpad-up event has a negative `delta.y`, so subtracting it moves
        // the position up (toward 0 == top) onto a real measured item.
        if self.scroll_would_stay_at_edge(-delta.y, height) {
            return;
        }
        self.scroll_by_px(-delta.y, height);

        if self.scroll_handler.is_some() {
            let visible_range = self.visible_range(height, &self.logical_scroll_top());
            self.scroll_handler.as_mut().unwrap()(
                &ListScrollEvent {
                    visible_range,
                    count: self.items.summary().count,
                    is_scrolled: self.logical_scroll_top.is_some(),
                },
                window,
                cx,
            );
        }

        cx.notify(current_view);
    }

    // JUBBIO PATCH: set the scroll position to an absolute pixel `scroll_top`, clamped to
    // [0, scroll_max]. Factored out of `scroll` so the wheel handler and the smooth-scroll
    // animation (see `step_scroll_animation`) share one code path -- behaviour is unchanged for
    // existing callers.
    fn set_scroll_top_px(&mut self, scroll_top: Pixels, height: Pixels) {
        // JUBBIO PATCH: clamp in MEASURED space (see `current_scroll_top_px`). The position is
        // located by `find(Height(..))` in the measured tree below, so it must never exceed the
        // measured content height; the estimated `scroll_max_px` would push it past the end and
        // produce an invalid logical offset that pins the view at the bottom.
        let scroll_max = self.measured_scroll_max(height);
        let new_scroll_top = scroll_top.max(px(0.)).min(scroll_max);

        if self.alignment == ListAlignment::Bottom && new_scroll_top == scroll_max {
            self.logical_scroll_top = None;
        } else {
            let (start, ..) =
                self.items
                    .find::<ListItemSummary, _>((), &Height(new_scroll_top), Bias::Right);
            let item_ix = start.count;
            let offset_in_item = new_scroll_top - start.height;
            self.logical_scroll_top = Some(ListOffset {
                item_ix,
                offset_in_item,
            });
        }
    }

    // JUBBIO PATCH: move the scroll position by `distance` pixels RELATIVE to the current
    // `logical_scroll_top` item (negative = up). Anchored to the item, like the public `scroll_by`:
    // the start offset is read from the current item's measured position, the distance applied, and
    // the result re-seeked -- so if earlier items got measured since the last frame (growing the
    // content above), the anchor item is unchanged and the view does NOT jump. Clamps to the
    // measured range; snaps a Bottom list to the bottom when it reaches the end (logical = None).
    fn scroll_by_px(&mut self, distance: Pixels, height: Pixels) {
        if distance == px(0.) { return; }
        let scroll_max = self.measured_scroll_max(height);
        let current = self.current_scroll_top_px(height);
        let target = (current + distance).max(px(0.)).min(scroll_max);
        if (current <= px(0.) && distance < px(0.)) || (current >= scroll_max && distance > px(0.)) { return; }
        if target == px(0.) || target == scroll_max {
            self.set_scroll_top_px(target, height);
            return;
        }
        // Keep arithmetic local to the anchor row. Converting to/from a large f32 prefix on
        // every easing frame loses subpixel precision and can shift the resting position when
        // newly measured rows change that prefix.
        let anchor = self.logical_scroll_top.unwrap_or_else(|| {
            let (start, ..) = self.items.find::<ListItemSummary, _>((), &Height(current), Bias::Right);
            ListOffset { item_ix: start.count, offset_in_item: current - start.height }
        });
        let mut cursor = self.items.cursor::<Count>(());
        cursor.seek(&Count(anchor.item_ix), Bias::Right);
        let mut offset = anchor.offset_in_item + distance;
        while offset < px(0.) {
            cursor.prev();
            let Some(item) = cursor.item() else {
                self.logical_scroll_top = Some(ListOffset { item_ix: 0, offset_in_item: px(0.) });
                return;
            };
            offset += item.size().map_or(px(0.), |size| size.height);
        }
        while let Some(item) = cursor.item() {
            let item_height = item.size().map_or(px(0.), |size| size.height);
            if offset < item_height { break; }
            offset -= item_height;
            cursor.next();
        }
        self.logical_scroll_top = Some(ListOffset { item_ix: cursor.start().0, offset_in_item: offset });
    }

    fn scroll_would_stay_at_edge(&self, distance: Pixels, height: Pixels) -> bool {
        // Lists with scroll listeners may use an edge gesture for pagination. An unmeasured tail
        // may also extend the current scroll range on the next layout.
        if self.alignment != ListAlignment::Top || self.scroll_handler.is_some() {
            return false;
        }
        if distance == px(0.) {
            return true;
        }
        let current = self.current_scroll_top_px(height);
        if distance < px(0.) {
            return current <= px(0.);
        }
        if current < self.measured_scroll_max(height) {
            return false;
        }
        let unmeasured = self.items.summary().unrendered_count;
        if unmeasured == 0 {
            return true;
        }
        // A scrollbar drag can reach the bottom without measuring all preceding rows.
        let mut cursor = self.items.cursor::<ListItemSummary>(());
        let preceding: ListItemSummary = cursor.summary(&Count(self.logical_scroll_top().item_ix), Bias::Right);
        preceding.unrendered_count == unmeasured
    }

    // Advance the wheel animation using the remaining distance relative to the anchor row.
    // Absolute targets would drift on bottom-aligned lists as preceding rows are measured.
    fn step_scroll_animation(&mut self, height: Pixels) -> bool {
        let threshold = if self.snap_scroll_to_pixels { px(0.5) } else { SCROLL_EPSILON };
        if self.pending_scroll.abs() < threshold {
            // Finish the remaining distance rather than discarding it at a fractional pixel.
            self.scroll_by_px(self.pending_scroll, height);
            self.clear_pending_wheel_scroll();
            return false;
        }
        if self.scroll_would_stay_at_edge(self.pending_scroll, height) {
            self.clear_pending_wheel_scroll();
            return false;
        }
        let now = std::time::Instant::now();
        let elapsed = self
            .pending_scroll_last_step
            .map(|t| now.duration_since(t).as_secs_f32())
            .unwrap_or(0.0);
        self.pending_scroll_last_step = Some(now);
        // A delayed paint must not consume nearly the whole wheel movement in one frame.
        // Keep the remaining distance queued and ease it over subsequent frames.
        let elapsed = elapsed.min(1.0 / 30.0);
        let step = if self.wheel_spring {
            let (remaining, velocity) = spring_scroll_step(self.pending_scroll, self.wheel_velocity, elapsed, self.wheel_time_constant);
            self.wheel_velocity = velocity;
            self.pending_scroll - remaining
        } else {
            let share = 1.0 - (-elapsed / self.wheel_time_constant).exp();
            self.pending_scroll * share
        };
        self.scroll_by_px(step, height);
        self.pending_scroll -= step;
        true
    }

    fn clear_pending_wheel_scroll(&mut self) {
        self.pending_scroll = px(0.);
        self.pending_scroll_last_step = None;
        self.wheel_velocity = px(0.);
    }

    // JUBBIO PATCH: queue a wheel notch for the eased animation. Adds to the remaining distance so
    // repeated notches accumulate. A direction change discards the previous animation's tail.
    fn push_scroll(&mut self, delta: Pixels) {
        if (self.pending_scroll > px(0.) && delta < px(0.)) || (self.pending_scroll < px(0.) && delta > px(0.)) {
            self.pending_scroll = px(0.);
            self.pending_scroll_last_step = None;
            self.wheel_velocity = px(0.);
        }
        if self.pending_scroll_last_step.is_none() {
            self.pending_scroll_last_step = Some(std::time::Instant::now());
        }
        self.pending_scroll += delta;
    }

    fn logical_scroll_top(&self) -> ListOffset {
        self.logical_scroll_top
            .unwrap_or_else(|| match self.alignment {
                ListAlignment::Top => ListOffset {
                    item_ix: 0,
                    offset_in_item: px(0.),
                },
                ListAlignment::Bottom => ListOffset {
                    item_ix: self.items.summary().count,
                    offset_in_item: px(0.),
                },
            })
    }

    fn scroll_top(&self, logical_scroll_top: &ListOffset) -> Pixels {
        let (start, ..) = self.items.find::<ListItemSummary, _>(
            (),
            &Count(logical_scroll_top.item_ix),
            Bias::Right,
        );
        start.height + logical_scroll_top.offset_in_item
    }

    // JUBBIO PATCH: the current scroll position and its max, BOTH in MEASURED-tree pixel space.
    //
    // This is the real fix for the chat (Bottom-aligned) list not scrolling. The scroll position
    // (`logical_scroll_top`) can only address items that have actually been MEASURED -- an
    // `Unmeasured` item has height 0 in the SumTree, and `set_scroll_top_px` locates a target by
    // `find(Height(..))` in that same measured tree. The chat-48/chat-49 patches drove the scroll
    // in ESTIMATED space (`scroll_max_px`, which inflates unmeasured items to the average height):
    // for the chat list `scroll_max` was 1242 but the measured content was only 662. A wheel notch
    // pushed a target of ~1232; `set_scroll_top_px(1232)` could not be represented as a valid
    // logical offset in a 662px tree, so the view stayed pinned at the bottom and nothing moved.
    //
    // Scrolling a Bottom list UP never needs the estimate: at rest the position IS the full
    // measured content height (the bottom), and subtracting a small delta lands on a real measured
    // item just above. As that scroll reveals earlier items they get measured during layout, so the
    // measured content height grows and the scroll can keep travelling up -- one consistent space.
    fn measured_content_px(&self) -> Pixels {
        self.items.summary().height
    }

    // JUBBIO PATCH: average height of the MEASURED rows, used to price unmeasured rows for the
    // scrollbar thumb's ESTIMATED content height (see `max_offset_for_scrollbar`). 0 when nothing
    // is measured yet.
    fn average_item_height(&self) -> Pixels {
        let summary = self.items.summary();
        if summary.rendered_count == 0 {
            px(0.)
        } else {
            summary.height / (summary.rendered_count as f32)
        }
    }

    // JUBBIO PATCH: estimated full content height = measured rows + average row * unmeasured rows.
    // Stable across frames (unlike the measured-only tail), so the scrollbar thumb keeps a constant
    // size proportional to the whole list. Scroll BEHAVIOUR does not use this -- only the scrollbar
    // visual (`max_offset_for_scrollbar` / `scroll_px_offset_for_scrollbar`).
    fn estimated_content_height(&self) -> Pixels {
        let summary = self.items.summary();
        if summary.unrendered_count == 0 || summary.rendered_count == 0 {
            return summary.height;
        }
        summary.height + self.average_item_height() * (summary.unrendered_count as f32)
    }

    // Max scroll position in measured space: how far the content can move before its top reaches
    // the top of the viewport. 0 when the measured content already fits.
    fn measured_scroll_max(&self, height: Pixels) -> Pixels {
        let padding = self.last_padding.unwrap_or_default();
        (self.measured_content_px() + padding.top + padding.bottom - height).max(px(0.))
    }

    fn current_scroll_top_px(&self, height: Pixels) -> Pixels {
        let scroll_max = self.measured_scroll_max(height);
        match self.logical_scroll_top {
            None => match self.alignment {
                // A Bottom list at rest sits at the bottom: the full measured content scrolled past.
                ListAlignment::Bottom => scroll_max,
                ListAlignment::Top => px(0.),
            },
            // Once scrolled, the measured prefix up to `item_ix` is the true position.
            Some(offset) => self.scroll_top(&offset).clamp(px(0.), scroll_max),
        }
    }

    fn layout_all_items(
        &mut self,
        available_width: Pixels,
        render_item: &mut RenderItemFn,
        window: &mut Window,
        cx: &mut App,
    ) {
        match &mut self.measuring_behavior {
            ListMeasuringBehavior::Visible => {
                return;
            }
            ListMeasuringBehavior::Measure(has_measured) => {
                if *has_measured {
                    return;
                }
                *has_measured = true;
            }
        }

        let mut cursor = self.items.cursor::<Count>(());
        let available_item_space = size(
            AvailableSpace::Definite(available_width),
            AvailableSpace::MinContent,
        );

        let mut measured_items = Vec::default();

        for (ix, item) in cursor.enumerate() {
            let size = item.size().unwrap_or_else(|| {
                let mut element = render_item(ix, window, cx);
                element.layout_as_root(available_item_space, window, cx)
            });

            measured_items.push(ListItem::Measured {
                size,
                focus_handle: item.focus_handle(),
            });
        }

        self.items = SumTree::from_iter(measured_items, ());
    }

    fn layout_items(
        &mut self,
        available_width: Option<Pixels>,
        available_height: Pixels,
        padding: &Edges<Pixels>,
        render_item: &mut RenderItemFn,
        window: &mut Window,
        cx: &mut App,
    ) -> LayoutItemsResponse {
        let old_items = self.items.clone();
        let mut measured_items = VecDeque::new();
        let mut item_layouts = VecDeque::new();
        let mut rendered_height = padding.top;
        let mut max_item_width = px(0.);
        let mut scroll_top = self.logical_scroll_top();
        let mut rendered_focused_item = false;

        let available_item_space = size(
            available_width.map_or(AvailableSpace::MinContent, |width| {
                AvailableSpace::Definite(width)
            }),
            AvailableSpace::MinContent,
        );

        let mut cursor = old_items.cursor::<Count>(());

        // Render items after the scroll top, including those in the trailing overdraw.
        //
        // JUBBIO PATCH: measure at least one viewport of TRAILING items (symmetric to the leading
        // buffer below). The scroll position can only address measured items, so with a 0-overdraw
        // list scrolling DOWN could only reach the measured viewport edge -- the wheel target
        // clamped one item at a time, giving the jerky "one row per notch" feel. A viewport-sized
        // trailing buffer (measured, not painted) gives each notch pixel-smooth room to travel.
        let trailing_overdraw = self.overdraw.max(available_height);
        cursor.seek(&Count(scroll_top.item_ix), Bias::Right);
        for (ix, item) in cursor.by_ref().enumerate() {
            let visible_height = rendered_height - scroll_top.offset_in_item;
            if visible_height >= available_height + trailing_overdraw {
                break;
            }

            // Use the previously cached height and focus handle if available
            let mut size = item.size();

            // If we're within the visible area or the height wasn't cached, render and measure the item's element
            if visible_height < available_height || size.is_none() {
                let item_index = scroll_top.item_ix + ix;
                let mut element = render_item(item_index, window, cx);
                let element_size = element.layout_as_root(available_item_space, window, cx);
                size = Some(element_size);
                if visible_height < available_height {
                    item_layouts.push_back(ItemLayout {
                        index: item_index,
                        element,
                        size: element_size,
                    });
                    if item.contains_focused(window, cx) {
                        rendered_focused_item = true;
                    }
                }
            }

            let size = size.unwrap();
            rendered_height += size.height;
            max_item_width = max_item_width.max(size.width);
            measured_items.push_back(ListItem::Measured {
                size,
                focus_handle: item.focus_handle(),
            });
        }
        rendered_height += padding.bottom;

        // Prepare to start walking upward from the item at the scroll top.
        cursor.seek(&Count(scroll_top.item_ix), Bias::Right);

        // If the rendered items do not fill the visible region, then adjust
        // the scroll top upward.
        if rendered_height - scroll_top.offset_in_item < available_height {
            while rendered_height < available_height {
                cursor.prev();
                if let Some(item) = cursor.item() {
                    let item_index = cursor.start().0;
                    let mut element = render_item(item_index, window, cx);
                    let element_size = element.layout_as_root(available_item_space, window, cx);
                    let focus_handle = item.focus_handle();
                    rendered_height += element_size.height;
                    measured_items.push_front(ListItem::Measured {
                        size: element_size,
                        focus_handle,
                    });
                    item_layouts.push_front(ItemLayout {
                        index: item_index,
                        element,
                        size: element_size,
                    });
                    if item.contains_focused(window, cx) {
                        rendered_focused_item = true;
                    }
                } else {
                    break;
                }
            }

            scroll_top = ListOffset {
                item_ix: cursor.start().0,
                offset_in_item: rendered_height - available_height,
            };

            match self.alignment {
                ListAlignment::Top => {
                    scroll_top.offset_in_item = scroll_top.offset_in_item.max(px(0.));
                    self.logical_scroll_top = Some(scroll_top);
                }
                ListAlignment::Bottom => {
                    scroll_top = ListOffset {
                        item_ix: cursor.start().0,
                        offset_in_item: rendered_height - available_height,
                    };
                    self.logical_scroll_top = None;
                }
            };
        }

        // Measure items in the leading overdraw.
        //
        // JUBBIO PATCH: ensure at least one viewport of EARLIER items is measured. The scroll
        // position (`logical_scroll_top`) can only address measured items, so a Bottom list whose
        // only measured region is the visible tail (measured content ~= viewport) has a scroll
        // range of ~0 and cannot scroll up -- the wheel target clamps to the measured bottom and
        // the view never moves. Pre-measuring a viewport-sized leading buffer gives every wheel
        // notch real room; as the user keeps scrolling, each frame's buffer measures the next
        // screen up, so the reachable range grows smoothly. Bounded to one extra screen, so a long
        // channel still measures only a constant number of off-screen items per frame.
        let leading_overdraw_target = self.overdraw.max(available_height);
        let mut leading_overdraw = scroll_top.offset_in_item;
        while leading_overdraw < leading_overdraw_target {
            cursor.prev();
            if let Some(item) = cursor.item() {
                let size = if let ListItem::Measured { size, .. } = item {
                    *size
                } else {
                    let mut element = render_item(cursor.start().0, window, cx);
                    element.layout_as_root(available_item_space, window, cx)
                };

                leading_overdraw += size.height;
                measured_items.push_front(ListItem::Measured {
                    size,
                    focus_handle: item.focus_handle(),
                });
            } else {
                break;
            }
        }

        let measured_range = cursor.start().0..(cursor.start().0 + measured_items.len());
        let mut cursor = old_items.cursor::<Count>(());
        let mut new_items = cursor.slice(&Count(measured_range.start), Bias::Right);
        new_items.extend(measured_items, ());
        cursor.seek(&Count(measured_range.end), Bias::Right);
        new_items.append(cursor.suffix(), ());
        self.items = new_items;

        // If none of the visible items are focused, check if an off-screen item is focused
        // and include it to be rendered after the visible items so keyboard interaction continues
        // to work for it.
        if !rendered_focused_item {
            let mut cursor = self
                .items
                .filter::<_, Count>((), |summary| summary.has_focus_handles);
            cursor.next();
            while let Some(item) = cursor.item() {
                if item.contains_focused(window, cx) {
                    let item_index = cursor.start().0;
                    let mut element = render_item(cursor.start().0, window, cx);
                    let size = element.layout_as_root(available_item_space, window, cx);
                    item_layouts.push_back(ItemLayout {
                        index: item_index,
                        element,
                        size,
                    });
                    break;
                }
                cursor.next();
            }
        }

        LayoutItemsResponse {
            max_item_width,
            scroll_top,
            item_layouts,
        }
    }

    fn prepaint_items(
        &mut self,
        bounds: Bounds<Pixels>,
        padding: Edges<Pixels>,
        autoscroll: bool,
        render_item: &mut RenderItemFn,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<LayoutItemsResponse, ListOffset> {
        window.transact(|window| {
            match self.measuring_behavior {
                ListMeasuringBehavior::Measure(has_measured) if !has_measured => {
                    self.layout_all_items(bounds.size.width, render_item, window, cx);
                }
                _ => {}
            }

            let mut layout_response = self.layout_items(
                Some(bounds.size.width),
                bounds.size.height,
                &padding,
                render_item,
                window,
                cx,
            );

            // Avoid honoring autoscroll requests from elements other than our children.
            window.take_autoscroll();

            // Only paint the visible items, if there is actually any space for them (taking padding into account)
            if bounds.size.height > padding.top + padding.bottom {
                let mut item_origin = bounds.origin + Point::new(px(0.), padding.top);
                item_origin.y -= layout_response.scroll_top.offset_in_item;
                // Snap each painted row independently. If the anchor alone is rounded, a
                // fractional-height row can change pixel phase as it becomes the new anchor.
                // Advance the unrounded origin so snapping never accumulates across rows.
                let scale = window.scale_factor();
                for item in &mut layout_response.item_layouts {
                    let y = if self.snap_scroll_to_pixels || cfg!(target_os = "windows") {
                        snap_to_device_pixel(item_origin.y, scale)
                    } else {
                        item_origin.y
                    };
                    let paint_origin = Point::new(item_origin.x, y);
                    window.with_content_mask(Some(ContentMask { bounds }), |window| {
                        item.element.prepaint_at(paint_origin, window, cx);
                    });

                    if let Some(autoscroll_bounds) = window.take_autoscroll()
                        && autoscroll
                    {
                        if autoscroll_bounds.top() < bounds.top() {
                            return Err(ListOffset {
                                item_ix: item.index,
                                offset_in_item: autoscroll_bounds.top() - paint_origin.y,
                            });
                        } else if autoscroll_bounds.bottom() > bounds.bottom() {
                            let mut cursor = self.items.cursor::<Count>(());
                            cursor.seek(&Count(item.index), Bias::Right);
                            let mut height = bounds.size.height - padding.top - padding.bottom;

                            // Account for the height of the element down until the autoscroll bottom.
                            height -= autoscroll_bounds.bottom() - paint_origin.y;

                            // Keep decreasing the scroll top until we fill all the available space.
                            while height > Pixels::ZERO {
                                cursor.prev();
                                let Some(item) = cursor.item() else { break };

                                let size = item.size().unwrap_or_else(|| {
                                    let mut item = render_item(cursor.start().0, window, cx);
                                    let item_available_size =
                                        size(bounds.size.width.into(), AvailableSpace::MinContent);
                                    item.layout_as_root(item_available_size, window, cx)
                                });
                                height -= size.height;
                            }

                            return Err(ListOffset {
                                item_ix: cursor.start().0,
                                offset_in_item: if height < Pixels::ZERO {
                                    -height
                                } else {
                                    Pixels::ZERO
                                },
                            });
                        }
                    }

                    item_origin.y += item.size.height;
                }
            } else {
                layout_response.item_layouts.clear();
            }

            Ok(layout_response)
        })
    }

    // Scrollbar support

    fn set_offset_from_scrollbar(&mut self, point: Point<Pixels>) {
        let Some(bounds) = self.last_layout_bounds else {
            return;
        };
        let height = bounds.size.height;

        let padding = self.last_padding.unwrap_or_default();
        let content_height = self.items.summary().height;
        let measured_scroll_max = (content_height + padding.top + padding.bottom - height).max(px(0.));
        // JUBBIO PATCH: the scrollbar thumb now reports position in ESTIMATED space (see
        // `max_offset_for_scrollbar`), so the incoming drag position `point.y` is estimated too.
        // Map it proportionally onto the MEASURED range that `find(Height)` below can actually
        // address: the same fraction of travel, so the thumb stays under the cursor and the view
        // lands at the matching fraction of currently-measured content (refined as the drag reveals
        // more rows). During a drag the frozen start height keeps the estimate stable.
        let estimated_content =
            self.scrollbar_drag_start_height.unwrap_or_else(|| self.estimated_content_height());
        let estimated_scroll_max = (estimated_content + padding.top + padding.bottom - height).max(px(0.));
        // `point.y` is the estimated top the drawer mapped the thumb to (negative = scrolled down);
        // take it as a fraction of the (frozen) estimated travel, then apply that fraction to the
        // measured travel that `find(Height)` can address.
        let estimated_top = point.y.abs().max(px(0.)).min(estimated_scroll_max);
        let fraction = if estimated_scroll_max > px(0.) {
            f32::from(estimated_top) / f32::from(estimated_scroll_max)
        } else {
            0.0
        };
        let new_scroll_top = (measured_scroll_max * fraction).max(px(0.)).min(measured_scroll_max);
        let scroll_max = measured_scroll_max;

        if self.alignment == ListAlignment::Bottom && new_scroll_top == scroll_max {
            self.logical_scroll_top = None;
        } else {
            let (start, _, _) =
                self.items
                    .find::<ListItemSummary, _>((), &Height(new_scroll_top), Bias::Right);

            let item_ix = start.count;
            let offset_in_item = new_scroll_top - start.height;
            self.logical_scroll_top = Some(ListOffset {
                item_ix,
                offset_in_item,
            });
        }
    }
}

impl std::fmt::Debug for ListItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unmeasured { .. } => write!(f, "Unrendered"),
            Self::Measured { size, .. } => f.debug_struct("Rendered").field("size", size).finish(),
        }
    }
}

/// An offset into the list's items, in terms of the item index and the number
/// of pixels off the top left of the item.
#[derive(Debug, Clone, Copy, Default)]
pub struct ListOffset {
    /// The index of an item in the list
    pub item_ix: usize,
    /// The number of pixels to offset from the item index.
    pub offset_in_item: Pixels,
}

impl Element for List {
    type RequestLayoutState = ();
    type PrepaintState = ListPrepaintState;

    fn id(&self) -> Option<crate::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (crate::LayoutId, Self::RequestLayoutState) {
        let layout_id = match self.sizing_behavior {
            ListSizingBehavior::Infer => {
                let mut style = Style::default();
                style.overflow.y = Overflow::Scroll;
                style.refine(&self.style);
                window.with_text_style(style.text_style().cloned(), |window| {
                    let state = &mut *self.state.0.borrow_mut();

                    let available_height = if let Some(last_bounds) = state.last_layout_bounds {
                        last_bounds.size.height
                    } else {
                        // If we don't have the last layout bounds (first render),
                        // we might just use the overdraw value as the available height to layout enough items.
                        state.overdraw
                    };
                    let padding = style.padding.to_pixels(
                        state.last_layout_bounds.unwrap_or_default().size.into(),
                        window.rem_size(),
                    );

                    let layout_response = state.layout_items(
                        None,
                        available_height,
                        &padding,
                        &mut self.render_item,
                        window,
                        cx,
                    );
                    let max_element_width = layout_response.max_item_width;

                    let summary = state.items.summary();
                    let total_height = summary.height;

                    window.request_measured_layout(
                        style,
                        move |known_dimensions, available_space, _window, _cx| {
                            let width =
                                known_dimensions
                                    .width
                                    .unwrap_or(match available_space.width {
                                        AvailableSpace::Definite(x) => x,
                                        AvailableSpace::MinContent | AvailableSpace::MaxContent => {
                                            max_element_width
                                        }
                                    });
                            let height = match available_space.height {
                                AvailableSpace::Definite(height) => total_height.min(height),
                                AvailableSpace::MinContent | AvailableSpace::MaxContent => {
                                    total_height
                                }
                            };
                            size(width, height)
                        },
                    )
                })
            }
            ListSizingBehavior::Auto => {
                let mut style = Style::default();
                style.refine(&self.style);
                window.with_text_style(style.text_style().cloned(), |window| {
                    window.request_layout(style, None, cx)
                })
            }
        };
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> ListPrepaintState {
        let state = &mut *self.state.0.borrow_mut();
        state.reset = false;

        // JUBBIO PATCH: advance the smooth wheel-scroll animation one frame before laying out, so
        // this frame renders the eased position. Request another frame while it is still running.
        let delta = window.middle_scroll_delta(Rc::as_ptr(&self.state.0) as usize);
        let mut scrolling = state.pending_scroll != px(0.);
        if delta != px(0.) {
            state.clear_pending_wheel_scroll();
            let height = bounds.size.height;
            let top = state.current_scroll_top_px(height);
            scrolling = (delta < px(0.) && top > px(0.))
                || (delta > px(0.) && top < state.measured_scroll_max(height));
            if scrolling {
                state.scroll_by_px(delta, height);
                window.request_animation_frame();
            }
        } else if state.step_scroll_animation(bounds.size.height) {
            window.request_animation_frame();
        }

        let mut style = Style::default();
        style.refine(&self.style);

        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);

        // If the width of the list has changed, invalidate all cached item heights
        if state
            .last_layout_bounds
            .is_none_or(|last_bounds| last_bounds.size.width != bounds.size.width)
        {
            let new_items = SumTree::from_iter(
                state.items.iter().map(|item| ListItem::Unmeasured {
                    focus_handle: item.focus_handle(),
                }),
                (),
            );

            state.items = new_items;
        }

        let padding = style
            .padding
            .to_pixels(bounds.size.into(), window.rem_size());
        let layout =
            match state.prepaint_items(bounds, padding, true, &mut self.render_item, window, cx) {
                Ok(layout) => layout,
                Err(autoscroll_request) => {
                    state.logical_scroll_top = Some(autoscroll_request);
                    state
                        .prepaint_items(bounds, padding, false, &mut self.render_item, window, cx)
                        .unwrap()
                }
            };

        state.last_layout_bounds = Some(bounds);
        state.last_padding = Some(padding);
        if scrolling && state.scroll_handler.is_some() {
            let event = ListScrollEvent {
                visible_range: state.visible_range(bounds.size.height, &layout.scroll_top),
                count: state.items.summary().count,
                is_scrolled: state.logical_scroll_top.is_some(),
            };
            if let Some(handler) = state.scroll_handler.as_mut() {
                handler(&event, window, cx);
            }
        }
        ListPrepaintState { hitbox, layout }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<crate::Pixels>,
        _: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let current_view = window.current_view();
        if self.state.0.borrow().measured_scroll_max(bounds.size.height) > px(0.) {
            window.track_middle_scroll(Rc::as_ptr(&self.state.0) as usize, prepaint.hitbox.id);
        }
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for item in &mut prepaint.layout.item_layouts {
                item.element.paint(window, cx);
            }
        });

        let list_state = self.state.clone();
        let height = bounds.size.height;
        let hitbox_id = prepaint.hitbox.id;
        let line_height = window.line_height();
        window.on_mouse_event(move |event: &ScrollWheelEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && hitbox_id.should_handle_scroll(window) {
                // JUBBIO PATCH: wheel notches ease (item-anchored, see `step_scroll_animation`);
                // precise (touchpad) deltas apply directly. Both go through the measured-space,
                // item-anchored path so scrolling up a Bottom list does not jump as earlier items
                // get measured.
                if !event.delta.precise() {
                    let pixel_delta = event.delta.pixel_delta(line_height);
                    if pixel_delta.y != px(0.) {
                        let mut state = list_state.0.borrow_mut();
                        if state.reset {
                            return;
                        }
                        if state.scroll_would_stay_at_edge(-pixel_delta.y, height) {
                            state.clear_pending_wheel_scroll();
                            return;
                        }
                        // A wheel-up event has a positive `pixel_delta.y`; scrolling UP means
                        // DECREASING scroll_top, so queue `-pixel_delta.y` pixels of travel.
                        state.push_scroll(-pixel_delta.y);
                        drop(state);
                        // Re-render: prepaint's step_scroll_animation then drives the easing and
                        // requests further animation frames (request_animation_frame is only valid
                        // during prepaint/paint, not here in the event handler).
                        cx.notify(current_view);
                    }
                } else {
                    // Precise (touchpad) scroll: cancel any pending eased notch and apply now.
                    let mut state = list_state.0.borrow_mut();
                    state.clear_pending_wheel_scroll();
                    let pixel_delta = event.delta.pixel_delta(line_height);
                    state.scroll(
                        height,
                        pixel_delta,
                        current_view,
                        window,
                        cx,
                    )
                }
            }
        });
    }
}

impl IntoElement for List {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Styled for List {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl sum_tree::Item for ListItem {
    type Summary = ListItemSummary;

    fn summary(&self, _: ()) -> Self::Summary {
        match self {
            ListItem::Unmeasured { focus_handle } => ListItemSummary {
                count: 1,
                rendered_count: 0,
                unrendered_count: 1,
                height: px(0.),
                has_focus_handles: focus_handle.is_some(),
            },
            ListItem::Measured {
                size, focus_handle, ..
            } => ListItemSummary {
                count: 1,
                rendered_count: 1,
                unrendered_count: 0,
                height: size.height,
                has_focus_handles: focus_handle.is_some(),
            },
        }
    }
}

impl sum_tree::ContextLessSummary for ListItemSummary {
    fn zero() -> Self {
        Default::default()
    }

    fn add_summary(&mut self, summary: &Self) {
        self.count += summary.count;
        self.rendered_count += summary.rendered_count;
        self.unrendered_count += summary.unrendered_count;
        self.height += summary.height;
        self.has_focus_handles |= summary.has_focus_handles;
    }
}

impl<'a> sum_tree::Dimension<'a, ListItemSummary> for Count {
    fn zero(_cx: ()) -> Self {
        Default::default()
    }

    fn add_summary(&mut self, summary: &'a ListItemSummary, _: ()) {
        self.0 += summary.count;
    }
}

impl<'a> sum_tree::Dimension<'a, ListItemSummary> for Height {
    fn zero(_cx: ()) -> Self {
        Default::default()
    }

    fn add_summary(&mut self, summary: &'a ListItemSummary, _: ()) {
        self.0 += summary.height;
    }
}

impl sum_tree::SeekTarget<'_, ListItemSummary, ListItemSummary> for Count {
    fn cmp(&self, other: &ListItemSummary, _: ()) -> std::cmp::Ordering {
        self.0.partial_cmp(&other.count).unwrap()
    }
}

impl sum_tree::SeekTarget<'_, ListItemSummary, ListItemSummary> for Height {
    fn cmp(&self, other: &ListItemSummary, _: ()) -> std::cmp::Ordering {
        self.0.partial_cmp(&other.height).unwrap()
    }
}

#[cfg(test)]
mod test {

    use gpui::{ScrollDelta, ScrollWheelEvent};

    use crate::{self as gpui, TestAppContext};

    #[test]
    fn spring_scroll_is_consistent_across_frame_rates() {
        let expected = super::spring_scroll_step(gpui::px(120.0), gpui::px(0.0), 0.2, 0.04);
        for frames in [6, 12, 24, 48] {
            let (mut remaining, mut velocity) = (gpui::px(120.0), gpui::px(0.0));
            for _ in 0..frames {
                let previous = remaining;
                (remaining, velocity) = super::spring_scroll_step(remaining, velocity, 0.2 / frames as f32, 0.04);
                assert!(remaining >= gpui::px(0.0) && remaining <= previous, "wheel motion must not reverse or overshoot");
            }
            assert!((remaining - expected.0).abs() < gpui::px(0.001));
            assert!((velocity - expected.1).abs() < gpui::px(0.01));
        }
    }

    #[test]
    fn spring_scroll_preserves_velocity_until_direction_changes_or_drag_starts() {
        let list = gpui::ListState::new(0, gpui::ListAlignment::Top, gpui::px(0.0))
            .with_wheel_spring(std::time::Duration::from_millis(40)).with_subpixel_scroll();
        {
            let mut state = list.0.borrow_mut();
            state.push_scroll(gpui::px(70.0));
            state.wheel_velocity = gpui::px(200.0);
            state.push_scroll(gpui::px(20.0));
            assert_eq!(state.wheel_velocity, gpui::px(200.0));
            state.push_scroll(gpui::px(-30.0));
            assert_eq!(state.wheel_velocity, gpui::px(0.0));
            assert_eq!(state.pending_scroll, gpui::px(-30.0));
            state.wheel_velocity = gpui::px(-200.0);
        }
        list.scrollbar_drag_started();
        assert_eq!(list.0.borrow().wheel_velocity, gpui::px(0.0));
        let unchanged = gpui::ListState::new(0, gpui::ListAlignment::Bottom, gpui::px(0.0));
        assert!(unchanged.0.borrow().wheel_spring);
        assert!(!unchanged.0.borrow().snap_scroll_to_pixels);
    }

    #[test]
    fn a_late_frame_keeps_the_rest_of_the_wheel_notch_queued() {
        let list = gpui::ListState::new(0, gpui::ListAlignment::Bottom, gpui::px(0.0));
        let mut state = list.0.borrow_mut();
        let notch = gpui::px(72.0);
        for direction in [-1.0, 1.0] {
            state.push_scroll(notch * direction);
            state.pending_scroll_last_step = Some(std::time::Instant::now() - std::time::Duration::from_millis(500));
            assert!(state.step_scroll_animation(gpui::px(200.0)));
            assert!(state.pending_scroll.abs() > notch * 0.75 && state.pending_scroll.abs() < notch);
        }
    }

    #[test]
    fn a_fractional_row_keeps_pixel_phase_when_it_becomes_the_anchor() {
        let origin = gpui::px(71.0);
        let preceding_height = gpui::px(33.3);
        let displacement = gpui::px(0.01);
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            let before = super::snap_to_device_pixel(
                origin - (preceding_height - displacement) + preceding_height,
                scale,
            );
            let after = super::snap_to_device_pixel(origin - displacement, scale);
            assert!(after <= before, "row moved backwards at scale {scale}");
            assert!(before - after <= gpui::px(1.0 / scale + 0.001));
        }
    }

    #[test]
    fn a_reverse_notch_replaces_the_unfinished_motion() {
        let list = gpui::ListState::new(0, gpui::ListAlignment::Top, gpui::px(0.0));
        let mut state = list.0.borrow_mut();
        state.push_scroll(gpui::px(70.0));
        state.push_scroll(gpui::px(20.0));
        assert_eq!(state.pending_scroll, gpui::px(90.0));
        state.push_scroll(gpui::px(-30.0));
        assert_eq!(state.pending_scroll, gpui::px(-30.0));
    }

    #[test]
    fn wheel_animation_stops_at_measured_edges() {
        use gpui::{px, size, ListAlignment, ListState};
        use super::ListItem;

        let list = ListState::new(2, ListAlignment::Top, px(0.));
        let mut state = list.0.borrow_mut();
        let height = px(100.);
        assert!(!state.scroll_would_stay_at_edge(px(30.), height));
        state.items = sum_tree::SumTree::from_iter((0..2).map(|_| ListItem::Measured {
            size: size(px(100.), px(100.)),
            focus_handle: None,
        }), ());
        for (top, outward) in [(px(0.), px(-30.)), (px(100.), px(30.))] {
            state.set_scroll_top_px(top, height);
            assert!(state.scroll_would_stay_at_edge(outward, height));
            assert!(!state.scroll_would_stay_at_edge(-outward, height));
            state.push_scroll(outward);
            assert!(!state.step_scroll_animation(height));
            assert_eq!(state.current_scroll_top_px(height), top);
            assert_eq!(state.pending_scroll, px(0.));
        }
    }

    #[gpui::test]
    fn test_reset_after_paint_before_scroll(cx: &mut TestAppContext) {
        use crate::{
            AppContext, Context, Element, IntoElement, ListState, Render, Styled, Window, div,
            list, point, px, size,
        };

        let cx = cx.add_empty_window();

        let state = ListState::new(5, crate::ListAlignment::Top, px(10.));

        // Ensure that the list is scrolled to the top
        state.scroll_to(gpui::ListOffset {
            item_ix: 0,
            offset_in_item: px(0.0),
        });

        struct TestView(ListState);
        impl Render for TestView {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                list(self.0.clone(), |_, _, _| {
                    div().h(px(10.)).w_full().into_any()
                })
                .w_full()
                .h_full()
            }
        }

        // Paint
        cx.draw(point(px(0.), px(0.)), size(px(100.), px(20.)), |_, cx| {
            cx.new(|_| TestView(state.clone()))
        });

        // Reset
        state.reset(5);

        // And then receive a scroll event _before_ the next paint
        cx.simulate_event(ScrollWheelEvent {
            position: point(px(1.), px(1.)),
            delta: ScrollDelta::Pixels(point(px(0.), px(-500.))),
            ..Default::default()
        });

        // Scroll position should stay at the top of the list
        assert_eq!(state.logical_scroll_top().item_ix, 0);
        assert_eq!(state.logical_scroll_top().offset_in_item, px(0.));
    }

    #[gpui::test]
    fn test_scroll_by_positive_and_negative_distance(cx: &mut TestAppContext) {
        use crate::{
            AppContext, Context, Element, IntoElement, ListState, Render, Styled, Window, div,
            list, point, px, size,
        };

        let cx = cx.add_empty_window();

        let state = ListState::new(5, crate::ListAlignment::Top, px(10.));

        struct TestView(ListState);
        impl Render for TestView {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                list(self.0.clone(), |_, _, _| {
                    div().h(px(20.)).w_full().into_any()
                })
                .w_full()
                .h_full()
            }
        }

        // Paint
        cx.draw(point(px(0.), px(0.)), size(px(100.), px(100.)), |_, cx| {
            cx.new(|_| TestView(state.clone()))
        });

        // Test positive distance: start at item 1, move down 30px
        state.scroll_by(px(30.));

        // Should move to item 2
        let offset = state.logical_scroll_top();
        assert_eq!(offset.item_ix, 1);
        assert_eq!(offset.offset_in_item, px(10.));

        // Test negative distance: start at item 2, move up 30px
        state.scroll_by(px(-30.));

        // Should move back to item 1
        let offset = state.logical_scroll_top();
        assert_eq!(offset.item_ix, 0);
        assert_eq!(offset.offset_in_item, px(0.));

        // Test zero distance
        state.scroll_by(px(0.));
        let offset = state.logical_scroll_top();
        assert_eq!(offset.item_ix, 0);
        assert_eq!(offset.offset_in_item, px(0.));
    }
}
