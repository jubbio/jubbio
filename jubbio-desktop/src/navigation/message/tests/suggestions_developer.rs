//! Developer settings in the real HomeView, with a loopback-only session and GPUI test window.
use super::*;
use crate::user_settings::Tab;

const APPS: &str = "/api/v1/applications?page=1&limit=25";
const INBOX: &str = "/api/v1/applications/transfers";
const TEAM: &str = "/api/v1/applications/501/team";
const REPLY: &str = "/api/v1/applications/503/transfer/respond";

fn server() -> MockServer {
    let mut replied = false;
    MockServer::with_response(move |path| {
        let data = match path {
            APPS => json!({"pagination":{"current_page":1,"has_next":false},"applications":[
                {"id":"501","name":"Studio","is_owner":true},
                {"id":"502","name":"Shared","is_owner":false}
            ]}),
            INBOX if !replied => json!({"transfers":[{
                "application_id":"503","sender_id":"991","sender":"demo","name":"Transfer",
                "offer_id":"e304e57f-5b34-4272-879f-9da50ccaf205","expires_at":"2099-01-01T00:00:00Z"
            }]}),
            INBOX => json!({"transfers":[]}),
            TEAM => json!({"editable":true,"can_verify":true,"offer":null,
                "members":[{"user_id":"991","username":"demo","settings":true,"publishing":false,"commands":false}]}),
            REPLY => {
                replied = true;
                json!({"success":true})
            }
            _ => return response(path),
        };
        ("200 OK", data)
    })
}

fn redraw(cx: &mut VisualTestContext) {
    for _ in 0..2 {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear();
        });
    }
}
fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let button = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("Missing control: {selector}"));
    cx.simulate_click(button.center(), Modifiers::none());
    redraw(cx);
}
fn enter(cx: &mut VisualTestContext, selector: &'static str, value: &str) {
    click(cx, selector);
    cx.simulate_input(value);
    redraw(cx);
}
fn developer<'a>(cx: &'a mut TestAppContext, server: &MockServer) -> (Entity<HomeView>, &'a mut VisualTestContext) {
    let (view, cx) = fixture(cx, server);
    cx.simulate_resize(size(px(1400.), px(2500.)));
    view.update(cx, |this, cx| {
        this.realtime.status = crate::gateway::ConnectionStatus::Connected;
        this.open_settings(cx);
        this.settings_select_tab(Tab::Developer, cx);
        // Provide an inert desktop preference before the first layout can inspect the OS.
        let prefs = &mut this.settings.as_mut().unwrap().developer;
        prefs.auto_launch = Some(false);
        prefs.developer_mode = true;
        cx.notify();
    });
    redraw(cx);
    (view, cx)
}
fn hits(server: &MockServer, path: &str) -> usize {
    server
        .requests
        .lock()
        .unwrap()
        .iter()
        .filter(|p| p.as_str() == path)
        .count()
}

#[gpui::test]
fn developer_docs_use_only_fixed_links_without_calling_bot_endpoints(cx: &mut TestAppContext) {
    let server = server();
    let (view, cx) = developer(cx, &server);
    assert!(cx.debug_bounds("developer-portal").is_none());
    assert!(cx.debug_bounds("developer-channel-docs").is_none());
    assert!(!server.saw(APPS));
    view.update(cx, |this, cx| {
        this.settings.as_mut().unwrap().developer.developer_mode = false;
        cx.notify();
    });
    redraw(cx);
    assert!(cx.debug_bounds("dev-index").is_none());
    view.update(cx, |this, cx| {
        this.settings.as_mut().unwrap().developer.developer_mode = true;
        cx.notify();
    });
    redraw(cx);
    click(cx, "dev-index");
    let requests = hits(&server, APPS);
    click(cx, "developer-channel-docs");
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://jubbio.com/dev/docs/bot-api/channels")
    );
    click(cx, "developer-portal");
    assert_eq!(cx.opened_url().as_deref(), Some("https://jubbio.com/dev/applications"));
    assert_eq!(hits(&server, APPS), requests);
    click(cx, "dev-close");
    assert!(cx.debug_bounds("developer-portal").is_none());
    assert!(cx.debug_bounds("dev-index").is_some());
    assert!(!server
        .requests
        .lock()
        .unwrap()
        .iter()
        .any(|path| path.starts_with("/api/v1/bot/")));
}

#[gpui::test]
fn review_is_distinct_from_accepting_and_declining_refreshes_the_inbox(cx: &mut TestAppContext) {
    let server = server();
    let (_view, cx) = developer(cx, &server);
    click(cx, "dev-index");
    assert!(cx.debug_bounds("dev-team-502").is_none());
    click(cx, "offer-review-503");
    assert!(cx.debug_bounds("dev-confirm").is_some());
    click(cx, "dev-cancel");
    assert!(!server.saw(REPLY));
    click(cx, "offer-decline-503");
    assert!(!server.saw(REPLY));
    click(cx, "dev-confirm");
    assert_eq!(hits(&server, REPLY), 1);
    assert!(cx.debug_bounds("offer-review-503").is_none());
    assert!(cx.debug_bounds("dev-team-501").is_some());
}

#[gpui::test]
fn cancelling_permissions_does_not_send_and_changing_tabs_discards_the_form(cx: &mut TestAppContext) {
    let server = server();
    let (view, cx) = developer(cx, &server);
    click(cx, "dev-index");
    click(cx, "dev-team-501");
    click(cx, "dev-edit-991");
    click(cx, "dev-right-1");
    click(cx, "dev-grant");
    click(cx, "dev-cancel");
    assert_eq!(hits(&server, TEAM), 1);
    click(cx, "dev-remove-991");
    assert!(cx.debug_bounds("dev-confirm").is_some());
    view.update(cx, |this, cx| {
        this.settings_select_tab(Tab::Connections, cx);
        assert!(this.settings.as_ref().unwrap().developer_actions.is_none());
    });
    redraw(cx);
    assert_eq!(hits(&server, TEAM), 1);
    assert!(cx.debug_bounds("dev-confirm").is_none());
}

#[gpui::test]
fn a_conflicting_transfer_keeps_the_first_recipient_and_requires_fresh_consent(cx: &mut TestAppContext) {
    const OFFER: &str = "/api/v1/applications/501/transfer";
    const WITHDRAW: &str = "/api/v1/applications/501/transfer/respond";
    const FACTOR: &str = "/api/v1/auth/2fa/status";
    const INITIAL: &str = "38067eef-d90f-4ab7-aed8-8f07ba0dc181";
    let mut active = false;
    let server = MockServer::with_request(move |path, body| {
        let data = match path {
            APPS => json!({"pagination":{"current_page":1,"has_next":false},
                "applications":[{"id":"501","name":"Studio","is_owner":true}]}),
            INBOX => json!({"transfers":[]}),
            TEAM => {
                let offer = if active {
                    json!({"offer_id":INITIAL,"recipient_id":"992","username":"first","expires_at":"2099-01-01T00:00:00Z"})
                } else {
                    Value::Null
                };
                json!({"editable":true,"can_verify":false,"offer":offer,"members":[]})
            }
            FACTOR => json!({"enabled":true,"method":"totp"}),
            OFFER
                if body["user_id"] == "993" && body["password"] == "test-only" && body["twoFactorCode"] == "123456" =>
            {
                // The other device's offer won between the initial read and submission.
                active = true;
                return ("409 Conflict", json!({}));
            }
            WITHDRAW if active && body == json!({"offer_id":INITIAL,"action":"cancel"}) => {
                active = false;
                json!({"success":true})
            }
            OFFER | WITHDRAW => return ("400 Bad Request", json!({})),
            _ => return response(path),
        };
        ("200 OK", data)
    });
    let (_view, cx) = developer(cx, &server);
    click(cx, "dev-index");
    assert!(server.saw(APPS) && server.saw(INBOX), "developer list requests did not complete");
    click(cx, "dev-team-501");
    enter(cx, "dev-recipient", "993");
    click(cx, "dev-offer");
    enter(cx, "dev-transfer-password", "test-only");
    enter(cx, "dev-transfer-code", "123456");
    click(cx, "dev-confirm");
    assert!(!server.saw(OFFER));
    click(cx, "dev-transfer-consent");
    click(cx, "dev-confirm");
    assert_eq!(hits(&server, OFFER), 1);
    assert_eq!(hits(&server, TEAM), 2);
    assert!(cx.debug_bounds("dev-transfer-changed").is_some());
    assert!(cx.debug_bounds("dev-outgoing-992").is_some());
    for old in [
        "dev-confirm",
        "dev-recipient",
        "dev-transfer-password",
        "dev-transfer-code",
        "dev-transfer-consent",
        "dev-offer",
    ] {
        assert!(cx.debug_bounds(old).is_none(), "old form still visible: {old}");
    }
    click(cx, "dev-withdraw");
    assert!(!server.saw(WITHDRAW));
    click(cx, "dev-cancel");
    assert!(cx.debug_bounds("dev-outgoing-992").is_some());
    click(cx, "dev-withdraw");
    click(cx, "dev-confirm");
    assert_eq!(hits(&server, WITHDRAW), 1);
    assert_eq!(hits(&server, TEAM), 3);
    assert!(cx.debug_bounds("dev-outgoing-992").is_none());
    // Neither the old target nor the challenge can be reused for another transfer.
    click(cx, "dev-offer");
    assert_eq!(hits(&server, FACTOR), 1);
    enter(cx, "dev-recipient", "993");
    click(cx, "dev-offer");
    assert_eq!(hits(&server, FACTOR), 2);
    click(cx, "dev-confirm");
    assert!(cx.debug_bounds("dev-transfer-password").is_some());
    assert_eq!(hits(&server, OFFER), 1);
}

#[gpui::test]
fn bot_verification_and_install_destinations_use_separate_owner_actions(cx: &mut TestAppContext) {
    const VERIFY: &str = "/api/v1/applications/501/verification";
    const TARGETS: &str = "/api/v1/bot-installations/501";
    let mut submitted = false;
    let server = MockServer::with_request(move |path, body| {
        let data = match path {
            APPS => json!({"pagination":{"current_page":1,"has_next":false},
                "applications":[{"id":"501","name":"Studio","is_owner":true}]}),
            INBOX => json!({"transfers":[]}),
            TEAM => json!({"editable":true,"can_verify":true,"offer":null,"members":[],
                "verification":if submitted { json!({"status":"pending","reason":null}) } else { Value::Null }}),
            TARGETS if body.get("personal").is_none() => json!({"application_id":"501",
                "targets":{"guild":true,"group_dm":false,"personal":false}}),
            TARGETS if body == json!({"guild":true,"group_dm":false,"personal":true}) => Value::Null,
            VERIFY if body == json!({"explanation":"Team test bot"}) => {
                submitted = true;
                json!({"status":"pending"})
            }
            TARGETS | VERIFY => return ("400 Bad Request", json!({})),
            _ => return response(path),
        };
        ("200 OK", data)
    });
    let (_view, cx) = developer(cx, &server);
    click(cx, "dev-index");
    assert!(server.saw(APPS) && server.saw(INBOX), "developer list requests did not complete");
    click(cx, "dev-team-501");
    click(cx, "dev-targets-load");
    click(cx, "dev-targets-save");
    assert_eq!(hits(&server, TARGETS), 1);
    click(cx, "dev-target-2");
    click(cx, "dev-targets-save");
    assert_eq!(hits(&server, TARGETS), 2);
    click(cx, "dev-verification-submit");
    assert!(!server.saw(VERIFY));
    enter(cx, "dev-verification-brief", "Team test bot");
    click(cx, "dev-verification-submit");
    assert_eq!(hits(&server, VERIFY), 1);
    assert!(cx.debug_bounds("dev-verification-status").is_some());
    assert!(cx.debug_bounds("dev-verification-brief").is_none());
}
