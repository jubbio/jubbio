//! File-type filters for the system file pickers.
use gpui::SharedString;

type Filters = Vec<(SharedString, Vec<SharedString>)>;

fn list(label: &str, extensions: &[&str]) -> Filters {
    vec![(SharedString::from(label.to_owned()), extensions.iter().map(|e| SharedString::from(e.to_string())).collect())]
}

pub fn image() -> Filters {
    list(&crate::i18n::tr("dragDrop.images"), &["png", "jpg", "jpeg", "gif", "webp", "avif", "bmp"])
}

pub fn video() -> Filters {
    list(&crate::i18n::tr("dragDrop.videos"), &["mp4", "webm", "mov", "mkv", "avi"])
}
