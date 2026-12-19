//! The application's UI kit: everything in the `jubbio-ui` crate (`crates/jubbio-ui`: tokens, layout
//! helpers and the twins of the React `components/ui/*` primitives), plus the components below that
//! still need application modules (the text editor, i18n, the image store).
//!
//! New, application-independent components belong in `crates/jubbio-ui`; see its gallery with
//! `cargo run -p jubbio-ui --example gallery`.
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
