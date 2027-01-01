//! The application's UI kit: everything in the `jubbio-ui` crate (`crates/jubbio-ui`: tokens, layout
//! helpers and the twins of the React `components/ui/*` primitives), plus the components below that
//! still need application modules (the text editor, i18n, the image store).
//!
//! New, application-independent components belong in `crates/jubbio-ui`; see its gallery with
//! `cargo run -p jubbio-ui --example gallery`.
pub(crate) mod action_icons;

/// Web's family banner and join notice use the same radial accent with different origins.
pub(crate) fn accent_light(top: bool, rtl: bool) -> gpui::Img {
    use std::{cell::RefCell, sync::Arc};
    type CachedLight = (gpui::Rgba, bool, bool, Arc<gpui::RenderImage>);
    thread_local! {
        static LIGHT: RefCell<Option<CachedLight>> = const { RefCell::new(None) };
    }
    use gpui::prelude::*;
    let tint = crate::theme::Theme::accent_subtle();
    let light = LIGHT.with(|cache| {
        if let Some((color, on_top, mirrored, image)) = cache.borrow().as_ref() {
            if *color == tint && *on_top == top && *mirrored == rtl {
                return image.clone();
            }
        }
        let (x0, y0, expansion, end) = if top { (0.5, 0., 2., 0.72) } else {
            (if rtl { 0.1 } else { 0.9 }, 0.9, 1., 0.9 * 0.7)
        };
        let pixels = image::RgbaImage::from_fn(160, 48, |x, y| {
            let dx = ((x as f32 + 0.5) / 160. - x0) * expansion;
            let dy = (y as f32 + 0.5) / 48. - y0;
            let opacity = (1. - dx.hypot(dy) / (std::f32::consts::SQRT_2 * end)).max(0.);
            let byte = |v: f32| (v * 255.).round() as u8;
            image::Rgba([byte(tint.b), byte(tint.g), byte(tint.r), byte(tint.a * opacity)])
        });
        let light = Arc::new(gpui::RenderImage::new([image::Frame::new(pixels)]));
        cache.replace(Some((tint, top, rtl, light.clone())));
        light
    });
    gpui::img(light)
        .absolute()
        .left_0()
        .top_0()
        .w_full()
        .map(|glow| if top { glow.h(gpui::px(176.)) } else { glow.h_full() })
        .object_fit(gpui::ObjectFit::Fill)
}

pub mod bio_editor;
pub mod confirm;
pub mod field;
pub mod filter_bar;
pub mod setting_panel;
pub mod user_badges;

// Modules (`ui::dialog::…`, `ui::tooltip::…`, `ui::scrollbar::…`) and components of the kit.
pub use jubbio_ui::*;

pub use bio_editor::BioEditor;
pub use confirm::ConfirmDialog;
pub use field::Field;
pub use user_badges::UserBadges;

/// Measure localized labels at their final width before laying out a scrollable row.
pub(crate) fn wrapped_height(
    window: &gpui::Window,
    text: &gpui::SharedString,
    size: f32,
    line_height: f32,
    width: f32,
    weight: gpui::FontWeight,
) -> f32 {
    use gpui::{px, TextRun};
    let run = TextRun {
        len: text.len(),
        font: crate::theme::inter(weight),
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_text(text.clone(), px(size), &[run], Some(px(width)), None)
        .map(|lines| {
            lines
                .iter()
                .map(|line| (line.wrap_boundaries().len() + 1) as f32 * line_height)
                .sum()
        })
        .unwrap_or(line_height)
}
