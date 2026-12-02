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
