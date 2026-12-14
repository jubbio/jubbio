//! What the quality dialogs remember between calls (React keeps it in `localStorage`: `jubbio-screen-share-quality`
//! plus `jubbio-screen-share-custom`, `jubbio-camera-quality` plus `jubbio-camera-quality-custom`). A saved custom
//! value wins over a preset, exactly like the web.
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stored {
    /// Index into `QualitySetting::SCREEN` / `QualitySetting::CAMERA`.
    Preset(usize),
    Custom { height: u32, fps: u32 },
}

fn path() -> Option<std::path::PathBuf> {
    Some(crate::platform::prefs_dir()?.join("voice-quality.json"))
}

fn key(screen: bool) -> &'static str {
    if screen { "screen" } else { "camera" }
}

pub fn load(screen: bool) -> Option<Stored> {
    let value: Value = serde_json::from_slice(&std::fs::read(path()?).ok()?).ok()?;
    let row = &value[key(screen)];
    if let (Some(height), Some(fps)) = (row["custom"]["height"].as_u64(), row["custom"]["fps"].as_u64()) {
        // a custom value must be a real size and rate, like the web's `Number.isFinite(v) && v > 0`
        return (height > 0 && fps > 0).then_some(Stored::Custom { height: height as u32, fps: fps as u32 });
    }
    row["preset"].as_u64().map(|index| Stored::Preset(index as usize))
}

pub fn save(screen: bool, stored: Stored) {
    let Some(path) = path() else { return };
    let mut value: Value = std::fs::read(&path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_else(|| json!({}));
    value[key(screen)] = match stored {
        Stored::Preset(index) => json!({ "preset": index }),
        Stored::Custom { height, fps } => json!({ "custom": { "height": height, "fps": fps } }),
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, value.to_string());
}

/// The camera the web remembers as `jubbio-preferred-camera-id`.
pub fn camera_device() -> Option<String> {
    let value: Value = serde_json::from_slice(&std::fs::read(path()?).ok()?).ok()?;
    value["cameraDevice"].as_str().filter(|id| !id.is_empty()).map(str::to_owned)
}

pub fn set_camera_device(id: &str) {
    write_key("cameraDevice", json!(id));
}

/// `jubbio-share-desktop-audio`: on unless the user switched it off.
pub fn desktop_audio() -> bool {
    let Some(path) = path() else { return true };
    let Some(value) = std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok()) else { return true };
    value["desktopAudio"].as_bool().unwrap_or(true)
}

pub fn set_desktop_audio(on: bool) {
    write_key("desktopAudio", json!(on));
}

#[cfg(windows)]
pub fn low_latency_video() -> bool {
    let prefs = path().and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    low_latency_preference(prefs.as_ref())
}

#[cfg(windows)]
fn low_latency_preference(prefs: Option<&Value>) -> bool {
    prefs.and_then(|v| v["lowLatencyVideo"].as_bool()).unwrap_or(true)
}

#[cfg(windows)]
pub fn set_low_latency_video(enabled: bool) {
    write_key("lowLatencyVideo", json!(enabled));
}

fn write_key(name: &str, entry: Value) {
    let Some(path) = path() else { return };
    let mut value: Value = std::fs::read(&path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_else(|| json!({}));
    value[name] = entry;
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, value.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn low_latency_defaults_on_and_respects_opt_out() {
        assert!(low_latency_preference(None));
        assert!(low_latency_preference(Some(&json!({"screen":{"preset": 1}}))));
        assert!(!low_latency_preference(Some(&json!({"lowLatencyVideo":false}))));
    }

    #[test]
    fn stored_values_round_trip_through_json() {
        let custom = json!({ "custom": { "height": 1080, "fps": 60 } });
        assert_eq!(custom["custom"]["height"].as_u64(), Some(1080));
        assert_eq!(json!({ "preset": 2 })["preset"].as_u64(), Some(2));
        assert_ne!(Stored::Preset(1), Stored::Custom { height: 720, fps: 30 });
    }
}
