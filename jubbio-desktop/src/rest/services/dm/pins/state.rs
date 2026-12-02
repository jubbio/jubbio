use serde::{Deserialize, Serialize};

/// Authoritative per-user conversation pin state (community-service repositories.DMPinState).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DMPinState {
    #[serde(deserialize_with = "crate::rest::lenient::string_or_empty")]
    pub channel_id: String,
    #[serde(deserialize_with = "required_nullable_string")]
    pub pinned_at: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string_or_empty")]
    pub pin_updated_at: String,
}

fn required_nullable_string<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    Option::<String>::deserialize(deserializer)
}

impl DMPinState {
    pub fn valid(&self) -> bool {
        !self.channel_id.is_empty()
            && !self.channel_id.starts_with('0')
            && self.channel_id.bytes().all(|c| c.is_ascii_digit())
            && chrono::DateTime::parse_from_rfc3339(&self.pin_updated_at).is_ok()
            && self
                .pinned_at
                .as_ref()
                .is_none_or(|date| chrono::DateTime::parse_from_rfc3339(date).is_ok())
    }

    pub fn newer_than(&self, previous: Option<&str>) -> bool {
        let Ok(next) = chrono::DateTime::parse_from_rfc3339(&self.pin_updated_at) else {
            return false;
        };
        previous
            .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
            .is_none_or(|old| next > old)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pin_update_order_uses_timestamps_not_arrival_order() {
        let newer = DMPinState {
            channel_id: "77".into(),
            pinned_at: None,
            pin_updated_at: "2026-11-10T15:00:00.002Z".into(),
        };
        assert!(newer.valid());
        assert!(newer.newer_than(Some("2026-11-10T15:00:00.001Z")));
        assert!(!newer.newer_than(Some("2026-11-10T15:00:00.003Z")));
        assert!(!newer.newer_than(Some("2026-11-10T18:00:00.002+03:00")));
    }
    #[test]
    fn malformed_socket_states_cannot_overwrite_a_pin() {
        assert!(
            serde_json::from_str::<DMPinState>(r#"{"channel_id":"77","pin_updated_at":"2026-11-10T15:00:00Z"}"#)
                .is_err()
        );
        let invalid = DMPinState {
            channel_id: "0".into(),
            pinned_at: None,
            pin_updated_at: "bad-date".into(),
        };
        assert!(!invalid.valid());
    }
}
