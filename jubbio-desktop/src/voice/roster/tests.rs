use super::*;
use crate::{gateway::GatewayEvent, gw_stores::GatewayStores, voice::VoiceStatus};
use gpui::AppContext as _;
use serde_json::json;

fn event(kind: &str, data: Value) -> GatewayEvent {
    GatewayEvent::Dispatch {
        event_type: kind.into(),
        data,
    }
}

fn member(sid: &str) -> Value {
    json!({"user_id":7, "guild_id":"g", "channel_id":"a", "metadata":{"participant_sid":sid}})
}

#[test]
fn voice_app_presence_only_changes_existing_participants_in_the_same_room() {
    let mut stores = GatewayStores::default();
    // The realtime service currently forwards no SID on app updates.
    let mut app = json!({"user_id":7,"guild_id":"g","channel_id":"a","voice_app":"tuval"});
    stores.dispatch("voice_app_update", &app, None);
    assert!(!stores.voice_states.contains_key("g"));
    let mut peer = member("PA_1");
    peer["is_streaming"] = json!(true);
    stores.dispatch("voice_user_joined", &peer, None);
    let revision = stores.voice_revision;
    stores.dispatch("voice_app_update", &app, None);
    assert_eq!(stores.voice_states["g"]["7"]["voice_app"], "tuval");
    assert_eq!(stores.voice_revision, revision + 1);
    stores.dispatch("voice_app_update", &app, None);
    app["voice_app"] = json!("unknown");
    stores.dispatch("voice_app_update", &app, None);
    app["voice_app"] = json!("seyir");
    app["channel_id"] = json!("other");
    stores.dispatch("voice_app_update", &app, None);
    assert_eq!(stores.voice_revision, revision + 1);
    assert_eq!(stores.voice_states["g"]["7"]["voice_app"], "tuval");
    app["channel_id"] = json!("a");
    app["is_streaming"] = json!(false);
    for id in ["seyir", "social-room", "", "tuval"] {
        app["voice_app"] = json!(id);
        stores.dispatch("voice_app_update", &app, None);
        let row = &stores.voice_states["g"]["7"];
        assert_eq!(row["voice_app"], id);
        assert_eq!(row["is_streaming"], true);
        assert_eq!(row["channel_id"], "a");
    }
    let revision = stores.voice_revision;
    stores.replace_voice_session("g", "7", "a", "PA_1", "PA_2", 0);
    assert_eq!(stores.voice_revision, revision + 1);
    assert_eq!(stores.voice_states["g"]["7"]["voice_app"], "");
    app["participant_sid"] = json!("PA_1");
    stores.dispatch("voice_app_update", &app, None);
    assert_eq!(stores.voice_states["g"]["7"]["voice_app"], "");
    stores.dispatch("voice_user_left", &member("PA_2"), None);
    stores.dispatch("voice_app_update", &app, None);
    assert!(stores.voice_states["g"].is_empty());
}

fn room(view: &mut HomeView, cx: &mut Context<HomeView>, phase: engine::Phase, sid: Option<&str>) {
    let mut next = engine::Snapshot::default();
    next.identity = "1".into();
    next.phase = phase;
    if let Some(sid) = sid {
        next.remote_members = Arc::new(
            [(
                "7".into(),
                engine::RemoteMember {
                    name: "Ada".into(),
                    sid: sid.into(),
                    joined_at_ms: 1_700_000_000_000,
                },
            )]
            .into_iter()
            .collect(),
        );
    }
    view.sync_voice_roster(&next, cx);
    view.voice.snapshot = next;
}

#[gpui::test]
fn voice_duration_bot_join_survives_confirmation_and_track_updates(cx: &mut gpui::TestAppContext) {
    let view = cx.new(|cx| HomeView::create(cx, false));
    view.update(cx, |view, cx| {
        let mut join = member("PA_bot");
        join["user"] = json!({"is_bot":true, "display_name":"Bot"});
        join["timestamp"] = json!("2023-11-14T22:13:20Z");
        view.apply(vec![event("voice_user_joined", join.clone())], cx);
        assert_eq!(view.voice_joined_at_ms("g", "a", "7"), Some(1_700_000_000_000));
        assert!(view.voice_duration_text("g", "a", "7").is_some());

        join["timestamp"] = json!("2023-11-14T22:13:22Z");
        let mut track = member("PA_bot");
        track["timestamp"] = json!("2023-11-14T22:14:30Z");
        track["joined_at"] = Value::Null;
        view.apply(vec![event("voice_user_joined", join), event("voice_track_update", track)], cx);
        assert_eq!(view.voice_joined_at_ms("g", "a", "7"), Some(1_700_000_000_000));

        let moved = json!({"guild_id":"g","channel_id":"a","target_channel_id":"b","user_id":7,"timestamp":1_700_000_100});
        view.apply(vec![event("voice_user_moved", moved)], cx);
        assert!(view.voice_duration_text("g", "a", "7").is_none());
        assert_eq!(view.voice_joined_at_ms("g", "b", "7"), Some(1_700_000_100_000));
    });
}

#[gpui::test]
fn voice_duration_uses_livekit_only_for_the_current_room_and_session(cx: &mut gpui::TestAppContext) {
    let view = cx.new(|cx| HomeView::create(cx, false));
    view.update(cx, |view, cx| {
        view.voice_prepare_join("g".into(), "a".into(), "Voice".into());
        view.voice.status = VoiceStatus::Joined;
        room(view, cx, engine::Phase::Connected, Some("PA_first"));
        assert_eq!(view.voice_joined_at_ms("g", "a", "7"), Some(1_700_000_000_000));
        assert!(view.voice_duration_text("g", "a", "7").is_some());
        assert!(view.voice_duration_text("other", "a", "7").is_none());
        assert!(view.voice_duration_text("g", "b", "7").is_none());

        let mut next = member("PA_next");
        next["joined_at"] = json!("1700000060000");
        view.apply(vec![event("voice_user_joined", next)], cx);
        assert_eq!(view.voice_joined_at_ms("g", "a", "7"), Some(1_700_000_060_000));
    });
}

#[test]
fn voice_roster_late_patches_and_enriched_joins_do_not_resurrect_users() {
    let mut stores = GatewayStores::default();
    let peer = member("PA_old");
    stores.dispatch("voice_user_joined", &peer, None);
    stores.dispatch("voice_user_left", &peer, None);
    let revision = stores.voice_revision;
    for kind in ["voice_state_update", "VOICE_STATE_UPDATE", "voice_track_update"] {
        stores.dispatch(
            kind,
            &json!({"guild_id":"g","channel_id":"a","user_id":"7","self_mute":true,"is_streaming":false}),
            Some("1"),
        );
    }
    stores.dispatch("voice_user_joined", &peer, None);
    assert!(stores.voice_states["g"].is_empty());
    assert!(stores.voice_order["g"].is_empty());
    assert_eq!(revision, stores.voice_revision);
    stores.dispatch("voice_user_joined", &member("PA_new"), None);
    stores.dispatch("voice_user_left", &peer, None);
    assert_eq!(participant_sid(&stores.voice_states["g"]["7"]), Some("PA_new"));
    assert_eq!(stores.voice_order["g"], ["7"]);
}

#[test]
fn voice_roster_delayed_token_join_and_old_session_are_ignored() {
    let mut stores = GatewayStores::default();
    let mut token = json!({"guild_id":"g","user_id":7,"channel_id":"a","metadata":{"can_speak":true},
        "timestamp":"2026-12-16T15:01:10.108Z"});
    let mut left = member("PA_old");
    left["timestamp"] = json!("2026-12-16T15:01:10.13Z");
    stores.dispatch("voice_user_left", &left, None);
    stores.dispatch("voice_user_joined", &token, None);
    assert!(!stores.voice_states.contains_key("g"));
    token["timestamp"] = json!("2026-12-16T15:01:10.14Z");
    stores.dispatch("voice_user_joined", &token, None);
    stores.dispatch("voice_user_left", &left, None);
    assert_eq!(stores.voice_order["g"], ["7"]);
    let mut confirmed = member("PA_new");
    confirmed["timestamp"] = json!("2026-12-16T15:01:10.19Z");
    stores.dispatch("voice_user_joined", &confirmed, None);
    stores.dispatch("voice_user_joined", &token, None);
    assert_eq!(participant_sid(&stores.voice_states["g"]["7"]), Some("PA_new"));
}

#[test]
fn voice_roster_leave_order_is_scoped_to_the_source_channel() {
    let mut stores = GatewayStores::default();
    let mut left = member("PA_first");
    left["timestamp"] = json!("2026-12-16T15:01:10.16Z");
    let mut joined = member("PA_second");
    joined["timestamp"] = json!("2026-12-16T15:01:10.15Z");
    joined["channel_id"] = json!("b");
    stores.dispatch("voice_user_left", &left, None);
    stores.dispatch("voice_user_joined", &joined, None);
    assert_eq!(stores.voice_states["g"]["7"]["channel_id"], "b");
    stores.dispatch(
        "voice_user_joined",
        &json!({"guild_id":"g","user_id":7,"channel_id":"a","timestamp":"2026-12-16T15:01:10.14Z"}),
        None,
    );
    assert_eq!(stores.voice_states["g"]["7"]["channel_id"], "b");
}

#[test]
fn voice_roster_join_ack_and_partial_media_updates() {
    let mut stores = GatewayStores::default();
    let peer = json!({"guild_id":"g","user_id":"7","channel_id":"a","self_mute":false});
    stores.dispatch("VOICE_STATE_UPDATE", &peer, Some("7"));
    let revision = stores.voice_revision;
    stores.dispatch(
        "voice_track_update",
        &json!({"guild_id":"g","user_id":"7","is_streaming":true}),
        None,
    );
    assert_eq!(stores.voice_states["g"]["7"]["is_streaming"], true);
    stores.dispatch(
        "voice_track_update",
        &json!({"guild_id":"g","user_id":7,"channel_id":null}),
        None,
    );
    assert_eq!(stores.voice_states["g"]["7"]["channel_id"], "a");
    assert_eq!(revision, stores.voice_revision);
    stores.dispatch(
        "VOICE_STATE_UPDATE",
        &json!({"guild_id":"g","user_id":"7","channel_id":null}),
        Some("7"),
    );
    stores.dispatch("voice_state_update", &peer, Some("7"));
    assert!(stores.voice_states["g"].is_empty());
}

#[gpui::test]
fn sidebar_speakers_follow_the_joined_room_without_gateway_updates(cx: &mut gpui::TestAppContext) {
    use crate::app_api::{Channel, ChannelCategory};
    use crate::home::Fetch;
    use gpui::{px, size};

    cx.update(|cx| {
        jubbio_ui::init(cx);
        crate::input::bind_keys(cx);
    });
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut view = HomeView::create(cx, false);
        view.bench_start("chat-search".into(), cx);
        view.bench = None;
        view.message_search.search_open = false;
        view.server.as_mut().unwrap().set_channels(Fetch::Ready(vec![ChannelCategory {
            channels: [("a", "voice"), ("b", "voice"), ("qa-chat", "text")].into_iter()
                .map(|(id, kind)| Channel {
                    id: id.into(), name: id.into(), channel_type: kind.into(),
                    effective_permissions: Some(u64::MAX), ..Default::default()
                }).collect(),
            ..Default::default()
        }]));
        view.voice_prepare_join("qa-guild".into(), "a".into(), "Voice".into());
        view.voice.status = VoiceStatus::Joined;
        view.stores.dispatch("READY_VOICE_STATES", &json!({"guilds":[{"id":"qa-guild","voice_states":[
            {"user_id":"1","channel_id":"a","username":"Local"},
            {"user_id":"7","channel_id":"a","username":"Peer","is_speaking":false},
            {"user_id":"8","channel_id":"b","username":"Other","is_speaking":true}
        ]}]}), None);
        room(&mut view, cx, engine::Phase::Connected, Some("PA_live"));
        view
    });
    cx.simulate_resize(size(px(1280.), px(800.)));
    cx.update(|window, cx| window.draw(cx).clear());
    let channel = cx.debug_bounds("sidebar-channel-a").unwrap();
    assert!(cx.debug_bounds("sidebar-speaker-7").is_none());
    assert!(cx.debug_bounds("sidebar-speaker-8").is_none());

    view.update(cx, |view, cx| {
        view.voice.snapshot.speaking = ["1".into(), "7".into(), "8".into()].into_iter().collect();
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear());
    let ring = cx.debug_bounds("sidebar-speaker-7").unwrap();
    assert_eq!(ring.size, size(px(28.), px(28.)));
    assert_eq!(ring.left() - channel.left(), px(18.));
    assert!(cx.debug_bounds("sidebar-speaker-1").is_some());
    assert!(cx.debug_bounds("sidebar-speaker-8").is_none());

    view.update(cx, |view, cx| {
        view.voice.snapshot.speaking.remove("7");
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear());
    assert!(cx.debug_bounds("sidebar-speaker-7").is_none());
    assert!(cx.debug_bounds("sidebar-speaker-1").is_some());
    view.update(cx, |view, cx| {
        view.voice.snapshot.phase = engine::Phase::Reconnecting;
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear());
    assert!(cx.debug_bounds("sidebar-speaker-1").is_none());
}

#[gpui::test]
fn overlay_speakers_follow_livekit_without_gateway_updates(cx: &mut gpui::TestAppContext) {
    let view = cx.new(|cx| HomeView::create(cx, false));
    view.update(cx, |view, cx| {
        view.voice_prepare_join("g".into(), "a".into(), "Voice".into());
        view.voice.status = VoiceStatus::Joined;
        view.stores.dispatch(
            "READY_VOICE_STATES",
            &json!({"guilds":[{"id":"g","voice_states":[
                {"user_id":7,"channel_id":"a","is_speaking":false},
                {"user_id":"8","channel_id":"a"},
                {"user_id":"9","channel_id":"b"}
            ]}]}),
            None,
        );
        room(view, cx, engine::Phase::Connected, Some("PA_live"));
        let speakers = |view: &HomeView| {
            let mut ids: Vec<_> = view.overlay_participants().into_iter()
                .filter(|person| person.speaking)
                .map(|person| person.user_id)
                .collect();
            ids.sort();
            ids
        };
        assert!(speakers(view).is_empty());
        view.voice.snapshot.speaking = ["7".into(), "8".into(), "9".into()].into_iter().collect();
        assert_eq!(speakers(view), ["7", "8"]);
        view.voice.snapshot.speaking.remove("7");
        assert_eq!(speakers(view), ["8"]);
        view.voice.snapshot.mics.insert("8".into(), false);
        assert!(speakers(view).is_empty());
        // An unmute can be audible before the gateway clears its mute flag.
        view.stores.voice_states.get_mut("g").unwrap().get_mut("8").unwrap()["self_mute"] = json!(true);
        view.voice.snapshot.mics.insert("8".into(), true);
        assert_eq!(speakers(view), ["8"]);
        view.stores.blocked_users.insert("8".into(), json!({}));
        assert!(speakers(view).is_empty());
        view.stores.blocked_users.remove("8");
        view.voice.snapshot.speaking.clear();
        assert!(speakers(view).is_empty());
    });
}

#[gpui::test]
fn voice_roster_gateway_first_clears_fallback_and_allows_immediate_rejoin(cx: &mut gpui::TestAppContext) {
    let view = cx.new(|cx| HomeView::create(cx, false));
    view.update(cx, |view, cx| {
        view.voice_prepare_join("g".into(), "a".into(), "Voice".into());
        view.voice.status = VoiceStatus::Joined;
        let peer = member("PA_first");
        view.apply(vec![event("voice_user_joined", peer.clone())], cx);
        room(view, cx, engine::Phase::Connected, Some("PA_first"));
        assert_eq!(view.voice_participants("g", "a").len(), 1);
        view.apply(vec![event("voice_user_left", peer.clone())], cx);
        assert!(view.voice_participants("g", "a").is_empty());
        view.apply(vec![event("voice_user_joined", member("PA_next"))], cx);
        room(view, cx, engine::Phase::Connected, None);
        view.apply(vec![event("voice_user_left", peer)], cx);
        assert_eq!(view.voice_participants("g", "a").len(), 1);
        room(view, cx, engine::Phase::Connected, Some("PA_next"));
        room(view, cx, engine::Phase::Connected, None);
        assert!(view.voice_participants("g", "a").is_empty());
        assert!(view.stores.voice_order["g"].is_empty());
    });
}

#[gpui::test]
fn voice_roster_livekit_only_and_room_close(cx: &mut gpui::TestAppContext) {
    let view = cx.new(|cx| HomeView::create(cx, false));
    view.update(cx, |view, cx| {
        view.voice_prepare_join("g".into(), "a".into(), "Voice".into());
        view.voice.status = VoiceStatus::Joined;
        room(view, cx, engine::Phase::Connected, Some("PA_first"));
        assert_eq!(view.voice_participants("g", "a").len(), 1);
        view.apply(
            vec![event(
                "voice_user_left",
                json!({"user_id":"7","guild_id":"g","channel_id":"b"}),
            )],
            cx,
        );
        assert_eq!(view.voice_participants("g", "a").len(), 1);
        view.apply(
            vec![event(
                "voice_user_left",
                json!({"user_id":7,"guild_id":"g","channel_id":"a"}),
            )],
            cx,
        );
        assert!(view.voice_participants("g", "a").is_empty());
        room(view, cx, engine::Phase::Connected, Some("PA_next"));
        assert_eq!(view.voice_participants("g", "a").len(), 1);
        view.apply(
            vec![event("voice_room_closed", json!({"guild_id":"g","channel_id":"a"}))],
            cx,
        );
        assert!(view.voice_participants("g", "a").is_empty());
    });
}

#[gpui::test]
fn voice_roster_reconnect_prunes_only_previously_connected_room_peers(cx: &mut gpui::TestAppContext) {
    let view = cx.new(|cx| HomeView::create(cx, false));
    view.update(cx, |view, cx| {
        view.voice_prepare_join("g".into(), "a".into(), "Voice".into());
        view.voice.status = VoiceStatus::Joined;
        view.stores.dispatch(
            "READY_VOICE_STATES",
            &json!({"guilds":[
                {"id":"g","voice_states":[{"user_id":"1","channel_id":"a"},{"user_id":7,"channel_id":"a"},
                {"user_id":"8","channel_id":"a"},{"user_id":"8","channel_id":"a"},{"user_id":"9","channel_id":"b"}]},
                {"id":"other","voice_states":[{"user_id":7,"channel_id":"a"}]}
            ]}),
            None,
        );
        room(view, cx, engine::Phase::Connected, Some("PA_first"));
        room(view, cx, engine::Phase::Reconnecting, None);
        assert_eq!(view.stores.voice_order["g"], ["1", "7", "8", "9"]);
        room(view, cx, engine::Phase::Connected, None);
        assert_eq!(view.stores.voice_order["g"], ["1", "8", "9"]);
        assert_eq!(view.stores.voice_order["other"], ["7"]);
        assert_eq!(view.voice_participants("g", "a").len(), 2);
        view.apply(vec![event("voice_user_joined", member("PA_first"))], cx);
        assert!(!view.stores.voice_states["g"].contains_key("7"));
    });
}

#[gpui::test]
fn voice_roster_transient_reconnect_and_dm_switch_do_not_retire_active_sessions(cx: &mut gpui::TestAppContext) {
    let view = cx.new(|cx| HomeView::create(cx, false));
    view.update(cx, |view, cx| {
        view.voice_prepare_join("g".into(), "a".into(), "Voice".into());
        view.voice.status = VoiceStatus::Joined;
        view.apply(vec![event("voice_user_joined", member("PA_live"))], cx);
        room(view, cx, engine::Phase::Connected, Some("PA_live"));
        room(view, cx, engine::Phase::Reconnecting, None);
        room(view, cx, engine::Phase::Connected, Some("PA_live"));
        assert_eq!(view.voice_participants("g", "a").len(), 1);
        view.voice_prepare_join("dm-call-42".into(), "a".into(), "DM".into());
        room(view, cx, engine::Phase::Connected, Some("PA_dm"));
        room(view, cx, engine::Phase::Connected, None);
        assert_eq!(view.stores.voice_order["g"], ["7"]);
        assert!(!view.stores.voice_session_ended("PA_live"));
        assert!(!view.stores.voice_session_ended("PA_dm"));
    });
}

#[gpui::test]
fn voice_roster_coalesced_rejoin_move_and_stale_updates(cx: &mut gpui::TestAppContext) {
    let view = cx.new(|cx| HomeView::create(cx, false));
    view.update(cx, |view, cx| {
        view.voice_prepare_join("g".into(), "a".into(), "Voice".into());
        view.voice.status = VoiceStatus::Joined;
        view.apply(vec![event("voice_user_joined", member("PA_old"))], cx);
        room(view, cx, engine::Phase::Connected, Some("PA_old"));
        room(view, cx, engine::Phase::Connected, Some("PA_new"));
        view.apply(vec![event("voice_user_left", member("PA_old"))], cx);
        assert_eq!(participant_sid(&view.stores.voice_states["g"]["7"]), Some("PA_new"));
        let old_room = json!({"guild_id":"g","user_id":7,"channel_id":"a","self_mute":true});
        view.apply(
            vec![
                event(
                    "voice_user_moved",
                    json!({"guild_id":"g","user_id":"7","channel_id":"a","target_channel_id":"b"}),
                ),
                event("voice_state_update", old_room.clone()),
                event("voice_user_left", old_room),
            ],
            cx,
        );
        room(view, cx, engine::Phase::Connected, None);
        assert!(view.voice_participants("g", "a").is_empty());
        assert_eq!(view.voice_participants("g", "b").len(), 1);
        assert!(!view.voice_participants("g", "b")[0].self_mute);
    });
}
