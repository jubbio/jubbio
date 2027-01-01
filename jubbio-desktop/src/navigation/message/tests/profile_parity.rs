//! Profile review and responsive account interactions on the local mock server.
use super::*;

#[gpui::test]
fn profile_review_forms_are_exclusive_and_empty_proof_cannot_write(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| {
        if path == PROFILE_SHARING {
            return ("200 OK", review_form(4));
        }
        response(path)
    });
    let (view, cx) = fixture(cx, &server);
    settings(&view, cx, Tab::Connections);
    assert!(cx.debug_bounds("identity-review").is_none());
    assert!(cx.debug_bounds("sharing-review").is_none());
    click(cx, "sharing-review-open");
    assert!(cx.debug_bounds("sharing-review").is_some());
    click(cx, "identity-review-open");
    assert!(cx.debug_bounds("sharing-review").is_none());
    assert!(cx.debug_bounds("identity-review").is_some());
    view.update(cx, |this, cx| this.toggle_identity_consent(cx));
    click(cx, "identity-review");
    assert!(!server.saw("/api/v1/auth/me/profile-review/identity"));
    click(cx, "identity-review-open");
    assert!(cx.debug_bounds("identity-review").is_none());
    assert_eq!(hits(&server, PROFILE_SHARING), 1);
}

#[gpui::test]
fn profile_review_requires_email_and_account_eligibility(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| {
        if path == PROFILE_SHARING {
            let mut data = review_form(4);
            data["eligible"] = json!(false);
            data["domainEligible"] = json!(false);
            return ("200 OK", data);
        }
        response(path)
    });
    let (view, cx) = fixture(cx, &server);
    settings(&view, cx, Tab::Connections);
    assert!(cx.debug_bounds("sharing-criteria").is_some());
    for control in [
        "identity-review-open",
        "sharing-review-open",
        "sharing-review",
        "identity-review",
    ] {
        assert!(cx.debug_bounds(control).is_none());
    }
    view.update(cx, |this, cx| this.send_identity_review(cx));
    paint(cx);
    assert!(!server.saw("/api/v1/auth/me/profile-review/identity"));
}

#[gpui::test]
fn profile_accounts_stack_below_the_profile_on_narrow_windows(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| {
        if path.ends_with("/profile-card") {
            return (
                "200 OK",
                json!({"joined":"2024-02-18","links":[
                    {"provider":"instagram","url":"https://www.instagram.com/deniz/","visible":true},
                    {"provider":"website","url":"https://hidden.example.org/","visible":false}
                ]}),
            );
        }
        if path.contains("/connections/user/") {
            return ("200 OK", json!([]));
        }
        response(path)
    });
    let (view, cx) = fixture(cx, &server);
    cx.simulate_resize(size(px(390.), px(1280.)));
    view.update(cx, |this, cx| {
        let user = this.data().unwrap().me.id;
        this.realtime.snapshot_ready = true;
        this.open_profile_modal_for(user, false, true, cx);
    });
    paint(cx);
    let link = cx
        .debug_bounds("pm-profile-link-0")
        .expect("the public link is visible");
    assert!(link.origin.x >= px(16.) && link.origin.x + link.size.width <= px(374.));
    assert!(link.origin.y > px(200.));
    assert!(cx.debug_bounds("pm-profile-link-1").is_none());
    click(cx, "pm-profile-link-0");
    view.update(cx, |this, _| {
        assert_eq!(
            this.pending_external_url.as_ref().map(|url| url.as_str()),
            Some("https://www.instagram.com/deniz/")
        );
    });
}

#[gpui::test]
fn profile_emoji_only_status_saves_and_clears_without_blank_initial_write(cx: &mut TestAppContext) {
    const STATUS: &str = "/api/v1/auth/me/custom-status";
    let server = MockServer::with_response(|path| {
        if path == STATUS {
            return (
                "200 OK",
                json!({"success":true, "message":"ok",
                "custom_status":{"text":"","emoji":"🦊"},"updated_at":"2026-12-31T00:00:00Z"}),
            );
        }
        response(path)
    });
    let (view, cx) = fixture(cx, &server);
    settings(&view, cx, Tab::Profile);
    view.update(cx, |this, cx| {
        this.profile_status_edit(cx);
        this.profile_status_submit(cx);
    });
    paint(cx);
    assert_eq!(hits(&server, STATUS), 0);
    click(cx, "status-emoji-button");
    view.update(cx, |this, cx| {
        assert!(this.message_ui.emoji_picker.is_some());
        this.emoji_picker_select("🦊".into(), false, cx);
        assert!(this.message_ui.emoji_picker.is_none());
        let draft = this.settings.as_ref().unwrap().profile.as_ref().unwrap();
        assert!(draft.status_editing);
        assert_eq!(draft.status_emoji, "🦊");
    });
    paint(cx);
    click(cx, "profile-status-entry");
    cx.simulate_keystrokes("enter");
    paint(cx);
    assert_eq!(hits(&server, STATUS), 1);
    view.update(cx, |this, cx| {
        assert_eq!(this.self_custom_status().unwrap()["emoji"], "🦊");
        this.profile_status_edit(cx);
    });
    paint(cx);
    click(cx, "status-remove-emoji");
    click(cx, "status-save");
    assert_eq!(hits(&server, STATUS), 2);
    view.update(cx, |this, _| assert!(this.self_custom_status().is_none()));
}

#[gpui::test]
fn profile_image_recommendation_only_appears_in_the_photo_dialog(cx: &mut TestAppContext) {
    let server = MockServer::with_response(response);
    let (view, cx) = fixture(cx, &server);
    settings(&view, cx, Tab::Profile);
    view.update(cx, |this, cx| this.profile_open_upload(true, cx));
    paint(cx);
    assert!(cx.debug_bounds("profile-avatar-hint").is_some());
    assert!(cx.debug_bounds("profile-banner-hint").is_none());
    view.update(cx, |this, cx| {
        this.profile_close_dialog(cx);
        this.profile_open_upload(false, cx);
    });
    paint(cx);
    assert!(cx.debug_bounds("profile-avatar-hint").is_none());
    assert!(cx.debug_bounds("profile-banner-hint").is_some());
}

#[gpui::test]
fn profile_oauth_retry_does_not_discard_a_manual_site_draft(cx: &mut TestAppContext) {
    const PROVIDERS: &str = "/api/v1/connections/providers";
    let mut first = true;
    let server = MockServer::with_response(move |path| match path {
        PROFILE_SHARING => ("200 OK", review_form(4)),
        PROVIDERS if first => {
            first = false;
            ("503 Service Unavailable", json!({}))
        }
        PROVIDERS | "/api/v1/connections" => ("200 OK", json!([])),
        _ => response(path),
    });
    let (view, cx) = fixture(cx, &server);
    settings(&view, cx, Tab::Connections);
    click(cx, "sharing-manage-0");
    assert!(cx.debug_bounds("sharing-remove").is_some());
    click(cx, "connections-retry-target");
    assert!(cx.debug_bounds("connections-retry-target").is_none());
    assert!(cx.debug_bounds("sharing-remove").is_some());
    assert_eq!(hits(&server, PROFILE_SHARING), 1);
    assert_eq!(hits(&server, PROVIDERS), 2);
}

#[gpui::test]
fn profile_dm_date_does_not_require_a_guild_or_a_mutual_friend(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| match path {
        "/api/v1/auth/users/9/profile-card" => ("200 OK", json!({"joined":"2025-01-03", "lastSeen":"week"})),
        _ => response(path),
    });
    let (view, cx) = super::super::dm_sidebar_fixture(cx, &server);
    view.update(cx, |this, cx| {
        this.realtime.status = crate::gateway::ConnectionStatus::Connected;
        this.realtime.snapshot_ready = true;
        this.open_dm(0, cx);
        this.dm_profile_open = true;
        if let Some(dm) = this.dm.as_mut() {
            dm.messages = Fetch::Ready(Default::default());
        }
        cx.notify();
    });
    paint(cx);
    assert!(cx.debug_bounds("dm-profile-created-date").is_some());
    assert!(cx.debug_bounds("profile-last-seen").is_none());
    assert!(cx.debug_bounds("pm-join-date").is_none());
}

#[gpui::test]
fn profile_invisible_hides_previous_history_and_last_seen_but_retains_account_date(cx: &mut TestAppContext) {
    const PEER: i64 = 991230;
    let server = MockServer::with_response(|path| match path {
        "/api/v1/auth/users/991230/profile-card" => (
            "200 OK",
            json!({
                "joined":"2024-02-18","lastSeen":"hour","activities":[
                    {"kind":"playing","title":"First"},{"kind":"listening","title":"Second"},
                    {"kind":"playing","title":"Third"},{"kind":"playing","title":"Fourth"}
                ]
            }),
        ),
        _ => response(path),
    });
    let (view, cx) = fixture(cx, &server);
    cx.simulate_resize(size(px(1360.), px(1400.)));
    view.update(cx, |this, cx| {
        this.data_mut().unwrap().friends.push(crate::app_api::Friend {
            friend_id: PEER,
            friend_metadata: crate::app_api::FriendMetadata {
                id: PEER,
                username: "deniz".into(),
                ..Default::default()
            },
            ..Default::default()
        });
        this.realtime.snapshot_ready = true;
        this.stores
            .presence
            .insert(PEER.to_string(), json!({"status":"offline"}));
        this.open_profile_modal_for(PEER, false, false, cx);
    });
    paint(cx);
    assert!(cx.debug_bounds("profile-last-seen").is_some());
    assert!(cx.debug_bounds("pm-created-date").is_some());
    click(cx, "pm-history");
    view.update(cx, |this, cx| {
        assert!(this.profile_modal.as_ref().unwrap().history_expanded);
        this.stores
            .presence
            .insert(PEER.to_string(), json!({"status":"invisible"}));
        cx.notify();
    });
    paint(cx);
    assert!(cx.debug_bounds("profile-last-seen").is_none());
    assert!(cx.debug_bounds("pm-history").is_none());
    assert!(cx.debug_bounds("pm-created-date").is_some());
}

#[gpui::test]
fn profile_history_only_records_the_current_public_activity_after_consent(cx: &mut TestAppContext) {
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    };
    const HISTORY: &str = "/api/v1/auth/me/activity-history";
    let permission = Arc::new(AtomicUsize::new(0));
    let requests = Arc::new(Mutex::new(Vec::new()));
    let mode = permission.clone();
    let writes = requests.clone();
    let server = MockServer::with_request(move |path, data| match path {
        PROFILE_SHARING => {
            let value = mode.load(Ordering::Relaxed);
            ("200 OK", json!({"history":value != 0, "restricted":value == 1}))
        }
        HISTORY => {
            writes.lock().unwrap().push(data);
            ("200 OK", json!({"ok":true}))
        }
        _ => response(path),
    });
    let (view, cx) = fixture(cx, &server);
    for (step, title) in ["Unshared", "Restricted", "Cancelled", "Public"]
        .into_iter()
        .enumerate()
    {
        permission.store(step, Ordering::Relaxed);
        view.update(cx, |this, cx| {
            let id = this.data().unwrap().me.id.to_string();
            this.realtime.status = crate::gateway::ConnectionStatus::Connected;
            this.realtime.snapshot_ready = true;
            this.status = 1;
            this.stores.presence.insert(
                id,
                json!({"status":"online", "activities":[
                    {"type":"playing","name":title,"state":"local details"}
                ]}),
            );
            this.record_profile_activity(cx);
            this.record_profile_activity(cx);
            if step == 2 {
                // Visibility changed before the preference response arrived.
                this.status = 4;
                this.record_profile_activity(cx);
            }
        });
        paint(cx);
        assert_eq!(hits(&server, HISTORY), usize::from(step == 3));
    }
    assert_eq!(hits(&server, PROFILE_SHARING), 4);
    assert_eq!(
        *requests.lock().unwrap(),
        vec![json!({"kind":"playing","title":"Public"})]
    );
}

#[gpui::test]
fn profile_review_rechecks_consent_when_the_selected_site_changes(cx: &mut TestAppContext) {
    const DOMAIN: &str = "/api/v1/auth/me/profile-review/domain";
    let writes = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let capture = writes.clone();
    let server = MockServer::with_request(move |path, body| match path {
        PROFILE_SHARING => {
            let mut form = review_form(4);
            form["links"].as_array_mut().unwrap().push(json!({
                "provider":"website", "url":"https://example.net/portfolio", "visible":true
            }));
            ("200 OK", form)
        }
        DOMAIN => {
            capture.lock().unwrap().push(body);
            ("200 OK", review_form(5))
        }
        _ => response(path),
    });
    let (view, cx) = fixture(cx, &server);
    settings(&view, cx, Tab::Connections);
    click(cx, "sharing-review-open");
    click(cx, "sharing-consent");
    click(cx, "review-site");
    let sites = cx.debug_bounds("select-content").expect("site list");
    cx.simulate_click(gpui::point(sites.center().x, sites.bottom() - px(18.)), Modifiers::none());
    paint(cx);
    click(cx, "sharing-review");
    assert!(!server.saw(DOMAIN));
    click(cx, "sharing-consent");
    click(cx, "sharing-review");
    assert_eq!(
        *writes.lock().unwrap(),
        vec![json!({
            "consent":true, "website":"https://example.net/portfolio"
        })]
    );
}

#[gpui::test]
fn profile_review_identity_requires_new_consent_after_editing_the_proof(cx: &mut TestAppContext) {
    const IDENTITY: &str = "/api/v1/auth/me/profile-review/identity";
    let writes = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let capture = writes.clone();
    let server = MockServer::with_request(move |path, body| match path {
        PROFILE_SHARING => ("200 OK", review_form(4)),
        IDENTITY => {
            capture.lock().unwrap().push(body);
            ("200 OK", review_form(5))
        }
        _ => response(path),
    });
    let (view, cx) = fixture(cx, &server);
    settings(&view, cx, Tab::Connections);
    click(cx, "identity-review-open");
    click(cx, "identity-consent");
    click(cx, "identity-proof-entry");
    cx.simulate_input("https://example.org/public-profile");
    paint(cx);
    click(cx, "identity-review");
    assert!(!server.saw(IDENTITY));
    click(cx, "identity-consent");
    click(cx, "identity-review");
    assert_eq!(
        *writes.lock().unwrap(),
        vec![json!({
            "consent":true, "url":"https://example.org/public-profile"
        })]
    );
}

/// The save bar's right half holds its Save key.
fn save_page(cx: &mut VisualTestContext) {
    let bar = cx.debug_bounds("setting-panel-save-bar").expect("unsaved bar");
    cx.simulate_click(gpui::point(bar.center().x + bar.size.width * 0.25, bar.center().y), Modifiers::none());
    paint(cx);
}

#[gpui::test]
fn profile_link_and_history_settings_do_not_publish_each_others_drafts(cx: &mut TestAppContext) {
    let writes = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let capture = writes.clone();
    let server = MockServer::with_request(move |path, body| {
        if path != PROFILE_SHARING {
            return response(path);
        }
        let mut form = review_form(4);
        form["links"] = json!([]);
        if body.is_object() {
            capture.lock().unwrap().push(body.clone());
            form["revision"] = json!(body["revision"].as_u64().unwrap_or_default() + 1);
            for key in ["links", "history", "lastSeen"] {
                form[key] = body[key].clone();
            }
        }
        ("200 OK", form)
    });
    let (view, cx) = fixture(cx, &server);
    settings(&view, cx, Tab::Connections);
    click(cx, "sharing-history");
    click(cx, "sharing-url");
    cx.simulate_input("https://www.instagram.com/deniz/");
    paint(cx);
    click(cx, "sharing-visible");
    assert!(writes.lock().unwrap().is_empty());
    click(cx, "sharing-add");
    assert!(cx.debug_bounds("sharing-manage-0").is_some());
    save_page(cx);
    click(cx, "sharing-history");
    save_page(cx);
    assert!(cx.debug_bounds("setting-panel-save-bar").is_none());
    let saved = writes.lock().unwrap();
    assert_eq!(saved.len(), 3);
    assert_eq!(
        saved[0]["links"],
        json!([{
            "provider":"instagram", "url":"https://www.instagram.com/deniz/", "visible":true
        }])
    );
    for (index, entry) in saved.iter().enumerate() {
        assert_eq!(entry["revision"], json!(4 + index));
        assert_eq!(entry["history"], index == 1);
        assert_eq!(entry["links"], saved[0]["links"]);
    }
}
