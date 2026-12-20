use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ListGuildsResponseItem {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_verified: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub hide_offline: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub banner_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub permissions: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_owner: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_creator: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct JoinGuildResponse {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub message: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub application_required: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub application_pending: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub questions: Option<Vec<JoinGuildResponseQuestions>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct JoinGuildResponseQuestions {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub question: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub placeholder: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub required: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub position: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateGuildPayload {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub description: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_public: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_discoverable: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_community: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_primary: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateGuildPayload {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "crate::rest::settings_model::Patch::is_unset")]
    pub description: crate::rest::settings_model::Patch<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_public: Option<bool>,
    #[serde(default, skip_serializing_if = "crate::rest::settings_model::Patch::is_unset")]
    pub avatar_url: crate::rest::settings_model::Patch<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_discoverable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_community: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hide_offline: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_notification_level: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_channel_flags: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub afk_timeout: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub join_method: Option<String>,
    #[serde(default, skip_serializing_if = "crate::rest::settings_model::Patch::is_unset")]
    pub banner_url: crate::rest::settings_model::Patch<Option<String>>,
    #[serde(default, skip_serializing_if = "crate::rest::settings_model::Patch::is_unset")]
    pub splash_url: crate::rest::settings_model::Patch<Option<String>>,
    #[serde(default, skip_serializing_if = "crate::rest::settings_model::Patch::is_unset")]
    pub discovery_splash_url: crate::rest::settings_model::Patch<Option<String>>,
    #[serde(default, skip_serializing_if = "crate::rest::settings_model::Patch::is_unset")]
    pub vanity_url_code: crate::rest::settings_model::Patch<Option<String>>,
    #[serde(default, skip_serializing_if = "crate::rest::settings_model::Patch::is_unset")]
    pub system_channel_id: crate::rest::settings_model::Patch<Option<String>>,
    #[serde(default, skip_serializing_if = "crate::rest::settings_model::Patch::is_unset")]
    pub boost_channel_id: crate::rest::settings_model::Patch<Option<String>>,
    #[serde(default, skip_serializing_if = "crate::rest::settings_model::Patch::is_unset")]
    pub rules_channel_id: crate::rest::settings_model::Patch<Option<String>>,
    #[serde(default, skip_serializing_if = "crate::rest::settings_model::Patch::is_unset")]
    pub afk_channel_id: crate::rest::settings_model::Patch<Option<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetBannedMembersParams {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub limit: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetBannedMembersResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub banned_members: Vec<BannedMember>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub limit: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub offset: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub total: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BannedMember {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub user_id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<BannedMemberUser>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub banned_at: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub banned_reason: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub banned_by: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub banned_by_user: Option<BannedMemberUser>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BannedMemberUser {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub user_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub display_name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UnbanMemberResponse {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeleteGuildPayload {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub password: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub google_id_token: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub two_factor_code: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeleteGuildResponse {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub message: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub error: Option<String>,
    #[serde(
        rename = "requires2FA",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub requires2_fa: Option<bool>,
    #[serde(rename = "twoFactorMethod", default, skip_serializing_if = "Option::is_none")]
    pub two_factor_method: Option<DeleteGuildResponseTwoFactorMethod>,
}

/// One of: "app", "email".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DeleteGuildResponseTwoFactorMethod {
    #[serde(rename = "app")]
    App,
    #[serde(rename = "email")]
    Email,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RestorableGuildsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub guilds: Vec<RestorableGuild>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RestorableGuild {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub member_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub deleted_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub days_remaining: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RestoreGuildResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LeaveGuildResponse {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchGuildMembersOpts {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub exclude: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub include: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildMemberListItem {
    #[serde(deserialize_with = "crate::rest::lenient::string_or_empty")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub user_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string_or_empty")]
    pub username: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub display_name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub nickname: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub joined_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "member_roles")]
    pub roles: Option<Vec<GuildMemberListItemRoles>>,
    #[serde(
        rename = "isOwner",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_owner: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub presence_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "member_presence")]
    pub presence: Option<GuildMemberListItemPresence>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_timed_out: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_status: Option<GuildMemberListItemCustomStatus>,
}

/// The member list answers `presence` as the object of the web type or, flat, as just the status word.
fn member_presence<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<GuildMemberListItemPresence>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(match value {
        Value::Null => None,
        Value::String(status) => Some(GuildMemberListItemPresence { status, ..Default::default() }),
        other => serde_json::from_value(other).map_err(serde::de::Error::custom)?,
    })
}

/// Member lists carry role objects; older flat responses may carry only IDs.
fn member_roles<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<Vec<GuildMemberListItemRoles>>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    if value.is_null() { return Ok(None); }
    let rows = value.as_array().ok_or_else(|| serde::de::Error::custom("member roles must be an array"))?;
    rows.iter().map(|row| {
        if row.is_object() { serde_json::from_value(row.clone()).map_err(serde::de::Error::custom) }
        else { crate::wire::id(row).map(|id| GuildMemberListItemRoles { id: Some(id), ..Default::default() }).ok_or_else(|| serde::de::Error::custom("member role must be an object or ID")) }
    }).collect::<Result<Vec<_>, _>>().map(Some)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildMemberListItemRoles {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub color: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_primary: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub hoist: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub position: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildMemberListItemPresence {
    #[serde(deserialize_with = "crate::rest::lenient::string_or_empty")]
    pub status: String,
    #[serde(deserialize_with = "crate::rest::lenient::string_or_empty")]
    pub updated_at: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub epoch: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub mobile_online: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildMemberListItemCustomStatus {
    #[serde(deserialize_with = "crate::rest::lenient::string_or_empty")]
    pub text: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub emoji: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetGuildMembersOpts {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub force: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub exclude: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub include: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub cursor: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub flat: Option<bool>,
    #[serde(
        rename = "channelId",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub channel_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildMembersResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub page_info: GuildMembersResponsePageInfo,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub presence_groups: Vec<GuildMembersResponsePresenceGroups>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildMembersResponsePageInfo {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_next: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_prev: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub limit: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub next_cursor: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub prev_cursor: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildMembersResponsePresenceGroups {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub status: GuildMembersResponsePresenceGroupsStatus,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub count: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roles: Option<Vec<GuildMembersResponsePresenceGroupsRoles>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub members: Option<Vec<GuildMemberListItem>>,
}

/// One of: "online", "offline".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GuildMembersResponsePresenceGroupsStatus {
    #[serde(rename = "online")]
    Online,
    #[serde(rename = "offline")]
    Offline,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildMembersResponsePresenceGroupsRoles {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub role_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub role_name: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub role_position: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub role_color: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub count: Option<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub members: Vec<GuildMemberListItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildMembersFlatResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub page_info: GuildMembersFlatResponsePageInfo,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub members: Vec<GuildMemberListItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildMembersFlatResponsePageInfo {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_next: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_prev: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub limit: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub next_cursor: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub prev_cursor: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub total: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetGuildMembersResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_info: Option<GetGuildMembersResponsePageInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presence_groups: Option<Vec<GuildMembersResponsePresenceGroups>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub members: Option<Vec<GuildMemberListItem>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetGuildMembersResponsePageInfo {
    #[serde(deserialize_with = "crate::rest::lenient::int_or_zero")]
    pub bot_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_next: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_prev: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int_or_zero")]
    pub limit: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string_or_empty")]
    pub next_cursor: String,
    #[serde(deserialize_with = "crate::rest::lenient::int_or_zero")]
    pub offline_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int_or_zero")]
    pub online_count: i64,
    pub prev_cursor: serde_json::Value,
    #[serde(deserialize_with = "crate::rest::lenient::int_or_zero")]
    pub total: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildOwnerResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub owner_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub display_name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetGuildMemberDetailOpts {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub force: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildMemberDetail {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_profile: Option<ServerProfile>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub user_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub display_name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub banner_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub profile_theme: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub bio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pronouns: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roles: Option<Vec<GuildMemberDetailRoles>>,
    #[serde(
        rename = "isOwner",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_owner: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub guild_joined_at: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub account_created_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_direct_messages: Option<GuildMemberDetailAllowDirectMessages>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presence: Option<GuildMemberDetailPresence>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub status: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub updated_at: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_bot: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_booster: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub boosted_since: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_status: Option<GuildMemberDetailCustomStatus>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_timed_out: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildMemberDetailRoles {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub color: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_primary: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub hoist: Option<bool>,
}

/// One of: "none", "friends".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GuildMemberDetailAllowDirectMessages {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "friends")]
    Friends,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildMemberDetailPresence {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub status: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub updated_at: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub epoch: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub mobile_online: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildMemberDetailCustomStatus {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub text: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub emoji: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetMemberEffectivePermissionsOpts {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub force: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MemberEffectivePermissions {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub permissions: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permission_names: Option<Vec<String>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_owner: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub owner_bypass: Option<bool>,
    #[serde(
        rename = "isOwnerPerm",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_owner_perm: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub member_id: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildGeneralSettings {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub description: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub banner_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub splash_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub discovery_splash_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_public: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_discoverable: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub hide_offline: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub default_notification_level: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_community: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub join_method: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub system_channel_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub boost_channel_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub system_channel_flags: Option<i64>,
    pub vanity_url_code: serde_json::Value,
    pub rules_channel_id: serde_json::Value,
    pub primary_category_id: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<serde_json::Value>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateGuildThemeResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub data: UpdateGuildThemeResponseData,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateGuildThemeResponseData {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub theme_config: crate::rest::stores::guild_details_store::GuildThemeConfig,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeleteGuildThemeResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Role {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unicode_emoji: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub color: i64,
    #[serde(rename = "colorHex", default, deserialize_with = "crate::rest::lenient::string")]
    pub color_hex: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub position: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub permissions: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub permission_names: Vec<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub hoist: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub mentionable: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_default: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_primary: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetGuildRolesResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub roles: Vec<GetGuildRolesResponseRolesItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetGuildRolesResponseRolesItem {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unicode_emoji: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub managed: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub permission_names: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub permissions: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub color: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub hoist: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_default: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_primary: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub mentionable: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub position: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateRolePayload {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unicode_emoji: Option<String>,
    #[serde(skip)]
    pub icon: Option<crate::rest::Upload>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub color: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub permissions: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub position: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub hoist: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub mentionable: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_default: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_primary: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateRolePayload {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unicode_emoji: Option<String>,
    #[serde(skip)]
    pub icon: Option<crate::rest::Upload>,
    // community-service/internal/guild/handlers/roles.go: UpdateGuildRole.
    // Absent fields must stay absent: false and zero are meaningful PATCH values.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permissions: Option<i64>,
    // Kept for React's Partial<CreateRolePayload>; changing position uses update_role_position.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hoist: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mentionable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_default: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_primary: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeleteGuildRoleResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReorderGuildRolesPayload {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub role_updates: Vec<ReorderGuildRolesPayloadRoleUpdates>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReorderGuildRolesPayloadRoleUpdates {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub role_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub position: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RoleMembersResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub data: Vec<RoleMember>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub page: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub per_page: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total_pages: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_next: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_prev: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RoleMember {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub user_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub display_name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roles: Option<Vec<RoleMemberRoles>>,
    #[serde(rename = "isOwner", default, deserialize_with = "crate::rest::lenient::bool")]
    pub is_owner: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RoleMemberRoles {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub color: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_primary: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub hoist: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AssignRoleToMembersResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoveRoleFromMembersResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BulkKickResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total_users: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub successful: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub failed: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub results: Vec<BulkKickResponseResults>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BulkKickResponseResults {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub user_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TimeoutPayload {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub until: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TimeoutMemberResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TimeoutClearPayload {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ClearMemberTimeoutResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BanPayload {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub delete_message_seconds: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub user_id: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub username: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub reason: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub until: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BanMemberResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ListPublicGuildsOpts {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub limit: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub cursor: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub query: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PublicGuildsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub data: Vec<PublicGuild>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total_guilds: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub page_info: PublicGuildsResponsePageInfo,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PublicGuild {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub description: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub banner_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub member_count: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub online_count: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_verified: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_creator: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PublicGuildsResponsePageInfo {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_next: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_prev: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub limit: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub next_cursor: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub prev_cursor: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateItemPositionRequest {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub prev_item_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub next_item_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub folder_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateItemPositionResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub item: GuildListItemResponse,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub deleted_folder_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildListItemResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub r#type: GuildListItemResponseType,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub position: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub guild_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub folder_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub color: Option<i64>,
}

/// One of: "guild", "folder".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GuildListItemResponseType {
    #[serde(rename = "guild")]
    Guild,
    #[serde(rename = "folder")]
    Folder,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateFolderRequest {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub color: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub prev_item_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub next_item_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateFolderRequest {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub color: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetMutualGuildsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub mutual_guilds: Vec<MutualGuildItem>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub page: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub per_page: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MutualGuildItem {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub banner_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_verified: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub member_count: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerProfile {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile_theme: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub nickname: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub banner_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub bio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pronouns: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub flags: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetServerProfileResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub user_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub display_name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub banner_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub profile_theme: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub bio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pronouns: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roles: Option<Vec<GuildMemberDetailRoles>>,
    #[serde(
        rename = "isOwner",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_owner: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub guild_joined_at: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub account_created_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_direct_messages: Option<GuildMemberDetailAllowDirectMessages>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presence: Option<GuildMemberDetailPresence>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub status: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub updated_at: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_bot: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_booster: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub boosted_since: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_status: Option<GuildMemberDetailCustomStatus>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_timed_out: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_profile: Option<ServerProfile>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateServerProfilePayload {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile_theme: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub nickname: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<crate::rest::Upload>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub banner: Option<crate::rest::Upload>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub banner_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub bio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pronouns: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerProfileResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub server_profile: ServerProfile,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeleteServerProfileResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApplicationQuestion {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub question: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub placeholder: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub position: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub required: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetApplicationQuestionsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub questions: Vec<ApplicationQuestion>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateApplicationQuestionData {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub question: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub required: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub position: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub placeholder: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetGuildApplicationsOpts {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub status: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub limit: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetGuildApplicationsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub applications: Vec<GuildApplication>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub limit: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildApplication {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub user_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub status: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub answers: Vec<GuildApplicationAnswer>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub reviewed_by: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub reviewed_at: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub rejection_reason: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildApplicationAnswer {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub question_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub question: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub answer: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApproveApplicationResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub member: GuildMemberRow,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub pending_total: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RejectApplicationResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub pending_total: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApplyToGuildAnswers {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub question_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub question: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub answer: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApplyToGuildResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub application: GuildApplication,
}

/// `GET /api/v1/guilds`
pub fn list_guilds(api: &AppApi) -> Result<Vec<ListGuildsResponseItem>, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body("guilds.listGuilds#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}`
pub fn get_guild(api: &AppApi, guild_id: &str) -> Result<Guild, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body("guilds.getGuild#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/join`
pub fn join_guild(api: &AppApi, guild_id: &str) -> Result<JoinGuildResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body("guilds.joinGuild#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/guilds`
pub fn create_guild(api: &AppApi, payload: &CreateGuildPayload) -> Result<CreateGuildResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("guilds.createGuild#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `PATCH /api/v1/guilds/{guildId}/update/general`
pub fn update_guild(api: &AppApi, guild_id: &str, payload: &UpdateGuildPayload) -> Result<Guild, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("guilds.updateGuild#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/members/banned`
pub fn get_banned_members(
    api: &AppApi,
    guild_id: &str,
    params: Option<&GetBannedMembersParams>,
) -> Result<GetBannedMembersResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    if let Some(value) = params {
        args.insert("params".into(), to_json(&value));
    }
    let response = api.execute_args_body("guilds.getBannedMembers#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/members/{userId}/unban`
pub fn unban_member(
    api: &AppApi,
    guild_id: &str,
    user_id: i64,
    reason: Option<&str>,
) -> Result<UnbanMemberResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("userId".into(), to_json(&user_id));
    if let Some(value) = reason {
        args.insert("reason".into(), to_json(&value));
    }
    let response = api.execute_args_body("guilds.unbanMember#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `DELETE /api/v1/guilds/{guildId}`
pub fn delete_guild(
    api: &AppApi,
    guild_id: &str,
    payload: &DeleteGuildPayload,
) -> Result<DeleteGuildResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("guilds.deleteGuild#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/guilds/restorable`
pub fn get_restorable_guilds(api: &AppApi) -> Result<RestorableGuildsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "guilds.getRestorableGuilds#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/restore`
pub fn restore_guild(api: &AppApi, guild_id: &str) -> Result<RestoreGuildResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body("guilds.restoreGuild#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/leave`
pub fn leave_guild(api: &AppApi, guild_id: &str) -> Result<LeaveGuildResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body("guilds.leaveGuild#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/members/search`
pub fn search_guild_members(
    api: &AppApi,
    guild_id: &str,
    query: &str,
    opts: Option<&SearchGuildMembersOpts>,
) -> Result<Vec<GuildMemberListItem>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("query".into(), to_json(&query));
    if let Some(value) = opts {
        args.insert("opts".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "guilds.searchGuildMembers#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    let raw: Value = response.json()?;
    let members = if raw.is_array() { raw } else {
        raw.get("members").filter(|v| v.is_array()).or_else(|| raw.get("data").filter(|v| v.is_array())).cloned().unwrap_or_else(|| Value::Array(Vec::new()))
    };
    serde_json::from_value(members).map_err(|error| ApiError::local(error.to_string()))
}

/// `GET /api/v1/guilds/{guildId}/members/channel/{opts?.channelId}`
pub fn get_guild_members(
    api: &AppApi,
    guild_id: &str,
    opts: Option<&GetGuildMembersOpts>,
) -> Result<GetGuildMembersResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    if let Some(value) = opts {
        args.insert("opts".into(), to_json(&value));
    }
    let response = api.execute_args_body("guilds.getGuildMembers#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/owner`
pub fn get_guild_owner(api: &AppApi, guild_id: &str) -> Result<GuildOwnerResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body("guilds.getGuildOwner#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/members/{userId}`
pub fn get_guild_member_detail(
    api: &AppApi,
    guild_id: &str,
    user_id: &str,
    opts: Option<&GetGuildMemberDetailOpts>,
) -> Result<GuildMemberDetail, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("userId".into(), to_json(&user_id));
    if let Some(value) = opts {
        args.insert("opts".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "guilds.getGuildMemberDetail#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/members/{userId}/permissions`
pub fn get_member_effective_permissions(
    api: &AppApi,
    guild_id: &str,
    user_id: &str,
    opts: Option<&GetMemberEffectivePermissionsOpts>,
) -> Result<MemberEffectivePermissions, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("userId".into(), to_json(&user_id));
    if let Some(value) = opts {
        args.insert("opts".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "guilds.getMemberEffectivePermissions#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/settings/general`
pub fn get_guild_general_settings(api: &AppApi, guild_id: &str) -> Result<GuildGeneralSettings, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body(
        "guilds.getGuildGeneralSettings#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/guilds/{guildId}/update/general`
pub fn update_general_settings(
    api: &AppApi,
    guild_id: &str,
    form_data: &crate::rest::Multipart,
) -> Result<Value, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body(
        "guilds.updateGeneralSettings#1",
        &Value::Object(args),
        Target::Gateway,
        Some(form_data.body()),
    )?;
    response.json()
}

/// `PATCH /api/v1/guilds/{guildId}/update/general`
pub fn update_general_settings_json(
    api: &AppApi,
    guild_id: &str,
    data: &std::collections::HashMap<String, serde_json::Value>,
) -> Result<Value, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "guilds.updateGeneralSettingsJSON#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/guilds/{guildId}/theme`
pub fn update_guild_theme(
    api: &AppApi,
    guild_id: &str,
    theme: &crate::rest::stores::guild_details_store::GuildThemeConfig,
) -> Result<UpdateGuildThemeResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("theme".into(), to_json(&theme));
    let response = api.execute_args_body("guilds.updateGuildTheme#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `DELETE /api/v1/guilds/{guildId}/theme`
pub fn delete_guild_theme(api: &AppApi, guild_id: &str) -> Result<DeleteGuildThemeResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body("guilds.deleteGuildTheme#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/roles`
pub fn get_guild_roles(api: &AppApi, guild_id: &str) -> Result<GetGuildRolesResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body("guilds.getGuildRoles#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/roles`
pub fn create_guild_role(api: &AppApi, guild_id: &str, payload: &CreateRolePayload) -> Result<RoleResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("payload".into(), to_json(&payload));
    let body = payload.icon.as_ref().map(|file| crate::rest::Multipart::new()
        .text("payload", args["payload"].to_string()).file("icon", file.clone()).body());
    let response = api.execute_args_body("guilds.createGuildRole#1", &Value::Object(args), Target::Gateway, body)?;
    response.json()
}

/// `PATCH /api/v1/guilds/{guildId}/roles/{roleId}`
pub fn update_guild_role(
    api: &AppApi,
    guild_id: &str,
    role_id: &str,
    payload: &UpdateRolePayload,
) -> Result<RoleResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("roleId".into(), to_json(&role_id));
    args.insert("payload".into(), to_json(&payload));
    let body = payload.icon.as_ref().map(|file| crate::rest::Multipart::new()
        .text("payload", args["payload"].to_string()).file("icon", file.clone()).body());
    let response = api.execute_args_body("guilds.updateGuildRole#1", &Value::Object(args), Target::Gateway, body)?;
    response.json()
}

/// `DELETE /api/v1/guilds/{guildId}/roles/{roleId}`
pub fn delete_guild_role(api: &AppApi, guild_id: &str, role_id: &str) -> Result<DeleteGuildRoleResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("roleId".into(), to_json(&role_id));
    let response = api.execute_args_body("guilds.deleteGuildRole#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `PATCH /api/v1/guilds/{guildId}/roles/{roleId}/position`
pub fn update_role_position(api: &AppApi, guild_id: &str, role_id: &str, position: i64) -> Result<Vec<Role>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("roleId".into(), to_json(&role_id));
    args.insert("position".into(), to_json(&position));
    let response = api.execute_args_body(
        "guilds.updateRolePosition#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/guilds/{guildId}/roles`
pub fn reorder_guild_roles(
    api: &AppApi,
    guild_id: &str,
    payload: &ReorderGuildRolesPayload,
) -> Result<ReorderRolesResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "guilds.reorderGuildRoles#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/roles/{roleId}/members`
pub fn get_members_by_role(
    api: &AppApi,
    guild_id: &str,
    role_id: &str,
    page: Option<i64>,
    per_page: Option<i64>,
) -> Result<RoleMembersResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("roleId".into(), to_json(&role_id));
    if let Some(value) = page {
        args.insert("page".into(), to_json(&value));
    }
    if let Some(value) = per_page {
        args.insert("perPage".into(), to_json(&value));
    }
    let response = api.execute_args_body("guilds.getMembersByRole#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `PUT /api/v1/guilds/{guildId}/members/roles/assign`
pub fn assign_role_to_members(
    api: &AppApi,
    guild_id: &str,
    role_id: &str,
    user_ids: &[i64],
) -> Result<AssignRoleToMembersResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("roleId".into(), to_json(&role_id));
    args.insert("userIds".into(), to_json(&user_ids));
    let response = api.execute_args_body(
        "guilds.assignRoleToMembers#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/guilds/{guildId}/members/roles/remove`
pub fn remove_role_from_members(
    api: &AppApi,
    guild_id: &str,
    role_id: &str,
    user_ids: &[i64],
) -> Result<RemoveRoleFromMembersResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("roleId".into(), to_json(&role_id));
    args.insert("userIds".into(), to_json(&user_ids));
    let response = api.execute_args_body(
        "guilds.removeRoleFromMembers#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/members/kick`
pub fn bulk_kick_members(api: &AppApi, guild_id: &str, user_ids: &[String]) -> Result<BulkKickResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("userIds".into(), to_json(&user_ids));
    let response = api.execute_args_body("guilds.bulkKickMembers#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/members/{userId}/timeout`
pub fn timeout_member(
    api: &AppApi,
    guild_id: &str,
    user_id: &str,
    payload: &TimeoutPayload,
) -> Result<TimeoutMemberResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("userId".into(), to_json(&user_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("guilds.timeoutMember#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/members/{userId}/timeout/clear`
pub fn clear_member_timeout(
    api: &AppApi,
    guild_id: &str,
    user_id: &str,
    payload: Option<&TimeoutClearPayload>,
) -> Result<ClearMemberTimeoutResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("userId".into(), to_json(&user_id));
    if let Some(value) = payload {
        args.insert("payload".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "guilds.clearMemberTimeout#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/members/ban`
pub fn ban_member(api: &AppApi, guild_id: &str, payload: &BanPayload) -> Result<BanMemberResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("guilds.banMember#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/guilds/public`
pub fn list_public_guilds(api: &AppApi, opts: Option<&ListPublicGuildsOpts>) -> Result<PublicGuildsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = opts {
        args.insert("opts".into(), to_json(&value));
    }
    let response = api.execute_args_body("guilds.listPublicGuilds#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `PATCH /api/v1/users/@me/guild-list/{itemId}/position`
pub fn update_item_position(
    api: &AppApi,
    item_id: &str,
    payload: &UpdateItemPositionRequest,
) -> Result<UpdateItemPositionResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("itemId".into(), to_json(&item_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "guilds.updateItemPosition#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/users/@me/guild-folders`
pub fn create_guild_folder(api: &AppApi, payload: &CreateFolderRequest) -> Result<GuildListItemResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "guilds.createGuildFolder#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/users/@me/guild-folders/{folderId}`
pub fn update_guild_folder(
    api: &AppApi,
    folder_id: &str,
    payload: &UpdateFolderRequest,
) -> Result<GuildListItemResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("folderId".into(), to_json(&folder_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "guilds.updateGuildFolder#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/users/{userId}/mutual-guilds`
pub fn get_mutual_guilds(api: &AppApi, user_id: i64) -> Result<GetMutualGuildsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("userId".into(), to_json(&user_id));
    let response = api.execute_args_body("guilds.getMutualGuilds#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `DELETE /api/v1/users/@me/guild-folders/{folderId}`
pub fn delete_guild_folder(api: &AppApi, folder_id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("folderId".into(), to_json(&folder_id));
    let response = api.execute_args_body(
        "guilds.deleteGuildFolder#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `GET /api/v1/guilds/{guildId}/members/{userId}`
pub fn get_server_profile(api: &AppApi, guild_id: &str, user_id: &str) -> Result<GetServerProfileResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("userId".into(), to_json(&user_id));
    let response = api.execute_args_body("guilds.getServerProfile#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `PATCH /api/v1/guilds/{guildId}/members/{userId}/profile`
pub fn update_server_profile(
    api: &AppApi,
    guild_id: &str,
    user_id: &str,
    data: &UpdateServerProfilePayload,
) -> Result<ServerProfileResponse, ApiError> {
    let form = crate::rest::Multipart::new()
        .optional_text("nickname", data.nickname.as_ref())
        .optional_text("profile_theme", data.profile_theme.as_ref())
        .optional_text("bio", data.bio.as_ref())
        .optional_text("pronouns", data.pronouns.as_ref())
        .optional_file("avatar", data.avatar.as_ref())
        .optional_file("banner", data.banner.as_ref())
        .optional_text("avatar_url", data.avatar_url.as_ref().filter(|_| data.avatar.is_none()))
        .optional_text("banner_url", data.banner_url.as_ref().filter(|_| data.banner.is_none()));
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("userId".into(), to_json(&user_id));
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "guilds.updateServerProfile#1",
        &Value::Object(args),
        Target::Gateway,
        Some(form.body()),
    )?;
    response.json()
}

/// `DELETE /api/v1/guilds/{guildId}/members/{userId}/profile`
pub fn delete_server_profile(
    api: &AppApi,
    guild_id: &str,
    user_id: &str,
) -> Result<DeleteServerProfileResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("userId".into(), to_json(&user_id));
    let response = api.execute_args_body(
        "guilds.deleteServerProfile#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/application-questions`
pub fn get_application_questions(api: &AppApi, guild_id: &str) -> Result<GetApplicationQuestionsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body(
        "guilds.getApplicationQuestions#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/application-questions`
pub fn create_application_question(
    api: &AppApi,
    guild_id: &str,
    question: &str,
    required: Option<bool>,
    placeholder: Option<&str>,
) -> Result<ApplicationQuestion, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("question".into(), to_json(&question));
    if let Some(value) = required {
        args.insert("required".into(), to_json(&value));
    }
    if let Some(value) = placeholder {
        args.insert("placeholder".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "guilds.createApplicationQuestion#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PUT /api/v1/guilds/{guildId}/application-questions/{questionId}`
pub fn update_application_question(
    api: &AppApi,
    guild_id: &str,
    question_id: &str,
    data: &UpdateApplicationQuestionData,
) -> Result<ApplicationQuestion, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("questionId".into(), to_json(&question_id));
    args.insert("data".into(), to_json(&data));
    let response = api.execute_args_body(
        "guilds.updateApplicationQuestion#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/guilds/{guildId}/application-questions/{questionId}`
pub fn delete_application_question(api: &AppApi, guild_id: &str, question_id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("questionId".into(), to_json(&question_id));
    let response = api.execute_args_body(
        "guilds.deleteApplicationQuestion#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `GET /api/v1/guilds/{guildId}/applications`
pub fn get_guild_applications(
    api: &AppApi,
    guild_id: &str,
    opts: Option<&GetGuildApplicationsOpts>,
) -> Result<GetGuildApplicationsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    if let Some(value) = opts {
        args.insert("opts".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "guilds.getGuildApplications#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/applications/{appId}/approve`
pub fn approve_application(api: &AppApi, guild_id: &str, app_id: &str) -> Result<ApproveApplicationResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("appId".into(), to_json(&app_id));
    let response = api.execute_args_body(
        "guilds.approveApplication#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/applications/{appId}/reject`
pub fn reject_application(
    api: &AppApi,
    guild_id: &str,
    app_id: &str,
    reason: Option<&str>,
) -> Result<RejectApplicationResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("appId".into(), to_json(&app_id));
    if let Some(value) = reason {
        args.insert("reason".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "guilds.rejectApplication#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/apply`
pub fn apply_to_guild(
    api: &AppApi,
    guild_id: &str,
    answers: &[ApplyToGuildAnswers],
) -> Result<ApplyToGuildResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("answers".into(), to_json(&answers));
    let response = api.execute_args_body("guilds.applyToGuild#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// community-service `models.GuildResponse` (`GET /guilds/:id`, and `guild` of the create answer).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Guild {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub description: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub avatar_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub banner_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub owner_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_public: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_verified: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub verification_level: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub explicit_content_filter: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub default_notification_level: i64,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub vanity_url_code: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub splash_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub discovery_splash_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_community: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_discoverable: bool,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub preferred_locale: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub system_channel_id: Option<String>,
    #[serde(default, deserialize_with = "crate::rest::lenient::opt_string")]
    pub boost_channel_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub rules_channel_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub public_updates_channel_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub afk_channel_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub afk_timeout: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub system_channel_flags: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub widget_enabled: bool,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub widget_channel_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub member_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub online_count: i64,
    /// Free-form settings object (channels, rules, prompts); null becomes an empty map.
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub welcome_screen: serde_json::Map<String, serde_json::Value>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub membership_screening: serde_json::Map<String, serde_json::Value>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub features: Vec<String>,
}

/// `POST /guilds`: `c.JSON(201, gin.H{"guild": ToGuildResponse(guild)})`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CreateGuildResponse {
    pub guild: Guild,
}

/// `PUT /guilds/:id/ownership` (`TransferGuildOwnership`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TransferOwnershipResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub previous_owner_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub new_owner_id: String,
}

/// `PATCH /guilds/:id/roles` (`ReorderRolePositions`): `{ success: true, message }`.
pub type ReorderRolesResponse = crate::rest::Ack;

/// community-service `models.GuildMember` as the application approval returns it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuildMemberRow {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub user_id: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub application_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_bot: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub added_by_user_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub user_metadata: serde_json::Map<String, serde_json::Value>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub joined_at: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub timeout_until: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub timeout_reason: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub timed_out_by: Option<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub server_profile: serde_json::Map<String, serde_json::Value>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub server_profile_flags: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_booster: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub boosted_since: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_owner: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub premium_since: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub communication_disabled_until: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub permissions: Option<i64>,
}

/// The role as `RoleHandler.CreateGuildRole / UpdateGuildRole` return it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RoleSaved {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unicode_emoji: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub color: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub position: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub permissions: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub permission_names: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub hoist: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub mentionable: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_default: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_primary: bool,
}

/// `RoleHandler.CreateGuildRole / UpdateGuildRole`: `{ role }`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RoleResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub role: RoleSaved,
}
