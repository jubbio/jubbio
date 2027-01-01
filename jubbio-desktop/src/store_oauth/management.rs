//! The server remains authoritative. These reads only explain an OAuth refusal.
use super::targets::valid_id;
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Issue {
    OwnerOnly,
    TwoFactor,
    Denied,
}

impl Issue {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::OwnerOnly => "guildTools.managementError.ownerOnly",
            Self::TwoFactor => "guildTools.managementError.twoFactor",
            Self::Denied => "guildTools.managementError.denied",
        }
    }
}

/// Only a bot approval includes a guild. Like src/api/developer.ts, check the
/// OAuth error field and HTTP status, never the server's free-form message.
pub(super) fn install_issue(
    guild: Option<&str>,
    status: Option<u16>,
    body: &Value,
    mut get: impl FnMut(&str, Duration) -> Option<Value>,
) -> Option<Issue> {
    let guild = guild.filter(|id| !id.is_empty())?;
    if status != Some(403) || body["error"] != "access_denied" {
        return None;
    }
    const TIMEOUT: Duration = Duration::from_millis(3500);
    if !valid_id(guild) {
        return Some(Issue::Denied);
    }
    let Some(policy) = get(&format!("/api/v1/guilds/{guild}/tools"), TIMEOUT) else {
        return Some(Issue::Denied);
    };
    if policy["owner"] != false {
        return Some(Issue::Denied);
    }
    let owner_only = policy["settings"]["owner_installs_only"].as_bool();
    if owner_only == Some(true) {
        return Some(Issue::OwnerOnly);
    }
    if owner_only == Some(false)
        && policy["management_requires_2fa"] == true
        && get("/api/v1/auth/2fa/status", TIMEOUT).is_some_and(|status| status["enabled"] == false)
    {
        return Some(Issue::TwoFactor);
    }
    Some(Issue::Denied)
}

#[cfg(test)]
#[path = "management_tests.rs"]
mod tests;
