use super::*;
use crate::navigation::{suggestion_fixture, suggestion_response, SuggestionServer};
use gpui::{Modifiers, TestAppContext, VisualTestContext};
use serde_json::json;

fn options() -> Value {
    json!({
        "application_id":"501", "bot_user_id":71, "name":"Atlas", "client_id":"atlas",
        "targets":{"guild":true,"group_dm":true,"personal":true}, "installed":false,
        "groups":[{"id":"701","name":"Studio"},{"id":"702","name":"Games"}]
    })
}

fn redraw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear();
    });
}

fn click(cx: &mut VisualTestContext, key: &'static str) {
    let bounds = cx.debug_bounds(key).unwrap_or_else(|| panic!("missing {key}"));
    cx.simulate_click(bounds.center(), Modifiers::none());
    redraw(cx);
}

#[test]
fn profiles_without_manageable_servers_keep_other_supported_destinations_visible() {
    let mut raw = options();
    raw["groups"] = json!([]);
    let options: Options = serde_json::from_value(raw).unwrap();
    let entries = options.bind("501", Some(vec![]), 3).unwrap().entries();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].action.as_ref(), "group");
    assert!(entries[0].disabled);
    assert_eq!(entries[0].description.as_ref(), label("botInstall.noGroups"));
    assert_eq!(entries[1].action.as_ref(), "personal");
    assert!(!entries[1].disabled);
}

#[gpui::test]
fn group_install_uses_live_options_rechecks_consent_and_retries_without_a_second_grant(cx: &mut TestAppContext) {
    const APP: &str = "/api/v1/bot-installations/501";
    const GROUP: &str = "/api/v1/dm/702/group/access";
    let mut first = true;
    let server = SuggestionServer::with_request(move |path, body| match path {
        APP => ("200 OK", options()),
        GROUP
            if body == json!({"action":"install","application_id":"501","user_id":71,"accept_history_access":true}) =>
        {
            if std::mem::take(&mut first) {
                ("503 Service Unavailable", json!({}))
            } else {
                ("200 OK", json!({"success":true}))
            }
        }
        GROUP => ("400 Bad Request", json!({})),
        _ => suggestion_response(path),
    });
    let (view, cx) = suggestion_fixture(cx, &server);
    cx.update(|window, cx| {
        view.update(cx, |home, cx| home.bot_install_menu("501".into(), None, window, cx));
    });
    redraw(cx);
    assert!(server.saw(APP));
    view.update(cx, |home, cx| {
        let Some(Owner::BotInstall(_, Some(options))) = home.open_menu.as_ref().map(|open| open.owner.clone()) else {
            panic!("installation options did not load");
        };
        let entries = options.entries();
        assert_eq!(
            entries.iter().map(|e| e.action.as_ref()).collect::<Vec<&str>>(),
            ["guild", "group", "personal"]
        );
        home.bot_install_picked(*options, "group", cx);
    });
    redraw(cx);
    click(cx, "install-group-701");
    click(cx, "bot-history-consent");
    view.read_with(cx, |home, _| assert!(home.bot_consent.as_ref().unwrap().enabled()));
    click(cx, "install-group-702");
    click(cx, "bot-consent-submit");
    assert!(!server.saw(GROUP));
    click(cx, "bot-history-consent");
    click(cx, "bot-consent-submit");
    assert!(server.saw(GROUP));
    assert!(cx.debug_bounds("bot-install-error").is_some());
    click(cx, "bot-consent-submit");
    assert!(cx.debug_bounds("bot-install-body").is_none());
}

#[gpui::test]
fn personal_and_remove_consent_have_no_history_switch_and_do_not_change_group_membership(cx: &mut TestAppContext) {
    const APP: &str = "/api/v1/bot-installations/501";
    let mut installed = false;
    let server = SuggestionServer::with_request(move |path, body| match path {
        APP if !installed && body == json!({"confirm":true}) => {
            installed = true;
            ("204 No Content", Value::Null)
        }
        APP if installed && body.is_null() => ("204 No Content", Value::Null),
        APP => ("400 Bad Request", json!({})),
        _ => suggestion_response(path),
    });
    let (view, cx) = suggestion_fixture(cx, &server);
    cx.simulate_resize(gpui::size(px(760.), px(750.)));
    for installed in [false, true] {
        view.update(cx, |home, cx| {
            let mut raw = options();
            raw["installed"] = json!(installed);
            let data: Options = serde_json::from_value(raw).unwrap();
            let bound = data.bind("501", None, home.realtime.generation).unwrap();
            home.bot_install_picked(bound, "personal", cx);
        });
        redraw(cx);
        let panel = cx.debug_bounds("bot-install-body").unwrap();
        assert!(panel.size.width <= px(420.));
        assert!(cx.debug_bounds("bot-history-consent").is_none());
        click(cx, "bot-consent-submit");
        assert!(cx.debug_bounds("bot-install-body").is_none());
        assert!(server.saw(APP));
    }
    assert!(!server.saw("/api/v1/dm/701/group/access"));
    assert!(!server.saw("/api/v1/dm/702/group/access"));
}
