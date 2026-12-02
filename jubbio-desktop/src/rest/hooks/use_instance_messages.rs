use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UseInstanceChatParams {
    #[serde(rename = "channelId", default, deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UseInstanceChatReturn {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub messages: Vec<crate::rest::stores::instance_store::InstanceMessage>,
    #[serde(rename = "isLoading", default, deserialize_with = "crate::rest::lenient::bool")]
    pub is_loading: bool,
    #[serde(rename = "hasMore", default, deserialize_with = "crate::rest::lenient::bool")]
    pub has_more: bool,
    #[serde(
        rename = "typingUserIds",
        default,
        deserialize_with = "crate::rest::lenient::or_default"
    )]
    pub typing_user_ids: Vec<i64>,
}

/// `POST /api/v1/guilds/{useInstanceStore(s => s.activeInstanceGuildId)}/channels/{channelId}/messages`
pub fn send_message(
    api: &AppApi,
    instance_base: Option<&str>,
    args0: &UseInstanceChatParams,
    use_instance_store: Option<&serde_json::Value>,
) -> Result<crate::rest::message::ApiMessageItem, ApiError> {
    let mut args = serde_json::Map::new();
    flatten(&mut args, args0);
    if let Some(value) = use_instance_store {
        args.insert("useInstanceStore".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/hooks/useInstanceMessages.ts.useInstanceChat#1",
        &Value::Object(args),
        match instance_base {
            Some(base) => Target::Instance(base),
            None => Target::Gateway,
        },
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{useInstanceStore(s => s.activeInstanceGuildId)}/channels/{channelId}/messages`
pub fn send_message_with_attachments(
    api: &AppApi,
    instance_base: Option<&str>,
    args0: &UseInstanceChatParams,
    use_instance_store: Option<&serde_json::Value>,
) -> Result<crate::rest::message::ApiMessageItem, ApiError> {
    let mut args = serde_json::Map::new();
    flatten(&mut args, args0);
    if let Some(value) = use_instance_store {
        args.insert("useInstanceStore".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/hooks/useInstanceMessages.ts.useInstanceChat#2",
        &Value::Object(args),
        match instance_base {
            Some(base) => Target::Instance(base),
            None => Target::Gateway,
        },
        None,
    )?;
    response.json()
}

/// `PATCH /api/v1/guilds/{useInstanceStore(s => s.activeInstanceGuildId)}/channels/{channelId}/messages/{messageId}`
pub fn edit_message(
    api: &AppApi,
    instance_base: Option<&str>,
    args0: &UseInstanceChatParams,
    use_instance_store: Option<&serde_json::Value>,
    message_id: Option<&serde_json::Value>,
    content: Option<&serde_json::Value>,
) -> Result<crate::rest::message::ApiMessageItem, ApiError> {
    let mut args = serde_json::Map::new();
    flatten(&mut args, args0);
    if let Some(value) = use_instance_store {
        args.insert("useInstanceStore".into(), value.clone());
    }
    if let Some(value) = message_id {
        args.insert("messageId".into(), value.clone());
    }
    if let Some(value) = content {
        args.insert("content".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/hooks/useInstanceMessages.ts.useInstanceChat#3",
        &Value::Object(args),
        match instance_base {
            Some(base) => Target::Instance(base),
            None => Target::Gateway,
        },
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/guilds/{useInstanceStore(s => s.activeInstanceGuildId)}/channels/{channelId}/messages/{messageId}`
pub fn delete_message(
    api: &AppApi,
    instance_base: Option<&str>,
    args0: &UseInstanceChatParams,
    use_instance_store: Option<&serde_json::Value>,
    message_id: Option<&serde_json::Value>,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    flatten(&mut args, args0);
    if let Some(value) = use_instance_store {
        args.insert("useInstanceStore".into(), value.clone());
    }
    if let Some(value) = message_id {
        args.insert("messageId".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/hooks/useInstanceMessages.ts.useInstanceChat#4",
        &Value::Object(args),
        match instance_base {
            Some(base) => Target::Instance(base),
            None => Target::Gateway,
        },
        None,
    )?;
    response.json()
}

/// `POST /api/v1/guilds/{useInstanceStore(s => s.activeInstanceGuildId)}/channels/{channelId}/messages/{messageId}/pin`
pub fn pin_message(
    api: &AppApi,
    instance_base: Option<&str>,
    args0: &UseInstanceChatParams,
    use_instance_store: Option<&serde_json::Value>,
    message_id: Option<&serde_json::Value>,
) -> Result<crate::rest::message::ApiMessageItem, ApiError> {
    let mut args = serde_json::Map::new();
    flatten(&mut args, args0);
    if let Some(value) = use_instance_store {
        args.insert("useInstanceStore".into(), value.clone());
    }
    if let Some(value) = message_id {
        args.insert("messageId".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/hooks/useInstanceMessages.ts.useInstanceChat#5",
        &Value::Object(args),
        match instance_base {
            Some(base) => Target::Instance(base),
            None => Target::Gateway,
        },
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/guilds/{useInstanceStore(s => s.activeInstanceGuildId)}/channels/{channelId}/messages/{messageId}/pin`
pub fn unpin_message(
    api: &AppApi,
    instance_base: Option<&str>,
    args0: &UseInstanceChatParams,
    use_instance_store: Option<&serde_json::Value>,
    message_id: Option<&serde_json::Value>,
) -> Result<crate::rest::message::ApiMessageItem, ApiError> {
    let mut args = serde_json::Map::new();
    flatten(&mut args, args0);
    if let Some(value) = use_instance_store {
        args.insert("useInstanceStore".into(), value.clone());
    }
    if let Some(value) = message_id {
        args.insert("messageId".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/hooks/useInstanceMessages.ts.useInstanceChat#6",
        &Value::Object(args),
        match instance_base {
            Some(base) => Target::Instance(base),
            None => Target::Gateway,
        },
        None,
    )?;
    response.json()
}

/// `PUT /api/v1/guilds/{useInstanceStore(s => s.activeInstanceGuildId)}/channels/{channelId}/messages/{messageId}/reactions/{emoji}`
pub fn add_reaction(
    api: &AppApi,
    instance_base: Option<&str>,
    args0: &UseInstanceChatParams,
    use_instance_store: Option<&serde_json::Value>,
    message_id: Option<&serde_json::Value>,
    emoji: Option<&serde_json::Value>,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    flatten(&mut args, args0);
    if let Some(value) = use_instance_store {
        args.insert("useInstanceStore".into(), value.clone());
    }
    if let Some(value) = message_id {
        args.insert("messageId".into(), value.clone());
    }
    if let Some(value) = emoji {
        args.insert("emoji".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/hooks/useInstanceMessages.ts.useInstanceChat#7",
        &Value::Object(args),
        match instance_base {
            Some(base) => Target::Instance(base),
            None => Target::Gateway,
        },
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/guilds/{useInstanceStore(s => s.activeInstanceGuildId)}/channels/{channelId}/messages/{messageId}/reactions/{emoji}`
pub fn remove_reaction(
    api: &AppApi,
    instance_base: Option<&str>,
    args0: &UseInstanceChatParams,
    use_instance_store: Option<&serde_json::Value>,
    message_id: Option<&serde_json::Value>,
    emoji: Option<&serde_json::Value>,
) -> Result<crate::rest::reactions::RemovedReactions, ApiError> {
    let mut args = serde_json::Map::new();
    flatten(&mut args, args0);
    if let Some(value) = use_instance_store {
        args.insert("useInstanceStore".into(), value.clone());
    }
    if let Some(value) = message_id {
        args.insert("messageId".into(), value.clone());
    }
    if let Some(value) = emoji {
        args.insert("emoji".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/hooks/useInstanceMessages.ts.useInstanceChat#8",
        &Value::Object(args),
        match instance_base {
            Some(base) => Target::Instance(base),
            None => Target::Gateway,
        },
        None,
    )?;
    response.json()
}
