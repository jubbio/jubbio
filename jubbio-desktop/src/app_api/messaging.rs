//! Message routes of `src/api/message.ts`, `dm.ts`, `polls.ts`, `unread.ts` and the component
//! interaction call of `MessageComponents.tsx`. Rows stay raw JSON: `stores::messages` normalises
//! them with the same code as gateway events, so a REST field is never lost to a narrow model.
use reqwest::Method;
use serde_json::{json, Value};

use super::{ApiError, AppApi, MessageQuery};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatScope<'a> {
    Guild { guild_id: &'a str, channel_id: &'a str },
    Dm { channel_id: &'a str },
}

impl ChatScope<'_> {
    fn messages(&self) -> String {
        match self {
            Self::Guild { guild_id, channel_id } => format!("/api/v1/guilds/{guild_id}/channels/{channel_id}/messages"),
            Self::Dm { channel_id } => format!("/api/v1/dm/{channel_id}/messages"),
        }
    }

    fn send_path(&self) -> String {
        match self {
            Self::Guild { .. } => self.messages(),
            Self::Dm { channel_id } => format!("/api/v1/messages/dm/{channel_id}"),
        }
    }
}

/// Body of a text send. `content` must already use `:shortcodes:`.
#[derive(Debug, Clone, Default)]
pub struct OutgoingMessage {
    pub sticker_ids: Vec<String>,
    pub content: String,
    pub reply_to_id: Option<String>,
    pub nonce: Option<String>,
    /// `{url, width, height, filename}` of a GIF sent from the picker (React `payload.gif`).
    pub gif: Option<Value>,
    pub expires_in_seconds: Option<i64>,
    pub expires_at: Option<String>,
    pub mentions: Option<crate::rest::message::MentionPayload>,
}

impl AppApi {
    /// `GET .../messages?limit&before&after&around`
    pub fn message_page(&self, scope: ChatScope<'_>, query: &MessageQuery) -> Result<Value, ApiError> {
        let mut params: Vec<(&str, String)> = Vec::new();
        if let Some(limit) = query.limit {
            params.push(("limit", limit.to_string()));
        }
        for (key, value) in [
            ("before", &query.before),
            ("after", &query.after),
            ("around", &query.around),
        ] {
            if let Some(value) = value {
                params.push((key, value.clone()));
            }
        }
        self.get(&scope.messages(), params)
    }

    pub fn post_message(&self, scope: ChatScope<'_>, message: &OutgoingMessage) -> Result<Value, ApiError> {
        let mut body = json!({ "content": message.content, "reply_to_id": message.reply_to_id });
        if let Some(nonce) = &message.nonce {
            body["nonce"] = json!(nonce);
        }
        if !message.sticker_ids.is_empty() { body["sticker_ids"] = json!(message.sticker_ids); }
        if let Some(gif) = &message.gif {
            body["gif"] = gif.clone();
        }
        if let Some(seconds) = message.expires_in_seconds {
            body["expires_in_seconds"] = json!(seconds);
        }
        if let Some(deadline) = &message.expires_at {
            body["expires_at"] = json!(deadline);
        }
        if let Some(mentions) = &message.mentions {
            body["mentions"] = json!(mentions);
        }
        self.send(self.request(Method::POST, &scope.send_path()).json(&body), true, crate::api_feedback::Options { skip_rate_limit: true, ..Default::default() })?.json()
    }

    pub fn patch_message(&self, scope: ChatScope<'_>, message_id: &str, content: &str) -> Result<Value, ApiError> {
        let path = format!("{}/{message_id}", scope.messages());
        self.run(self.request(Method::PATCH, &path).json(&json!({ "content": content })))
    }

    pub fn remove_message(&self, scope: ChatScope<'_>, message_id: &str) -> Result<(), ApiError> {
        let path = format!("{}/{message_id}", scope.messages());
        self.run_unit(self.request(Method::DELETE, &path))
    }

    /// `PUT` pins, `DELETE` unpins: `.../messages/{id}/pin`.
    pub fn set_message_pinned(&self, scope: ChatScope<'_>, message_id: &str, pinned: bool) -> Result<(), ApiError> {
        let path = format!("{}/{message_id}/pin", scope.messages());
        let method = if pinned { Method::PUT } else { Method::DELETE };
        self.run_unit(self.request(method, &path))
    }

    /// `POST .../messages/{id}/ack`. Guild channels send `{manual}`, DMs an empty body.
    pub fn ack_message(&self, scope: ChatScope<'_>, message_id: &str) -> Result<(), ApiError> {
        let path = format!("{}/{message_id}/ack", scope.messages());
        let request = self.request(Method::POST, &path);
        let request = match scope {
            ChatScope::Guild { .. } => request.json(&json!({ "manual": false })),
            ChatScope::Dm { .. } => request,
        };
        self.run_unit(request)
    }

    /// `POST /api/v1/channels/{channelId}/typing` — the typing indicator (React
    /// `instanceApi.sendInstanceTyping`). Works for both guild channels and DMs by channel id.
    pub fn trigger_typing(&self, channel_id: &str) -> Result<(), ApiError> {
        let path = format!("/api/v1/channels/{channel_id}/typing");
        self.run_unit(self.request(Method::POST, &path))
    }

    /// `PUT .../polls/{message}/answers/{answer}` and `DELETE .../answers/{answer}/vote`.
    pub fn set_poll_vote(
        &self,
        guild_id: &str,
        channel_id: &str,
        message_id: &str,
        answer_id: &str,
        voted: bool,
    ) -> Result<(), ApiError> {
        let base = format!("/api/v1/guilds/{guild_id}/channels/{channel_id}/polls/{message_id}/answers/{answer_id}");
        if voted {
            self.run_unit(self.request(Method::PUT, &base))
        } else {
            self.run_unit(self.request(Method::DELETE, &format!("{base}/vote")))
        }
    }

    /// `POST /api/v1/interactions/component` (button: `component_type` 2).
    pub fn component_interaction(&self, body: &Value) -> Result<(), ApiError> {
        self.run_unit(self.request(Method::POST, "/api/v1/interactions/component").json(body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_follow_the_web_paths() {
        let guild = ChatScope::Guild {
            guild_id: "1",
            channel_id: "2",
        };
        let dm = ChatScope::Dm { channel_id: "3" };
        assert_eq!(guild.messages(), "/api/v1/guilds/1/channels/2/messages");
        assert_eq!(guild.send_path(), guild.messages());
        assert_eq!(dm.messages(), "/api/v1/dm/3/messages");
        assert_eq!(dm.send_path(), "/api/v1/messages/dm/3");
    }
}
