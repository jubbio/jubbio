//! Every file under `jubbio-gpui/assets`, embedded by `build.rs`, and the GPUI asset source over them:
//! `svg().path("icons/x.svg")` and `img("icons/x.svg")` resolve without touching the disk.
use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/assets.rs"));
}

/// `(path relative to assets/, bytes)` of every embedded file.
pub use embedded::FILES;

/// `Application::new().with_assets(Assets)`.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(get(path).map(Cow::Borrowed))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(FILES
            .iter()
            .filter(|(name, _)| name.starts_with(path))
            .map(|(name, _)| SharedString::from(*name))
            .collect())
    }
}

/// The bytes of an embedded asset (`assets/<name>`), for code that decodes them itself.
pub fn get(name: &str) -> Option<&'static [u8]> {
    FILES.iter().find(|(file, _)| *file == name).map(|(_, bytes)| *bytes)
}
