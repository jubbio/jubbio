// Empirical measurement of the settings-panel content scroller: which ingredient makes
// scroll_max > 0 when the visible content is shorter than the viewport?
use gpui::{
    black, canvas, div, prelude::*, px, size, Bounds, Context, IntoElement, Pixels, Render,
    ScrollHandle, TestAppContext, Window,
};

struct Case {
    scroll: ScrollHandle,
    dirty: bool,
    content: Option<gpui::AnyElement>,
}

impl Render for Case {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let bottom_padding = if self.dirty { 80.0 } else { 24.0 };
        let scroll = self.scroll.clone();
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div().relative().flex_1().min_h_0().child(
                    div()
                        .id("setting-panel-content")
                        .size_full()
                        .overflow_y_scroll()
                        .direct_wheel_scroll()
                        .track_scroll(&scroll)
                        .child(
                            div()
                                .w_full()
                                .flex_none()
                                .flex()
                                .items_start()
                                .justify_center()
                                .child(
                                    div()
                                        .p(px(24.0))
                                        .pb(px(bottom_padding))
                                        .w_full()
                                        .max_w(px(896.0))
                                        .min_w_0()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .child(div().mb(px(48.0)).h(px(28.0)).w(px(100.0)).bg(black()))
                                        .child(
                                            div()
                                                .relative()
                                                .w_full()
                                                .min_h(px(256.0))
                                                .flex_none()
                                                .flex()
                                                .flex_col()
                                                // take(): the case renders once per draw
                                                .child(self.content.take().unwrap()),
                                        ),
                                ),
                        ),
                ),
            )
    }
}

/// The exact content_column chain (crates/jubbio-ui/src/setting_panel/content.rs 60-112) with
/// `content` spliced in, drawn into an 800×600 window. Returns the scroller's max scroll height.
fn measure(cx: &mut TestAppContext, dirty: bool, content: impl FnOnce() -> gpui::AnyElement) -> f32 {
    let handle = ScrollHandle::new();
    let window = cx.add_empty_window();
    let scroll = handle.clone();
    window.draw(
        gpui::point(px(0.), px(0.)),
        size(px(800.), px(600.)),
        move |_, cx| {
            cx.new(|_| Case {
                scroll,
                dirty,
                content: Some(content()),
            })
        },
    );
    f32::from(handle.max_offset().height)
}

fn banner_height(b: Bounds<Pixels>) -> f32 {
    f32::from(b.size.height)
}

#[gpui::test]
fn stage_a_bare_short_content(cx: &mut TestAppContext) {
    let max = measure(cx, false, || {
        div().h(px(100.0)).w_full().bg(black()).into_any_element()
    });
    assert_eq!(max, 0.0, "bare structure with short content must not scroll");
}

#[gpui::test]
fn stage_b_banner_aspect_ratio(cx: &mut TestAppContext) {
    let banner_bounds = std::rc::Rc::new(std::cell::RefCell::new(None));
    let capture = banner_bounds.clone();
    let max = measure(cx, false, move || {
        let mut banner = div().relative().w_full();
        banner.style().aspect_ratio = Some(20.0 / 6.0);
        let recorder = canvas(
            move |b, _, _| *capture.borrow_mut() = Some(b),
            |_, _, _, _| {},
        );
        banner
            .child(recorder.absolute().inset_0())
            .child(div().h(px(40.0)).w_full().bg(black()))
            .into_any_element()
    });
    let banner = banner_bounds.borrow().unwrap();
    eprintln!("stage_b: scroll_max_h={max} banner_laid_out_h={}", banner_height(banner));
    assert_eq!(max, 0.0, "aspect-ratio banner must not make the scroller scrollable");
}

#[gpui::test]
fn stage_c_dirty_padding(cx: &mut TestAppContext) {
    // dirty → pb(80)
    let max = measure(cx, true, || {
        div().h(px(100.0)).w_full().bg(black()).into_any_element()
    });
    assert_eq!(max, 0.0, "pb(80) alone must not make the scroller scrollable");
}

/// The profile page's 2+1 column split (grid_cols(3), content col_span(2), spacer col_span(1)):
/// the content column must span exactly twice the aside column at any panel width, and the
/// grid must not inflate the scroll extent (minmax(0, 1fr) tracks).
#[gpui::test]
fn stage_d_grid_two_plus_one(cx: &mut TestAppContext) {
    let left_bounds = std::rc::Rc::new(std::cell::RefCell::new(None));
    let right_bounds = std::rc::Rc::new(std::cell::RefCell::new(None));
    let max = {
        let left = left_bounds.clone();
        let right = right_bounds.clone();
        measure(cx, false, move || {
            let recorder = |target: std::rc::Rc<std::cell::RefCell<Option<Bounds<Pixels>>>>| {
                canvas(move |b, _, _| *target.borrow_mut() = Some(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0()
            };
            div()
                .w_full()
                .flex_none()
                .flex()
                .items_start()
                .justify_center()
                .child(
                    // the real chain: p(24) column (flex col) → wrapper (flex col) → page grid;
                    // the grid sits in a flex COLUMN so its width is definite (cross-axis stretch)
                    div()
                        .p(px(24.0))
                        .w_full()
                        .max_w(px(896.0))
                        .min_w_0()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .child(div().mb(px(48.0)).h(px(28.0)).w(px(100.0)).bg(black()))
                        .child(
                            div()
                                .relative()
                                .w_full()
                                .min_h(px(256.0))
                                .flex_none()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .w_full()
                                        .flex_none()
                                        .grid()
                                        .grid_cols(3)
                                        .items_start()
                                        .gap(px(32.0))
                                        .child(
                                            div()
                                                .col_span(2)
                                                .min_w_0()
                                                .flex()
                                                .flex_col()
                                                .gap(px(32.0))
                                                .child(div().h(px(100.0)).w_full().bg(black()))
                                                .child(recorder(left)),
                                        )
                                        .child(div().col_span(1).h(px(1.0)).child(recorder(right))),
                                ),
                        ),
                )
                .into_any_element()
        })
    };
    let left = left_bounds.borrow().unwrap();
    let right = right_bounds.borrow().unwrap();
    eprintln!(
        "stage_d: scroll_max_h={max} left_w={} right_w={}",
        f32::from(left.size.width),
        f32::from(right.size.width)
    );
    assert_eq!(max, 0.0, "grid split must not make the scroller scrollable");
    let (lw, rw) = (f32::from(left.size.width), f32::from(right.size.width));
    // left spans 2 tracks + the 32px gap, right is 1 track: lw == 2·rw + 32
    assert!((lw - (2.0 * rw + 32.0)).abs() < 1.0, "content column must span 2/3, aside 1/3");
}
