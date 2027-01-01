//! Voice preferences shared by the settings page, the user-panel device menu, the global input hook
//! and the media engine. Wire names follow `src/stores/userSettingsStore.ts` (`settings.voice`); the
//! device ids are also mirrored to a local file like the web's `wiiv-preferred-*-id` localStorage keys.
use crate::rest::settings_model::{Patch, VoiceInputMode, VoiceSettingsPatch};
use serde_json::Value;

pub const DEFAULT: &str = "default";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AvatarAnimation {
    #[default]
    Speaking,
    Always,
    Never,
}

impl AvatarAnimation {
    pub fn parse(value: &str) -> Self {
        match value { "always" => Self::Always, "never" => Self::Never, _ => Self::Speaking }
    }

    pub fn name(self) -> &'static str {
        match self { Self::Always => "always", Self::Never => "never", Self::Speaking => "speaking" }
    }

    pub fn playing(self, speaking: bool) -> bool {
        self == Self::Always || (self == Self::Speaking && speaking)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prefs {
    pub input_device: String,
    pub output_device: String,
    pub input_volume: f32,
    pub output_volume: f32,
    pub push_to_talk: bool,
    pub ptt_key: Option<String>,
    pub mute_key: Option<String>,
    pub deafen_key: Option<String>,
    pub ptt_release_delay: u16,
    pub ptt_sound: bool,
    pub ptt_sound_volume: f32,
    pub auto_gain: bool,
    pub noise_suppression: bool,
    pub input_sensitivity: f32,
    pub avatar_animation: AvatarAnimation,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            input_device: DEFAULT.into(),
            output_device: DEFAULT.into(),
            input_volume: 100.0,
            output_volume: 100.0,
            push_to_talk: false,
            ptt_key: None,
            mute_key: None,
            deafen_key: None,
            ptt_release_delay: 100,
            ptt_sound: true,
            ptt_sound_volume: 30.0,
            auto_gain: false,
            noise_suppression: true,
            input_sensitivity: -45.0,
            avatar_animation: AvatarAnimation::Speaking,
        }
    }
}

fn key(value: &Value, name: &str) -> Option<String> {
    value.get(name).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned)
}
fn number(value: &Value, name: &str) -> Option<f32> {
    value.get(name).and_then(Value::as_f64).map(|v| v as f32)
}
fn flag(value: &Value, name: &str, fallback: bool) -> bool {
    value.get(name).and_then(Value::as_bool).unwrap_or(fallback)
}

impl Prefs {
    /// Reads `me.settings.voice` (React defaults for every missing field).
    pub fn from_settings(settings: &Value) -> Self {
        let voice = settings.get("voice").unwrap_or(&Value::Null);
        let d = Self::default();
        Self {
            input_device: key(voice, "inputDevice").unwrap_or(d.input_device),
            output_device: key(voice, "outputDevice").unwrap_or(d.output_device),
            input_volume: number(voice, "inputVolume").unwrap_or(d.input_volume).clamp(0.0, 200.0),
            output_volume: number(voice, "outputVolume").unwrap_or(d.output_volume).clamp(0.0, 200.0),
            push_to_talk: voice.get("speakType").and_then(Value::as_str) == Some("push_to_talk"),
            ptt_key: key(voice, "pushToTalkKey"),
            mute_key: key(voice, "muteKey"),
            deafen_key: key(voice, "deafenKey"),
            ptt_release_delay: number(voice, "pttReleaseDelay").unwrap_or(100.0).clamp(0.0, 500.0) as u16,
            ptt_sound: flag(voice, "pttSoundEnabled", true),
            ptt_sound_volume: number(voice, "pttSoundVolume").unwrap_or(30.0).clamp(0.0, 100.0),
            auto_gain: flag(voice, "autoGainControl", false),
            noise_suppression: flag(voice, "noiseSuppression", true),
            input_sensitivity: number(voice, "inputSensitivity").unwrap_or(-45.0).clamp(-100.0, 0.0),
            avatar_animation: AvatarAnimation::parse(voice["avatarAnimation"].as_str().unwrap_or_default()),
        }
    }

    /// The `voice` object of a settings PATCH (`settingsAPI.updateVoiceSettings`).
    pub fn patch(&self, original: &Self) -> VoiceSettingsPatch {
        let mut patch = VoiceSettingsPatch::default();
        if self.input_device != original.input_device {
            patch.input_device = Some(self.input_device.clone());
        }
        if self.output_device != original.output_device {
            patch.output_device = Some(self.output_device.clone());
        }
        if self.input_volume != original.input_volume {
            patch.input_volume = Some(self.input_volume as f64);
        }
        if self.output_volume != original.output_volume {
            patch.output_volume = Some(self.output_volume as f64);
        }
        if self.push_to_talk != original.push_to_talk {
            patch.speak_type = Some(if self.push_to_talk {
                VoiceInputMode::PushToTalk
            } else {
                VoiceInputMode::VoiceActivity
            });
        }
        if self.ptt_key != original.ptt_key {
            patch.push_to_talk_key = Patch::Set(self.ptt_key.clone());
        }
        if self.mute_key != original.mute_key {
            patch.mute_key = Patch::Set(self.mute_key.clone());
        }
        if self.deafen_key != original.deafen_key {
            patch.deafen_key = Patch::Set(self.deafen_key.clone());
        }
        if self.ptt_release_delay != original.ptt_release_delay {
            patch.ptt_release_delay = Some(f64::from(self.ptt_release_delay));
        }
        if self.ptt_sound != original.ptt_sound {
            patch.ptt_sound_enabled = Some(self.ptt_sound);
        }
        if self.ptt_sound_volume != original.ptt_sound_volume {
            patch.ptt_sound_volume = Some(f64::from(self.ptt_sound_volume));
        }
        if self.auto_gain != original.auto_gain {
            patch.auto_gain_control = Some(self.auto_gain);
        }
        if self.noise_suppression != original.noise_suppression {
            patch.noise_suppression = Some(self.noise_suppression);
        }
        if self.input_sensitivity != original.input_sensitivity {
            patch.input_sensitivity = Some(f64::from(self.input_sensitivity));
        }
        if self.avatar_animation != original.avatar_animation {
            patch.extensions.insert("avatarAnimation".into(), self.avatar_animation.name().into());
        }
        patch
    }

    /// Mirrors the saved values into `me.settings.voice` so other surfaces see them without a refetch.
    pub fn write_settings(&self, settings: &mut Value) {
        if !settings.is_object() {
            *settings = serde_json::json!({});
        }
        let voice = settings
            .as_object_mut()
            .expect("settings object")
            .entry("voice")
            .or_insert_with(|| serde_json::json!({}));
        if !voice.is_object() {
            *voice = serde_json::json!({});
        }
        let Some(voice) = voice.as_object_mut() else { return };
        let mut set = |name: &str, value: Value| {
            voice.insert(name.into(), value);
        };
        set("inputDevice", self.input_device.clone().into());
        set("outputDevice", self.output_device.clone().into());
        set("inputVolume", (self.input_volume as f64).into());
        set("outputVolume", (self.output_volume as f64).into());
        set(
            "speakType",
            if self.push_to_talk { "push_to_talk" } else { "voice_activity" }.into(),
        );
        set("pushToTalkKey", self.ptt_key.clone().map(Value::String).unwrap_or(Value::Null));
        set("muteKey", self.mute_key.clone().map(Value::String).unwrap_or(Value::Null));
        set("deafenKey", self.deafen_key.clone().map(Value::String).unwrap_or(Value::Null));
        set("pttReleaseDelay", (self.ptt_release_delay as f64).into());
        set("pttSoundEnabled", self.ptt_sound.into());
        set("pttSoundVolume", (self.ptt_sound_volume as f64).into());
        set("autoGainControl", self.auto_gain.into());
        set("noiseSuppression", self.noise_suppression.into());
        set("inputSensitivity", (self.input_sensitivity as f64).into());
        set("avatarAnimation", self.avatar_animation.name().into());
    }
}

// ---------------------------------------------------------------------------
// Local device preference (React `wiiv-preferred-mic-id` / `wiiv-preferred-speaker-id`)
// ---------------------------------------------------------------------------

fn device_prefs_path() -> Option<std::path::PathBuf> {
    Some(crate::platform::prefs_dir()?.join("voice-prefs.json"))
}

/// Device ids chosen in the quick menu, used before/independently of the REST settings.
pub fn load_devices() -> (Option<String>, Option<String>) {
    let Some(path) = device_prefs_path() else { return (None, None) };
    let Ok(bytes) = std::fs::read(path) else { return (None, None) };
    let Ok(value) = serde_json::from_slice::<Value>(&bytes) else { return (None, None) };
    (key(&value, "inputDevice"), key(&value, "outputDevice"))
}

pub fn save_devices(input: &str, output: &str) {
    super::devices::set_output(output);
    let Some(path) = device_prefs_path() else { return };
    let Some(parent) = path.parent() else { return };
    let _ = std::fs::create_dir_all(parent);
    let body = serde_json::json!({ "inputDevice": input, "outputDevice": output });
    let _ = std::fs::write(path, body.to_string());
}

// ---------------------------------------------------------------------------
// Shortcut combos, stored in the web's `KeyboardEvent.code` form (e.g. "Ctrl+Shift+KeyV")
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Combo {
    pub mouse: bool,
    pub key: String,
    pub ctrl: bool,
    pub meta: bool,
    pub shift: bool,
    pub alt: bool,
}

pub fn parse_combo(combo: Option<&str>) -> Option<Combo> {
    let combo = combo?;
    let mut out = Combo { mouse: false, key: String::new(), ctrl: false, meta: false, shift: false, alt: false };
    for part in combo.split('+') {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => out.ctrl = true,
            "cmd" | "command" | "meta" | "super" => out.meta = true,
            "shift" => out.shift = true,
            "alt" => out.alt = true,
            _ => {
                out.key = part.to_owned();
                out.mouse = part.starts_with("Mouse");
            }
        }
    }
    (!out.key.is_empty()).then_some(out)
}

pub fn combo_string(combo: &Combo) -> String {
    let mut parts = Vec::new();
    if combo.ctrl {
        parts.push("Ctrl");
    }
    if combo.meta {
        parts.push("Cmd");
    }
    if combo.shift {
        parts.push("Shift");
    }
    if combo.alt {
        parts.push("Alt");
    }
    parts.push(&combo.key);
    parts.join("+")
}

/// Display name of a stored code, matching React `getInputName` (which returns these literals).
pub fn input_name(code: &str) -> String {
    let name = match code {
        "Mouse0" => "Left Click",
        "Mouse1" => "Middle Click",
        "Mouse2" => "Right Click",
        "Mouse3" => "Mouse 4",
        "Mouse4" => "Mouse 5",
        "Space" => "Space",
        "ShiftLeft" => "L-Shift",
        "ShiftRight" => "R-Shift",
        "ControlLeft" => "L-Ctrl",
        "ControlRight" => "R-Ctrl",
        "AltLeft" => "L-Alt",
        "AltRight" => "R-Alt",
        "Tab" => "Tab",
        "CapsLock" => "Caps",
        "Backquote" => "`",
        "Escape" => "Esc",
        "Enter" => "Enter",
        "Backspace" => "⌫",
        _ => {
            if let Some(rest) = code.strip_prefix("Key") {
                rest
            } else if let Some(rest) = code.strip_prefix("Digit") {
                rest
            } else if let Some(rest) = code.strip_prefix("Numpad") {
                return format!("Num{rest}");
            } else {
                return code.to_owned();
            }
        }
    };
    name.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_display_choices_use_web_keys_and_gif_speech_is_independent_of_hover() {
        let old = Prefs::default();
        assert!(!old.avatar_animation.playing(false));
        assert!(old.avatar_animation.playing(true));
        assert!(AvatarAnimation::Always.playing(false));
        assert!(!AvatarAnimation::Never.playing(true));
        assert_eq!(AvatarAnimation::parse("legacy"), AvatarAnimation::Speaking);
        let settings = serde_json::json!({"voice":{"avatarAnimation":"never"}});
        let next = Prefs::from_settings(&settings);
        assert_eq!(serde_json::to_value(next.patch(&old)).unwrap(), settings["voice"]);
        let mut local = serde_json::json!({"voice":{"other":42}});
        next.write_settings(&mut local);
        assert_eq!(Prefs::from_settings(&local), next);
        assert_eq!(local["voice"]["other"], 42);
        assert_eq!(serde_json::to_value(next.patch(&next)).unwrap(), serde_json::json!({}));
    }

    #[test]
    fn parses_and_prints_the_web_combo_format() {
        let combo = parse_combo(Some("Ctrl+Shift+KeyV")).unwrap();
        assert!(combo.ctrl && combo.shift && !combo.alt && !combo.mouse);
        assert_eq!(combo_string(&combo), "Ctrl+Shift+KeyV");
        assert!(parse_combo(Some("Mouse3")).unwrap().mouse);
        assert_eq!(parse_combo(Some("")), None);
        assert_eq!(input_name("KeyV"), "V");
    }

    #[test]
    fn patch_only_contains_changed_fields_and_clears_unset_keys() {
        let original = Prefs::default();
        let mut changed = original.clone();
        changed.ptt_key = Some("KeyV".into());
        changed.mute_key = Some("KeyM".into());
        changed.noise_suppression = false;
        let patch = changed.patch(&original);
        assert_eq!(patch.push_to_talk_key, Patch::Set(Some("KeyV".into())));
        assert_eq!(patch.mute_key, Patch::Set(Some("KeyM".into())));
        assert_eq!(patch.deafen_key, Patch::Unset);
        assert_eq!(patch.noise_suppression, Some(false));
        assert_eq!(patch.input_volume, None);

        let cleared = changed.patch(&changed);
        assert_eq!(cleared.mute_key, Patch::Unset);

        let mut without = changed.clone();
        without.mute_key = None;
        assert_eq!(without.patch(&changed).mute_key, Patch::Set(None));
    }
}
