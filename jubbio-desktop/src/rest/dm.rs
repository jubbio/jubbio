use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GroupDMMembersResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub presence_groups: Vec<GroupDMMembersResponsePresenceGroups>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GroupDMMembersResponsePresenceGroups {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub status: GroupDMMembersResponsePresenceGroupsStatus,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub members: Vec<GroupDMMembersResponsePresenceGroupsMembers>,
}

/// One of: "online", "offline".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GroupDMMembersResponsePresenceGroupsStatus {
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
pub struct GroupDMMembersResponsePresenceGroupsMembers {
    #[serde(default)]
    pub is_bot: Option<bool>,
    #[serde(default)]
    pub application_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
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
    pub joined_at: String,
    #[serde(
        rename = "isOwner",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_owner: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presence: Option<GroupDMMembersResponsePresenceGroupsMembersPresence>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GroupDMMembersResponsePresenceGroupsMembersPresence {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub status: GroupDMMembersResponsePresenceGroupsMembersPresenceStatus,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub updated_at: String,
}

/// One of: "online", "idle", "dnd", "offline", "invisible".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GroupDMMembersResponsePresenceGroupsMembersPresenceStatus {
    #[serde(rename = "streaming")]
    Streaming,
    #[serde(rename = "mobile")]
    Mobile,
    #[serde(rename = "online")]
    Online,
    #[serde(rename = "idle")]
    Idle,
    #[serde(rename = "dnd")]
    Dnd,
    #[serde(rename = "offline")]
    Offline,
    #[serde(rename = "invisible")]
    Invisible,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GroupDMMemberDetailsResponse {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_bot: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub application_id: Option<String>,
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
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub muted_until: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub last_read_message_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presence: Option<GroupDMMemberDetailsResponsePresence>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GroupDMMemberDetailsResponsePresence {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub status: GroupDMMemberDetailsResponsePresenceStatus,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activities: Option<Vec<serde_json::Value>>,
}

/// One of: "online", "idle", "dnd", "offline", "invisible".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GroupDMMemberDetailsResponsePresenceStatus {
    #[serde(rename = "streaming")]
    Streaming,
    #[serde(rename = "mobile")]
    Mobile,
    #[serde(rename = "online")]
    Online,
    #[serde(rename = "idle")]
    Idle,
    #[serde(rename = "dnd")]
    Dnd,
    #[serde(rename = "offline")]
    Offline,
    #[serde(rename = "invisible")]
    Invisible,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SendDMPayload {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub recipient_user_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SendDMResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub author_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub author: SendDMResponseAuthor,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SendDMResponseAuthor {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub display_name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub avatar_url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SendDMToChannelPayload {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub expires_in_seconds: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub expires_at: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub reply_to_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<crate::rest::Upload>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gif: Option<SendDMToChannelPayloadGif>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub nonce: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SendDMToChannelPayloadGif {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub width: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub height: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub filename: Option<String>,
}

/// Direct messages and channel messages are the same `MessageResponse` of message-service.
pub type DMMessageItem = crate::rest::message::ApiMessageItem;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetDMMessagesParams {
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
    pub before: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub after: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub around: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetDMMessagesResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub messages: Vec<DMMessageItem>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub page_info: DMPageInfo,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DMPageInfo {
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
pub struct EditDMMessagePayload {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mentions: Option<EditDMMessagePayloadMentions>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EditDMMessagePayloadMentions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub users: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roles: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channels: Option<Vec<String>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub everyone: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetDMChannelsOpts {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub force: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DMChannel {
    pub notification_settings: Option<crate::rest::services::dm::notifications::DMNotificationSettings>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub pinned_at: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub pin_updated_at: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_group: bool,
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
    pub icon: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub owner_id: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub last_message_at: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub last_read_message_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub participant: Option<DMParticipant>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub participants: Option<Vec<DMParticipant>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel: Option<DMChannelChannel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_call: Option<DMActiveCall>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_message: Option<DMChannelLastMessage>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DMParticipant {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_bot: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub application_id: Option<String>,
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
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub muted_until: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub last_read_message_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_direct_messages: Option<DMParticipantAllowDirectMessages>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_blocked: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_blocked_by: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_blocked_by_me: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub is_blocking_me: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presence: Option<DMParticipantPresence>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub staff_badge: Option<DMParticipantStaffBadge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_status: Option<DMParticipantCustomStatus>,
}

/// One of: "none", "friends", "all".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DMParticipantAllowDirectMessages {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "friends")]
    Friends,
    #[serde(rename = "all")]
    All,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DMParticipantPresence {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub status: DMParticipantPresenceStatus,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub updated_at: String,
}

/// One of: "online", "idle", "dnd", "offline", "invisible".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DMParticipantPresenceStatus {
    #[serde(rename = "online")]
    Online,
    #[serde(rename = "idle")]
    Idle,
    #[serde(rename = "dnd")]
    Dnd,
    #[serde(rename = "offline")]
    Offline,
    #[serde(rename = "invisible")]
    Invisible,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DMParticipantStaffBadge {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub icon_url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DMParticipantCustomStatus {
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
pub struct DMChannelChannel {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub r#type: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DMActiveCall {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub status: DMActiveCallStatus,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub initiator_id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub participant_ids: Vec<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub started_at: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub has_screen_share: Option<bool>,
}

/// One of: "active", "ended".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DMActiveCallStatus {
    #[serde(rename = "active")]
    Active,
    #[serde(rename = "ended")]
    Ended,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DMChannelLastMessage {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub r#type: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub has_attachments: Option<bool>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub author: DMChannelLastMessageAuthor,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mentions: Option<DMChannelLastMessageMentions>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DMChannelLastMessageAuthor {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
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
pub struct DMChannelLastMessageMentions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub users: Option<Vec<DMChannelLastMessageMentionsUsers>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DMChannelLastMessageMentionsUsers {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub id: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub username: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetDMChannelResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_group: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub last_message_at: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub participant: Option<DMParticipant>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub participants: Option<Vec<DMParticipant>>,
    pub pinned_at: serde_json::Value,
    pub pin_updated_at: serde_json::Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateGroupDMPayload {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub recipients: Vec<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<crate::rest::Upload>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateGroupDMResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_group: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub icon: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub owner_id: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub last_message_at: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateGroupDMPayload {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "super::settings_model::Patch::is_unset")]
    pub avatar: super::settings_model::Patch<crate::rest::Upload>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub add_recipients: Option<Vec<i64>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateGroupDMResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub is_group: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub icon: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub owner_id: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub last_message_at: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoveGroupDMMemberResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LeaveGroupDMResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CloseDMResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TransferGroupDMOwnershipPayload {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub new_owner_id: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TransferGroupDMOwnershipResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
}

/// `GET /api/v1/dm/group/members/{groupId}`
pub fn get_group_dm_members(api: &AppApi, group_id: &str) -> Result<GroupDMMembersResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("groupId".into(), to_json(&group_id));
    let response = api.execute_args_body("dm.getGroupDMMembers#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/dm/group/members/{groupId}/{userId}`
pub fn get_group_dm_member_details(
    api: &AppApi,
    group_id: &str,
    user_id: i64,
) -> Result<GroupDMMemberDetailsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("groupId".into(), to_json(&group_id));
    args.insert("userId".into(), to_json(&user_id));
    let response = api.execute_args_body(
        "dm.getGroupDMMemberDetails#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/messages/dm`
pub fn send_dm(api: &AppApi, payload: &SendDMPayload) -> Result<crate::rest::message::ApiMessageItem, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("dm.sendDM#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/messages/dm/{channelId}`
pub fn send_dm_to_channel_with_uploads(
    api: &AppApi,
    channel_id: &str,
    payload: &SendDMToChannelPayload,
    direct: Option<&super::direct_uploads::Batch>,
) -> Result<crate::rest::message::ApiMessageItem, ApiError> {
    if direct.is_none() {
        return send_dm_to_channel(api, channel_id, payload);
    }
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("payload".into(), to_json(&payload));
    if let Some(value) = direct {
        args.insert("direct".into(), to_json(value));
    }
    let response = api.execute_args_body("dm.sendDMToChannel#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/messages/dm/{channelId}`
pub fn send_dm_to_channel_multipart(
    api: &AppApi,
    channel_id: &str,
    payload: &SendDMToChannelPayload,
) -> Result<crate::rest::message::ApiMessageItem, ApiError> {
    let form = super::message::message_form(
        &payload.content,
        payload.reply_to_id.as_deref(),
        payload.nonce.as_deref(),
        payload.expires_in_seconds,
        payload.expires_at.as_deref(),
        payload.files.as_deref().unwrap_or_default(),
    )?;
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "dm.sendDMToChannel#2",
        &Value::Object(args),
        Target::Gateway,
        Some(form.body()),
    )?;
    response.json()
}

/// `POST /api/v1/messages/dm/{channelId}`
pub fn send_dm_to_channel(
    api: &AppApi,
    channel_id: &str,
    payload: &SendDMToChannelPayload,
) -> Result<crate::rest::message::ApiMessageItem, ApiError> {
    if payload.files.as_ref().is_some_and(|files| !files.is_empty()) {
        return send_dm_to_channel_multipart(api, channel_id, payload);
    }
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("dm.sendDMToChannel#3", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/dm/{channelId}/messages`
pub fn get_dm_messages(
    api: &AppApi,
    channel_id: &str,
    params: Option<&GetDMMessagesParams>,
) -> Result<GetDMMessagesResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    if let Some(value) = params {
        args.insert("params".into(), to_json(&value));
    }
    let response = api.execute_args_body("dm.getDMMessages#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `PATCH /api/v1/dm/{channelId}/messages/{messageId}`
pub fn edit_dm_message(
    api: &AppApi,
    channel_id: &str,
    message_id: &str,
    payload: &EditDMMessagePayload,
) -> Result<DMMessageItem, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body("dm.editDMMessage#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `DELETE /api/v1/dm/{channelId}/messages/{messageId}`
pub fn delete_dm_message(api: &AppApi, channel_id: &str, message_id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    let response = api.execute_args_body("dm.deleteDMMessage#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `GET /api/v1/users/@me/channels`
pub fn get_dm_channels(api: &AppApi, opts: Option<&GetDMChannelsOpts>) -> Result<Vec<DMChannel>, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = opts {
        args.insert("opts".into(), to_json(&value));
    }
    let response = api.execute_args_body("dm.getDMChannels#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/users/{userId}/dm`
pub fn get_dm_channel_by_user_id(api: &AppApi, user_id: i64) -> Result<GetDMChannelResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("userId".into(), to_json(&user_id));
    let response = api.execute_args_body("dm.getDMChannelByUserId#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/users/@me/channels`
pub fn create_group_dm(api: &AppApi, payload: &CreateGroupDMPayload) -> Result<CreateGroupDMResponse, ApiError> {
    let mut form = crate::rest::Multipart::new()
        .text("is_group", "true")
        .optional_text(
            "name",
            payload.name.as_deref().map(str::trim).filter(|name| !name.is_empty()),
        )
        .optional_file("avatar", payload.avatar.as_ref());
    for id in &payload.recipients {
        form = form.text("recipients[]", id);
    }
    let mut args = serde_json::Map::new();
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "dm.createGroupDM#1",
        &Value::Object(args),
        Target::Gateway,
        Some(form.body()),
    )?;
    response.json()
}

/// `PATCH /api/v1/dm/{channelId}/group`
pub fn update_group_dm(
    api: &AppApi,
    channel_id: &str,
    payload: &UpdateGroupDMPayload,
) -> Result<UpdateGroupDMResponse, ApiError> {
    let mut form = crate::rest::Multipart::new().optional_text("name", payload.name.as_deref().map(str::trim));
    match &payload.avatar {
        super::settings_model::Patch::Set(Some(file)) => form = form.file("avatar", file.clone()),
        super::settings_model::Patch::Set(None) => form = form.text("avatar", ""),
        _ => {}
    }
    for id in payload.add_recipients.iter().flatten() {
        form = form.text("add_recipients", id.to_string());
    }
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "dm.updateGroupDM#1",
        &Value::Object(args),
        Target::Gateway,
        Some(form.body()),
    )?;
    response.json()
}

/// `DELETE /api/v1/dm/{channelId}/group/recipients/{userId}`
pub fn remove_group_dm_member(
    api: &AppApi,
    channel_id: &str,
    user_id: i64,
) -> Result<RemoveGroupDMMemberResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("userId".into(), to_json(&user_id));
    let response = api.execute_args_body("dm.removeGroupDMMember#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct BlockedGroup {
    pub channel_id: String,
    pub name: Option<String>,
    pub icon: Option<String>,
}

fn valid_group_id(id: &str) -> bool {
    id.parse::<u64>().is_ok_and(|n| n != 0 && n.to_string() == id)
}

/// GET /api/v1/users/@me/blocked-groups
pub fn get_blocked_groups(api: &AppApi) -> Result<Vec<BlockedGroup>, ApiError> {
    let response = api.execute_args_body("dm.getBlockedGroups#1", &serde_json::json!({}), Target::Gateway, None)?;
    let groups: Vec<BlockedGroup> = response.json()?;
    if groups.iter().any(|g| !valid_group_id(&g.channel_id)) {
        return Err(ApiError::local(crate::i18n::tr("privacy.blockedGroups.loadError")));
    }
    Ok(groups)
}

/// DELETE /api/v1/users/@me/blocked-groups/{channelId} returns 204 with no JSON.
pub fn unblock_group(api: &AppApi, channel_id: &str) -> Result<(), ApiError> {
    if !valid_group_id(channel_id) {
        return Err(ApiError::local(crate::i18n::tr("privacy.blockedGroups.unblockError")));
    }
    let args = serde_json::json!({ "channelId": channel_id });
    api.execute_args_body("dm.unblockGroup#1", &args, Target::Gateway, None)?.bytes().map(drop)
}

/// `POST /api/v1/dm/{channelId}/group/leave`
pub fn leave_group_dm(api: &AppApi, channel_id: &str) -> Result<LeaveGroupDMResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body("dm.leaveGroupDM#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `DELETE /api/v1/users/@me/channels/{channelId}`
pub fn close_dm(api: &AppApi, channel_id: &str) -> Result<CloseDMResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body("dm.closeDM#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/dm/{channelId}/group/transfer`
pub fn transfer_group_dm_ownership(
    api: &AppApi,
    channel_id: &str,
    payload: &TransferGroupDMOwnershipPayload,
) -> Result<TransferGroupDMOwnershipResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "dm.transferGroupDMOwnership#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/dm/{channelId}/messages/pinned`
pub fn get_dm_pinned_messages(api: &AppApi, channel_id: &str) -> Result<Vec<DMMessageItem>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body("dm.getDMPinnedMessages#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/dm/{channelId}/messages/{messageId}/pin`
pub fn pin_dm_message(api: &AppApi, channel_id: &str, message_id: &str) -> Result<DMMessageItem, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    let response = api.execute_args_body("dm.pinDMMessage#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `DELETE /api/v1/dm/{channelId}/messages/{messageId}/pin`
pub fn unpin_dm_message(api: &AppApi, channel_id: &str, message_id: &str) -> Result<DMMessageItem, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("messageId".into(), to_json(&message_id));
    let response = api.execute_args_body("dm.unpinDMMessage#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}
