//! A presence change of a member of the open server, applied to the member list as it is (`MembersSidebar.tsx` →
//! `applyMemberPresence`): the member moves between the online roles and the offline group, the counts of the group headers
//! follow, and nothing is requested from the server.
use crate::server::{Line, Member};
use serde_json::Value;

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
fn move_count(title: &str, delta: i64) -> String {
    match title.rsplit_once(" — ") {
        Some((name, count)) => match count.trim().parse::<i64>() {
            Ok(count) => format!("{name} — {}", (count + delta).max(0)),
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
    (header + 1..lines.len()).find(|&index| matches!(lines[index], Line::Header(..))).unwrap_or(lines.len())
}

/// Takes the member at `at` out of its group: the count of the header goes down and an empty group disappears.
fn take_out(lines: &mut Vec<Line>, at: usize) {
    let header = header_above(lines, at);
    lines.remove(at);
    if let Some(header) = header {
        if let Line::Header(title, _) = &mut lines[header] {
            *title = move_count(title, -1);
        }
        if block_end(lines, header) == header + 1 {
            lines.remove(header);
        }
    }
}

pub(crate) fn remove_member(lines: &mut Vec<Line>, user: i64) {
    while let Some(at) = lines.iter().position(|line| matches!(line, Line::Member(member) if member.user_id == user)) {
        take_out(lines, at);
    }
}

/// Puts `member` at the end of the group with `key`, whose count goes up.
fn put_in(lines: &mut Vec<Line>, key: &str, member: Member) -> bool {
    let Some(header) = lines.iter().position(|line| header_key(line) == Some(key)) else { return false };
    let end = block_end(lines, header);
    lines.insert(end, Line::Member(member));
    if let Line::Header(title, _) = &mut lines[header] {
        *title = move_count(title, 1);
    }
    true
}

/// Applies a `presence_update` payload to the member list. `hide_offline`: the server hides its offline members.
pub(crate) fn apply(lines: &mut Vec<Line>, event: &Value, hide_offline: bool) -> PresenceChange {
    let user = crate::wire::id(&event["userId"])
        .or_else(|| crate::wire::id(&event["user_id"]))
        .or_else(|| crate::wire::id(&event["member"]["user_id"]))
        .and_then(|id| id.parse::<i64>().ok());
    let (Some(user), Some(state)) = (user, event["state"].as_str()) else { return PresenceChange::Ignored };
    let Some(at) = lines.iter().position(|line| matches!(line, Line::Member(member) if member.user_id == user)) else {
        // a global update cannot add somebody to a list that is filtered by the channel's permissions; one that brings the member can
        return if event["member"].is_object() { PresenceChange::Reload } else { PresenceChange::Ignored };
    };
    let Line::Member(existing) = &lines[at] else { return PresenceChange::Ignored };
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
    if let Some(custom) = event.get("customStatus").or_else(|| event.get("custom_status")) {
        member.custom = custom["text"].as_str().filter(|text| !text.is_empty()).map(str::to_owned);
        member.custom_emoji = custom["emoji"].as_str().map(str::to_owned);
    }

    let source_key = header_above(lines, at).and_then(|header| header_key(&lines[header]).map(str::to_owned)).unwrap_or_default();
    if online {
        // An online member changing between online states (online/idle/dnd/...) stays in its
        // exact role group and position; tearing out and reinserting would reorder the group or
        // destroy a 1-member role header.
        if !source_key.is_empty() && !source_key.starts_with("offline:") {
            lines[at] = Line::Member(member);
            return PresenceChange::Applied;
        }
        let target = match event["roleGroup"].as_object().filter(|group| group.get("type").and_then(Value::as_str) == Some("role")) {
            Some(group) => match group.get("roleId").and_then(crate::wire::id).filter(|id| !id.is_empty()) {
                Some(id) => format!("online:{id}"),
                None => return PresenceChange::Reload,
            },
            None => "online:all".to_owned(),
        };
        let exists = lines.iter().any(|line| header_key(line) == Some(target.as_str()));
        if !exists && target != "online:all" {
            // a role group that is not in the list yet has to be put in its place by position: the list is loaded again
            return PresenceChange::Reload;
        }
        take_out(lines, at);
        if !lines.iter().any(|line| header_key(line) == Some(target.as_str())) {
            // the default group is the last of the online ones, in front of the offline group
            let at = lines.iter().position(|line| header_key(line).is_some_and(|key| key.starts_with("offline:"))).unwrap_or(lines.len());
            lines.insert(at, Line::Header(format!("{} — 0", crate::i18n::tr("server.onlineMembers")), target.clone()));
        }
        put_in(lines, &target, member);
        return PresenceChange::Applied;
    }

    take_out(lines, at);
    if hide_offline {
        return PresenceChange::Applied;
    }
    let offline_key = lines.iter().find_map(|line| header_key(line).filter(|key| key.starts_with("offline:")).map(str::to_owned));
    let key = offline_key.unwrap_or_else(|| {
        lines.push(Line::Header(format!("{} — 0", crate::i18n::tr("server.offlineMembers")), "offline:flat".to_owned()));
        "offline:flat".to_owned()
    });
    put_in(lines, &key, member);
    PresenceChange::Applied
}

impl crate::home::HomeView {
    /// A `presence_update` of the open server: the member list follows it in place; only a list that cannot be updated that way is loaded
    /// again. Returns whether something changed.
    pub(crate) fn apply_presence_to_members(&mut self, event: &Value, guild: usize, cx: &mut gpui::Context<Self>) -> bool {
        let hide_offline = self.data().and_then(|data| data.guilds.get(guild)).is_some_and(|guild| guild.hide_offline);
        let Some(state) = self.server.as_mut() else { return false };
        let crate::home::Fetch::Ready(rows) = &mut state.members else { return false };
        match apply(rows, event, hide_offline) {
            PresenceChange::Applied => {
                crate::members_sidebar::sync_list(&state.members_list, &mut state.members_keys, rows);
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
mod tests {
    use super::*;
    use serde_json::json;

    fn member(id: i64, status: &str) -> Member {
        crate::server::member_of(&json!({"user_id": id, "username": format!("u{id}")}), status, 0)
    }

    fn list() -> Vec<Line> {
        vec![
            Line::Header("Mod — 2".into(), "online:7".into()),
            Line::Member(member(1, "online")),
            Line::Member(member(2, "idle")),
            Line::Header("Online — 1".into(), "online:all".into()),
            Line::Member(member(3, "online")),
            Line::Header("Offline — 2".into(), "offline:flat".into()),
            Line::Member(member(4, "offline")),
            Line::Member(member(5, "offline")),
        ]
    }

    fn shape(lines: &[Line]) -> Vec<String> {
        lines
            .iter()
            .map(|line| match line {
                Line::Header(title, key) => format!("#{key}:{title}"),
                Line::Member(member) => format!("{}:{}", member.user_id, member.status),
            })
            .collect()
    }

    #[test]
    fn a_member_going_offline_moves_to_the_offline_group_and_the_counts_follow() {
        let mut lines = list();
        assert_eq!(apply(&mut lines, &json!({"userId": "3", "state": "offline"}), false), PresenceChange::Applied);
        // the default group had only that member: it is gone
        assert_eq!(
            shape(&lines),
            ["#online:7:Mod — 2", "1:online", "2:idle", "#offline:flat:Offline — 3", "4:offline", "5:offline", "3:offline"]
        );
    }

    #[test]
    fn going_offline_keeps_status_until_an_explicit_clear() {
        let mut lines = list();
        lines[4] = Line::Member(crate::server::member_of(&json!({
            "user_id": 3, "user_metadata": {"custom_status_text": "Away", "custom_status_emoji": "👋"}
        }), "online", 0));
        assert_eq!(apply(&mut lines, &json!({"userId": "3", "state": "offline"}), false), PresenceChange::Applied);
        assert!(matches!(lines.last(), Some(Line::Member(member))
            if member.custom.as_deref() == Some("Away") && member.custom_emoji.as_deref() == Some("👋")));
        assert_eq!(apply(&mut lines, &json!({"userId": "3", "state": "offline", "customStatus": null}), false), PresenceChange::Applied);
        assert!(matches!(lines.last(), Some(Line::Member(member))
            if member.custom.is_none() && member.custom_emoji.is_none()));
    }

    #[test]
    fn a_member_going_online_comes_to_the_default_group_or_the_role_of_the_event() {
        let mut lines = list();
        assert_eq!(apply(&mut lines, &json!({"userId": "4", "state": "online"}), false), PresenceChange::Applied);
        assert_eq!(shape(&lines)[3..], ["#online:all:Online — 2", "3:online", "4:online", "#offline:flat:Offline — 1", "5:offline"]);
        let mut lines = list();
        let event = json!({"userId": 5, "state": "dnd", "roleGroup": {"type": "role", "roleId": "7", "roleName": "Mod"}});
        assert_eq!(apply(&mut lines, &event, false), PresenceChange::Applied);
        assert_eq!(shape(&lines)[..4], ["#online:7:Mod — 3", "1:online", "2:idle", "5:dnd"]);
        // a role that is not in the list needs the list to be loaded again
        let mut lines = list();
        let event = json!({"userId": 5, "state": "online", "roleGroup": {"type": "role", "roleId": "99"}});
        assert_eq!(apply(&mut lines, &event, false), PresenceChange::Reload);
        assert_eq!(shape(&lines), shape(&list()));
    }

    #[test]
    fn a_change_between_online_states_keeps_the_role_order_and_single_member_header() {
        let mut lines = list();
        assert_eq!(apply(&mut lines, &json!({"userId": "1", "state": "idle"}), false), PresenceChange::Applied);
        assert_eq!(shape(&lines)[..3], ["#online:7:Mod — 2", "1:idle", "2:idle"]);

        let mut single_role = vec![
            Line::Header("Asistan — 1".into(), "online:42".into()),
            Line::Member(member(10, "online")),
            Line::Header("Üye — 1".into(), "online:all".into()),
            Line::Member(member(11, "online")),
            Line::Header("Çevrimdışı — 1".into(), "offline:flat".into()),
            Line::Member(member(12, "offline")),
        ];
        assert_eq!(apply(&mut single_role, &json!({"userId": "10", "state": "dnd"}), false), PresenceChange::Applied);
        assert_eq!(
            shape(&single_role),
            ["#online:42:Asistan — 1", "10:dnd", "#online:all:Üye — 1", "11:online", "#offline:flat:Çevrimdışı — 1", "12:offline"]
        );

        let mut lines = list();
        assert_eq!(apply(&mut lines, &json!({"userId": "2", "state": "invisible"}), true), PresenceChange::Applied);
        assert!(!shape(&lines).iter().any(|row| row.starts_with("2:")));
        assert_eq!(shape(&lines)[0], "#online:7:Mod — 1");
    }

    #[test]
    fn an_unknown_member_is_not_added() {
        let mut lines = list();
        assert_eq!(apply(&mut lines, &json!({"userId": "99", "state": "online"}), false), PresenceChange::Ignored);
        assert_eq!(apply(&mut lines, &json!({"userId": "99", "state": "online", "member": {"user_id": 99}}), false), PresenceChange::Reload);
        assert_eq!(apply(&mut lines, &json!({"state": "online"}), false), PresenceChange::Ignored);
        assert_eq!(shape(&lines), shape(&list()));
    }
}
