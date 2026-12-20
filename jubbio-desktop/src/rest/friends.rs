use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FriendListResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub data: Vec<Friend>,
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
pub struct Friend {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub friend_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_favorite: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_blocked: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_blocked_by: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub note: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub friend_metadata: FriendMetadata,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presence: Option<FriendPresence>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FriendMetadata {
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
    pub allow_direct_messages: Option<FriendMetadataAllowDirectMessages>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub created_at: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub auth_service_enriched: Option<bool>,
    #[serde(
        rename = "IsBot",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_bot: Option<bool>,
}

/// One of: "all", "friends", "none".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FriendMetadataAllowDirectMessages {
    #[serde(rename = "all")]
    All,
    #[serde(rename = "friends")]
    Friends,
    #[serde(rename = "none")]
    None,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FriendPresence {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub status: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub updated_at: String,
    // friend-service/internal/models/models.go: PresenceInfo and Activity.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub epoch: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activities: Option<Vec<FriendActivity>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FriendActivity {
    pub r#type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchFriendsOptions {}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FriendRequestResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request: Option<FriendRequest>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub request_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub status: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FriendRequest {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub from_user_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub to_user_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub status: FriendRequestStatus,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub message: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
}

/// One of: "pending", "accepted", "rejected".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FriendRequestStatus {
    #[serde(rename = "pending")]
    Pending,
    #[serde(rename = "accepted")]
    Accepted,
    #[serde(rename = "rejected")]
    Rejected,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

/// One of: "accepted", "rejected".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RespondToFriendRequestStatus {
    #[serde(rename = "accepted")]
    Accepted,
    #[serde(rename = "rejected")]
    Rejected,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetFriendRequestsOptions {}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetFriendRequestsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub data: Vec<FriendRequestWithMeta>,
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
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub total: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub total_pages: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub has_next: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub has_prev: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FriendRequestWithMeta {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub from_user_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub to_user_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub status: FriendRequestStatus,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub message: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_user_metadata: Option<FriendMetadata>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_user_metadata: Option<FriendMetadata>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetSentFriendRequestsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub data: Vec<FriendRequestWithMeta>,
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
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub total: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub total_pages: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub has_next: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub has_prev: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetPendingFriendRequestsCountResponse {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub pending_requests_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub cached: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoveFriendResponse {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub friend_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetFriendSuggestionsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub limit: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub suggestions: Vec<FriendSuggestionItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FriendSuggestionItem {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub user_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub mutual_count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub user_metadata: FriendMetadata,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetMutualFriendsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub count: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub mutual_friends: Vec<MutualFriendItem>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub target_user_id: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MutualFriendItem {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub friend_id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub friend_metadata: Option<FriendMetadata>,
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
    pub username: Option<String>,
}

impl MutualFriendItem {
    /// `@username` for the mutual-friend tooltip, falling back to the display name like the web.
    pub fn tooltip_label(&self) -> String {
        let handle = self
            .username
            .as_deref()
            .filter(|value| !value.is_empty())
            .or_else(|| self.friend_metadata.as_ref().map(|meta| meta.username.as_str()).filter(|value| !value.is_empty()))
            .or_else(|| self.friend_metadata.as_ref().map(|meta| meta.display_name.as_str()).filter(|value| !value.is_empty()))
            .unwrap_or_default();
        if handle.is_empty() {
            return String::new();
        }
        format!("@{handle}")
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SaveFriendNoteResponse {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub friend_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub note: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeleteFriendNoteResponse {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub friend_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetFriendNoteResponse {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub friend_id: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub note: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AddToFavoritesResponse {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub friend_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoveFromFavoritesResponse {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub friend_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

/// `GET /api/v1/friends`
pub fn get_friend_list(
    api: &AppApi,
    page: Option<i64>,
    per_page: Option<i64>,
    force_refresh: Option<bool>,
) -> Result<FriendListResponse, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = page {
        args.insert("page".into(), to_json(&value));
    }
    if let Some(value) = per_page {
        args.insert("perPage".into(), to_json(&value));
    }
    if let Some(value) = force_refresh {
        args.insert("forceRefresh".into(), to_json(&value));
    }
    let response = api.execute_args_body("friends.getFriendList#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/friends/search`
pub fn search_friends(
    api: &AppApi,
    q: &str,
    page: Option<i64>,
    per_page: Option<i64>,
    options: Option<&SearchFriendsOptions>,
) -> Result<FriendListResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("q".into(), to_json(&q));
    if let Some(value) = page {
        args.insert("page".into(), to_json(&value));
    }
    if let Some(value) = per_page {
        args.insert("perPage".into(), to_json(&value));
    }
    if let Some(value) = options {
        args.insert("options".into(), to_json(&value));
    }
    let response = api.execute_args_body("friends.searchFriends#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/friends/requests`
pub fn send_friend_request(api: &AppApi, username: &str) -> Result<FriendRequestResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("username".into(), to_json(&username));
    let response = api.execute_args_body(
        "friends.sendFriendRequest#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PUT /api/v1/friends/requests/{requestId}`
pub fn respond_to_friend_request(
    api: &AppApi,
    request_id: &str,
    status: &RespondToFriendRequestStatus,
) -> Result<FriendRequestResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("requestId".into(), to_json(&request_id));
    args.insert("status".into(), to_json(&status));
    let response = api.execute_args_body(
        "friends.respondToFriendRequest#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/friends/requests/{requestId}`
pub fn cancel_friend_request(api: &AppApi, request_id: &str) -> Result<FriendRequestResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("requestId".into(), to_json(&request_id));
    let response = api.execute_args_body(
        "friends.cancelFriendRequest#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/friends/requests`
pub fn get_friend_requests(
    api: &AppApi,
    force_refresh: Option<bool>,
    options: Option<&GetFriendRequestsOptions>,
    page: i64,
) -> Result<GetFriendRequestsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = force_refresh {
        args.insert("forceRefresh".into(), to_json(&value));
    }
    if let Some(value) = options {
        args.insert("options".into(), to_json(&value));
    }
    args.insert("page".into(), to_json(&page));
    let response = api.execute_args_body(
        "friends.getFriendRequests#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/friends/requests/sent`
pub fn get_sent_friend_requests(
    api: &AppApi,
    force_refresh: Option<bool>,
) -> Result<GetSentFriendRequestsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = force_refresh {
        args.insert("forceRefresh".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "friends.getSentFriendRequests#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/auth/me/pending-count`
pub fn get_pending_friend_requests_count(
    api: &AppApi,
    force_refresh: Option<bool>,
) -> Result<GetPendingFriendRequestsCountResponse, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = force_refresh {
        args.insert("forceRefresh".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "friends.getPendingFriendRequestsCount#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/friends/{friendId}`
pub fn remove_friend(api: &AppApi, friend_id: i64) -> Result<RemoveFriendResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("friendId".into(), to_json(&friend_id));
    let response = api.execute_args_body("friends.removeFriend#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/friends/suggestions`
pub fn get_friend_suggestions(api: &AppApi) -> Result<GetFriendSuggestionsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "friends.getFriendSuggestions#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/friends/mutual/{userId}`
pub fn get_mutual_friends(api: &AppApi, user_id: i64) -> Result<GetMutualFriendsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("userId".into(), to_json(&user_id));
    let response = api.execute_args_body(
        "friends.getMutualFriends#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/friends/{friendId}/note`
pub fn save_friend_note(api: &AppApi, friend_id: i64, note: &str) -> Result<SaveFriendNoteResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("friendId".into(), to_json(&friend_id));
    args.insert("note".into(), to_json(&note));
    let response = api.execute_args_body("friends.saveFriendNote#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `DELETE /api/v1/friends/{friendId}/note`
pub fn delete_friend_note(api: &AppApi, friend_id: i64) -> Result<DeleteFriendNoteResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("friendId".into(), to_json(&friend_id));
    let response = api.execute_args_body(
        "friends.deleteFriendNote#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/friends/{friendId}/note`
pub fn get_friend_note(api: &AppApi, friend_id: i64) -> Result<GetFriendNoteResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("friendId".into(), to_json(&friend_id));
    let response = api.execute_args_body("friends.getFriendNote#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/friends/{friendId}/favorite`
pub fn add_to_favorites(api: &AppApi, friend_id: i64) -> Result<AddToFavoritesResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("friendId".into(), to_json(&friend_id));
    let response = api.execute_args_body("friends.addToFavorites#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `DELETE /api/v1/friends/{friendId}/favorite`
pub fn remove_from_favorites(api: &AppApi, friend_id: i64) -> Result<RemoveFromFavoritesResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("friendId".into(), to_json(&friend_id));
    let response = api.execute_args_body(
        "friends.removeFromFavorites#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}
