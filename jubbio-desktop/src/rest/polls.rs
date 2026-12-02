use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreatePollPayload {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub content: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub poll: CreatePollPayloadPoll,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreatePollPayloadPoll {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub question: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub answers: Vec<CreatePollPayloadPollAnswers>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub allow_multiselect: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_anonymous: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub hide_results_until_vote: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_role_ids: Option<Vec<String>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub min_votes_to_reveal: Option<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub duration_hours: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreatePollPayloadPollAnswers {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub text: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub emoji_name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub emoji_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreatePollResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub poll: Poll,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Poll {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub question: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub answers: Vec<PollAnswer>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub allow_multiselect: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_anonymous: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub hide_results_until_vote: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub min_votes_to_reveal: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub duration_minutes: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub expires_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_finalized: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub finalized_at: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total_votes: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub my_votes: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub created_by: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub allowed_role_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PollAnswer {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub text: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub emoji_name: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub emoji_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub vote_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub position: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetPollVotersParams {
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
pub struct PollVotersResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub voters: Vec<PollVoter>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PollVoter {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub user_id: i64,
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
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub voted_at: String,
}

/// `POST /api/v1/guilds/{guildId}/channels/{channelId}/polls`
pub fn create_poll(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    payload: &CreatePollPayload,
) -> Result<CreatePollResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("polls.createPoll#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/channels/{channelId}/polls/{messageId}`
pub fn get_poll_detail(api: &AppApi, guild_id: &str, channel_id: &str, message_id: &str) -> Result<Poll, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    let response = api.execute_args_body("polls.getPollDetail#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `PUT /api/v1/guilds/{guildId}/channels/{channelId}/polls/{messageId}/answers/{answerId}`
pub fn vote_poll(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    message_id: &str,
    answer_id: &str,
) -> Result<Poll, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    args.insert("answerId".into(), to_json(&answer_id));
    let response = api.execute_args_body("polls.votePoll#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `DELETE /api/v1/guilds/{guildId}/channels/{channelId}/polls/{messageId}/answers/{answerId}/vote`
pub fn unvote_poll(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    message_id: &str,
    answer_id: &str,
) -> Result<Poll, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    args.insert("answerId".into(), to_json(&answer_id));
    let response = api.execute_args_body("polls.unvotePoll#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/guilds/{guildId}/channels/{channelId}/polls/{messageId}/answers/{answerId}/voters`
pub fn get_poll_voters(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    message_id: &str,
    answer_id: &str,
    params: Option<&GetPollVotersParams>,
) -> Result<PollVotersResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    args.insert("answerId".into(), to_json(&answer_id));
    if let Some(value) = params {
        args.insert("params".into(), to_json(&value));
    }
    let response = api.execute_args_body("polls.getPollVoters#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/guilds/{guildId}/channels/{channelId}/polls/{messageId}/end`
pub fn end_poll(api: &AppApi, guild_id: &str, channel_id: &str, message_id: &str) -> Result<Poll, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    let response = api.execute_args_body("polls.endPoll#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}
