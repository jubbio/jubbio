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

/// The custom theme of an account without Nexus. The server refuses the custom colour fields for such accounts, so
/// the theme is kept on this computer instead (`local-theme.json`, the same keys as `user.settings.appearance`).
fn local_theme_path() -> Option<std::path::PathBuf> {
    Some(crate::platform::prefs_dir()?.join("local-theme.json"))
}

static LOCAL_THEME: Mutex<Option<Option<serde_json::Value>>> = Mutex::new(None);

/// The locally kept custom theme (`{"theme":"custom","accentColor":"210","colorMode":"dark","colorIntensity":"vivid"}`).
pub fn local_theme() -> Option<serde_json::Value> {
    let mut cached = LOCAL_THEME.lock().unwrap();
    cached
        .get_or_insert_with(|| {
            local_theme_path()
                .and_then(|path| std::fs::read(path).ok())
                .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
                .filter(|value| value["theme"].as_str() == Some("custom"))
        })
        .clone()
}

/// Keeps (or with `None` forgets) the custom theme on this computer.
pub fn store_local_theme(accent: Option<&str>, mode: &str, intensity: &str, keep: bool) {
    let value = keep.then(|| {
        serde_json::json!({
            "theme": "custom",
            "accentColor": accent,
            "colorMode": mode,
            "colorIntensity": intensity,
        })
    });
    if let Some(path) = local_theme_path() {
        match &value {
            Some(value) => {
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::write(&path, value.to_string());
            }
            None => {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    *LOCAL_THEME.lock().unwrap() = Some(value);
}

/// Applies the appearance object the web keeps in `user.settings.appearance`.
/// `is_light` is the OS appearance for `theme: "system"`.
/// A theme of an enabled NylMod wins, then the custom theme kept on this computer, then the account's own.
pub fn apply_settings(settings: &serde_json::Value, is_light: bool) {
    if let Some(theme) = crate::nylmod::theme() {
        apply(&theme.base, theme.hue, &theme.mode, &theme.intensity, is_light);
        return;
    }
    let local = local_theme();
    let appearance = local.as_ref().or_else(|| settings.pointer("/appearance"));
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
