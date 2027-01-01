//! Room layout shared by the desktop client and the small GPUI layout tests.
use gpui::{div, prelude::*, px, AnyElement, Div};

pub(super) fn stage(
    (width, height): (f32, f32),
    board_ready: bool,
    participants: AnyElement,
    close: AnyElement,
    body: AnyElement,
) -> Div {
    // Wide boards reserve horizontal space for both controls in top_bar.
    // Leave the middle of this row transparent to pointer events.
    let shared = board_ready && width > 660.;
    let header = div()
        .flex_none()
        .w_full()
        .h(px(if shared || height >= 440. { 64. } else { 54. }))
        .flex()
        .items_center()
        .justify_between()
        .px(px(if width < 500. { 8. } else { 16. }))
        .gap(px(8.))
        .child(participants)
        .child(close);
    let content = div().relative().flex_1().min_h_0().min_w_0().mb(px(88.)).child(body);
    let root = div().relative().size_full().flex().flex_col();
    if shared {
        root.child(content).child(header.absolute().top_0().left_0())
    } else {
        root.child(header).child(content)
    }
}
