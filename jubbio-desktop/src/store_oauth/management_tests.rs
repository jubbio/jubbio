use super::*;
use serde_json::json;

fn manager() -> Value {
    json!({"owner": false, "settings": {"owner_installs_only": false}, "management_requires_2fa": true})
}

fn explain(policy: Option<Value>, two_factor: Option<Value>, expected_reads: usize) -> Issue {
    let mut paths = Vec::new();
    let issue = install_issue(
        Some("9007199254740993"),
        Some(403),
        &json!({"error": "access_denied", "error_description": "Not allowed"}),
        |path, timeout| {
            assert_eq!(timeout, Duration::from_millis(3500));
            paths.push(path.to_owned());
            match path {
                "/api/v1/guilds/9007199254740993/tools" => policy.clone(),
                "/api/v1/auth/2fa/status" => two_factor.clone(),
                _ => panic!("unexpected read {path}"),
            }
        },
    );
    assert_eq!(
        paths,
        ["/api/v1/guilds/9007199254740993/tools", "/api/v1/auth/2fa/status"][..expected_reads]
    );
    issue.unwrap()
}

#[test]
fn only_a_guild_bot_approval_refused_with_the_oauth_error_looks_up_policy() {
    let refusal = json!({"error":"access_denied"});
    for (guild, status, body) in [
        (None, Some(403), refusal.clone()),
        (Some(""), Some(403), refusal.clone()),
        (Some("10"), None, Value::Null),
        (Some("10"), Some(400), refusal.clone()),
        (Some("10"), Some(401), refusal.clone()),
        (Some("10"), Some(429), refusal.clone()),
        (Some("10"), Some(403), json!({"error":"invalid_scope"})),
        (
            Some("10"),
            Some(403),
            json!({"message":"access_denied","code":"access_denied"}),
        ),
    ] {
        assert_eq!(
            install_issue(guild, status, &body, |_, _| panic!("unexpected read")),
            None
        );
    }
    for id in ["10/../11", "0", "-10", "010"] {
        assert_eq!(
            install_issue(Some(id), Some(403), &refusal, |_, _| panic!("unsafe path")),
            Some(Issue::Denied)
        );
    }
}

#[test]
fn owner_only_outranks_two_factor_and_exempts_the_owner() {
    let mut policy = manager();
    policy["settings"]["owner_installs_only"] = json!(true);
    assert_eq!(explain(Some(policy.clone()), None, 1), Issue::OwnerOnly);
    for owner in [json!(true), Value::Null, json!("false")] {
        policy["owner"] = owner;
        assert_eq!(explain(Some(policy.clone()), None, 1), Issue::Denied);
    }
}

#[test]
fn two_factor_requires_explicitly_disabled_account_and_an_applicable_rule() {
    for (status, expected) in [
        (Some(json!({"enabled":false})), Issue::TwoFactor),
        (Some(json!({"enabled":true})), Issue::Denied),
        (Some(json!({"enabled":"false"})), Issue::Denied),
        (Some(json!({})), Issue::Denied),
        (None, Issue::Denied),
    ] {
        assert_eq!(explain(Some(manager()), status, 2), expected);
    }
    let mut policy = manager();
    policy["management_requires_2fa"] = json!(false);
    assert_eq!(explain(Some(policy), None, 1), Issue::Denied);
}

#[test]
fn incomplete_or_unavailable_policy_cannot_explain_a_refusal() {
    for policy in [
        None,
        Some(Value::Null),
        Some(json!({"owner": false, "management_requires_2fa": true})),
        Some(json!({"management_requires_2fa": true, "settings":{"owner_installs_only":true}})),
        Some(json!({"owner": false, "settings":{"owner_installs_only":false}})),
    ] {
        assert_eq!(explain(policy, None, 1), Issue::Denied);
    }
}
