//! Verifies that the Store content fills its capped column, including with overflow and cull wrappers.
#![cfg(test)]

use gpui::{div, prelude::*, size, px, AnyElement, Context, Render, ScrollHandle, SharedString, TestAppContext, Window};

#[derive(Clone, Copy, Debug)]
struct Features {
    /// The store page root (`flex_1 min_w_0 h_full relative`) with absolute scrollbar + panel stubs.
    root: bool,
    /// The hero band sibling (`items_center` + capped inner rows).
    hero: bool,
    /// `track_scroll` + content taller than the window, so the scroller really scrolls.
    scroll: bool,
    /// The section wrapped cull-style: `relative w_full block` + absolute inset-0 canvas.
    cull: bool,
}

const ALL: [Features; 16] = {
    let mut all = [Features { root: false, hero: false, scroll: false, cull: false }; 16];
    let mut i = 0;
    while i < 16 {
        all[i] = Features { root: i & 1 != 0, hero: i & 2 != 0, scroll: i & 4 != 0, cull: i & 8 != 0 };
        i += 1;
    }
    all
};

struct StoreLayoutFixture {
    features: Features,
    scroll_handle: ScrollHandle,
}

impl StoreLayoutFixture {
    fn probe_section(&self) -> gpui::Div {
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .id("store-probe-header")
                    .debug_selector(|| "probe-header".into())
                    .w_full()
                    .h(px(40.0))
                    .bg(gpui::red()),
            )
            .child(
                div()
                    .id("store-probe-row")
                    .debug_selector(|| "probe-row".into())
                    .w_full()
                    .h(px(40.0))
                    .bg(gpui::blue()),
            )
    }
}

impl Render for StoreLayoutFixture {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let features = self.features;
        let width = crate::discover::content_column_width(f32::from(window.viewport_size().width), false);
        // The body: the probe section, optionally cull-wrapped, plus filler rows when the scroller
        // must overflow.
        let mut body = div().w_full().flex().flex_col().gap(px(24.0));
        let section = self.probe_section();
        body = body.child(if features.cull {
            div()
                .relative()
                .w_full()
                .block()
                .child(section)
                .child(gpui::canvas(|_, _, _| {}, |_, _, _, _| {}).absolute().inset_0())
        } else {
            section
        });
        if features.scroll {
            for index in 0..20 {
                body = body.child(div().id(SharedString::from(format!("filler-{index}"))).w_full().h(px(60.0)));
            }
        }

        let wrapper = crate::app_store::store_content_column(width)
            .py(px(24.0))
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(body);

        let mut column = div()
            .id("store-probe-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll_handle)
            .flex()
            .flex_col();
        if features.hero {
            column = column.child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .bg(gpui::black())
                    .pt(px(20.0))
                    .pb(px(48.0))
                    .gap(px(16.0))
                    .child(crate::app_store::store_content_column(width).h(px(80.0)).bg(gpui::rgb(0x884400)))
                    .child(crate::app_store::store_content_column(width).h(px(80.0)).bg(gpui::rgb(0x884400))),
            );
        }
        column = column.child(div().w_full().flex().justify_center().child(wrapper));

        let page: AnyElement = if features.root {
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .relative()
                .child(column)
                .child(div().absolute().top_0().right_0().w(px(8.0)).h_full().bg(gpui::green()))
                .child(div().absolute().bottom(px(16.0)).w(px(400.0)).h(px(120.0)).bg(gpui::green()))
                .into_any_element()
        } else {
            column.into_any_element()
        };
        page
    }
}

#[gpui::test]
fn store_body_fills_and_centres_the_capped_content_column(cx: &mut TestAppContext) {
    for features in ALL {
        let (_, cx) = cx.add_window_view(|_, _| StoreLayoutFixture {
            features,
            scroll_handle: ScrollHandle::new(),
        });
        for (window_width, expected_width, expected_x) in [(1600.0, 1120.0, 240.0), (800.0, 766.0, 17.0)] {
            cx.simulate_resize(size(px(window_width), px(800.0)));
            cx.update(|window, cx| window.draw(cx).clear());
            cx.update(|window, cx| window.draw(cx).clear());
            for selector in ["probe-header", "probe-row"] {
                let bounds = cx.debug_bounds(selector).unwrap();
                assert_eq!(f32::from(bounds.size.width), expected_width, "{features:?} {selector}");
                assert_eq!(f32::from(bounds.origin.x), expected_x, "{features:?} {selector}");
            }
        }
    }
}
