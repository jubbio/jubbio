//! Hand-maintained settings wire types. auth-service's updateUserSettings deep-merges this
//! JSON document; src/stores/userSettingsStore.ts supplies the known client fields.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;

/// PATCH distinguishes omission (keep the value) from null (clear the value).
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Patch<T> {
    #[default]
    Unset,
    Set(Option<T>),
}

impl<T> Patch<T> {
    pub fn is_unset(&self) -> bool {
        matches!(self, Self::Unset)
    }
}
impl<T: Serialize> Serialize for Patch<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Unset => serializer.serialize_none(),
            Self::Set(value) => value.serialize(serializer),
        }
    }
}
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Patch<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Option::<T>::deserialize(deserializer).map(Self::Set)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UserSettingsPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<VoiceSettingsPatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notifications: Option<NotificationSettingsPatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub appearance: Option<AppearanceSettingsPatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlay: Option<OverlaySettingsPatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mobile: Option<MobileSettingsPatch>,
    // Older clients saved this at the root. Current home writes go to mobile.home.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home: Option<HomeSettingsPatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed_tours: Option<BTreeMap<String, String>>,
    /// `false`: release notes do not open by themselves after an update ("Don't show again").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changelog_auto_open: Option<bool>,
    // Backend deliberately accepts a JSON document, including client-specific extensions.
    #[serde(flatten)]
    pub extensions: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceSettingsPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_device: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_device: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_volume: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_volume: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speak_type: Option<VoiceInputMode>,
    #[serde(default, skip_serializing_if = "Patch::is_unset")]
    pub push_to_talk_key: Patch<String>,
    #[serde(default, skip_serializing_if = "Patch::is_unset")]
    pub mute_key: Patch<String>,
    #[serde(default, skip_serializing_if = "Patch::is_unset")]
    pub deafen_key: Patch<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ptt_release_delay: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ptt_sound_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ptt_sound_volume: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub noise_suppression: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_gain_control: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_sensitivity: Option<f64>,
    #[serde(flatten)]
    pub extensions: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceInputMode {
    VoiceActivity,
    PushToTalk,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationSettingsPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enable_desktop: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enable_sound: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enable_badge: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mute_sounds_when_invisible: Option<bool>,
    // Initial auth-service migration used enabled/sound/desktop instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub desktop: Option<bool>,
    #[serde(flatten)]
    pub extensions: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppearanceSettingsPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compact_mode: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub navigation_layout: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<FontSize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_density: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clock_format: Option<String>,
    #[serde(default, skip_serializing_if = "Patch::is_unset", deserialize_with = "accent_color")]
    pub accent_color: Patch<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_intensity: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub developer_mode: Option<bool>,
    #[serde(flatten)]
    pub extensions: BTreeMap<String, serde_json::Value>,
}

/// The server stores the accent as a number or a string (`"-1"` is neutral); a number must not fail the
/// whole settings response, or a saved change looks like a failed save.
fn accent_color<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Patch<String>, D::Error> {
    Ok(Patch::Set(match Option::<serde_json::Value>::deserialize(deserializer)? {
        Some(serde_json::Value::String(text)) if !text.is_empty() => Some(text),
        Some(serde_json::Value::Number(number)) => Some(number.to_string()),
        _ => None,
    }))
}

/// The auth-service migration stores 16; React now stores small/medium/large.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FontSize {
    Preset(String),
    Pixels(f64),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OverlaySettingsPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shortcut: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chat: Option<OverlayChatPatch>,
    #[serde(flatten)]
    pub extensions: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayChatPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Patch::is_unset")]
    pub guild_id: Patch<String>,
    #[serde(default, skip_serializing_if = "Patch::is_unset")]
    pub channel_id: Patch<String>,
    #[serde(default, skip_serializing_if = "Patch::is_unset")]
    pub channel_name: Patch<String>,
    #[serde(default, skip_serializing_if = "Patch::is_unset")]
    pub width: Patch<f64>,
    #[serde(default, skip_serializing_if = "Patch::is_unset")]
    pub height: Patch<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MobileSettingsPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home: Option<HomeSettingsPatch>,
    #[serde(flatten)]
    pub extensions: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeSettingsPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dashboard: Option<DashboardSettingsPatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_friend_suggestions: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pinned_dm_channel_ids: Option<Vec<String>>,
    #[serde(flatten)]
    pub extensions: BTreeMap<String, serde_json::Value>,
}

// auth-service/src/utils/dashboardSettings.js: validateDashboardPatch.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DashboardSettingsPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub widgets: Option<Vec<DashboardWidget>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub todos: Option<Vec<DashboardTodo>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub links: Option<Vec<DashboardLink>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hide_task_widget: Option<bool>,
}

/// Zero-based grid row and exclusive right grid line for a left-edge resize.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidgetAnchor {
    pub columns: usize,
    pub row: usize,
    pub end: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DashboardWidget {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<WidgetAnchor>,
    pub id: String,
    pub width: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub palette: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub appearance: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub density: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_clock_face: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DashboardTodo {
    pub id: String,
    pub title: String,
    pub done: bool,
    pub due: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DashboardLink {
    pub id: String,
    pub title: String,
    pub url: String,
}
