use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GenerateLivekitTokenResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub room_name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub token: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permissions: Option<GenerateLivekitTokenResponsePermissions>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GenerateLivekitTokenResponsePermissions {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub can_speak: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub can_stream: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub can_video: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub can_use_vad: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_priority_speaker: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StartCallRequest {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub call_type: ItemCallType,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub member_ids: Vec<i64>,
}

/// One of: "dm", "gdm".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemCallType {
    #[serde(rename = "dm")]
    Dm,
    #[serde(rename = "gdm")]
    Gdm,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StartCallResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub call_type: ItemCallType,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub initiator_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub token: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub room_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::rest::lenient::opt_bool")]
    pub e2ee_enabled: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub joined_existing: Option<bool>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub call_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AcceptCallResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub token: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub room_name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub call_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::rest::lenient::opt_bool")]
    pub e2ee_enabled: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeclineCallResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReconnectCallResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub token: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub room_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::rest::lenient::opt_bool")]
    pub e2ee_enabled: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct KickParticipantResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub target_user_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MoveParticipantResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub target_user_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub target_channel_id: String,
}

/// One of: "mute", "unmute", "deafen", "undeafen", "disable_video", "enable_video", "disable_stream", "enable_stream".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemVoiceStateAction {
    #[serde(rename = "mute")]
    Mute,
    #[serde(rename = "unmute")]
    Unmute,
    #[serde(rename = "deafen")]
    Deafen,
    #[serde(rename = "undeafen")]
    Undeafen,
    #[serde(rename = "disable_video")]
    DisableVideo,
    #[serde(rename = "enable_video")]
    EnableVideo,
    #[serde(rename = "disable_stream")]
    DisableStream,
    #[serde(rename = "enable_stream")]
    EnableStream,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceStateResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub target_user_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub action: ItemVoiceStateAction,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WatchSnapshot {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub active: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub video_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub by: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub by_name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub nonce: Option<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub playing: bool,
    // The service includes elapsed fractional seconds in an active session.
    #[serde(deserialize_with = "crate::rest::lenient::number")]
    pub pos: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub can_control: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WatchActionBody {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub action: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub video_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub pos: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WatchActionBody2 {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub action: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub playing: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub pos: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub seek: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WatchActionBody3 {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub action: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WatchActionVariant {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nonce: Option<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub action: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub video_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub pos: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub playing: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub seek: Option<bool>,
}

pub type WatchAction = WatchActionVariant;

/// `POST /api/v1/voice/token/{guildId}/{channelId}`
pub fn generate_livekit_token(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
) -> Result<GenerateLivekitTokenResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body(
        "voice.generateLivekitToken#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/voice/call/start`
pub fn start_call(api: &AppApi, payload: &StartCallRequest) -> Result<StartCallResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("voice.startCall#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/voice/call/{callId}/accept`
pub fn accept_call(api: &AppApi, call_id: &str) -> Result<AcceptCallResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("callId".into(), to_json(&call_id));
    let response = api.execute_args_body("voice.acceptCall#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/voice/call/{callId}/decline`
pub fn decline_call(api: &AppApi, call_id: &str) -> Result<DeclineCallResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("callId".into(), to_json(&call_id));
    let response = api.execute_args_body("voice.declineCall#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/voice/call/{channelId}/end`
pub fn end_dm_call(api: &AppApi, channel_id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body("voice.endDMCall#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `POST /api/v1/voice/call/{channelId}/reconnect`
pub fn reconnect_call(api: &AppApi, channel_id: &str) -> Result<ReconnectCallResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body("voice.reconnectCall#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/voice/rooms/{guildId}/{channelId}/kick/{userId}`
pub fn kick_participant(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    user_id: &str,
) -> Result<KickParticipantResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("userId".into(), to_json(&user_id));
    let response = api.execute_args_body("voice.kickParticipant#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/voice/rooms/{guildId}/{sourceChannelId}/move/{userId}`
pub fn move_participant(
    api: &AppApi,
    guild_id: &str,
    source_channel_id: &str,
    user_id: &str,
    target_channel_id: &str,
) -> Result<MoveParticipantResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("sourceChannelId".into(), to_json(&source_channel_id));
    args.insert("userId".into(), to_json(&user_id));
    args.insert("targetChannelId".into(), to_json(&target_channel_id));
    let response = api.execute_args_body("voice.moveParticipant#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `PATCH /api/v1/voice/rooms/{guildId}/{channelId}/state/{userId}`
pub fn update_voice_state(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    user_id: &str,
    action: &ItemVoiceStateAction,
) -> Result<VoiceStateResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("userId".into(), to_json(&user_id));
    args.insert("action".into(), to_json(&action));
    let response = api.execute_args_body("voice.updateVoiceState#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/voice/rooms/{guildId}/{channelId}/watch`
pub fn get_watch_state(api: &AppApi, guild_id: &str, channel_id: &str) -> Result<WatchSnapshot, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body("voice.getWatchState#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/voice/rooms/{guildId}/{channelId}/watch`
pub fn send_watch_action(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    body: &WatchActionVariant,
) -> Result<WatchSnapshot, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("body".into(), to_json(&body));
    let response = api.execute_args_body("voice.sendWatchAction#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}
