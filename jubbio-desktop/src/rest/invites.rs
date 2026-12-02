use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FederatedInstance {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub description: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub status: FederatedInstanceStatus,
}

/// One of: "active", "pending", "suspended", "revoked".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FederatedInstanceStatus {
    #[serde(rename = "active")]
    Active,
    #[serde(rename = "pending")]
    Pending,
    #[serde(rename = "suspended")]
    Suspended,
    #[serde(rename = "revoked")]
    Revoked,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateInvitePayload {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub invite_code: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub max_uses: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateInviteResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub invite: Invite,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Invite {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub code: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub created_by: InviteCreatedBy2,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub expires_at: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub max_uses: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub uses: Option<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub used_count: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_active: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub invite_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InviteCreatedBy {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub display_name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetInvitesResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub invites: Vec<Invite>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InviteCreatedBy2 {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub display_name: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub avatar_url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeleteGuildInviteResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateInvitePayload {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub max_uses: Option<i64>,
    /// Missing leaves expiry unchanged; `Some(None)` explicitly removes the expiry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<Option<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateGuildInviteResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub invite: Invite,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SendInvitePayload {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub invite_code: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SendInviteResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub invite_code: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub invite_url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InviteWithGuildGuild {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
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
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub member_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub online_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_public: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetInviteByCodeResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub invite: Invite,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guild: Option<InviteWithGuildGuild>,
    #[serde(
        rename = "instanceId",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub instance_id: Option<String>,
    #[serde(
        rename = "instanceName",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub instance_name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Member {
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
    pub nick: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub joined_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub roles: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub permissions: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub metadata: MemberMetadata,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MemberMetadata {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub display_name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct JoinInviteResponseQuestions {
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
pub struct JoinGuildByInviteCodeResponse {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub member: Option<Member>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub application_required: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub guild_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub questions: Option<Vec<JoinInviteResponseQuestions>>,
    #[serde(
        rename = "instanceId",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub instance_id: Option<String>,
    #[serde(
        rename = "instanceUrl",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub instance_url: Option<String>,
}

/// `GET /api/v1/federation/instances/{instanceId}`
pub fn resolve_instance(api: &AppApi, instance_id: &str) -> Result<Option<FederatedInstance>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("instanceId".into(), to_json(&instance_id));
    let response = api.execute_args_body("invites.resolveInstance#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/invites`
pub fn create_guild_invite(
    api: &AppApi,
    guild_id: &str,
    payload: Option<&CreateInvitePayload>,
) -> Result<CreateInviteResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    if let Some(value) = payload {
        args.insert("payload".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "invites.createGuildInvite#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/invites`
pub fn get_guild_invites(api: &AppApi, guild_id: &str) -> Result<GetInvitesResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body("invites.getGuildInvites#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `DELETE /api/v1/guilds/{guildId}/invites/{inviteId}`
pub fn delete_guild_invite(
    api: &AppApi,
    guild_id: &str,
    invite_id: &str,
) -> Result<DeleteGuildInviteResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("inviteId".into(), to_json(&invite_id));
    let response = api.execute_args_body(
        "invites.deleteGuildInvite#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/guilds/{guildId}/invites/{inviteId}`
pub fn update_guild_invite(
    api: &AppApi,
    guild_id: &str,
    invite_id: &str,
    payload: &UpdateInvitePayload,
) -> Result<UpdateGuildInviteResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("inviteId".into(), to_json(&invite_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "invites.updateGuildInvite#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/invite/send/{userId}`
pub fn send_guild_invite(
    api: &AppApi,
    guild_id: &str,
    user_id: &str,
    payload: Option<&SendInvitePayload>,
) -> Result<InviteSent, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("userId".into(), to_json(&user_id));
    if let Some(value) = payload {
        args.insert("payload".into(), to_json(&value));
    }
    let response = api.execute_args_body("invites.sendGuildInvite#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/invites/{parsed.code}`
pub fn get_federated_invite_by_code(
    api: &AppApi,
    instance_base: &str,
    code: &str,
) -> Result<GetInviteByCodeResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("code".into(), to_json(&code));
    let response = api.execute_args_body(
        "invites.getInviteByCode#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `GET /api/v1/invites/{parsed.code}`
pub fn get_invite_by_code(api: &AppApi, code: &str) -> Result<GetInviteByCodeResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("code".into(), to_json(&code));
    let response = api.execute_args_body("invites.getInviteByCode#2", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/invites/{parsed.code}/join`
pub fn join_federated_guild_by_invite_code(
    api: &AppApi,
    instance_base: &str,
    code: &str,
) -> Result<JoinGuildByInviteCodeResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("code".into(), to_json(&code));
    let response = api.execute_args_body(
        "invites.joinGuildByInviteCode#1",
        &Value::Object(args),
        Target::Instance(instance_base),
        None,
    )?;
    response.json()
}

/// `POST /api/v1/invites/{code}/join`
pub fn join_guild_by_invite_code(api: &AppApi, code: &str) -> Result<JoinGuildByInviteCodeResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("code".into(), to_json(&code));
    let response = api.execute_args_body(
        "invites.joinGuildByInviteCode#2",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `InviteHandler.SendInviteToUser`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InviteSent {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub invite: Invite,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub recipient_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub message_sent: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub invite_delivered: bool,
}
