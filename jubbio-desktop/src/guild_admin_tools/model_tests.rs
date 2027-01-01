use super::*;

#[test]
fn duplicate_is_unique_and_counts_browser_utf16_units() {
    let source = "🔵".repeat(32);
    let first = duplicate_name(&source, "kopyası", &[]);
    let second = duplicate_name(&source, "kopyası", &[first.clone()]);
    assert!(first.ends_with("kopyası"));
    assert!(second.ends_with("kopyası 2"));
    assert_eq!(first.encode_utf16().count(), 32);
    assert_eq!(second.encode_utf16().count(), 32);
    assert_eq!(duplicate_name("  Team ", "copy", &[" team COPY ".to_owned()]), "Team copy 2");
    let mixed = duplicate_name(&"🎈".repeat(30), "copy", &[]);
    assert_eq!(mixed.encode_utf16().count(), 31);
}

#[test]
fn deadline_distinguishes_permanent_expired_and_live_bans() {
    let now = "2031-01-01T01:00:00Z".parse().unwrap();
    assert_eq!(deadline(None, now), Deadline::Permanent);
    assert_eq!(deadline(Some("2031-01-01T01:00:00Z"), now), Deadline::Expired);
    assert_eq!(
        deadline(Some("2031-01-01T03:01:02+01:00"), now),
        Deadline::Remaining { days: 0, clock: "01:01:02".into() }
    );
    assert_eq!(deadline(Some("broken"), now), Deadline::Invalid);
    assert_eq!(deadline(Some(""), now), Deadline::Permanent);
}

#[test]
fn countdown_splits_days_and_rounds_up_until_the_last_millisecond() {
    assert_eq!(countdown(0), Deadline::Expired);
    assert_eq!(countdown(1), Deadline::Remaining { days: 0, clock: "00:00:01".into() });
    assert_eq!(countdown(86_399_999), Deadline::Remaining { days: 1, clock: "00:00:00".into() });
    assert_eq!(countdown(172_800_001), Deadline::Remaining { days: 2, clock: "00:00:01".into() });
}

#[test]
fn channel_link_never_carries_invites_or_untrusted_path_segments() {
    assert_eq!(link("12", "30").unwrap(), "https://jubbio.com/app/server/12/30");
    assert!(link("../12", "30").is_none());
    assert!(link("12", "30?code=X").is_none());
}

fn role(id: &str, position: i64) -> Role {
    Role {
        id: id.into(),
        name: "player".into(),
        position,
        requires_2fa: false,
        slowmode_exempt: false,
        secondary_color: None,
        fuel_assignment: false,
        grants: None,
    }
}
fn tools() -> Tools {
    Tools {
        owner: true,
        settings: Preferences {
            join_assurance: 1,
            owner_installs_only: true,
            emoji_copy_enabled: false,
            widget_invite: "invite".into(),
        },
        roles: vec![role("11", 1), role("12", 2), role("13", 3)],
        rooms: vec![],
        assignable: HashMap::from([("12".into(), true)]),
        slowmode_exempt: false,
    }
}
fn flags() -> HashMap<String, Safety> {
    ["11", "12", "13"]
        .into_iter()
        .map(|id| (id.to_owned(), Safety::default()))
        .collect()
}

#[test]
fn full_role_management_hides_delegation() {
    assert!(show_role_grants(0));
    assert!(show_role_grants(crate::permissions::MANAGE_CHANNELS));
    assert!(!show_role_grants(crate::permissions::MANAGE_ROLES));
    assert!(!show_role_grants(crate::permissions::ADMINISTRATOR));
}

#[test]
fn grant_hints_distinguish_fuel_rank_and_ineligible_roles() {
    let mut data = tools();
    let flags = flags();
    let mut source = data.roles[2].clone();
    data.roles.push(role("14", 0));
    data.roles.push(role("15", 3));
    let (targets, hints) = data.grant_options(&source, &flags);
    assert!(targets.is_empty());
    assert_eq!(hints, ["guildTools.noLowerRoles"]);
    source.fuel_assignment = true;
    assert_eq!(data.grant_options(&source, &flags).1, ["guildTools.fuelGrantsDisabled", "guildTools.noLowerRoles"]);
    source = data.roles[0].clone();
    source.fuel_assignment = true;
    let (targets, hints) = data.grant_options(&source, &flags);
    assert!(targets.is_empty());
    assert_eq!(hints, ["guildTools.fuelGrantsDisabled"]);
    source.fuel_assignment = false;
    data.roles[1].fuel_assignment = true;
    data.roles[2].grants = Some(vec!["15".into()]);
    let (targets, hints) = data.grant_options(&source, &flags);
    assert!(targets.is_empty());
    assert_eq!(hints, ["guildTools.noGrantTargets"]);
    data.roles[2].grants = None;
    let (targets, hints) = data.grant_options(&source, &flags);
    assert_eq!(targets, [&data.roles[2]]);
    assert_eq!(hints, ["guildTools.roleHint"]);
    source.grants = Some(vec!["13".into()]);
    data.roles[2].position = 1;
    assert_eq!(data.grant_options(&source, &flags).0, [&data.roles[2]]);
}

#[test]
fn grants_exclude_self_managers_and_non_subordinate_roles() {
    let mut data = tools();
    let mut source = data.roles[0].clone();
    source.grants = Some(vec!["12".into()]);
    source.slowmode_exempt = true;
    let mut flags = flags();
    assert!(data.validate_role(&source, &flags));
    flags.get_mut("12").unwrap().bits = 1 << 41;
    assert!(!data.validate_role(&source, &flags));
    flags.get_mut("12").unwrap().bits = 0;
    data.roles[1].position = 1;
    assert!(!data.validate_role(&source, &flags));
    assert!(!data.can_grant("12", 1, 2));
    data.owner = false;
    assert!(data.can_grant("12", 1, 2));
    assert!(!data.can_grant("12", 1, 1));
    assert!(!data.can_grant("13", 1, 2));
    data.roles[1].fuel_assignment = true;
    assert!(!data.can_grant("12", 1, 2));
    assert_eq!(serde_json::to_value(source).unwrap()["slowmode_exempt"], true);
}

#[test]
fn settings_preserve_bot_restriction_and_role_assurance() {
    let mut d = tools();
    d.roles[0].requires_2fa = true;
    assert_eq!(serde_json::to_value(&d.roles[0]).unwrap()["requires_2fa"], true);
    d.settings.join_assurance = 3;
    assert!(d.settings.valid());
    assert_eq!(serde_json::to_value(&d.settings).unwrap()["owner_installs_only"], true);
    d.settings.join_assurance = 4;
    assert!(!d.settings.valid());
}

#[test]
fn personal_pins_keep_category_and_account_scope_and_original_indices() {
    let base = std::env::temp_dir().join(format!(
        "jubbio-local-pins-{}-{}",
        std::process::id(),
        Utc::now().timestamp_micros()
    ));
    fs::create_dir(&base).unwrap();
    let mut pins = Pins::default();
    pins.toggle(&base, 7, "10", "20", "31").unwrap();
    assert!(!Pins::load(&base, 8, "10").has("20", "31"));
    assert!(!Pins::load(&base, 7, "11").has("20", "31"));
    let mut loaded = Pins::load(&base, 7, "10");
    assert!(!loaded.has("21", "31"));
    let source = ["30", "31", "32"];
    let mut list: Vec<_> = source.iter().enumerate().collect();
    loaded.reorder("20", &mut list, |s| *s);
    assert_eq!(list[0], (1, &"31"));
    assert_eq!(source, ["30", "31", "32"]);
    loaded.toggle(&base, 7, "10", "20", "31").unwrap();
    assert!(!Pins::load(&base, 7, "10").has("20", "31"));
    fs::remove_file(Pins::path(&base, 7, "10").unwrap()).unwrap();
    fs::remove_dir(&base).unwrap();
}

#[test]
fn independent_preferences_preserve_false_zero_and_off() {
    use PreferenceChange::*;
    let saved = Preferences {
        join_assurance: 3,
        owner_installs_only: true,
        emoji_copy_enabled: true,
        widget_invite: "ABC-01".into(),
    };
    for (change, tab, expected) in [
        (JoinAssurance(0), "community", serde_json::json!({"join_assurance":0})),
        (
            OwnerInstallsOnly(false),
            "general",
            serde_json::json!({"owner_installs_only":false}),
        ),
        (
            EmojiCopyEnabled(false),
            "emojis",
            serde_json::json!({"emoji_copy_enabled":false}),
        ),
        (
            WidgetInvite(String::new()),
            "invites",
            serde_json::json!({"widget_invite":""}),
        ),
        (
            WidgetInvite("x_A-B".into()),
            "invites",
            serde_json::json!({"widget_invite":"x_A-B"}),
        ),
    ] {
        assert_eq!(change.tab(), tab);
        assert_eq!(change.payload(&saved), Some(expected));
    }
    assert!(JoinAssurance(4).payload(&saved).is_none());
    assert!(OwnerInstallsOnly(true).payload(&saved).is_none());
    assert!(WidgetInvite("ABC-01".into()).payload(&saved).is_none());
    for code in ["bad/code", "abcdefghijk", "!", "🎈"] {
        assert!(WidgetInvite(code.into()).payload(&saved).is_none());
    }
    assert!(saved.embed(false, "91").is_none());
    assert!(saved.embed(true, "91").is_some());
    assert!(saved.embed(true, "../").is_none());
}

#[test]
fn embed_requires_owner_and_does_not_expose_invite_in_frame_url() {
    let mut d = tools().settings;
    assert!(d.embed(false, "10").is_none());
    let frame = d.embed(true, "10").unwrap();
    assert!(!frame.contains("invite"));
    assert!(frame.contains("/embed/guild/10"));
    assert!(frame.contains(r#"width="320" height="96""#));
    d.widget_invite = "bad/code".into();
    assert!(!d.valid());
    d.widget_invite.clear();
    assert!(d.valid() && d.embed(true, "10").is_none());
}

#[test]
fn gradient_round_trip() {
    let mut role = role("11", 1);
    role.secondary_color = secondary_rgb("#00ffff");
    assert_eq!(secondary_rgb("00FfFf"), Some(0x00ffff));
    assert_eq!(secondary_rgb("  #000000 "), Some(0));
    assert!(secondary_rgb("ffffffaa").is_none());
    assert!(secondary_rgb("ZZ").is_none());
    assert_eq!(
        serde_json::from_value::<Role>(serde_json::to_value(&role).unwrap()).unwrap(),
        role
    );
}

#[test]
fn fuel_role_cannot_delegate_or_be_an_auto_assigned_or_powerful_role() {
    let data = tools();
    let mut role = data.roles[0].clone();
    role.fuel_assignment = true;
    let mut flags = flags();
    assert!(data.validate_role(&role, &flags));
    role.grants = Some(vec!["12".into()]);
    assert!(!data.validate_role(&role, &flags));
    role.grants = None;
    flags.get_mut("11").unwrap().default = true;
    assert!(!data.validate_role(&role, &flags));
    flags.get_mut("11").unwrap().default = false;
    flags.get_mut("11").unwrap().bits = 1 << 3;
    assert!(!data.validate_role(&role, &flags));
}

#[test]
fn member_gradient_uses_the_existing_highest_colored_role_only() {
    let roles = vec!["40".to_string(), "20".to_string(), "30".to_string()];
    let catalog = HashMap::from([
        ("40".into(), serde_json::json!({"position":3,"color":123456})),
        ("20".into(), serde_json::json!({"position":"1","color":0})),
        ("30".into(), serde_json::json!({"position":"2","color":"#FF0042"})),
    ]);
    assert_eq!(color_role(&roles, &catalog, Some(0xff0042)), Some(("30", 0xff0042)));
    assert_eq!(color_role(&roles, &catalog, Some(123456)), None);
    assert_eq!(color_role(&[], &catalog, None), None);
}

#[test]
fn owner_draft_reset_toggle_and_partial_success_only_retry_unsaved_settings() {
    let mut original = role("11", 1);
    let mut d = RoleDraft::new(&original);
    assert!(!d.dirty());
    d.gradient(true);
    assert_eq!(d.value.secondary_color, Some(0x4f5ffa));
    d.value.secondary_color = Some(0x303abc);
    d.gradient(false);
    d.gradient(true);
    assert_eq!(d.value.secondary_color, Some(0x303abc));
    d.value.requires_2fa = true;
    d.value.slowmode_exempt = true;
    assert_eq!(d.payload(), serde_json::json!({
        "requires_2fa": true, "slowmode_exempt": true, "fuel_assignment": false,
        "secondary_color": 0x303abc, "grants": null
    }));
    use RoleUpdate::*;
    assert_eq!(RoleDraft::steps(Some(&d), true), [Fields, Settings]);
    assert_eq!(RoleDraft::steps(Some(&d), false), [Settings]);
    d.reset();
    assert!(!d.dirty());
    original.fuel_assignment = true;
    d.synchronize(&original);
    d.toggle_grant("12");
    assert!(!d.dirty());
    d.value.fuel_assignment = false;
    d.toggle_grant("12");
    assert!(d.dirty());
    assert_eq!(RoleDraft::steps(Some(&d), true), [Settings, Fields]);
    d.acknowledge();
    assert_eq!(RoleDraft::steps(Some(&d), true), [Fields]);
    assert!(RoleDraft::steps(Some(&d), false).is_empty());
}

#[test]
fn owner_draft_keeps_local_changes_after_refresh_and_validates_all_blockers() {
    let mut data = tools();
    let mut d = RoleDraft::new(&data.roles[0]);
    d.toggle_grant("12");
    d.toggle_grant("12");
    assert!(!d.dirty());
    d.value.requires_2fa = true;
    data.roles[0].position = 4;
    data.roles[0].secondary_color = Some(0x145676);
    d.synchronize(&data.roles[0]);
    assert!(d.value.requires_2fa);
    assert_eq!(d.value.position, 4);
    assert_eq!(d.value.secondary_color, Some(0x145676));
    assert!(!Safety { default: true, bits: 0 }.ordinary());
    for bit in 0..53 {
        let blocked = [1, 2, 3, 4, 5, 13, 19, 22, 23, 24, 33, 38, 40, 41, 42, 45, 46, 47].contains(&bit);
        assert_eq!(Safety { default: false, bits: 1u64 << bit }.ordinary(), !blocked, "bit {bit}");
    }
}

#[test]
fn grants_revalidate_hidden_fuel_delegated_and_duplicate_targets() {
    let mut data = tools();
    let mut d = RoleDraft::new(&data.roles[0]);
    d.toggle_grant("12");
    let safety = flags();
    assert!(data.validate_role(&d.value, &safety));
    data.roles[1].fuel_assignment = true;
    assert!(!data.validate_role(&d.value, &safety));
    data.roles[1].fuel_assignment = false;
    data.roles[1].grants = Some(vec!["13".into()]);
    assert!(!data.validate_role(&d.value, &safety));
    data.roles[1].grants = None;
    d.value.grants = Some(vec!["12".into(), "12".into()]);
    assert!(!data.validate_role(&d.value, &safety));
    d.value.grants = None;
    for n in 1..=109 {
        d.toggle_grant(&n.to_string());
    }
    assert_eq!(d.value.grants.as_ref().unwrap().len(), 100);
    d.toggle_grant("1");
    assert_eq!(d.value.grants.as_ref().unwrap().len(), 99);
}

#[test]
fn owner_preferences_keep_their_tab_and_validate_zero_false_and_invite_values() {
    use PreferenceChange::*;
    let original = Preferences { join_assurance: 3, owner_installs_only: true,
        emoji_copy_enabled: true, widget_invite: "hello".to_owned() };
    for (change, tab, changed) in [
        (JoinAssurance(0), "community", true),
        (JoinAssurance(1), "community", true),
        (JoinAssurance(2), "community", true),
        (JoinAssurance(3), "community", false),
        (JoinAssurance(4), "community", false),
        (OwnerInstallsOnly(false), "general", true),
        (OwnerInstallsOnly(true), "general", false),
        (EmojiCopyEnabled(false), "emojis", true),
        (EmojiCopyEnabled(true), "emojis", false),
        (WidgetInvite(String::new()), "invites", true),
        (WidgetInvite("hello".to_owned()), "invites", false),
        (WidgetInvite("test_9-5".to_owned()), "invites", true),
        (WidgetInvite("12345678901".to_owned()), "invites", false),
        (WidgetInvite("../home".to_owned()), "invites", false),
    ] {
        assert_eq!(change.tab(), tab);
        assert_eq!(change.changes(&original), changed);
    }
}

#[test]
fn delegated_dialog_closes_on_revocation_or_loss_of_eligible_roles() {
    let mut data = tools();
    assert!(!data.has_grant_roles());
    data.owner = false;
    assert!(data.has_grant_roles());
    assert!(data.can_grant("12", 100, 101));
    data.assignable.insert("12".into(), false);
    assert!(!data.has_grant_roles());
    assert!(!data.can_grant("12", 100, 101));
    data.assignable.insert("12".into(), true);
    data.roles[1].fuel_assignment = true;
    assert!(!data.has_grant_roles());
    data.roles.remove(1);
    assert!(!data.has_grant_roles());
}
