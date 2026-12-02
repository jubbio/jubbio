//! Keeps the parts of a long settings page that are far outside the viewport out of the element tree.
//!
//! GPUI lays out, prepaints and paints the whole page for every frame of a scroll, and that costs about 15µs per
//! node. A block that is well off screen is replaced by a spacer of the height it had when it was last on screen,
//! so only what can be seen (plus an overdraw) is built: the block's builder is not even called. A block that
//! has never been on screen is built once to learn its height; the height is refreshed every frame it is shown.
use gpui::{
    canvas, div, prelude::*, px, size, AnyElement, App, AvailableSpace, Bounds, Element, ElementId,
    Entity, GlobalElementId, InspectorElementId, LayoutId, Pixels, ScrollHandle, Style, Window,
};
use std::{cell::Cell, rc::Rc};

/// How far outside the viewport a block is still built, in pixels.
const OVERDRAW: f32 = 96.0;

#[derive(Default)]
pub struct Slot {
    /// Top (in content coordinates) and height of the block when it was last measured.
    measurement: Cell<Option<Measurement>>,
}

#[derive(Clone, Copy)]
struct Measurement {
    top: f32,
    height: f32,
    viewport_width: f32,
}

impl Slot {
    fn measure(&self, top: f32, height: f32, viewport_width: f32) {
        // Geometry is consumed on the next paint. It does not change the view's state.
        self.measurement.set(Some(Measurement { top, height, viewport_width }));
    }
}

/// What `probe` found out about one block.
pub struct Cull {
    slot: Entity<Slot>,
    known: Option<(f32, f32)>,
    viewport_width: f32,
    /// Whether the block has to be built this frame.
    pub visible: bool,
    scroll: ScrollHandle,
    painted_shift: Option<Rc<Cell<f32>>>,
}

/// Looks the block up. `key` must be unique on the page.
pub fn probe(window: &mut Window, app: &mut App, scroll: &ScrollHandle, key: impl Into<ElementId>) -> Cull {
    probe_inner(window, app, scroll, key, OVERDRAW, (0.0, None))
}

/// One row of overscan for dense tables with individually measured rows.
pub fn probe_dense(window: &mut Window, app: &mut App, scroll: &ScrollHandle, key: impl Into<ElementId>) -> Cull {
    probe_inner(window, app, scroll, key, 56.0, (0.0, None))
}

/// Uses unshifted geometry for rows in a column whose sticky offset changes during prepaint.
pub(crate) fn probe_with_shift(
    window: &mut Window,
    app: &mut App,
    scroll: &ScrollHandle,
    key: impl Into<ElementId>,
    estimated_shift: f32,
    painted_shift: Option<Rc<Cell<f32>>>,
) -> Cull {
    probe_inner(window, app, scroll, key, 56.0, (estimated_shift, painted_shift))
}

fn probe_inner(
    window: &mut Window, app: &mut App, scroll: &ScrollHandle, key: impl Into<ElementId>,
    overscan: f32, (estimated_shift, painted_shift): (f32, Option<Rc<Cell<f32>>>),
) -> Cull {
    let slot = window.use_keyed_state(key, app, |_, _| Slot::default());
    let viewport_width = f32::from(window.viewport_size().width);
    let known = slot.read(app).measurement.get()
        .filter(|measured| measured.viewport_width == viewport_width)
        .map(|measured| (measured.top, measured.height));
    let view_height = f32::from(scroll.bounds().size.height);
    let view_top = -f32::from(scroll.offset().y) - estimated_shift;
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let off = *OFF.get_or_init(|| std::env::var_os("JUBBIO_NO_CULL").is_some());
    let visible = off
        || view_height <= 0.0
        || known.is_none_or(|(top, height)| height < 1.0 || top + height >= view_top - overscan && top <= view_top + view_height + overscan);
    Cull { slot, known, viewport_width, visible, painted_shift, scroll: scroll.clone() }
}

impl Cull {
    /// The block: `body` when it is visible, a spacer of its known height otherwise.
    pub fn wrap(self, body: Option<AnyElement>) -> AnyElement {
        self.wrap_with(body, None)
    }

    /// Gives a measured row's parent only its known size. The visible row is laid
    /// out once at the final column width, avoiding ancestor intrinsic-size passes.
    pub fn wrap_isolated(self, body: Option<AnyElement>) -> AnyElement {
        match (self.known, body) {
            (Some((_, height)), Some(body)) if height > 0.0 && self.visible => IsolatedRow {
                content: div().w_full().child(body).into_any_element(),
                height: px(height),
                cull: self,
            }.into_any_element(),
            (_, body) => self.wrap(body),
        }
    }

    /// Like [`Cull::wrap`] for a block of a fixed width (a tile in a wrapping grid) instead of the full row.
    pub fn wrap_with(self, body: Option<AnyElement>, width: Option<f32>) -> AnyElement {
        let Cull { slot, known, viewport_width, visible, scroll, painted_shift } = self;
        // A block that is off screen is only its spacer: no wrapper, no measuring canvas. Its height stays what it
        // was when it was last on screen, and it is measured again the moment it comes back.
        if !(visible && body.is_some()) && known.is_some() {
            let height = known.map_or(0.0, |(_, height)| height);
            return div()
                .when_some(width, |spacer, width| spacer.w(px(width)).flex_none())
                .when(width.is_none(), |spacer| spacer.w_full())
                .h(px(height))
                .into_any_element();
        }
        let content = match (visible, body) {
            (true, Some(body)) => body,
            _ => div()
                .when_some(width, |spacer, width| spacer.w(px(width)))
                .when(width.is_none(), |spacer| spacer.w_full())
                .h(px(known.map_or(0.0, |(_, height)| height)))
                .into_any_element(),
        };
        div()
            .relative()
            .when_some(width, |block, width| block.w(px(width)).flex_none())
            .when(width.is_none(), |block| block.w_full())
            .block()
            .child(content)
            .child(
                canvas(
                    move |bounds, _, cx| {
                        let top = f32::from(bounds.origin.y - scroll.bounds().origin.y - scroll.offset().y)
                            - painted_shift.as_ref().map_or(0.0, |shift| shift.get());
                        let height = f32::from(bounds.size.height);
                        slot.read(cx).measure(top, height, viewport_width);
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .into_any_element()
    }
}

struct IsolatedRow {
    content: AnyElement,
    height: Pixels,
    cull: Cull,
}

impl IntoElement for IsolatedRow {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for IsolatedRow {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>,
        window: &mut Window, cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size = size(gpui::relative(1.0).into(), self.height.into());
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(
        &mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App,
    ) {
        let height = self.content.layout_as_root(
            size(AvailableSpace::Definite(bounds.size.width), AvailableSpace::MaxContent),
            window,
            cx,
        ).height;
        let scroll = &self.cull.scroll;
        let top = f32::from(bounds.origin.y - scroll.bounds().origin.y - scroll.offset().y)
            - self.cull.painted_shift.as_ref().map_or(0.0, |shift| shift.get());
        self.cull.slot.read(cx).measure(top, f32::from(height), self.cull.viewport_width);
        if f32::from(height - self.height).abs() > 0.5 {
            window.on_next_frame(|window, _| window.refresh());
        }
        self.content.prepaint_at(bounds.origin, window, cx);
    }

    fn paint(
        &mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>,
        _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App,
    ) {
        self.content.paint(window, cx);
    }
}

/// The rows of a list that scrolls in `scroll`: each row is built only while it is (nearly) on screen, the others are
/// spacers of their last height. `id` must be unique across the app (prefix it); `width` is set for tiles of a wrapping
/// grid. `view` is the owner of `build` (the screen), passed separately so `build` can use it.
#[allow(clippy::too_many_arguments)]
pub fn rows<T, V: 'static>(
    window: &mut Window,
    cx: &mut gpui::Context<V>,
    view: &mut V,
    scroll: &ScrollHandle,
    prefix: &str,
    items: &[T],
    id: impl Fn(&T) -> String,
    width: Option<f32>,
    build: impl Fn(&mut V, &T, &mut gpui::Context<V>) -> AnyElement,
) -> Vec<AnyElement> {
    items
        .iter()
        .map(|item| {
            let key: ElementId = gpui::SharedString::from(format!("{prefix}-{}", id(item))).into();
            let block = probe(window, cx, scroll, key);
            let body = block.visible.then(|| build(view, item, cx));
            block.wrap_with(body, width)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, Context, FocusHandle, Modifiers, Render, TestAppContext, VisualTestContext};

    struct ScrollFixture {
        scroll: ScrollHandle,
        focus: FocusHandle,
        clicks: usize,
        first_built: bool,
        first_height: f32,
    }

    impl Render for ScrollFixture {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let rows: Vec<_> = (0usize..24).map(|index| {
                let slot = probe_dense(window, cx, &self.scroll, ("isolation-qa", index));
                if index == 0 {
                    self.first_built = slot.visible;
                }
                let body = slot.visible.then(|| {
                    let control = div().id(("isolated-qa-control", index)).w_full().h(px(48.0))
                        .when(index == 0, |row| {
                            row.h(px(self.first_height)).debug_selector(|| "first-control".into())
                                .track_focus(&self.focus)
                                .on_click(cx.listener(|this, _, window, _| {
                                    this.clicks += 1;
                                    this.focus.focus(window);
                                }))
                        })
                        .when(index == 1, |row| row.debug_selector(|| "next-control".into()))
                        .when(index == 18, |row| row.debug_selector(|| "distant-control".into()));
                    control.into_any_element()
                });
                slot.wrap_isolated(body)
            }).collect();
            div().w_full().h(px(156.0)).id("isolated-scroll-fixture")
                .overflow_y_scroll().track_scroll(&self.scroll).children(rows)
        }
    }

    fn draw(cx: &mut VisualTestContext) {
        cx.update(|window, cx| window.draw(cx).clear());
    }

    #[gpui::test]
    fn isolated_rows_return_to_the_same_bounds_and_keep_click_and_focus(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| ScrollFixture {
            scroll: ScrollHandle::new(), focus: cx.focus_handle(), clicks: 0,
            first_built: false, first_height: 48.0,
        });
        cx.simulate_resize(size(px(640.0), px(420.0)));
        draw(cx);
        draw(cx);
        let original = cx.debug_bounds("first-control").unwrap();

        cx.update(|_, app| view.read(app).scroll.set_offset(point(px(0.0), px(-850.0))));
        draw(cx);
        cx.update(|_, app| assert!(!view.read(app).first_built));
        let distant = cx.debug_bounds("distant-control").unwrap();
        assert!(distant.top() >= px(0.0) && distant.bottom() <= px(156.0));

        cx.update(|_, app| view.read(app).scroll.set_offset(point(px(0.0), px(0.0))));
        draw(cx);
        assert_eq!(cx.debug_bounds("first-control").unwrap(), original);
        cx.simulate_resize(size(px(480.0), px(420.0)));
        draw(cx);
        draw(cx);
        let resized = cx.debug_bounds("first-control").unwrap();
        assert!(resized.size.width < original.size.width);
        assert_eq!(resized.size.height, original.size.height);
        cx.simulate_click(resized.center(), Modifiers::none());
        cx.update(|window, app| {
            let state = view.read(app);
            assert_eq!(state.clicks, 1);
            assert!(state.focus.is_focused(window));
        });

        cx.update(|_, app| view.update(app, |state, cx| {
            state.first_height = 80.0;
            cx.notify();
        }));
        draw(cx);
        draw(cx);
        let first = cx.debug_bounds("first-control").unwrap();
        let next = cx.debug_bounds("next-control").unwrap();
        assert_eq!(first.bottom(), next.top());
    }
}
