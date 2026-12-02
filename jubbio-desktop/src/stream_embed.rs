//! Platform embeds use the same channel normalization and endpoints as LiveFeed/FeaturedCarousel.
use serde::{Deserialize, Serialize};

const PREFIX: &str = "jubbio-stream:";
/// Host in the player page URL; Twitch requires the `parent` parameter to match it.
#[cfg(windows)]
pub(crate) const HOST: &str = "embed.localhost";
#[cfg(not(windows))]
pub(crate) const HOST: &str = "localhost";

#[derive(Serialize, Deserialize)]
pub(crate) struct StreamEmbed {
    platform: String,
    channel: String,
    chat: bool,
    label: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    chat_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    chat_corner_radius: Option<u8>,
}

impl StreamEmbed {
    pub fn source(platform: &str, channel: &str, chat: bool, label: &str) -> Option<String> {
        Self::new(platform, channel, chat, label)?.to_source()
    }

    pub fn new(platform: &str, channel: &str, chat: bool, label: &str) -> Option<Self> {
        if !matches!(platform, "twitch" | "kick" | "youtube") {
            return None;
        }
        let raw = channel.trim();
        let mut slug = raw;
        for prefix in [
            "https://www.twitch.tv/",
            "https://twitch.tv/",
            "http://twitch.tv/",
            "https://www.kick.com/",
            "https://kick.com/",
            "http://kick.com/",
            "https://youtube.com/channel/",
            "https://www.youtube.com/channel/",
        ] {
            if raw.to_ascii_lowercase().starts_with(prefix) {
                slug = &raw[prefix.len()..];
                break;
            }
        }
        let slug = slug.split(['?', '/', '#']).next()?.trim();
        if slug.is_empty()
            || !slug
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'@'))
        {
            return None;
        }
        Some(Self {
            platform: platform.into(),
            channel: slug.into(),
            chat,
            label: label.into(),
            chat_only: false,
            chat_corner_radius: None,
        })
    }

    pub fn to_source(&self) -> Option<String> {
        Some(format!("{PREFIX}{}", serde_json::to_string(self).ok()?))
    }

    pub fn with_chat_corner_radius(mut self, radius: u8) -> Self {
        self.chat_corner_radius = Some(radius);
        self
    }

    #[cfg(windows)]
    pub fn chat_corner_radius(&self) -> u8 {
        self.chat_corner_radius.unwrap_or(16)
    }

    pub fn parse(source: &str) -> Option<Self> {
        serde_json::from_str(source.strip_prefix(PREFIX)?).ok()
    }
    pub fn is_source(source: &str) -> bool {
        source.starts_with(PREFIX)
    }

    /// Load the platform chat for an offline stream without requesting its player iframe.
    pub fn chat_only_source(mut self) -> Option<String> {
        self.chat_url()?;
        self.chat_only = true;
        self.to_source()
    }

    /// The platform's normal watch page, for the browser fallback.
    #[cfg(any(target_os = "linux", test))]
    pub fn watch_url(&self) -> Option<String> {
        match self.platform.as_str() {
            "twitch" => Some(format!("https://www.twitch.tv/{}", self.channel)),
            "kick" => Some(format!("https://kick.com/{}", self.channel)),
            "youtube" => Some(format!("https://www.youtube.com/channel/{}", self.channel)),
            _ => None,
        }
    }

    pub fn chat_url(&self) -> Option<String> {
        if !self.chat {
            return None;
        }
        match self.platform.as_str() {
            "twitch" => Some(format!(
                "https://www.twitch.tv/embed/{}/chat?parent={HOST}&darkpopout",
                self.channel
            )),
            "kick" => Some(format!("https://kick.com/popout/{}/chat", self.channel)),
            _ => None,
        }
    }

    pub fn html(&self) -> String {
        if self.chat_only {
            return "<!doctype html><meta charset=utf-8>".into();
        }
        let player = match self.platform.as_str() {
            "twitch" => format!(
                "https://player.twitch.tv/?channel={}&parent={HOST}&muted=true",
                self.channel
            ),
            "kick" => format!("https://player.kick.com/{}?muted=true", self.channel),
            "youtube" => format!(
                "https://www.youtube.com/embed/live_stream?channel={}&mute=1",
                self.channel
            ),
            _ => String::new(),
        };
        include_str!("../tools/stream-player.html")
            .replace("__PLAYER__", &escape(&player))
            .replace(
                "__CHAT_CLASS__",
                if self.chat_url().is_some() { "chat-enabled" } else { "" },
            )
            .replace("__CHAT_LABEL__", &escape(&self.label))
    }
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn twitch_full_url_normalizes_and_uses_its_actual_parent_origin() {
        let source = StreamEmbed::source("twitch", "https://www.twitch.tv/example?ref=app", true, "Sohbet").unwrap();
        let embed = StreamEmbed::parse(&source).unwrap();
        assert_eq!(embed.channel, "example");
        assert!(embed
            .html()
            .contains(&format!("https://player.twitch.tv/?channel=example&amp;parent={HOST}&amp;muted=true")));
        assert!(embed
            .chat_url()
            .unwrap()
            .contains(&format!("/embed/example/chat?parent={HOST}")));
    }
    #[test]
    fn kick_chat_is_native_and_youtube_has_no_unsupported_chat() {
        let kick = StreamEmbed::parse(&StreamEmbed::source("kick", "example", true, "Sohbet").unwrap()).unwrap();
        assert_eq!(kick.chat_url().as_deref(), Some("https://kick.com/popout/example/chat"));
        assert_eq!(kick.watch_url().as_deref(), Some("https://kick.com/example"));
        assert!(!kick.html().contains("popout"));
        let youtube = StreamEmbed::parse(
            &StreamEmbed::source("youtube", "https://www.youtube.com/channel/UC_test", true, "Chat").unwrap(),
        )
        .unwrap();
        assert!(youtube.html().contains("live_stream?channel=UC_test"));
        assert!(youtube.chat_url().is_none());
    }
    #[test]
    fn offline_kick_chat_keeps_the_chat_url_without_loading_a_player() {
        let source = StreamEmbed::new("kick", "https://kick.com/example", true, "Chat")
            .unwrap()
            .with_chat_corner_radius(6)
            .chat_only_source()
            .unwrap();
        let embed = StreamEmbed::parse(&source).unwrap();
        assert_eq!(embed.chat_url().as_deref(), Some("https://kick.com/popout/example/chat"));
        assert_eq!(embed.chat_corner_radius, Some(6));
        assert!(!embed.html().contains("<iframe"));
    }
    #[test]
    fn invalid_or_missing_channels_never_become_embed_urls() {
        for value in ["", "https://other.example/stream", "\"><script>", "a b"] {
            assert!(StreamEmbed::source("twitch", value, true, "Chat").is_none());
        }
        assert!(StreamEmbed::source("unknown", "user", true, "Chat").is_none());
    }
}
