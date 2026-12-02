use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuditLogListParams {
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<ItemAuditLogAction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_type: Option<ItemAuditLogTargetType>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub actor_id: Option<String>,
}

/// One of: "guild_create", "guild_update", "guild_delete", "ownership_transfer", "member_kick", "member_ban", "member_unban", "member_timeout", "member_timeout_clear", "member_bulk_kick", "role_create", "role_update", "role_delete", "role_assign", "role_remove", "role_bulk_assign", "role_bulk_remove", "channel_create", "channel_update", "channel_delete", "channel_position_update", "channel_position_bulk", "category_create", "category_update", "category_delete", "category_position_update", "category_position_bulk", "permission_overwrite_create", "permission_overwrite_update", "permission_overwrite_delete", "permission_overwrite_bulk", "category_permission_create", "category_permission_update", "category_permission_delete", "category_permission_bulk", "invite_create", "invite_update", "invite_delete", "webhook_create", "webhook_update", "webhook_delete", "emoji_create", "emoji_update", "emoji_delete", "forum_post_archive", "forum_post_unarchive", "permission_update".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemAuditLogAction {
    #[serde(rename = "guild_create")]
    GuildCreate,
    #[serde(rename = "guild_update")]
    GuildUpdate,
    #[serde(rename = "guild_delete")]
    GuildDelete,
    #[serde(rename = "ownership_transfer")]
    OwnershipTransfer,
    #[serde(rename = "member_kick")]
    MemberKick,
    #[serde(rename = "member_ban")]
    MemberBan,
    #[serde(rename = "member_unban")]
    MemberUnban,
    #[serde(rename = "member_timeout")]
    MemberTimeout,
    #[serde(rename = "member_timeout_clear")]
    MemberTimeoutClear,
    #[serde(rename = "member_bulk_kick")]
    MemberBulkKick,
    #[serde(rename = "role_create")]
    RoleCreate,
    #[serde(rename = "role_update")]
    RoleUpdate,
    #[serde(rename = "role_delete")]
    RoleDelete,
    #[serde(rename = "role_assign")]
    RoleAssign,
    #[serde(rename = "role_remove")]
    RoleRemove,
    #[serde(rename = "role_bulk_assign")]
    RoleBulkAssign,
    #[serde(rename = "role_bulk_remove")]
    RoleBulkRemove,
    #[serde(rename = "channel_create")]
    ChannelCreate,
    #[serde(rename = "channel_update")]
    ChannelUpdate,
    #[serde(rename = "channel_delete")]
    ChannelDelete,
    #[serde(rename = "channel_position_update")]
    ChannelPositionUpdate,
    #[serde(rename = "channel_position_bulk")]
    ChannelPositionBulk,
    #[serde(rename = "category_create")]
    CategoryCreate,
    #[serde(rename = "category_update")]
    CategoryUpdate,
    #[serde(rename = "category_delete")]
    CategoryDelete,
    #[serde(rename = "category_position_update")]
    CategoryPositionUpdate,
    #[serde(rename = "category_position_bulk")]
    CategoryPositionBulk,
    #[serde(rename = "permission_overwrite_create")]
    PermissionOverwriteCreate,
    #[serde(rename = "permission_overwrite_update")]
    PermissionOverwriteUpdate,
    #[serde(rename = "permission_overwrite_delete")]
    PermissionOverwriteDelete,
    #[serde(rename = "permission_overwrite_bulk")]
    PermissionOverwriteBulk,
    #[serde(rename = "category_permission_create")]
    CategoryPermissionCreate,
    #[serde(rename = "category_permission_update")]
    CategoryPermissionUpdate,
    #[serde(rename = "category_permission_delete")]
    CategoryPermissionDelete,
    #[serde(rename = "category_permission_bulk")]
    CategoryPermissionBulk,
    #[serde(rename = "invite_create")]
    InviteCreate,
    #[serde(rename = "invite_update")]
    InviteUpdate,
    #[serde(rename = "invite_delete")]
    InviteDelete,
    #[serde(rename = "webhook_create")]
    WebhookCreate,
    #[serde(rename = "webhook_update")]
    WebhookUpdate,
    #[serde(rename = "webhook_delete")]
    WebhookDelete,
    #[serde(rename = "emoji_create")]
    EmojiCreate,
    #[serde(rename = "emoji_update")]
    EmojiUpdate,
    #[serde(rename = "emoji_delete")]
    EmojiDelete,
    #[serde(rename = "forum_post_archive")]
    ForumPostArchive,
    #[serde(rename = "forum_post_unarchive")]
    ForumPostUnarchive,
    #[serde(rename = "permission_update")]
    PermissionUpdate,

    #[serde(rename = "forum_post_status")]
    ForumPostStatus,
    #[serde(rename = "forum_post_pin")]
    ForumPostPin,
    #[serde(rename = "forum_post_lock")]
    ForumPostLock,
    #[serde(rename = "forum_tag_create")]
    ForumTagCreate,
    #[serde(rename = "forum_tag_update")]
    ForumTagUpdate,
    #[serde(rename = "forum_tag_delete")]
    ForumTagDelete,
    #[serde(rename = "forum_settings_update")]
    ForumSettingsUpdate,
    #[serde(rename = "soundboard_create")]
    SoundboardCreate,
    #[serde(rename = "soundboard_update")]
    SoundboardUpdate,
    #[serde(rename = "soundboard_delete")]
    SoundboardDelete,
    #[serde(rename = "application_question_create")]
    ApplicationQuestionCreate,
    #[serde(rename = "application_question_update")]
    ApplicationQuestionUpdate,
    #[serde(rename = "application_question_delete")]
    ApplicationQuestionDelete,
    #[serde(rename = "onboarding_draft_save")]
    OnboardingDraftSave,
    #[serde(rename = "onboarding_asset_upload")]
    OnboardingAssetUpload,
    #[serde(rename = "creator_settings_update")]
    CreatorSettingsUpdate,
    #[serde(rename = "creator_go_live")]
    CreatorGoLive,
    #[serde(rename = "creator_go_offline")]
    CreatorGoOffline,
    #[serde(rename = "role_reorder")]
    RoleReorder,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

/// One of: "member", "role", "channel", "guild", "invite", "webhook", "category", "emoji", "forum_post".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemAuditLogTargetType {
    #[serde(rename = "member")]
    Member,
    #[serde(rename = "role")]
    Role,
    #[serde(rename = "channel")]
    Channel,
    #[serde(rename = "guild")]
    Guild,
    #[serde(rename = "invite")]
    Invite,
    #[serde(rename = "webhook")]
    Webhook,
    #[serde(rename = "category")]
    Category,
    #[serde(rename = "emoji")]
    Emoji,
    #[serde(rename = "forum_post")]
    ForumPost,

    #[serde(rename = "soundboard")]
    Soundboard,
    #[serde(rename = "forum_tag")]
    ForumTag,
    #[serde(rename = "application_question")]
    ApplicationQuestion,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuditLogListResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub audit_logs: Vec<AuditLogEntry>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub pagination: AuditLogListResponsePagination,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuditLogEntry {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub guild_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub actor: AuditLogActor,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<AuditLogTarget>,
    /// The wire value as sent (the web's union grows faster than this client's enums).
    #[serde(deserialize_with = "crate::rest::lenient::string_or_empty")]
    pub target_type: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub target_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string_or_empty")]
    pub action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changes: Option<std::collections::HashMap<String, serde_json::Value>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub reason: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuditLogActor {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuditLogTarget {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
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
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuditLogListResponsePagination {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub limit: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub offset: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub count: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuditLogDetailResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub audit_log: AuditLogEntry,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PermissionAuditLogParams {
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
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub permission_type: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub target_type: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub escalation_check: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PermissionAuditLogResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub permission_audit_logs: Vec<PermissionAuditLogEntry>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub pagination: PermissionAuditLogResponsePagination,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PermissionAuditLogEntry {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub guild_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub actor_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub target_type: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub target_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub permission_type: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub old_permissions: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub new_permissions: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub change_reason: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub escalation_check: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PermissionAuditLogResponsePagination {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub limit: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub offset: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub count: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SecurityAuditLogParams {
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severity: Option<ItemSecuritySeverity>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub event_type: Option<String>,
}

/// One of: "info", "warning", "error", "critical".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemSecuritySeverity {
    #[serde(rename = "info")]
    Info,
    #[serde(rename = "warning")]
    Warning,
    #[serde(rename = "error")]
    Error,
    #[serde(rename = "critical")]
    Critical,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SecurityAuditLogResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub security_audit_logs: Vec<SecurityAuditLogEntry>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub pagination: SecurityAuditLogResponsePagination,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SecurityAuditLogEntry {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub guild_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub actor_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub event_type: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub severity: ItemSecuritySeverity,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<std::collections::HashMap<String, serde_json::Value>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub ip_address: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SecurityAuditLogResponsePagination {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub limit: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub offset: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub count: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuditLogSummaryResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub audit_summary: AuditLogSummaryResponseAuditSummary,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuditLogSummaryResponseAuditSummary {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total_audit_entries: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub permission_changes: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub security_events: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub escalation_attempts: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub last_audit_entry: Option<String>,
}

/// `GET /api/v1/guilds/{guildId}/audit-logs`
pub fn get_audit_logs(
    api: &AppApi,
    guild_id: &str,
    params: Option<&AuditLogListParams>,
) -> Result<AuditLogListResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    if let Some(value) = params {
        args.insert("params".into(), to_json(&value));
    }
    let response = api.execute_args_body("auditLog.getAuditLogs#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/audit-logs/{entryId}`
pub fn get_audit_log_detail(api: &AppApi, guild_id: &str, entry_id: &str) -> Result<AuditLogDetailResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("entryId".into(), to_json(&entry_id));
    let response = api.execute_args_body(
        "auditLog.getAuditLogDetail#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/audit-logs/permissions`
pub fn get_permission_audit_logs(
    api: &AppApi,
    guild_id: &str,
    params: Option<&PermissionAuditLogParams>,
) -> Result<PermissionAuditLogResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    if let Some(value) = params {
        args.insert("params".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "auditLog.getPermissionAuditLogs#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/audit-logs/security`
pub fn get_security_audit_logs(
    api: &AppApi,
    guild_id: &str,
    params: Option<&SecurityAuditLogParams>,
) -> Result<SecurityAuditLogResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    if let Some(value) = params {
        args.insert("params".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "auditLog.getSecurityAuditLogs#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/audit-logs/summary`
pub fn get_audit_log_summary(api: &AppApi, guild_id: &str) -> Result<AuditLogSummaryResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body(
        "auditLog.getAuditLogSummary#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}
