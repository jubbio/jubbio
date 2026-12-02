use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppContext {
    #[serde(rename = "initialRoom", default, skip_serializing_if = "Option::is_none")]
    pub initial_room: Option<AppContextInitialRoom>,
    #[serde(rename = "applicationId", default, deserialize_with = "crate::rest::lenient::string")]
    pub application_id: String,
    #[serde(
        rename = "applicationVersion",
        default,
        deserialize_with = "crate::rest::lenient::string"
    )]
    pub application_version: String,
    #[serde(
        rename = "installationId",
        default,
        deserialize_with = "crate::rest::lenient::string"
    )]
    pub installation_id: String,
    #[serde(rename = "guildId", default, deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(rename = "channelId", default, deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub user: AppContextUser,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub capabilities: Vec<AppCapability>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub locale: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub permissions: AppContextPermissions,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub theme: AppContextTheme,
    #[serde(rename = "themeColors", default, skip_serializing_if = "Option::is_none")]
    pub theme_colors: Option<std::collections::HashMap<String, String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppContextInitialRoom {
    #[serde(rename = "roomId", default, deserialize_with = "crate::rest::lenient::string")]
    pub room_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub role: AppContextInitialRoomRole,
}

/// One of: "player", "spectator".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AppContextInitialRoomRole {
    #[serde(rename = "player")]
    Player,
    #[serde(rename = "spectator")]
    Spectator,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppContextUser {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(rename = "displayName", default, deserialize_with = "crate::rest::lenient::string")]
    pub display_name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub username: Option<String>,
    #[serde(
        rename = "avatarUrl",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
}

/// One of: "rooms", "documents", "notifications", "jobs", "voice".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AppCapabilityKind {
    #[serde(rename = "rooms")]
    Rooms,
    #[serde(rename = "documents")]
    Documents,
    #[serde(rename = "notifications")]
    Notifications,
    #[serde(rename = "jobs")]
    Jobs,
    #[serde(rename = "voice")]
    Voice,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

pub type AppCapability = AppCapabilityKind;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppContextPermissions {
    #[serde(rename = "canUse", default, deserialize_with = "crate::rest::lenient::bool")]
    pub can_use: bool,
    #[serde(rename = "canManage", default, deserialize_with = "crate::rest::lenient::bool")]
    pub can_manage: bool,
}

/// One of: "dark", "light".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AppContextTheme {
    #[serde(rename = "dark")]
    Dark,
    #[serde(rename = "light")]
    Light,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppManifest {
    #[serde(rename = "schemaVersion", deserialize_with = "crate::rest::lenient::int")]
    pub schema_version: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub version: String,
    #[serde(rename = "entryPoint", deserialize_with = "crate::rest::lenient::string")]
    pub entry_point: String,
    pub capabilities: Vec<AppCapability>,
    pub room: AppManifestRoom,
    pub backend: AppManifestBackend,
    #[serde(rename = "networkOrigins")]
    pub network_origins: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppManifestRoom {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub kind: ItemRoomKind,
    #[serde(rename = "maxParticipants", deserialize_with = "crate::rest::lenient::int")]
    pub max_participants: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub spectators: bool,
}

/// One of: "workspace", "turn_based", "realtime".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemRoomKind {
    #[serde(rename = "workspace")]
    Workspace,
    #[serde(rename = "turn_based")]
    TurnBased,
    #[serde(rename = "realtime")]
    Realtime,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppManifestBackend {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub mode: AppManifestBackendMode,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub endpoint: Option<String>,
}

/// One of: "managed", "external".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AppManifestBackendMode {
    #[serde(rename = "managed")]
    Managed,
    #[serde(rename = "external")]
    External,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}
