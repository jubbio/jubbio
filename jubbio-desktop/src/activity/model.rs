use serde_json::Value;

pub(crate) struct Activity {
    pub name: String,
    pub image: Option<String>,
    /// Milliseconds since the epoch, matching PresenceActivity.timestamps.start.
    pub start: Option<i64>,
}

impl Activity {
    pub fn from_presence(live: &Value) -> Option<Self> {
        let status = live["status"].as_str().or_else(|| live["state"].as_str());
        if matches!(status, Some("offline" | "invisible")) {
            return None;
        }
        let rows = live["activities"].as_array()?;
        let named = |row: &&Value| row["name"].as_str().is_some_and(|name| !name.trim().is_empty());
        // Only a game is "playing": listening, watching, streaming and custom statuses used to be shown as one
        // whenever no game was listed.
        let row = rows.iter().filter(named).find(|row| is_playing(&row["type"]))?;
        // the gateway's numbers arrive as floats (`1796690658000.0`)
        let start = row["timestamps"]["start"]
            .as_i64()
            .or_else(|| row["timestamps"]["start"].as_f64().map(|start| start as i64))
            .or_else(|| row["timestamps"]["start"].as_str()?.parse().ok())
            .filter(|start| *start > 0);
        Some(Self {
            name: row["name"].as_str()?.to_owned(),
            image: row["assets"]["large_image"]
                .as_str()
                .filter(|url| !url.trim().is_empty())
                .map(str::to_owned),
            start,
        })
    }
}

/// `type` of a game activity: 0 (also as `0.0` or "0") or "playing"; an activity without a type is a game too.
pub(crate) fn is_playing(kind: &Value) -> bool {
    match kind {
        Value::Null => true,
        Value::Number(number) => number.as_f64() == Some(0.0),
        Value::String(text) => matches!(text.trim().to_ascii_lowercase().as_str(), "" | "0" | "playing" | "game"),
        _ => false,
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
    fn a_float_start_still_starts_the_timer() {
        let live = json!({"status":"online","activities":[{"type":0.0,"name":"Game","timestamps":{"start":1800000000800.0}}]});
        assert_eq!(Activity::from_presence(&live).unwrap().start, Some(1800000000800));
    }
    #[test]
    fn other_activities_are_not_shown_as_a_game() {
        for kind in [json!("listening"), json!(2), json!(4), json!("custom"), json!("streaming")] {
            let live = json!({"status":"online","activities":[{"type":kind,"name":"Spotify"}]});
            assert!(Activity::from_presence(&live).is_none(), "{kind}");
        }
        let live = json!({"status":"online","activities":[{"name":"Game"}]});
        assert_eq!(Activity::from_presence(&live).unwrap().name, "Game");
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
