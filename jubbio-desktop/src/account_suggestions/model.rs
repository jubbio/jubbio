//! Validate typed choices before rendering a confirmation or creating a request.
use chrono::NaiveDate;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Owner {
    pub id: i64,
    pub generation: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Request {
    pub owner: Owner,
    serial: u64,
}
impl Request {
    pub fn new(owner: Owner) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            owner,
            serial: NEXT.fetch_add(1, Ordering::Relaxed),
        }
    }
    pub fn accepts(self, current: Option<Owner>, slot: Option<Self>) -> bool {
        self.owner.id > 0 && current == Some(self.owner) && slot == Some(self)
    }
}

pub(super) fn annual_counts<const N: usize>(year: i32, data: &Value, fields: [&str; N]) -> Option<[u64; N]> {
    if data["year"].as_i64()? != i64::from(year) {
        return None;
    }
    let mut out = [0; N];
    for (i, key) in fields.into_iter().enumerate() {
        out[i] = data[key].as_u64()?;
        if out[i] > 9_007_199_254_740_991 || (key == "activeDays" && out[i] > 365) {
            return None;
        }
    }
    Some(out)
}

pub(super) fn uuid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

pub(super) fn review_cancel_path(kind: &str, review: &Value) -> Option<String> {
    if !matches!(kind, "identity" | "domain")
        || review["kind"] != kind
        || !matches!(review["state"].as_str(), Some("approved" | "pending"))
    {
        return None;
    }
    let id = review["id"].as_str()?;
    (uuid(id) && id != "00000000-0000-0000-0000-000000000000")
        .then(|| format!("/api/v1/auth/me/profile-review/{kind}?id={id}"))
}

pub(super) fn uuid_v4(mut bytes: [u8; 16]) -> String {
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let s = format!("{:032x}", u128::from_be_bytes(bytes));
    format!("{}-{}-{}-{}-{}", &s[..8], &s[8..12], &s[12..16], &s[16..20], &s[20..])
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Restriction {
    DirectMessages(bool),
    Activity(bool),
}

#[derive(Debug, Clone)]
pub(super) enum FamilyChange {
    Invite,
    Join(String),
    Confirm(String),
    Restrict { child: i64, setting: Restriction },
    Remove(i64),
}
impl FamilyChange {
    pub fn body(&self, owner: i64, family: &Value) -> Option<Value> {
        let role = family["role"].as_str()?;
        let members = family["links"].as_array()?;
        let link = |id: i64| members.iter().find(|m| m["childId"] == id && id > 0);
        match self {
            Self::Invite if role == "child" && members.is_empty() => Some(json!({"action":"invite"})),
            Self::Join(code) if role == "parent" && members.len() < 5 && uuid(code.trim()) => {
                Some(json!({"action":"accept","invitation":code.trim().to_ascii_lowercase()}))
            }
            Self::Confirm(name) if role == "child" && !name.trim().is_empty() => {
                let row = link(owner)?;
                (row["name"].as_str() == Some(name) && row["confirmed"] == false && row["invitation"].is_null())
                    .then(|| json!({"action":"confirm","name":name}))
            }
            Self::Restrict { child, setting } if role == "parent" && *child != owner => {
                let row = link(*child)?;
                if row["confirmed"] != true {
                    return None;
                }
                // A second device may already have changed the other preference.
                // The server updates exactly the one field sent with this action.
                let (key, value) = match *setting {
                    Restriction::DirectMessages(value) => ("restrictDM", value),
                    Restriction::Activity(value) => ("hideActivity", value),
                };
                (row[key].as_bool()? != value).then(|| json!({"action":"restrict","childId":child,(key):value}))
            }
            Self::Remove(child) if owner > 0 && link(*child).is_some()
                && matches!(role, "parent" | "child" | "unavailable")
                && (role != "child" || *child == owner)
                && (role != "parent" || *child != owner) => Some(json!({"action":"unlink","childId":child})),
            _ => None,
        }
    }
}

pub(super) fn identity_proof(eligible: bool, consent: bool, dirty: bool, proof: &str) -> Option<Value> {
    if !eligible || !consent || dirty || proof.chars().count() > 320 || proof.chars().any(char::is_control) {
        return None;
    }
    let url = reqwest::Url::parse(proof.trim()).ok()?;
    let host = url.domain()?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || !host.contains('.')
        || host.ends_with('.')
        || [".local", ".internal", ".localhost", ".lan"]
            .iter()
            .any(|s| host.ends_with(s))
    {
        return None;
    }
    Some(json!({"consent":true,"url":url.as_str()}))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Offer {
    pub product: &'static str,
    pub period: String,
    pub quantity: u64,
    pub cost: u64,
    pub stock: u64,
    pub progress: u64,
    pub target: u64,
    pub ready: bool,
    pub claimed: bool,
    pub pending: bool,
}

impl Offer {
    fn valid_period(&self, today: NaiveDate) -> bool {
        match self.product {
            "badge" | "trial" => self.period == "once",
            "monthly" => self.period == today.format("%Y-%m").to_string(),
            _ => self.period == today.to_string(),
        }
    }
    pub fn parse(data: &Value, trial: bool, balance: Option<i64>, today: NaiveDate) -> Option<Self> {
        let product = match data["product"].as_str()? {
            "trial" if trial => "trial",
            "badge" if !trial => "badge",
            "fuel" if !trial => "fuel",
            "monthly" if !trial => "monthly",
            "daily-mix" if !trial => "daily-mix",
            "daily-streak" if !trial => "daily-streak",
            _ => return None,
        };
        let cost = data["cost"].as_u64()?;
        let quantity = data["quantity"].as_u64()?;
        let stock = data["stock"].as_u64()?;
        let target = data["target"].as_u64()?;
        let progress = data["progress"].as_u64()?;
        let claimed = data["claimed"].as_bool()?;
        let pending = data["pending"].as_bool()?;
        let charged = matches!(product, "badge" | "fuel");
        let threshold = match product {
            "daily-mix" => 10,
            "daily-streak" => 3,
            _ => 1,
        };
        if cost > 100000
            || (cost > 0) != charged
            || !(1..=10000).contains(&quantity)
            || (product == "trial" && quantity > 7)
            || (product == "badge" && quantity != 1)
            || (pending && (!claimed || product != "fuel"))
            || progress > target
            || target != threshold
        {
            return None;
        }
        let ready = data["ready"].as_bool()?
            && !claimed
            && !pending
            && progress == target
            && (product != "badge" || stock > 0)
            && (!(charged || trial) || balance? >= cost as i64);
        let value = Self {
            product,
            cost,
            quantity,
            stock,
            target,
            progress,
            claimed,
            pending,
            ready,
            period: data["period"].as_str()?.to_owned(),
        };
        value.valid_period(today).then_some(value)
    }
    pub fn label(&self) -> &'static str {
        match self.product {
            "badge" => "profileRewards.items.badge",
            "fuel" => "profileRewards.items.fuel",
            "trial" => "profileRewards.items.trial",
            "daily-mix" => "profileRewards.items.daily-mix",
            "daily-streak" => "profileRewards.items.daily-streak",
            "monthly" => "profileRewards.items.monthly",
            _ => "profileRewards.locked",
        }
    }
    pub fn receipt(&self, response: &Value) -> bool {
        response["product"] == self.product && response["receipt"].as_str().is_some_and(uuid)
    }
}

#[derive(Default)]
pub(super) struct Offers {
    pub current: Vec<Offer>,
    pub selected: Option<Offer>,
    attempt: Option<(Owner, Offer, String)>,
    pub processing: bool,
}
impl Offers {
    pub fn replace(&mut self, data: &Value, trial: bool, today: NaiveDate) {
        self.selected = None;
        self.current.clear();
        let Some(rows) = data["offers"].as_array() else { return };
        let balance = data["balance"].as_i64();
        for row in rows {
            if let Some(value) = Offer::parse(row, trial, balance, today) {
                if rows.iter().filter(|r| r["product"] == value.product).count() == 1 {
                    self.current.push(value);
                }
            }
        }
    }
    pub fn select(&mut self, choice: &Offer) {
        if self.processing {
            return;
        }
        self.selected = self.current.iter().find(|o| o.ready && *o == choice).cloned();
    }
    pub fn confirm(&mut self, owner: Owner, choice: &Offer, today: NaiveDate, random: [u8; 16]) -> Option<Value> {
        if owner.id <= 0
            || self.processing
            || !choice.ready
            || !choice.valid_period(today)
            || self.selected.as_ref() != Some(choice)
            || !self.current.contains(choice)
        {
            return None;
        }
        let reusable = self.attempt.as_ref().is_some_and(|(account, prior, _)| {
            *account == owner
                && prior.product == choice.product
                && prior.period == choice.period
                && prior.cost == choice.cost
                && prior.quantity == choice.quantity
        });
        if !reusable {
            self.attempt = Some((owner, choice.clone(), uuid_v4(random)));
        }
        let (_, _, key) = self.attempt.as_ref()?;
        self.processing = true;
        self.selected = None;
        Some(
            json!({"confirm":true,"product":choice.product,"cost":choice.cost,"period":choice.period,
            "quantity":choice.quantity,"requestId":key}),
        )
    }
    pub fn finish(&mut self, success: bool) {
        self.processing = false;
        self.current.clear();
        if success {
            self.attempt = None;
        }
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
