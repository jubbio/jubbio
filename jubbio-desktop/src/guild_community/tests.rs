use super::*;

#[test]
fn password_is_not_permission_or_authorization_to_join_voice() {
    let mut e = Entry {
        protected: true,
        admitted: false,
        admissions: None,
    };
    assert_eq!(check(&e, true, true, true, false, false), Step::AskPassword);
    e.admitted = true;
    assert_eq!(check(&e, false, true, true, false, true), Step::Denied);
    assert_eq!(check(&e, true, false, true, false, true), Step::Denied);
    assert_eq!(check(&e, true, false, false, false, false), Step::Approved);
    assert!(!password_valid(&"ö".repeat(37), true));
    assert!(password_valid("       x", true));
    assert!(!password_valid("short", true));
    let missing = serde_json::from_str::<Entry>(r#"{"admitted":true}"#);
    assert!(missing.is_err());
}

#[test]
fn age_rechecked_even_after_entry_and_even_for_owner() {
    let e = Entry {
        protected: true,
        admitted: true,
        admissions: Some(31),
    };
    assert_eq!(check(&e, true, true, true, true, false), Step::AskAge);
    assert_eq!(check(&e, true, true, true, true, true), Step::Approved);
    assert_eq!(check(&e, false, true, true, true, true), Step::Denied);
}

#[test]
fn admission_bound_accounts_for_round_trip_and_sleep() {
    let now = Lease::start();
    assert!(now.limit(None).is_some());
    assert!(now.limit(Some(0)).is_none());
    assert!(now.limit(Some(14_400_001)).is_none());
    let mut lease = now.limit(Some(14_400_000)).unwrap();
    assert!(!lease.expired());
    lease.wall = SystemTime::now() - Duration::from_secs(14_410);
    assert!(lease.expired());
    let mut lag = now;
    lag.start -= Duration::from_secs(5);
    assert!(lag.limit(Some(4_000)).is_none());
}

#[test]
fn extra_appeal_cannot_overwrite_or_review_as_member() {
    assert!(appeal_payload(false, true, "", "accepted", " Why? ")
        .unwrap()
        .get("decision")
        .is_none());
    assert!(appeal_payload(false, true, "pending", "", "why").is_none());
    assert!(appeal_payload(true, true, "pending", "accepted", "review").is_some());
    assert!(appeal_payload(true, false, "pending", "accepted", "review").is_none());
}
#[test]
fn extra_emoji_requires_two_distinct_authorized_servers() {
    assert!(transfer_allowed("12", "13", "15", true, true));
    assert!(!transfer_allowed("12", "12", "15", true, true));
    assert!(!transfer_allowed("12", "13", "15", false, true));
    assert!(!transfer_allowed("12", "13", "15", true, false));
}
#[test]
fn extra_trophy_requires_eligible_rank_and_purchase_confirmation() {
    assert!(award_payload("placement", 8, "4", false, false).is_none());
    assert!(award_payload("first_purchase", 8, "", false, false).is_none());
    assert_eq!(
        award_payload("first_purchase", 8, "", true, false).unwrap()["community_confirmed"],
        true
    );
    assert_eq!(
        award_payload("first_purchase", 8, "", false, true).unwrap()["revoke"],
        true
    );
    assert_eq!(
        award_payload("bug_hunter", 8, "10", false, false).unwrap()["accepted_reports"],
        10
    );
}

#[test]
fn age_check_only_accepts_an_explicit_adult_decision() {
    assert_eq!(Step::age_status(Some("adult")), Step::AskAge);
    assert_eq!(Step::age_status(Some("minor")), Step::Minor);
    assert_eq!(Step::age_status(Some("missing")), Step::MissingBirth);
    assert_eq!(Step::age_status(None), Step::AgeUnavailable);
    assert_eq!(Step::age_status(Some("unexpected")), Step::AgeUnavailable);
}
