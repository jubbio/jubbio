//! Keep the public directory limited to standalone, non-restricted text rooms.
//! A missing or unknown type must not silently become a text channel.
use serde::Deserialize;

pub(super) fn valid_id(id: &str) -> bool {
    !id.starts_with('0') && id.bytes().all(|b| b.is_ascii_digit()) && id.parse::<i64>().is_ok_and(|i| i > 0)
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct ChannelAccess {
    #[serde(rename = "type")]
    pub(super) kind: String,
    is_private: bool,
    is_nsfw: bool,
    parent_id: Option<String>,
}

impl ChannelAccess {
    pub(super) fn readable(&self, id: &str, join_type: u8) -> bool {
        join_type == 0
            && valid_id(id)
            && !self.is_private
            && !self.is_nsfw
            && self.parent_id.as_deref().is_none_or(str::is_empty)
            && matches!(self.kind.as_str(), "text" | "announcement" | "rules")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn public_directory_only_projects_readable_channels() {
        let parse = |data| serde_json::from_value::<ChannelAccess>(data).unwrap();
        for kind in ["text", "rules", "announcement"] {
            let access = parse(json!({"type":kind}));
            assert!(access.readable("34", 0));
            for id in ["", "-1", "0", "01", "a1", "1/2", "99999999999999999999"] {
                assert!(!access.readable(id, 0));
            }
            for policy in [1, 2, 3] {
                assert!(!access.readable("34", policy));
            }
        }
        for row in [
            json!({}),
            json!({"type":"forum"}),
            json!({"type":"voice"}),
            json!({"type":"text","parent_id":"1"}),
            json!({"type":"announcement","is_private":true}),
            json!({"type":"rules","is_nsfw":true}),
        ] {
            assert!(!parse(row).readable("34", 0));
        }
    }
}
