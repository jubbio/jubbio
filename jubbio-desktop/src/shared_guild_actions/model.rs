//! Object protocol shared with community-service/board_document.go. A page epoch
//! guards destructive operations, each existing object carries its own version.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

pub(super) const MAX_OBJECTS: usize = 512;
pub(super) const MAX_PAGES: usize = 24;
pub(super) const MAX_IMAGE: usize = 5 << 20;
pub(super) const PALETTE: [u32; 7] = [0x202331, 0xec4066, 0xf28c28, 0x16a477, 0x3074ec, 0x974bea, 0xffffff];
pub(super) const PAPERS: [u32; 7] = [0xffe48b, 0xffbccc, 0xffc9a3, 0xaceaca, 0xb6d9ff, 0xd8c4ff, 0xffffff];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Scope {
    pub user: i64,
    pub generation: u64,
    pub guild: String,
    pub room: String,
}
fn valid_id(id: &str) -> bool {
    id.parse::<i64>().is_ok_and(|n| n > 0 && n.to_string() == id)
}
pub(super) fn key(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}
impl Scope {
    pub fn path(&self) -> Option<String> {
        (self.user > 0 && valid_id(&self.guild) && valid_id(&self.room))
            .then(|| format!("/api/v1/guilds/{}/rooms/{}/board", self.guild, self.room))
    }
    pub fn route(&self, page: Option<&str>) -> Option<String> {
        let base = self.path()?;
        match page {
            Some(id) if key(id) => Some(format!("{base}?view=objects&page={id}")),
            None => Some(format!("{base}?view=objects")),
            _ => None,
        }
    }
    pub fn current(&self, active: Option<&Self>, request: u64, latest: u64, permitted: bool) -> bool {
        permitted && active == Some(self) && request == latest && self.path().is_some()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
pub(super) struct Point {
    pub x: i32,
    pub y: i32,
}
impl Point {
    pub fn at(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Kind {
    #[default]
    Pen,
    Marker,
    Line,
    Arrow,
    Rect,
    Ellipse,
    Triangle,
    Diamond,
    Star,
    Heart,
    Note,
    Text,
    Image,
}
impl Kind {
    pub const SHAPES: [Self; 8] = [
        Self::Rect,
        Self::Ellipse,
        Self::Triangle,
        Self::Diamond,
        Self::Star,
        Self::Heart,
        Self::Line,
        Self::Arrow,
    ];
    pub fn shape(self) -> bool {
        Self::SHAPES.contains(&self)
    }
    pub fn path(self) -> bool {
        matches!(self, Self::Pen | Self::Marker | Self::Line | Self::Arrow)
    }
    pub fn text(self) -> bool {
        matches!(self, Self::Note | Self::Text)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Pen => "tuval.pen",
            Self::Marker => "tuval.marker",
            Self::Line => "tuval.line",
            Self::Arrow => "tuval.arrow",
            Self::Rect => "tuval.rect",
            Self::Ellipse => "tuval.ellipse",
            Self::Triangle => "tuval.triangle",
            Self::Diamond => "tuval.diamond",
            Self::Star => "tuval.star",
            Self::Heart => "tuval.heart",
            Self::Note => "tuval.note",
            Self::Text => "tuval.text",
            Self::Image => "tuval.image",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub(super) struct Item {
    pub id: String,
    pub v: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
    pub kind: Kind,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub color: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub size: i32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub filled: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub font: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<Point>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub asset: String,
}
fn is_zero(n: &i32) -> bool {
    *n == 0
}
fn is_false(n: &bool) -> bool {
    !n
}
pub(super) fn color(value: &str) -> Option<u32> {
    let rgb = value.strip_prefix('#')?;
    (rgb.len() == 6 && rgb.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(rgb, 16).ok())
        .flatten()
}
pub(super) fn valid_asset(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
impl Item {
    pub fn valid(&self) -> bool {
        if !key(&self.id)
            || (!self.by.is_empty() && !valid_id(&self.by))
            || !(-16000..=16000).contains(&self.x)
            || !(-16000..=16000).contains(&self.y)
            || !(1..=8000).contains(&self.w)
            || !(1..=8000).contains(&self.h)
        {
            return false;
        }
        if self.kind == Kind::Image {
            return valid_asset(&self.asset)
                && self.text.is_empty()
                && self.color.is_empty()
                && self.font.is_empty()
                && self.points.is_empty();
        }
        if color(&self.color).is_none() || !(1..=120).contains(&self.size) || !self.asset.is_empty() {
            return false;
        }
        if self.kind.text() {
            return matches!(self.font.as_str(), "sans" | "serif" | "mono" | "hand")
                && !self.text.trim().is_empty()
                && self.text.chars().count() <= 1000
                && !self.text.contains('\0')
                && self.points.is_empty();
        }
        if !self.font.is_empty() || !self.text.is_empty() {
            return false;
        }
        if self.kind.path() {
            (1..=512).contains(&self.points.len())
                && (!self.kind.shape() || self.points.len() == 2)
                && self
                    .points
                    .iter()
                    .all(|p| (0..=1000).contains(&p.x) && (0..=1000).contains(&p.y))
        } else {
            self.points.is_empty()
        }
    }
    pub fn editable(&self, rights: &Access) -> bool {
        rights.write && self.kind.text() && self.by == rights.user
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(super) struct Page {
    pub id: String,
    pub name: String,
    pub owner: String,
    pub changed: u64,
    pub epoch: u64,
}

fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= 60 && !name.chars().any(char::is_control)
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(super) struct Access {
    pub user: String,
    pub write: bool,
    pub manage: bool,
    pub attach: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Board {
    pub revision: u64,
    pub access: Access,
    pub page: Page,
    pub pages: Vec<Page>,
    pub objects: Vec<Item>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Operation {
    Create,
    Rename,
    Drop,
    Clear,
}
impl Operation {
    pub fn naming(self) -> bool {
        matches!(self, Self::Create | Self::Rename)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Create => "tuval.create",
            Self::Rename => "tuval.rename",
            Self::Drop => "tuval.drop",
            Self::Clear => "roomActivities.clear",
        }
    }
    fn action(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Rename => "rename",
            Self::Drop => "drop",
            Self::Clear => "clear",
        }
    }
}
impl Board {
    pub fn read(data: Value, user: i64) -> Option<Self> {
        // Reject a strokes-only HTTP 200. Clearing that projection would erase unseen objects.
        let revision = data.get("revision")?.as_i64().and_then(|v| u64::try_from(v).ok())?;
        let mut data = data;
        let access: Access = serde_json::from_value(data["access"].take()).ok()?;
        if user <= 0 || access.user != user.to_string() || (!access.write && (access.manage || access.attach)) {
            return None;
        }
        let pages: Vec<Page> = serde_json::from_value(data["pages"].take()).ok()?;
        let mut seen = HashSet::new();
        if !(1..=MAX_PAGES).contains(&pages.len())
            || pages.iter().any(|p| {
                !key(&p.id)
                    || !seen.insert(&p.id)
                    || (!p.name.is_empty() && !valid_name(&p.name))
                    || (!p.owner.is_empty() && !valid_id(&p.owner))
                    || p.changed > revision
                    || p.epoch > revision
            })
        {
            return None;
        }
        let mut page_data = data["board"].take();
        let value = page_data.get_mut("objects")?.take();
        let page: Page = serde_json::from_value(page_data).ok()?;
        if !pages.contains(&page) {
            return None;
        }
        let objects: Vec<Item> = if value.is_null() {
            vec![]
        } else {
            if value.as_array()?.len() > MAX_OBJECTS {
                return None;
            }
            serde_json::from_value(value).ok()?
        };
        let mut ids = HashSet::new();
        if objects
            .iter()
            .any(|o| !o.valid() || o.v == 0 || o.v > revision.max(1) || !ids.insert(&o.id))
        {
            return None;
        }
        Some(Self {
            revision,
            access,
            page,
            pages,
            objects,
        })
    }
    pub fn own_page(&self) -> bool {
        self.access.write && (self.access.manage || self.page.owner == self.access.user)
    }
    pub fn same_editor(&self, other: &Board) -> bool {
        self.page.id == other.page.id
            && self.page.epoch == other.page.epoch
            && self.access.user == other.access.user
            && self.access.write == other.access.write
    }
    pub fn operation(&self, mode: Operation, name: &str, confirmed_revision: u64) -> Option<Value> {
        let name = name.trim();
        if !self.access.write || confirmed_revision != self.revision || (mode.naming() && !valid_name(name)) {
            return None;
        }
        match mode {
            Operation::Rename | Operation::Drop if !self.own_page() => return None,
            Operation::Create if self.pages.len() >= MAX_PAGES => return None,
            Operation::Clear if !self.access.manage || self.objects.is_empty() => return None,
            _ => {}
        }
        let mut body = self.envelope(mode.action());
        if mode.naming() {
            body["name"] = json!(name);
        }
        Some(body)
    }
    fn envelope(&self, action: &str) -> Value {
        json!({"action":action,"revision":self.revision,"page":self.page.id,"epoch":self.page.epoch})
    }
    pub fn edit(&self, edit: &Edit) -> Option<Value> {
        if !self.access.write || edit.empty() || edit.before.len() > MAX_OBJECTS || edit.after.len() > MAX_OBJECTS {
            return None;
        }
        let current: HashMap<_, _> = self.objects.iter().map(|o| (&o.id, o)).collect();
        let mut before = HashSet::new();
        if edit
            .before
            .iter()
            .any(|o| current.get(&o.id).copied() != Some(o) || !before.insert(&o.id))
        {
            return None;
        }
        let mut after = HashSet::new();
        for o in &edit.after {
            if !o.valid() || !after.insert(&o.id) {
                return None;
            }
            if let Some(old) = current.get(&o.id) {
                if !before.contains(&o.id)
                    || o.v != old.v
                    || o.kind != old.kind
                    || o.asset != old.asset
                    || (o.text != old.text && old.by != self.access.user)
                {
                    return None;
                }
            } else if o.v != 0 || (o.kind == Kind::Image && !self.access.attach) {
                return None;
            }
        }
        let remove: Vec<_> = edit
            .before
            .iter()
            .filter(|o| !after.contains(&o.id))
            .map(|o| json!({"id":o.id,"v":o.v}))
            .collect();
        if remove.len() + after.len() > MAX_OBJECTS || current.len() + after.len() - before.len() > MAX_OBJECTS {
            return None;
        }
        let mut body = self.envelope("edit");
        body["put"] = json!(edit.after);
        body["remove"] = Value::Array(remove);
        Some(body)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Edit {
    pub before: Vec<Item>,
    pub after: Vec<Item>,
}
impl Edit {
    pub fn adding(after: Vec<Item>) -> Self {
        Self { before: vec![], after }
    }
    pub fn removing(before: Vec<Item>) -> Self {
        Self { before, after: vec![] }
    }
    pub fn empty(&self) -> bool {
        self.before == self.after
    }
    pub fn overlay(&self, displayed: &mut Vec<Item>) {
        // Replace in place to preserve both stacking order and animated image identity.
        displayed.retain(|o| !self.before.iter().any(|b| b.id == o.id) || self.after.iter().any(|a| a.id == o.id));
        for o in &self.after {
            if let Some(slot) = displayed.iter_mut().find(|old| old.id == o.id) {
                *slot = o.clone();
            } else if o.v == 0 {
                displayed.push(o.clone());
            }
        }
    }
    fn inverse(&self, saved: &[Item]) -> Self {
        let before = saved
            .iter()
            .filter(|o| self.after.iter().any(|a| a.id == o.id))
            .cloned()
            .collect();
        let after = self
            .before
            .iter()
            .cloned()
            .map(|mut old| {
                old.v = saved.iter().find(|o| o.id == old.id).map_or(0, |o| o.v);
                old
            })
            .collect();
        Self { before, after }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Normal,
    Undo,
    Redo,
}

#[derive(Default)]
pub(super) struct History {
    pub undo: Vec<Edit>,
    pub redo: Vec<Edit>,
}
impl History {
    pub fn remember(&mut self, mode: Mode, edit: &Edit, saved: &[Item]) {
        let inverse = edit.inverse(saved);
        if mode == Mode::Normal {
            self.redo.clear();
        }
        let (remaining, dest) = match mode {
            Mode::Undo => (&mut self.undo, &mut self.redo),
            _ => (&mut self.redo, &mut self.undo),
        };
        if mode != Mode::Normal {
            remaining.pop();
            for restored in &inverse.before {
                let Some(step) = remaining
                    .iter_mut()
                    .rev()
                    .find(|op| op.before.iter().any(|o| o.id == restored.id))
                else {
                    continue;
                };
                let Some(expected) = step.before.iter_mut().find(|o| o.id == restored.id) else {
                    continue;
                };
                // Rebase only if this restores the exact state the older step expects.
                // Never turn a remote edit into an apparently local history entry.
                let mut prior = expected.clone();
                prior.v = restored.v;
                if &prior != restored {
                    continue;
                }
                *expected = restored.clone();
                for o in step.after.iter_mut().filter(|o| o.id == restored.id) {
                    o.v = restored.v;
                }
            }
        }
        dest.push(inverse);
        if dest.len() > 64 {
            dest.remove(0);
        }
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
