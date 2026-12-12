use serde_json::Value;

pub(crate) struct Activity {
    pub name: String,
    pub image: Option<String>,
    /// Milliseconds since the epoch, matching PresenceActivity.timestamps.start.
    pub start: Option<i64>,
    /// Set for a "Listening to Spotify" activity (type 2).
    pub listening: Option<Listening>,
}

pub(crate) struct Listening {
    pub title: String,
    pub artists: String,
    /// Only ever an `https://open.spotify.com/...` link.
    pub url: Option<String>,
    /// End of the track, milliseconds since the epoch.
    pub end: Option<i64>,
}

/// The gateway sends activity types as floats (`2.0`) as well as integers and names.
fn kind(row: &Value) -> Option<&'static str> {
    let number = row["type"].as_f64().or_else(|| row["type"].as_str()?.parse().ok());
    match (row["type"].as_str(), number) {
        (Some("playing"), _) | (_, Some(0.0)) => Some("playing"),
        (Some("listening"), _) | (_, Some(2.0)) => Some("listening"),
        _ => None,
    }
}

pub(super) fn is_listening(row: &Value) -> bool {
    kind(row) == Some("listening")
}

fn millis(value: &Value) -> Option<i64> {
    // the gateway's numbers arrive as floats (`1796690658000.0`)
    value
        .as_i64()
        .or_else(|| value.as_f64().map(|value| value as i64))
        .or_else(|| value.as_str()?.parse().ok())
        .filter(|value| *value > 0)
}

pub(crate) fn spotify_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://open.spotify.com/")?;
    (!rest.is_empty() && !rest.contains(char::is_whitespace)).then(|| url.to_owned())
}

impl Activity {
    pub fn from_presence(live: &Value) -> Option<Self> {
        let status = live["status"].as_str().or_else(|| live["state"].as_str());
        if matches!(status, Some("offline" | "invisible")) {
            return None;
        }
        let rows = live["activities"].as_array()?;
        let named = |row: &&Value| row["name"].as_str().is_some_and(|name| !name.trim().is_empty());
        let track = |row: &&Value| is_listening(row) && row["details"].as_str().is_some_and(|title| !title.trim().is_empty());
        let row = rows
            .iter()
            .filter(named)
            .find(|row| kind(row) == Some("playing"))
            .or_else(|| rows.iter().filter(named).find(track))
            .or_else(|| rows.iter().filter(named).find(|row| !is_listening(row)))?;
        let listening = is_listening(row).then(|| Listening {
            title: row["details"].as_str().unwrap_or_default().to_owned(),
            artists: row["state"].as_str().unwrap_or_default().to_owned(),
            url: row["url"].as_str().and_then(spotify_url),
            end: millis(&row["timestamps"]["end"]),
        });
        let start = millis(&row["timestamps"]["start"]);
        Some(Self {
            name: row["name"].as_str()?.to_owned(),
            image: row["assets"]["large_image"]
                .as_str()
                .filter(|url| !url.trim().is_empty())
                .map(str::to_owned),
            start,
            listening,
        })
    }
}

pub(super) fn elapsed_label(now_ms: i64, start_ms: i64) -> String {
    // Subtract before truncating, as React does; truncating each timestamp separately
    // advances the timer by a second when the start contains fractional seconds.
    let seconds = now_ms.saturating_sub(start_ms).max(0) / 1000;
    let (hours, minutes, rest) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    if hours > 0 {
        format!("{hours:02}:{minutes:02}:{rest:02}")
    } else {
        format!("{minutes:02}:{rest:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn playing_activity_and_string_timestamp_are_preserved() {
        let activity = Activity::from_presence(&json!({"status":"online","activities":[
            {"type":"listening","name":"Music"},
            {"type":"playing","name":"Game","timestamps":{"start":"1800000000800"},"assets":{"large_image":"https://cdn.example/cover.png"}}
        ]})).unwrap();
        assert_eq!(activity.name, "Game");
        assert_eq!(activity.start, Some(1800000000800));
        assert_eq!(activity.image.as_deref(), Some("https://cdn.example/cover.png"));
    }
    #[test]
    fn a_track_becomes_a_listening_activity_and_a_game_still_wins() {
        let live = json!({"status":"online","activities":[
            {"type":2.0,"name":"Spotify","details":"Song","state":"A, B","url":"https://open.spotify.com/track/1",
             "timestamps":{"start":1800000000000.0,"end":1800000200000.0},"assets":{"large_image":"https://i.scdn.co/image/x"}}
        ]});
        let activity = Activity::from_presence(&live).unwrap();
        let listening = activity.listening.as_ref().unwrap();
        assert_eq!((listening.title.as_str(), listening.artists.as_str()), ("Song", "A, B"));
        assert_eq!(listening.url.as_deref(), Some("https://open.spotify.com/track/1"));
        assert_eq!(listening.end, Some(1800000200000));
        assert_eq!(activity.start, Some(1800000000000));
        let both = json!({"status":"online","activities":[
            {"type":2,"name":"Spotify","details":"Song"}, {"type":0,"name":"Game"}]});
        let game = Activity::from_presence(&both).unwrap();
        assert_eq!(game.name, "Game");
        assert!(game.listening.is_none());
    }
    #[test]
    fn a_listening_activity_without_a_track_or_with_a_foreign_link_is_not_shown_as_one() {
        assert!(Activity::from_presence(&json!({"status":"online","activities":[{"type":2,"name":"Spotify"}]})).is_none());
        let live = json!({"status":"online","activities":[{"type":2,"name":"Spotify","details":"Song","url":"https://evil.example/x"}]});
        assert!(Activity::from_presence(&live).unwrap().listening.unwrap().url.is_none());
    }
    #[test]
    fn a_float_start_still_starts_the_timer() {
        let live = json!({"status":"online","activities":[{"type":0.0,"name":"Game","timestamps":{"start":1800000000800.0}}]});
        assert_eq!(Activity::from_presence(&live).unwrap().start, Some(1800000000800));
    }
    #[test]
    fn invisible_presence_never_exposes_an_activity() {
        assert!(
            Activity::from_presence(&json!({"state":"invisible","activities":[{"type":"playing","name":"Game"}]}))
                .is_none()
        );
    }
    #[test]
    fn timer_matches_react_at_fractional_second_and_hour_boundaries() {
        assert_eq!(elapsed_label(1200, 800), "00:00");
        assert_eq!(elapsed_label(1800, 800), "00:01");
        assert_eq!(elapsed_label(1000, 2000), "00:00");
        assert_eq!(elapsed_label(3601800, 800), "01:00:01");
    }
}
