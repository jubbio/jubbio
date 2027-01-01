use super::*;
use crate::{
    app_api::{CurrentUser, GuildSummary},
    gateway::GatewayEvent,
};
use gpui::AppContext as _;
use serde_json::json;

fn local() -> Snapshot {
    let mut s = Snapshot::default();
    s.me.id = 45;
    s.me.username = "previous".into();
    s.me.settings = json!({});
    s.guilds.push(GuildSummary {
        id: "5".into(),
        name: "Server".into(),
        ..Default::default()
    });
    s.stores
        .guild_positions
        .insert("5".into(), json!({"guild_id":"5","position":"a"}));
    s
}

fn online(id: i64) -> HomeData {
    crate::home::load_data(
        std::sync::Arc::new(crate::bench::OfflineSession),
        CurrentUser {
            id,
            username: "new".into(),
            ..Default::default()
        },
    )
    .unwrap()
}

#[gpui::test]
fn cold_start_logo_delayed_and_cancelled_by_ready(cx: &mut gpui::TestAppContext) {
    let view = cx.new(|cx| {
        let mut view = HomeView::create(cx, false);
        view.delay_logo(Instant::now(), cx);
        view
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
    view.update(cx, |view, _| assert!(!view.startup.slow));
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
    view.update(cx, |view, cx| {
        assert!(view.startup.slow);
        view.delay_logo(Instant::now(), cx);
        view.startup_ready(cx);
    });
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    view.update(cx, |view, _| assert!(!view.startup.slow));
}

#[gpui::test]
fn cold_start_logo_only_replaces_an_unpopulated_placeholder(cx: &mut gpui::TestAppContext) {
    cx.update(jubbio_ui::init);
    let (view, visual) = cx.add_window_view(|_, cx| HomeView::create(cx, false));
    visual.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(800.)));
    assert!(visual.debug_bounds("startup-placeholder").is_some());
    assert!(visual.debug_bounds("startup-logo").is_none());
    view.update(visual, |view, cx| {
        view.startup.slow = true;
        cx.notify();
    });
    visual.simulate_resize(gpui::size(gpui::px(1281.), gpui::px(800.)));
    assert!(visual.debug_bounds("startup-logo").is_some());
    view.update(visual, |view, cx| {
        assert!(view.show_startup_logo());
        view.restore_event(Event::Cached(Box::new(local())), cx);
        assert!(!view.show_startup_logo());
    });
    // GPUI reuses its debug_bounds maps and can retain a prior frame's
    // selector. Use a unique viewport to detect a freshly drawn logo.
    visual.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(780.)));
    let current = visual.debug_bounds("startup-cache").unwrap();
    assert_ne!(visual.debug_bounds("startup-logo"), Some(current));
}

#[gpui::test]
fn cold_start_preview_is_not_a_session_or_permission_grant(cx: &mut gpui::TestAppContext) {
    cx.update(jubbio_ui::init);
    let (send, events) = async_channel::bounded(2);
    send.try_send(Event::Cached(Box::new(local()))).unwrap();
    let (view, visual) = cx.add_window_view(|_, cx| {
        let mut view = HomeView::create(cx, false);
        view.start_restore(
            Restore {
                started: Instant::now(),
                events,
            },
            cx,
        );
        view
    });
    visual.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(800.)));
    assert!(visual.debug_bounds("startup-cache").is_some());
    assert!(visual.debug_bounds("startup-logo").is_none());
    view.update(visual, |view, cx| {
        assert!(view.data().is_none());
        assert!(view.gateway.is_none() && !view.realtime.snapshot_ready);
        assert!(view.stores.guild_positions.is_empty());
        assert_eq!(view.startup.preview.as_ref().unwrap().me.username, "previous");
        view.restore_event(Event::Finished(Err(RestoreError::Unavailable("offline".into()))), cx);
        assert!(view.startup.preview.is_some());
        view.restore_event(Event::Finished(Err(RestoreError::NoSession)), cx);
        assert!(view.startup.preview.is_none());
        assert!(matches!(view.load, Load::SignedOut));
    });
    drop(send);
}

#[gpui::test]
fn cold_start_cached_home_matches_ready_and_only_queues_navigation(cx: &mut gpui::TestAppContext) {
    check_cached_home(cx, true);
}

#[gpui::test]
fn cold_start_promo_banner_reserves_its_final_height(cx: &mut gpui::TestAppContext) {
    check_cached_home(cx, false);
}

fn check_cached_home(cx: &mut gpui::TestAppContext, subscribed: bool) {
    use gpui::{px, size, Modifiers};
    cx.update(jubbio_ui::init);
    let (view, visual) = cx.add_window_view(|_, cx| {
        let mut view = HomeView::create(cx, false);
        let mut cached = local();
        if subscribed {
            cached.stores.subscription = Some(json!({"plan_id":"premium", "status":"active"}));
        }
        cached.me.settings = json!({"appearance": {"navigationLayout": "vertical"}});
        cached.dms.push(crate::app_api::DMChannel {
            id: "41".into(),
            channel_id: "42".into(),
            participant: Some(crate::app_api::DMParticipant {
                user_id: 9,
                username: "friend".into(),
                ..Default::default()
            }),
            ..Default::default()
        });
        cached.friends = serde_json::from_value(json!([
            {"friend_id": 8, "friend_metadata": {"username": "offline"}},
            {"friend_id": 9, "friend_metadata": {"username": "friend"}, "presence": {"status": "online"}}
        ])).unwrap();
        cached.stores.incoming_requests.insert("7".into(), json!({"id": "7", "username": "new"}));
        view.restore_event(Event::Cached(Box::new(cached)), cx);
        view.startup.slow = true;
        view
    });
    let viewport = size(px(1280.), px(800.));
    let before = Instant::now();
    visual.simulate_resize(viewport);
    eprintln!("cached home GPUI test layout: {:?}", before.elapsed());
    let page = visual.debug_bounds("dashboard-page").unwrap();
    assert!(visual.debug_bounds("friends-page").is_none());
    assert_eq!(view.read_with(visual, |v, _| v.active_route()), crate::navigation::Route::Home);
    let row = visual.debug_bounds("dm-card-42-preview").unwrap();
    let inbox = visual.debug_bounds("inbox-button").unwrap();
    let body = visual.debug_bounds("startup-cache").unwrap();
    let title = visual.debug_bounds("app-title-bar").unwrap();
    assert_eq!(title.size.height, px(40.));
    if subscribed {
        assert_eq!(body.origin.y, title.bottom());
    } else {
        assert!(body.origin.y > title.bottom());
    }
    assert_eq!(page.origin.y, body.origin.y + px(1.)); // normal shell's top border
    assert!(row.origin.y > page.origin.y);
    assert!(inbox.bottom() <= page.origin.y);
    visual.simulate_click(inbox.center(), Modifiers::none());
    visual.simulate_click(row.center(), Modifiers::none());
    view.update(visual, |view, cx| {
        assert!(!view.inbox.open && view.dm.is_none() && view.data().is_none());
        assert_eq!(view.startup.selection.take(), Some(crate::navigation::Route::Dm("42".into())));
        let lists = view.friends_lists();
        assert_eq!(lists.selected, "online");
        assert_eq!(lists.friends, vec![1]);
        assert_eq!(lists.tabs.iter().map(|t| t.count).collect::<Vec<_>>(), [1, 1, 2]);
        assert!(view.stores.incoming_requests.is_empty());
        assert!(!view.has_nexus(), "a cached plan must not unlock features");
        let mut data = online(45);
        data.me.settings = view.display_me().unwrap().settings.clone();
        view.adopt_cached_state(&mut data);
        view.load = Load::Ready(data);
        view.open_initial_home(cx);
        cx.notify();
    });
    visual.simulate_resize(size(px(1281.), px(801.)));
    assert!(view.read_with(visual, |view, _| view.startup_shell()));
    view.update(visual, |view, cx| {
        view.realtime.snapshot_ready = true;
        view.startup_ready(cx);
        cx.notify();
    });
    visual.simulate_resize(viewport);
    assert_eq!(visual.debug_bounds("app-title-bar"), Some(title));
    assert_eq!(visual.debug_bounds("dashboard-page"), Some(page));
    assert!(visual.debug_bounds("friends-page").is_none());
    assert_eq!(visual.debug_bounds("dm-card-42-preview"), Some(row));
    assert_eq!(visual.debug_bounds("inbox-button"), Some(inbox));
    assert!(!view.read_with(visual, |view, _| view.startup_shell()));
}

#[gpui::test]
fn cold_start_account_boundary_and_authoritative_ready(cx: &mut gpui::TestAppContext) {
    let view = cx.new(|cx| HomeView::create(cx, false));
    view.update(cx, |view, cx| {
        let mut other = online(99);
        view.startup.preview = Some(Box::new(local()));
        view.adopt_cached_state(&mut other);
        assert!(other.guilds.is_empty() && view.stores.guild_positions.is_empty());
        let mut data = online(45);
        view.startup.preview = Some(Box::new(local()));
        view.adopt_cached_state(&mut data);
        assert_eq!(data.me.username, "new");
        assert_eq!(data.guilds.len(), 1);
        assert_eq!(view.stores.guild_positions["5"]["position"], "a");
        view.load = Load::Ready(data);
        view.startup.selection = Some(crate::navigation::Route::Guild("5".into(), None));
        view.apply(
            vec![GatewayEvent::SnapshotReady {
                core: json!({"guilds":[{"id":"6","name":"Joined"}],"private_channels":[],"read_states":[]}),
                parts: Default::default(),
            }],
            cx,
        );
        assert!(view.realtime.snapshot_ready);
        assert!(view.stores.guild_positions.is_empty());
        assert!(view.server.is_none());
        assert_eq!(view.data().unwrap().guilds[0].id, "6");
    });
}

#[test]
fn cold_start_delta_preserves_unchanged_rows_on_move_and_prunes_deleted() {
    let guild = |id: &str, name: &str| GuildSummary {
        id: id.into(),
        name: name.into(),
        ..Default::default()
    };
    let mut old = vec![guild("1", "A"), guild("2", "B"), guild("3", "C")];
    let unchanged = old[1].name.as_ptr();
    reconcile(
        &mut old,
        vec![guild("2", "B"), guild("1", "updated"), guild("4", "D")],
        |g| g.id.clone(),
    );
    assert_eq!(old[0].name.as_ptr(), unchanged);
    assert_eq!(old[1].name, "updated");
    assert_eq!(old[2].id, "4");
    reconcile(&mut old, vec![], |g| g.id.clone());
    assert!(old.is_empty());
}

#[gpui::test]
fn cold_start_late_disk_read_cannot_revert_profile_or_live_ready(cx: &mut gpui::TestAppContext) {
    let view = cx.new(|cx| HomeView::create(cx, false));
    view.update(cx, |view, cx| {
        view.load = Load::Ready(online(45));
        view.stores.subscription = Some(json!({"plan":"current"}));
        assert!(view.restore_event(Event::Cached(Box::new(local())), cx));
        assert_eq!(view.data().unwrap().me.username, "new");
        assert_eq!(view.stores.subscription.as_ref().unwrap()["plan"], "current");
        assert_eq!(view.data().unwrap().guilds.len(), 1);
        view.realtime.snapshot_ready = true;
        view.data_mut().unwrap().guilds.clear();
        assert!(view.restore_event(Event::Cached(Box::new(local())), cx));
        assert!(view.data().unwrap().guilds.is_empty());
    });
}

#[gpui::test]
fn cold_start_late_cache_can_follow_network_error_but_never_signout(cx: &mut gpui::TestAppContext) {
    let view = cx.new(|cx| HomeView::create(cx, false));
    view.update(cx, |view, cx| {
        view.load = Load::Failed("offline".into());
        assert!(view.restore_event(Event::Cached(Box::new(local())), cx));
        assert!(view.startup.preview.is_some());
        view.startup.reset();
        view.load = Load::SignedOut;
        assert!(view.restore_event(Event::Cached(Box::new(local())), cx));
        assert!(view.startup.preview.is_none() && view.data().is_none());
    });
}

#[test]
fn cold_start_partial_snapshot_keeps_data_and_explicit_empty_clears_it() {
    let mut s = local();
    let row = s.stores.guild_positions["5"]["position"].as_str().unwrap().as_ptr();
    s.stores.snapshot(&json!({}));
    s.stores
        .snapshot(&json!({"user_guild_settings":[{"guild_id":"5","position":"a"}]}));
    assert_eq!(
        row,
        s.stores.guild_positions["5"]["position"].as_str().unwrap().as_ptr()
    );
    s.stores.snapshot(&json!({"user_guild_settings":[]}));
    assert!(s.stores.guild_positions.is_empty());
    let ready = json!({"read_states":[{"channel_id":"a","unread_count":1}]});
    s.unread.seed(&ready);
    let v = s.unread.sidebar_revision();
    s.unread.seed(&ready);
    assert_eq!(s.unread.sidebar_revision(), v);
    s.unread.seed(&json!({"read_states":[]}));
    assert_eq!(s.unread.channel("a").unread, 0);
}

#[test]
fn cold_start_failed_dm_preview_retains_only_matching_rows_and_honors_null() {
    use crate::app_api::{DMChannel, DMLastMessage};
    let mut data = online(45);
    for id in ["a", "b", "c"] {
        data.dms.push(DMChannel {
            channel_id: id.into(),
            last_message: Some(DMLastMessage {
                content: id.into(),
                ..Default::default()
            }),
            ..Default::default()
        });
    }
    let core = json!({"private_channels":[{"id":"c"},{"id":"a","last_message":null},{"id":"new"}]});
    let parts = std::collections::BTreeMap::from([("READY_DM_PREVIEWS".into(), json!({"status":"error"}))]);
    let mut snapshot = crate::realtime_data::snapshot(&core, &parts, 45).unwrap();
    snapshot.keep_missing_parts(&core, &parts, &data);
    let dms = snapshot.dms.unwrap();
    assert_eq!(dms[0].last_message.as_ref().unwrap().content, "c");
    assert!(dms[1].last_message.is_none() && dms[2].last_message.is_none());
}

#[test]
fn cold_start_emoji_snapshot_replaces_only_authoritative_lists() {
    let mut s = local();
    s.stores.stale_emojis.insert("5".into());
    s.stores
        .guild_emojis
        .entry("5".into())
        .or_default()
        .insert("x".into(), json!({"id":"x"}));
    s.stores.snapshot(&json!({"guilds":[{"id":"5"}]}));
    assert!(s.stores.guild_emojis["5"].contains_key("x"));
    s.stores
        .snapshot(&json!({"guilds":[{"id":"5","emojis":[{"id":"y","name":"wave"}]}]}));
    assert!(!s.stores.guild_emojis["5"].contains_key("x"));
    assert!(!s.stores.stale_emojis.contains("5"));
    assert_eq!(s.stores.guild_emojis["5"]["y"]["name"], "wave");
}
