use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

// Response DTOs checked against community-service/internal/channel/models/forum.go,
// not the database ForumPost (which has a different JSON representation).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForumPost {
    pub id: String,
    pub channel_id: String,
    pub guild_id: String,
    pub thread_channel_id: String,
    pub author: Option<ForumAuthor>,
    pub author_id: i64,
    pub title: String,
    pub content: String,
    pub status: ItemPostStatus,
    pub is_pinned: bool,
    pub is_locked: bool,
    pub is_private: bool,
    pub is_answered: bool,
    pub is_archived: bool,
    pub archived_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer_message_id: Option<String>,
    pub upvote_count: i64,
    pub downvote_count: i64,
    pub score: i64,
    pub reply_count: i64,
    pub view_count: i64,
    pub thumbnail_url: String,
    pub user_vote: Option<i64>,
    pub is_subscribed: bool,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub tags: Vec<ForumTagInfo>,
    pub last_activity_at: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForumAuthor {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub avatar_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForumTagInfo {
    pub id: String,
    pub name: String,
    pub emoji: String,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForumTag {
    pub id: String,
    pub channel_id: String,
    pub name: String,
    pub emoji: String,
    pub color: String,
    pub position: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub restricted_to_roles: Vec<i64>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaginatedForumResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub posts: Vec<ForumPost>,
    pub total: i64,
    pub page: i64,
    pub limit: i64,
    pub total_pages: i64,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForumSettings {
    pub default_sort_order: ItemSortOrder,
    pub post_template: String,
    pub require_tag: bool,
    pub auto_archive_days: i64,
    pub auto_lock_days: i64,
    pub default_auto_archive_duration: i64,
    pub allow_voting: bool,
    pub allow_downvotes: bool,
    pub is_qa_mode: bool,
    pub max_pinned_posts: i64,
    pub default_layout: ItemLayout,
    pub allow_private: bool,
    pub guidelines: String,
    pub slowmode_seconds: i64,
    pub min_title_length: i64,
    pub max_title_length: i64,
    pub min_content_length: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ForumPostsParams {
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
    pub limit: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort: Option<ItemSortOrder>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<ItemPostStatus>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub tag_ids: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filter_mode: Option<ItemFilterMode>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub author_id: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub q: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub pinned: Option<bool>,
}

/// One of: "latest_activity", "creation_date", "most_votes", "most_replies", "oldest_first", "most_viewed".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemSortOrder {
    #[serde(rename = "latest_activity")]
    LatestActivity,
    #[serde(rename = "creation_date")]
    CreationDate,
    #[serde(rename = "most_votes")]
    MostVotes,
    #[serde(rename = "most_replies")]
    MostReplies,
    #[serde(rename = "oldest_first")]
    OldestFirst,
    #[serde(rename = "most_viewed")]
    MostViewed,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

/// One of: "open", "closed", "archived", "resolved".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemPostStatus {
    #[serde(rename = "open")]
    Open,
    #[serde(rename = "closed")]
    Closed,
    #[serde(rename = "archived")]
    Archived,
    #[serde(rename = "resolved")]
    Resolved,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

/// One of: "and", "or".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemFilterMode {
    #[serde(rename = "and")]
    And,
    #[serde(rename = "or")]
    Or,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateForumPostPayload {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub title: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_ids: Option<Vec<String>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_private: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<crate::rest::Upload>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateForumPostPayload {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub title: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_ids: Option<Vec<String>>,
}

/// One of: "all", "mentions", "none".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemNotifyLevel {
    #[serde(rename = "all")]
    All,
    #[serde(rename = "mentions")]
    Mentions,
    #[serde(rename = "none")]
    None,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateForumTagPayload {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub emoji: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub color: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub position: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restricted_to_roles: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateForumTagPayload {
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
    pub emoji: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub color: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub position: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restricted_to_roles: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateForumSettingsPayload {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_sort_order: Option<ItemSortOrder>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub post_template: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub require_tag: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub default_auto_archive_duration: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub allow_voting: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub allow_downvotes: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_qa_mode: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub max_pinned_posts: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_layout: Option<ItemLayout>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub allow_private: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub guidelines: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub slowmode_seconds: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub min_title_length: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub max_title_length: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub min_content_length: Option<i64>,
}

/// One of: "list", "grid", "gallery", "compact".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemLayout {
    #[serde(rename = "list")]
    List,
    #[serde(rename = "grid")]
    Grid,
    #[serde(rename = "gallery")]
    Gallery,
    #[serde(rename = "compact")]
    Compact,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ForumSearchParams {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub q: String,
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
    pub limit: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub tag_ids: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<ItemPostStatus>,
}
