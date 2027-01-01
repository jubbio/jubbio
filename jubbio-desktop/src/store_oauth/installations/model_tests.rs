use super::*;

const APP: &str = "9007199254740993";

fn fixture() -> Options {
    serde_json::from_value(json!({
        "application_id":APP, "bot_user_id":121, "name":"Atlas", "client_id":"atlas",
        "targets":{"guild":true,"group_dm":true,"personal":true}, "installed":false,
        "groups":[{"id":"67","name":"Design"},{"id":"68","name":"Games"}]
    }))
    .unwrap()
}

#[test]
fn store_and_profile_respect_distinct_server_scopes_and_independent_targets() {
    let store = fixture().bind(APP, None, 10).unwrap();
    assert!(store.guild() && store.group());
    assert_eq!(store.personal(), Some(Mode::Personal));
    let profile = fixture().bind(APP, Some(vec![]), 10).unwrap();
    assert!(!profile.guild() && profile.group());
    assert_eq!(profile.personal(), Some(Mode::Personal));
    let mut profile = fixture().bind(APP, Some(vec!["25".into()]), 10).unwrap();
    assert!(profile.guild());
    profile.client_id.clear();
    assert!(!profile.guild());
    profile.targets.personal = false;
    profile.targets.group_dm = false;
    assert!(!profile.group() && profile.personal().is_none());
    profile.installed = true;
    assert_eq!(profile.personal(), Some(Mode::Remove));
}

#[test]
fn rejected_mismatched_application_and_ambiguous_group_ids() {
    assert!(fixture().bind("76", None, 1).is_none());
    for id in ["", "/12", "012", "+12", "12/abc", "-12", "0", "9223372036854775808"] {
        assert!(!valid_id(id));
    }
    let mut options = fixture();
    options.groups.push(options.groups[0].clone());
    options.groups.push(Group {
        id: "../9".into(),
        name: String::new(),
        icon: String::new(),
    });
    let bound = options.bind(APP, None, 1).unwrap();
    assert_eq!(bound.groups.len(), 2);
    assert_eq!(bound.groups[1].id, "68");
}

#[test]
fn history_consent_belongs_to_one_group_and_one_session() {
    let options = fixture();
    let mut state = Consent::new(options.bot, Mode::Group, options.groups, 1, 9);
    state.grant("67", true);
    assert!(state.begin(9).is_none());
    state.select("99");
    assert!(state.selected.is_empty());
    state.select("67");
    assert!(state.begin(9).is_none());
    state.grant("67", true);
    assert!(state.enabled());
    state.select("68");
    state.grant("67", true);
    assert!(state.begin(9).is_none());
    state.grant("68", true);
    assert!(state.begin(10).is_none());
    let request = state.begin(9).unwrap();
    assert_eq!(request.mode, Mode::Group);
    assert_eq!(request.path, "/api/v1/dm/68/group/access");
    assert_eq!(
        request.body,
        Some(json!({
            "action":"install","application_id":APP,"user_id":121,"accept_history_access":true
        }))
    );
    assert!(state.begin(9).is_none());
    state.select("67");
    assert_eq!(state.selected, "68");
    state.busy = false;
    state.failed = true;
    state.select("67");
    assert!(!state.failed && !state.enabled());
}

#[test]
fn navigating_away_only_dismisses_consent_before_submit_or_after_a_failed_request() {
    let mut state = Consent::new(fixture().bot, Mode::Personal, vec![], 5, 6);
    assert!(state.can_dismiss());
    assert!(state.begin(6).is_some());
    assert!(!state.can_dismiss());
    state.busy = false;
    state.failed = true;
    assert!(state.can_dismiss());
}

#[test]
fn personal_install_and_removal_never_send_a_channel_or_grant_history() {
    for mode in [Mode::Personal, Mode::Remove] {
        let options = fixture();
        let mut state = Consent::new(options.bot, mode, vec![], 2, 8);
        let request = state.begin(8).unwrap();
        assert_eq!(request.mode, mode);
        assert_eq!(request.path, format!("/api/v1/bot-installations/{APP}"));
        assert_eq!(request.body, (mode == Mode::Personal).then(|| json!({"confirm":true})));
        assert!(state.begin(8).is_none());
        assert!(!state.allow);
    }
}
