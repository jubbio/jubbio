//! `settings.overlay` (`OverlaySettings.tsx`, `userSettingsStore`): whether the overlay is on, the shortcut that opens it
//! (an Electron accelerator such as `Shift+\``, so the web client and this one read each other's value) and the chat widget.
use crate::rest::settings_model::{OverlayChatPatch, OverlaySettingsPatch, Patch};
use serde_json::{json, Value};

pub const DEFAULT_SHORTCUT: &str = "Shift+`";
pub const CHAT_WIDTH: (f64, f64, f64) = (200.0, 500.0, 320.0);
pub const CHAT_HEIGHT: (f64, f64, f64) = (150.0, 600.0, 400.0);

#[derive(Clone, Debug, PartialEq)]
pub struct ChatPrefs {
    pub enabled: bool,
    pub guild_id: Option<String>,
    pub channel_id: Option<String>,
    pub channel_name: Option<String>,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prefs {
    pub direct: super::direct_messages::Preferences,
    pub enabled: bool,
    pub shortcut: String,
    pub chat: ChatPrefs,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            direct: Default::default(),
            enabled: false,
            shortcut: DEFAULT_SHORTCUT.to_owned(),
            chat: ChatPrefs { enabled: false, guild_id: None, channel_id: None, channel_name: None, width: CHAT_WIDTH.2, height: CHAT_HEIGHT.2 },
        }
    }
}

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).filter(|text| !text.is_empty()).map(str::to_owned)
}

impl Prefs {
    pub fn from_settings(settings: &Value) -> Self {
        let overlay = &settings["overlay"];
        let chat = &overlay["chat"];
        let defaults = Self::default();
        Self {
            direct: super::direct_messages::Preferences::read(overlay),
            enabled: overlay["enabled"].as_bool().unwrap_or(false),
            shortcut: text(overlay, "shortcut").unwrap_or(defaults.shortcut),
            chat: ChatPrefs {
                enabled: chat["enabled"].as_bool().unwrap_or(false),
                guild_id: text(chat, "guildId"),
                channel_id: text(chat, "channelId"),
                channel_name: text(chat, "channelName"),
                width: chat["width"].as_f64().filter(|w| *w > 0.0).unwrap_or(CHAT_WIDTH.2),
                height: chat["height"].as_f64().filter(|h| *h > 0.0).unwrap_or(CHAT_HEIGHT.2),
            },
        }
    }

    /// The fields that changed, in the shape of the settings patch.
    pub fn patch(&self, original: &Self) -> OverlaySettingsPatch {
        let mut patch = OverlaySettingsPatch::default();
        self.direct.changes(original.direct, &mut patch);
        if self.enabled != original.enabled {
            patch.enabled = Some(self.enabled);
        }
        if self.shortcut != original.shortcut {
            patch.shortcut = Some(self.shortcut.clone());
        }
        if self.chat != original.chat {
            let mut chat = OverlayChatPatch::default();
            if self.chat.enabled != original.chat.enabled {
                chat.enabled = Some(self.chat.enabled);
            }
            if self.chat.guild_id != original.chat.guild_id {
                chat.guild_id = Patch::Set(self.chat.guild_id.clone());
            }
            if self.chat.channel_id != original.chat.channel_id {
                chat.channel_id = Patch::Set(self.chat.channel_id.clone());
            }
            if self.chat.channel_name != original.chat.channel_name {
                chat.channel_name = Patch::Set(self.chat.channel_name.clone());
            }
            if self.chat.width != original.chat.width {
                chat.width = Patch::Set(Some(self.chat.width));
            }
            if self.chat.height != original.chat.height {
                chat.height = Patch::Set(Some(self.chat.height));
            }
            patch.chat = Some(chat);
        }
        patch
    }

    /// Carry over only changes the user made after pressing Save.
    pub(super) fn with_edits_since(&self, baseline: &Self, draft: &Self) -> Self {
        if draft == baseline {
            return self.clone();
        }
        let mut doc = json!({});
        self.write_settings(&mut doc);
        let delta = json!(draft.patch(baseline));
        if let Value::Object(values) = delta {
            for (key, value) in values {
                if key == "chat" {
                    if let Value::Object(fields) = value {
                        for (field, field_value) in fields {
                            doc["overlay"]["chat"][field] = field_value;
                        }
                    }
                } else {
                    doc["overlay"][key] = value;
                }
            }
        }
        Self::from_settings(&doc)
    }

    /// Mirrors a saved value into the account's settings document.
    pub fn write_settings(&self, settings: &mut Value) {
        if !settings.is_object() {
            *settings = json!({});
        }
        settings["overlay"] = json!({
            "directAlerts": self.direct.enabled,
            "directPreview": self.direct.preview,
            "directSilentSharing": self.direct.silent_sharing,
            "enabled": self.enabled,
            "shortcut": self.shortcut,
            "chat": {
                "enabled": self.chat.enabled,
                "guildId": self.chat.guild_id,
                "channelId": self.chat.channel_id,
                "channelName": self.chat.channel_name,
                "width": self.chat.width,
                "height": self.chat.height,
            },
        });
    }
}

/// `getKeyName` of `OverlaySettings.tsx`: the web's `KeyboardEvent.code` as the accelerator shows it.
pub fn accelerator_key(code: &str) -> String {
    let special = match code {
        "Space" => "Space",
        "Tab" => "Tab",
        "CapsLock" => "Caps",
        "Backquote" => "`",
        "Escape" => "Esc",
        "Enter" => "Enter",
        "Backspace" => "⌫",
        "ShiftLeft" => "L-Shift",
        "ShiftRight" => "R-Shift",
        "ControlLeft" => "L-Ctrl",
        "ControlRight" => "R-Ctrl",
        "AltLeft" => "L-Alt",
        "AltRight" => "R-Alt",
        _ => "",
    };
    if !special.is_empty() {
        return special.to_owned();
    }
    if let Some(rest) = code.strip_prefix("Key") {
        return rest.to_owned();
    }
    if let Some(rest) = code.strip_prefix("Digit") {
        return rest.to_owned();
    }
    if let Some(rest) = code.strip_prefix("Numpad") {
        return format!("Num{rest}");
    }
    code.to_owned()
}

/// The reverse of [`accelerator_key`]: the `code` the input hook compares with.
pub fn hook_code(key: &str) -> String {
    match key {
        "`" => "Backquote".to_owned(),
        "Esc" => "Escape".to_owned(),
        "Caps" => "CapsLock".to_owned(),
        "⌫" => "Backspace".to_owned(),
        "L-Shift" => "ShiftLeft".to_owned(),
        "R-Shift" => "ShiftRight".to_owned(),
        "L-Ctrl" => "ControlLeft".to_owned(),
        "R-Ctrl" => "ControlRight".to_owned(),
        "L-Alt" => "AltLeft".to_owned(),
        "R-Alt" => "AltRight".to_owned(),
        "Space" | "Tab" | "Enter" => key.to_owned(),
        _ if key.len() == 1 && key.chars().all(|c| c.is_ascii_alphabetic()) => format!("Key{}", key.to_ascii_uppercase()),
        _ if key.len() == 1 && key.chars().all(|c| c.is_ascii_digit()) => format!("Digit{key}"),
        _ if key.starts_with("Num") && key.len() > 3 => format!("Numpad{}", &key[3..]),
        _ => key.to_owned(),
    }
}

/// An accelerator (`Ctrl+Shift+A`) as the combo text the global input hook parses (`Ctrl+Shift+KeyA`).
pub fn hook_combo(accelerator: &str) -> String {
    accelerator
        .split('+')
        .map(|part| match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => "Ctrl".to_owned(),
            "cmd" | "command" | "meta" | "super" => "Cmd".to_owned(),
            "cmdorctrl" | "commandorcontrol" => if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" }.to_owned(),
            "shift" => "Shift".to_owned(),
            "alt" | "option" => "Alt".to_owned(),
            _ => hook_code(part),
        })
        .collect::<Vec<_>>()
        .join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_preserves_command_and_control_as_distinct_modifiers() {
        let mac = hook_combo("Command+Shift+O");
        let combo = crate::voice::prefs::parse_combo(Some(&mac)).unwrap();
        assert!(combo.meta && combo.shift && !combo.ctrl);
        assert_eq!(combo.key, "KeyO");
        let ctrl = hook_combo("Ctrl+Shift+O");
        let combo = crate::voice::prefs::parse_combo(Some(&ctrl)).unwrap();
        assert!(combo.ctrl && combo.shift && !combo.meta);
    }

    #[test]
    fn the_settings_document_round_trips_and_defaults_apply() {
        assert_eq!(Prefs::from_settings(&json!({})), Prefs::default());
        let mut doc = json!({"theme": "dark"});
        let prefs = Prefs { direct: Default::default(), enabled: true, shortcut: "Ctrl+Shift+O".into(), chat: ChatPrefs { enabled: true, guild_id: Some("9".into()), channel_id: Some("7".into()), channel_name: Some("genel".into()), width: 400.0, height: 250.0 } };
        prefs.write_settings(&mut doc);
        assert_eq!(doc["theme"], "dark");
        assert_eq!(Prefs::from_settings(&doc), prefs);
    }

    #[test]
    fn editing_while_saving_preserves_remote_privacy_and_only_reapplies_new_fields() {
        let mut submitted = Prefs::default();
        submitted.direct.enabled = true;
        submitted.chat.channel_id = Some("7".into());
        let mut draft = submitted.clone();
        draft.chat.channel_id = None;
        draft.chat.width = 325.;
        draft.direct.preview = true;

        let mut confirmed = submitted.clone();
        confirmed.direct.silent_sharing = true;
        confirmed.chat.height = 275.;
        confirmed.shortcut = "Ctrl+KeyO".into();
        let next = confirmed.with_edits_since(&submitted, &draft);
        assert!(next.direct.silent_sharing && next.direct.preview);
        assert_eq!(next.shortcut, confirmed.shortcut);
        assert_eq!(next.chat.height, 275.);
        assert_eq!(next.chat.width, 325.);
        assert_eq!(next.chat.channel_id, None);
        assert_eq!(json!(next.patch(&confirmed)), json!({
            "directPreview":true, "chat":{"width":325.0, "channelId":null}
        }));
    }

    #[test]
    fn only_changed_fields_go_into_the_patch() {
        let original = Prefs::default();
        let mut changed = original.clone();
        changed.enabled = true;
        changed.chat.width = 410.0;
        let patch = serde_json::to_value(changed.patch(&original)).unwrap();
        assert_eq!(patch, json!({"enabled": true, "chat": {"width": 410.0}}));
        assert_eq!(serde_json::to_value(original.patch(&original)).unwrap(), json!({}));
    }

    #[test]
    fn the_accelerator_becomes_the_combo_of_the_hook() {
        assert_eq!(hook_combo("Shift+`"), "Shift+Backquote");
        assert_eq!(hook_combo("Ctrl+Alt+K"), "Ctrl+Alt+KeyK");
        assert_eq!(hook_combo("Ctrl+7"), "Ctrl+Digit7");
        assert_eq!(accelerator_key("KeyA"), "A");
        assert_eq!(accelerator_key("Digit4"), "4");
        assert_eq!(accelerator_key("Backquote"), "`");
        assert_eq!(accelerator_key("F5"), "F5");
        assert_eq!(hook_code(&accelerator_key("Numpad3")), "Numpad3");
    }
}
