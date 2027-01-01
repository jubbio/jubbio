//! Team management deliberately uses only the public list and team projections.
//! Neither the detail endpoint nor a bot credential is needed in the desktop client.
use crate::store_oauth::targets::Targets;
use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use std::collections::HashSet;

pub(super) const PORTAL: &str = "https://jubbio.com/dev/applications";
pub(super) const CHANNEL_GUIDE: &str = "https://jubbio.com/dev/docs/bot-api/channels";
pub(super) const INCOMING: &str = "/api/v1/applications/transfers";
pub(super) const FACTOR: &str = "/api/v1/auth/2fa/status";
pub(super) const EMAIL: &str = "/api/v1/auth/2fa/send-code";
pub(super) const RIGHTS: [&str; 3] = ["appTeam.settings", "appTeam.commands", "appTeam.publishing"];
pub(super) const DESTINATIONS: [&str; 3] = ["botInstall.guild", "botInstall.group_dm", "botInstall.personal"];
pub(super) const BRIEF_MAX: usize = 800;
pub(super) type Rights = [bool; 3];
pub(super) const NONE: Rights = [false; 3];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Scope {
    pub actor: i64,
    pub generation: u64,
}
impl Scope {
    pub fn current(self, current: Option<Self>, request: u64, latest: u64) -> bool {
        self.actor > 0 && Some(self) == current && request == latest
    }
}

fn number(s: &str) -> Option<i64> {
    let n = s.parse::<i64>().ok()?;
    (n > 0 && n.to_string() == s).then_some(n)
}
pub(super) fn user(s: &str) -> Option<i64> {
    number(s).filter(|&n| n <= i32::MAX as i64)
}
pub(super) fn list_path(page: u32) -> Option<String> {
    (1..=1_000_000)
        .contains(&page)
        .then(|| format!("/api/v1/applications?page={page}&limit=25"))
}
fn label(s: &Value) -> Option<String> {
    let safe: String = s
        .as_str()?
        .chars()
        .filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .take(160)
        .collect();
    (!safe.trim().is_empty()).then(|| safe.trim().to_owned())
}

#[derive(PartialEq)]
pub(super) struct App {
    pub id: i64,
    pub name: String,
    pub owner: bool,
}
#[derive(Clone, PartialEq)]
pub(super) struct Offer {
    pub key: String,
    pub other: i64,
    pub name: String,
    pub expires: DateTime<Utc>,
}
impl Offer {
    fn read(v: &Value, incoming: bool) -> Option<Self> {
        let key = v["offer_id"].as_str()?;
        if key.len() != 36
            || !key.bytes().enumerate().all(|(i, b)| {
                if matches!(i, 8 | 13 | 18 | 23) {
                    b == b'-'
                } else {
                    b.is_ascii_hexdigit()
                }
            })
        {
            return None;
        }
        Some(Self {
            key: key.into(),
            other: user(v[if incoming { "sender_id" } else { "recipient_id" }].as_str()?)?,
            name: label(&v[if incoming { "sender" } else { "username" }])?,
            expires: DateTime::parse_from_rfc3339(v["expires_at"].as_str()?)
                .ok()?
                .with_timezone(&Utc),
        })
    }
}
#[derive(PartialEq)]
pub(super) struct Incoming {
    pub app: i64,
    pub title: String,
    pub offer: Offer,
}
#[derive(PartialEq)]
pub(super) struct Index {
    pub page: u32,
    pub next: bool,
    pub apps: Vec<App>,
    pub incoming: Vec<Incoming>,
}
impl Index {
    pub fn read(page: u32, data: &Value, inbox: &Value) -> Option<Self> {
        let pagination = &data["pagination"];
        if pagination["current_page"].as_u64()? != u64::from(page) || list_path(page).is_none() {
            return None;
        }
        let next = pagination["has_next"].as_bool()?;
        let mut ids = HashSet::new();
        let rows = data["applications"].as_array()?;
        if rows.len() > 25 {
            return None;
        }
        let apps = rows
            .iter()
            .map(|v| {
                let id = number(v["id"].as_str()?)?;
                if !ids.insert(id) {
                    return None;
                }
                Some(App {
                    id,
                    name: label(&v["name"])?,
                    owner: v["is_owner"].as_bool()?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let offers = inbox["transfers"].as_array()?;
        if offers.len() > 100 {
            return None;
        }
        let mut seen = HashSet::new();
        let incoming = offers
            .iter()
            .map(|v| {
                let app = number(v["application_id"].as_str()?)?;
                if !seen.insert(app) {
                    return None;
                }
                Some(Incoming {
                    app,
                    title: label(&v["name"])?,
                    offer: Offer::read(v, true)?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            page,
            next,
            apps,
            incoming,
        })
    }
    pub fn owner(&self, id: i64) -> Option<&App> {
        self.apps.iter().find(|app| app.id == id && app.owner)
    }
    pub fn team_path(&self, id: i64) -> Option<String> {
        self.owner(id)?;
        Some(format!("/api/v1/applications/{id}/team"))
    }
    pub fn reply(&self, app: i64, key: &str, actor: i64, accept: bool, now: DateTime<Utc>) -> Option<Write> {
        let row = self.incoming.iter().find(|r| r.app == app && r.offer.key == key)?;
        if row.offer.other == actor || actor <= 0 || row.offer.expires <= now || self.owner(app).is_some() {
            return None;
        }
        Some(Write::post(
            app,
            "transfer/respond",
            json!({"action":if accept{"accept"}else{"decline"},"offer_id":key}),
        ))
    }
}

#[derive(PartialEq)]
pub(super) struct Member {
    pub id: i64,
    pub name: String,
    pub rights: Rights,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verification {
    Pending,
    Verified,
    Rejected,
}

impl Verification {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "appTeam.pending",
            Self::Verified => "appTeam.verified",
            Self::Rejected => "appTeam.rejected",
        }
    }
}

#[derive(PartialEq)]
pub(super) struct Team {
    pub app: i64,
    pub editable: bool,
    pub members: Vec<Member>,
    pub outgoing: Option<Offer>,
    pub can_verify: bool,
    pub verification: Option<Verification>,
    pub reason: Option<String>,
}
impl Team {
    pub fn read(app: i64, v: &Value) -> Option<Self> {
        let editable = v["editable"].as_bool()?;
        let mut seen = HashSet::new();
        let rows = v["members"].as_array()?;
        if rows.len() > 25 || app <= 0 {
            return None;
        }
        let members = rows
            .iter()
            .map(|m| {
                let id = user(m["user_id"].as_str()?)?;
                if !seen.insert(id) {
                    return None;
                }
                Some(Member {
                    id,
                    name: label(&m["username"])?,
                    rights: [
                        m["settings"].as_bool()?,
                        m["commands"].as_bool()?,
                        m["publishing"].as_bool()?,
                    ],
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let outgoing = match v.get("offer")? {
            Value::Null => None,
            value => Some(Offer::read(value, false)?),
        };
        let can_verify = v["can_verify"] == true;
        let verification = match v.get("verification") {
            None | Some(Value::Null) => None,
            Some(status) => Some(match status["status"].as_str()? {
                "pending" => Verification::Pending,
                "verified" => Verification::Verified,
                "rejected" => Verification::Rejected,
                _ => return None,
            }),
        };
        let reason = v["verification"]["reason"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        Some(Self {
            app,
            editable,
            members,
            outgoing,
            can_verify,
            verification,
            reason,
        })
    }
    pub fn accepts_brief(&self) -> bool {
        self.can_verify && self.editable && matches!(self.verification, None | Some(Verification::Rejected))
    }
    pub fn targets_path(&self) -> Option<String> {
        (self.can_verify && self.editable).then(|| format!("/api/v1/bot-installations/{}", self.app))
    }
    pub fn member(&self, id: i64) -> Option<&Member> {
        self.members.iter().find(|m| m.id == id)
    }
    pub fn permits(&self, actor: i64, change: &Change, now: DateTime<Utc>) -> bool {
        if actor <= 0 {
            return false;
        }
        let target = |id: i64| id > 0 && id <= i32::MAX as i64 && id != actor;
        match change {
            Change::Verify(brief) => self.accepts_brief() && (12..=BRIEF_MAX).contains(&brief.trim().chars().count()),
            Change::Targets(_) => self.targets_path().is_some(),
            Change::Rights(id, rights) if target(*id) => {
                let member = self.member(*id);
                if *rights == NONE {
                    return member.is_some();
                }
                self.editable && member.map_or(self.members.len() < 25, |m| m.rights != *rights)
            }
            Change::Offer(id) => target(*id) && self.editable && self.outgoing.is_none(),
            Change::Cancel(key) => self.outgoing.as_ref().is_some_and(|o| o.key == *key && o.expires > now),
            _ => false,
        }
    }
    pub fn command(&self, actor: i64, change: &Change, proof: Option<Proof<'_>>, now: DateTime<Utc>) -> Option<Write> {
        if !self.permits(actor, change, now) {
            return None;
        }
        let post = |path: &str, payload: Value| Write::post(self.app, path, payload);
        Some(match change {
            Change::Verify(brief) => post("verification", json!({"explanation":brief.trim()})),
            Change::Targets(targets) => Write {
                path: self.targets_path()?,
                put: true,
                body: Some(json!(targets)),
            },
            Change::Rights(user_id, [settings, commands, publishing]) => Write {
                path: format!("/api/v1/applications/{}/team", self.app),
                put: true,
                body: Some(
                    json!({"user_id":user_id.to_string(),"settings":settings,"commands":commands,"publishing":publishing}),
                ),
            },
            Change::Offer(id) => {
                let p = proof?;
                if !p.ready() {
                    return None;
                }
                post(
                    "transfer",
                    json!({"user_id":id.to_string(),"password":p.password,"twoFactorCode":if p.factor==Factor::Off{""}else{p.code.trim()}}),
                )
            }
            Change::Cancel(key) => post("transfer/respond", json!({"offer_id":key,"action":"cancel"})),
            Change::Reply { .. } => return None,
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Change {
    Verify(String),
    Targets(Targets),
    Rights(i64, Rights),
    Offer(i64),
    Cancel(String),
    Reply { app: i64, key: String, accept: bool },
}
impl Change {
    pub fn succeeded(&self, response: &Value) -> bool {
        match self {
            Self::Offer(_) => response["offer_id"].is_string() && response["expires_at"].is_string(),
            Self::Verify(_) => response["status"] == "pending",
            Self::Targets(_) => response.is_null(),
            _ => response["success"] == true,
        }
    }
    pub fn confirmed(&self, prompt: Option<&Self>) -> bool {
        prompt == Some(self)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Factor {
    Off,
    Email,
    App,
}
impl Factor {
    pub fn read(v: &Value) -> Option<Self> {
        match (v["enabled"].as_bool()?, v["method"].as_str()) {
            (false, _) => Some(Self::Off),
            (true, Some("email")) => Some(Self::Email),
            (true, Some("app" | "totp")) => Some(Self::App),
            _ => None,
        }
    }
}
pub(super) struct Proof<'a> {
    pub factor: Factor,
    pub password: &'a str,
    pub code: &'a str,
}
impl Proof<'_> {
    pub fn ready(&self) -> bool {
        !self.password.is_empty() && (self.factor == Factor::Off || !self.code.trim().is_empty())
    }
}
pub(super) struct Write {
    pub path: String,
    pub put: bool,
    pub body: Option<Value>,
}
impl Write {
    fn post(app: i64, path: &str, body: Value) -> Self {
        Self {
            put: false,
            path: format!("/api/v1/applications/{app}/{path}"),
            body: Some(body),
        }
    }
}
#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
