//! Pure policy shared by the profile form, the two viewers and account switcher.
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

pub(super) const PROVIDERS: &[&str] = &[
    "website",
    "x",
    "instagram",
    "tiktok",
    "samsung",
    "hoyoverse",
    "shopify",
    "bionluk",
];

pub(super) fn status_present(text: &str, emoji: &str) -> bool {
    !text.trim().is_empty() || !emoji.trim().is_empty()
}

pub(crate) fn status_edit(text: &str, emoji: &str) -> Option<(String, String)> {
    status_present(text, emoji).then(|| (text.trim().to_owned(), emoji.trim().to_owned()))
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum StatusChange {
    Save(String, String),
    Clear,
}

/// Enter follows the same rules as the button. A blank, previously empty
/// editor is a no-op, while removing the final emoji clears a saved status.
pub(super) fn status_change(text: &str, emoji: &str, had_status: bool) -> Option<StatusChange> {
    match status_edit(text, emoji) {
        Some((text, emoji)) => Some(StatusChange::Save(text, emoji)),
        None if had_status => Some(StatusChange::Clear),
        None => None,
    }
}

pub(super) fn usable_link(provider: &str, raw: &str) -> Option<reqwest::Url> {
    if raw.chars().any(|ch| {
        ch.is_control() || ch.is_whitespace() || matches!(ch, '\\' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    }) {
        return None;
    }
    let url = reqwest::Url::parse(raw.trim()).ok()?;
    let host = url.domain()?;
    let name = host.strip_prefix("www.").unwrap_or(host);
    if url.scheme() != "https"
        || url.as_str().len() > 320
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || !name.contains('.')
        || name.split('.').any(|part| {
            part.is_empty()
                || part.len() > 63
                || part.starts_with('-')
                || part.ends_with('-')
                || !part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
        || name.ends_with('.')
        || [".local", ".internal", ".localhost", ".lan"]
            .iter()
            .any(|s| name.ends_with(s))
        || (!matches!(provider, "website" | "shopify") && url.path() == "/")
    {
        return None;
    }
    let allowed = match provider {
        "website" => true,
        "x" => matches!(name, "x.com" | "twitter.com"),
        "instagram" => name == "instagram.com",
        "tiktok" => name == "tiktok.com",
        "samsung" => matches!(
            name,
            "samsung.com" | "r1.community.samsung.com" | "r2.community.samsung.com" | "r1.community.samsung.com.tr"
        ),
        "hoyoverse" => matches!(name, "hoyolab.com" | "hoyoverse.com" | "account.hoyoverse.com"),
        "shopify" => name == "shopify.com" || name.ends_with(".myshopify.com"),
        "bionluk" => name == "bionluk.com",
        _ => false,
    };
    allowed.then_some(url)
}

pub(crate) fn valid_proof(raw: &str) -> bool {
    let url = raw.trim();
    url.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("https://")) && usable_link("website", url).is_some()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReviewTarget {
    Domain { email_verified: bool, has_site: bool },
    Identity { eligible: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReviewAccess {
    Active,
    Wait(chrono::DateTime<chrono::Utc>),
    Email,
    Website,
    Ineligible,
    Ready,
}

pub(crate) fn review_access(
    review: Option<&Value>,
    target: ReviewTarget,
    now: chrono::DateTime<chrono::Utc>,
) -> ReviewAccess {
    if review.is_some_and(|r| matches!(r["state"].as_str(), Some("pending" | "approved"))) {
        return ReviewAccess::Active;
    }
    if let Some(retry) = review
        .and_then(|r| r["retryAt"].as_str())
        .and_then(|time| chrono::DateTime::parse_from_rfc3339(time).ok())
        .map(|time| time.to_utc())
        .filter(|time| *time > now)
    {
        return ReviewAccess::Wait(retry);
    }
    match target {
        ReviewTarget::Domain {
            email_verified: false, ..
        } => ReviewAccess::Email,
        ReviewTarget::Domain { has_site: false, .. } => ReviewAccess::Website,
        ReviewTarget::Identity { eligible: false } => ReviewAccess::Ineligible,
        _ => ReviewAccess::Ready,
    }
}

pub(super) fn visible_site(link: &Value) -> Option<(&str, reqwest::Url, bool)> {
    if link["visible"] == false {
        return None;
    }
    let provider = link["provider"].as_str().filter(|p| PROVIDERS.contains(p))?;
    let url = usable_link(provider, link["url"].as_str()?)?;
    Some((provider, url, provider == "website" && link["verified"] == true))
}

pub(super) fn joined_day(raw: &str) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d").ok().or_else(|| {
        chrono::DateTime::parse_from_rfc3339(raw)
            .ok()
            .map(|d| d.naive_utc().date())
    })
}

pub(super) const MAX_LINKS: usize = 8;

/// Match the web SiteIcon timer. Edits to the path do not restart the timer
/// or expose a private path to the icon service.
#[derive(Default)]
pub(super) struct SitePreview {
    host: Option<(String, Instant)>,
}

impl SitePreview {
    pub const DELAY: Duration = Duration::from_millis(500);

    pub fn change(&mut self, next: Option<String>, now: Instant) -> bool {
        if self.host.as_ref().map(|(host, _)| host) == next.as_ref() {
            return false;
        }
        self.host = next.map(|host| (host, now));
        self.host.is_some()
    }

    pub fn ready(&self, now: Instant) -> Option<&str> {
        self.host
            .as_ref()
            .filter(|(_, start)| now.saturating_duration_since(*start) >= Self::DELAY)
            .map(|(host, _)| host.as_str())
    }
}

pub(super) fn site_host(input: &str) -> Option<String> {
    let link = ProfileLink::from_input(input, false)?;
    let parsed = reqwest::Url::parse(&link.url).ok()?;
    let host = parsed.domain()?;
    Some(host.strip_prefix("www.").unwrap_or(host).to_owned())
}

pub(super) fn favicon_source(host: &str) -> Option<String> {
    let host = host.to_ascii_lowercase();
    let url = usable_link("website", &format!("https://{host}/"))?;
    (url.domain()? == host).then(|| format!("https://www.google.com/s2/favicons?domain={host}&sz=32"))
}

#[derive(Clone, PartialEq, Debug)]
pub(super) struct ProfileLink {
    pub provider: String,
    pub url: String,
    pub visible: bool,
}

impl ProfileLink {
    pub fn from_input(raw: &str, visible: bool) -> Option<Self> {
        let raw = raw.trim();
        if raw.is_empty() || raw.chars().any(|ch| ch.is_whitespace() || ch == '\\') {
            return None;
        }
        let address = if raw.contains("://") {
            raw.to_string()
        } else {
            format!("https://{raw}")
        };
        let url = usable_link("website", &address)?;
        let provider = PROVIDERS
            .iter()
            .copied()
            .skip(1)
            .find(|p| usable_link(p, url.as_str()).is_some())
            .unwrap_or("website");
        Some(Self {
            provider: provider.into(),
            url: url.into(),
            visible,
        })
    }
}

// Editor snapshots stay separate from public cards. A partial response must
// never turn into a destructive save of an empty or incomplete link list.
#[derive(Clone, Default, PartialEq, Debug)]
pub(super) struct Preferences {
    pub links: Vec<ProfileLink>,
    pub history: bool,
    pub seen: bool,
    pub restricted: bool,
    pub revision: u64,
}

impl Preferences {
    pub fn parse(raw: &Value) -> Option<Self> {
        let mut links = Vec::new();
        for row in raw["links"].as_array()? {
            links.push(ProfileLink {
                provider: row["provider"].as_str()?.to_owned(),
                url: row["url"].as_str()?.to_owned(),
                visible: row["visible"].as_bool()?,
            });
        }
        let restricted = raw["restricted"].as_bool()?;
        let prefs = Self {
            links,
            restricted,
            history: raw["history"].as_bool()? && !restricted,
            seen: raw["lastSeen"].as_bool()? && !restricted,
            revision: raw["revision"].as_u64()?,
        };
        prefs.request()?;
        Some(prefs)
    }
    pub fn websites(&self) -> impl Iterator<Item = &str> {
        self.links
            .iter()
            .filter(|l| l.provider == "website")
            .map(|l| l.url.as_str())
    }
    pub fn request(&self) -> Option<Value> {
        if self.links.len() > MAX_LINKS || (self.restricted && (self.seen || self.history)) {
            return None;
        }
        let mut urls = HashSet::new();
        let mut named = HashSet::new();
        let mut links = Vec::new();
        for site in &self.links {
            let provider = site.provider.as_str();
            if !PROVIDERS.contains(&provider) || (provider != "website" && !named.insert(provider)) {
                return None;
            }
            let url = usable_link(provider, &site.url)?;
            if !urls.insert(url.to_string()) {
                return None;
            }
            links.push(json!({"provider":provider,"url":url.as_str(),"visible":site.visible}));
        }
        Some(json!({"revision":self.revision,"links":links,"history":self.history,"lastSeen":self.seen}))
    }
}

pub(super) fn history_opted_in(raw: &Value) -> bool {
    raw["restricted"] == false && raw["history"] == true
}

pub(super) const FRESH: Duration = Duration::from_secs(12);
pub(super) const REFRESH: Duration = Duration::from_secs(8);
pub(super) const NORMAL: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Scope {
    pub viewer: i64,
    pub target: i64,
    pub generation: u64,
}

pub(super) fn accepts(scope: Scope, now: Option<Scope>, blocked: bool, visible: bool) -> bool {
    !blocked && visible && scope.viewer > 0 && scope.target > 0 && now == Some(scope)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ActivityKind {
    Playing,
    Listening,
}

#[derive(Debug, Clone)]
pub(super) struct Card {
    pub started: Instant,
    pub raw: Value,
    pub date: chrono::NaiveDate,
}

impl Card {
    pub fn read(started: Instant, raw: Value) -> Option<Self> {
        let date = joined_day(raw["joined"].as_str()?)?;
        Some(Self { started, raw, date })
    }
    fn game_remaining(&self) -> Duration {
        Duration::from_millis(self.raw["gameActivity"]["remainingMs"].as_u64().unwrap_or_default())
    }
    pub fn game_lifetime(&self) -> Duration {
        self.game_remaining().min(FRESH)
    }
    fn activity_fresh(&self, now: Instant) -> bool {
        let game = self.game_lifetime();
        let limit = if game.is_zero() { FRESH } else { game };
        now.saturating_duration_since(self.started) < limit
    }
    pub fn refresh_in(&self, elapsed: Duration) -> Duration {
        // The disclosure deadline and next fetch are independent. A slow
        // network cannot extend the first or stall refresh of a live game.
        let remaining = self.game_remaining().saturating_sub(elapsed);
        if !remaining.is_zero() {
            remaining.clamp(Duration::from_secs(1), REFRESH)
        } else if self.raw["lastSeen"].is_string() || self.raw["activities"].as_array().is_some_and(|a| !a.is_empty()) {
            REFRESH
        } else {
            NORMAL
        }
    }
    pub fn seen(&self, now: Instant, friend: bool, offline: bool) -> Option<&'static str> {
        if !friend || !offline || !self.activity_fresh(now) {
            return None;
        }
        match self.raw["lastSeen"].as_str()? {
            "hour" => Some("profileShare.seen.hour"),
            "day" => Some("profileShare.seen.day"),
            "week" => Some("profileShare.seen.week"),
            "older" => Some("profileShare.seen.older"),
            _ => None,
        }
    }
    pub fn history(&self, now: Instant, visible: bool) -> Vec<(ActivityKind, &str)> {
        if !visible || !self.activity_fresh(now) {
            return Vec::new();
        }
        self.raw["activities"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| {
                let kind = match row["kind"].as_str()? {
                    "playing" => ActivityKind::Playing,
                    "listening" => ActivityKind::Listening,
                    _ => return None,
                };
                let title = row["title"].as_str()?.trim();
                (!title.is_empty()).then_some((kind, title))
            })
            .take(8)
            .collect()
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
