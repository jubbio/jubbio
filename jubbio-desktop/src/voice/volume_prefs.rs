//! What the web keeps as `jubbio-participant-volumes` (`volumeStore.ts`): the volume (0.0–2.0, 1.0 = unchanged) the user
//! set for a participant's microphone and for a participant's stream sound. Only values that differ from 1.0 are kept,
//! at most 200 participants, the oldest dropped first.
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

const MAX_PARTICIPANTS: usize = 200;

fn path() -> Option<std::path::PathBuf> {
    Some(crate::platform::prefs_dir()?.join("participant-volumes.json"))
}

fn source(stream: bool) -> &'static str {
    if stream { "screen_share_audio" } else { "microphone" }
}

fn read() -> Map<String, Value> {
    path()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default()
}

/// The saved volume of a participant's microphone (`stream` false) or stream sound (`stream` true); 1.0 when none.
pub fn get(identity: &str, stream: bool) -> f32 {
    read()
        .get(identity)
        .and_then(|entry| entry.get(source(stream)))
        .and_then(Value::as_f64)
        .map(|volume| volume.clamp(0.0, 2.0) as f32)
        .unwrap_or(1.0)
}

/// Every saved volume: `(identity, stream)` -> volume.
pub fn all() -> BTreeMap<(String, bool), f32> {
    let mut volumes = BTreeMap::new();
    for (identity, entry) in read() {
        for stream in [false, true] {
            if let Some(volume) = entry.get(source(stream)).and_then(Value::as_f64) {
                volumes.insert((identity.clone(), stream), volume.clamp(0.0, 2.0) as f32);
            }
        }
    }
    volumes
}

/// Saves a volume; 1.0 removes it (the default needs no entry).
pub fn set(identity: &str, stream: bool, volume: f32) {
    let Some(path) = path() else { return };
    let mut all = read();
    let entry = all.entry(identity.to_owned()).or_insert_with(|| json!({}));
    if let Some(entry) = entry.as_object_mut() {
        if (volume - 1.0).abs() < f32::EPSILON {
            entry.remove(source(stream));
        } else {
            entry.insert(source(stream).to_owned(), json!(volume.clamp(0.0, 2.0)));
        }
    }
    all.retain(|_, entry| entry.as_object().is_some_and(|entry| !entry.is_empty()));
    while all.len() > MAX_PARTICIPANTS {
        let Some(oldest) = all.keys().next().cloned() else { break };
        all.remove(&oldest);
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, Value::Object(all).to_string());
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_track_that_does_not_exist_has_no_volume() {
        // links the C++ side of the volume bridge and checks the lookup by id
        assert!(!webrtc_sys::audio_track::ffi::set_audio_track_volume("no-such-track".to_owned(), 1.0));
    }
}
