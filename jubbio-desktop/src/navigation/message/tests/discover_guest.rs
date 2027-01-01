use super::*;

const GUILD: &str = "901";
const CHANNELS: &str = "/api/v1/discovery/guilds/901/channels";
const FIRST: &str = "/api/v1/discovery/guilds/901/channels/910/messages?limit=40";
const OLDER: &str = "/api/v1/discovery/guilds/901/channels/910/messages?limit=40&before=70";
const SECOND: &str = "/api/v1/discovery/guilds/901/channels/911/messages?limit=40";
const JOIN: &str = "/api/v1/guilds/901/join";

fn visitor_response(path: &str) -> (&'static str, Value) {
    let row = |id: &str| json!({"id":id,"author_id":7,"username":"sky","display_name":"Sky","content":"A guest can read this","created_at":"2026-12-12T17:15:42Z"});
    match path {
        CHANNELS => (
            "200 OK",
            json!({"guild":{"id":GUILD,"name":"Readers","member_count":14,"join_type":0},"channels":[{"id":"910","type":"text","name":"lobby","category_id":"71","category_name":"Rooms"},{"id":"911","type":"text","name":"music","topic":"Music","category_id":"71","category_name":"Rooms"}]}),
        ),
        FIRST => (
            "200 OK",
            json!({"messages":[row("80"),row("81")],"has_more":true,"next_before":"70"}),
        ),
        OLDER => ("200 OK", json!({"messages":[row("60")],"has_more":false})),
        SECOND => ("200 OK", json!({"messages":[row("88")],"has_more":false})),
        JOIN => (
            "200 OK",
            json!({"application_required":true,"application_pending":true}),
        ),
        "/api/v1/discovery" => ("200 OK", json!({"data":[{"id":GUILD,"name":"Public room"}]})),
        "/api/v1/discovery/featured" => ("200 OK", json!({})),
        "/api/v1/discovery/categories" => ("200 OK", json!([])),
        _ => response(path),
    }
}

fn draw(cx: &mut VisualTestContext) {
    for _ in 0..2 {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear()
        });
    }
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"));
    let size = cx.update(|window, _| window.viewport_size());
    assert!(
        bounds.center().x < size.width && bounds.center().y < size.height,
        "{selector} out of view {bounds:?}"
    );
    cx.simulate_click(bounds.center(), Modifiers::none());
    draw(cx);
}

fn visit_catalog_guild(view: &Entity<HomeView>, cx: &mut VisualTestContext) {
    view.update(cx, |home, cx| {
        home.realtime.snapshot_ready = true;
        home.realtime.error = None;
        home.open_discover_by_user(cx);
        home.discover.as_mut().unwrap().guilds = Fetch::Ready(vec![crate::rest::types::discovery::DiscoveryGuild {
            id: GUILD.into(),
            name: "Public room".into(),
            ..Default::default()
        }]);
        home.discover_open_guild(GUILD.into(), cx);
    });
    draw(cx);
}

fn open(view: &Entity<HomeView>, cx: &mut VisualTestContext) {
    visit_catalog_guild(view, cx);
    assert!(cx.debug_bounds("guest-browser").is_some());
    assert!(cx.debug_bounds("guest-message-80").is_some());
}

#[gpui::test]
fn discover_guest_public_identity_and_banner(cx: &mut TestAppContext) {
    let server = MockServer::with_response(visitor_response);
    let (view, cx) = fixture(cx, &server);
    open(&view, cx);
    view.update(cx, |home, _| {
        assert_eq!(home.discovery_sidebar_guild().unwrap().name, "Readers");
    });
    for width in [1280., 820.] {
        cx.simulate_resize(size(px(width), px(740.)));
        draw(cx);
        let back = cx.debug_bounds("guest-back").unwrap();
        let title = cx.debug_bounds("channel-header-title").unwrap();
        let join = cx.debug_bounds("guest-join").unwrap();
        let strip = cx.debug_bounds("guest-banner").unwrap();
        let avatar = cx.debug_bounds("title-bar-guild-avatar").unwrap();
        let name = cx.debug_bounds("title-bar-page-name").unwrap();
        assert!(avatar.right() <= name.left() && name.bottom() <= strip.top());
        assert!(strip.bottom() <= title.top() && back.right() <= title.left());
        assert!((title.center().y - back.center().y).abs() <= px(1.));
        assert!((strip.center().y - join.center().y).abs() <= px(1.));
        assert!(strip.left() <= join.left() && join.right() <= strip.right());
    }
    assert!(!server.saw(JOIN));
    click(cx, "guest-join");
    assert!(server.saw(JOIN));
}

#[gpui::test]
fn discover_guest_browses_without_membership_and_joins_only_explicitly(cx: &mut TestAppContext) {
    let server = MockServer::with_response(visitor_response);
    let (view, cx) = fixture(cx, &server);
    open(&view, cx);
    assert!(cx.debug_bounds("server-header-surface").is_some());
    assert!(cx.debug_bounds("sidebar-category-71").is_some());
    assert!(cx.debug_bounds("message-clock-80").is_some());
    let first = cx.debug_bounds("message-body-80").unwrap();
    let second = cx.debug_bounds("message-body-81").unwrap();
    assert_eq!(first.origin.x, second.origin.x);
    assert!(
        second.origin.y - first.origin.y <= px(26.0),
        "adjacent messages should share a header"
    );
    let banner = cx.debug_bounds("guest-composer-restricted").unwrap();
    let channel = cx.debug_bounds("sidebar-channel-910").unwrap();
    assert!(banner.origin.x > channel.center().x && banner.origin.y > second.origin.y);
    view.update(cx, |home, _| {
        assert!(home.composer_is_restricted() && home.file_drop_denial().is_some());
    });
    for target in ["sidebar-channel-910", "sidebar-category-71", "server-header-surface"] {
        let at = cx.debug_bounds(target).unwrap().center();
        cx.simulate_mouse_down(at, gpui::MouseButton::Right, Modifiers::none());
        cx.simulate_mouse_up(at, gpui::MouseButton::Right, Modifiers::none());
        view.update(cx, |home, _| assert!(home.open_menu.is_none()));
    }
    click(cx, "sidebar-category-71");
    assert!(cx.debug_bounds("sidebar-channel-910").is_some());
    assert!(cx.debug_bounds("sidebar-channel-911").is_none());
    click(cx, "sidebar-category-71");
    click(cx, "guest-older");
    assert!(server.saw(OLDER));
    assert!(cx.debug_bounds("guest-message-60").is_some());
    assert!(cx.debug_bounds("guest-channel-welcome").is_some());
    assert!(cx.debug_bounds("guest-older").is_none());
    click(cx, "sidebar-channel-911");
    assert!(server.saw(SECOND));
    assert!(cx.debug_bounds("guest-message-88").is_some());
    assert!(cx.debug_bounds("guest-message-80").is_none());
    view.update(cx, |home, _| {
        assert!(home.guild_preview.is_none() && home.server.is_none() && home.open_scope().is_none());
        assert!(!home.data().unwrap().guilds.iter().any(|g| g.id == GUILD));
    });
    assert_public_requests(&server);
    click(cx, "guest-join");
    assert!(server.saw(JOIN));
    view.update(cx, |home, _| {
        assert!(matches!(
            home.guild_preview.as_ref().map(|s| &s.phase),
            Some(crate::guild_preview::PreviewPhase::ApplicationPending)
        ));
        assert!(home.server.is_none());
    });
}

fn assert_public_requests(server: &MockServer) {
    // The existing member sidebar loads its subscribed threads before entering
    // discovery. That GET is not a join and is only valid for the local QA guild.
    let requests = server.requests.lock().unwrap();
    for path in requests.iter() {
        let path = path.split('?').next().unwrap_or_default();
        if path == "/api/v1/channels/qa-guild/joined-threads" {
            continue;
        }
        assert!(
            !path.contains("/join")
                && !path.starts_with("/api/v1/guilds/901/")
                && !path.starts_with("/api/v1/channels/901/"),
            "public preview sent a member request {path}"
        );
    }
}

fn requirements_response() -> (&'static str, Value) {
    let (status, mut directory) = visitor_response(CHANNELS);
    // Even a server returning channel metadata alongside a gate must not
    // expose that metadata or cause any history to be fetched.
    directory["join_requirements"] = json!({
        "code":"GUILD_JOIN_REQUIREMENTS", "missing":["email","account_age","two_factor"],
        "eligible_at":"2031-04-15T23:30:00Z"
    });
    (status, directory)
}

fn directories(server: &MockServer) -> usize {
    server.requests.lock().unwrap().iter().filter(|path| path.as_str() == CHANNELS).count()
}

#[gpui::test]
fn guest_checks_again_only_after_leaving_verification_and_returns_to_preview(cx: &mut TestAppContext) {
    let mut checked = false;
    let server = MockServer::with_response(move |path| {
        if path == CHANNELS && !checked {
            checked = true;
            return requirements_response();
        }
        visitor_response(path)
    });
    let (view, cx) = fixture(cx, &server);
    visit_catalog_guild(&view, cx);
    assert_eq!(directories(&server), 1);
    assert!(cx.debug_bounds("guest-browser").is_none());
    assert!(cx.debug_bounds("sidebar-channel-910").is_none());
    assert!(cx.debug_bounds("join-conditions-retry").is_some());
    assert!(!server.saw(FIRST));
    click(cx, "join-open-email-verification");
    draw(cx);
    assert!(cx.debug_bounds("settings-verification-highlight").is_some());
    assert!(!server.saw("/api/v1/auth/email/send-verification"));
    assert!(cx.debug_bounds("guild-join-requirements").is_none());
    let token = view.update(cx, |home, cx| {
        let token = home.discovery_requirements_epoch().unwrap();
        let state = home.settings.as_mut().unwrap();
        assert!(matches!(state.active, crate::user_settings::Tab::Profile));
        assert_eq!(state.discovery_return, Some(token));
        state.dirty = true;
        home.settings_try_close(cx);
        assert_eq!(home.settings.as_ref().unwrap().discovery_return, Some(token));
        home.refresh_discovery_guest(None, true, cx);
        token
    });
    draw(cx);
    assert_eq!(directories(&server), 1);
    view.update(cx, |home, cx| {
        home.settings.as_mut().unwrap().dirty = false;
        home.settings_try_close(cx);
        home.recheck_discovery_requirements(token, cx);
    });
    draw(cx);
    assert_eq!(directories(&server), 2);
    assert!(cx.debug_bounds("guest-message-80").is_some());
    assert!(cx.debug_bounds("guild-join-requirements").is_none());
    assert_public_requests(&server);
}

#[gpui::test]
fn guest_retry_then_security_return_respects_a_new_ban_and_clears_the_old_gate(cx: &mut TestAppContext) {
    let mut checks = 0;
    let server = MockServer::with_response(move |path| {
        if path == "/api/v1/auth/privacy-settings" {
            return ("200 OK", json!({"privacySettings":{"twoFactorEnabled":false}}));
        }
        if path == CHANNELS {
            checks += 1;
            if checks == 1 {
                let (status, mut data) = requirements_response();
                data["join_requirements"]["code"] = json!("GUILD_JOIN_CHECK_UNAVAILABLE");
                return (status, data);
            }
            if checks == 2 {
                return requirements_response();
            }
            return ("403 Forbidden", json!({
                "code":"DISCOVERY_GUILD_BANNED",
                "appeal":{"id":"574","guild_id":GUILD,"guild_name":"Readers",
                    "user_id":1,"active":true,"decision":"pending","reason":"Review","reply":""}
            }));
        }
        visitor_response(path)
    });
    let (view, cx) = fixture(cx, &server);
    visit_catalog_guild(&view, cx);
    assert!(cx.debug_bounds("join-check-status").is_some());
    assert!(cx.debug_bounds("join-open-email-verification").is_none());
    assert!(cx.debug_bounds("join-open-two-factor").is_none());
    let old = view.update(cx, |home, _| home.discovery_requirements_epoch().unwrap());
    click(cx, "join-conditions-retry");
    assert!(cx.debug_bounds("join-check-status").is_none());
    assert_eq!(directories(&server), 2);
    click(cx, "join-open-two-factor");
    draw(cx);
    assert!(cx.debug_bounds("settings-verification-highlight").is_some());
    cx.executor().advance_clock(std::time::Duration::from_millis(1900));
    draw(cx);
    assert!(cx.debug_bounds("settings-verification-highlight").is_none());
    view.update(cx, |home, cx| {
        let state = home.settings.as_ref().unwrap();
        assert!(matches!(state.active, crate::user_settings::Tab::Privacy));
        assert_ne!(state.discovery_return, Some(old));
        home.settings_try_close(cx);
    });
    draw(cx);
    assert_eq!(directories(&server), 3);
    assert!(cx.debug_bounds("discovery-appeal").is_some());
    assert!(cx.debug_bounds("guild-join-requirements").is_none());
    assert!(cx.debug_bounds("guest-browser").is_none());
    click(cx, "discovery-appeal-back");
    view.update(cx, |home, cx| {
        assert!(home.discovery_appeal_guild().is_none());
        assert!(!home.discovery_requirements_open());
        home.recheck_discovery_requirements(old, cx);
        home.refresh_discovery_guest(None, true, cx);
    });
    draw(cx);
    assert_eq!(directories(&server), 3);
    assert!(!server.saw(FIRST));
    assert_public_requests(&server);
}

#[gpui::test]
fn discover_guest_revocation_and_back_clear_history(cx: &mut TestAppContext) {
    let mut published = true;
    let server = MockServer::with_response(move |path| {
        if path == CHANNELS {
            if !published {
                return ("403 Forbidden", json!({"message":"not allowed"}));
            }
            published = false;
        }
        visitor_response(path)
    });
    let (view, cx) = fixture(cx, &server);
    open(&view, cx);
    view.update(cx, |home, cx| home.refresh_discovery_guest(Some(GUILD), true, cx));
    draw(cx);
    assert!(cx.debug_bounds("guest-message-80").is_none());
    assert!(cx.debug_bounds("sidebar-channel-910").is_none());
    assert!(cx.debug_bounds("guest-browser").is_none());
    assert!(cx.debug_bounds("guest-banner").is_none());
    assert!(cx.debug_bounds("server-header-surface").is_none());
    assert!(cx.debug_bounds("guest-access-state").is_some());
    assert!(cx.debug_bounds("guest-retry").is_some());
    click(cx, "guest-back");
    view.update(cx, |home, _| {
        assert!(home.discover.is_some() && !home.has_discovery_guest())
    });
    assert!(!server.saw(JOIN));
}

#[gpui::test]
fn invalid_access_shows_only_retry_and_back_then_restores_the_last_public_channel(cx: &mut TestAppContext) {
    let mut reads = 0;
    let server = MockServer::with_response(move |path| {
        if path == CHANNELS {
            reads += 1;
            if reads == 2 {
                let (status, mut payload) = visitor_response(path);
                payload["join_requirements"] = json!({"message":"unknown private error"});
                return (status, payload);
            }
        }
        visitor_response(path)
    });
    let (view, cx) = fixture(cx, &server);
    open(&view, cx);
    click(cx, "sidebar-channel-911");
    assert!(cx.debug_bounds("guest-message-88").is_some());
    view.update(cx, |home, cx| home.refresh_discovery_guest(Some(GUILD), false, cx));
    draw(cx);
    assert_eq!(directories(&server), 2);
    for selector in ["guest-browser", "guest-banner", "guest-join", "guest-message-88",
                     "sidebar-channel-911", "guild-join-requirements", "discovery-appeal"] {
        assert!(cx.debug_bounds(selector).is_none(), "unexpected {selector} after revocation");
    }
    view.update(cx, |home, _| {
        assert!(!home.has_server_preview() && home.discovery_check_open());
        assert!(home.discovery_sidebar_guild().is_none());
    });
    assert!(cx.debug_bounds("guest-back").is_some());
    click(cx, "guest-retry");
    assert_eq!(directories(&server), 3);
    assert!(cx.debug_bounds("guest-message-88").is_some());
    assert!(cx.debug_bounds("guest-message-80").is_none());
    assert!(cx.debug_bounds("guest-access-state").is_none());
    assert_public_requests(&server);
}

#[gpui::test]
fn discover_guest_invite_only_shows_no_join_or_history(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| {
        if path == CHANNELS {
            (
                "200 OK",
                json!({"guild":{"id":GUILD,"name":"Private","member_count":3,"join_type":1},"channels":[{"id":"910","name":"should be hidden"}]}),
            )
        } else {
            visitor_response(path)
        }
    });
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |home, cx| home.open_discover_by_user(cx));
    draw(cx);
    view.update(cx, |home, cx| {
        home.discover.as_mut().unwrap().guilds = Fetch::Ready(vec![crate::rest::types::discovery::DiscoveryGuild {
            id: GUILD.into(),
            name: "Private".into(),
            ..Default::default()
        }]);
        home.discover_open_guild(GUILD.into(), cx);
    });
    draw(cx);
    assert!(cx.debug_bounds("guest-browser").is_some());
    assert!(cx.debug_bounds("guest-join").is_none());
    assert!(cx.debug_bounds("server-header-surface").is_some());
    assert!(cx.debug_bounds("guest-composer-restricted").is_none());
    assert!(cx.debug_bounds("sidebar-channel-910").is_none());
    assert!(server.saw(CHANNELS) && !server.saw(FIRST) && !server.saw(JOIN));
    view.update(cx, |home, cx| home.nav_step(false, cx));
    draw(cx);
    view.update(cx, |home, _| {
        assert!(home.discover.is_some() && !home.has_discovery_guest())
    });
}

#[gpui::test]
fn discover_guest_direct_join_exits_read_only_mode(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| match path {
        JOIN => ("200 OK", json!({"message":"joined"})),
        "/api/v1/guilds/901/channels" => ("200 OK", json!([])),
        _ => visitor_response(path),
    });
    let (view, cx) = fixture(cx, &server);
    open(&view, cx);
    assert!(!server.saw(JOIN));
    click(cx, "guest-join");
    assert!(server.saw(JOIN));
    view.update(cx, |home, _| {
        assert!(!home.has_discovery_guest());
        let index = home.server.as_ref().expect("joined guild").guild;
        assert_eq!(home.data().unwrap().guilds[index].id, GUILD);
    });
}
