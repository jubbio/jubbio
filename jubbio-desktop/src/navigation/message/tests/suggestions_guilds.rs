//! End-to-end GPUI actions. Only the existing loopback session is used.
//! The default window must paint before either navigation or an overlay.
use super::*;
use crate::chat::message_policy::{MANAGE_MESSAGES, READ_MESSAGE_HISTORY, VIEW_CHANNEL};
use std::sync::atomic::AtomicUsize;

const SID: &str = "4301";
const LOBBY: &str = "4310";
const AGE: &str = "4311";
const LOCKED: &str = "4312";
const VOICE: &str = "4313";

fn redraw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear();
    });
}
fn settle_ui(cx: &mut VisualTestContext) {
    redraw(cx);
    redraw(cx);
}
fn click(cx: &mut VisualTestContext, id: &'static str) {
    let bounds = cx.debug_bounds(id).unwrap_or_else(|| panic!("missing action: {id}"));
    let viewport = cx.update(|window, _| window.viewport_size());
    let center = bounds.center();
    assert!(
        bounds.size.width > px(0.) && bounds.size.height > px(0.)
            && center.x >= px(0.) && center.x < viewport.width
            && center.y >= px(0.) && center.y < viewport.height,
        "unreachable action {id}: {bounds:?} in {viewport:?}"
    );
    cx.simulate_click(bounds.center(), Modifiers::none());
    settle_ui(cx);
}
fn room_list() -> Value {
    // The successful navigation cases check the history request in addition
    // to opening the room. The guild itself grants visibility only.
    let readable = (VIEW_CHANNEL | READ_MESSAGE_HISTORY).to_string();
    json!([{"category_id":"0","channels":[
        {"id":LOBBY,"name":"Lobby","type":"text","effective_permissions":readable},
        {"id":AGE,"name":"Restricted","type":"text","is_nsfw":true,"effective_permissions":readable},
        {"id":LOCKED,"name":"Workshop","type":"text","effective_permissions":readable},
        {"id":VOICE,"name":"Listening","type":"voice","effective_permissions":"1049600"}
    ]}])
}
fn tools(admitted: bool) -> Value {
    json!({"owner":false,"roles":[],"assignable":{},"settings":{
        "join_assurance":1,"owner_installs_only":true,"widget_invite":"","emoji_copy_enabled":false
    },"slowmode_exempt":false,"rooms":[
        {"id":LOCKED,"name":"Workshop","type":"text","admitted":admitted,"admission_ms":if admitted{60000}else{0}},
        {"id":VOICE,"name":"Listening","type":"voice","admitted":false}
    ]})
}
fn base(path: &str) -> (&'static str, Value) {
    match path {
        "/api/v1/auth/me/channel-age" => ("200 OK", json!({"status":"adult"})),
        "/api/v1/guilds/4301/tools" => ("200 OK", tools(false)),
        "/api/v1/guilds/4301/channels" => ("200 OK", room_list()),
        "/api/v1/guild-event-reminders" => ("200 OK", json!({"events":[]})),
        "/api/v1/guilds/4301/rooms/4310/entry" | "/api/v1/guilds/4301/rooms/4311/entry" => {
            ("200 OK", json!({"protected":false,"admitted":true}))
        }
        "/api/v1/guilds/4301/rooms/4313/entry" => ("403 Forbidden", json!({"message":"access denied"})),
        _ => response(path),
    }
}
fn setup<'a>(
    cx: &'a mut TestAppContext,
    server: &MockServer,
    owner: bool,
) -> (Entity<HomeView>, &'a mut VisualTestContext) {
    let (view, cx) = fixture(cx, server);
    view.update(cx, |view, cx| {
        let idx = view.server.as_ref().unwrap().guild;
        let guild = &mut view.data_mut().unwrap().guilds[idx];
        guild.id = SID.into();
        guild.is_owner = Some(owner);
        guild.permissions = Some(if owner {
            (1_u64 << 41).to_string()
        } else {
            "1024".into()
        });
        let state = view.server.as_mut().unwrap();
        state.channel = Some(LOBBY.into());
        state.set_channels(Fetch::Ready(serde_json::from_value(room_list()).unwrap()));
        view.realtime.status = crate::gateway::ConnectionStatus::Connected;
        cx.notify();
    });
    settle_ui(cx);
    assert!(cx.debug_bounds("sidebar-channel-4310").is_some());
    (view, cx)
}
fn messages(server: &MockServer, id: &str) -> bool {
    let route = format!("/api/v1/guilds/{SID}/channels/{id}/messages");
    server
        .requests
        .lock()
        .unwrap()
        .iter()
        .any(|p| p.split('?').next() == Some(route.as_str()))
}

// The initial, permitted render may load /messages/pinned for the lobby.
// Watch every message subroute as well as history after access changes.
fn room_reads(server: &MockServer, id: &str) -> Vec<String> {
    let route = format!("/channels/{id}/messages");
    server.requests.lock().unwrap().iter().filter(|p| p.contains(&route)).cloned().collect()
}

fn allowed_lobby_reads(server: &MockServer) -> Vec<String> {
    let reads = room_reads(server, LOBBY);
    let pinned = format!("/api/v1/guilds/{SID}/channels/{LOBBY}/messages/pinned");
    assert!(reads.iter().all(|path| path == &pinned), "unexpected lobby reads: {reads:?}");
    reads
}

#[gpui::test]
fn role_preview_opens_server_with_isolated_history_and_restores_member(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| match path {
        "/api/v1/guilds/4301/roles/99/preview" => (
            "200 OK",
            json!({"groups":[
                {"id":"5","name":"Category","view":true,"channels":[
                    {"id":LOBBY,"type":"text","name":"Lobby","view":true,"send":true,"connect":false,"read_history":true,"permissions":"68608"},
                    {"id":AGE,"type":"text","name":"Age gate","view":true,"send":false,"connect":false,"read_history":true,"permissions":"66560","is_nsfw":true},
                    {"id":LOCKED,"type":"text","name":"Workshop","view":true,"send":false,"connect":false,"read_history":true,"permissions":"66560","locked":true},
                    {"id":VOICE,"type":"voice","name":"Voice","view":true,"send":false,"connect":false,"read_history":false,"permissions":"1024"},
                    {"id":"4314","type":"text","name":"No history","view":true,"send":false,"connect":false,"read_history":false,"permissions":"1024"},
                    {"id":"4315","type":"text","name":"Hidden","view":false,"send":false,"connect":false,"permissions":"0"}
                ]},
                {"id":"6","name":"Restricted","view":false,"channels":[
                    {"id":"4316","type":"text","name":"Direct grant","view":true,"send":true,"connect":false,"permissions":"68608"}
                ]}
            ]}),
        ),
        path if path.split('?').next() == Some("/api/v1/guilds/4301/channels/4310/messages") => (
            "200 OK",
            json!({"messages":[{"id":"88","channel_id":LOBBY,"guild_id":SID,"author_id":"7","content":"Visible","created_at":"2026-12-01T12:00:00Z"}]}),
        ),
        _ => base(path),
    });
    let (view, cx) = setup(cx, &server, true);
    view.update(cx, |view, cx| {
        view.open_server_settings(SID.into(), cx);
        view.select_server_tab("roles", cx);
        view.preview_guild_role("99".into(), "Readers".into(), cx);
    });
    settle_ui(cx);
    assert!(server.saw("/api/v1/guilds/4301/roles/99/preview"));
    assert!(cx.debug_bounds("role-preview-banner").is_some());
    assert!(cx.debug_bounds("guest-join").is_none());
    assert!(cx.debug_bounds("sidebar-category-5").is_some());
    assert!(cx.debug_bounds("sidebar-category-6").is_none());
    assert!(cx.debug_bounds("sidebar-channel-4315").is_none());
    assert!(cx.debug_bounds("sidebar-channel-4316").is_none());
    assert!(cx.debug_bounds("role-composer-roleView.readOnly").is_some());
    assert!(messages(&server, LOBBY));
    assert!(cx.debug_bounds("guest-message-88").is_some());
    view.update(cx, |view, _| {
        assert!(view.server_settings.is_none());
        assert_eq!(view.preview_role_name(), Some("Readers"));
        assert!(view.open_scope().is_none() && view.composer_is_restricted());
    });
    click(cx, "sidebar-channel-4314");
    assert!(cx.debug_bounds("role-notice-roleView.noHistory").is_some());
    assert!(cx.debug_bounds("role-composer-roleView.noSend").is_some());
    assert!(cx.debug_bounds("guest-message-88").is_none());
    assert!(room_reads(&server, "4314").is_empty());
    click(cx, "sidebar-channel-4311");
    click(cx, "sidebar-channel-4312");
    assert!(room_reads(&server, AGE).is_empty() && room_reads(&server, LOCKED).is_empty());
    click(cx, "sidebar-channel-4313");
    assert!(cx.debug_bounds("role-voice-roleView.noConnect").is_some());
    assert!(cx.debug_bounds("role-notice-roleView.noHistory").is_some());
    assert!(cx.debug_bounds("role-composer-roleView.noSend").is_some());
    assert!(!server.saw("/api/v1/guilds/4301/rooms/4313/entry"));
    assert!(room_reads(&server, VOICE).is_empty());
    click(cx, "role-preview-exit");
    assert!(cx.debug_bounds("role-preview-banner").is_none());
    view.update(cx, |view, _| {
        assert_eq!(view.open_scope(), Some((Some(SID.into()), LOBBY.into())));
        assert!(!view.is_role_preview());
    });
}

#[gpui::test]
fn event_attendance_uses_the_displayed_revision(cx: &mut TestAppContext) {
    let mut attending = false;
    let server = MockServer::with_response(move |path| match path {
        "/api/v1/guilds/4301/events" => (
            "200 OK",
            json!({"can_manage":false,"events":[{
                "id":"45","guild_id":SID,"guild_name":"Meetups","channel_id":LOBBY,"channel_name":"Lobby",
                "title":"Reading","description":"Evening","starts_at":"2040-06-11T10:00:00Z",
                "version":2,"attending":attending,"remind":attending,"participants":if attending{1}else{0}
            }]}),
        ),
        "/api/v1/guilds/4301/events/45/attendance?version=2" => {
            attending = true;
            ("200 OK", json!({"ok":true}))
        }
        _ => base(path),
    });
    let (_view, cx) = setup(cx, &server, false);
    click(cx, "guild-events-entry");
    assert!(cx.debug_bounds("event-remind-45").is_none());
    click(cx, "event-attend-45");
    assert!(server.saw("/api/v1/guilds/4301/events/45/attendance?version=2"));
    assert!(cx.debug_bounds("event-remind-45").is_some());
}

#[gpui::test]
fn minor_sees_only_back_without_admission_or_history(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| match path {
        "/api/v1/auth/me/channel-age" => ("200 OK", json!({"status":"minor"})),
        _ => base(path),
    });
    let (view, cx) = setup(cx, &server, false);
    click(cx, "sidebar-channel-4311");
    assert!(server.saw("/api/v1/auth/me/channel-age"));
    assert!(cx.debug_bounds("room-access-confirm").is_none());
    click(cx, "room-access-cancel");
    assert!(room_reads(&server, AGE).is_empty());
    assert!(!server.saw("/api/v1/guilds/4301/rooms/4311/entry"));
    view.update(cx, |view, _| {
        assert_eq!(view.open_scope(), Some((Some(SID.into()), LOBBY.into())))
    });
}

#[gpui::test]
fn age_cancel_and_confirm_gate_real_channel_navigation(cx: &mut TestAppContext) {
    let server = MockServer::with_response(base);
    let (view, cx) = setup(cx, &server, false);
    click(cx, "sidebar-channel-4311");
    assert!(room_reads(&server, AGE).is_empty());
    click(cx, "room-access-cancel");
    assert!(cx.debug_bounds("room-access-confirm").is_none());
    view.update(cx, |view, _| {
        assert_eq!(view.open_scope(), Some((Some(SID.into()), LOBBY.into())))
    });
    click(cx, "sidebar-channel-4311");
    click(cx, "room-access-confirm");
    assert!(server.saw("/api/v1/guilds/4301/rooms/4311/entry"));
    assert!(messages(&server, AGE));
    view.update(cx, |view, _| {
        assert_eq!(view.open_scope(), Some((Some(SID.into()), AGE.into())))
    });
}

#[gpui::test]
fn age_approval_does_not_grant_history_to_view_only_members(cx: &mut TestAppContext) {
    let server = MockServer::with_response(base);
    let (view, cx) = setup(cx, &server, false);
    view.update(cx, |view, cx| {
        let mut list = room_list();
        list[0]["channels"][1]["effective_permissions"] = json!(VIEW_CHANNEL.to_string());
        view.server.as_mut().unwrap().set_channels(Fetch::Ready(serde_json::from_value(list).unwrap()));
        cx.notify();
    });
    settle_ui(cx);
    click(cx, "sidebar-channel-4311");
    click(cx, "room-access-confirm");
    assert!(server.saw("/api/v1/guilds/4301/rooms/4311/entry"));
    view.update(cx, |view, cx| {
        assert_eq!(view.open_scope(), Some((Some(SID.into()), AGE.into())));
        assert!(!view.can_read_chat_history());
        assert!(view.room_preview_allowed(Some(SID), AGE));
        assert!(!view.room_history_preview_allowed(Some(SID), AGE));
        let row = crate::inbox::mention_item(json!({
            "guild_id":SID, "channel_id":AGE, "message_id":"900", "content":"Sample"
        }));
        assert!(view.inbox_message_preview(&row, cx).is_none());
    });
    settle_ui(cx);
    assert!(room_reads(&server, AGE).is_empty());
}

#[gpui::test]
fn denied_voice_does_not_open_chat_or_start_join(cx: &mut TestAppContext) {
    let server = MockServer::with_response(base);
    let (view, cx) = setup(cx, &server, false);
    click(cx, "sidebar-channel-4313");
    assert!(server.saw("/api/v1/guilds/4301/rooms/4313/entry"));
    assert!(room_reads(&server, VOICE).is_empty());
    view.update(cx, |view, _| {
        assert_eq!(view.open_scope(), Some((Some(SID.into()), LOBBY.into())));
        assert_eq!(view.voice.status, crate::voice::VoiceStatus::Idle);
        assert!(!view.voice.panel.chat_open);
    });
}

#[gpui::test]
fn room_settings_reject_short_secrets_and_require_removal_confirmation(cx: &mut TestAppContext) {
    let changes = Arc::new(std::sync::Mutex::new(Vec::new()));
    let posted = changes.clone();
    let server = MockServer::with_request(move |path, body| match path {
        "/api/v1/guilds/4301/rooms/4312/entry" if body.is_null() => {
            ("200 OK", json!({"protected":true, "admitted":true, "admissions":3}))
        }
        "/api/v1/guilds/4301/rooms/4312/entry" => {
            let removed = body["remove"] == true;
            posted.lock().unwrap().push(body);
            ("200 OK", json!({"protected":!removed}))
        }
        _ => base(path),
    });
    let (view, cx) = setup(cx, &server, true);
    cx.simulate_resize(gpui::size(px(1360.), px(1900.)));
    view.update(cx, |view, cx| {
        view.open_channel_settings(SID.into(), LOCKED.into(), "Workshop".into(), "text".into(), cx);
    });
    settle_ui(cx);
    view.update(cx, |view, cx| {
        let state = view.channel_settings.as_mut().unwrap();
        state.general.loaded = true;
        state.general.channel_type = "text".into();
        cx.notify();
    });
    settle_ui(cx);
    click(cx, "edit-room-password");
    click(cx, "room-access-password");
    cx.simulate_input("abc");
    settle_ui(cx);
    click(cx, "room-save-password");
    assert!(changes.lock().unwrap().is_empty());
    click(cx, "room-remove-password");
    assert!(cx.debug_bounds("room-access-password").is_none());
    click(cx, "room-access-cancel");
    assert!(cx.debug_bounds("room-access-password").is_some());
    assert!(changes.lock().unwrap().is_empty());
    // Returning from removal confirmation should focus a fresh masked input.
    cx.simulate_input("room-test-123");
    settle_ui(cx);
    click(cx, "room-save-password");
    assert_eq!(*changes.lock().unwrap(), vec![json!({"password":"room-test-123"})]);
    click(cx, "edit-room-password");
    click(cx, "room-remove-password");
    assert_eq!(changes.lock().unwrap().len(), 1);
    click(cx, "room-save-password");
    assert_eq!(changes.lock().unwrap()[1], json!({"remove":true}));
    assert!(cx.debug_bounds("room-save-password").is_none());
}

#[gpui::test]
fn password_sidebar_entry_is_visible_before_admission_without_history(cx: &mut TestAppContext) {
    let server = MockServer::with_response(move |path| match path {
        "/api/v1/guilds/4301/rooms/4312/entry" => ("200 OK", json!({"protected":true,"admitted":false})),
        _ => base(path),
    });
    let (view, cx) = setup(cx, &server, false);
    let regular = cx.debug_bounds("sidebar-key-4312").expect("protected channel");
    assert!(cx.debug_bounds("sidebar-key-4310").is_none());
    view.update(cx, |view, cx| {
        let mut channels = room_list();
        channels[0]["channels"].as_array_mut().unwrap().retain(|row| row["id"] != LOCKED);
        view.server.as_mut().unwrap().set_channels(Fetch::Ready(serde_json::from_value(channels).unwrap()));
        cx.notify();
    });
    settle_ui(cx);
    let entry = cx.debug_bounds("sidebar-key-4312").expect("password entry from /tools");
    assert_eq!(regular.size.width, px(16.));
    assert_eq!(regular.size, entry.size);
    assert_eq!(regular.right(), entry.right());
    click(cx, "sidebar-channel-4312");
    assert!(cx.debug_bounds("room-access-password").is_some());
    click(cx, "room-access-password");
    cx.simulate_input(&"ğ".repeat(37));
    settle_ui(cx);
    click(cx, "room-access-confirm");
    assert!(cx.debug_bounds("room-access-password").is_some());
    assert_eq!(server.requests.lock().unwrap().iter()
        .filter(|p| p.ends_with("/rooms/4312/entry")).count(), 1);
    click(cx, "room-access-cancel");
    assert!(room_reads(&server, LOCKED).is_empty());
    view.update(cx, |view, _| assert_eq!(view.open_scope(), Some((Some(SID.into()), LOBBY.into()))));
}

#[gpui::test]
fn password_takes_effect_only_after_server_recheck_and_revocation(cx: &mut TestAppContext) {
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let server = MockServer::with_response(move |path| match path {
        "/api/v1/guilds/4301/tools" => ("200 OK", tools(counter.load(Ordering::SeqCst) == 3)),
        "/api/v1/guilds/4301/rooms/4312/entry" => match counter.fetch_add(1, Ordering::SeqCst) {
            0 => ("200 OK", json!({"protected":true,"admitted":false})),
            1 => ("200 OK", json!({"admitted":true})),
            2 => ("200 OK", json!({"protected":true,"admitted":true})),
            _ => ("403 Forbidden", json!({"message":"revoked"})),
        },
        _ => base(path),
    });
    let (view, cx) = setup(cx, &server, false);
    click(cx, "sidebar-channel-4312");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(room_reads(&server, LOCKED).is_empty());
    assert!(cx.debug_bounds("room-access-password").is_some());
    cx.simulate_input("test-only-123");
    click(cx, "room-access-confirm");
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    assert!(messages(&server, LOCKED));
    view.update(cx, |view, cx| {
        assert_eq!(view.open_scope(), Some((Some(SID.into()), LOCKED.into())));
        view.guild_admin_changed("guild_tools_changed", &json!({"guild_id":SID}), cx);
        assert!(view.open_scope().is_none());
    });
    settle_ui(cx);
    assert!(calls.load(Ordering::SeqCst) > 3);
    view.update(cx, |view, _| {
        assert!(view.open_scope().is_none());
        assert!(view.open_rows().is_none());
    });
}

#[gpui::test]
fn age_flag_on_an_open_room_immediately_hides_cached_history(cx: &mut TestAppContext) {
    let server = MockServer::with_response(base);
    let (view, cx) = setup(cx, &server, false);
    let before = allowed_lobby_reads(&server);
    view.update(cx, |view, cx| {
        view.guild_admin_changed(
            "channel_updated",
            &json!({
                "guild_id":SID,"channel_id":LOBBY,"changes":{"is_nsfw":true}
            }),
            cx,
        );
        assert!(view.open_scope().is_none());
        assert!(view.open_rows().is_none());
    });
    settle_ui(cx);
    click(cx, "sidebar-channel-4310");
    assert!(cx.debug_bounds("room-access-confirm").is_some());
    assert!(!messages(&server, LOBBY));
    assert_eq!(room_reads(&server, LOBBY), before);
}

#[gpui::test]
fn reconnect_denial_drops_the_previously_open_scope(cx: &mut TestAppContext) {
    let server = MockServer::with_response(base);
    let (view, cx) = setup(cx, &server, false);
    view.update(cx, |view, cx| {
        // A new READY snapshot reopens the previously selected room.
        view.server.as_mut().unwrap().channel = Some(VOICE.into());
        view.open_channel(VOICE.into(), cx);
    });
    settle_ui(cx);
    assert!(server.saw("/api/v1/guilds/4301/rooms/4313/entry"));
    assert!(room_reads(&server, VOICE).is_empty());
    view.update(cx, |view, _| assert!(view.open_scope().is_none()));
}

#[gpui::test]
fn categorized_ready_room_uses_the_same_password_gate_as_rest(cx: &mut TestAppContext) {
    let server = MockServer::with_response(base);
    let (view, cx) = setup(cx, &server, false);
    view.update(cx, |view, cx| {
        let payload = json!({
            "categories":[{"id":"81","name":"Rooms"}],
            "channels":[{"id":VOICE,"name":"Listening","type":2,"parent_id":"81","effective_permissions":"1049600"}]
        });
        let groups = crate::wire::channels_with_permissions(&payload, "11", (0, false)).unwrap();
        let room = &groups[0].channels[0];
        assert_eq!(room.category_id.as_deref(), Some("81"));
        assert!(room.parent_id.is_none());
        view.server.as_mut().unwrap().set_channels(Fetch::Ready(groups));
        cx.notify();
    });
    settle_ui(cx);
    click(cx, "sidebar-channel-4313");
    assert!(server.saw("/api/v1/guilds/4301/rooms/4313/entry"));
    assert!(room_reads(&server, VOICE).is_empty());
    view.update(cx, |view, _| {
        assert_eq!(view.voice.status, crate::voice::VoiceStatus::Idle)
    });
}

fn ready_with_rooms(channels: Value) -> crate::gateway::GatewayEvent {
    crate::gateway::GatewayEvent::SnapshotReady {
        core: json!({"guilds":[{"id":SID,"name":"Readers","permissions":"1024","channels":channels}]}),
        parts: Default::default(),
    }
}

#[gpui::test]
fn ready_replaces_stale_rooms_before_resubscription_and_next_click(cx: &mut TestAppContext) {
    let server = MockServer::with_response(base);
    let (view, cx) = setup(cx, &server, false);
    let before = allowed_lobby_reads(&server);
    view.update(cx, |view, cx| {
        view.gallery = Some(crate::gallery::Gallery::new(
            std::rc::Rc::new(vec![Default::default()]), 0,
        ));
        let mut channels = room_list()[0]["channels"].clone();
        channels[0]["is_nsfw"] = json!(true);
        channels[1]["is_nsfw"] = json!(false);
        view.apply(vec![ready_with_rooms(channels)], cx);
        assert!(view.open_scope().is_none());
        assert!(view.open_rows().is_none());
        assert!(view.gallery.is_none());
        assert!(view.current_room(SID, LOBBY).unwrap().is_nsfw);
        assert!(!view.current_room(SID, AGE).unwrap().is_nsfw);
    });
    settle_ui(cx);
    click(cx, "sidebar-channel-4310");
    assert!(cx.debug_bounds("room-access-confirm").is_some());
    assert!(!messages(&server, LOBBY));
    assert_eq!(room_reads(&server, LOBBY), before);
    assert!(!server.saw("/api/v1/guilds/4301/rooms/4310/entry"));
    click(cx, "room-access-cancel");
    click(cx, "sidebar-channel-4311");
    assert!(messages(&server, AGE));
}

#[gpui::test]
fn ready_checks_forum_parent_and_removes_inaccessible_app(cx: &mut TestAppContext) {
    let server = MockServer::with_response(base);
    let (view, cx) = setup(cx, &server, false);
    view.update(cx, |view, cx| {
        let channels = json!([
            {"id":"4510","name":"Posts","type":"forum","effective_permissions":"1024"},
            {"id":"4511","name":"Activity","type":"app","effective_permissions":"1024"}
        ]);
        view.server.as_mut().unwrap().set_channels(Fetch::Ready(
            serde_json::from_value(json!([{"category_id":"0","channels":channels}])).unwrap(),
        ));
        view.open_forum_channel("4510".into(), cx);
        let state = view.server.as_mut().unwrap();
        assert_eq!(state.forum.as_ref().unwrap().channel, "4510");
        state.channel = Some("4512".into()); // the selected post's thread
        let mut restricted = channels.clone();
        restricted[0]["is_nsfw"] = json!(true);
        view.apply(vec![ready_with_rooms(restricted)], cx);
        assert!(view.server.as_ref().unwrap().forum.is_none());
        assert!(view.open_scope().is_none());
        view.server.as_mut().unwrap().channel = Some("4511".into());
        assert!(view.open_app_scope().is_some());
        view.apply(vec![ready_with_rooms(json!([]))], cx);
        assert!(view.open_app_scope().is_none());
        assert!(view.open_scope().is_none());
    });
    settle_ui(cx);
    assert!(room_reads(&server, "4512").is_empty());
    assert!(room_reads(&server, "4511").is_empty());
}

#[gpui::test]
fn previews_do_not_fetch_restricted_messages_or_stream_thumbnails(cx: &mut TestAppContext) {
    let server = MockServer::with_response(base);
    let (view, cx) = setup(cx, &server, false);
    view.update(cx, |view, cx| {
        assert!(view.room_preview_allowed(None, "42"));
        for id in [LOBBY, AGE, LOCKED] {
            let row = crate::inbox::mention_item(json!({
                "guild_id":SID,"channel_id":id,"message_id":"900","content":"Sample"
            }));
            assert_eq!(view.inbox_message_preview(&row, cx).is_some(), id == LOBBY);
        }
        view.sidebar_preview_hover(SID, VOICE, "101", true, cx);
        assert!(view.voice.sidebar_preview_active.is_none());
        assert!(view.sidebar_preview_card(SID, VOICE, "101", "Guest", cx).is_empty());
    });
    settle_ui(cx);
    assert!(!room_reads(&server, LOBBY).iter().any(|path| path.contains("around=900")));
    assert!(room_reads(&server, AGE).is_empty());
    assert!(room_reads(&server, LOCKED).is_empty());
    assert!(!server.requests.lock().unwrap().iter().any(|p| p.contains("stream-preview")));
}

#[gpui::test]
fn ready_drops_other_guild_voice_when_room_is_now_restricted(cx: &mut TestAppContext) {
    let server = MockServer::with_response(base);
    let (view, cx) = setup(cx, &server, false);
    view.update(cx, |view, cx| {
        view.voice.guild_id = Some("4401".into());
        view.voice.channel_id = Some("4411".into());
        view.voice.status = crate::voice::VoiceStatus::Joining;
        let core = json!({"guilds":[
            {"id":"4401","name":"Voice","permissions":"1049600","channels":[
                {"id":"4411","name":"Audio","type":2,"is_nsfw":true,"effective_permissions":"1049600"}
            ]},
            {"id":SID,"name":"Readers","permissions":"1024","channels":room_list()[0]["channels"]}
        ]});
        view.apply(vec![crate::gateway::GatewayEvent::SnapshotReady { core, parts: Default::default() }], cx);
        assert_eq!(view.voice.status, crate::voice::VoiceStatus::Idle);
        assert_eq!(view.channel_sidebar_guild().as_deref(), Some(SID));
    });
    settle_ui(cx);
    assert!(room_reads(&server, "4411").is_empty());
}

#[gpui::test]
fn an_old_unlock_list_cannot_undo_a_newer_age_event(cx: &mut TestAppContext) {
    let mut reads = 0;
    let server = MockServer::with_response(move |path| match path {
        "/api/v1/guilds/4301/tools" => ("200 OK", tools(true)),
        "/api/v1/guilds/4301/rooms/4312/entry" => ("200 OK", json!({"protected":true,"admitted":true})),
        "/api/v1/guilds/4301/channels" => {
            reads += 1;
            let mut list = room_list();
            list[0]["channels"][1]["is_nsfw"] = json!(reads > 1);
            ("200 OK", list)
        }
        _ => base(path),
    });
    let (view, cx) = setup(cx, &server, false);
    view.update(cx, |view, cx| {
        let mut list = room_list();
        list[0]["channels"][1]["is_nsfw"] = json!(false);
        let list: Vec<ChannelCategory> = serde_json::from_value(list).unwrap();
        view.channel_sync.finish(SID, Some(list.clone()), std::time::Instant::now());
        view.server.as_mut().unwrap().set_channels(Fetch::Ready(list));
        view.open_channel(LOCKED.into(), cx);
        // No callback can run in the middle of this update.
        view.channel_event("channel_updated", &json!({
            "guild_id":SID,"channel_id":AGE,"changes":{"is_nsfw":true}
        }), cx);
        assert!(view.current_room(SID, AGE).unwrap().is_nsfw);
    });
    settle_ui(cx);
    let path = "/api/v1/guilds/4301/rooms/4312/entry";
    assert_eq!(server.requests.lock().unwrap().iter().filter(|p| p.as_str() == path).count(), 2);
    view.update(cx, |view, _| {
        assert_eq!(view.open_scope(), Some((Some(SID.into()), LOCKED.into())));
        assert!(view.current_room(SID, AGE).unwrap().is_nsfw);
        assert!(!view.room_preview_allowed(Some(SID), AGE));
    });
    assert!(room_reads(&server, AGE).is_empty());
}

fn history_page() -> Value {
    let hit = |id: &str, channel: &str| json!({"message": {
        "id":id, "channel_id":channel, "guild_id":SID, "content":"Test", "type":"default",
        "created_at":"2026-11-29T12:00:00Z", "author":{"id":42,"username":"tester"}
    }});
    let mut forwarded = hit("903", LOBBY);
    forwarded["message"]["forwarded_from"] = json!({"guild_id":SID,"channel_id":AGE,"message_id":"901"});
    json!({"total_count":4,"messages":[hit("900", LOBBY),hit("901", AGE),hit("902", LOCKED),forwarded]})
}

fn history_grants(view: &mut HomeView, guild: u64, room: u64) {
    view.stores.permissions.insert(SID.into(), json!({"bits":guild.to_string()}));
    let mut list = room_list();
    for ch in list[0]["channels"].as_array_mut().unwrap() {
        ch["effective_permissions"] = json!(room.to_string());
    }
    view.server.as_mut().unwrap().set_channels(Fetch::Ready(serde_json::from_value(list).unwrap()));
}

#[gpui::test]
fn member_history_rechecks_channel_management_before_jump_and_gallery(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| {
        if path.starts_with("/api/v1/guilds/4301/search?") && path.contains("moderation_history=true") {
            return ("200 OK", history_page());
        }
        base(path)
    });
    let (view, cx) = setup(cx, &server, false);
    let before = allowed_lobby_reads(&server);
    let read = VIEW_CHANNEL | READ_MESSAGE_HISTORY;
    let manage = read | MANAGE_MESSAGES;
    view.update(cx, |view, cx| {
        history_grants(view, manage, manage);
        view.open_guild_member_moderation(SID.into(), 42, cx);
    });
    settle_ui(cx);
    cx.update(|window, cx| view.update(cx, |view, cx| {
        let visible = view.moderation_gallery_scope().unwrap().1;
        assert_eq!(visible, vec!["900".to_owned()]);
        for (channel, id) in [(AGE, "901"), (LOCKED, "902"), (LOBBY, "903")] {
            view.mod_jump_to(channel.into(), id.into(), cx);
            assert!(view.message_ui.moderation.is_some());
        }
        view.open_gallery(std::rc::Rc::new(vec![Default::default()]), 0, window, cx);
        assert!(view.gallery.is_some());
        for (guild, channel) in [
            (manage, read),
            (manage, VIEW_CHANNEL | MANAGE_MESSAGES),
            (manage, READ_MESSAGE_HISTORY | MANAGE_MESSAGES),
            (read, manage),
        ] {
            history_grants(view, guild, channel);
            assert!(view.moderation_gallery_scope().unwrap().1.is_empty());
            view.mod_jump_to(LOBBY.into(), "900".into(), cx);
            assert!(view.message_ui.moderation.is_some());
        }
        assert!(view.gallery_layer(window, cx).is_none());
        assert!(view.gallery.is_none());
    }));
    settle_ui(cx);
    for id in [AGE, LOCKED] {
        assert!(room_reads(&server, id).is_empty());
    }
    assert!(!messages(&server, LOBBY));
    assert_eq!(room_reads(&server, LOBBY), before);
}

#[gpui::test]
fn cached_search_hides_removed_room_and_refuses_stale_activation(cx: &mut TestAppContext) {
    let server = MockServer::with_response(base);
    let (view, cx) = setup(cx, &server, false);
    let before = allowed_lobby_reads(&server);
    view.update(cx, |view, cx| {
        let search = &mut view.message_search;
        search.scope = Some((Some(SID.into()), LOBBY.into()));
        search.search_open = true;
        let page = crate::chat::search::SearchResults::from_page(serde_json::from_value(history_page()).unwrap());
        search.search_list.reset(page.list_count());
        search.search = Some(Fetch::Ready(page));
        cx.notify();
    });
    settle_ui(cx);
    assert!(cx.debug_bounds("search-result-900").is_some());
    for id in ["search-result-901", "search-result-902", "search-result-903"] {
        assert!(cx.debug_bounds(id).is_none());
    }
    cx.update(|window, cx| view.update(cx, |view, cx| {
        for grant in [VIEW_CHANNEL, READ_MESSAGE_HISTORY] {
            history_grants(view, VIEW_CHANNEL, grant);
            view.open_search_result(LOBBY, "900", window, cx);
            assert!(view.search_visible());
        }
        view.message_search.active_result = Some(0);
        view.search_keyboard("enter", window, cx);
        assert!(view.search_visible());
        cx.notify();
    }));
    settle_ui(cx);
    assert!(cx.debug_bounds("search-result-900").is_none());
    assert!(!messages(&server, LOBBY));
    assert_eq!(room_reads(&server, LOBBY), before);
}

#[gpui::test]
fn inbox_previews_wait_for_updated_access_without_hiding_other_guilds(cx: &mut TestAppContext) {
    const OTHER: &str = "4601";
    const ROOM: &str = "4610";
    let server = MockServer::with_response(base);
    let (view, cx) = setup(cx, &server, false);
    let list = || vec![ChannelCategory {
        channels: vec![Channel {
            id: ROOM.into(),
            name: "Inbox".into(),
            channel_type: "text".into(),
            effective_permissions: Some(VIEW_CHANNEL | READ_MESSAGE_HISTORY),
            ..Default::default()
        }],
        ..Default::default()
    }];
    let item = |id: &str| crate::inbox::mention_item(json!({
        "guild_id":OTHER,"channel_id":ROOM,"message_id":id,"content":"Sample"
    }));
    view.update(cx, |view, cx| {
        view.data_mut().unwrap().guilds.push(crate::app_api::GuildSummary {
            id: OTHER.into(), name: "Other".into(), permissions: Some("1024".into()), ..Default::default()
        });
        view.channel_sync.finish(OTHER, Some(list()), std::time::Instant::now());
        assert_eq!(view.channel_sidebar_guild().as_deref(), Some(SID));
        assert!(view.protected_rooms(OTHER).is_none());
        assert!(view.room_history_preview_allowed(Some(OTHER), ROOM));
        assert!(view.inbox_message_preview(&item("900"), cx).is_some());
    });
    settle_ui(cx);
    let permitted = room_reads(&server, ROOM);
    assert!(!permitted.iter().any(|p| p.contains("around=900")));
    view.update(cx, |view, cx| {
        assert!(view.channel_sync.begin(OTHER));
        assert!(!view.room_history_preview_allowed(Some(OTHER), ROOM));
        assert!(view.inbox_message_preview(&item("901"), cx).is_none());
        view.channel_sync.finish(OTHER, Some(list()), std::time::Instant::now());
        assert!(view.room_history_preview_allowed(Some(OTHER), ROOM));
        let me = view.data().unwrap().me.id;
        assert!(view.guild_permission_event("member_role_changed", &json!({"guild_id":OTHER,"user_id":me}), cx));
        assert!(view.history_permissions_pending(OTHER));
        assert!(!view.room_history_preview_allowed(Some(OTHER), ROOM));
        assert!(view.inbox_message_preview(&item("902"), cx).is_none());
        assert!(view.room_history_preview_allowed(Some(SID), LOBBY));
        assert!(view.guild_permission_event("permissions_updated", &json!({"guild_id":OTHER,"permissions":"1024"}), cx));
        assert!(!view.history_permissions_pending(OTHER));
        assert!(!view.room_history_preview_allowed(Some(OTHER), ROOM));
        view.channel_sync.finish(OTHER, Some(list()), std::time::Instant::now());
        assert!(view.room_history_preview_allowed(Some(OTHER), ROOM));
        view.channel_event("channel_updated", &json!({
            "guild_id":OTHER,"channel_id":ROOM,"changes":{"name":"Renamed"}
        }), cx);
        assert!(view.room_history_preview_allowed(Some(OTHER), ROOM));
        view.channel_event("permission_deleted", &json!({"guild_id":OTHER,"channel_id":ROOM}), cx);
        assert!(!view.room_history_preview_allowed(Some(OTHER), ROOM));
        assert!(view.channel_sync.begin(OTHER));
        view.channel_sync.finish(OTHER, None, std::time::Instant::now());
        assert!(!view.room_history_preview_allowed(Some(OTHER), ROOM));
        assert!(view.inbox_message_preview(&item("905"), cx).is_none());
        view.channel_sync.finish(OTHER, Some(list()), std::time::Instant::now());
        assert!(view.room_history_preview_allowed(Some(OTHER), ROOM));
        // A pass from a previously selected guild is not a permanent pass.
        view.remember_preview_locks(OTHER.into(), Some([ROOM.to_owned()].into_iter().collect()));
        assert!(!view.room_history_preview_allowed(Some(OTHER), ROOM));
        view.remember_preview_locks(OTHER.into(), Some(["4611".to_owned()].into_iter().collect()));
        assert!(view.room_history_preview_allowed(Some(OTHER), ROOM));
        view.guild_admin_changed("guild_tools_changed", &json!({"guild_id":OTHER}), cx);
        assert!(!view.room_history_preview_allowed(Some(OTHER), ROOM));
        assert!(view.inbox_message_preview(&item("904"), cx).is_none());
        assert!(view.room_history_preview_allowed(Some(SID), LOBBY));
        view.remember_preview_locks(OTHER.into(), Some(Default::default()));
        assert!(view.room_history_preview_allowed(Some(OTHER), ROOM));
        // A cached channel alone must not restore a previous membership.
        view.data_mut().unwrap().guilds.retain(|g| g.id != OTHER);
        assert!(!view.room_history_preview_allowed(Some(OTHER), ROOM));
        assert!(view.inbox_message_preview(&item("903"), cx).is_none());
        // The synthetic account's first DM is 100. Omitted guild
        // metadata must never turn a restricted guild room into a DM.
        assert!(view.room_history_preview_allowed(None, "100"));
        assert!(!view.room_history_preview_allowed(None, AGE));
    });
    settle_ui(cx);
    assert_eq!(room_reads(&server, ROOM), permitted);
}

#[gpui::test]
fn inbox_forward_checks_the_summary_and_batched_source(cx: &mut TestAppContext) {
    let server = MockServer::with_response(base);
    let (view, cx) = setup(cx, &server, false);
    let before = allowed_lobby_reads(&server);
    view.update(cx, |view, cx| {
        let mut item = crate::inbox::mention_item(json!({
            "guild_id":SID,"channel_id":LOBBY,"message_id":"906","content":"Forward"
        }));
        let mut loaded = crate::app_api::Message {
            id: "906".into(), channel_id: LOBBY.into(), guild_id: SID.into(), ..Default::default()
        };
        assert!(view.inbox_history_allowed(&item, Some(&loaded)));
        for source in [AGE, LOCKED] {
            let forward = json!({"guild_id":SID,"channel_id":source,"message_id":"998"});
            loaded.forwarded_from = Some(forward.clone());
            assert!(!view.inbox_history_allowed(&item, Some(&loaded)));
            item.raw["forwarded_from"] = forward;
            assert!(!view.inbox_history_allowed(&item, None));
            assert!(view.inbox_message_preview(&item, cx).is_none());
            item.raw["forwarded_from"] = Value::Null;
        }
        loaded.forwarded_from = None;
        loaded.channel_id = AGE.into();
        assert!(!view.inbox_history_allowed(&item, Some(&loaded)));
    });
    settle_ui(cx);
    assert_eq!(room_reads(&server, LOBBY), before);
}

/// The row of somebody who streams both plays their picture and starts the preview: one listener, not two.
#[gpui::test]
fn a_streaming_member_row_draws_and_starts_its_preview_on_hover(cx: &mut TestAppContext) {
    // The room is open here; the shared fixture keeps it behind an entry check.
    let server = MockServer::with_response(|path| {
        let (status, mut body) = base(path);
        if path == "/api/v1/guilds/4301/tools" {
            body["rooms"] = json!([]);
        }
        (status, body)
    });
    let (view, cx) = setup(cx, &server, true);
    view.update(cx, |view, cx| {
        view.stores.voice_states.insert(SID.into(), std::collections::HashMap::from([(
            "101".to_owned(),
            json!({"user_id":"101","channel_id":VOICE,"display_name":"Guest","is_streaming":true}),
        )]));
        cx.notify();
    });
    settle_ui(cx);
    let row = cx.debug_bounds("voice-participant-101").expect("streaming member");
    cx.simulate_mouse_move(row.center(), None, Modifiers::none());
    redraw(cx);
    view.update(cx, |view, _| assert!(view.voice.sidebar_preview_active.is_some()));
    assert!(crate::ui::gif::hovered("voice-participant-101"));
}
