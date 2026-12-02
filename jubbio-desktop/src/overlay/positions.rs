//! Where the person dragged the widgets (the web keeps `overlay-widget-position`, `overlay-chat-position` and
//! `overlay-chat-size` in `localStorage`; the native client keeps one small file next to its other local preferences).
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Positions {
    pub participants: Option<Point>,
    pub chat: Option<Point>,
}

fn path() -> Option<std::path::PathBuf> {
    Some(crate::platform::prefs_dir()?.join("overlay-positions.json"))
}

pub fn load() -> Positions {
    path().and_then(|path| std::fs::read(path).ok()).and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

pub fn save(positions: &Positions) {
    let Some(path) = path() else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string(positions) {
        let _ = std::fs::write(path, text);
    }
}

/// `handleResetPositions`: every widget goes back to its default place.
pub fn reset() {
    if let Some(path) = path() {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_or_partial_file_reads_as_defaults() {
        let parsed: Positions = serde_json::from_str(r#"{"participants":{"x":10.0,"y":20.0}}"#).unwrap();
        assert_eq!(parsed.participants, Some(Point { x: 10.0, y: 20.0 }));
        assert_eq!(parsed.chat, None);
        assert_eq!(serde_json::from_str::<Positions>("{}").unwrap(), Positions::default());
    }
}
