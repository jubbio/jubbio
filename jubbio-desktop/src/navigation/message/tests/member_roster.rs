//! Channel membership is separate from the voice participant list.
use super::*;
use crate::{members_presence::gallery, server::Line};

const LIST: &str = "/api/v1/guilds/qa-guild/members/channel/qa-lobby";

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear();
    });
}

fn rows(home: &HomeView) -> &[Line] {
    let state = home.server.as_ref().unwrap();
    let Fetch::Ready(rows) = &state.members else {
        panic!("members not ready")
    };
    assert_eq!(state.members_list.item_count(), rows.len());
    rows
}

fn groups(home: &HomeView) -> Vec<(&str, usize, usize)> {
    let mut groups = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for row in rows(home) {
        match row {
            Line::Header(label, key) => {
                let count = label.rsplit_once(" — ").unwrap().1.parse::<usize>().unwrap();
                groups.push((key.as_str(), count, 0));
            }
            Line::Member(member) => {
                assert!(seen.insert(member.user_id), "duplicate user {}", member.user_id);
                groups.last_mut().unwrap().2 += 1;
                let lookup = home.visible_member("qa-guild", member.user_id).unwrap();
                assert_eq!(lookup.name, member.name);
            }
        }
    }
    groups
}

fn open(home: &mut HomeView, cx: &mut gpui::Context<HomeView>) {
    home.stores
        .guild_roles
        .insert("qa-guild".into(), gallery::catalog().into_iter().collect());
    let state = home.server.as_mut().unwrap();
    state.show_members = Some(true);
    state.members = Fetch::Loading;
    state.channel = Some("qa-lobby".into());
    let guild = state.guild;
    home.load_members(guild, "qa-lobby".into(), cx);
    cx.notify();
}

#[gpui::test]
fn channel_cursor_crosses_roles_once_and_finishes_online_before_offline(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| {
        if !path.starts_with(LIST) {
            return response(path);
        }
        let page = match path[LIST.len()..].replace("%3A", ":").replace("%3a", ":").as_str() {
            "" => 0,
            "?cursor=after:1:100" => 1,
            "?cursor=after:3:79" => 2,
            "?cursor=after:4:150" => 3,
            cursor => panic!("unexpected members cursor {cursor}"),
        };
        let mut raw = gallery::page(page);
        if page == 1 {
            // A channel update repeated the previous page's final user.
            let duplicate = gallery::page(0)["presence_groups"][0]["roles"][0]["members"][49].clone();
            raw["presence_groups"][0]["roles"][0]["members"]
                .as_array_mut()
                .unwrap()
                .insert(0, duplicate);
        }
        ("200 OK", raw)
    });
    let (view, cx) = fixture(cx, &server);
    view.update(cx, open);
    draw(cx);
    assert!(cx.debug_bounds("member-header-online:11").is_some());
    let list = view.update(cx, |home, _| {
        assert_eq!(groups(home), [("online:11", 61, 50)]);
        home.server.as_ref().unwrap().members_list.clone()
    });
    for (index, expected) in [
        (
            43,
            vec![("online:11", 61, 61), ("online:12", 27, 27), ("online:all", 33, 12)],
        ),
        (
            95,
            vec![
                ("online:11", 61, 61),
                ("online:12", 27, 27),
                ("online:all", 33, 33),
                ("offline:flat", 43, 29),
            ],
        ),
        (
            145,
            vec![
                ("online:11", 61, 61),
                ("online:12", 27, 27),
                ("online:all", 33, 33),
                ("offline:flat", 43, 43),
            ],
        ),
    ] {
        list.scroll_to(gpui::ListOffset {
            item_ix: index,
            offset_in_item: px(0.),
        });
        view.update(cx, |_, cx| cx.notify());
        draw(cx);
        draw(cx);
        view.update(cx, |home, _| assert_eq!(groups(home), expected));
    }
    view.update(cx, |home, _| {
        assert!(home.server.as_ref().unwrap().members_cursor.is_none());
        assert_eq!(home.visible_member("qa-guild", 3).unwrap().status, "idle");
        assert_eq!(home.visible_member("qa-guild", 5).unwrap().status, "dnd");
        assert!(home.visible_member("qa-guild", 7).unwrap().offline);
        assert!(home.visible_member("qa-guild", 122).unwrap().is_bot);
        assert!(home.visible_member("qa-guild", 164).is_some());
    });
    assert_eq!(
        server
            .requests
            .lock()
            .unwrap()
            .iter()
            .filter(|path| path.starts_with(LIST))
            .count(),
        4
    );
}

#[gpui::test]
fn gateway_role_and_presence_updates_keep_the_member_click_target(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |home, cx| home.bench_member_roster("roster-compact", cx));
    draw(cx);
    let old = cx.debug_bounds("member-server-3").unwrap();
    view.update(cx, |home, cx| {
        let mut other = gallery::promotion();
        other["guild_id"] = json!("qa-other");
        home.apply(vec![crate::gateway::parse_event("member_role_changed", other)], cx);
        assert_eq!(groups(home)[0], ("online:11", 2, 2));
        home.apply(
            vec![crate::gateway::parse_event("member_role_changed", gallery::promotion())],
            cx,
        );
        assert_eq!(
            groups(home),
            [
                ("online:11", 3, 3),
                ("online:12", 1, 1),
                ("online:all", 2, 2),
                ("offline:flat", 2, 2)
            ]
        );
        let member = home.visible_member("qa-guild", 3).unwrap();
        assert_eq!(member.status, "idle");
        assert_eq!(member.role_ids, ["12", "11"]);
        for (epoch, status) in [(101, "dnd"), (102, "offline"), (103, "online")] {
            home.apply(
                vec![crate::gateway::parse_event(
                    "presence_update",
                    json!({
                        "guild_id":"qa-guild","user_id":"3","epoch":epoch,"state":status
                    }),
                )],
                cx,
            );
            assert_eq!(home.visible_member("qa-guild", 3).unwrap().status, status);
            assert_eq!(groups(home).last().unwrap().1, if status == "offline" { 3 } else { 2 });
        }
    });
    draw(cx);
    let moved = cx.debug_bounds("member-server-3").unwrap();
    assert!(moved.top() < old.top());
    cx.simulate_mouse_move(moved.center(), None, Modifiers::none());
    cx.simulate_click(moved.center(), Modifiers::none());
    draw(cx);
    view.update(cx, |home, _| assert_eq!(home.user_popover.as_ref().unwrap().user_id, 3));
}

#[gpui::test]
fn member_loading_retry_empty_and_narrow_layout_follow_the_open_channel(cx: &mut TestAppContext) {
    let mut first = true;
    let server = MockServer::with_response(move |path| {
        if path != LIST {
            return response(path);
        }
        if std::mem::take(&mut first) {
            return ("403 Forbidden", json!({"message":"Access denied"}));
        }
        ("200 OK", json!({"presence_groups":[],"page_info":{"has_next":false}}))
    });
    let (view, cx) = fixture(cx, &server);
    view.update(cx, open);
    draw(cx);
    let retry = cx.debug_bounds("members-retry").expect("error retry button");
    cx.simulate_click(retry.center(), Modifiers::none());
    draw(cx);
    view.update(cx, |home, cx| {
        assert!(rows(home).is_empty());
        home.bench_member_roster("roster-overflow", cx);
        home.server.as_mut().unwrap().show_members = None;
        cx.notify();
    });
    cx.simulate_resize(size(px(960.), px(790.)));
    draw(cx);
    view.update(cx, |home, _| assert!(!home.server_members_visible()));
    let toggle = cx.debug_bounds("channel-members-button").expect("members toggle");
    cx.simulate_click(toggle.center(), Modifiers::none());
    draw(cx);
    view.update(cx, |home, _| assert!(home.server_members_visible()));
    let header = cx.debug_bounds("member-header-online:11").unwrap();
    let label = cx.debug_bounds("member-label-online:11").expect("role label");
    let count = cx.debug_bounds("member-count-online:11").expect("group count");
    let first = cx.debug_bounds("member-server-2").unwrap();
    assert!(label.size.width <= px(150.) && label.right() <= count.left());
    assert!(count.size.width > px(0.) && count.right() <= header.right());
    assert!(header.bottom() <= first.top() && first.right() <= px(960.));
    assert_eq!(first.size.height, px(44.));
}

#[gpui::test]
fn reconnects_use_one_filtered_channel_lookup_and_preserve_the_open_list(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| {
        if path == LIST {
            return ("200 OK", gallery::compact());
        }
        if path.starts_with(LIST) && path.contains("user_ids=") {
            let mut response = gallery::compact();
            let members = response["presence_groups"][0]["roles"][2]["members"]
                .as_array_mut()
                .unwrap();
            members.push(json!({"user_id":900,"username":"unsolicited","presence":{"status":"online"}}));
            return ("200 OK", response);
        }
        response(path)
    });
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |home, cx| {
        let guild = home.server.as_ref().unwrap().guild;
        home.data_mut().unwrap().guilds[guild].hide_offline = true;
        open(home, cx);
    });
    draw(cx);
    view.update(cx, |home, cx| {
        assert!(home.visible_member("qa-guild", 7).is_none());
        for (user, status, epoch) in [
            (2, "offline", 101),
            (2, "idle", 102),
            (2, "dnd", 103),
            (99, "online", 103),
        ] {
            home.apply(
                vec![crate::gateway::parse_event(
                    "presence_update",
                    json!({
                        "guild_id":"qa-guild","user_id":user,"epoch":epoch,"state":status
                    }),
                )],
                cx,
            );
            assert!(home.visible_member("qa-guild", 2).is_none());
        }
    });
    draw(cx);
    cx.executor().advance_clock(Duration::from_millis(210));
    draw(cx);
    view.update(cx, |home, _| {
        assert_eq!(home.visible_member("qa-guild", 2).unwrap().status, "dnd");
        for id in [7, 99, 900] {
            assert!(home.visible_member("qa-guild", id).is_none());
        }
        assert_eq!(
            groups(home),
            [("online:11", 2, 2), ("online:12", 2, 2), ("online:all", 2, 2)]
        );
    });
    let calls = server.requests.lock().unwrap();
    let requests = calls.iter().filter(|path| path.starts_with(LIST)).collect::<Vec<_>>();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[1].replace("%2C", ",").replace("%2c", ","),
        format!("{LIST}?user_ids=2,99")
    );
}
