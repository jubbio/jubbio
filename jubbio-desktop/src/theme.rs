//! The design tokens live in the `jubbio-ui` crate; this keeps every `crate::theme::…` path working.
pub use jubbio_ui::theme::*;

/// The web's `prefers-color-scheme` check for `theme: "system"`.
pub fn system_is_light(appearance: gpui::WindowAppearance) -> bool {
    matches!(appearance, gpui::WindowAppearance::Light | gpui::WindowAppearance::VibrantLight)
}

/// The web's `randomHue`: jump at least 50° from the last generated hue.
pub fn random_hue() -> f32 {
    use std::sync::atomic::{AtomicI32, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    static LAST: AtomicI32 = AtomicI32::new(-1);
    let anchors = [0, 30, 60, 90, 120, 150, 180, 210, 240, 270, 300, 330];
    let last = LAST.load(Ordering::Relaxed);
    let candidates: Vec<i32> = anchors.iter().copied().filter(|hue| {
        last < 0 || (hue - last).abs().min(360 - (hue - last).abs()) >= 50
    }).collect();
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.subsec_nanos()) as usize;
    let base = candidates.get(nanos % candidates.len()).copied().unwrap_or(0);
    let jitter = (nanos / 7 % 31) as i32 - 15;
    LAST.store(base, Ordering::Relaxed);
    ((base + jitter).rem_euclid(360)) as f32
}

use std::sync::Mutex;

static APPLIED: Mutex<Option<(String, Option<i32>, String, String, bool)>> = Mutex::new(None);

/// Applies the appearance object the web keeps in `user.settings.appearance`.
/// `is_light` is the OS appearance for `theme: "system"`.
/// The web's `html.app-font-small|medium|large` (14 / 16 / 18px on a 16px base) as the text scale.
/// Anything else (the old numeric 16) is the medium size, like the web where no class matches.
/// Returns whether the scale changed; the caller then refreshes the windows.
pub fn apply_font_size(size: &str) -> bool {
    gpui::set_text_scale(match size {
        "small" => 14.0 / 16.0,
        "large" => 18.0 / 16.0,
        _ => 1.0,
    })
}

pub fn apply_settings(settings: &serde_json::Value, is_light: bool) {
    let appearance = settings.pointer("/appearance");
    apply_font_size(appearance.and_then(|value| value.get("fontSize")).and_then(serde_json::Value::as_str).unwrap_or("medium"));
    let theme = appearance
        .and_then(|value| value.get("theme"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("dark");
    let hue = appearance
        .and_then(|value| value.get("accentColor"))
        .and_then(|value| match value {
            serde_json::Value::Number(number) => number.as_f64(),
            serde_json::Value::String(text) => text.parse::<f64>().ok(),
            _ => None,
        });
    let mode = appearance
        .and_then(|value| value.get("colorMode"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("dark");
    let intensity = appearance
        .and_then(|value| value.get("colorIntensity"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("vivid");
    apply(theme, hue, mode, intensity, is_light);
}

/// Applies a theme immediately (the web previews Appearance changes before saving).
pub fn apply(theme: &str, hue: Option<f64>, mode: &str, intensity: &str, is_light: bool) {
    let key = (
        theme.to_owned(),
        hue.map(|hue| (hue * 100.0).round() as i32),
        mode.to_owned(),
        intensity.to_owned(),
        is_light,
    );
    {
        let mut applied = APPLIED.lock().unwrap();
        if applied.as_ref() == Some(&key) { return; }
        *applied = Some(key);
    }
    let resolved = match theme {
        "system" => if is_light { ThemeKind::Light } else { ThemeKind::Dark },
        "custom" => if mode == "light" { ThemeKind::Light } else { ThemeKind::Dark },
        "light" => ThemeKind::Light,
        "dark_v2" => ThemeKind::DarkV2,
        _ => ThemeKind::Dark,
    };
    Theme::set_kind(resolved);
    if let Some(hue) = hue {
        let neutral = hue < 0.0;
        let intensity = if intensity == "pastel" {
            jubbio_ui::theme::ColorIntensity::Pastel
        } else {
            jubbio_ui::theme::ColorIntensity::Vivid
        };
        Theme::set_accent(Some(hue as f32), intensity, neutral);
    } else {
        // a standard theme has no custom accent: without this the last custom palette stayed active
        Theme::set_accent(None, jubbio_ui::theme::ColorIntensity::Vivid, false);
    }
}
