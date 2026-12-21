//! Wire types for the same seven routes used by src/api/serverTags.ts.
use crate::app_api::{ApiError, AppApi};
use crate::rest::types::discovery::DiscoveryGuild;
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

pub const TIER: i64 = 2;
pub const MAX_BATCH: usize = 100;
pub const COLORS: [u32; 8] = [
    0xa78bfa, 0x60a5fa, 0x22d3ee, 0x34d399, 0xfbbf24, 0xfb923c, 0xf87171, 0xf472b6,
];
pub const BADGES: [(&str, &str); 8] = [
    ("fox", "icons/server-tag-fox.svg"),
    ("falcon", "icons/server-tag-falcon.svg"),
    ("knight", "icons/server-tag-knight.svg"),
    ("kraken", "icons/server-tag-kraken.svg"),
    ("butterfly", "icons/server-tag-butterfly.svg"),
    ("saturn", "icons/server-tag-saturn.svg"),
    ("lotus", "icons/server-tag-lotus.svg"),
    ("shuriken", "icons/server-tag-shuriken.svg"),
];

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct Style {
    pub tag: String,
    pub badge: String,
    pub color: String,
}

impl Style {
    pub fn icon(&self) -> &'static str {
        BADGES
            .iter()
            .find(|(name, _)| *name == self.badge)
            .unwrap_or(&BADGES[0])
            .1
    }

    pub fn tint(&self) -> u32 {
        parse_color(&self.color).unwrap_or(COLORS[0])
    }

    pub fn valid(&self) -> bool {
        static TEXT: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        TEXT.get_or_init(|| regex::Regex::new(r"^[\p{L}\p{Nd}._+!-]{1,4}$").unwrap())
            .is_match(&self.tag)
            && BADGES.iter().any(|(name, _)| *name == self.badge)
            && parse_color(&self.color).is_some()
    }
}

pub fn parse_color(value: &str) -> Option<u32> {
    let hex = value.strip_prefix('#')?;
    (hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(hex, 16).ok())
        .flatten()
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Tag {
    pub guild_id: String,
    pub name: String,
    #[serde(flatten)]
    pub style: Style,
}

#[derive(Clone, Debug, Deserialize)]
pub struct OptionRow {
    pub identity: Tag,
    pub revision: String,
    pub selected: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Settings {
    #[serde(flatten)]
    pub style: Style,
    pub revision: String,
    pub fuel_level: i64,
    pub boost_tier: i64,
    pub thresholds: [i64; 3],
}

impl Settings {
    pub fn locked(&self) -> bool {
        self.boost_tier < TIER
    }
    pub fn has_design(&self) -> bool {
        !self.style.tag.is_empty()
    }
    pub fn draft(&self) -> Style {
        let mut draft = self.style.clone();
        if !BADGES.iter().any(|(name, _)| *name == draft.badge) {
            draft.badge = BADGES[0].0.into();
        }
        if !self.has_design() {
            draft.color = format!("#{:06x}", COLORS[0]);
        }
        draft
    }
}

#[derive(Deserialize)]
pub struct Preview {
    #[serde(flatten)]
    pub guild: DiscoveryGuild,
    // Private previews deliberately omit their head count (JSON null).
    pub member_count: Option<i64>,
    pub is_member: bool,
    pub can_join: bool,
}

const ME: &str = "/api/v1/users/@me/server-tag";

pub fn batch(api: &AppApi, ids: &[i64]) -> Result<HashMap<i64, Tag>, ApiError> {
    api.silent_json(Method::POST, "/api/v1/users/server-tags", Some(&json!({ "ids": ids })))
}

pub fn options(api: &AppApi) -> Result<Vec<OptionRow>, ApiError> {
    api.silent_json(Method::GET, "/api/v1/users/@me/server-tags", None)
}

pub fn choose(api: &AppApi, row: Option<OptionRow>) -> Result<Option<Tag>, ApiError> {
    if let Some(row) = row {
        api.silent_json(
            Method::PUT,
            ME,
            Some(&json!({"guild_id":row.identity.guild_id, "revision":row.revision})),
        )
        .map(Some)
    } else {
        api.silent_json::<Value>(Method::DELETE, ME, None)?;
        Ok(None)
    }
}

pub fn settings(api: &AppApi, guild: &str) -> Result<Settings, ApiError> {
    api.silent_json(Method::GET, &format!("/api/v1/guilds/{guild}/server-tag"), None)
}

pub fn configure(
    api: &AppApi,
    guild: &str,
    draft: Style,
    revision: String,
    enabled: bool,
) -> Result<Settings, ApiError> {
    let body =
        json!({"tag":draft.tag, "badge":draft.badge, "color":draft.color, "revision":revision, "enabled":enabled});
    api.silent_json(Method::PUT, &format!("/api/v1/guilds/{guild}/server-tag"), Some(&body))
}

pub fn preview(api: &AppApi, guild: &str) -> Result<Preview, ApiError> {
    api.silent_json(Method::GET, &format!("/api/v1/guilds/{guild}/server-tag/preview"), None)
}
