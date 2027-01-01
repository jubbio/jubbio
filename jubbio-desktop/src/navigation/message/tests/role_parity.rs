//! Window-level tests of role, ban and appeal controls against a local session.
use super::*;

const GUILD: &str = "88031";
const LOBBY: &str = "88032";
const ROLES: &str = "/api/v1/guilds/88031/roles";
const ROLE_FIELDS: &str = "/api/v1/guilds/88031/roles/101";
const POLICY: &str = "/api/v1/guilds/88031/tools";
const COMMUNITY_UPDATE: &str = "/api/v1/guilds/88031/update/general";
const OPTIONS: &str = "/api/v1/guilds/88031/tools/roles/101";
const REVIEWS: &str = "/api/v1/guilds/88031/appeals";
const REVIEW: &str = "/api/v1/guilds/88031/appeals/909";
const BAN: &str = "/api/v1/guilds/88031/members/ban";
type Writes = Arc<Mutex<Vec<(String, Value)>>>;

fn rooms() -> Value {
    json!([{"category_id":"0", "channels":[
        {"id":LOBBY,"name":"studio","type":"text","effective_permissions":"68608"}
    ]}])
}

fn local_server(reject_first: Option<&'static str>) -> (MockServer, Writes) {
    let writes: Writes = Arc::default();
    let record = writes.clone();
    let mut reject = reject_first;
    let mut pending = true;
    let mut roles = vec![
        json!({"id":"100","name":"all","position":0,"permissions":1024}),
        json!({"id":"101","name":"Editors","position":1,"permissions":1024,"color":5614335}),
        json!({"id":"102","name":"Members","position":2,"permissions":1024,"color":5672343}),
        json!({"id":"103","name":"Leads","position":3,"permissions":2199023255552_u64,
               "color":7340287,"hoist":true,"mentionable":true,"is_default":true}),
    ];
    let mut policy = json!({
        "join_assurance":0,"owner_installs_only":false,"widget_invite":"","emoji_copy_enabled":false
    });
    let mut settings = json!({
        "requires_2fa":false, "slowmode_exempt":false, "secondary_color":null,
        "fuel_assignment":false, "grants":[]
    });
    let server = MockServer::with_request(move |path, body| {
        let route = path.split('?').next().unwrap_or(path);
        if !body.is_null() && matches!(route, ROLES | ROLE_FIELDS | POLICY | COMMUNITY_UPDATE | OPTIONS | BAN | REVIEW) {
            record.lock().unwrap().push((route.to_owned(), body.clone()));
            if reject == Some(route) {
                reject = None;
                return ("400 Bad Request", json!({"message":"Retry update"}));
            }
        }
        let member = json!({
            "id":"701","guild_id":GUILD,"user_id":8701,"banned_by":7,
            "user":{"user_id":8701,"username":"member","display_name":"Editor"},
            "banned_reason":"Too many links","banned_at":"2026-12-30T08:40:00Z",
            "banned_until": (chrono::Utc::now()+chrono::Duration::hours(2)).to_rfc3339()
        });
        let result = match route {
            "/api/v1/auth/me/channel-age" => json!({"status":"adult"}),
            "/api/v1/guild-event-reminders" => json!({"events":[]}),
            "/api/v1/guilds/88031/channels" => rooms(),
            "/api/v1/guilds/88031/settings/general" => json!({"name":"Studio"}),
            COMMUNITY_UPDATE => json!({"success":true}),
            POLICY if !body.is_null() => {
                for (key, value) in body.as_object().unwrap() {
                    policy[key.as_str()] = value.clone();
                }
                policy.clone()
            }
            POLICY => {
                let editable = roles
                    .iter()
                    .map(|r| {
                        let mut options = json!({
                            "id":r["id"], "name":r["name"], "position":r["position"],
                            "requires_2fa":false, "slowmode_exempt":false, "secondary_color":null,
                            "fuel_assignment":false, "grants":[]
                        });
                        if r["id"] == "101" {
                            for (key, value) in settings.as_object().unwrap() {
                                options[key.as_str()] = value.clone();
                            }
                        }
                        options
                    })
                    .collect::<Vec<_>>();
                json!({"owner":true,"roles":editable,"rooms":[],"assignable":{},"slowmode_exempt":false,
                       "settings":policy})
            }
            ROLES if body.is_null() => json!({"roles":roles}),
            ROLES => {
                let mut created = body;
                created["id"] = json!("104");
                roles.push(created.clone());
                json!({"role":created})
            }
            ROLE_FIELDS => {
                for (key, value) in body.as_object().unwrap() {
                    roles[1][key.as_str()] = value.clone();
                }
                json!({"role":roles[1]})
            }
            OPTIONS => {
                settings = body;
                json!({"success":true})
            }
            "/api/v1/guilds/88031/roles/101/preview" | "/api/v1/guilds/88031/roles/103/preview" => {
                let allowed = route.ends_with("/101/preview");
                json!({"groups":[{"id":"89","name":"Team","view":true,"channels":[
                    {"id":LOBBY,"name":"studio","type":"text","view":true,"send":false,
                     "connect":false,"read_history":allowed,"permissions":if allowed {"66560"} else {"1024"}}
                ]}]})
            }
            "/api/v1/guilds/88031/channels/88032/messages" => json!({"messages":[{
                "id":"769","channel_id":LOBBY,"guild_id":GUILD,"content":"Visible history",
                "created_at":"2026-12-01T12:00:00Z","author_id":"7"
            }]}),
            "/api/v1/guilds/88031/members/banned" => {
                let mut banned = vec![json!({"id":"702","guild_id":GUILD,"user_id":8702,"banned_by":7,
                    "banned_at":"2026-12-30T08:40:00Z","user":{"user_id":8702,"username":"other"}})];
                if pending {
                    banned.insert(0, member);
                }
                json!({"banned_members":banned})
            }
            REVIEWS if pending => json!({"appeals":[{
                "id":"909","guild_id":GUILD,"user_id":8701,"active":true,"decision":"pending",
                "reason":"The second message was an accident.","ban":member
            }], "has_more":false}),
            REVIEWS => json!({"appeals":[],"has_more":false}),
            REVIEW => {
                pending = false;
                json!({"success":true})
            }
            BAN => json!({"success":true}),
            _ => return response(path),
        };
        ("200 OK", result)
    });
    (server, writes)
}

fn paint(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear();
        });
    }
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    server: &MockServer,
    tab: &'static str,
) -> (Entity<HomeView>, &'a mut VisualTestContext) {
    let (view, cx) = fixture(cx, server);
    cx.simulate_resize(size(px(1600.), px(1700.)));
    view.update(cx, |home, cx| {
        let idx = home.server.as_ref().unwrap().guild;
        let guild = &mut home.data_mut().unwrap().guilds[idx];
        guild.id = GUILD.into();
        guild.name = "Studio".into();
        guild.is_owner = Some(true);
        guild.permissions = Some(crate::permissions::ALL.to_string());
        let state = home.server.as_mut().unwrap();
        state.channel = Some(LOBBY.into());
        state.set_channels(Fetch::Ready(serde_json::from_value(rooms()).unwrap()));
        home.realtime.status = crate::gateway::ConnectionStatus::Connected;
        home.realtime.snapshot_ready = true;
        home.open_server_settings(GUILD.into(), cx);
        home.select_server_tab(tab, cx);
        cx.notify();
    });
    paint(cx);
    view.update(cx, |home, _| {
        assert_eq!(home.server_settings.as_ref().unwrap().active, tab);
        assert!(home.resolved_guild_access(GUILD).owner);
    });
    (view, cx)
}

fn click(cx: &mut VisualTestContext, control: &'static str) {
    let bounds = cx.debug_bounds(control).unwrap_or_else(|| panic!("Missing {control}"));
    let point = bounds.center();
    let viewport = cx.update(|window, _| window.viewport_size());
    assert!(
        bounds.size.width > px(0.)
            && bounds.size.height > px(0.)
            && point.x > px(0.)
            && point.x < viewport.width
            && point.y > px(0.)
            && point.y < viewport.height,
        "Cannot click {control} at {bounds:?} in {viewport:?}"
    );
    cx.simulate_mouse_move(point, None, Modifiers::none());
    cx.simulate_click(point, Modifiers::none());
    paint(cx);
}

fn save_bar(cx: &mut VisualTestContext, save: bool) {
    cx.executor().advance_clock(Duration::from_millis(350));
    paint(cx);
    let bar = cx.debug_bounds("setting-panel-save-bar").expect("dirty form save bar");
    let offset: f32 = if save { 0.25 } else { -0.25 };
    cx.simulate_click(
        gpui::point(bar.center().x + bar.size.width * offset, bar.center().y),
        Modifiers::none(),
    );
    paint(cx);
}

fn last_option(cx: &mut VisualTestContext, selector: &'static str) {
    click(cx, selector);
    let choices = cx.debug_bounds("select-content").expect("select menu");
    cx.simulate_click(
        gpui::point(choices.center().x, choices.bottom() - px(18.)),
        Modifiers::none(),
    );
    paint(cx);
    assert!(cx.debug_bounds("select-content").is_none());
}

fn permission_query(cx: &mut VisualTestContext, term: &str) {
    click(cx, "ss-perm-search");
    cx.simulate_keystrokes("secondary-a");
    if term.is_empty() {
        cx.simulate_keystrokes("backspace");
    } else {
        cx.simulate_input(term);
    }
    paint(cx);
}

fn editor(home: &HomeView) -> &crate::server_settings_roles::RoleForm {
    home.server_settings
        .as_ref()
        .unwrap()
        .roles
        .as_ref()
        .unwrap()
        .form
        .as_ref()
        .unwrap()
}

#[gpui::test]
fn role_preview_switch_discards_visible_history_from_the_same_room(cx: &mut TestAppContext) {
    let (server, writes) = local_server(None);
    let (view, cx) = open(cx, &server, "roles");
    let history = || {
        server
            .requests
            .lock()
            .unwrap()
            .iter()
            .filter(|p| p.contains("/channels/88032/messages"))
            .cloned()
            .collect::<Vec<_>>()
    };
    click(cx, "ss-role-view-101");
    assert!(server.saw("/api/v1/guilds/88031/roles/101/preview"));
    view.update(cx, |home, _| {
        assert!(home.server_settings.is_none());
        assert_eq!(home.preview_role_name(), Some("Editors"));
    });
    assert!(cx.debug_bounds("guest-message-769").is_some());
    let before = history();
    assert!(before
        .iter()
        .any(|p| p.split('?').next() == Some("/api/v1/guilds/88031/channels/88032/messages")));
    last_option(cx, "role-preview-selector");
    assert!(server.saw("/api/v1/guilds/88031/roles/103/preview"));
    assert!(cx.debug_bounds("role-notice-roleView.noHistory").is_some());
    assert!(cx.debug_bounds("guest-message-769").is_none());
    assert_eq!(history(), before);
    view.update(cx, |home, _| assert_eq!(home.preview_role_name(), Some("Leads")));
    click(cx, "role-preview-exit");
    view.update(cx, |home, _| {
        assert!(!home.is_role_preview());
        assert_eq!(home.open_scope(), Some((Some(GUILD.into()), LOBBY.into())));
    });
    assert!(writes.lock().unwrap().is_empty());
}

#[gpui::test]
fn role_id_copy_and_duplicate_submit_separate_actions(cx: &mut TestAppContext) {
    let (server, writes) = local_server(None);
    let (view, cx) = open(cx, &server, "roles");
    assert!(cx.debug_bounds("ss-role-duplicate-100").is_none());
    click(cx, "ss-role-copy-103");
    assert_eq!(
        cx.update(|_, app| app.read_from_clipboard().and_then(|item| item.text()))
            .as_deref(),
        Some("103")
    );
    view.update(cx, |home, _| {
        let roles = home.server_settings.as_ref().unwrap().roles.as_ref().unwrap();
        assert_eq!(roles.copied.as_deref(), Some("103"));
        assert!(roles.form.is_none());
    });
    click(cx, "ss-role-duplicate-103");
    view.update(cx, |home, cx| {
        let form = editor(home);
        assert!(form.editing_id.is_none() && form.orig.is_none());
        assert!(form.options.is_none() && form.members.is_none() && !form.is_default);
        assert!(form.name.read(cx).text().starts_with("Leads "));
        assert!(home.ss_any_dirty(cx));
    });
    assert!(writes.lock().unwrap().is_empty());
    // The emoji picker also shows a tooltip. It must own just one hover
    // listener so an animated icon can react to pointer entry and exit.
    cx.update(|window, _| window.activate_window());
    cx.simulate_window_hover(true);
    paint(cx);
    let icon = cx.debug_bounds("ss-role-icon-emoji").unwrap();
    cx.simulate_mouse_move(icon.center(), None, Modifiers::none());
    let entered = crate::ui::gif::hovered("ss-role-icon-emoji");
    paint(cx);
    let window = cx.update(|w, _| (w.is_window_active(), w.is_window_hovered(), w.mouse_position(), w.viewport_size()));
    assert!(crate::ui::gif::hovered("ss-role-icon-emoji"), "entered={entered} window={window:?} icon={icon:?}");
    click(cx, "ss-role-name-box");
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("Planners");
    save_bar(cx, true);
    assert!(cx.debug_bounds("ss-role-104").is_some());
    assert!(cx.debug_bounds("ss-role-103").is_some());
    let submitted = writes.lock().unwrap();
    assert_eq!(submitted.len(), 1);
    assert_eq!(submitted[0].0, ROLES);
    assert_eq!(
        submitted[0].1,
        json!({
            "name":"Planners", "color":7340287, "permissions":crate::permissions::MANAGE_ROLES,
            "hoist":true, "mentionable":true, "position":4
        })
    );
}

#[gpui::test]
fn role_delegation_survives_permission_toggle_and_revert(cx: &mut TestAppContext) {
    let (server, writes) = local_server(None);
    let (view, cx) = open(cx, &server, "roles");
    click(cx, "ss-role-101");
    click(cx, "ss-role-tab-permissions");
    assert!(cx.debug_bounds("role-grant-103").is_none());
    let grants = cx.debug_bounds("role-grant-102").expect("delegation choices");
    let first_permission = cx.debug_bounds("ss-perm-row-KICK_MEMBERS").expect("first member permission");
    assert!(grants.bottom() <= first_permission.top(), "delegation must precede member permissions");
    permission_query(cx, crate::i18n::tr("guildTools.delegation"));
    click(cx, "ss-perm-pill-members");
    click(cx, "role-grant-102");
    permission_query(cx, "");
    click(cx, "ss-perm-pill-important");
    click(cx, "ss-perm-row-MANAGE_ROLES");
    assert!(cx.debug_bounds("role-grant-102").is_none());
    click(cx, "ss-perm-row-MANAGE_ROLES");
    assert!(cx.debug_bounds("role-grant-102").is_some());
    click(cx, "ss-role-tab-general");
    click(cx, "ss-role-item-fuel");
    view.update(cx, |home, _| {
        let role = &editor(home).options.as_ref().unwrap().value;
        assert!(!role.fuel_assignment);
        assert_eq!(role.grants.as_deref().unwrap(), &["102"]);
    });
    save_bar(cx, true);
    click(cx, "ss-role-tab-permissions");
    permission_query(cx, crate::i18n::tr("guildTools.delegation"));
    click(cx, "ss-perm-pill-members");
    click(cx, "role-grant-102");
    permission_query(cx, "");
    view.update(cx, |home, cx| {
        assert!(home.ss_any_dirty(cx));
        assert!(editor(home)
            .options
            .as_ref()
            .unwrap()
            .value
            .grants
            .as_deref()
            .unwrap()
            .is_empty());
    });
    save_bar(cx, false);
    view.update(cx, |home, cx| {
        assert!(!home.ss_any_dirty(cx));
        assert_eq!(
            editor(home).options.as_ref().unwrap().value.grants.as_deref().unwrap(),
            &["102"]
        );
    });
    let submitted = writes.lock().unwrap();
    assert_eq!(submitted.len(), 1);
    assert_eq!(submitted[0].0, OPTIONS);
    assert_eq!(submitted[0].1["grants"], json!(["102"]));
    assert_eq!(submitted[0].1["fuel_assignment"], false);
}

#[gpui::test]
fn fuel_role_retries_then_releases_before_editing_fields(cx: &mut TestAppContext) {
    let (server, writes) = local_server(Some(OPTIONS));
    let (view, cx) = open(cx, &server, "roles");
    click(cx, "ss-role-101");
    click(cx, "ss-role-item-fuel");
    save_bar(cx, true);
    view.update(cx, |home, cx| {
        assert!(home.ss_any_dirty(cx) && !editor(home).saving);
        assert!(editor(home).options.as_ref().unwrap().value.fuel_assignment);
    });
    assert_eq!(writes.lock().unwrap().len(), 1);
    save_bar(cx, true);
    view.update(cx, |home, cx| {
        assert!(!home.ss_any_dirty(cx));
        assert!(editor(home).options.as_ref().unwrap().value.fuel_assignment);
    });
    click(cx, "ss-role-item-fuel");
    click(cx, "ss-role-item-hoist");
    save_bar(cx, true);
    view.update(cx, |home, cx| {
        assert!(!home.ss_any_dirty(cx) && editor(home).hoist);
        assert!(!editor(home).options.as_ref().unwrap().value.fuel_assignment);
    });
    let submitted = writes.lock().unwrap();
    assert_eq!(
        submitted.iter().map(|(route, _)| route.as_str()).collect::<Vec<_>>(),
        [OPTIONS, OPTIONS, OPTIONS, ROLE_FIELDS]
    );
    assert_eq!(submitted[0].1, submitted[1].1);
    assert_eq!(submitted[1].1["fuel_assignment"], true);
    assert_eq!(submitted[2].1["fuel_assignment"], false);
    assert_eq!(submitted[3].1, json!({"hoist":true}));
}

#[gpui::test]
fn owner_revocation_between_paint_and_save_drops_fuel_draft(cx: &mut TestAppContext) {
    let (server, writes) = local_server(None);
    let (view, cx) = open(cx, &server, "roles");
    click(cx, "ss-role-101");
    click(cx, "ss-role-item-fuel");
    cx.executor().advance_clock(Duration::from_millis(350));
    paint(cx);
    let bar = cx.debug_bounds("setting-panel-save-bar").unwrap();
    // A realtime permission update arrived after the bar was painted. Role
    // editing remains allowed, but owner-only options must not be submitted.
    view.update(cx, |home, cx| {
        assert!(home.ss_any_dirty(cx));
        home.stores.permissions.insert(
            GUILD.into(),
            json!({
                "bits":crate::permissions::MANAGE_ROLES.to_string(),"is_owner":false,"owner_bypass":false
            }),
        );
        let access = home.resolved_guild_access(GUILD);
        assert!(!access.owner && access.has(crate::permissions::MANAGE_ROLES));
    });
    cx.simulate_click(
        gpui::point(bar.center().x + bar.size.width * 0.25, bar.center().y),
        Modifiers::none(),
    );
    paint(cx);
    view.update(cx, |home, cx| {
        assert!(editor(home).options.is_none());
        assert!(!home.ss_any_dirty(cx));
    });
    assert!(cx.debug_bounds("ss-role-item-fuel").is_none());
    assert!(writes.lock().unwrap().is_empty());
    // Ordinary changes still go to the role endpoint, never to owner tools.
    click(cx, "ss-role-item-hoist");
    save_bar(cx, true);
    assert_eq!(
        *writes.lock().unwrap(),
        [(ROLE_FIELDS.to_owned(), json!({"hoist":true}))]
    );
}

#[gpui::test]
fn owner_install_policy_retries_a_refused_save_and_sends_an_explicit_false(cx: &mut TestAppContext) {
    let (server, writes) = local_server(Some(POLICY));
    let (view, cx) = open(cx, &server, "general");
    // The owner-only switch follows the discovery and upload sections.
    cx.simulate_resize(size(px(1600.), px(2800.)));
    paint(cx);
    assert!(cx.debug_bounds("ss-join-assurance").is_none());
    click(cx, "ss-owner-installs");
    view.update(cx, |home, _| assert!(home.ss_owner_dirty("general")));
    save_bar(cx, true);
    view.update(cx, |home, _| {
        assert!(home.ss_owner_dirty("general") && !home.ss_owner_saving("general"))
    });
    assert_eq!(writes.lock().unwrap().len(), 1);
    save_bar(cx, true);
    view.update(cx, |home, cx| assert!(!home.ss_any_dirty(cx)));
    click(cx, "ss-owner-installs");
    save_bar(cx, true);
    view.update(cx, |home, cx| assert!(!home.ss_any_dirty(cx)));
    let on = (POLICY.to_owned(), json!({"owner_installs_only":true}));
    assert_eq!(
        *writes.lock().unwrap(),
        [
            on.clone(),
            on,
            (POLICY.to_owned(), json!({"owner_installs_only":false}))
        ]
    );
}

#[gpui::test]
fn join_assurance_failure_blocks_community_and_retry_only_sends_submitted_edits(cx: &mut TestAppContext) {
    let (server, writes) = local_server(Some(POLICY));
    let (view, cx) = open(cx, &server, "community");
    last_option(cx, "ss-join-assurance");
    view.update(cx, |home, cx| {
        home.server_settings.as_mut().unwrap().community.as_mut().unwrap().is_community = true;
        cx.notify();
    });
    save_bar(cx, true);
    let policy = (POLICY.to_owned(), json!({"join_assurance":3}));
    assert_eq!(*writes.lock().unwrap(), [policy.clone()]);
    view.update(cx, |home, cx| {
        assert!(home.ss_owner_dirty("community") && home.ss_community_dirty());
        home.ss_tab_save("community", cx);
        assert!(home.ss_owner_saving("community") && !home.ss_community_saving());
        // Edit the form before the policy callback can run.
        let form = home.server_settings.as_mut().unwrap().community.as_mut().unwrap();
        form.is_community = false;
        form.system_flags = 4;
        cx.notify();
    });
    paint(cx);
    assert_eq!(*writes.lock().unwrap(), [
        policy.clone(), policy, (COMMUNITY_UPDATE.to_owned(), json!({"is_community":true})),
    ]);
    view.update(cx, |home, _| {
        assert!(!home.ss_owner_dirty("community") && home.ss_community_dirty());
        let form = home.server_settings.as_ref().unwrap().community.as_ref().unwrap();
        assert!(form.base_is_community && !form.is_community);
        assert_eq!(form.base_system_flags, 0);
    });
    save_bar(cx, true);
    view.update(cx, |home, cx| assert!(!home.ss_any_dirty(cx)));
    let submitted = writes.lock().unwrap();
    assert_eq!(submitted.len(), 4);
    assert_eq!(submitted[3], (
        COMMUNITY_UPDATE.to_owned(), json!({"is_community":false, "system_channel_flags":4}),
    ));
}

#[gpui::test]
fn join_assurance_resets_and_survives_disconnect_but_not_ownership_transfer(cx: &mut TestAppContext) {
    let (server, writes) = local_server(None);
    let (view, cx) = open(cx, &server, "community");
    assert!(cx.debug_bounds("ss-owner-installs").is_none());
    last_option(cx, "ss-join-assurance");
    view.update(cx, |home, _| {
        assert!(home.ss_owner_dirty("community") && !home.ss_community_dirty())
    });
    save_bar(cx, false);
    view.update(cx, |home, cx| assert!(!home.ss_any_dirty(cx)));
    assert!(writes.lock().unwrap().is_empty());

    last_option(cx, "ss-join-assurance");
    for online in [false, true] {
        view.update(cx, |home, cx| {
            home.realtime.status = if online {
                crate::gateway::ConnectionStatus::Connected
            } else {
                crate::gateway::ConnectionStatus::Disconnected
            };
            cx.notify();
        });
        paint(cx);
        assert_eq!(cx.debug_bounds("ss-join-assurance").is_some(), online);
        view.update(cx, |home, _| assert!(home.ss_owner_dirty("community")));
    }
    save_bar(cx, true);
    let high = (POLICY.to_owned(), json!({"join_assurance":3}));
    assert_eq!(*writes.lock().unwrap(), [high.clone()]);
    click(cx, "ss-join-assurance");
    let options = cx.debug_bounds("select-content").unwrap();
    cx.simulate_click(
        gpui::point(options.center().x, options.top() + px(18.)),
        Modifiers::none(),
    );
    paint(cx);
    save_bar(cx, true);
    let low = (POLICY.to_owned(), json!({"join_assurance":0}));
    assert_eq!(*writes.lock().unwrap(), [high.clone(), low.clone()]);

    last_option(cx, "ss-join-assurance");
    view.update(cx, |home, cx| {
        assert!(home.ss_owner_dirty("community"));
        home.stores.permissions.insert(
            GUILD.into(),
            json!({
                "bits":crate::permissions::MANAGE_GUILD.to_string(),"is_owner":false,"owner_bypass":false
            }),
        );
        let rights = home.resolved_guild_access(GUILD);
        assert!(!rights.owner && rights.has(crate::permissions::MANAGE_GUILD));
        cx.notify();
    });
    paint(cx);
    assert!(cx.debug_bounds("ss-join-assurance").is_none());
    view.update(cx, |home, cx| {
        assert!(!home.ss_any_dirty(cx));
        home.select_server_tab("general", cx);
    });
    paint(cx);
    assert!(cx.debug_bounds("ss-owner-installs").is_none());
    assert_eq!(*writes.lock().unwrap(), [high, low]);
}

#[gpui::test]
fn role_2fa_and_slowmode_use_their_own_search_results_and_one_update(cx: &mut TestAppContext) {
    let (server, writes) = local_server(None);
    let (view, cx) = open(cx, &server, "roles");
    click(cx, "ss-role-101");
    click(cx, "ss-role-tab-permissions");
    permission_query(cx, "2FA");
    assert!(cx.debug_bounds("ss-perm-pill-important").is_some());
    assert!(cx.debug_bounds("ss-role-item-slowmode-exempt").is_none());
    click(cx, "ss-role-item-mfa");
    permission_query(cx, crate::i18n::tr("guildTools.exempt"));
    assert!(cx.debug_bounds("ss-perm-pill-messages").is_some());
    assert!(cx.debug_bounds("ss-role-item-mfa").is_none());
    click(cx, "ss-role-item-slowmode-exempt");
    view.update(cx, |home, cx| {
        let options = &editor(home).options.as_ref().unwrap().value;
        assert!(options.requires_2fa && options.slowmode_exempt && home.ss_any_dirty(cx));
    });
    save_bar(cx, true);
    view.update(cx, |home, cx| {
        let options = &editor(home).options.as_ref().unwrap().value;
        assert!(options.requires_2fa && options.slowmode_exempt && !home.ss_any_dirty(cx));
    });
    let sent = writes.lock().unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, OPTIONS);
    assert_eq!(sent[0].1["requires_2fa"], true);
    assert_eq!(sent[0].1["slowmode_exempt"], true);
}

#[gpui::test]
fn role_gradient_retries_only_the_unsaved_color_and_closes_on_ownership_loss(cx: &mut TestAppContext) {
    let (server, writes) = local_server(Some(OPTIONS));
    let (view, cx) = open(cx, &server, "roles");
    click(cx, "ss-role-101");
    assert!(cx.debug_bounds("ss-role-secondary").is_none());
    click(cx, "role-gradient");
    click(cx, "ss-role-primary");
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("#125599");
    paint(cx);
    click(cx, "ss-role-color-preview");
    click(cx, "ss-role-secondary");
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("#11ZZ22");
    paint(cx);
    view.update(cx, |home, _| {
        let form = editor(home);
        assert_eq!(form.color, 0x125599);
        assert_eq!(form.options.as_ref().unwrap().value.secondary_color, Some(0x4f5ffa));
    });
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("#CC8833");
    paint(cx);
    click(cx, "ss-role-color-preview");
    view.update(cx, |home, _| {
        let form = editor(home);
        assert!(form.color_picker.is_none());
        assert_eq!(form.options.as_ref().unwrap().value.secondary_color, Some(0xcc8833));
    });
    save_bar(cx, true);
    view.update(cx, |home, cx| {
        let form = editor(home);
        assert_eq!(form.orig.as_ref().unwrap().color, 0x125599);
        assert!(home.ss_any_dirty(cx));
    });
    save_bar(cx, true);
    view.update(cx, |home, cx| assert!(!home.ss_any_dirty(cx)));
    click(cx, "ss-role-secondary");
    view.update(cx, |home, cx| {
        assert!(editor(home).color_picker.is_some());
        home.stores.permissions.insert(
            GUILD.into(),
            json!({
                "bits":crate::permissions::MANAGE_ROLES.to_string(),"is_owner":false,"owner_bypass":false
            }),
        );
        cx.notify();
    });
    paint(cx);
    view.update(cx, |home, cx| {
        let form = editor(home);
        assert!(form.color_picker.is_none() && form.options.is_none());
        assert_eq!(form.color, 0x125599);
        assert!(!home.ss_any_dirty(cx));
    });
    assert!(cx.debug_bounds("ss-role-secondary").is_none() && cx.debug_bounds("role-gradient").is_none());
    let sent = writes.lock().unwrap();
    assert_eq!(
        sent.iter().map(|(path, _)| path.as_str()).collect::<Vec<_>>(),
        [ROLE_FIELDS, OPTIONS, OPTIONS]
    );
    assert_eq!(sent[0].1, json!({"color":0x125599}));
    assert_eq!(sent[1].1, sent[2].1);
    assert_eq!(sent[2].1["secondary_color"], 0xcc8833);
}

#[gpui::test]
fn custom_ban_validates_duration_and_sends_selected_expiry(cx: &mut TestAppContext) {
    let (server, writes) = local_server(None);
    let (_view, cx) = open(cx, &server, "bans");
    assert!(cx.debug_bounds("ban-deadline-dated").is_some());
    assert!(cx.debug_bounds("ban-deadline-permanent").is_some());
    click(cx, "ss-bans-new");
    cx.simulate_input("8709");
    paint(cx);
    last_option(cx, "ss-ban-duration");
    assert!(cx.debug_bounds("ss-ban-invalid-duration").is_some());
    click(cx, "ss-ban-confirm");
    assert!(cx.debug_bounds("ss-ban-form").is_some());
    assert!(writes.lock().unwrap().is_empty());
    click(cx, "ss-ban-hours");
    cx.simulate_input("2");
    paint(cx);
    click(cx, "ss-ban-minutes");
    cx.simulate_input("5");
    paint(cx);
    assert!(cx.debug_bounds("ss-ban-invalid-duration").is_none());
    last_option(cx, "ss-ban-delete");
    let before = chrono::Utc::now().timestamp();
    click(cx, "ss-ban-confirm");
    let after = chrono::Utc::now().timestamp();
    assert!(cx.debug_bounds("ss-ban-form").is_none());
    let submitted = writes.lock().unwrap();
    assert_eq!(submitted.len(), 1);
    assert_eq!(submitted[0].0, BAN);
    let payload = &submitted[0].1;
    assert_eq!(payload["user_id"], 8709);
    assert!(payload.get("username").is_none());
    assert_eq!(payload["delete_message_seconds"], -1);
    let until = chrono::DateTime::parse_from_rfc3339(payload["until"].as_str().unwrap()).unwrap();
    assert!((before..=after).contains(&(until.timestamp() - 7500)));
}

#[gpui::test]
fn appeal_reply_survives_tab_switch_and_failed_review_then_refreshes_bans(cx: &mut TestAppContext) {
    let (server, writes) = local_server(Some(REVIEW));
    let (_view, cx) = open(cx, &server, "bans");
    assert!(cx.debug_bounds("ss-ban-row-8701").is_some());
    click(cx, "ss-bans-reviews");
    click(cx, "ss-review-input-909");
    cx.simulate_input("Reviewed carefully");
    paint(cx);
    click(cx, "ss-bans-members");
    click(cx, "ss-bans-reviews");
    click(cx, "ss-review-accepted-909");
    assert!(cx.debug_bounds("ss-review-error-909").is_some());
    assert_eq!(writes.lock().unwrap().len(), 1);
    click(cx, "ss-review-accepted-909");
    assert!(cx.debug_bounds("ss-review-card-909").is_none());
    click(cx, "ss-bans-members");
    assert!(cx.debug_bounds("ss-ban-row-8701").is_none());
    assert!(cx.debug_bounds("ss-ban-row-8702").is_some());
    let reply = (
        REVIEW.to_owned(),
        json!({"decision":"accepted","reply":"Reviewed carefully"}),
    );
    assert_eq!(*writes.lock().unwrap(), [reply.clone(), reply]);
    assert!(
        server
            .requests
            .lock()
            .unwrap()
            .iter()
            .filter(|p| p.as_str() == REVIEWS)
            .count()
            >= 2
    );
}

#[gpui::test]
fn delegated_member_picker_retries_and_closes_on_role_revocation(cx: &mut TestAppContext) {
    const SEARCH: &str = "/api/v1/guilds/88031/members/search";
    const GRANT: &str = "/api/v1/guilds/88031/tools/grants";
    let available = Arc::new(AtomicBool::new(true));
    let allowed = available.clone();
    let writes: Writes = Arc::default();
    let record = writes.clone();
    let mut first_search = true;
    let server = MockServer::with_request(move |path, body| match path.split('?').next().unwrap() {
        "/api/v1/guilds/88031/tools" => (
            "200 OK",
            json!({
                "owner":false, "slowmode_exempt":false, "rooms":[],
                "roles":[{"id":"102","name":"Member","position":2,"fuel_assignment":false,
                    "requires_2fa":false,"slowmode_exempt":false,"secondary_color":null,"grants":[]},
                    {"id":"103","name":"Lead","position":3,"fuel_assignment":false,
                    "requires_2fa":false,"slowmode_exempt":false,"secondary_color":null,"grants":[]}],
                "assignable":{"102":allowed.load(Ordering::SeqCst),"103":false},
                "settings":{"join_assurance":0,"owner_installs_only":false,"widget_invite":"","emoji_copy_enabled":false}
            }),
        ),
        SEARCH if first_search => {
            first_search = false;
            ("400 Bad Request", json!({"message":"Try again"}))
        }
        SEARCH => (
            "200 OK",
            json!({"members":[
                {"user_id":1,"username":"self"},
                {"user_id":8710,"username":"owner","isOwner":true},
                {"user_id":8711,"username":"editor","nickname":"Editor"}
            ]}),
        ),
        GRANT => {
            let mut submitted = record.lock().unwrap();
            submitted.push((GRANT.to_owned(), body));
            if submitted.len() == 1 {
                ("400 Bad Request", json!({"message":"Try again"}))
            } else {
                ("200 OK", json!({"success":true}))
            }
        }
        "/api/v1/guilds/88031/channels" => ("200 OK", rooms()),
        _ => response(path),
    });
    let (view, cx) = fixture(cx, &server);
    let original = crate::server::member_of(&json!({"user_id":8709,"username":"original"}), "online", 0);
    view.update(cx, |home, cx| {
        let index = home.server.as_ref().unwrap().guild;
        let guild = &mut home.data_mut().unwrap().guilds[index];
        guild.id = GUILD.into();
        guild.is_owner = Some(false);
        guild.permissions = Some("1024".into());
        let state = home.server.as_mut().unwrap();
        state.channel = Some(LOBBY.into());
        state.set_channels(Fetch::Ready(serde_json::from_value(rooms()).unwrap()));
        let rows = vec![crate::server::Line::Member(original.clone())];
        crate::members_sidebar::sync_list(&state.members_list, &mut state.members_keys, &rows);
        state.members = Fetch::Ready(rows);
        home.realtime.snapshot_ready = true;
        home.realtime.error = None;
        cx.notify();
    });
    paint(cx);
    let start = |cx: &mut VisualTestContext| {
        cx.update(|window, app| {
            view.update(app, |home, cx| {
                assert!(home.can_grant_to_member(GUILD, original.user_id));
                home.open_sidebar_member_menu(
                    crate::members_sidebar::MemberSurface::Server,
                    &original,
                    gpui::point(px(540.), px(220.)),
                    window,
                    cx,
                );
            })
        });
        paint(cx);
        click(cx, "menu-action-grant-role");
        assert!(cx.debug_bounds("clear-grant-user").is_some());
    };
    start(cx);
    click(cx, "clear-grant-user");
    click(cx, "grant-search");
    cx.simulate_input("editor");
    paint(cx);
    let searches = || {
        server
            .requests
            .lock()
            .unwrap()
            .iter()
            .filter(|p| p.starts_with(SEARCH))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert!(searches().is_empty());
    cx.executor().advance_clock(Duration::from_millis(350));
    paint(cx);
    click(cx, "retry-grant-search");
    cx.executor().advance_clock(Duration::from_millis(350));
    paint(cx);
    let queries = searches();
    assert_eq!(queries.len(), 2);
    assert!(queries[0].contains("editor") && queries[0] == queries[1]);
    assert!(cx.debug_bounds("grant-user-1").is_none());
    assert!(cx.debug_bounds("grant-user-8710").is_none());
    click(cx, "grant-user-8711");
    last_option(cx, "grant-role-choice");
    click(cx, "grant-role");
    assert!(cx.debug_bounds("grant-role").is_some());
    click(cx, "grant-role");
    assert!(cx.debug_bounds("grant-role").is_none());
    let sent = (GRANT.to_owned(), json!({"role_id":"102","user_id":8711}));
    assert_eq!(*writes.lock().unwrap(), [sent.clone(), sent]);

    start(cx);
    last_option(cx, "grant-role-choice");
    available.store(false, Ordering::SeqCst);
    view.update(cx, |home, cx| {
        home.guild_admin_changed("guild_tools_changed", &json!({"guild_id":GUILD}), cx)
    });
    paint(cx);
    assert!(cx.debug_bounds("grant-role").is_none());
    view.update(
        cx,
        |home, _| assert!(!home.can_grant_to_member(GUILD, original.user_id)),
    );
    assert_eq!(writes.lock().unwrap().len(), 2);
}

#[gpui::test]
fn personal_appeal_keeps_offline_draft_and_resolves_conflict_from_another_device(cx: &mut TestAppContext) {
    const LIST: &str = "/api/v1/guild-bans";
    let writes: Writes = Arc::default();
    let record = writes.clone();
    let mut exists = false;
    let server = MockServer::with_request(move |path, body| match path {
        LIST => {
            let mut own = json!({"id":"0","guild_id":GUILD,"guild_name":"Studio","user_id":1,
                "active":true,"decision":"","reply":"","reason":""});
            if exists {
                own["decision"] = json!("pending");
                own["id"] = json!("911");
                own["reason"] = json!("Previously filed");
            }
            (
                "200 OK",
                json!({"appeals":[own, {"id":"0","guild_id":"1221","guild_name":"Foreign",
                "user_id":11, "active":true, "decision":"","reason":"","reply":""}]}),
            )
        }
        REVIEWS => {
            record.lock().unwrap().push((path.to_owned(), body));
            exists = true;
            ("409 Conflict", json!({"message":"Already submitted"}))
        }
        "/api/v1/auth/privacy-settings" => ("200 OK", json!({"privacySettings":{}})),
        _ => response(path),
    });
    let (view, cx) = fixture(cx, &server);
    cx.simulate_resize(size(px(1360.), px(2200.)));
    view.update(cx, |home, cx| {
        home.realtime.snapshot_ready = true;
        home.realtime.error = None;
        home.open_settings(cx);
        home.settings_select_tab(crate::user_settings::Tab::BlockedUsers, cx);
    });
    paint(cx);
    assert!(cx.debug_bounds("my-appeal-input-1221").is_none());
    click(cx, "my-appeal-input-88031");
    cx.simulate_input("  Please review this ban  ");
    paint(cx);
    for online in [false, true] {
        view.update(cx, |home, cx| {
            home.realtime.snapshot_ready = online;
            cx.notify();
        });
        paint(cx);
        assert_eq!(cx.debug_bounds("my-appeal-input-88031").is_some(), online);
    }
    click(cx, "my-appeal-submit-88031");
    assert!(cx.debug_bounds("my-appeal-status-88031-pending").is_some());
    assert!(cx.debug_bounds("my-appeal-input-88031").is_none());
    assert!(cx.debug_bounds("my-appeal-submit-88031").is_none());
    assert_eq!(
        *writes.lock().unwrap(),
        [(REVIEWS.to_owned(), json!({"reason":"Please review this ban"}))]
    );
    assert!(
        server
            .requests
            .lock()
            .unwrap()
            .iter()
            .filter(|path| path.as_str() == LIST)
            .count()
            >= 2
    );
}

#[gpui::test]
fn discovery_ban_keeps_the_draft_on_refresh_and_returns_to_the_catalog(cx: &mut TestAppContext) {
    const DIRECTORY: &str = "/api/v1/discovery/guilds/88031/channels";
    let writes: Writes = Arc::default();
    let record = writes.clone();
    let mut submitted = false;
    let server = MockServer::with_request(move |path, body| match path.split('?').next().unwrap_or(path) {
        "/api/v1/discovery" => ("200 OK", json!({"data":[{"id":GUILD,"name":"Studio"}]})),
        "/api/v1/discovery/featured" => ("200 OK", json!({})),
        "/api/v1/discovery/categories" => ("200 OK", json!([])),
        DIRECTORY => (
            "403 Forbidden",
            json!({
                "code":"DISCOVERY_GUILD_BANNED", "appeal":{
                    "id":if submitted { "911" } else { "0" }, "guild_id":GUILD,
                    "guild_name":"Studio", "user_id":1, "active":true,
                    "decision":if submitted { "pending" } else { "" },
                    "reply":"", "reason":if submitted { "Check the log" } else { "" }
                }
            }),
        ),
        REVIEWS => {
            record.lock().unwrap().push((path.to_owned(), body));
            submitted = true;
            ("200 OK", json!({"success":true}))
        }
        _ => response(path),
    });
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |home, cx| {
        home.realtime.snapshot_ready = true;
        home.realtime.error = None;
        home.open_discover_by_user(cx);
    });
    paint(cx);
    view.update(cx, |home, cx| {
        home.discover.as_mut().unwrap().guilds = Fetch::Ready(vec![crate::rest::types::discovery::DiscoveryGuild {
            id: GUILD.into(),
            name: "Studio".into(),
            ..Default::default()
        }]);
        cx.notify();
    });
    paint(cx);
    click(cx, "discover-card-88031");
    assert!(server.saw(DIRECTORY));
    assert!(cx.debug_bounds("guest-browser").is_none() && cx.debug_bounds("guest-join").is_none());
    view.update(cx, |home, _| {
        assert_eq!(home.discovery_appeal_guild(), Some(GUILD));
        assert!(home.server.is_none() && !home.has_server_preview() && home.guild_preview.is_none());
    });
    click(cx, "appeal-discovery-submit");
    assert!(writes.lock().unwrap().is_empty());
    click(cx, "discovery-appeal-input");
    cx.simulate_input("  Check the log  ");
    paint(cx);
    let epoch = view.update(cx, |home, cx| {
        let epoch = home.discovery_appeal_epoch().unwrap();
        home.refresh_discovery_guest(Some(GUILD), false, cx);
        epoch
    });
    paint(cx);
    view.update(cx, |home, _| assert_ne!(home.discovery_appeal_epoch().unwrap(), epoch));
    click(cx, "appeal-discovery-submit");
    assert!(cx.debug_bounds("discovery-appeal-pending").is_some());
    assert!(cx.debug_bounds("discovery-appeal-input").is_none());
    click(cx, "discovery-appeal-back");
    assert!(cx.debug_bounds("discovery-appeal").is_none());
    click(cx, "discover-card-88031");
    assert!(cx.debug_bounds("discovery-appeal-pending").is_some());
    assert!(cx.debug_bounds("appeal-discovery-submit").is_none());
    click(cx, "discovery-appeal-back");
    view.update(cx, |home, _| {
        assert!(home.discovery_appeal_guild().is_none() && !home.discovery_check_open());
        assert!(home.discover.is_some() && !home.data().unwrap().guilds.iter().any(|g| g.id == GUILD));
    });
    assert_eq!(
        *writes.lock().unwrap(),
        [(REVIEWS.to_owned(), json!({"reason":"Check the log"}))]
    );
    assert!(!server.saw("/api/v1/guild-bans") && !server.saw("/api/v1/guilds/88031/join"));
    assert!(!server
        .requests
        .lock()
        .unwrap()
        .iter()
        .any(|p| p.contains("/88031/channels/")));
}
