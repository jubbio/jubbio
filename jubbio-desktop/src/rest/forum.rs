use super::types::forum::{ForumPost, ForumSettings, ForumTag, PaginatedForumResponse};
use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub type ApiResponse<T> = crate::rest::Data<T>;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetSubscribedPostsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub data: Vec<SubscribedForumThread>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub has_more: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetForumReadStatesLegacyResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub data: Vec<crate::rest::types::unread::ForumThreadReadState>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_more: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ForumReadJob {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub before: Option<String>,
}

/// forum_handler.go: subscribedPostItem.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubscribedForumThread {
    pub thread_channel_id: String,
    pub post_id: String,
    pub name: String,
    pub has_unread: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_read_message_id: Option<String>,
    #[serde(default)]
    pub is_archived: bool,
}

/// `GET /api/v1/channels/{guildId}/{channelId}/forum/posts`
pub fn get_forum_posts(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    params: Option<&crate::rest::types::forum::ForumPostsParams>,
) -> Result<PaginatedForumResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    if let Some(value) = params {
        args.insert("params".into(), to_json(&value));
    }
    let response = api.execute_args_body("forum.getForumPosts#1", &Value::Object(args), Target::Gateway, None)?;
    response
        .json::<ApiResponse<PaginatedForumResponse>>()
        .map(|response| response.data)
}

/// `POST /api/v1/channels/{guildId}/{channelId}/forum/posts`
pub fn create_forum_post_with_uploads(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    payload: &crate::rest::types::forum::CreateForumPostPayload,
    direct: Option<&super::direct_uploads::Batch>,
) -> Result<ForumPost, ApiError> {
    if direct.is_none() {
        return create_forum_post(api, guild_id, channel_id, payload);
    }
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("payload".into(), to_json(&payload));
    if let Some(value) = direct {
        args.insert("direct".into(), to_json(value));
    }
    let response = api.execute_args_body("forum.createForumPost#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<ApiResponse<ForumPost>>().map(|response| response.data)
}

/// `POST /api/v1/channels/{guildId}/{channelId}/forum/posts`
pub fn create_forum_post_multipart(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    payload: &crate::rest::types::forum::CreateForumPostPayload,
) -> Result<ForumPost, ApiError> {
    let mut form = crate::rest::Multipart::new()
        .text("title", &payload.title)
        .optional_text(
            "content",
            payload.content.as_ref().filter(|content| !content.is_empty()),
        )
        .optional_text("is_private", payload.is_private);
    if let Some(tags) = &payload.tag_ids {
        if !tags.is_empty() {
            form = form.text("tag_ids", tags.join(","));
        }
    }
    for file in payload.files.iter().flatten() {
        form = form.file("files", file.clone());
    }
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "forum.createForumPost#2",
        &Value::Object(args),
        Target::Gateway,
        Some(form.body()),
    )?;
    response.json::<ApiResponse<ForumPost>>().map(|response| response.data)
}

/// `POST /api/v1/channels/{guildId}/{channelId}/forum/posts`
pub fn create_forum_post(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    payload: &crate::rest::types::forum::CreateForumPostPayload,
) -> Result<ForumPost, ApiError> {
    if payload.files.as_ref().is_some_and(|files| !files.is_empty()) {
        return create_forum_post_multipart(api, guild_id, channel_id, payload);
    }
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("forum.createForumPost#3", &Value::Object(args), Target::Gateway, None)?;
    response.json::<ApiResponse<ForumPost>>().map(|response| response.data)
}

/// `GET /api/v1/channels/{guildId}/{channelId}/forum/posts/{postId}`
pub fn get_forum_post(api: &AppApi, guild_id: &str, channel_id: &str, post_id: &str) -> Result<ForumPost, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("postId".into(), to_json(&post_id));
    let response = api.execute_args_body("forum.getForumPost#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<ApiResponse<ForumPost>>().map(|response| response.data)
}

/// `PATCH /api/v1/channels/{guildId}/{channelId}/forum/posts/{postId}`
pub fn update_forum_post(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    post_id: &str,
    payload: &crate::rest::types::forum::UpdateForumPostPayload,
) -> Result<ForumPost, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("postId".into(), to_json(&post_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("forum.updateForumPost#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<ApiResponse<ForumPost>>().map(|response| response.data)
}

/// `DELETE /api/v1/channels/{guildId}/{channelId}/forum/posts/{postId}`
pub fn delete_forum_post(api: &AppApi, guild_id: &str, channel_id: &str, post_id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("postId".into(), to_json(&post_id));
    let response = api.execute_args_body("forum.deleteForumPost#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `PATCH /api/v1/channels/{guildId}/{channelId}/forum/posts/{postId}/status`
pub fn update_post_status(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    post_id: &str,
    status: &crate::rest::types::forum::ItemPostStatus,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("postId".into(), to_json(&post_id));
    args.insert("status".into(), to_json(&status));
    let response = api.execute_args_body("forum.updatePostStatus#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `PATCH /api/v1/channels/{guildId}/{channelId}/forum/posts/{postId}/status`
pub fn set_post_archived(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    post_id: &str,
    archived: bool,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("postId".into(), to_json(&post_id));
    args.insert("archived".into(), to_json(&archived));
    let response = api.execute_args_body("forum.setPostArchived#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `PATCH /api/v1/channels/{guildId}/{channelId}/forum/posts/{postId}/pin`
pub fn update_post_pin(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    post_id: &str,
    pinned: bool,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("postId".into(), to_json(&post_id));
    args.insert("pinned".into(), to_json(&pinned));
    let response = api.execute_args_body("forum.updatePostPin#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `PATCH /api/v1/channels/{guildId}/{channelId}/forum/posts/{postId}/lock`
pub fn update_post_lock(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    post_id: &str,
    locked: bool,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("postId".into(), to_json(&post_id));
    args.insert("locked".into(), to_json(&locked));
    let response = api.execute_args_body("forum.updatePostLock#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `PATCH /api/v1/channels/{guildId}/{channelId}/forum/posts/{postId}/answer`
pub fn mark_post_answer(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    post_id: &str,
    message_id: &str,
) -> Result<ForumPost, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("postId".into(), to_json(&post_id));
    args.insert("messageId".into(), to_json(&message_id));
    let response = api.execute_args_body("forum.markPostAnswer#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<ApiResponse<ForumPost>>().map(|response| response.data)
}

/// `POST /api/v1/channels/{guildId}/{channelId}/forum/posts/{postId}/vote`
pub fn vote_forum_post(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    post_id: &str,
    value_2: i64,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("postId".into(), to_json(&post_id));
    args.insert("value".into(), to_json(&value_2));
    let response = api.execute_args_body("forum.voteForumPost#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `DELETE /api/v1/channels/{guildId}/{channelId}/forum/posts/{postId}/vote`
pub fn remove_forum_post_vote(api: &AppApi, guild_id: &str, channel_id: &str, post_id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("postId".into(), to_json(&post_id));
    let response = api.execute_args_body(
        "forum.removeForumPostVote#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `POST /api/v1/channels/{guildId}/{channelId}/forum/posts/{postId}/subscribe`
pub fn subscribe_to_post(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    post_id: &str,
    notify_level: Option<&crate::rest::types::forum::ItemNotifyLevel>,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("postId".into(), to_json(&post_id));
    if let Some(value) = notify_level {
        args.insert("notifyLevel".into(), to_json(&value));
    }
    let response = api.execute_args_body("forum.subscribeToPost#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `DELETE /api/v1/channels/{guildId}/{channelId}/forum/posts/{postId}/subscribe`
pub fn unsubscribe_from_post(api: &AppApi, guild_id: &str, channel_id: &str, post_id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("postId".into(), to_json(&post_id));
    let response = api.execute_args_body(
        "forum.unsubscribeFromPost#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `PATCH /api/v1/channels/{guildId}/{channelId}/forum/posts/{postId}/subscribe`
pub fn update_subscription_level(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    post_id: &str,
    notify_level: &crate::rest::types::forum::ItemNotifyLevel,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("postId".into(), to_json(&post_id));
    args.insert("notifyLevel".into(), to_json(&notify_level));
    let response = api.execute_args_body(
        "forum.updateSubscriptionLevel#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `GET /api/v1/channels/{guildId}/{channelId}/forum/tags`
pub fn get_forum_tags(api: &AppApi, guild_id: &str, channel_id: &str) -> Result<Vec<ForumTag>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body("forum.getForumTags#1", &Value::Object(args), Target::Gateway, None)?;
    response
        .json::<ApiResponse<Option<Vec<ForumTag>>>>()
        .map(|response| response.data.unwrap_or_default())
}

/// `POST /api/v1/channels/{guildId}/{channelId}/forum/tags`
pub fn create_forum_tag(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    payload: &crate::rest::types::forum::CreateForumTagPayload,
) -> Result<ForumTag, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("forum.createForumTag#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<ApiResponse<ForumTag>>().map(|response| response.data)
}

/// `PATCH /api/v1/channels/{guildId}/{channelId}/forum/tags/{tagId}`
pub fn update_forum_tag(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    tag_id: &str,
    payload: &crate::rest::types::forum::UpdateForumTagPayload,
) -> Result<ForumTag, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("tagId".into(), to_json(&tag_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("forum.updateForumTag#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<ApiResponse<ForumTag>>().map(|response| response.data)
}

/// `DELETE /api/v1/channels/{guildId}/{channelId}/forum/tags/{tagId}`
pub fn delete_forum_tag(api: &AppApi, guild_id: &str, channel_id: &str, tag_id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("tagId".into(), to_json(&tag_id));
    let response = api.execute_args_body("forum.deleteForumTag#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `GET /api/v1/channels/{guildId}/{channelId}/forum/settings`
pub fn get_forum_settings(api: &AppApi, guild_id: &str, channel_id: &str) -> Result<ForumSettings, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body("forum.getForumSettings#1", &Value::Object(args), Target::Gateway, None)?;
    response
        .json::<ApiResponse<ForumSettings>>()
        .map(|response| response.data)
}

/// `PATCH /api/v1/channels/{guildId}/{channelId}/forum/settings`
pub fn update_forum_settings(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    payload: &crate::rest::types::forum::UpdateForumSettingsPayload,
) -> Result<ForumSettings, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "forum.updateForumSettings#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response
        .json::<ApiResponse<ForumSettings>>()
        .map(|response| response.data)
}

/// `GET /api/v1/channels/{guildId}/{channelId}/forum/search`
pub fn search_forum_posts(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    params: &crate::rest::types::forum::ForumSearchParams,
) -> Result<PaginatedForumResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("params".into(), to_json(&params));
    let response = api.execute_args_body("forum.searchForumPosts#1", &Value::Object(args), Target::Gateway, None)?;
    response
        .json::<ApiResponse<PaginatedForumResponse>>()
        .map(|response| response.data)
}

/// `GET /api/v1/channels/{guildId}/{channelId}/forum/subscribed`
pub fn get_subscribed_posts(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
) -> Result<Vec<SubscribedForumThread>, ApiError> {
    let mut result = Vec::new();
    let mut before = None;
    let mut seen_cursors = std::collections::HashSet::new();
    let mut seen_posts = std::collections::HashSet::new();
    loop {
        let page = get_subscribed_posts_page(api, guild_id, channel_id, before.as_deref())?;
        result.extend(
            page.data
                .into_iter()
                .filter(|post| seen_posts.insert(post.post_id.clone())),
        );
        if page.has_more != Some(true) {
            break;
        }
        let Some(cursor) = page.next_cursor.filter(|cursor| !cursor.is_empty()) else {
            break;
        };
        if !seen_cursors.insert(cursor.clone()) {
            break;
        }
        before = Some(cursor);
    }
    Ok(result)
}

pub fn get_subscribed_posts_page(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    before: Option<&str>,
) -> Result<GetSubscribedPostsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    if let Some(before) = before {
        args.insert("before".into(), to_json(before));
    }
    let response = api.execute_args_body(
        "forum.getSubscribedPosts#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/channels/{guildId}/{channelId}/forum/read-states`
pub fn get_forum_read_states_legacy(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    before: Option<&str>,
) -> Result<GetForumReadStatesLegacyResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    if let Some(value) = before {
        args.insert("before".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "forum.getForumReadStatesLegacy#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/users/@me/forum-read-states/batch`
pub fn run_forum_batch(
    api: &AppApi,
    groups: &[Vec<ForumReadJob>],
) -> Result<crate::rest::startup::StartupResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("groups".into(), to_json(&groups));
    let response = api.execute_args_body("forum.runForumBatch#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}
