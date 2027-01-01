//! Local GPUI coverage for member navigation, sharing and discovery.
use super::*;
use gpui::MouseButton;

const GUILD: &str = "78012014";
const EMOJI: &str = "123456789012345678";
const SOURCE: &str = "/api/v1/guilds/78012014";
const TRANSFER: &str = "/api/v1/guilds/982/tools/emoji";

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear();
        });
    }
}

fn press(cx: &mut VisualTestContext, selector: &'static str, button: MouseButton) {
    let rect = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"));
    let at = rect.center();
    let viewport = cx.update(|window, _| window.viewport_size());
    assert!(
        rect.size.width > px(0.)
            && rect.size.height > px(0.)
            && at.x > px(0.)
            && at.x < viewport.width
            && at.y > px(0.)
            && at.y < viewport.height,
        "unreachable {selector} at {rect:?}"
    );
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_mouse_down(at, button, Modifiers::none());
    cx.simulate_mouse_up(at, button, Modifiers::none());
    settle(cx);
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    press(cx, selector, MouseButton::Left);
}

fn clipboard(cx: &mut VisualTestContext) -> String {
    cx.update(|_, app| app.read_from_clipboard().and_then(|item| item.text()))
        .expect("GPUI test clipboard")
}

fn emoji() -> Value {
    json!({"id":EMOJI, "name":"hi", "available":true,
           "image_url": crate::chat::emoji::guild_emoji_url(EMOJI, false)})
}

fn channels() -> Value {
    json!([{"category_id":"481","category_name":"Team","channels":[
        {"id":"4811","name":"general","type":"text","effective_permissions":"68608"},
        {"id":"4812","name":"design","type":"text","effective_permissions":"68608"},
        {"id":"4813","name":"workshop","type":"voice","effective_permissions":"1049600"},
        {"id":"4814","name":"rules","type":"rules","effective_permissions":"66560"}
    ]}])
}

fn local(path: &str, locked: bool) -> (&'static str, Value) {
    match path.strip_prefix(SOURCE).unwrap_or(path) {
        "/tools" => (
            "200 OK",
            json!({"owner":true,"roles":[],"assignable":{},
                "settings":{"join_assurance":1,"owner_installs_only":true,"widget_invite":"Studio48","emoji_copy_enabled":true},
                "slowmode_exempt":false, "rooms": if locked {
                    json!([{"id":"4813","name":"workshop","type":"voice","admitted":false}])
                } else {json!([])}
            }),
        ),
        "/channels" => ("200 OK", channels()),
        "/rooms/4811/entry" => ("200 OK", json!({"protected":false,"admitted":true})),
        "/invites" => (
            "200 OK",
            json!({"invites":[{"id":"1","code":"Studio48","is_active":true,"used_count":8}]}),
        ),
        "/emojis" => ("200 OK", json!([emoji()])),
        "/onboarding" => (
            "200 OK",
            json!({"config":{"enabled":true,"guide":{"enabled":true}},"version":2}),
        ),
        "/events" | "/api/v1/guild-event-reminders" => ("200 OK", json!({"events":[]})),
        _ => response(path),
    }
}

fn member<'a>(
    cx: &'a mut TestAppContext,
    server: &MockServer,
    body: &str,
) -> (Entity<HomeView>, &'a mut VisualTestContext) {
    let (view, cx) = fixture(cx, server);
    cx.simulate_resize(size(px(1360.), px(980.)));
    view.update(cx, |home, cx| {
        let index = home.server.as_ref().unwrap().guild;
        let guilds = &mut home.data_mut().unwrap().guilds;
        guilds[index].id = GUILD.into();
        guilds[index].is_owner = Some(true);
        guilds[index].permissions = Some("8".into());
        for (id, permissions) in [("982", 1_u64 << 42), ("983", 1024)] {
            guilds.push(crate::app_api::GuildSummary {
                id: id.into(),
                name: format!("target-{id}"),
                is_owner: Some(false),
                permissions: Some(permissions.to_string()),
                ..Default::default()
            });
        }
        let state = home.server.as_mut().unwrap();
        state.channel = Some("4811".into());
        state.set_channels(Fetch::Ready(serde_json::from_value(channels()).unwrap()));
        state.messages = Fetch::Ready(
            vec![crate::app_api::Message {
                id: "900".into(),
                channel_id: "4811".into(),
                guild_id: GUILD.into(),
                author_id: "42".into(),
                content: body.into(),
                created_at: "2026-11-29T12:00:00Z".into(),
                ..Default::default()
            }]
            .into(),
        );
        home.stores
            .onboarding
            .insert(GUILD.into(), json!({"enabled":true,"guide_enabled":true}));
        if body.contains(EMOJI) {
            home.stores
                .guild_emojis
                .entry(GUILD.into())
                .or_default()
                .insert(EMOJI.into(), emoji());
        }
        home.sync_guild_admin_tools(cx);
        cx.notify();
    });
    settle(cx);
    (view, cx)
}

// Capture precisely the frame before pending REST requests can complete.
fn pending_frame(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear();
    });
}

#[gpui::test]
fn switching_to_an_uncached_guild_preserves_the_shell_before_channels_arrive(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| match path {
        "/api/v1/guilds/982/channels" => ("200 OK", json!([{
            "category_id":"98","category_name":"New",
            "channels":[{"id":"9821","name":"lobby","type":"text","effective_permissions":"68608"}]
        }])),
        "/api/v1/guilds/982/events" => ("200 OK", json!({"events":[]})),
        "/api/v1/guilds/982/rooms/9821/entry" => ("200 OK", json!({"protected":false,"admitted":true})),
        _ => local(path, false),
    });
    let (view, cx) = member(cx, &server, "Private to the previous server");
    assert!(cx.debug_bounds("sidebar-channel-4811").is_some());
    view.update(cx, |home, cx| {
        let target = home.data().unwrap().guilds.iter().position(|g| g.id == "982").unwrap();
        assert!(home.known_channels("982").is_none());
        home.select_by_user(Some(target), cx);
        assert_eq!(home.channel_sidebar_guild().as_deref(), Some("982"));
        let state = home.server.as_ref().unwrap();
        assert!(matches!(state.channels, Fetch::Loading));
        assert!(matches!(state.messages, Fetch::Loading));
    });
    pending_frame(cx);
    let sidebar = cx.debug_bounds("sidebar-channel-skeleton").expect("channel placeholders");
    let title = cx.debug_bounds("channel-header-title").expect("the chat header stays mounted");
    let messages = cx.debug_bounds("chat-message-skeleton").expect("message placeholders");
    assert!(sidebar.size.width > px(0.) && messages.size.width > px(0.));
    assert!(messages.origin.x >= sidebar.origin.x + sidebar.size.width);
    assert!(messages.origin.y >= title.origin.y + title.size.height);
    assert!(cx.debug_bounds("sidebar-channel-4811").is_none());
    assert!(cx.debug_bounds("message-text-900-0").is_none());
    settle(cx);
    assert!(server.saw("/api/v1/guilds/982/channels"));
    assert!(cx.debug_bounds("sidebar-channel-9821").is_some());
    assert!(cx.debug_bounds("sidebar-channel-skeleton").is_none());
}

fn check_event_resume(cx: &mut TestAppContext, create: bool) {
    const EVENTS: &str = "/api/v1/guilds/78012014/events";
    let revoked = Arc::new(AtomicBool::new(false));
    let denied = Arc::clone(&revoked);
    let server = MockServer::with_response(move |path| match path {
        EVENTS if denied.load(Ordering::SeqCst) => ("200 OK", json!({"events":[]})),
        EVENTS if create => ("200 OK", json!({"can_manage":true,"events":[]})),
        EVENTS => ("200 OK", json!({"can_manage":false,"events":[{
            "id":"45","guild_id":GUILD,"guild_name":"Team","channel_id":"4811","channel_name":"general",
            "title":"Restricted","description":"Design","starts_at":"2040-06-11T10:00:00Z",
            "version":2,"attending":false,"remind":false,"participants":1
        }]})),
        _ => local(path, false),
    });
    let reads = || server.requests.lock().unwrap().iter().filter(|path| *path == EVENTS).count();
    let (view, cx) = member(cx, &server, "Team");
    cx.update(|window, _| window.activate_window());
    settle(cx);
    let row = cx.debug_bounds("guild-events-entry").expect("authorised event button");
    cx.deactivate_window();
    assert_eq!(cx.debug_bounds("guild-events-entry"), Some(row));
    let before = reads();
    cx.update(|window, _| window.activate_window());
    settle(cx);
    assert!(reads() > before, "returning to the window must refresh events");
    assert_eq!(cx.debug_bounds("guild-events-entry"), Some(row));
    for kind in ["guild_events_changed", "app_resumed"] {
        view.update(cx, |home, cx| home.guild_suggestion_change(kind, &json!({"guild_id":GUILD}), cx));
        pending_frame(cx);
        assert_eq!(cx.debug_bounds("guild-events-entry"), Some(row), "{kind}");
    }
    // An earlier response must never make a revoked title or create action visible again.
    revoked.store(true, Ordering::SeqCst);
    for kind in ["permission_deleted", "app_resumed"] {
        view.update(cx, |home, cx| home.guild_suggestion_change(kind, &json!({"guild_id":GUILD}), cx));
        pending_frame(cx);
        assert!(cx.debug_bounds("guild-events-entry").is_none(), "{kind}");
    }
    settle(cx);
    assert!(cx.debug_bounds("guild-events-entry").is_none());
}

#[gpui::test]
fn regular_refresh_waits_for_the_attendance_write_to_finish(cx: &mut TestAppContext) {
    use gpui::InputEvent;
    const EVENTS: &str = "/api/v1/guilds/78012014/events";
    const WRITE: &str = "/api/v1/guilds/78012014/events/45/attendance?version=2";
    let mut attending = false;
    let server = MockServer::with_response(move |path| match path {
        EVENTS => ("200 OK", json!({"can_manage":false,"events":[{
            "id":"45","guild_id":GUILD,"guild_name":"Team","channel_id":"4811","channel_name":"general",
            "title":"Restricted","description":"Design","starts_at":"2040-06-11T10:00:00Z",
            "version":2,"attending":attending,"remind":attending,"participants":1
        }]})),
        WRITE => {
            attending = true;
            ("200 OK", json!({"ok":true}))
        }
        _ => local(path, false),
    });
    let reads = || server.requests.lock().unwrap().iter().filter(|path| *path == EVENTS).count();
    let (view, cx) = member(cx, &server, "Team");
    click(cx, "guild-events-entry");
    let before = reads();
    let at = cx.debug_bounds("event-attend-45").unwrap().center();
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.update(|window, app| {
        // Dispatch without running the executor between the click and the notifications.
        window.dispatch_event(gpui::MouseUpEvent {
            position: at, button: MouseButton::Left, modifiers: Modifiers::none(), click_count: 1,
        }.to_platform_input(), app);
        view.update(app, |home, cx| {
            home.refresh_guild_events_on_focus(cx);
            home.guild_suggestion_change("guild_events_changed", &json!({"guild_id":GUILD}), cx);
        });
    });
    settle(cx);
    assert!(server.saw(WRITE));
    assert_eq!(reads(), before + 1, "only the post-write refresh may read this agenda");
    assert!(cx.debug_bounds("event-remind-45").is_some());
}

#[gpui::test]
fn focus_and_resume_keep_the_authorised_event_until_access_changes(cx: &mut TestAppContext) {
    check_event_resume(cx, false);
}

#[gpui::test]
fn focus_and_resume_keep_create_until_management_is_revoked(cx: &mut TestAppContext) {
    check_event_resume(cx, true);
}

#[gpui::test]
fn channel_menu_copies_direct_url_and_pins_only_in_the_local_category(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|p| local(p, false));
    let (view, cx) = member(cx, &server, "Team");
    let account = view.update(cx, |home, _| home.data().unwrap().me.id);
    let path = crate::platform::prefs_dir()
        .unwrap()
        .join(format!("channel-pins-{account}-{GUILD}.json"));
    assert!(!path.exists(), "test needs an isolated preferences directory");
    struct FixtureFile(std::path::PathBuf);
    impl Drop for FixtureFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let _fixture_file = FixtureFile(path.clone());
    press(cx, "sidebar-channel-4812", MouseButton::Right);
    click(cx, "menu-action-copy-channel-link");
    assert_eq!(clipboard(cx), "https://jubbio.com/app/server/78012014/4812");
    assert!(!server.saw("/api/v1/guilds/78012014/invites"));
    let y = |cx: &mut VisualTestContext, id: &'static str| cx.debug_bounds(id).expect(id).center().y;
    for (selector, id) in [("sidebar-channel-4812", "4812"), ("sidebar-channel-4813", "4813")] {
        assert!(y(cx, "sidebar-channel-4811") < y(cx, selector));
        for pinned in [true, false] {
            press(cx, selector, MouseButton::Right);
            click(cx, "menu-action-personal-pin");
            view.update(cx, |home, _| assert_eq!(home.admin_channel_pinned(id), pinned));
            assert_eq!(y(cx, selector) < y(cx, "sidebar-channel-4811"), pinned);
            let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            assert_eq!(saved["481"], if pinned { json!([id]) } else { Value::Null });
        }
    }
}

#[gpui::test]
fn saved_invite_copies_only_the_public_widget_url(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|p| local(p, false));
    let (view, cx) = member(cx, &server, "Invite");
    cx.simulate_resize(size(px(1360.), px(1450.)));
    view.update(cx, |home, cx| {
        home.open_server_settings(GUILD.into(), cx);
        home.select_server_tab("invites", cx);
    });
    settle(cx);
    assert!(server.saw("/api/v1/guilds/78012014/invites"));
    click(cx, "ss-widget-copy");
    let html = clipboard(cx);
    assert!(html.contains(r#"<iframe src="https://jubbio.com/embed/guild/78012014""#));
    assert!(html.ends_with("</iframe>") && !html.contains("Studio48"));
    view.update(cx, |home, cx| {
        let rows = home
            .server_settings
            .as_mut()
            .unwrap()
            .invites
            .as_mut()
            .unwrap()
            .invites
            .as_mut()
            .unwrap();
        rows[0].is_active = Some(false);
        cx.notify();
    });
    settle(cx);
    assert!(cx.debug_bounds("ss-widget-copy").is_none());
}

#[gpui::test]
fn emoji_context_menu_limits_targets_and_inserts_the_created_emoji_before_gateway(cx: &mut TestAppContext) {
    let posted = Arc::new(Mutex::new(Vec::new()));
    let received = posted.clone();
    let server = MockServer::with_request(move |path, body| {
        if path == TRANSFER {
            received.lock().unwrap().push(body);
            return ("200 OK", json!({"id":"9201","name":"hi","available":true}));
        }
        local(path, false)
    });
    let url = crate::chat::emoji::guild_emoji_url(EMOJI, false);
    cx.update(|cx| {
        crate::media::seed_test_image(&url, Some((64, 64)), cx);
    });
    let (view, cx) = member(cx, &server, "Hello <:hi:123456789012345678>");
    press(cx, "guild-emoji-123456789012345678", MouseButton::Right);
    click(cx, "menu-action-add-emoji:123456789012345678");
    assert!(cx.debug_bounds("emoji-destination-983").is_none());
    assert!(cx.debug_bounds("emoji-destination-78012014").is_none());
    click(cx, "submit-transfer-emoji");
    assert!(posted.lock().unwrap().is_empty());
    click(cx, "emoji-destination-982");
    click(cx, "submit-transfer-emoji");
    assert_eq!(
        *posted.lock().unwrap(),
        vec![json!({"source_guild_id":GUILD,"emoji_id":EMOJI})]
    );
    view.update(cx, |home, _| {
        assert_eq!(home.stores.guild_emojis["982"]["9201"]["name"], "hi");
        assert!(home.stores.guild_emojis[GUILD].contains_key(EMOJI));
    });
}

#[gpui::test]
fn message_shortcuts_open_the_correct_onboarding_views(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|p| local(p, false));
    let (view, cx) = member(cx, &server, "Go to <#guide> · <#channels> · <#questions> · <#4814>");
    for (selector, guide, active) in [
        (
            "guild-destination-channels",
            false,
            Some("orientation-tab-true-active-true"),
        ),
        (
            "guild-destination-questions",
            false,
            Some("orientation-tab-false-active-true"),
        ),
        ("guild-destination-guide", true, None),
    ] {
        click(cx, selector);
        assert!(server.saw("/api/v1/guilds/78012014/onboarding"));
        if let Some(id) = active {
            assert!(cx.debug_bounds(id).is_some(), "{id}");
        }
        view.update(cx, |home, cx| {
            let panel = home
                .server
                .as_mut()
                .unwrap()
                .orientation
                .take()
                .expect("onboarding panel");
            assert_eq!(panel.guide, guide);
            cx.notify();
        });
        settle(cx);
    }
    click(cx, "channel-mention-4814");
    view.update(cx, |home, _| {
        assert_eq!(home.open_scope(), Some((Some(GUILD.into()), "4814".into())));
    });
}

#[gpui::test]
fn discovery_history_and_student_tabs_request_their_own_lists(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| match path {
        "/api/v1/discovery/categories" => (
            "200 OK",
            json!([
                {"id":81,"key":"HISTORY","sort_order":1},{"id":82,"key":"STUDENTS","sort_order":2}
            ]),
        ),
        "/api/v1/discovery/featured" => ("200 OK", json!({})),
        "/api/v1/discovery" => ("200 OK", json!({"data":[]})),
        "/api/v1/discovery?category_id=81" => ("200 OK", json!({"data":[{"id":"9901","name":"History"}]})),
        "/api/v1/discovery?category_id=82" => ("200 OK", json!({"data":[{"id":"9902","name":"Students"}]})),
        _ => response(path),
    });
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |home, cx| home.open_discover_by_user(cx));
    settle(cx);
    for (selector, category, expected) in [("discover-tab-81", "81", "9901"), ("discover-tab-82", "82", "9902")] {
        click(cx, selector);
        assert!(server.saw(&format!("/api/v1/discovery?category_id={category}")));
        view.update(cx, |home, _| {
            let page = home.discover.as_ref().unwrap();
            assert!(matches!(&page.scope,crate::discover::Scope::Category(id) if id==category));
            assert!(matches!(&page.guilds,Fetch::Ready(rows) if rows.len()==1 && rows[0].id==expected));
        });
    }
}

#[gpui::test]
fn discovery_overflow_keeps_the_selected_category_on_resize(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| match path {
        "/api/v1/discovery/categories" => {
            let categories = [
                "SCIENCE", "ART", "SPORTS", "MUSIC", "TECHNOLOGY", "LANGUAGES", "GAMING", "HISTORY", "STUDENTS"
            ].into_iter().enumerate().map(|(i, key)| {
                json!({"id":i+74,"sort_order":i+1,"key":key,"name":format!("Community {}",i+1)})
            }).collect::<Vec<_>>();
            ("200 OK", Value::Array(categories))
        }
        "/api/v1/discovery/featured" => ("200 OK", json!({})),
        "/api/v1/discovery" => ("200 OK", json!({"data":[]})),
        "/api/v1/discovery?category_id=82" => ("200 OK", json!({"data":[{"id":"9902","name":"Students"}]})),
        _ => response(path),
    });
    let (view, cx) = fixture(cx, &server);
    cx.simulate_resize(size(px(620.), px(920.)));
    view.update(cx, |home, cx| home.open_discover_by_user(cx));
    settle(cx);
    assert!(cx.debug_bounds("discover-tab-82").is_none());
    click(cx, "discover-tab-more");
    click(cx, "menu-action-82");
    assert!(cx.debug_bounds("discover-card-9902").is_some());
    cx.simulate_resize(size(px(1360.), px(920.)));
    settle(cx);
    view.update(cx, |home, _| {
        assert!(matches!(&home.discover.as_ref().unwrap().scope,
            crate::discover::Scope::Category(id) if id == "82"));
    });
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.iter().filter(|path| path.as_str() == "/api/v1/discovery?category_id=82").count(), 1);
}

#[gpui::test]
fn other_member_wrong_password_keeps_history_hidden_and_retries_with_a_fresh_field(cx: &mut TestAppContext) {
    const ENTRY: &str = "/api/v1/guilds/78012014/rooms/4812/entry";
    const HISTORY: &str = "/api/v1/guilds/78012014/channels/4812/messages";
    let attempts = Arc::new(Mutex::new(Vec::<bool>::new()));
    let observed = attempts.clone();
    let mut admitted = false;
    let server = MockServer::with_request(move |path, body| match path {
        "/api/v1/guilds/78012014/tools" => {
            let (status, mut tools) = local(path, false);
            tools["owner"] = json!(false);
            tools["rooms"] = json!([{
                "id":"4812","name":"design","type":"text","admitted":admitted,
                "admission_ms":if admitted { 60_000 } else { 0 }
            }]);
            (status, tools)
        }
        ENTRY if body.is_null() => ("200 OK", json!({"protected":true,"admitted":admitted})),
        ENTRY => {
            admitted = body == json!({"password":"valid-qa-example"});
            observed.lock().unwrap().push(admitted);
            if admitted {
                ("200 OK", json!({"admitted":true}))
            } else {
                ("403 Forbidden", json!({"message":"denied"}))
            }
        }
        _ => local(path, false),
    });
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |home, cx| {
        let index = home.server.as_ref().unwrap().guild;
        let data = home.data_mut().unwrap();
        data.me.id = 2;
        let guild = &mut data.guilds[index];
        guild.id = GUILD.into();
        guild.is_owner = Some(false);
        guild.permissions = Some("1024".into());
        let state = home.server.as_mut().unwrap();
        state.channel = Some("4811".into());
        state.set_channels(Fetch::Ready(serde_json::from_value(channels()).unwrap()));
        home.sync_guild_admin_tools(cx);
        cx.notify();
    });
    settle(cx);
    let history_requested = || server.requests.lock().unwrap().iter().any(|path| path.split('?').next() == Some(HISTORY));
    click(cx, "sidebar-channel-4812");
    assert!(cx.debug_bounds("room-access-password").is_some());
    cx.simulate_input("wrong-qa-example");
    settle(cx);
    click(cx, "room-access-confirm");
    assert_eq!(attempts.lock().unwrap().as_slice(), &[false]);
    assert!(cx.debug_bounds("room-access-password").is_some());
    assert!(!history_requested());
    view.update(cx, |home, _| {
        assert_eq!(home.open_scope(), Some((Some(GUILD.into()), "4811".into())));
        assert!(!home.room_history_preview_allowed(Some(GUILD), "4812"));
    });
    // A rejected credential must be gone. Typing without another focus
    // click sends only the new value on the second attempt.
    cx.simulate_input("valid-qa-example");
    settle(cx);
    click(cx, "room-access-confirm");
    assert_eq!(attempts.lock().unwrap().as_slice(), &[false, true]);
    assert!(cx.debug_bounds("room-access-password").is_none());
    assert!(history_requested());
    view.update(cx, |home, _| {
        assert_eq!(home.open_scope(), Some((Some(GUILD.into()), "4812".into())));
    });
}

#[gpui::test]
fn room_age_switch_saves_only_the_changed_flag_and_hides_open_history(cx: &mut TestAppContext) {
    let writes = Arc::new(Mutex::new(Vec::<Value>::new()));
    let record = writes.clone();
    let mut restricted = false;
    let server = MockServer::with_request(move |path, body| match path {
        "/api/v1/channels/78012014/4811/settings" => ("200 OK", json!({
            "id":"4811", "type":"text", "name":"general", "is_nsfw":restricted
        })),
        "/api/v1/channels/78012014/4811" if body.is_object() => {
            restricted = body["is_nsfw"] == true;
            record.lock().unwrap().push(body);
            ("200 OK", json!({"channel_id":"4811","updated":{"is_nsfw":restricted}}))
        }
        "/api/v1/guilds/78012014/channels" => {
            let mut rows = channels();
            rows[0]["channels"][0]["is_nsfw"] = json!(restricted);
            ("200 OK", rows)
        }
        _ => local(path, false),
    });
    let (view, cx) = member(cx, &server, "History before age restriction");
    cx.simulate_resize(size(px(1360.), px(1900.)));
    view.update(cx, |home, cx| {
        assert_eq!(home.open_scope(), Some((Some(GUILD.into()), "4811".into())));
        home.open_channel_settings(GUILD.into(), "4811".into(), "general".into(), "text".into(), cx);
    });
    settle(cx);
    for (index, restricted) in [true, false].into_iter().enumerate() {
        click(cx, "room-age-switch");
        assert_eq!(writes.lock().unwrap().len(), index);
        view.update(cx, |home, _| {
            assert_eq!(home.channel_settings.as_ref().unwrap().general.nsfw, restricted);
            assert_eq!(home.current_room(GUILD, "4811").unwrap().is_nsfw, !restricted);
        });
        // The common settings bar exposes its entire rectangle, right half saves.
        let bar = cx.debug_bounds("setting-panel-save-bar").expect("dirty settings");
        let save = gpui::point(bar.center().x + bar.size.width * 0.25, bar.center().y);
        cx.simulate_click(save, Modifiers::none());
        settle(cx);
        assert_eq!(writes.lock().unwrap()[index], json!({"is_nsfw":restricted}));
        view.update(cx, |home, _| {
            assert_eq!(home.current_room(GUILD, "4811").unwrap().is_nsfw, restricted);
            assert_eq!(home.channel_settings.as_ref().unwrap().general.base_nsfw, restricted);
            if restricted {
                assert!(home.open_scope().is_none());
                assert!(home.open_rows().is_none());
                assert!(!home.room_history_preview_allowed(Some(GUILD), "4811"));
            }
        });
    }
    assert_eq!(writes.lock().unwrap().len(), 2);
}

#[gpui::test]
fn password_indicator_disappears_when_protection_is_removed(cx: &mut TestAppContext) {
    let enabled = Arc::new(AtomicBool::new(true));
    let current = enabled.clone();
    let server = MockServer::with_response(move |p| local(p, current.load(Ordering::SeqCst)));
    let (view, cx) = member(cx, &server, "Protected voice");
    assert!(cx.debug_bounds("sidebar-key-4813").is_some());
    enabled.store(false, Ordering::SeqCst);
    view.update(cx, |home, cx| {
        home.guild_admin_changed("guild_tools_changed", &json!({"guild_id":GUILD}), cx)
    });
    settle(cx);
    view.update(cx, |home, _| {
        assert!(home.protected_rooms(GUILD).is_some_and(|rooms| rooms.is_empty()))
    });
    assert!(cx.debug_bounds("sidebar-channel-4813").is_some());
    assert!(cx.debug_bounds("sidebar-key-4813").is_none());
}

#[gpui::test]
fn trophy_creation_and_award_recheck_the_catalog_before_confirmation(cx: &mut TestAppContext) {
    const CATALOG: &str = "/api/v1/guilds/78012014/trophies";
    const AWARD: &str = "/api/v1/guilds/78012014/trophies/22/award";
    const SEARCH: &str = "/api/v1/guilds/78012014/members/search";
    let writes = Arc::new(Mutex::new(Vec::<(String, Value)>::new()));
    let record = writes.clone();
    let mut created = false;
    let mut revision = 0;
    let server = MockServer::with_request(move |path, body| {
        match path.split('?').next().unwrap_or(path) {
            CATALOG if body.is_object() => {
                record.lock().unwrap().push((path.to_owned(), body));
                created = true;
                ("200 OK", json!({"id":"23"}))
            }
            CATALOG => {
                revision += 1;
                let mut trophies = vec![json!({
                    "id":"22","kind":"placement","name":"Winter league","my_level":0,"total":revision
                })];
                if created {
                    trophies.push(json!({
                        "id":"23","kind":"participation","name":"Workshop","my_level":0,"total":0
                    }));
                }
                ("200 OK", json!({"manage":true,"trophies":trophies}))
            }
            SEARCH => ("200 OK", json!([{"user_id":42,"username":"deniz"}])),
            AWARD => {
                record.lock().unwrap().push((path.to_owned(), body));
                ("200 OK", json!({"success":true}))
            }
            _ => local(path, false),
        }
    });
    let (view, cx) = member(cx, &server, "Awards");
    cx.simulate_resize(size(px(1360.), px(1150.)));
    view.update(cx, |home, cx| {
        home.open_guild_trophies(cx);
        // A gateway update during the initial request requires exactly one follow-up read.
        home.refresh_trophy_catalog(GUILD, cx);
        home.refresh_trophy_catalog(GUILD, cx);
    });
    settle(cx);
    assert_eq!(server.requests.lock().unwrap().iter().filter(|path| path.as_str() == CATALOG).count(), 2);
    click(cx, "trophy-manage");
    click(cx, "trophy-create");
    click(cx, "trophy-title");
    cx.simulate_input("Workshop");
    settle(cx);
    click(cx, "submit-new-trophy");
    assert_eq!(writes.lock().unwrap().as_slice(), &[
        (CATALOG.to_owned(), json!({"name":"Workshop","kind":"participation"})),
    ]);
    assert!(cx.debug_bounds("trophy-query").is_some());
    click(cx, "trophy-back");
    assert!(cx.debug_bounds("trophy-choose-23").is_some());
    click(cx, "trophy-choose-22");
    click(cx, "trophy-query");
    cx.simulate_input("deniz");
    settle(cx);
    click(cx, "trophy-search");
    click(cx, "trophy-member-42");
    click(cx, "trophy-place-2");
    click(cx, "submit-trophy-award");
    assert!(cx.debug_bounds("award-confirm").is_some());
    assert!(!server.saw(AWARD));
    view.update(cx, |home, cx| home.refresh_trophy_catalog(GUILD, cx));
    settle(cx);
    assert!(cx.debug_bounds("award-confirm").is_none());
    assert!(!server.saw(AWARD));
    click(cx, "submit-trophy-award");
    click(cx, "award-cancel");
    assert!(!server.saw(AWARD));
    click(cx, "submit-trophy-award");
    click(cx, "award-confirm");
    let sent = writes.lock().unwrap().clone();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1], (AWARD.to_owned(), json!({"user_id":42, "place":2, "revoke":false})));
    assert!(cx.debug_bounds("trophy-choose-22").is_some());
}
