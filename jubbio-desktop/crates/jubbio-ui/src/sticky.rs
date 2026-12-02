//! `StickyColumn`: CSS `position: sticky; top: N` for a column inside a scrolled grid row. The column
//! holds `top` px under the scroll area's top edge while the row is on screen and leaves with the row's
//! bottom edge, like the web's sticky aside cell.
//!
//! The shift is worked out while the frame is prepainted, from the scroll offset of that very frame: the
//! wheel easing moves the offset during the scroll area's own prepaint, so a shift computed when the page was
//! built would trail it by a step and the column would wobble.
//!
//! ```ignore
//! div().relative().flex().gap(px(16.0))
//!     .child(main_column)
//!     .child(StickyColumn::new(card, scroll.clone(), 24.0, row_height.clone(), top_state.clone()))
//!     .child(sticky::row_probe(row_height.clone()))
//! ```
use gpui::{canvas, px, AnyElement, Bounds, IntoElement, Pixels, ScrollHandle, Window};
use std::{cell::Cell, rc::Rc};

pub struct StickyColumn {
    child: AnyElement,
    scroll: ScrollHandle,
    top: f32,
    row: Rc<Cell<f32>>,
    eased_top: Rc<Cell<f32>>,
}

impl StickyColumn {
    /// `row`: the grid row's height, written by [`row_probe`]. `eased_top`: where the top offset currently is
    /// (`transition-[top] duration-300`); start it at `f32::NAN`.
    pub fn new(child: impl IntoElement, scroll: ScrollHandle, top: f32, row: Rc<Cell<f32>>, eased_top: Rc<Cell<f32>>) -> Self {
        Self { child: child.into_any_element(), scroll, top, row, eased_top }
    }
}

impl IntoElement for StickyColumn {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl gpui::Element for StickyColumn {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> (gpui::LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _state: &mut (),
        window: &mut Window,
        cx: &mut gpui::App,
    ) {
        // the top offset glides to its target (92 while the save bar is up, 24 otherwise)
        let mut current = self.eased_top.get();
        if current.is_nan() {
            current = self.top;
        } else if (current - self.top).abs() > 0.5 {
            current += (self.top - current) * 0.2;
            window.request_animation_frame();
        } else {
            current = self.top;
        }
        self.eased_top.set(current);
        let own = f32::from(bounds.size.height);
        let row = self.row.get();
        // `bounds` is where the column sits on screen without a shift, scrolled by the live offset
        let wanted = f32::from(self.scroll.bounds().origin.y) + current - f32::from(bounds.origin.y);
        let shift = wanted.clamp(0.0, (row - own).max(0.0));
        window.with_element_offset(gpui::point(px(0.0), px(shift)), |window| {
            self.child.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector: Option<&gpui::InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _state: &mut (),
        _prepaint: &mut (),
        window: &mut Window,
        cx: &mut gpui::App,
    ) {
        self.child.paint(window, cx);
    }
}

/// An invisible overlay for the grid row (give the row `.relative()`): records its height for [`StickyColumn`].
pub fn row_probe(row: Rc<Cell<f32>>) -> impl IntoElement {
    use gpui::prelude::*;
    canvas(
        move |bounds, window, _| {
            let height = f32::from(bounds.size.height);
            if (row.get() - height).abs() > 0.5 {
                row.set(height);
                window.refresh();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}
