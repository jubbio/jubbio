//! A genuinely transparent ticket outline: concave notches, rather than circles painted over a box.
use gpui::{canvas, point, prelude::*, px, AnyElement, Bounds, Path, PathBuilder, Pixels, Rgba};

fn outline(bounds: Bounds<Pixels>, cut: f32, mut path: PathBuilder) -> Option<Path<Pixels>> {
    let w = f32::from(bounds.size.width) - 1.0;
    let h = f32::from(bounds.size.height) - 1.0;
    if w < 42.0 || h < 40.0 {
        return None;
    }
    let p = |x: f32, y: f32| point(bounds.origin.x + px(x + 0.5), bounds.origin.y + px(y + 0.5));
    let r = 13.5;
    let n = 7.0;
    let k = 0.552_284_8;
    let cut = cut.clamp(r + n, w - r - n);
    path.move_to(p(r, 0.0));
    path.line_to(p(cut - n, 0.0));
    path.cubic_bezier_to(p(cut, n), p(cut - n, n * k), p(cut - n * k, n));
    path.cubic_bezier_to(p(cut + n, 0.0), p(cut + n * k, n), p(cut + n, n * k));
    path.line_to(p(w - r, 0.0));
    path.cubic_bezier_to(p(w, r), p(w - r + r * k, 0.0), p(w, r - r * k));
    path.line_to(p(w, h - r));
    path.cubic_bezier_to(p(w - r, h), p(w, h - r + r * k), p(w - r + r * k, h));
    path.line_to(p(cut + n, h));
    path.cubic_bezier_to(p(cut, h - n), p(cut + n, h - n * k), p(cut + n * k, h - n));
    path.cubic_bezier_to(p(cut - n, h), p(cut - n * k, h - n), p(cut - n, h - n * k));
    path.line_to(p(r, h));
    path.cubic_bezier_to(p(0.0, h - r), p(r - r * k, h), p(0.0, h - r + r * k));
    path.line_to(p(0.0, r));
    path.cubic_bezier_to(p(r, 0.0), p(0.0, r - r * k), p(r - r * k, 0.0));
    path.close();
    path.build().ok()
}

pub(super) fn background(cut: f32, fill: Rgba, border: Rgba) -> AnyElement {
    canvas(
        move |bounds, _, _| {
            let mut perforation = PathBuilder::stroke(px(2.0)).dash_array(&[px(8.0), px(5.0)]);
            perforation.move_to(point(bounds.origin.x + px(cut + 0.5), bounds.origin.y + px(12.0)));
            perforation.line_to(point(bounds.origin.x + px(cut + 0.5), bounds.bottom() - px(12.0)));
            (
                outline(bounds, cut, PathBuilder::fill()),
                outline(bounds, cut, PathBuilder::stroke(px(1.0))),
                perforation.build().ok(),
            )
        },
        move |_, (inside, edge, perforation), window, _| {
            if let Some(path) = inside {
                window.paint_path(path, fill);
            }
            if let Some(path) = edge {
                window.paint_path(path, border);
            }
            if let Some(path) = perforation {
                window.paint_path(path, crate::theme::Theme::border_strong());
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

pub(super) fn connector() -> AnyElement {
    canvas(
        |bounds, _, _| {
            let mut line = PathBuilder::stroke(px(2.0)).dash_array(&[px(8.0), px(5.0)]);
            line.move_to(point(bounds.origin.x, bounds.origin.y + px(1.0)));
            line.line_to(point(bounds.right(), bounds.origin.y + px(1.0)));
            line.build().ok()
        },
        |_, line, window, _| {
            if let Some(line) = line {
                window.paint_path(line, crate::theme::Theme::border_strong());
            }
        },
    )
    .absolute()
    .left(gpui::relative(1.0))
    .top(gpui::relative(0.5))
    .w(px(14.0))
    .h(px(2.0))
    .into_any_element()
}
