use super::*;

const KEY: &str = "62e1e4d5-5a1e-4f4c-834d-30515fe5d9fd";

#[test]
fn a_confirmation_is_bound_to_the_exact_permissions_recipient_and_decision() {
    assert_eq!(RIGHTS.len(), 3);
    let choices = [
        Change::Rights(8, [true, false, false]),
        Change::Rights(8, [true, true, false]),
        Change::Rights(8, NONE),
        Change::Offer(8),
        Change::Offer(9),
        Change::Cancel(KEY.into()),
        Change::Reply {
            app: 11,
            key: KEY.into(),
            accept: true,
        },
        Change::Reply {
            app: 11,
            key: KEY.into(),
            accept: false,
        },
    ];
    for choice in &choices {
        assert!(!choice.confirmed(None));
        for prompt in &choices {
            assert_eq!(choice.confirmed(Some(prompt)), choice == prompt);
        }
    }
}
fn roster() -> Value {
    json!({"editable":true,"members":[
        {"user_id":"42","username":"helper","settings":true,"commands":false,"publishing":false}
    ],"offer":null})
}
fn incoming() -> Value {
    json!({"transfers":[{"application_id":"800","name":"incoming","sender":"demo","sender_id":"42",
        "offer_id":KEY,"expires_at":"2031-01-01T00:00:00Z"}]})
}
fn applications() -> Value {
    json!({"applications":[{"id":"9007199254740993","name":"owner","is_owner":true},
        {"id":"501","name":"collab","is_owner":false}],"pagination":{"current_page":1,"has_next":true}})
}
fn now() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2030-12-30T00:00:00Z")
        .unwrap()
        .with_timezone(&Utc)
}

#[test]
fn only_owner_teams_open_and_pagination_is_checked() {
    assert_eq!(list_path(1).as_deref(), Some("/api/v1/applications?page=1&limit=25"));
    assert!(list_path(0).is_none());
    assert_eq!(PORTAL, "https://jubbio.com/dev/applications");
    assert_eq!(CHANNEL_GUIDE, "https://jubbio.com/dev/docs/bot-api/channels");
    assert_eq!(INCOMING, "/api/v1/applications/transfers");
    let mut data = applications();
    let list = Index::read(1, &data, &incoming()).unwrap();
    assert!(list.next && list.page == 1);
    assert_eq!(list.apps[0].name, "owner");
    assert_eq!(
        list.team_path(9007199254740993).as_deref(),
        Some("/api/v1/applications/9007199254740993/team")
    );
    assert!(list.team_path(501).is_none());
    assert!(list.team_path(71).is_none());
    assert!(Index::read(2, &data, &incoming()).is_none());
    data["applications"][1]["is_owner"] = Value::Null;
    assert!(Index::read(1, &data, &incoming()).is_none());
    for bad in ["2147483648", "0", "+42", "042", "42/../500", "-42", "1e6"] {
        assert!(user(bad).is_none());
    }
}

#[test]
fn role_changes_validate_target_grant_and_removal_separately() {
    let mut team = Team::read(9, &roster()).unwrap();
    assert_eq!(team.member(42).unwrap().name, "helper");
    let edit = Change::Rights(42, [true, false, true]);
    let write = team.command(15, &edit, None, now()).unwrap();
    assert!(write.put);
    assert_eq!(write.path, "/api/v1/applications/9/team");
    assert_eq!(
        write.body,
        Some(json!({"user_id":"42","settings":true,"commands":false,"publishing":true}))
    );
    for change in [
        Change::Rights(15, [true; 3]),
        Change::Rights(0, [true; 3]),
        Change::Rights(21, NONE),
        Change::Rights(42, [true, false, false]),
    ] {
        assert!(!team.permits(15, &change, now()));
    }
    team.editable = false;
    assert!(!team.permits(15, &edit, now()));
    let remove = team.command(15, &Change::Rights(42, NONE), None, now()).unwrap();
    assert_eq!(
        remove.body,
        Some(json!({"user_id":"42","settings":false,"commands":false,"publishing":false}))
    );
}

#[test]
fn collaborator_limit_does_not_block_editing_an_existing_member() {
    let mut raw = roster();
    raw["members"] = json!((1..=25)
        .map(|id| json!({"user_id":id.to_string(),"username":"x","settings":true,"commands":false,"publishing":false}))
        .collect::<Vec<_>>());
    let team = Team::read(99, &raw).unwrap();
    assert!(team.permits(100, &Change::Rights(25, [true; 3]), now()));
    assert!(!team.permits(100, &Change::Rights(26, [true; 3]), now()));
}

#[test]
fn transfer_requires_a_known_second_factor_and_never_reuses_a_disabled_code() {
    assert_eq!(FACTOR, "/api/v1/auth/2fa/status");
    assert_eq!(EMAIL, "/api/v1/auth/2fa/send-code");
    assert_eq!(
        Factor::read(&json!({"enabled":true,"method":"email"})),
        Some(Factor::Email)
    );
    assert_eq!(Factor::read(&json!({"enabled":true,"method":"app"})), Some(Factor::App));
    assert_eq!(Factor::read(&json!({"enabled":true,"method":"unknown"})), None);
    assert_eq!(Factor::read(&json!({})), None);
    let team = Team::read(9, &roster()).unwrap();
    assert!(!team.permits(12, &Change::Offer(12), now()));
    let offer = Change::Offer(42);
    assert!(team.command(12, &offer, None, now()).is_none());
    for factor in [Factor::Email, Factor::App] {
        for (password, code) in [("", "123456"), ("fixture", " ")] {
            assert!(team
                .command(12, &offer, Some(Proof { factor, password, code }), now())
                .is_none());
        }
    }
    let write = team
        .command(
            12,
            &offer,
            Some(Proof {
                factor: Factor::Off,
                password: "fixture",
                code: "ignored",
            }),
            now(),
        )
        .unwrap();
    assert_eq!(write.path, "/api/v1/applications/9/transfer");
    assert_eq!(write.body.as_ref().unwrap()["twoFactorCode"], "");
    let write = team
        .command(
            12,
            &offer,
            Some(Proof {
                factor: Factor::Email,
                password: "fixture",
                code: " 123456 ",
            }),
            now(),
        )
        .unwrap();
    assert_eq!(write.body.as_ref().unwrap()["user_id"], "42");
    assert_eq!(write.body.as_ref().unwrap()["twoFactorCode"], "123456");
}

#[test]
fn incoming_and_outgoing_offers_require_the_current_application_recipient_and_expiry() {
    let index = Index::read(1, &applications(), &incoming()).unwrap();
    assert_eq!(index.incoming[0].title, "incoming");
    let offer = &index.incoming[0].offer;
    assert_eq!(offer.name, "demo");
    for (accept, action) in [(true, "accept"), (false, "decline")] {
        let reply = index.reply(800, KEY, 15, accept, now()).unwrap();
        assert_eq!(reply.path, "/api/v1/applications/800/transfer/respond");
        assert_eq!(reply.body, Some(json!({"offer_id":KEY,"action":action})));
    }
    assert!(index.reply(801, KEY, 15, true, now()).is_none());
    assert!(index.reply(800, "other", 15, true, now()).is_none());
    assert!(index.reply(800, KEY, 42, true, now()).is_none());
    assert!(index.reply(800, KEY, 15, true, offer.expires).is_none());
    let mut data = roster();
    data["offer"] =
        json!({"recipient_id":"31","username":"recipient","offer_id":KEY,"expires_at":"2031-01-01T00:00:00Z"});
    let team = Team::read(800, &data).unwrap();
    assert!(!team.permits(15, &Change::Offer(99), now()));
    assert!(!team.permits(15, &Change::Cancel("replaced".into()), now()));
    let cancel = team.command(15, &Change::Cancel(KEY.into()), None, now()).unwrap();
    assert_eq!(cancel.body.unwrap()["action"], "cancel");
}

#[test]
fn old_request_generation_or_actor_never_updates_the_open_page() {
    let scope = Scope {
        actor: 11,
        generation: 7,
    };
    assert!(scope.current(Some(scope), 3, 3));
    assert!(!scope.current(Some(scope), 3, 4));
    assert!(!scope.current(None, 3, 3));
    assert!(!scope.current(Some(Scope { actor: 12, ..scope }), 3, 3));
    assert!(!scope.current(Some(Scope { generation: 8, ..scope }), 3, 3));
}

#[test]
fn verification_does_not_follow_store_approval_and_only_rejected_bots_can_reapply() {
    let change = Change::Verify("  Geliştirici ve amaç bilgisi  ".into());
    let mut raw = roster();
    raw["listing_status"] = json!("approved");
    assert!(!Team::read(44, &raw).unwrap().permits(15, &change, now()));
    raw["can_verify"] = json!(true);
    let team = Team::read(44, &raw).unwrap();
    assert_eq!(team.verification, None);
    let request = team.command(15, &change, None, now()).unwrap();
    assert_eq!(request.path, "/api/v1/applications/44/verification");
    assert_eq!(request.body, Some(json!({"explanation":"Geliştirici ve amaç bilgisi"})));
    assert!(!request.put);
    assert!(change.succeeded(&json!({"status":"pending"})));
    assert!(!change.succeeded(&json!({"success":true})));
    for status in ["pending", "verified", "rejected"] {
        raw["verification"] = json!({"status":status, "reason":"  Karar gerekçesi  "});
        let team = Team::read(44, &raw).unwrap();
        assert_eq!(team.reason.as_deref(), Some("Karar gerekçesi"));
        assert_eq!(team.verification.unwrap().label(), format!("appTeam.{status}"));
        assert_eq!(team.permits(15, &change, now()), status == "rejected");
    }
    raw["verification"]["status"] = json!("unknown");
    assert!(Team::read(44, &raw).is_none());
}

#[test]
fn verification_counts_trimmed_unicode_codepoints_and_respects_editability() {
    let mut raw = roster();
    raw["can_verify"] = json!(true);
    let team = Team::read(44, &raw).unwrap();
    for count in [0, 11, 12, 800, 801] {
        let change = Change::Verify(format!("  {} \n", "🐦".repeat(count)));
        assert_eq!(team.permits(15, &change, now()), (12..=800).contains(&count));
    }
    raw["editable"] = json!(false);
    let team = Team::read(44, &raw).unwrap();
    assert!(!team.accepts_brief());
    assert!(team.targets_path().is_none());
}

#[test]
fn owner_target_settings_require_a_bot_and_accept_the_empty_success_response() {
    let change = Change::Targets(Targets {
        guild: false,
        group_dm: true,
        personal: false,
    });
    let mut raw = roster();
    assert!(Team::read(44, &raw)
        .unwrap()
        .command(15, &change, None, now())
        .is_none());
    raw["can_verify"] = json!(true);
    let team = Team::read(44, &raw).unwrap();
    let request = team.command(15, &change, None, now()).unwrap();
    assert_eq!(request.path, "/api/v1/bot-installations/44");
    assert!(request.put);
    assert_eq!(
        request.body,
        Some(json!({"guild":false,"group_dm":true,"personal":false}))
    );
    assert!(change.succeeded(&Value::Null));
    assert!(!change.succeeded(&json!({"status":"pending"})));
}
