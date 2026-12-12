//! Projects the accepted presence state into the status line used by friend cards.
use serde_json::Value;

#[derive(Default, Debug, PartialEq, Clone)]
pub(crate) struct StatusLine {
    pub text: String,
    pub emoji: Option<String>,
    pub activity: bool,
    pub activity_name: String,
}

pub(crate) fn status_line(
    live: Option<&Value>,
    user: Option<&Value>,
    dm: Option<&Value>,
) -> StatusLine {
    let offline = live.is_some_and(|row| {
        matches!(
            row["status"].as_str().or_else(|| row["state"].as_str()),
            Some("offline" | "invisible")
        )
    });
    if !offline {
        let activities = live.and_then(|row| row["activities"].as_array());
        let usable = |activity: &&Value| {
            activity["name"]
                .as_str()
                .is_some_and(|name| !name.is_empty())
                && activity["type"] != 4
                && activity["type"] != "custom"
                // "Playing Spotify" would be wrong: a track is shown by the activity card instead
                && activity["type"].as_f64() != Some(2.0)
                && activity["type"] != "listening"
        };
        if let Some(activity) = activities.and_then(|rows| {
            rows.iter()
                .filter(usable)
                .find(|row| row["type"] == 0 || row["type"] == "playing")
                .or_else(|| rows.iter().find(usable))
        }) {
            let name = activity["name"].as_str().unwrap();
            return StatusLine {
                text: crate::i18n::format("member.playing", &[("name", &(name).to_string())]),
                activity: true,
                emoji: None,
                activity_name: name.to_owned(),
            };
        }
    }
    // An explicit null from the accepted socket state clears every older fallback.
    let custom = live
        .and_then(|row| row.get("custom_status").or_else(|| row.get("customStatus")))
        .or_else(|| user.and_then(|row| row.get("custom_status")))
        .or_else(|| dm.and_then(|row| row.get("custom_status")));
    let text = custom
        .and_then(|row| row["text"].as_str())
        .unwrap_or_default()
        .to_owned();
    let emoji = custom
        .and_then(|row| row["emoji"].as_str())
        .filter(|emoji| !emoji.is_empty())
        .map(str::to_owned);
    StatusLine {
        text,
        emoji,
        activity: false,
        activity_name: String::new(),
    }
}

pub(crate) fn emoji_url(emoji: &str) -> String {
    if let Some(id) = emoji
        .strip_suffix('>')
        .and_then(|emoji| emoji.rsplit(':').next())
        .filter(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()))
        .filter(|_| emoji.starts_with("<:") || emoji.starts_with("<a:"))
    {
        return crate::chat::emoji::guild_emoji_url(id, emoji.starts_with("<a:"));
    }
    crate::chat::emoji::twemoji_url(emoji)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn playing_precedes_custom_status_and_other_activities() {
        let live = json!({"activities":[{"type":2,"name":"Music"},{"type":0,"name":"Valorant"}],
            "custom_status":{"text":"Merhaba","emoji":"👋"}});
        assert_eq!(
            status_line(Some(&live), None, None),
            StatusLine {
                text: crate::i18n::format("member.playing", &[("name", "Valorant")]),
                activity: true,
                emoji: None,
                activity_name: "Valorant".into()
            }
        );
    }

    #[test]
    fn cleared_status_never_revives_a_dm_or_snapshot_fallback() {
        let old = json!({"custom_status":{"text":"old"}});
        assert_eq!(
            status_line(Some(&json!({"custom_status":null})), Some(&old), Some(&old)),
            StatusLine::default()
        );
        let emoji_only = json!({"custom_status":{"text":"","emoji":"👋"}});
        assert_eq!(
            status_line(Some(&emoji_only), None, None).emoji.as_deref(),
            Some("👋")
        );
    }

    #[test]
    fn a_listening_activity_never_reads_as_playing() {
        let live = json!({"activities":[{"type":2.0,"name":"Spotify","details":"Song"}],
            "custom_status":{"text":"busy"}});
        let line = status_line(Some(&live), None, None);
        assert!(!line.activity);
        assert_eq!(line.text, "busy");
    }
    #[test]
    fn empty_activities_restore_custom_status_and_offline_hides_games() {
        let live = json!({"status":"offline","activities":[{"type":"playing","name":"Game"}],
            "custom_status":{"text":"Dinleniyorum","emoji":"😴"}});
        let line = status_line(Some(&live), None, None);
        assert!(!line.activity);
        assert_eq!(line.text, "Dinleniyorum");
        assert_eq!(line.emoji.as_deref(), Some("😴"));
        assert!(emoji_url("<a:wave:123>").ends_with("/123.gif"));
        assert!(emoji_url("❤️").ends_with("/2764.png"));
    }
}
