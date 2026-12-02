use gpui::{canvas, div, prelude::*, px, size, AnyElement, Bounds, Context, Pixels, Render, TestAppContext, Window};
use std::{cell::Cell, rc::Rc};

struct Case(Option<AnyElement>);
impl Render for Case {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.take().unwrap()
    }
}

// HomeView mounts dialog wrappers after the shell in a full-size flex ROW.
fn backdrop_bounds(cx: &mut TestAppContext, positioned: bool) -> Bounds<Pixels> {
    let bounds = Rc::new(Cell::new(Bounds::default()));
    let measured = bounds.clone();
    let window = cx.add_empty_window();
    window.draw(gpui::point(px(0.), px(0.)), size(px(800.), px(600.)), move |_, cx| {
        let dialog = jubbio_ui::Dialog::new("test-dialog").child("Group editor").foreground(
            canvas(move |b, _, _| measured.set(b), |_, _, _, _| {}).absolute().size_full(),
        );
        let layer = div().when(positioned, |d| d.absolute().inset_0().size_full()).child(dialog);
        cx.new(|_| Case(Some(div().relative().size_full().flex()
            .child(div().flex_1().h_full())
            .child(layer).into_any_element())))
    });
    bounds.get()
}

#[gpui::test]
fn dialog_wrapper_must_cover_flex_row(cx: &mut TestAppContext) {
    let collapsed = backdrop_bounds(cx, false);
    assert!(f32::from(collapsed.size.width) <= 32.0, "baseline collapses to the backdrop padding: {collapsed:?}");
    let positioned = backdrop_bounds(cx, true);
    assert_eq!(f32::from(positioned.size.width), 800.0);
    assert_eq!(f32::from(positioned.size.height), 600.0);
}
