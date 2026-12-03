//! `Popover` (components/ui/popover.tsx): content anchored at a window position that closes on an
//! outside press. Used by the password rules card, the calendar and the menus.
use crate::theme::Theme;
use gpui::{
    anchored, deferred, div, prelude::*, px, AnyElement, App, Corner, IntoElement, ParentElement, Pixels,
    Bounds, Point, Window,
};
use std::rc::Rc;

#[derive(IntoElement)]
pub struct Popover {
    position: Point<Pixels>,
    anchor: Corner,
    above_trigger: Option<(Bounds<Pixels>, Pixels)>,
    width: Option<Pixels>,
    chrome: bool,
    defer: bool,
    priority: usize,
    on_dismiss: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
    children: Vec<AnyElement>,
}

/// A popover whose top-left corner sits at `position` (window coordinates).
pub fn popover(position: Point<Pixels>) -> Popover {
    Popover {
        position,
        anchor: Corner::TopLeft,
        above_trigger: None,
        width: None,
        chrome: true,
        defer: true,
        priority: 20,
        on_dismiss: None,
        children: Vec::new(),
    }
}

impl Popover {
    /// Align to the trigger's left edge and prefer opening above it.
    pub fn above_trigger(mut self, trigger: Bounds<Pixels>, gap: Pixels) -> Self {
        self.above_trigger = Some((trigger, gap));
        self
    }

    pub fn anchor(mut self, anchor: Corner) -> Self {
        self.anchor = anchor;
        self
    }

    pub fn width(mut self, width: Pixels) -> Self {
        self.width = Some(width);
        self
    }

    /// Without the surface / border / shadow: the content brings its own.
    pub fn bare(mut self) -> Self {
        self.chrome = false;
        self
    }

    /// Paint in the parent's defer pass instead of registering a new deferred draw. Use this when
    /// the popover is already inside a deferred surface: GPUI asserts on nested `defer_draw`.
    pub fn defer(mut self, defer: bool) -> Self {
        self.defer = defer;
        self
    }

    /// Paint order among deferred draws (default 20); a popover opened from a dialog (210) must be above it.
    pub fn priority(mut self, priority: usize) -> Self {
        self.priority = priority;
        self
    }

    pub fn on_dismiss(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for Popover {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Popover {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let dismiss = self.on_dismiss;
        // A click on a kit button opens the popover under that button (React's Popover trigger), not at the cursor.
        let (position, anchor) = match (self.width.filter(|_| self.above_trigger.is_none()), self.anchor) {
            (Some(width), Corner::TopLeft) => match crate::anchor::snap_below(self.position, width, 8.0, window.viewport_size().width) {
                Some((corner, true)) => (gpui::point(corner.x + width, corner.y), Corner::TopRight),
                Some((corner, false)) => (corner, Corner::TopLeft),
                None => (self.position, self.anchor),
            },
            _ => (self.position, self.anchor),
        };
        let content = anchored()
                .position(position)
                .anchor(anchor)
                .snap_to_window_with_margin(px(8.0))
                .when_some(self.above_trigger, |anchor, (trigger, gap)| anchor.above_trigger(trigger, gap))
                .child(
                    div()
                        .occlude()
                        .relative()
                        // A deferred draw leaves the root's text style behind: restate Inter.
                        .font(crate::theme::inter(gpui::FontWeight::NORMAL))
                        .child(crate::occluder::probe())
                        .when_some(self.width, |d, width| d.w(width))
                        .when(self.chrome, |d| {
                            d.rounded(px(12.0))
                                .border_1()
                                .border_color(Theme::border_default())
                                .bg(crate::theme::with_alpha(Theme::surface_overlay(), 1.0))
                                .shadow_lg()
                        })
                        .when_some(dismiss, |d, dismiss| {
                            d.on_mouse_down_out(move |_, window, cx| dismiss(window, cx))
                        })
                        .children(self.children),
                );
        if self.defer {
            deferred(content).with_priority(self.priority).into_any_element()
        } else {
            content.into_any_element()
        }
    }
}
