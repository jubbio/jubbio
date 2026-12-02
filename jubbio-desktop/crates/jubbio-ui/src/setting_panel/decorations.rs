use super::*;

thread_local! {
    /// Content-space y (scroll-invariant) of the in-flow aside spacer, recorded while painting.
    pub(super) static ASIDE_NATURAL: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

/// The in-flow placeholder of a `sticky` aside: occupies the grid's third column and records where
/// the aside would sit unscrolled, so the overlay can rest there until the scroll passes it.
pub fn aside_spacer(scroll: &ScrollHandle) -> impl IntoElement {
    let scroll = scroll.clone();
    div().relative().col_span(1).h(px(1.0)).child(
        canvas(
            move |bounds, window, _| {
                let natural = f32::from(bounds.origin.y - scroll.bounds().origin.y - scroll.offset().y);
                ASIDE_NATURAL.with(|cell| {
                    if (cell.get() - natural).abs() > 0.5 {
                        cell.set(natural);
                        window.refresh();
                    }
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full(),
    )
}

/// Draws the title wave from one cached mask. Reveal and rotation are applied
/// to the sprite, so opening a settings tab does not start a path render pass.
pub(super) fn wavy_underline(progress: f32) -> impl IntoElement {
    use gpui::{radians, size, Bounds, ContentMask, Negate, TransformationMatrix};

    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            let progress = progress.clamp(0.0, 1.0);
            if progress <= 0.0 || bounds.size.width <= px(0.0) {
                return;
            }
            const MASK_WIDTH: f32 = 180.0;
            let width = bounds.size.width;
            let wave = Bounds::new(
                point(bounds.center().x - px(MASK_WIDTH / 2.0), bounds.bottom()),
                size(px(MASK_WIDTH), px(10.0)),
            );
            let center = wave.center().scale(window.scale_factor());
            let transform = TransformationMatrix::unit()
                .translate(center)
                .rotate(radians(-2.0_f32.to_radians()))
                .scale(size(f32::from(width) / MASK_WIDTH, 1.0))
                .translate(center.negate());
            let slant = width * 0.018 + px(2.0);
            let clip = Bounds::new(
                point(bounds.left() - px(2.0), wave.top() - slant),
                size(width * progress + px(4.0), wave.size.height + slant * 2.0),
            );
            let _ = window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
                window.paint_svg(
                    wave, "icons/settings-title-wave.svg".into(), transform,
                    alpha(Theme::accent_primary(), 0.8).into(), cx,
                )
            });
        },
    )
    .absolute()
    .left_0()
    .bottom(px(-8.0))
    .w_full()
    .h(px(6.0))
}
