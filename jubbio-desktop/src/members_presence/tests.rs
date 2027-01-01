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
    assert_eq!(
        apply(&mut lines, &json!({"userId": "3", "state": "offline"}), false),
        PresenceChange::Applied
    );
    // the default group had only that member: it is gone
    assert_eq!(
        shape(&lines),
        [
            "#online:7:Mod — 2",
            "1:online",
            "2:idle",
            "#offline:flat:Offline — 3",
            "3:offline",
            "4:offline",
            "5:offline"
        ]
    );
}

#[test]
fn going_offline_hides_status_even_when_the_event_has_no_explicit_clear() {
    let mut lines = list();
    lines[4] = Line::Member(crate::server::member_of(
        &json!({
            "user_id": 3, "user_metadata": {"custom_status_text": "Away", "custom_status_emoji": "👋"}
        }),
        "online",
        0,
    ));
    assert_eq!(
        apply(&mut lines, &json!({"userId": "3", "state": "offline"}), false),
        PresenceChange::Applied
    );
    assert!(lines.iter().any(|line| matches!(line, Line::Member(member)
        if member.user_id == 3 && member.custom.is_none() && member.custom_emoji.is_none())));
}

#[test]
fn a_member_going_online_comes_to_the_default_group_or_the_role_of_the_event() {
    let mut lines = list();
    assert_eq!(
        apply(&mut lines, &json!({"userId": "4", "state": "online"}), false),
        PresenceChange::Applied
    );
    assert_eq!(
        shape(&lines)[3..],
        [
            "#online:all:Online — 2",
            "3:online",
            "4:online",
            "#offline:flat:Offline — 1",
            "5:offline"
        ]
    );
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
fn a_change_between_online_states_keeps_the_role_and_a_hidden_offline_group_stays_hidden() {
    let mut lines = list();
    assert_eq!(
        apply(&mut lines, &json!({"userId": "1", "state": "idle"}), false),
        PresenceChange::Applied
    );
    assert_eq!(shape(&lines)[..3], ["#online:7:Mod — 2", "1:idle", "2:idle"]);
    let mut partial = vec![
        Line::Header("Mod — 61".into(), "online:7".into()),
        Line::Member(member(1, "idle")),
    ];
    assert_eq!(
        apply(&mut partial, &json!({"userId": 1, "state": "dnd"}), false),
        PresenceChange::Applied
    );
    assert_eq!(shape(&partial), ["#online:7:Mod — 61", "1:dnd"]);
    let mut lines = list();
    assert_eq!(
        apply(&mut lines, &json!({"userId": "2", "state": "invisible"}), true),
        PresenceChange::Applied
    );
    assert!(!shape(&lines).iter().any(|row| row.starts_with("2:")));
    assert_eq!(shape(&lines)[0], "#online:7:Mod — 1");
}

#[test]
fn live_role_change_moves_an_online_member_without_duplicating_or_losing_total() {
    let mut lines = list();
    let event = json!({"userId":1,"state":"online","roleGroup":{"type":"all"}});
    assert_eq!(apply(&mut lines, &event, false), PresenceChange::Applied);
    assert_eq!(
        shape(&lines)[..5],
        [
            "#online:7:Mod — 1",
            "2:idle",
            "#online:all:Online — 2",
            "1:online",
            "3:online"
        ]
    );
    let before = shape(&lines);
    assert_eq!(apply(&mut lines, &event, false), PresenceChange::Applied);
    assert_eq!(shape(&lines), before);
}

#[test]
fn a_returning_member_uses_the_highest_hoisted_role_and_can_create_a_new_header() {
    let mut lines = list();
    let Line::Member(m) = &mut lines[6] else { unreachable!() };
    m.role_ids = ["0", "100", "9", "11", "7"].map(str::to_owned).to_vec();
    let roles = HashMap::from([
        ("0".into(), json!({"position":0,"hoist":true})),
        ("100".into(), json!({"position":1,"hoist":false})),
        ("9".into(), json!({"position":2,"hoist":true,"name":"Team"})),
        ("11".into(), json!({"position":2,"hoist":true,"name":"Other"})),
        ("7".into(), json!({"position":3,"hoist":true,"name":"Mod"})),
    ]);
    let event = json!({"userId":4,"state":"online","customStatus":{"text":"","emoji":"🎨"}});
    assert_eq!(
        apply_with_roles(&mut lines, &event, false, Some(&roles)),
        PresenceChange::Applied
    );
    assert_eq!(
        shape(&lines)[..3],
        ["#online:9:Team — 1", "4:online", "#online:7:Mod — 2"]
    );
    assert!(matches!(&lines[1],Line::Member(m) if m.custom.is_none() && m.custom_emoji.as_deref()==Some("🎨")));
    let event = json!({"userId":4,"state":"online","roleGroup":{"type":"role","roleId":"7"}});
    assert_eq!(
        apply_with_roles(&mut lines, &event, false, Some(&roles)),
        PresenceChange::Applied
    );
    assert_eq!(
        shape(&lines)[..4],
        ["#online:7:Mod — 3", "1:online", "2:idle", "4:online"]
    );
}

#[test]
fn an_unknown_member_is_not_added() {
    let mut lines = list();
    assert_eq!(
        apply(&mut lines, &json!({"userId": "99", "state": "online"}), false),
        PresenceChange::Ignored
    );
    assert_eq!(
        apply(
            &mut lines,
            &json!({"userId": "99", "state": "online", "member": {"user_id": 99}}),
            false
        ),
        PresenceChange::Reload
    );
    assert_eq!(
        apply(&mut lines, &json!({"state": "online"}), false),
        PresenceChange::Ignored
    );
    assert_eq!(shape(&lines), shape(&list()));
}

fn summary(rows: &[Line]) -> Vec<(&str, usize, Vec<i64>)> {
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    for row in rows {
        match row {
            Line::Header(title, key) => {
                let count = title.rsplit_once(" — ").unwrap().1.parse::<usize>().unwrap();
                result.push((key.as_str(), count, Vec::new()));
            }
            Line::Member(member) => {
                assert!(seen.insert(member.user_id), "duplicate {}", member.user_id);
                let (group, _, ids) = result.last_mut().unwrap();
                assert_eq!(group.starts_with("offline:"), member.offline);
                assert_eq!(member.offline, !is_online(&member.status));
                ids.push(member.user_id);
            }
        }
    }
    assert!(result
        .iter()
        .all(|(_, total, ids)| !ids.is_empty() && ids.len() <= *total));
    result
}

#[test]
fn pages_finish_each_role_then_all_then_offline_over_four_cursors() {
    let mut pages = MemberPages::default();
    let mut rows = Vec::new();
    let mut previous = None;
    for (index, cursor) in [Some("after:1:100"), Some("after:3:79"), Some("after:4:150"), None]
        .into_iter()
        .enumerate()
    {
        let mut raw = gallery::page(index);
        if index == 1 {
            let duplicate = gallery::page(0)["presence_groups"][0]["roles"][0]["members"][49].clone();
            raw["presence_groups"][0]["roles"][0]["members"]
                .as_array_mut()
                .unwrap()
                .push(duplicate.clone());
            raw["presence_groups"][0]["roles"][1]["members"]
                .as_array_mut()
                .unwrap()
                .push(duplicate);
            raw["presence_groups"][0]["roles"][0]["count"] = json!(11);
            raw["presence_groups"][0]["roles"].as_array_mut().unwrap().reverse();
        }
        if index == 2 {
            raw["presence_groups"].as_array_mut().unwrap().reverse();
        }
        previous = next_cursor(&raw, previous.as_deref());
        assert_eq!(previous.as_deref(), cursor);
        pages.merge(&mut rows, &raw, &gallery::catalog(), cursor.is_some(), false);
        let stats = summary(&rows);
        assert!(stats.iter().all(|(_, _, ids)| ids.windows(2).all(|w| w[0] < w[1])));
        let actual: Vec<_> = stats
            .iter()
            .map(|(key, count, ids)| (*key, *count, ids.len()))
            .collect();
        let expected = match index {
            0 => vec![("online:11", 61, 50)],
            1 => vec![("online:11", 61, 61), ("online:12", 27, 27), ("online:all", 33, 12)],
            2 => vec![
                ("online:11", 61, 61),
                ("online:12", 27, 27),
                ("online:all", 33, 33),
                ("offline:flat", 43, 29),
            ],
            _ => vec![
                ("online:11", 61, 61),
                ("online:12", 27, 27),
                ("online:all", 33, 33),
                ("offline:flat", 43, 43),
            ],
        };
        assert_eq!(actual, expected);
    }
    assert_eq!(summary(&rows)[0].2, (2..=122).step_by(2).collect::<Vec<_>>());
    assert_eq!(group_for(&rows, 7).as_deref(), Some("offline:flat"));
    assert!(rows
        .iter()
        .any(|row| matches!(row, Line::Member(m) if m.user_id == 3 && m.status == "idle")));
    assert!(rows
        .iter()
        .any(|row| matches!(row, Line::Member(m) if m.user_id == 5 && m.status == "dnd")));
    assert!(rows
        .iter()
        .any(|row| matches!(row, Line::Member(m) if m.user_id == 122 && m.is_bot)));
    assert_eq!(next_cursor(&gallery::page(0), Some("after:1:100")), None);
    assert_eq!(
        next_cursor(&json!({"page_info":{"has_next":true,"next_cursor":" "}}), None),
        None
    );
}

#[test]
fn pages_buffer_lower_roles_and_offline_until_the_active_role_is_complete() {
    let mut pages = MemberPages::default();
    let mut rows = Vec::new();
    let mut first = gallery::compact();
    let delayed = first["presence_groups"][0]["roles"][2]["members"]
        .as_array_mut()
        .unwrap()
        .pop()
        .unwrap();
    pages.merge(&mut rows, &first, &gallery::catalog(), true, false);
    assert_eq!(summary(&rows), [("online:11", 2, vec![2])]);
    let roles = gallery::catalog().into_iter().collect();
    for (epoch, status) in [(101, "offline"), (102, "idle"), (103, "dnd")] {
        assert_eq!(
            pages.change(
                &mut rows,
                &json!({"userId":2,"state":status,"epoch":epoch}),
                false,
                Some(&roles),
                false
            ),
            PresenceChange::Applied
        );
        if status == "offline" {
            assert!(rows.is_empty());
            assert_eq!(group_for(&pages.deferred, 2).as_deref(), Some("offline:flat"));
        } else {
            assert_eq!(summary(&rows), [("online:11", 2, vec![2])]);
        }
    }
    let end = json!({
        "presence_groups":[{"status":"online", "roles":[
            {"role_id":"11", "role_position":1, "role_name":"Mod", "members":[delayed]}
        ]}],
        "page_info":{"online_count":6,"offline_count":2,"role_counts":{"11":2, "12":2, "all":2}}
    });
    pages.merge(&mut rows, &end, &gallery::catalog(), true, false);
    assert_eq!(
        summary(&rows),
        [
            ("online:11", 2, vec![2, 8]),
            ("online:12", 2, vec![3, 5]),
            ("online:all", 2, vec![57, 59]),
            ("offline:flat", 2, vec![7, 123])
        ]
    );
    assert!(pages.deferred.is_empty());
}

#[test]
fn pages_ignore_late_events_and_do_not_duplicate_a_live_move_on_the_next_page() {
    let mut pages = MemberPages::default();
    let mut rows = Vec::new();
    let roles = gallery::catalog().into_iter().collect();
    pages.merge(&mut rows, &gallery::page(0), &gallery::catalog(), true, false);
    assert_eq!(
        pages.change(
            &mut rows,
            &json!({"user_id":2,"state":"offline","epoch":110}),
            false,
            Some(&roles),
            false
        ),
        PresenceChange::Applied
    );
    assert_eq!(summary(&rows)[0].1, 60);
    assert_eq!(summary(&pages.deferred), [("offline:flat", 44, vec![2])]);
    for epoch in [105, 110] {
        assert_eq!(
            pages.change(
                &mut rows,
                &json!({"userId":2,"state":"online","epoch":epoch}),
                false,
                Some(&roles),
                false
            ),
            PresenceChange::Ignored
        );
    }
    let mut next = gallery::page(1);
    next["presence_groups"][0]["roles"][0]["members"]
        .as_array_mut()
        .unwrap()
        .push(gallery::page(0)["presence_groups"][0]["roles"][0]["members"][0].clone());
    pages.merge(&mut rows, &next, &gallery::catalog(), true, true);
    assert_eq!(summary(&rows)[0].1, 60);
    assert_eq!(summary(&rows)[0].2.len(), 60);
    assert!(group_for(&rows, 2).is_none());
    assert_eq!(pages.online_total, Some(120));
    assert_eq!(
        pages.change(
            &mut rows,
            &json!({"userId":2,"state":"online","epoch":111}),
            false,
            Some(&roles),
            false
        ),
        PresenceChange::Applied
    );
    assert_eq!(summary(&rows)[0].1, 61);
    assert_eq!(summary(&rows)[0].2.len(), 61);
    assert!(pages.deferred.is_empty());
}

#[test]
fn pages_role_events_preserve_presence_update_color_and_honor_explicit_hoist_removal() {
    let mut pages = MemberPages::default();
    let mut rows = Vec::new();
    let roles = gallery::catalog().into_iter().collect();
    pages.merge(&mut rows, &gallery::compact(), &gallery::catalog(), false, false);
    for _ in 0..2 {
        assert_eq!(
            pages.change(&mut rows, &gallery::promotion(), false, Some(&roles), true),
            PresenceChange::Applied
        );
        assert_eq!(summary(&rows)[0], ("online:11", 3, vec![2, 8, 3]));
        assert_eq!(summary(&rows)[1], ("online:12", 1, vec![5]));
        assert!(matches!(&rows[3], Line::Member(m) if m.status == "idle" && m.color == Some(0xe7a66b)));
    }
    let reset = json!({"user_id":"3","member":{"roles":["11"], "hoist_role_id":null}});
    assert_eq!(
        pages.change(&mut rows, &reset, false, Some(&roles), true),
        PresenceChange::Applied
    );
    assert_eq!(summary(&rows)[2], ("online:all", 3, vec![57, 59, 3]));
    let fresh = json!({"user_id":"3", "member":{"roles":["9"],"hoist_role_id":"9","hoist_role_name":"Yeni", "hoist_role_position":1}});
    assert_eq!(
        pages.change(&mut rows, &fresh, false, Some(&roles), true),
        PresenceChange::Applied
    );
    assert_eq!(summary(&rows)[0], ("online:9", 1, vec![3]));
    let snapshot = shape(&rows);
    assert_eq!(
        pages.change(&mut rows, &json!({"user_id":3,"member":{}}), false, Some(&roles), true),
        PresenceChange::Reload
    );
    assert_eq!(shape(&rows), snapshot);
}

#[test]
fn pages_cached_presence_only_moves_authorized_rows_newer_than_rest() {
    let mut pages = MemberPages::default();
    let mut rows = Vec::new();
    let roles = gallery::catalog().into_iter().collect();
    pages.merge(&mut rows, &gallery::compact(), &gallery::catalog(), false, false);
    let event = json!({"user_id":7,"member":{"roles":[{"role_id":"12"},"11"],"presence":{"status":"online"}}});
    assert_eq!(
        pages.change(&mut rows, &event, false, Some(&roles), true),
        PresenceChange::Applied
    );
    assert_eq!(group_for(&rows, 7).as_deref(), Some("offline:flat"));
    let live = HashMap::from([
        ("7".into(), json!({"epoch":102, "state":"dnd"})),
        ("123".into(), json!({"epoch":100, "state":"online"})),
        ("5".into(), json!({"epoch":99, "status":"offline"})),
        ("9000".into(), json!({"epoch":300, "state":"online"})),
    ]);
    pages.reconcile(&mut rows, &live, false, Some(&roles));
    assert_eq!(summary(&rows)[0], ("online:11", 3, vec![2, 7, 8]));
    assert_eq!(summary(&rows)[1], ("online:12", 2, vec![3, 5]));
    assert_eq!(summary(&rows)[3], ("offline:flat", 1, vec![123]));
    assert!(group_for(&rows, 9000).is_none());
    pages.remove(&mut rows, 7);
    assert_eq!(summary(&rows)[0], ("online:11", 2, vec![2, 8]));
    assert_eq!(pages.online_total, Some(6));
}

#[test]
fn lookup_batches_only_return_requested_members_above_the_current_cursor() {
    let mut pages = MemberPages::default();
    let mut rows = Vec::new();
    pages.merge(&mut rows, &gallery::page(0), &gallery::catalog(), true, false);
    pages.pending.extend(1..=51);
    assert_eq!(pages.take_lookup(), (1..=50).collect::<Vec<_>>());
    assert_eq!(pages.take_lookup(), [51]);
    pages.pending.insert(8);
    let mut response = gallery::compact();
    response["presence_groups"][0]["roles"][2]["members"]
        .as_array_mut()
        .unwrap()
        .push(json!({"user_id":200,"presence":{"status":"dnd"}}));
    pages.filter_lookup(&rows, &mut response, &HashSet::from([3, 5, 7, 8, 57, 200]), false);
    let groups = &response["presence_groups"];
    assert_eq!(groups.as_array().unwrap().len(), 1);
    let roles = groups[0]["roles"].as_array().unwrap();
    assert_eq!(roles.len(), 1);
    assert_eq!(roles[0]["role_id"], "11");
    assert_eq!(roles[0]["members"].as_array().unwrap().len(), 1);
    assert_eq!(roles[0]["members"][0]["user_id"], 200);
}

#[test]
fn hidden_members_need_new_channel_authorization_on_reconnect() {
    let mut pages = MemberPages::default();
    let mut rows = Vec::new();
    let mut raw = gallery::compact();
    raw["presence_groups"].as_array_mut().unwrap().truncate(1);
    pages.merge(&mut rows, &raw, &gallery::catalog(), false, false);
    assert_eq!(
        pages.change(
            &mut rows,
            &json!({"userId":2,"state":"invisible","epoch":110}),
            true,
            None,
            false
        ),
        PresenceChange::Applied
    );
    assert!(!pages.epochs.contains_key(&2));
    assert!(group_for(&rows, 2).is_none());
    let event = json!({"userId":2,"state":"online","epoch":111});
    assert_eq!(
        pages.change(&mut rows, &event, true, None, false),
        PresenceChange::Ignored
    );
    let mut response = gallery::compact();
    pages.filter_lookup(&rows, &mut response, &HashSet::from([2, 7]), true);
    pages.merge(&mut rows, &response, &gallery::catalog(), false, false);
    assert_eq!(summary(&rows)[0], ("online:11", 2, vec![2, 8]));
    assert!(group_for(&rows, 7).is_none());
}

#[test]
fn metadata_reorders_headers_and_refreshes_role_color_without_dropping_counts() {
    let mut pages = MemberPages::default();
    let mut rows = Vec::new();
    let mut roles: Roles = gallery::catalog().into_iter().collect();
    pages.merge(&mut rows, &gallery::compact(), &gallery::catalog(), false, false);
    let reorder = json!({"role_id":"","position":0,"changes":{"reordered":true,"updates":[
        {"role_id":"11","position":2},{"role_id":"12","position":1},{"role_id":"10","position":0}
    ]}});
    pages.role_metadata(&mut rows, &reorder, &mut roles);
    assert_eq!(
        summary(&rows),
        [
            ("online:12", 2, vec![3, 5]),
            ("online:11", 2, vec![2, 8]),
            ("online:all", 2, vec![57, 59]),
            ("offline:flat", 2, vec![7, 123])
        ]
    );
    roles.get_mut("12").unwrap()["color"] = json!(456);
    pages.role_metadata(
        &mut rows,
        &json!({"role_id":"12","changes":{"name":"Takım — I","color":456}}),
        &mut roles,
    );
    assert!(matches!(&rows[0], Line::Header(name,_) if name == "Takım — I — 2"));
    assert!(matches!(&rows[1], Line::Member(m) if m.color == Some(456)));
    assert_eq!(roles["12"]["position"], 1);
}
