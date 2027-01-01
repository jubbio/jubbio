use super::*;

fn base() -> Value {
    json!({"revision":2, "restricted":false, "links":[], "history":false, "lastSeen":false})
}

#[test]
fn joined_is_utc_and_invalid_dates_are_not_shown() {
    assert_eq!(joined_day("2024-06-30"), joined_day("2024-07-01T01:00:00+02:00"));
    assert!(joined_day("2025-02-29").is_none());
}

#[test]
fn status_can_be_an_emoji_and_clears_when_empty() {
    assert!(status_present(" ", "🦊"));
    assert!(status_present("hello", ""));
    assert!(!status_present(" ", "\t"));
    assert_eq!(status_edit("  ", "🦊"), Some((String::new(), "🦊".into())));
    assert_eq!(status_edit("  ", "\t"), None);
    assert_eq!(status_edit(" Hi ", " "), Some(("Hi".into(), String::new())));
}

#[test]
fn manual_links_never_grant_verification() {
    let raw = json!({"provider":"x","url":"https://x.com/jubbio","verified":true});
    assert!(!visible_site(&raw).unwrap().2);
    assert!(
        visible_site(&json!({"provider":"website","url":"https://example.org","verified":true}))
            .unwrap()
            .2
    );
    assert!(visible_site(&json!({"provider":"website","url":"https://example.org","visible":false})).is_none());
    let mut form = Preferences::parse(&base()).unwrap();
    form.links.push(ProfileLink::from_input("example.org", false).unwrap());
    let payload = form.request().unwrap();
    assert_eq!(payload["revision"], 2);
    assert_eq!(payload["links"][0]["visible"], false);
    assert!(payload["links"][0].get("verified").is_none());
}

#[test]
fn favicon_uses_only_a_valid_domain_after_the_current_domain_has_settled() {
    let mut preview = SitePreview::default();
    let start = Instant::now();
    assert!(preview.change(site_host("https://www.Example.org/user?secret=42#fragment"), start));
    assert!(!preview.change(site_host("example.org/user/new"), start + Duration::from_millis(200)));
    assert_eq!(preview.ready(start + Duration::from_millis(499)), None);
    let host = preview.ready(start + SitePreview::DELAY).unwrap();
    assert_eq!(
        favicon_source(host).as_deref(),
        Some("https://www.google.com/s2/favicons?domain=example.org&sz=32")
    );
    assert!(preview.change(site_host("x.com/user"), start + SitePreview::DELAY));
    assert_eq!(preview.ready(start + Duration::from_millis(900)), None);
    assert_eq!(preview.ready(start + Duration::from_millis(1000)), Some("x.com"));
    assert!(!preview.change(site_host("https://"), start + Duration::from_secs(2)));
    assert_eq!(preview.ready(start + Duration::from_secs(3)), None);
    for invalid in [
        "",
        "https://host.org",
        "localhost",
        "example.org/private",
        "example.org?token=1",
        "a.local",
    ] {
        assert!(favicon_source(invalid).is_none());
    }
}

#[test]
fn strict_profile_provider_validation() {
    for (provider, url) in [
        ("website", "file:///etc/shadow"),
        ("website", "https://127.0.0.1/"),
        ("website", "https://a.local/"),
        ("instagram", "https://instagram.com.invalid/person"),
        ("x", "https://u:p@x.com/name"),
    ] {
        assert!(usable_link(provider, url).is_none());
    }
    for (provider, url) in [
        ("x", "https://x.com/name"),
        ("instagram", "https://instagram.com/x"),
        ("tiktok", "https://www.tiktok.com/@name"),
        ("samsung", "https://r1.community.samsung.com/user"),
        ("hoyoverse", "https://www.hoyolab.com/a"),
        ("shopify", "https://jubbio.myshopify.com"),
        ("bionluk", "https://bionluk.com/name"),
    ] {
        assert!(usable_link(provider, url).is_some());
    }
}

#[test]
fn fail_closed_on_partial_load_and_restrictions() {
    assert!(Preferences::parse(&json!({"revision":1})).is_none());
    let mut raw = base();
    raw["restricted"] = json!(true);
    raw["history"] = json!(true);
    raw["lastSeen"] = json!(true);
    let mut form = Preferences::parse(&raw).unwrap();
    assert!(!form.history && !form.seen);
    form.history = true;
    assert!(form.request().is_none());
    form.history = false;
    assert!(form.request().is_some());
}

#[test]
fn profile_urls_need_no_provider_picker() {
    let mut prefs = Preferences::parse(&base()).unwrap();
    for raw in ["one.example/path", "https://two.example", "https://x.com/person"] {
        prefs.links.push(ProfileLink::from_input(raw, false).unwrap());
    }
    assert_eq!(prefs.links[2].provider, "x");
    assert_eq!(prefs.websites().count(), 2);
    let mut value = base();
    value["links"] = prefs.request().unwrap()["links"].clone();
    assert_eq!(Preferences::parse(&value).unwrap(), prefs);
    prefs
        .links
        .push(ProfileLink::from_input("https://TWO.example/", true).unwrap());
    assert!(prefs.request().is_none());
    assert!(ProfileLink::from_input("http://localhost", true).is_none());
    assert!(ProfileLink::from_input("https://user:password@example.org", true).is_none());
    assert!(ProfileLink::from_input("example.org/name\u{202e}test", true).is_none());
    assert!(ProfileLink::from_input("example.org/name\u{2067}test", true).is_none());
    assert!(ProfileLink::from_input(&format!("example.org/{}", "ğ".repeat(60)), true).is_none());
}

#[test]
fn blocked_hidden_changed_viewer_or_session_never_accept_late_card() {
    let s = Scope {
        viewer: 1,
        target: 2,
        generation: 9,
    };
    assert!(accepts(s, Some(s), false, true));
    assert!(!accepts(s, Some(s), true, true));
    assert!(!accepts(s, Some(s), false, false));
    for changed in [
        None,
        Some(Scope { target: 3, ..s }),
        Some(Scope { viewer: 3, ..s }),
        Some(Scope { generation: 10, ..s }),
    ] {
        assert!(!accepts(s, changed, false, true));
    }
}

#[test]
fn approximate_seen_only_while_offline_and_expiry_includes_request_time() {
    let start = Instant::now();
    let card = Card::read(
        start,
        json!({"joined":"2020-10-02","lastSeen":"week",
        "gameActivity":{"remainingMs":2400}, "activities":[{"kind":"playing","title":"Chess"}]}),
    )
    .unwrap();
    assert_eq!(card.refresh_in(Duration::ZERO), Duration::from_millis(2400));
    assert_eq!(card.refresh_in(Duration::from_millis(2300)), Duration::from_secs(1));
    assert_eq!(card.refresh_in(Duration::from_secs(3)), REFRESH);
    assert_eq!(card.game_lifetime(), Duration::from_millis(2400));
    assert!(card.seen(start, true, true).is_some());
    assert!(card.seen(start, false, true).is_none());
    assert!(card.seen(start, true, false).is_none());
    assert!(card.seen(start + FRESH, true, true).is_none());
    assert_eq!(card.history(start, true).len(), 1);
    assert!(card.history(start + FRESH, true).is_empty());
}

#[test]
fn short_activity_refresh_respects_its_remaining_time_and_sharing_fallback() {
    for (ttl, expected) in [(0, 60000), (500, 1000), (1500, 1500), (60000, 8000)] {
        let card = Card::read(
            Instant::now(),
            json!({"joined":"2024-05-01","gameActivity":{"remainingMs":ttl}}),
        )
        .unwrap();
        assert_eq!(card.refresh_in(Duration::ZERO), Duration::from_millis(expected));
        assert_eq!(card.refresh_in(Duration::from_secs(61)), NORMAL);
    }
}

#[test]
fn review_retry_time_is_localized_from_an_absolute_instant_and_expires() {
    let now = chrono::DateTime::parse_from_rfc3339("2026-12-31T12:00:00Z")
        .unwrap()
        .to_utc();
    let domain = ReviewTarget::Domain {
        email_verified: true,
        has_site: true,
    };
    let identity = ReviewTarget::Identity { eligible: true };
    for target in [domain, identity] {
        let rejected = json!({"state":"rejected","retryAt":"2026-12-31T15:00:01+03:00"});
        let expires = now + chrono::Duration::seconds(1);
        assert_eq!(review_access(Some(&rejected), target, now), ReviewAccess::Wait(expires));
        assert_eq!(review_access(Some(&rejected), target, expires), ReviewAccess::Ready);
        assert_eq!(
            review_access(Some(&json!({"retryAt":"bad"})), target, now),
            ReviewAccess::Ready
        );
    }
}

#[test]
fn review_active_can_be_withdrawn_when_eligibility_changes() {
    let now = chrono::Utc::now();
    let no_email = ReviewTarget::Domain {
        email_verified: false,
        has_site: false,
    };
    let no_site = ReviewTarget::Domain {
        email_verified: true,
        has_site: false,
    };
    let not_eligible = ReviewTarget::Identity { eligible: false };
    assert_eq!(review_access(None, no_email, now), ReviewAccess::Email);
    assert_eq!(review_access(None, no_site, now), ReviewAccess::Website);
    assert_eq!(review_access(None, not_eligible, now), ReviewAccess::Ineligible);
    for target in [no_email, no_site, not_eligible] {
        for state in ["approved", "pending"] {
            assert_eq!(
                review_access(Some(&json!({"state":state})), target, now),
                ReviewAccess::Active
            );
        }
    }
}

#[test]
fn review_proof_requires_explicit_https_and_a_valid_website() {
    assert!(valid_proof("  HTTPS://example.org/identity  "));
    for link in [
        "https:example.org",
        "example.org",
        "https://a.local",
        "https://a@x.com",
        "http://example.org",
        "https://a.com/\u{202e}invalid",
        "https://x.com/a b",
    ] {
        assert!(!valid_proof(link), "{link}");
    }
}

#[test]
fn retired_song_and_playlist_fields_cannot_be_republished() {
    let mut legacy = base();
    legacy["song"] = json!({"title":"legacy"});
    legacy["playlist"] = json!(["legacy"]);
    legacy["profileSong"] = json!("legacy");
    legacy["playRequest"] = json!(true);
    let saved = Preferences::parse(&legacy).unwrap().request().unwrap();
    assert_eq!(saved, json!({"revision":2,"history":false,"lastSeen":false,"links":[]}));
}

#[test]
fn history_is_opt_in_and_restricted_or_partial_responses_fail_closed() {
    assert!(history_opted_in(&json!({"history":true,"restricted":false})));
    for raw in [
        json!({}),
        json!({"history":true}),
        json!({"restricted":false}),
        json!({"history":false,"restricted":false}),
        json!({"history":true,"restricted":true}),
        json!({"history":"true","restricted":false}),
    ] {
        assert!(!history_opted_in(&raw));
    }
}

#[test]
fn history_hides_when_invisible_or_the_shared_activity_expires() {
    let start = Instant::now();
    let card = Card::read(
        start,
        json!({"joined":"2024-08-19","lastSeen":"hour",
            "gameActivity":{"remainingMs":1500},
            "activities":[{"kind":"playing","title":"  Puzzle  "},{"kind":"unknown","title":"Other"},
                          {"kind":"listening","title":"Song"},{"kind":"playing","title":" "}]
        }),
    )
    .unwrap();
    assert_eq!(
        card.history(start, true),
        [(ActivityKind::Playing, "Puzzle"), (ActivityKind::Listening, "Song")]
    );
    assert!(card.history(start, false).is_empty());
    let expiry = start + Duration::from_millis(1500);
    assert!(card.seen(expiry, true, true).is_none());
    assert!(card.history(expiry, true).is_empty());
}

#[test]
fn slow_game_response_keeps_refresh_cadence_without_extending_disclosure() {
    let start = Instant::now();
    let card = Card::read(
        start,
        json!({"joined":"2024-08-19","lastSeen":"hour",
            "gameActivity":{"remainingMs":60000}
        }),
    )
    .unwrap();
    assert_eq!(card.refresh_in(Duration::from_secs(10)), REFRESH);
    assert_eq!(card.refresh_in(Duration::from_secs(13)), REFRESH);
    assert_eq!(card.refresh_in(Duration::from_secs(59)), Duration::from_secs(1));
    assert!(card.seen(start + FRESH, true, true).is_none());
}

#[test]
fn status_keyboard_submission_matches_the_button_and_never_clears_a_blank_new_draft() {
    assert_eq!(status_change("  ", "", false), None);
    assert_eq!(status_change(" ", "", true), Some(StatusChange::Clear));
    for emoji in ["🦊", "👨‍👩‍👧‍👦", "<:hello:123>", "<a:wave:456>"] {
        assert_eq!(status_change(" ", emoji, false), Some(StatusChange::Save(String::new(), emoji.into())));
    }
}
