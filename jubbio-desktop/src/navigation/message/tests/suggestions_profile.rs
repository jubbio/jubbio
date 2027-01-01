//! Exercise the real HomeView, controls and session-scoped loaders with the loopback fixture.
use super::*;
use crate::user_settings::Tab;

mod rewards_layout;

fn paint(cx: &mut VisualTestContext) {
    // First paint can enqueue work such as a newly opened page's data request.
    for _ in 0..2 {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear();
        });
    }
}

fn click(cx: &mut VisualTestContext, id: &'static str) {
    let control = cx.debug_bounds(id).unwrap_or_else(|| panic!("Missing control: {id}"));
    cx.simulate_click(control.center(), Modifiers::none());
    paint(cx);
}

fn settings(view: &Entity<HomeView>, cx: &mut VisualTestContext, tab: Tab) {
    // Keep both the settings page and the controls below its first section in the viewport.
    cx.simulate_resize(size(px(1360.), px(2400.)));
    view.update(cx, |this, cx| {
        this.open_settings(cx);
        this.settings_select_tab(tab, cx);
    });
    paint(cx);
    view.update(cx, |this, _| {
        assert!(this.settings.as_ref().is_some_and(|s| s.active == tab))
    });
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
fn profile_modal_puts_manual_links_in_the_accounts_column(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| {
        if path.ends_with("/profile-card") {
            return ("200 OK", json!({"joined":"2024-03-07","links":[
                {"provider":"instagram","url":"https://www.instagram.com/deniz/"},
                {"provider":"website","url":"https://hidden.example.org","visible":false}
            ]}));
        }
        if path.contains("/connections/user/") {
            return ("200 OK",json!([]));
        }
        response(path)
    });
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |this, cx| {
        let user = this.data().unwrap().me.id;
        this.realtime.snapshot_ready = true;
        this.open_profile_modal_for(user, false, true, cx);
    });
    paint(cx);
    let row = cx.debug_bounds("pm-profile-link-0").expect("public URL without OAuth accounts");
    assert!(row.origin.x > px(640.0), "the link belongs in the right column");
    assert!(cx.debug_bounds("pm-profile-link-1").is_none());
    click(cx, "pm-profile-link-0");
    view.update(cx, |this, _| {
        assert_eq!(this.pending_external_url.as_ref().map(|url| url.as_str()), Some("https://www.instagram.com/deniz/"));
    });
}

#[gpui::test]
fn connections_keep_edits_local_until_saved_even_when_provider_discovery_fails(cx: &mut TestAppContext) {
    const SHARING: &str = "/api/v1/auth/me/sharing";
    const REVIEW: &str = "/api/v1/auth/me/profile-review/identity";
    let mut version = 0;
    let server = MockServer::with_response(move |path| {
        if path != SHARING {
            return response(path);
        }
        version += 1;
        let links = if version == 1 {
            json!([{"provider":"website","url":"https://example.org/profile","visible":false}])
        } else {
            json!([])
        };
        (
            "200 OK",
            json!({"revision":version,"links":links,"reviews":[],"eligible":true,
            "restricted":false,"history":false,"lastSeen":false}),
        )
    });
    let (view, cx) = fixture(cx, &server);
    settings(&view, cx, Tab::Connections);
    assert!(cx.debug_bounds("sharing-add").is_some());
    assert!(cx.debug_bounds("sharing-manage-0").is_some());
    assert!(cx.debug_bounds("sharing-criteria-text").is_none());
    click(cx, "sharing-criteria");
    assert!(cx.debug_bounds("sharing-criteria-text").is_some());
    click(cx, "sharing-criteria");
    assert!(cx.debug_bounds("sharing-criteria-text").is_none());
    click(cx, "sharing-manage-0");
    assert!(cx.debug_bounds("sharing-remove").is_some());
    click(cx, "sharing-remove");
    assert_eq!(hits(&server, SHARING), 1, "a draft must not write");
    click(cx, "sharing-confirm-remove");
    assert_eq!(hits(&server, SHARING), 2);
    assert!(cx.debug_bounds("sharing-manage-0").is_none());
    assert!(cx.debug_bounds("sharing-reload").is_none());
    assert!(cx.debug_bounds("setting-panel-save-bar").is_none(), "an unchanged form has nothing to save");
    view.update(cx, |this, cx| {
        this.toggle_identity_consent(cx);
        this.send_identity_review(cx);
    });
    paint(cx);
    assert!(
        !server.saw(REVIEW),
        "consent without a proof link cannot submit a review"
    );
}

const PROFILE_SHARING: &str = "/api/v1/auth/me/sharing";
const FIRST_REVIEW: &str = "/api/v1/auth/me/profile-review/identity?id=10000000-0000-4000-8000-000000000001";
const REPLACEMENT_REVIEW: &str = "/api/v1/auth/me/profile-review/identity?id=10000000-0000-4000-8000-000000000002";
const DOMAIN_REVIEW: &str = "/api/v1/auth/me/profile-review/domain?id=10000000-0000-4000-8000-000000000003";

fn review_form(version: u64) -> Value {
    let mut reviews = vec![];
    if version < 3 {
        reviews.push(
            json!({"kind":"identity","state":"pending","url":"https://example.org/identity",
            "id":format!("10000000-0000-4000-8000-{version:012}")}),
        );
    }
    if version < 4 {
        reviews.push(json!({"kind":"domain","state":"approved","url":"https://example.org/",
            "id":"10000000-0000-4000-8000-000000000003"}));
    }
    json!({"revision":version,"links":[{"provider":"website","url":"https://example.org/","visible":true}],
        "reviews":reviews,"eligible":true,"restricted":false,"history":false,"lastSeen":false})
}

#[gpui::test]
fn a_conflicting_review_refetches_without_withdrawing_the_replacement(cx: &mut TestAppContext) {
    let mut version = 1;
    let server = MockServer::with_response(move |path| match path {
        PROFILE_SHARING => ("200 OK", review_form(version)),
        FIRST_REVIEW => {
            version = 2;
            ("409 Conflict", json!({}))
        }
        REPLACEMENT_REVIEW => {
            version = 3;
            ("200 OK", review_form(version))
        }
        DOMAIN_REVIEW => ("200 OK", review_form(4)),
        _ => response(path),
    });
    let (view, cx) = fixture(cx, &server);
    settings(&view, cx, Tab::Connections);
    click(cx, "identity-review");
    assert_eq!(hits(&server, FIRST_REVIEW), 1);
    assert_eq!(hits(&server, PROFILE_SHARING), 2);
    assert!(!server.saw(REPLACEMENT_REVIEW));
    assert!(!server.saw(DOMAIN_REVIEW));
    click(cx, "identity-review");
    assert_eq!(hits(&server, REPLACEMENT_REVIEW), 1);
    click(cx, "sharing-review");
    assert_eq!(hits(&server, DOMAIN_REVIEW), 1);
    assert!(!server.saw("/api/v1/auth/me/profile-review/domain"));
    assert!(!server.saw("/api/v1/auth/me/profile-review/identity"));
}

#[gpui::test]
fn failed_refresh_and_missing_review_ids_do_not_leave_withdrawal_enabled(cx: &mut TestAppContext) {
    let mut reads = 0;
    let server = MockServer::with_response(move |path| {
        if path != PROFILE_SHARING {
            return response(path);
        }
        reads += 1;
        match reads {
            1 => ("200 OK", review_form(1)),
            2 => ("503 Service Unavailable", json!({})),
            _ => {
                let mut form = review_form(2);
                form["reviews"][0]["id"] = Value::Null;
                form["reviews"][1]["id"] = json!("invalid");
                ("200 OK", form)
            }
        }
    });
    let (view, cx) = fixture(cx, &server);
    settings(&view, cx, Tab::Connections);
    assert!(cx.debug_bounds("identity-review").is_some());
    view.update(cx, |this, cx| this.load_profile_sharing(cx));
    paint(cx);
    assert!(cx.debug_bounds("identity-review").is_none());
    assert!(cx.debug_bounds("sharing-review").is_none());
    view.update(cx, |this, cx| this.send_identity_review(cx));
    click(cx, "sharing-reload");
    click(cx, "identity-review");
    click(cx, "sharing-review");
    assert!(!server
        .requests
        .lock()
        .unwrap()
        .iter()
        .any(|path| path.starts_with("/api/v1/auth/me/profile-review/")));
}

#[gpui::test]
fn a_response_from_the_previous_connections_tab_cannot_restore_a_review(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| match path {
        PROFILE_SHARING => ("200 OK", review_form(1)),
        _ => response(path),
    });
    let (view, cx) = fixture(cx, &server);
    settings(&view, cx, Tab::Connections);
    view.update(cx, |this, cx| {
        this.load_profile_sharing(cx);
        this.settings_select_tab(Tab::Privacy, cx);
    });
    paint(cx);
    view.update(cx, |this, cx| this.send_identity_review(cx));
    paint(cx);
    assert_eq!(hits(&server, PROFILE_SHARING), 2);
    assert!(!server.saw(FIRST_REVIEW));
    view.update(cx, |this, cx| this.settings_select_tab(Tab::Connections, cx));
    paint(cx);
    assert_eq!(hits(&server, PROFILE_SHARING), 3);
    assert!(cx.debug_bounds("identity-review").is_some());
}

fn private_settings_response(path: &str) -> (&'static str, Value) {
    match path {
        "/api/v1/auth/privacy-settings" => ("200 OK", json!({"privacySettings":{}})),
        "/api/v1/auth/me/family" => (
            "200 OK",
            json!({"role":"parent","links":[
                {"childId":991,"name":"fixture","confirmed":true,"restrictDM":true,"hideActivity":true}
            ]}),
        ),
        _ if path.starts_with("/api/v1/auth/me/year-summary?year=") => {
            let year = path.split_once('=').unwrap().1.parse::<i32>().unwrap();
            (
                "200 OK",
                json!({"year":year,"messages":25,"reactions":3,"activeDays":2}),
            )
        }
        _ if path.starts_with("/api/v1/guild-event-summary?year=") => ("503 Service Unavailable", json!({})),
        _ => response(path),
    }
}

#[gpui::test]
fn blocked_page_shows_my_appeals_without_opening_a_dialog(cx: &mut TestAppContext) {
    const LIST: &str = "/api/v1/guild-bans";
    let server = MockServer::with_response(|path| match path {
        LIST => ("200 OK", json!({"appeals": []})),
        _ => private_settings_response(path),
    });
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |this, _| {
        this.realtime.snapshot_ready = true;
        this.realtime.error = None;
    });
    settings(&view, cx, Tab::BlockedUsers);
    paint(cx);
    assert!(cx.debug_bounds("my-guild-appeals").is_some());
    assert!(cx.debug_bounds("my-guild-appeals-empty").is_some());
    assert_eq!(hits(&server, LIST), 1);
}

#[gpui::test]
fn my_appeals_grow_with_the_list_and_only_the_settings_page_scrolls(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| match path {
        "/api/v1/guild-bans" => {
            let rows: Vec<_> = (0..8).map(|i| json!({"id":"0","guild_id":(8800 + i).to_string(),"guild_name":"Studio",
                "user_id":1,"active":true,"decision":"","reply":"","reason":""})).collect();
            ("200 OK", json!({ "appeals": rows }))
        }
        _ => private_settings_response(path),
    });
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |this, _| {
        this.realtime.snapshot_ready = true;
        this.realtime.error = None;
    });
    settings(&view, cx, Tab::BlockedUsers);
    paint(cx);
    let panel = cx.debug_bounds("my-guild-appeals").unwrap();
    let last = cx.debug_bounds("my-appeal-submit-8807").unwrap();
    assert!(panel.size.height > px(8. * 120.), "no inner height limit: {panel:?}");
    assert!(last.bottom() <= panel.bottom());
    view.update(cx, |this, _| {
        let scroll = &this.settings.as_ref().unwrap().content_scroll;
        assert!(scroll.max_offset().height > px(0.), "the page itself scrolls");
    });
}

#[gpui::test]
fn blocked_groups_load_on_tab_selection_and_require_confirmation_before_removal(cx: &mut TestAppContext) {
    const LIST: &str = "/api/v1/users/@me/blocked-groups";
    const REMOVE: &str = "/api/v1/users/@me/blocked-groups/1234567890";
    let mut attempts = 0;
    let server = MockServer::with_response(move |path| match path {
        LIST => {
            attempts += 1;
            if attempts == 1 {
                ("503 Service Unavailable", json!({}))
            } else {
                ("200 OK", json!([{"channel_id":"1234567890","name":"","icon":""}]))
            }
        }
        REMOVE => ("204 No Content", Value::Null),
        _ => private_settings_response(path),
    });
    let (view, cx) = fixture(cx, &server);
    settings(&view, cx, Tab::BlockedUsers);
    let select = |cx: &mut VisualTestContext, groups: bool| {
        let tabs = cx.debug_bounds("blocked-tabs").unwrap();
        let x = tabs.left() + tabs.size.width * if groups { 0.75 } else { 0.25 };
        cx.simulate_click(gpui::point(x, tabs.center().y), Modifiers::none());
        paint(cx);
    };
    assert!(!server.saw(LIST));
    select(cx, true);
    click(cx, "blocked-groups-retry");
    click(cx, "blocked-search");
    cx.simulate_input("xyz");
    paint(cx);
    assert!(cx.debug_bounds("blocked-group-unblock-1234567890").is_none());
    click(cx, "blocked-show-all");
    assert!(cx.debug_bounds("blocked-group-unblock-1234567890").is_some());
    click(cx, "blocked-search");
    cx.simulate_input("xyz");
    paint(cx);
    select(cx, false);
    assert!(cx.debug_bounds("blocked-search-clear").is_none());
    select(cx, true);
    assert!(cx.debug_bounds("blocked-search-clear").is_none());
    click(cx, "blocked-group-unblock-1234567890");
    view.update(cx, |view, cx| assert!(view.settings_escape(cx)));
    paint(cx);
    assert!(!server.saw(REMOVE));
    assert!(cx.debug_bounds("blocked-group-confirm-confirm").is_none());
    click(cx, "blocked-group-unblock-1234567890");
    click(cx, "blocked-group-confirm-confirm");
    assert!(cx.debug_bounds("blocked-groups-empty").is_some());
    assert_eq!((hits(&server, LIST), hits(&server, REMOVE)), (3, 1));
    view.update(cx, |view, _| assert!(!view.settings.as_ref().unwrap().dirty));
}

const ACCOUNTS_UNREAD: &str = "/api/v1/auth/accounts/unread/desktop";
static UNREAD_FAILS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[gpui::test]
fn account_menu_shows_live_totals_only_while_open(cx: &mut TestAppContext) {
    use std::sync::atomic::Ordering::SeqCst;
    let server = MockServer::with_response(|path| match path {
        ACCOUNTS_UNREAD if UNREAD_FAILS.load(SeqCst) => ("503 Service Unavailable", json!({})),
        // An unlisted account in the answer is never counted.
        ACCOUNTS_UNREAD => ("200 OK", json!({"counts":{"42":13,"43":0,"77":5}})),
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    paint(cx);
    // Like a visible browser tab, the window does not need the focus.
    cx.update(|window, _| assert!(!window.is_window_active()));
    assert_eq!(hits(&server, ACCOUNTS_UNREAD), 0);
    view.update(cx, |this, cx| {
        this.bench_account_switcher(cx);
        cx.notify();
    });
    paint(cx);
    paint(cx);
    assert_eq!(hits(&server, ACCOUNTS_UNREAD), 1, "redrawing does not ask again");
    for (id, shown) in [("account-unread-total", true), ("account-unread-42", true), ("account-unread-43", false)] {
        assert_eq!(cx.debug_bounds(id).is_some(), shown, "{id}");
    }
    UNREAD_FAILS.store(true, SeqCst);
    cx.executor().advance_clock(std::time::Duration::from_secs(31));
    paint(cx);
    assert_eq!(hits(&server, ACCOUNTS_UNREAD), 2);
    assert!(cx.debug_bounds("account-unread-total").is_none());
    UNREAD_FAILS.store(false, SeqCst);
    view.update(cx, |this, cx| {
        this.menu_open = false;
        cx.notify();
    });
    paint(cx);
    cx.executor().advance_clock(std::time::Duration::from_secs(65));
    paint(cx);
    assert_eq!(hits(&server, ACCOUNTS_UNREAD), 2, "a closed menu stays quiet");
    view.update(cx, |this, cx| {
        this.menu_open = true;
        cx.notify();
    });
    paint(cx);
    assert_eq!(hits(&server, ACCOUNTS_UNREAD), 3);
    assert!(cx.debug_bounds("account-unread-42").is_some());
}

const OFFERS: &str = "/api/v1/auth/me/reward-offers";

fn offer_server(product: &'static str, price: i64, quantity: i64) -> MockServer {
    let mut claimed = false;
    MockServer::with_request(move |path, body| {
        if path == "/api/v1/auth/referrals" {
            return ("200 OK", json!({"balance": 500}));
        }
        if path != OFFERS {
            return private_settings_response(path);
        }
        let today = chrono::Utc::now().date_naive().to_string();
        if !body.is_null() {
            assert!(!claimed, "a reward must be submitted only once");
            assert_eq!(body["product"], product);
            assert_eq!(body["period"], if product == "fuel" { today.as_str() } else { "once" });
            assert_eq!(body["cost"], price);
            assert_eq!(body["quantity"], quantity);
            assert_eq!(body["confirm"], true);
            assert_eq!(body["requestId"].as_str().unwrap().len(), 36);
            claimed = true;
            return ("200 OK", json!({"product":product, "receipt":"10000000-0000-4000-8000-000000000001"}));
        }
        let redeemed = |name| claimed && name == product;
        ("200 OK", json!({"balance":500,"offers":[
            {"product":"badge","period":"once","cost":100,"stock":10,"quantity":1,
                "progress":1,"target":1,"ready":true,"claimed":redeemed("badge"),"pending":false},
            {"product":"fuel","period":today,"cost":50,"stock":0,"quantity":2,
                "progress":1,"target":1,"ready":true,"claimed":redeemed("fuel"),"pending":redeemed("fuel")},
            {"product":"daily-streak","period":today,"cost":0,"stock":0,"quantity":5,
                "progress":2,"target":3,"ready":false,"claimed":false,"pending":false},
            {"product":"trial","period":"once","cost":0,"stock":0,"quantity":3,
                "progress":1,"target":1,"ready":true,"claimed":redeemed("trial"),"pending":false}
        ]}))
    })
}

fn show_rewards(cx: &mut TestAppContext, server: &MockServer, run: impl FnOnce(&mut VisualTestContext)) {
    let (view, cx) = fixture(cx, server);
    cx.simulate_resize(size(px(1360.), px(1800.)));
    view.update(cx, |this, cx| {
        this.open_tasks(cx);
        // The web lists the offers with the daily tasks, not in the reward shop.
        this.tasks.as_mut().unwrap().tab = crate::tasks::Tab::Tasks;
    });
    paint(cx);
    assert!(cx.debug_bounds("reward-card-trial").is_none());
    run(cx);
}

#[gpui::test]
fn badge_confirmation_and_cancel_preserve_the_live_price_and_require_two_steps(cx: &mut TestAppContext) {
    let server = offer_server("badge", 100, 1);
    show_rewards(cx, &server, |cx| {
        let badge = cx.debug_bounds("reward-card-badge").unwrap();
        let fuel = cx.debug_bounds("reward-card-fuel").unwrap();
        assert_eq!(badge.origin.y, fuel.origin.y);
        assert!(badge.origin.x != fuel.origin.x);
        click(cx, "reward-select-badge");
        click(cx, "reward-cancel-badge");
        assert!(cx.debug_bounds("reward-confirm-badge").is_none());
        click(cx, "reward-select-badge");
        assert_eq!(hits(&server, OFFERS), 1);
        click(cx, "reward-confirm-badge");
        assert_eq!(hits(&server, OFFERS), 3);
        assert!(cx.debug_bounds("reward-select-badge").is_none());
    });
}

#[gpui::test]
fn daily_progress_stays_locked_and_confirmed_fuel_becomes_pending(cx: &mut TestAppContext) {
    let server = offer_server("fuel", 50, 2);
    show_rewards(cx, &server, |cx| {
        click(cx, "reward-select-daily-streak");
        assert!(cx.debug_bounds("reward-confirm-daily-streak").is_none());
        click(cx, "reward-select-fuel");
        assert_eq!(hits(&server, OFFERS), 1);
        click(cx, "reward-confirm-fuel");
        assert_eq!(hits(&server, OFFERS), 3);
        assert!(cx.debug_bounds("reward-select-fuel").is_none());
        assert!(cx.debug_bounds("reward-card-fuel").is_some());
        cx.simulate_resize(size(px(620.), px(1800.)));
        paint(cx);
        assert!(cx.debug_bounds("reward-card-badge").unwrap().origin.y <
            cx.debug_bounds("reward-card-fuel").unwrap().origin.y);
    });
}

#[gpui::test]
fn nexus_trial_is_isolated_from_task_offers_and_requires_explicit_confirmation(cx: &mut TestAppContext) {
    let server = offer_server("trial", 0, 3);
    let (view, cx) = fixture(cx, &server);
    settings(&view, cx, Tab::Subscription);
    assert!(cx.debug_bounds("reward-card-badge").is_none());
    click(cx, "reward-select-trial");
    assert_eq!(hits(&server, OFFERS), 1);
    click(cx, "reward-confirm-trial");
    assert_eq!(hits(&server, OFFERS), 3);
    assert!(cx.debug_bounds("reward-select-trial").is_none());
    assert!(!server.saw("/api/v1/auth/subscriptions/subscribe"));
}

#[gpui::test]
fn yearly_summary_opens_and_closes_without_losing_the_available_source(cx: &mut TestAppContext) {
    let server = MockServer::with_response(private_settings_response);
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    view.update(cx, |this, cx| {
        this.data_mut().unwrap().me.created_at = None;
        this.open_home_by_user(cx);
    });
    paint(cx);
    let stats = "/api/v1/auth/me/year-summary?year=2026";
    let events = "/api/v1/guild-event-summary?year=2026";
    assert!(!server.saw(stats) && !server.saw(events));
    click(cx, "year-watch");
    assert!(cx.debug_bounds("year-scene-Cover").is_some());
    assert!(cx.debug_bounds("year-partial").is_some());
    click(cx, "year-pause");
    click(cx, "year-next");
    assert!(cx.debug_bounds("year-scene-Messages").is_some());
    click(cx, "year-next");
    click(cx, "year-next");
    assert!(cx.debug_bounds("year-scene-Calendar").is_some());
    click(cx, "year-next");
    click(cx, "year-info");
    assert!(cx.debug_bounds("year-guide").is_some());
    click(cx, "year-replay");
    assert!(cx.debug_bounds("year-scene-Cover").is_some());
    click(cx, "year-close");
    assert!(cx.debug_bounds("year-story").is_none());
    assert_eq!((hits(&server, stats), hits(&server, events)), (1, 1));
}

#[gpui::test]
fn family_applies_the_server_snapshot_after_another_device_restricts_activity(cx: &mut TestAppContext) {
    const PATH: &str = "/api/v1/auth/me/family";
    let mut count = 0;
    let server = MockServer::with_response(move |path| {
        if path != PATH {
            return private_settings_response(path);
        }
        count += 1;
        // The initial display predates the activity change made on the phone.
        // The DM update returns the merged snapshot, including the phone's change.
        (
            "200 OK",
            json!({"role":"parent","links":[{
                "childId":991,"name":"fixture","confirmed":true,"restrictDM":count>1,"hideActivity":count>1
            }]}),
        )
    });
    let (view, cx) = fixture(cx, &server);
    settings(&view, cx, Tab::Family);
    assert!(cx.debug_bounds("family-dm-991-off").is_some());
    assert!(cx.debug_bounds("family-history-991-off").is_some());
    click(cx, "family-dm-991");
    assert_eq!(hits(&server, PATH), 2);
    assert!(cx.debug_bounds("family-dm-991-on").is_some());
    assert!(cx.debug_bounds("family-history-991-on").is_some());
}

#[gpui::test]
fn family_unlink_sends_one_confirmed_child_and_applies_the_empty_server_snapshot(cx: &mut TestAppContext) {
    const PATH: &str = "/api/v1/auth/me/family";
    let server = MockServer::with_request(|path, body| {
        if path == PATH && !body.is_null() {
            assert_eq!(body, json!({"action":"unlink","childId":991}));
            return ("200 OK", json!({"role":"parent","links":[]}));
        }
        private_settings_response(path)
    });
    let (view, cx) = fixture(cx, &server);
    settings(&view, cx, Tab::Family);
    click(cx, "family-remove-991");
    assert_eq!(hits(&server, PATH), 1);
    assert!(cx.debug_bounds("family-cancel-991").is_some());
    click(cx, "family-remove-991");
    assert_eq!(hits(&server, PATH), 2);
    assert!(cx.debug_bounds("family-remove-991").is_none());
    assert!(cx.debug_bounds("family-history-991").is_none());
    assert!(cx.debug_bounds("family-join").is_some());
}

#[gpui::test]
fn family_unlink_can_be_cancelled_and_controls_disappear_on_session_change(cx: &mut TestAppContext) {
    let server = MockServer::with_response(private_settings_response);
    let (view, cx) = fixture(cx, &server);
    settings(&view, cx, Tab::Family);
    assert!(cx.debug_bounds("family-dm-991").is_some());
    assert!(cx.debug_bounds("family-invite").is_none());
    click(cx, "family-remove-991");
    click(cx, "family-cancel-991");
    assert!(cx.debug_bounds("family-cancel-991").is_none());
    assert!(cx.debug_bounds("family-remove-991").is_some());
    assert_eq!(hits(&server, "/api/v1/auth/me/family"), 1);
    view.update(cx, |this, cx| {
        this.realtime.generation = this.realtime.generation.wrapping_add(1);
        cx.notify();
    });
    paint(cx);
    assert!(cx.debug_bounds("family-remove-991").is_none());
    assert!(cx.debug_bounds("family-dm-991").is_none());
}

#[path = "profile_parity.rs"]
mod profile_parity;
