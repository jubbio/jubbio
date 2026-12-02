use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InboxState {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub invites: Vec<InviteRow>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub next_cursor: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InviteRow {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub invite_code: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub expired: bool,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub author: InviteRowAuthor,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InviteRowAuthor {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub id: Option<i64>,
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
pub struct CommunityInvitesResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub data: CommunityInvitesData,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CommunityInvitesData {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub notifications: Vec<AppRow>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub next_cursor: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppRow {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub title: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub body: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub read_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InviteMessagesResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub messages: Vec<crate::rest::inbox::UnreadMessage>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub next_cursor: String,
}

/// `GET /api/v1/users/@me/inbox-state`
pub fn get_inbox_state(
    api: &AppApi,
    set: &serde_json::Value,
    get: &serde_json::Value,
) -> Result<crate::rest::services::inbox::model::InboxMarkers, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("set".into(), to_json(&set));
    args.insert("get".into(), to_json(&get));
    let response = api.execute_args_body(
        "src/stores/notificationInboxStore.ts.refresh#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/users/@me/community-invites`
pub fn list_community_invites(
    api: &AppApi,
    set: &serde_json::Value,
    get: &serde_json::Value,
    more: Option<&serde_json::Value>,
    state: Option<&serde_json::Value>,
) -> Result<InboxState, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("set".into(), to_json(&set));
    args.insert("get".into(), to_json(&get));
    if let Some(value) = more {
        args.insert("more".into(), value.clone());
    }
    if let Some(value) = state {
        args.insert("state".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/stores/notificationInboxStore.ts.refresh#2",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/apps/inbox`
pub fn list_app_inbox(
    api: &AppApi,
    set: &serde_json::Value,
    get: &serde_json::Value,
    more: Option<&serde_json::Value>,
    state: Option<&serde_json::Value>,
) -> Result<crate::rest::Data<crate::rest::apps::AppInboxPage>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("set".into(), to_json(&set));
    args.insert("get".into(), to_json(&get));
    if let Some(value) = more {
        args.insert("more".into(), value.clone());
    }
    if let Some(value) = state {
        args.insert("state".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/stores/notificationInboxStore.ts.refresh#3",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/users/@me/invite-messages`
pub fn list_invite_messages(
    api: &AppApi,
    set: &serde_json::Value,
    get: &serde_json::Value,
    more: Option<&serde_json::Value>,
    state: Option<&serde_json::Value>,
) -> Result<InviteMessagesResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("set".into(), to_json(&set));
    args.insert("get".into(), to_json(&get));
    if let Some(value) = more {
        args.insert("more".into(), value.clone());
    }
    if let Some(value) = state {
        args.insert("state".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/stores/notificationInboxStore.ts.refresh#4",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/users/@me/inbox-state`
pub fn update_inbox_state(
    api: &AppApi,
    set: &serde_json::Value,
    get: &serde_json::Value,
    action: Option<&serde_json::Value>,
    target_ids: Option<&serde_json::Value>,
) -> Result<crate::rest::services::inbox::model::InboxMarkers, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("set".into(), to_json(&set));
    args.insert("get".into(), to_json(&get));
    if let Some(value) = action {
        args.insert("action".into(), value.clone());
    }
    if let Some(value) = target_ids {
        args.insert("targetIds".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/stores/notificationInboxStore.ts.operate#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/apps/inbox/read-all`
pub fn read_all_app_inbox(
    api: &AppApi,
    set: &serde_json::Value,
    get: &serde_json::Value,
    action: Option<&serde_json::Value>,
    response_local: Option<&serde_json::Value>,
) -> Result<crate::rest::Ack, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("set".into(), to_json(&set));
    args.insert("get".into(), to_json(&get));
    if let Some(value) = action {
        args.insert("action".into(), value.clone());
    }
    if let Some(value) = response_local {
        args.insert("response".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/stores/notificationInboxStore.ts.operate#2",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/apps/inbox/{id.slice(4)}/read`
pub fn read_app_inbox_item(
    api: &AppApi,
    set: &serde_json::Value,
    get: &serde_json::Value,
    id: Option<&serde_json::Value>,
) -> Result<crate::rest::Ack, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("set".into(), to_json(&set));
    args.insert("get".into(), to_json(&get));
    if let Some(value) = id {
        args.insert("id".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/stores/notificationInboxStore.ts.operate#3",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}
