use super::*;

#[test]
fn review_requests_only_withdraw_a_matching_active_uuid() {
    let id = "20000000-0000-4000-8000-000000000003";
    for kind in ["domain", "identity"] {
        for state in ["pending", "approved"] {
            let review = json!({"kind":kind,"id":id,"state":state});
            assert_eq!(
                review_cancel_path(kind, &review),
                Some(format!("/api/v1/auth/me/profile-review/{kind}?id={id}"))
            );
            assert_eq!(review_cancel_path("admin", &review), None);
            let other = if kind == "identity" { "domain" } else { "identity" };
            assert_eq!(review_cancel_path(other, &review), None);
        }
        for invalid in [
            Value::Null,
            json!(""),
            json!("00000000-0000-0000-0000-000000000000"),
            json!(format!("{id}&another=1")),
            json!("not-a-uuid"),
        ] {
            assert!(review_cancel_path(kind, &json!({"kind":kind,"state":"pending","id":invalid})).is_none());
        }
        assert!(review_cancel_path(kind, &json!({"kind":kind,"state":"pending"})).is_none());
        assert!(review_cancel_path(kind, &json!({"kind":kind,"state":"expired","id":id})).is_none());
    }
}

fn owner() -> Owner {
    Owner { id: 11, generation: 8 }
}
fn day() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 11, 28).unwrap()
}
fn offer(product: &str) -> Value {
    let (cost, quantity, period, target) = match product {
        "trial" => (0, 3, "once", 1),
        "badge" => (100, 1, "once", 1),
        "fuel" => (25, 1, "2026-11-28", 1),
        "daily-mix" => (0, 1, "2026-11-28", 10),
        "daily-streak" => (0, 1, "2026-11-28", 3),
        _ => (0, 10, "2026-11", 1),
    };
    json!({"product":product,"cost":cost,"quantity":quantity,"stock":1,"period":period,"progress":target,
        "target":target,"claimed":false,"pending":false,"ready":true})
}
fn list() -> Value {
    json!({"balance":120,"offers":[offer("badge"),offer("trial"),offer("fuel"),offer("daily-mix"),offer("daily-streak"),offer("monthly")]})
}

#[test]
fn stale_session_or_reopened_screen_rejects_delayed_results() {
    let first = Request::new(owner());
    assert!(first.accepts(Some(owner()), Some(first)));
    for user in [
        None,
        Some(Owner { id: 12, ..owner() }),
        Some(Owner {
            generation: 9,
            ..owner()
        }),
    ] {
        assert!(!first.accepts(user, Some(first)));
    }
    assert!(!first.accepts(Some(owner()), Some(Request::new(owner()))));
    assert!(!first.accepts(Some(owner()), None));
}

#[test]
fn utc_statistics_and_community_results_validate_independently() {
    let stats = json!({"year":2026,"messages":10,"reactions":2,"activeDays":3});
    let keys = ["messages", "reactions", "activeDays"];
    assert_eq!(annual_counts(2026, &stats, keys), Some([10, 2, 3]));
    assert_eq!(annual_counts(2025, &stats, keys), None);
    assert_eq!(
        annual_counts(2026, &json!({"year":2026,"rsvps":4}), ["rsvps"]),
        Some([4])
    );
    for v in [json!(null), json!(-1), json!("5"), json!(3.1)] {
        assert_eq!(annual_counts(2026, &json!({"year":2026,"rsvps":v}), ["rsvps"]), None);
    }
}

#[test]
fn invitation_only_for_child_and_parent_cannot_confirm() {
    let mut family = json!({"role":"child","links":[]});
    let join = FamilyChange::Join(uuid_v4([3; 16]));
    assert!(FamilyChange::Invite.body(11, &family).is_some());
    assert!(join.body(11, &family).is_none());
    family["role"] = json!("parent");
    assert!(join.body(12, &family).is_some());
    assert!(FamilyChange::Join("abc".into()).body(12, &family).is_none());
    assert!(FamilyChange::Invite.body(12, &family).is_none());
    family["links"] = json!([{"childId":11,"name":"parent","confirmed":false}]);
    let confirm = FamilyChange::Confirm("parent".into());
    assert!(confirm.body(12, &family).is_none());
    family["role"] = json!("child");
    assert!(FamilyChange::Confirm("other".into()).body(11, &family).is_none());
    assert_eq!(
        confirm.body(11, &family),
        Some(json!({"action":"confirm","name":"parent"}))
    );
}

#[test]
fn family_code_normalizes_case_and_unlink_matches_the_current_relationship() {
    let mut family = json!({"role":"parent","links":[{"childId":11,"confirmed":true}]});
    let token = uuid_v4([0xAB;16]);
    let join = FamilyChange::Join(format!(" {} ", token.to_ascii_uppercase()));
    assert_eq!(join.body(22, &family).unwrap()["invitation"], token);
    let remove = FamilyChange::Remove(11);
    assert!(remove.body(11, &family).is_none());
    assert_eq!(remove.body(22, &family), Some(json!({"action":"unlink","childId":11})));
    family["role"] = json!("child");
    assert!(remove.body(22, &family).is_none());
    assert!(remove.body(11, &family).is_some());
    family["links"] = json!([]);
    assert!(remove.body(11, &family).is_none());
    family = json!({"role":"parent","links":[{}, {}, {}, {}, {}]});
    assert!(join.body(22, &family).is_none());
}

#[test]
fn restrictions_require_confirmed_link_and_parent_role() {
    let mut family =
        json!({"role":"parent","links":[{"childId":11,"confirmed":false,"restrictDM":false,"hideActivity":true}]});
    let change = FamilyChange::Restrict {
        child: 11,
        setting: Restriction::DirectMessages(true),
    };
    assert!(change.body(12, &family).is_none());
    family["links"][0]["confirmed"] = json!(true);
    assert!(change.body(12, &family).is_some());
    assert!(FamilyChange::Restrict {
        child: 11,
        setting: Restriction::Activity(true),
    }
    .body(12, &family)
    .is_none());
    family["role"] = json!("child");
    assert!(change.body(11, &family).is_none());
    assert!(FamilyChange::Remove(11).body(11, &family).is_some());
    assert!(FamilyChange::Remove(15).body(11, &family).is_none());
}

#[test]
fn two_devices_can_restrict_dms_and_hide_activity_from_the_same_snapshot_in_either_order() {
    let original =
        json!({"role":"parent","links":[{"childId":11,"confirmed":true,"restrictDM":false,"hideActivity":false}]});
    let change = |setting| {
        FamilyChange::Restrict { child: 11, setting }
            .body(12, &original)
            .unwrap()
    };
    let phone = change(Restriction::Activity(true));
    let desktop = change(Restriction::DirectMessages(true));
    assert_eq!(phone, json!({"action":"restrict","childId":11,"hideActivity":true}));
    assert_eq!(desktop, json!({"action":"restrict","childId":11,"restrictDM":true}));
    for order in [[&phone, &desktop], [&desktop, &phone]] {
        let mut saved = original.clone();
        for patch in order {
            for key in ["restrictDM", "hideActivity"] {
                if let Some(value) = patch.get(key) {
                    saved["links"][0][key] = value.clone();
                }
            }
        }
        assert_eq!(saved["links"][0]["restrictDM"], true);
        assert_eq!(saved["links"][0]["hideActivity"], true);
        let release = FamilyChange::Restrict {
            child: 11,
            setting: Restriction::Activity(false),
        }
        .body(12, &saved)
        .unwrap();
        assert_eq!(release, json!({"action":"restrict","childId":11,"hideActivity":false}));
    }
}

#[test]
fn identity_consent_eligibility_and_public_evidence_are_all_required() {
    let ok = "https://example.org/proof";
    assert!(identity_proof(true, true, false, ok).is_some());
    assert!(identity_proof(true, false, false, ok).is_none());
    assert!(identity_proof(false, true, false, ok).is_none());
    assert!(identity_proof(true, true, true, ok).is_none());
    for url in [
        "https://user@example.org",
        "javascript:foo",
        "https://127.0.0.1",
        "https://demo.lan",
    ] {
        assert!(identity_proof(true, true, false, url).is_none());
    }
}

#[test]
fn disabled_empty_duplicate_and_inconsistent_offers_stay_closed() {
    let mut slot = Offers::default();
    for data in [
        json!({}),
        json!({"offers":[]}),
        json!({"balance":500,"offers":[offer("badge"),offer("badge")]}),
    ] {
        slot.replace(&data, false, day());
        assert!(slot.current.is_empty());
    }
    for (key, value) in [
        ("cost", json!(0)),
        ("quantity", json!(2)),
        ("stock", json!(-1)),
        ("period", json!("year")),
    ] {
        let mut raw = offer("badge");
        raw[key] = value;
        assert!(Offer::parse(&raw, false, Some(150), day()).is_none());
    }
    for (key, value) in [
        ("stock", json!(0)),
        ("claimed", json!(true)),
        ("ready", json!(false)),
        ("progress", json!(0)),
    ] {
        let mut raw = offer("badge");
        raw[key] = value;
        assert!(!Offer::parse(&raw, false, Some(150), day()).unwrap().ready);
    }
    assert!(!Offer::parse(&offer("fuel"), false, Some(24), day()).unwrap().ready);
}

#[test]
fn trial_is_separate_free_short_and_never_available_twice() {
    let mut slot = Offers::default();
    slot.replace(&list(), true, day());
    assert_eq!(slot.current.len(), 1);
    let trial = slot.current[0].clone();
    assert_eq!((trial.product, trial.quantity, trial.cost), ("trial", 3, 0));
    assert!(trial.ready);
    let mut raw = offer("trial");
    raw["claimed"] = json!(true);
    assert!(!Offer::parse(&raw, true, Some(1), day()).unwrap().ready);
    for (key, value) in [("cost", json!(1)), ("quantity", json!(8))] {
        let mut raw = offer("trial");
        raw[key] = value;
        assert!(Offer::parse(&raw, true, Some(1), day()).is_none());
    }
}

#[test]
fn task_thresholds_and_utc_rollover_lock_stale_confirmations() {
    let mut slot = Offers::default();
    slot.replace(&list(), false, day());
    assert_eq!(slot.current.len(), 5);
    for product in ["daily-mix", "daily-streak", "monthly"] {
        let mut raw = offer(product);
        raw["progress"] = json!(0);
        assert!(!Offer::parse(&raw, false, Some(50), day()).unwrap().ready);
    }
    let fuel = slot.current.iter().find(|o| o.product == "fuel").unwrap().clone();
    slot.select(&fuel);
    assert!(slot
        .confirm(owner(), &fuel, day().succ_opt().unwrap(), [0; 16])
        .is_none());
}

#[test]
fn two_steps_price_lock_idempotent_retry_and_matching_receipt() {
    let mut slot = Offers::default();
    slot.replace(&list(), false, day());
    let choice = slot.current[0].clone();
    assert!(slot.confirm(owner(), &choice, day(), [0; 16]).is_none());
    slot.select(&choice);
    let mut wrong = choice.clone();
    wrong.cost += 1;
    assert!(slot.confirm(owner(), &wrong, day(), [0; 16]).is_none());
    let first = slot.confirm(owner(), &choice, day(), [0; 16]).unwrap();
    assert_eq!(first["confirm"], true);
    assert_eq!(first["requestId"], "00000000-0000-4000-8000-000000000000");
    assert!(slot.confirm(owner(), &choice, day(), [0; 16]).is_none());
    slot.finish(false);
    slot.replace(&list(), false, day());
    slot.select(&choice);
    let second = slot.confirm(owner(), &choice, day(), [2; 16]).unwrap();
    assert_eq!(first, second);
    assert!(choice.receipt(&json!({"receipt":uuid_v4([2;16]),"product":"badge"})));
    assert!(!choice.receipt(&json!({"receipt":uuid_v4([2;16]),"product":"fuel"})));
    assert!(!choice.receipt(&json!({"product":"badge"})));
    slot.finish(true);
    assert!(slot.current.is_empty());
}
