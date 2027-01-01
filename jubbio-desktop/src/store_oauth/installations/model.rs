use crate::store_oauth::targets::{valid_id, Targets};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Clone, Deserialize)]
pub(crate) struct PersonalBot {
    pub application_id: String,
    pub name: String,
    #[serde(default)]
    pub(super) avatar_url: String,
    bot_user_id: i64,
}

#[derive(Clone, Deserialize)]
pub(super) struct Group {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub icon: String,
}

#[derive(Clone, Deserialize)]
pub(crate) struct Options {
    #[serde(flatten)]
    pub(super) bot: PersonalBot,
    targets: Targets,
    pub(super) groups: Vec<Group>,
    pub(super) client_id: String,
    installed: bool,
    #[serde(skip)]
    pub(super) guilds: Option<Vec<String>>,
    #[serde(skip)]
    pub(super) generation: u64,
}

impl Options {
    pub(super) fn bind(mut self, app: &str, guilds: Option<Vec<String>>, generation: u64) -> Option<Self> {
        if self.bot.application_id != app || !valid_id(app) || self.bot.bot_user_id <= 0 {
            return None;
        }
        let mut seen = std::collections::HashSet::new();
        self.groups
            .retain(|group| valid_id(&group.id) && seen.insert(group.id.clone()));
        self.guilds = guilds;
        self.generation = generation;
        Some(self)
    }

    pub(super) fn guild(&self) -> bool {
        self.targets.guild && !self.client_id.trim().is_empty() && self.guilds.as_ref().is_none_or(|g| !g.is_empty())
    }

    pub(super) fn group(&self) -> bool {
        self.targets.group_dm
    }

    pub(super) fn personal(&self) -> Option<Mode> {
        if self.installed {
            // Removal is valid even if the owner no longer accepts new installs.
            Some(Mode::Remove)
        } else {
            self.targets.personal.then_some(Mode::Personal)
        }
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(super) enum Mode {
    Personal,
    Remove,
    Group,
}

pub(crate) struct Consent {
    pub(super) bot: PersonalBot,
    pub(super) groups: Vec<Group>,
    pub(super) mode: Mode,
    pub(super) selected: String,
    pub(super) allow: bool,
    pub(super) busy: bool,
    pub(super) failed: bool,
    pub(super) epoch: u64,
    pub(crate) generation: u64,
}

pub(super) struct InstallRequest {
    pub mode: Mode,
    pub path: String,
    pub body: Option<Value>,
}

impl Consent {
    pub(crate) fn can_dismiss(&self) -> bool {
        !self.busy
    }

    pub(super) fn new(bot: PersonalBot, mode: Mode, groups: Vec<Group>, epoch: u64, generation: u64) -> Self {
        Self {
            bot,
            mode,
            groups,
            selected: String::new(),
            allow: false,
            busy: false,
            failed: false,
            epoch,
            generation,
        }
    }

    pub(super) fn select(&mut self, id: &str) {
        if self.mode == Mode::Group && !self.busy && self.selected != id && self.groups.iter().any(|g| g.id == id) {
            self.selected = id.to_owned();
            self.allow = false;
            self.failed = false;
        }
    }

    pub(super) fn grant(&mut self, id: &str, allow: bool) {
        if self.mode == Mode::Group && !self.busy && !id.is_empty() && self.selected == id {
            self.allow = allow;
            self.failed = false;
        }
    }

    pub(super) fn enabled(&self) -> bool {
        !self.busy
            && valid_id(&self.bot.application_id)
            && (self.mode == Mode::Remove || self.bot.bot_user_id > 0)
            && (self.mode != Mode::Group
                || self.allow && valid_id(&self.selected) && self.groups.iter().any(|g| g.id == self.selected))
    }

    pub(super) fn begin(&mut self, generation: u64) -> Option<InstallRequest> {
        if self.generation != generation || !self.enabled() {
            return None;
        }
        let app = &self.bot.application_id;
        let (path, body) = match self.mode {
            Mode::Group => (
                format!("/api/v1/dm/{}/group/access", self.selected),
                Some(json!({
                    "action":"install",
                    "application_id":app,
                    "user_id":self.bot.bot_user_id,
                    "accept_history_access":true
                })),
            ),
            Mode::Remove => (format!("/api/v1/bot-installations/{app}"), None),
            Mode::Personal => (
                format!("/api/v1/bot-installations/{app}"),
                Some(json!({"confirm":true})),
            ),
        };
        self.busy = true;
        self.failed = false;
        Some(InstallRequest {
            mode: self.mode,
            path,
            body,
        })
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
