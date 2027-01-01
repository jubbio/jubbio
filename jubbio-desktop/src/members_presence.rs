//! The channel's permission-filtered member pages and live status/role changes.
//! Role positions order groups. Inside each group the sidebar cursor uses numeric user IDs.
use crate::server::{Line, Member};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[cfg(any(debug_assertions, test))]
pub(crate) mod gallery;

/// What became of a presence event.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PresenceChange {
    /// The list was changed.
    Applied,
    /// The event does not concern the list (an unknown member, a state that is not one).
    Ignored,
    /// The list cannot be updated in place (the member's group is not there yet): the list has to be loaded again.
    Reload,
}

const ONLINE_STATES: [&str; 5] = ["online", "idle", "dnd", "streaming", "mobile"];

pub(crate) fn is_online(state: &str) -> bool {
    ONLINE_STATES.contains(&state)
}

fn header_key(line: &Line) -> Option<&str> {
    match line {
        Line::Header(_, key) => Some(key),
        Line::Member(_) => None,
    }
}

/// `"Name — 12"` with the count moved by `delta`.
fn move_count(title: &str, delta: i64, loaded: usize) -> String {
    match title.rsplit_once(" — ") {
        Some((name, count)) => match count.trim().parse::<i64>() {
            Ok(count) => format!("{name} — {}", count.saturating_add(delta).max(loaded as i64)),
            Err(_) => title.to_owned(),
        },
        None => title.to_owned(),
    }
}

/// The index of the header above `at`.
fn header_above(lines: &[Line], at: usize) -> Option<usize> {
    (0..at).rev().find(|&index| matches!(lines[index], Line::Header(..)))
}

/// The end of the block of members that starts under the header at `header` (the next header or the end of the list).
fn block_end(lines: &[Line], header: usize) -> usize {
    (header + 1..lines.len())
        .find(|&index| matches!(lines[index], Line::Header(..)))
        .unwrap_or(lines.len())
}

/// Takes the member at `at` out of its group: the count of the header goes down and an empty group disappears.
fn take_out(lines: &mut Vec<Line>, at: usize) {
    let header = header_above(lines, at);
    lines.remove(at);
    if let Some(header) = header {
        let loaded = block_end(lines, header) - header - 1;
        if let Line::Header(title, _) = &mut lines[header] {
            *title = move_count(title, -1, loaded);
        }
        if loaded == 0 {
            lines.remove(header);
        }
    }
}

pub(crate) fn remove_member(lines: &mut Vec<Line>, user: i64) {
    while let Some(at) = lines
        .iter()
        .position(|line| matches!(line, Line::Member(member) if member.user_id == user))
    {
        take_out(lines, at);
    }
}

/// Keep the same user-id order as the web after a group transition.
fn put_in(lines: &mut Vec<Line>, key: &str, member: Member) -> bool {
    let Some(header) = lines.iter().position(|line| header_key(line) == Some(key)) else {
        return false;
    };
    let end = block_end(lines, header);
    lines.insert(end, Line::Member(member));
    lines[header + 1..=end].sort_unstable_by_key(|line| match line {
        Line::Member(row) => row.user_id,
        Line::Header(..) => unreachable!(),
    });
    if let Line::Header(title, _) = &mut lines[header] {
        *title = move_count(title, 1, end - header);
    }
    true
}

/// Applies a `presence_update` payload to the member list. `hide_offline`: the server hides its offline members.
#[cfg(test)]
pub(crate) fn apply(lines: &mut Vec<Line>, event: &Value, hide_offline: bool) -> PresenceChange {
    apply_with_roles(lines, event, hide_offline, None)
}

type Roles = HashMap<String, Value>;

fn position(row: &Value) -> Option<u64> {
    crate::wire::uint(&row["position"]).filter(|&n| n > 0)
}

pub(crate) fn next_cursor(raw: &Value, previous: Option<&str>) -> Option<String> {
    let info = &raw["page_info"];
    if info["has_next"] != true {
        return None;
    }
    crate::wire::id(&info["next_cursor"]).filter(|next| Some(next.as_str()) != previous)
}

fn user_id(event: &Value) -> Option<i64> {
    let id = event
        .get("userId")
        .or_else(|| event.get("user_id"))
        .unwrap_or(&event["member"]["user_id"]);
    crate::wire::id(id)?.parse().ok().filter(|&id| id > 0)
}

fn group_for(lines: &[Line], user: i64) -> Option<String> {
    let at = lines
        .iter()
        .position(|line| matches!(line, Line::Member(m) if m.user_id == user))?;
    header_key(&lines[header_above(lines, at)?]).map(str::to_owned)
}

/// Live rows can cross a cursor in either direction. Keep rows below an
/// unfinished group off the virtual list, but available for a fast reconnect.
#[derive(Default)]
pub(crate) struct MemberPages {
    deferred: Vec<Line>,
    ranks: HashMap<String, u64>,
    totals: HashMap<String, usize>,
    online_total: Option<usize>,
    epochs: HashMap<i64, u64>,
    more: bool,
    pending: std::collections::BTreeSet<i64>,
    lookup: Option<u64>,
    pub(crate) revision: u64,
}

impl MemberPages {
    /// The same tie break as roleHierarchy.ts, including IDs too large for a JS number.
    fn order<'a>(&self, key: &'a str) -> (u8, u64, usize, &'a str) {
        let section = match key {
            "online:all" | "online:flat" => 1,
            key if key.starts_with("offline:") => 2,
            _ => 0,
        };
        (
            section,
            self.ranks.get(key).copied().unwrap_or(u64::MAX),
            key.len(),
            key,
        )
    }

    fn record_rows(&mut self, members: &Value) {
        for member in crate::wire::rows(members) {
            if let Some(id) = user_id(member).or_else(|| crate::wire::id(&member["id"])?.parse().ok()) {
                self.epochs
                    .entry(id)
                    .or_insert_with(|| crate::wire::uint(&member["presence"]["epoch"]).unwrap_or(0));
            }
        }
    }

    pub(crate) fn merge(
        &mut self,
        rows: &mut Vec<Line>,
        raw: &Value,
        roles: &[(String, Value)],
        more: bool,
        preserve_totals: bool,
    ) {
        self.more = more;
        let info = &raw["page_info"];
        for (id, role) in roles {
            if let Some(rank) = position(role) {
                self.ranks.insert(format!("online:{id}"), rank);
            }
        }
        let count = |v: &Value| crate::wire::uint(v).and_then(|v| usize::try_from(v).ok());
        let mut totals = HashMap::new();
        let mut online = count(&info["online_count"]);
        for group in crate::wire::rows(&raw["presence_groups"]) {
            let status = group["status"].as_str().unwrap_or("offline");
            if status == "online" {
                online = online.or_else(|| count(&group["count"]));
            }
            if group["members"].is_array() {
                self.record_rows(&group["members"]);
                if let Some(n) = count(&group["count"]) {
                    totals.insert(format!("{status}:flat"), n);
                }
            }
            for role in crate::wire::rows(&group["roles"]) {
                self.record_rows(&role["members"]);
                let Some(id) = crate::wire::id(&role["role_id"]).or_else(|| crate::wire::id(&role["role_name"])) else {
                    continue;
                };
                let key = format!("{status}:{id}");
                if let Some(rank) = crate::wire::uint(&role["role_position"]).filter(|&n| n > 0) {
                    self.ranks.insert(key.clone(), rank);
                }
                if let Some(n) = count(&role["count"]) {
                    totals.insert(key, n);
                }
            }
        }
        if let Some(roles) = info["role_counts"].as_object() {
            if !preserve_totals {
                // The server omits groups whose current count is zero.
                self.totals.retain(|key, _| !key.starts_with("online:"));
            }
            for (id, value) in roles {
                if let Some(n) = count(value) {
                    totals.insert(format!("online:{id}"), n);
                }
            }
        }
        if let Some(n) = count(&info["offline_count"]) {
            totals.insert("offline:flat".to_owned(), n);
        }
        // A response that started before a live transition cannot undo its counts.
        if !preserve_totals || self.online_total.is_none() {
            self.online_total = online.or(self.online_total);
        }
        for (key, value) in totals {
            if !preserve_totals || !self.totals.contains_key(&key) {
                self.totals.insert(key, value);
            }
        }

        self.merge_blocks(rows, crate::server::parse_members(raw, roles));
    }

    fn merge_blocks(&mut self, rows: &mut Vec<Line>, page: Vec<Line>) {
        // Existing rows win over duplicated cursor boundaries, even when the
        // returning page still lists a member under their previous role.
        let mut groups: HashMap<String, (String, Vec<Member>)> = HashMap::new();
        let mut seen = HashSet::new();
        let mut current = None;
        for row in rows.drain(..).chain(self.deferred.drain(..)).chain(page) {
            match row {
                Line::Header(title, key) => {
                    groups.entry(key.clone()).or_default().0 = title;
                    current = Some(key);
                }
                Line::Member(member) if seen.insert(member.user_id) => {
                    if let Some((_, members)) = current.as_ref().and_then(|key| groups.get_mut(key)) {
                        members.push(member);
                    }
                }
                _ => {}
            }
        }
        let mut ordered: Vec<_> = groups.into_iter().collect();
        ordered.sort_unstable_by(|(a, _), (b, _)| self.order(a).cmp(&self.order(b)));
        for (key, (title, mut members)) in ordered {
            if members.is_empty() {
                continue;
            }
            members.sort_unstable_by_key(|member| member.user_id);
            rows.push(Line::Header(title, key));
            rows.extend(members.into_iter().map(Line::Member));
        }
        self.partition(rows);
    }

    fn role_metadata(&mut self, rows: &mut Vec<Line>, event: &Value, catalog: &mut Roles) {
        let changes = event.get("changes").filter(|v| v.is_object()).unwrap_or(event);
        let mut updates = Vec::new();
        if changes["reordered"] == true {
            for update in crate::wire::rows(&changes["updates"]) {
                if let (Some(id), Some(rank)) = (crate::wire::id(&update["role_id"]), position(update)) {
                    updates.push((id, rank));
                }
            }
        } else if let Some(id) = crate::wire::id(&event["role_id"]) {
            if let Some(rank) = position(changes).or_else(|| position(event)) {
                updates.push((id.clone(), rank));
            }
            let key = format!("online:{id}");
            let color_roles = catalog.iter().map(|(id, role)| (id.as_str(), role)).collect();
            for row in rows.iter_mut().chain(&mut self.deferred) {
                match row {
                    Line::Header(title, group) if *group == key => {
                        if let Some(name) = changes["name"].as_str().filter(|name| !name.is_empty()) {
                            if let Some((_, count)) = title.rsplit_once(" — ") {
                                *title = format!("{name} — {count}");
                            }
                        }
                    }
                    Line::Member(m) if changes.get("color").is_some() && m.role_ids.contains(&id) => {
                        m.color =
                            crate::server::member_role_color(&serde_json::json!({"roles":m.role_ids}), &color_roles);
                    }
                    _ => {}
                }
            }
        }
        if !updates.is_empty() {
            for (id, rank) in updates {
                self.ranks.insert(format!("online:{id}"), rank);
                if let Some(role) = catalog.get_mut(&id) {
                    role["position"] = Value::from(rank);
                }
            }
            self.merge_blocks(rows, Vec::new());
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// Do not expose a lower role before the last visible member of the
    /// higher one. An exhausted cursor always releases all buffered rows.
    fn partition(&mut self, rows: &mut Vec<Line>) {
        let mut active = 0;
        let mut cut = rows.len();
        let mut at = 0;
        let mut loaded = HashSet::new();
        while at < rows.len() {
            let end = block_end(rows, at);
            let n = end - at - 1;
            if let Line::Header(title, key) = &mut rows[at] {
                let total = self.totals.get(key).copied().unwrap_or(n).max(n);
                if let Some((name, _)) = title.rsplit_once(" — ") {
                    *title = format!("{name} — {total}");
                }
                if key.starts_with("online:") {
                    active += n;
                    loaded.insert(key.clone());
                    if n < total {
                        cut = cut.min(end);
                    }
                } else if self.online_total.is_some_and(|total| active < total) {
                    cut = cut.min(at);
                }
            }
            at = end;
        }
        if !self.more {
            return;
        }
        // The only loaded member of a partially loaded role may have moved
        // away. Its remaining members still precede any lower role.
        if let Some(missing) = self
            .totals
            .iter()
            .filter(|(key, n)| **n > 0 && self.ranks.contains_key(*key) && !loaded.contains(*key))
            .map(|(key, _)| self.order(key))
            .min()
        {
            if let Some(at) = rows
                .iter()
                .position(|line| header_key(line).is_some_and(|key| self.order(key) > missing))
            {
                cut = cut.min(at);
            }
        }
        if cut < rows.len() {
            self.deferred = rows.split_off(cut);
        }
    }

    fn moved(&mut self, before: &str, after: Option<&str>) {
        self.revision = self.revision.wrapping_add(1);
        if Some(before) == after {
            return;
        }
        if let Some(n) = self.totals.get_mut(before) {
            *n = n.saturating_sub(1);
        }
        if let Some(n) = after.and_then(|key| self.totals.get_mut(key)) {
            *n += 1;
        }
        if let Some(n) = &mut self.online_total {
            *n = n.saturating_sub(usize::from(before.starts_with("online:")))
                + usize::from(after.is_some_and(|key| key.starts_with("online:")));
        }
    }

    pub(crate) fn remove(&mut self, rows: &mut Vec<Line>, user: i64) {
        self.pending.remove(&user);
        rows.append(&mut self.deferred);
        if let Some(before) = group_for(rows, user) {
            remove_member(rows, user);
            self.moved(&before, None);
            self.epochs.remove(&user);
        }
        self.partition(rows);
    }

    fn take_lookup(&mut self) -> Vec<i64> {
        (0..50).map_while(|_| self.pending.pop_first()).collect()
    }

    /// An unseen member may have a guild presence without permission to view
    /// this channel. Only add rows the channel endpoint returned for this batch.
    fn filter_lookup(&self, rows: &[Line], raw: &mut Value, requested: &HashSet<i64>, hide_offline: bool) {
        let Some(groups) = raw["presence_groups"].as_array_mut() else {
            return;
        };
        let partial = self.more
            && !rows
                .iter()
                .any(|row| header_key(row).is_some_and(|key| key.starts_with("offline:")));
        let last_role = rows
            .iter()
            .rev()
            .filter_map(header_key)
            .find(|key| key.starts_with("online:"));
        groups
            .retain(|group| group["status"] == "online" || (!hide_offline && !partial && group["status"] == "offline"));
        let authorized =
            |member: &Value| user_id(member).is_some_and(|id| requested.contains(&id) && !self.pending.contains(&id));
        for group in groups {
            if let Some(members) = group["members"].as_array_mut() {
                members.retain(authorized);
            }
            if let Some(roles) = group["roles"].as_array_mut() {
                roles.retain_mut(|role| {
                    let Some(id) = crate::wire::id(&role["role_id"]) else {
                        return false;
                    };
                    let key = format!("online:{id}");
                    if let Some(last) = last_role.filter(|_| partial) {
                        let mut order = self.order(&key);
                        if let Some(rank) = crate::wire::uint(&role["role_position"]).filter(|&n| n > 0) {
                            order.1 = rank;
                        }
                        if order > self.order(last) {
                            return false;
                        }
                    }
                    let Some(members) = role["members"].as_array_mut() else {
                        return false;
                    };
                    members.retain(authorized);
                    !members.is_empty()
                });
            }
        }
    }

    fn change(
        &mut self,
        rows: &mut Vec<Line>,
        event: &Value,
        hide_offline: bool,
        roles: Option<&Roles>,
        role_change: bool,
    ) -> PresenceChange {
        let Some(user) = user_id(event) else {
            return PresenceChange::Ignored;
        };
        let epoch = crate::wire::uint(&event["epoch"]).unwrap_or(0);
        let old = self.epochs.get(&user).copied().unwrap_or(0);
        if !role_change
            && epoch > 0
            && (epoch < old
                || (epoch == old
                    && rows.iter().chain(&self.deferred).any(
                        |line| matches!(line, Line::Member(m) if m.user_id == user && event["state"] != m.status),
                    )))
        {
            return PresenceChange::Ignored;
        }
        let Some(before) = group_for(rows, user).or_else(|| group_for(&self.deferred, user)) else {
            return if event["member"].is_object() {
                PresenceChange::Reload
            } else {
                PresenceChange::Ignored
            };
        };
        rows.append(&mut self.deferred);
        let result = if role_change {
            apply_role_change(rows, event, roles)
        } else {
            apply_with_roles(rows, event, hide_offline, roles)
        };
        if result == PresenceChange::Applied {
            let after = group_for(rows, user);
            self.moved(&before, after.as_deref());
            if after.is_none() {
                self.epochs.remove(&user);
            } else if !role_change && epoch > 0 {
                self.epochs.insert(user, epoch);
            }
        }
        self.partition(rows);
        result
    }

    /// Like the web, only reconcile rows already authorized by the channel REST response.
    pub(crate) fn reconcile(
        &mut self,
        rows: &mut Vec<Line>,
        live: &HashMap<String, Value>,
        hide_offline: bool,
        roles: Option<&Roles>,
    ) {
        let updates: Vec<_> = rows
            .iter()
            .chain(&self.deferred)
            .filter_map(|line| {
                let Line::Member(member) = line else { return None };
                let id = member.user_id;
                let event = live.get(&id.to_string())?;
                let epoch = crate::wire::uint(&event["epoch"])?;
                if epoch <= self.epochs.get(&id).copied().unwrap_or(0) {
                    return None;
                }
                let status = event["status"].as_str().or_else(|| event["state"].as_str())?;
                let mut update = event.clone();
                update["userId"] = Value::from(id);
                update["state"] = Value::from(status);
                Some(update)
            })
            .collect();
        for event in updates {
            self.change(rows, &event, hide_offline, roles, false);
        }
    }
}

fn online_group(event: &Value, source: &str, member: &Member, roles: Option<&Roles>) -> Option<String> {
    // A server-selected role (or explicit reset) wins over stale client assignments.
    if let Some(group) = event
        .get("roleGroup")
        .or_else(|| event.get("role_group"))
        .filter(|v| v.is_object())
    {
        if group["type"] == "role" {
            let id = crate::wire::id(group.get("roleId").or_else(|| group.get("role_id"))?)?;
            return (!id.is_empty()).then(|| format!("online:{id}"));
        }
        if group["type"] == "all" {
            return Some("online:all".into());
        }
    }
    if source.starts_with("online:") && !matches!(source, "online:all" | "online:flat") {
        return Some(source.to_owned());
    }
    let top = member
        .role_ids
        .iter()
        .filter_map(|id| {
            let role = roles?.get(id)?;
            let rank = position(role)?;
            (role["hoist"] == true).then_some((rank, id.len(), id))
        })
        .min();
    Some(top.map_or_else(|| "online:all".to_owned(), |(_, _, id)| format!("online:{id}")))
}

/// A role event is not a presence transition. The embedded snapshot can have
/// an older status, so retain all latest presence fields, including mobile.
fn apply_role_change(lines: &mut Vec<Line>, event: &Value, roles: Option<&Roles>) -> PresenceChange {
    let Some(user) = user_id(event) else {
        return PresenceChange::Ignored;
    };
    let Some(at) = lines
        .iter()
        .position(|line| matches!(line, Line::Member(member) if member.user_id == user))
    else {
        return PresenceChange::Reload;
    };
    let Line::Member(previous) = &lines[at] else {
        unreachable!()
    };
    let data = &event["member"];
    let Some(refs) = data["roles"].as_array() else {
        return PresenceChange::Reload;
    };
    let mut catalog = roles.cloned().unwrap_or_default();
    let mut member = previous.clone();
    member.role_ids.clear();
    for reference in refs {
        let Some(id) = crate::wire::id(
            reference
                .get("id")
                .or_else(|| reference.get("role_id"))
                .unwrap_or(reference),
        ) else {
            return PresenceChange::Reload;
        };
        if reference.is_object() {
            catalog.entry(id.clone()).or_insert_with(|| reference.clone());
        }
        member.role_ids.push(id);
    }
    let color_roles = catalog.iter().map(|(id, role)| (id.as_str(), role)).collect();
    member.color = crate::server::member_role_color(data, &color_roles)
        .or_else(|| crate::server::member_role_color(event, &color_roles));
    if member.offline {
        lines[at] = Line::Member(member);
        return PresenceChange::Applied;
    }
    let key = if let Some(id) = data.get("hoist_role_id") {
        // An explicit null removes hoisting even while the catalog is stale.
        match crate::wire::id(id) {
            Some(id) => format!("online:{id}"),
            None if id.is_null() => "online:all".to_owned(),
            None => return PresenceChange::Reload,
        }
    } else {
        if member.role_ids.iter().any(|id| !catalog.contains_key(id)) {
            return PresenceChange::Reload;
        }
        online_group(&Value::Null, "", &member, Some(&catalog)).unwrap_or_else(|| "online:all".to_owned())
    };
    let group = if key == "online:all" {
        serde_json::json!({"type":"all"})
    } else {
        serde_json::json!({
            "type":"role", "roleId":key.trim_start_matches("online:"),
            "roleName": data["hoist_role_name"], "rolePosition": data["hoist_role_position"]
        })
    };
    let update = serde_json::json!({
        "userId":user, "state":member.status, "mobile_online":member.mobile_online, "roleGroup":group
    });
    let result = apply_with_roles(lines, &update, false, Some(&catalog));
    if result == PresenceChange::Applied {
        if let Some(index) = lines
            .iter()
            .position(|line| matches!(line, Line::Member(m) if m.user_id == user))
        {
            // MembersSidebar's member_role_changed uses upsertMemberOnline:
            // new assignments append until the next page/presence sort.
            let end = header_above(lines, index)
                .map(|header| block_end(lines, header))
                .unwrap_or(index + 1);
            lines.remove(index);
            lines.insert(end - 1, Line::Member(member));
        }
    }
    result
}

fn apply_with_roles(lines: &mut Vec<Line>, event: &Value, hide_offline: bool, roles: Option<&Roles>) -> PresenceChange {
    let user = user_id(event);
    let (Some(user), Some(state)) = (user, event["state"].as_str()) else {
        return PresenceChange::Ignored;
    };
    let Some(at) = lines
        .iter()
        .position(|line| matches!(line, Line::Member(member) if member.user_id == user))
    else {
        // a global update cannot add somebody to a list that is filtered by the channel's permissions; one that brings the member can
        return if event["member"].is_object() {
            PresenceChange::Reload
        } else {
            PresenceChange::Ignored
        };
    };
    let Line::Member(existing) = &lines[at] else {
        return PresenceChange::Ignored;
    };
    let online = is_online(state);
    let mut member = existing.clone();
    member.status = state.to_owned();
    member.offline = !online;
    member.mobile_online = Some(online && event["mobile_online"].as_bool() == Some(true));
    if !online {
        member.activities = Value::Null;
    } else if let Some(activities) = event.get("activities") {
        member.activities = activities.clone();
    }
    if !online {
        member.custom = None;
        member.custom_emoji = None;
    } else if let Some(custom) = event.get("customStatus").or_else(|| event.get("custom_status")) {
        member.custom = custom["text"]
            .as_str()
            .filter(|text| !text.is_empty())
            .map(str::to_owned);
        member.custom_emoji = custom["emoji"].as_str().map(str::to_owned);
    }

    let source_key = header_above(lines, at)
        .and_then(|header| header_key(&lines[header]).map(str::to_owned))
        .unwrap_or_default();
    // A status change inside a group must preserve its full, possibly paged count.
    if !online && !hide_offline && source_key.starts_with("offline:") {
        lines[at] = Line::Member(member);
        return PresenceChange::Applied;
    }
    if online {
        let Some(mut target) = online_group(event, &source_key, &member, roles) else {
            return PresenceChange::Reload;
        };
        if target == "online:all" && lines.iter().any(|line| header_key(line) == Some("online:flat")) {
            target = "online:flat".into();
        }
        if source_key == target {
            lines[at] = Line::Member(member);
            return PresenceChange::Applied;
        }
        let exists = lines.iter().any(|line| header_key(line) == Some(target.as_str()));
        let mut label = crate::i18n::tr("server.onlineMembers").to_owned();
        let mut rank = u64::MAX;
        if !exists && target != "online:all" {
            let id = target.trim_start_matches("online:");
            let catalog = roles.and_then(|catalog| catalog.get(id));
            let group = event.get("roleGroup").or_else(|| event.get("role_group"));
            let name = group
                .and_then(|g| g["roleName"].as_str().or_else(|| g["role_name"].as_str()))
                .filter(|name| !name.is_empty())
                .or_else(|| catalog?.get("name")?.as_str())
                .filter(|name| !name.is_empty());
            let order = group
                .and_then(|g| crate::wire::uint(&g["rolePosition"]).or_else(|| crate::wire::uint(&g["role_position"])))
                .filter(|&n| n > 0)
                .or_else(|| position(catalog?));
            let (Some(name), Some(order)) = (name, order) else {
                return PresenceChange::Reload;
            };
            label = name.to_owned();
            rank = order;
        }
        take_out(lines, at);
        if !exists {
            let at = lines
                .iter()
                .position(|line| {
                    let Some(key) = header_key(line) else { return false };
                    if key.starts_with("offline:") {
                        return true;
                    }
                    if matches!(key, "online:all" | "online:flat") {
                        return rank < u64::MAX;
                    }
                    let Some(id) = key.strip_prefix("online:") else {
                        return false;
                    };
                    let order = roles.and_then(|roles| roles.get(id)).and_then(position);
                    let target_id = target.trim_start_matches("online:");
                    order.is_some_and(|n| (n, id.len(), id) > (rank, target_id.len(), target_id))
                })
                .unwrap_or(lines.len());
            lines.insert(at, Line::Header(format!("{label} — 0"), target.clone()));
        }
        put_in(lines, &target, member);
        return PresenceChange::Applied;
    }

    take_out(lines, at);
    if hide_offline {
        return PresenceChange::Applied;
    }
    let offline_key = lines.iter().find_map(|line| {
        header_key(line)
            .filter(|key| key.starts_with("offline:"))
            .map(str::to_owned)
    });
    let key = offline_key.unwrap_or_else(|| {
        lines.push(Line::Header(
            format!("{} — 0", crate::i18n::tr("server.offlineMembers")),
            "offline:flat".to_owned(),
        ));
        "offline:flat".to_owned()
    });
    put_in(lines, &key, member);
    PresenceChange::Applied
}

impl crate::home::HomeView {
    fn schedule_member_lookup(&mut self, cx: &mut gpui::Context<Self>) {
        let Some(state) = self.server.as_mut() else { return };
        if state.member_pages.pending.is_empty() || state.member_pages.lookup.is_some() || state.channel.is_none() {
            return;
        }
        let token = crate::navigation::next_request_epoch();
        state.member_pages.lookup = Some(token);
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(200))
                .await;
            let _ = this.update(cx, |home, cx| home.lookup_channel_members(token, cx));
        })
        .detach();
    }

    fn lookup_channel_members(&mut self, token: u64, cx: &mut gpui::Context<Self>) {
        let Some(state) = self.server.as_ref().filter(|s| s.member_pages.lookup == Some(token)) else {
            return;
        };
        let Some(guild) = self
            .data()
            .and_then(|d| d.guilds.get(state.guild))
            .map(|g| g.id.clone())
        else {
            return;
        };
        let Some(channel) = self.primary_channel() else { return };
        let state = self.server.as_mut().unwrap();
        let batch = state.member_pages.take_lookup();
        if batch.is_empty() {
            state.member_pages.lookup = None;
            return;
        }
        let revision = state.member_pages.revision;
        let ids = batch.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        let path = format!("/api/v1/guilds/{guild}/members/channel/{channel}");
        self.run_in_background(
            move |api| api.get::<Value>(&path, vec![("user_ids", ids)]),
            move |home, result, cx| {
                let Some(summary) = home
                    .server
                    .as_ref()
                    .and_then(|state| home.data()?.guilds.get(state.guild))
                    .filter(|summary| summary.id == guild)
                else {
                    return;
                };
                let hide_offline = summary.hide_offline;
                let roles = home.guild_role_rows(&guild);
                if home.primary_channel().as_ref() != Some(&channel) {
                    return;
                }
                let Some(state) = home.server.as_mut().filter(|state| {
                    state.member_pages.lookup == Some(token)
                }) else {
                    return;
                };
                state.member_pages.lookup = None;
                if let (Ok(mut raw), crate::home::Fetch::Ready(rows)) = (result, &mut state.members) {
                    let requested: HashSet<_> = batch
                        .iter()
                        .copied()
                        .filter(|id| {
                            !home.stores.profiles.deleted_bots.contains(id) && !state.member_pages.pending.contains(id)
                        })
                        .collect();
                    if !requested.is_empty() {
                        let preserve = requested.len() != batch.len() || revision != state.member_pages.revision;
                        state
                            .member_pages
                            .filter_lookup(rows, &mut raw, &requested, hide_offline);
                        state
                            .member_pages
                            .merge(rows, &raw, &roles, state.members_cursor.is_some(), preserve);
                        state.member_pages.reconcile(
                            rows,
                            &home.stores.presence,
                            hide_offline,
                            home.stores.guild_roles.get(&guild),
                        );
                        crate::members_sidebar::sync_list(&state.members_list, &mut state.members_keys, rows);
                        cx.notify();
                    }
                }
                home.schedule_member_lookup(cx);
            },
            cx,
        );
    }

    pub(crate) fn apply_member_role_metadata(&mut self, event: &Value) {
        let Some(guild) = crate::wire::id(&event["guild_id"]) else {
            return;
        };
        let Some(state) = self.server.as_mut() else { return };
        let crate::home::Fetch::Ready(rows) = &mut state.members else {
            return;
        };
        let catalog = self.stores.guild_roles.entry(guild).or_default();
        state.member_pages.role_metadata(rows, event, catalog);
        crate::members_sidebar::sync_list(&state.members_list, &mut state.members_keys, rows);
    }

    pub(crate) fn apply_member_role_event(&mut self, event: &Value) {
        let Some(guild) = crate::wire::id(&event["guild_id"]) else {
            return;
        };
        if self
            .server
            .as_ref()
            .and_then(|state| self.data()?.guilds.get(state.guild))
            .is_none_or(|s| s.id != guild)
        {
            return;
        }
        let catalog = self.stores.guild_roles.get(&guild);
        let Some(state) = self.server.as_mut() else { return };
        let crate::home::Fetch::Ready(rows) = &mut state.members else {
            return;
        };
        if state.member_pages.change(rows, event, false, catalog, true) == PresenceChange::Applied {
            crate::members_sidebar::sync_list(&state.members_list, &mut state.members_keys, rows);
        }
    }

    /// A `presence_update` of the open server: the member list follows it in place; only a list that cannot be updated that way is loaded
    /// again. Returns whether something changed.
    pub(crate) fn apply_presence_to_members(
        &mut self,
        event: &Value,
        guild: usize,
        cx: &mut gpui::Context<Self>,
    ) -> bool {
        let Some(summary) = self.data().and_then(|data| data.guilds.get(guild)) else {
            return false;
        };
        let hide_offline = summary.hide_offline;
        let catalog = self.stores.guild_roles.get(&summary.id);
        let Some(state) = self.server.as_mut() else {
            return false;
        };
        let crate::home::Fetch::Ready(rows) = &mut state.members else {
            return false;
        };
        if let Some(user) = user_id(event).filter(|id| *id <= i32::MAX as i64) {
            if !state.member_pages.epochs.contains_key(&user)
                && group_for(rows, user).is_none()
                && group_for(&state.member_pages.deferred, user).is_none()
            {
                // A guild-wide event alone cannot authorize a row.
                if !hide_offline || event["state"].as_str().is_some_and(is_online) {
                    state.member_pages.pending.insert(user);
                    self.schedule_member_lookup(cx);
                }
                return false;
            }
        }
        match state.member_pages.change(rows, event, hide_offline, catalog, false) {
            PresenceChange::Applied => {
                crate::members_sidebar::sync_list(&state.members_list, &mut state.members_keys, rows);
                if rows.is_empty() && state.members_cursor.is_some() {
                    self.load_more_members(cx);
                }
                true
            }
            PresenceChange::Ignored => false,
            PresenceChange::Reload => {
                self.refresh_members_soon(cx);
                false
            }
        }
    }
}

#[cfg(test)]
mod tests;
