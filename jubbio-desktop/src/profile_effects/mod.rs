mod editor;
mod geometry;
mod model;
mod render;

pub use model::{Choices, Editor, FIELDS};
pub use render::{avatar, frame, mini, opening};

/// Compact rows scale the photo, but keep the badge and click target fixed.
pub fn portrait_scale(choice: Choices) -> f32 {
    geometry::portrait(choice.0[1], 1.0)
}

use std::sync::{
    atomic::{AtomicBool, Ordering},
    LazyLock,
};

fn device_switch(name: &str, default: bool) -> AtomicBool {
    let on = crate::platform::prefs_dir()
        .and_then(|root| std::fs::read(root.join(name)).ok())
        .and_then(|data| serde_json::from_slice::<bool>(&data).ok())
        .unwrap_or(default);
    AtomicBool::new(on)
}

const EFFECTS: &str = "profile-effects.json";
const ROLE_ICONS: &str = "role-icon-autoplay.json";
static ENABLED: LazyLock<AtomicBool> = LazyLock::new(|| device_switch(EFFECTS, true));
static AUTOPLAY: LazyLock<AtomicBool> = LazyLock::new(|| device_switch(ROLE_ICONS, false));

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn role_icon_autoplay() -> bool {
    AUTOPLAY.load(Ordering::Relaxed)
}

pub fn set_preferences(effects: bool, autoplay: bool) -> std::io::Result<()> {
    let root = crate::platform::prefs_dir().ok_or_else(|| std::io::Error::other("missing preferences directory"))?;
    std::fs::create_dir_all(&root)?;
    for (name, flag, on) in [(EFFECTS, &*ENABLED, effects), (ROLE_ICONS, &*AUTOPLAY, autoplay)] {
        if flag.load(Ordering::Relaxed) != on {
            std::fs::write(root.join(name), if on { "true" } else { "false" })?;
            flag.store(on, Ordering::Relaxed);
        }
    }
    Ok(())
}

pub fn visible(id: i64) -> Choices {
    if id <= 0 || !enabled() {
        return Choices::default();
    }
    crate::name_style::want(id);
    crate::name_style::effects(id)
}
