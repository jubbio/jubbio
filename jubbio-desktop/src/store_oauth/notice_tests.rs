use super::*;
use crate::navigation::{suggestion_fixture, suggestion_response, SuggestionServer};
use gpui::{Modifiers, TestAppContext};
use serde_json::json;

#[gpui::test]
fn guild_approval_rechecks_policy_after_each_refusal_and_offers_security_only_when_needed(cx: &mut TestAppContext) {
    const TOOLS: &str = "/api/v1/guilds/10/tools";
    const STATUS: &str = "/api/v1/auth/2fa/status";
    let mut attempt = 0;
    let server = SuggestionServer::with_request(move |path, body| match path {
        path if path.starts_with("/api/v1/applications/oauth2/authorize/info?") => {
            ("200 OK", json!({"id":"501","name":"Atlas"}))
        }
        "/api/v1/guilds" | "/api/v1/guilds?" => (
            "200 OK",
            json!([{"id":"10","name":"Studio","permissions":"32","is_owner":false}]),
        ),
        "/api/v1/oauth2/authorize" if body["action"] == "approve" && body["guild_id"] == "10" => {
            attempt += 1;
            if attempt == 1 {
                (
                    "403 Forbidden",
                    json!({"error":"invalid_scope","message":"Scope rejected"}),
                )
            } else {
                (
                    "403 Forbidden",
                    json!({"error":"access_denied","error_description":"Not allowed"}),
                )
            }
        }
        TOOLS if attempt == 3 => ("503 Service Unavailable", json!({"message":"Unavailable"})),
        TOOLS => (
            "200 OK",
            json!({
                "owner":false, "settings":{"owner_installs_only":attempt == 2}, "management_requires_2fa":true
            }),
        ),
        STATUS => ("200 OK", json!({"enabled":false})),
        _ => suggestion_response(path),
    });
    let (view, cx) = suggestion_fixture(cx, &server);
    view.update(cx, |home, cx| home.open_oauth("501".into(), None, None, cx));
    cx.run_until_parked();
    assert!(!server.saw(TOOLS) && !server.saw(STATUS));
    view.update(cx, |home, _| home.store_oauth.as_mut().unwrap().selected = "10".into());
    for expected in [
        Failure::Message("Scope rejected".into()),
        Failure::Management(Issue::OwnerOnly),
        Failure::Management(Issue::Denied),
        Failure::Management(Issue::TwoFactor),
    ] {
        view.update(cx, |home, cx| {
            home.submit_store_oauth(true, cx);
            let state = home.store_oauth.as_ref().unwrap();
            assert!(state.pending.is_some() && state.error.is_none());
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear();
        });
        view.read_with(cx, |home, _| {
            let state = home.store_oauth.as_ref().unwrap();
            assert_eq!(state.error.as_ref(), Some(&expected));
            assert!(state.pending.is_none());
        });
        let managed = matches!(expected, Failure::Management(_));
        let two_factor = expected == Failure::Management(Issue::TwoFactor);
        assert_eq!(server.saw(TOOLS), managed);
        assert_eq!(server.saw(STATUS), two_factor);
        assert_eq!(cx.debug_bounds("oauth-install-issue").is_some(), managed);
        assert_eq!(cx.debug_bounds("oauth-open-security").is_some(), two_factor);
    }
    let button = cx.debug_bounds("oauth-open-security").unwrap();
    cx.simulate_click(button.center(), Modifiers::none());
    cx.run_until_parked();
    view.read_with(cx, |home, _| {
        assert!(home.store_oauth.is_none());
        assert!(home
            .settings
            .as_ref()
            .is_some_and(|settings| settings.active == Tab::Privacy));
    });
}
