//! Replays every gateway event exactly as the Go backend emits it through the parts of the client that need no window:
//! frame parsing, the typed event parser and the account stores. `backend_events_corpus.json` holds one payload per
//! event (126 payloads, 118 event names), each copied from the publisher that builds it (`source`) after the realtime
//! service's own rewrite of it, so a client that mis-reads one shows up here instead of in front of a user.
//!
//! `"window": true` marks events the window-level code in `realtime.rs` and friends owns (they change screens and
//! rows, not the account stores); the test checks that code references them. Every other event must change a store.
//!
//! Run: `cargo test --bin Jubbio backend_events -- --nocapture --test-threads=1`
use crate::gateway::{dispatch_of, parse_event, parse_frame, GatewayEvent};
use crate::gw_stores::GatewayStores;
use serde_json::{json, Value};

const ME: &str = "42";

struct Case {
    name: String,
    source: String,
    window: bool,
    payload: Value,
}

fn corpus() -> Vec<Case> {
    let rows: Vec<Value> = serde_json::from_str(include_str!("backend_events_corpus.json")).expect("corpus is valid JSON");
    rows.into_iter()
        .map(|row| Case {
            name: row["name"].as_str().expect("name").to_owned(),
            source: row["source"].as_str().unwrap_or("").to_owned(),
            window: row["window"] == true,
            payload: row["payload"].clone(),
        })
        .collect()
}

fn first(name: &str) -> Value {
    corpus().into_iter().find(|case| case.name == name).unwrap_or_else(|| panic!("no {name} in the corpus")).payload
}

/// What the app does with a dispatch before any window code runs.
fn deliver(stores: &mut GatewayStores, name: &str, payload: &Value) -> GatewayEvent {
    let text = serde_json::to_string(&json!({"op": 0, "s": "1", "t": name, "d": payload})).unwrap();
    let frame = parse_frame(&text).unwrap_or_else(|error| panic!("{name}: frame did not parse: {error}"));
    let (kind, data) = dispatch_of(&frame).unwrap_or_else(|| panic!("{name}: not a dispatch"));
    let event = parse_event(&kind, data.clone());
    stores.dispatch(&kind.to_ascii_lowercase(), &data, Some(ME));
    event
}

// ---- every event ------------------------------------------------------------------------------------------------

#[test]
fn every_backend_event_survives_frame_parsing_and_the_stores() {
    let mut stores = GatewayStores::default();
    for case in corpus() {
        deliver(&mut stores, &case.name, &case.payload);
    }
}

/// The events an event needs to have happened before it can change anything.
fn prerequisites(name: &str) -> &'static [&'static str] {
    match name {
        "voice_state_update" | "voice_user_moved" | "voice_user_left" | "voice_track_update" | "voice_user_muted"
        | "voice_user_deafened" | "voice_quality_changed"
        | "voice_connection_lost" | "voice_connection_restored" | "voice_volume_changed" => &["voice_user_joined"],
        "voice_user_unmuted" => &["voice_user_joined", "voice_user_muted"],
        "voice_user_undeafened" => &["voice_user_joined", "voice_user_deafened"],
        "voice_room_deleted" | "voice_room_closed" => &["voice_room_created"],
        "friend_request_responded" | "friend_request_cancelled" => &["friend_request_sent"],
        "friend_removed" => &["friend_note_updated", "friend_favorite_updated"],
        "call_accepted" | "call_participant_joined" | "call_user_joining" | "call_declined" | "call_ended"
        | "call_missed" | "call_user_left" | "call_user_joined" => &["call_incoming"],
        "forum_post_voted" | "forum_post_reply_count" | "forum_post_deleted" => &["forum_post_created"],
        "invite_used" | "invite_deleted" | "invite_updated" => &["invite_created"],
        "role_updated" | "role_deleted" => &["role_created"],
        "user_unblocked" => &["user_blocked"],
        "user_deleted" => &["user_updated"],
        _ => &[],
    }
}

#[test]
fn every_event_without_a_window_handler_changes_the_stores() {
    let window_code = [
        include_str!("realtime.rs"), include_str!("guild_channels.rs"), include_str!("guild_access.rs"),
        include_str!("actions.rs"), include_str!("group_members.rs"), include_str!("voice.rs"),
        include_str!("dm_cards.rs"), include_str!("gateway/mod.rs"),
        include_str!("moderation_ui.rs"),
    ]
    .join("\n")
    .to_ascii_lowercase();
    let mut unhandled = Vec::new();
    for case in corpus() {
        if case.window {
            let quoted = format!("\"{}\"", case.name);
            // the interaction events arrive upper-cased; the code lowers them first
            // the member list refreshes on any `member_*` event
            let by_prefix = case.name.starts_with("member_") && window_code.contains("starts_with(\"member_\")");
            if !window_code.contains(&quoted) && !by_prefix {
                unhandled.push(format!("{} (window code never names it) <- {}", case.name, case.source));
            }
            continue;
        }
        let mut stores = GatewayStores::default();
        let before_names: &[&str] = if case.name == "user_updated" && case.payload["deleted"] == true { &["user_updated"] } else { prerequisites(&case.name) };
        for before in before_names {
            deliver(&mut stores, before, &first(before));
        }
        let before = stores.fingerprint();
        deliver(&mut stores, &case.name, &case.payload);
        // ignored on purpose, see `voice_events_follow_the_participant`
        let ignored = matches!(case.name.as_str(), "voice_user_muted" | "voice_user_unmuted" | "voice_user_deafened" | "voice_user_undeafened");
        if !ignored && stores.fingerprint() == before {
            unhandled.push(format!("{} (no store changed) <- {}", case.name, case.source));
        }
    }
    assert!(unhandled.is_empty(), "events nothing reacts to:\n  {}", unhandled.join("\n  "));
}

#[test]
fn backend_events_report() {
    let mut stores = GatewayStores::default();
    let cases = corpus();
    println!("{} payloads, {} distinct event names", cases.len(), cases.iter().map(|case| case.name.as_str()).collect::<std::collections::BTreeSet<_>>().len());
    for case in cases {
        let event = deliver(&mut stores, &case.name, &case.payload);
        let how = match event {
            GatewayEvent::MessageCreated(_) => "typed: MessageCreated",
            GatewayEvent::MessageUpdated(_) => "typed: MessageUpdated",
            GatewayEvent::MessageDeleted(_) => "typed: MessageDeleted",
            GatewayEvent::PresenceUpdate(_) => "typed: PresenceUpdate",
            GatewayEvent::Dispatch { .. } => "dispatch",
            _ => "other",
        };
        println!("{:<34} {:<22} {}{}", case.name, how, if case.window { "[window] " } else { "" }, case.source);
    }
}

// ---- messages -----------------------------------------------------------------------------------------------------

#[test]
fn message_created_payloads_become_messages() {
    for case in corpus().into_iter().filter(|case| case.name == "message_created") {
        let GatewayEvent::MessageCreated(created) = parse_event(&case.name, case.payload.clone()) else {
            panic!("{}: not parsed as MessageCreated", case.source);
        };
        let message = crate::realtime::parse_realtime_message(&created.raw)
            .unwrap_or_else(|| panic!("{}: the message was dropped as unreadable", case.source));
        assert_eq!(message.id, created.message_id, "{}", case.source);
        assert!(!message.created_at.is_empty(), "{}: created_at lost (the backend sends unix seconds)", case.source);
        if let Some(id) = crate::wire::id(&created.raw["reply_to_id"]) {
            let reply = message.reply_to.expect("live message keeps its reply preview");
            assert_eq!(reply["id"], id);
            assert_eq!(reply["content"], created.raw["reply_to_preview"]);
            assert_eq!(reply["author"], created.raw["reply_to_author"]);
            assert_eq!(reply["mentions"], created.raw["reply_to_mentions"]);
        }
        if let Some(attachments) = created.raw["attachments"].as_array() {
            assert_eq!(message.attachments.len(), attachments.len());
            for (attachment, raw) in message.attachments.iter().zip(attachments) {
                let id = crate::wire::id(&raw["attachment_id"]).or_else(|| crate::wire::id(&raw["id"]));
                assert_eq!(Some(attachment.id.as_str()), id.as_deref());
                assert_eq!(attachment.thumbnail_url.as_deref(), raw["thumbnail_url"].as_str());
            }
        }
        for flag in ["mention_here", "mention_everyone"] {
            if let Some(value) = created.raw[flag].as_bool() {
                assert_eq!(message.mentions[flag], value);
            }
        }
    }
}

#[test]
fn message_updated_payloads_are_typed() {
    for case in corpus().into_iter().filter(|case| case.name == "message_updated") {
        let GatewayEvent::MessageUpdated(updated) = parse_event(&case.name, case.payload.clone()) else {
            panic!("{}: not MessageUpdated", case.source)
        };
        assert_eq!(updated.message_id, "1100000000000000001", "{}", case.source);
    }
}

#[test]
fn message_deleted_uses_message_id() {
    let GatewayEvent::MessageDeleted(deleted) = parse_event("message_deleted", first("message_deleted")) else { panic!("not MessageDeleted") };
    assert_eq!(deleted.message_id, "1100000000000000001");
    assert_eq!(deleted.channel_id, "1000000000000000002");
}

#[test]
fn presence_updates_are_typed() {
    for case in corpus().into_iter().filter(|case| case.name == "presence_update") {
        let GatewayEvent::PresenceUpdate(update) = parse_event("presence_update", case.payload.clone()) else { panic!("{}: not typed", case.source) };
        assert_eq!(update.user_id, "7", "{}", case.source);
    }
}

// ---- stores -------------------------------------------------------------------------------------------------------

#[test]
fn voice_events_follow_the_participant() {
    let mut stores = GatewayStores::default();
    let guild = "1000000000000000001";
    deliver(&mut stores, "voice_user_joined", &first("voice_user_joined"));
    assert_eq!(stores.voice_states[guild]["7"]["channel_id"], "1000000000000000009");
    deliver(&mut stores, "voice_state_update", &first("voice_state_update"));
    assert_eq!(stores.voice_states[guild]["7"]["server_mute"], true);
    // the media server's mute events land late and unordered: only `voice_state_update` moves self_mute / self_deaf
    deliver(&mut stores, "voice_user_muted", &first("voice_user_muted"));
    deliver(&mut stores, "voice_user_deafened", &first("voice_user_deafened"));
    assert_ne!(stores.voice_states[guild]["7"]["self_mute"], true);
    assert_ne!(stores.voice_states[guild]["7"]["self_deaf"], true);
    deliver(&mut stores, "voice_track_update", &first("voice_track_update"));
    assert_eq!(stores.voice_states[guild]["7"]["is_streaming"], true);
    deliver(&mut stores, "voice_user_moved", &first("voice_user_moved"));
    assert_eq!(stores.voice_states[guild]["7"]["channel_id"], "1000000000000000010", "a move names its destination in target_channel_id");
    deliver(&mut stores, "voice_room_closed", &first("voice_room_closed"));
    deliver(&mut stores, "voice_user_left", &first("voice_user_left"));
    assert_eq!(stores.voice_states[guild]["7"]["channel_id"], "1000000000000000010", "a late leave from the source room must not undo a move");
    let mut left = first("voice_user_left");
    left["channel_id"] = json!("1000000000000000010");
    deliver(&mut stores, "voice_user_left", &left);
    assert!(stores.voice_states[guild].get("7").is_none());
}

#[test]
fn closing_a_voice_room_empties_it() {
    let mut stores = GatewayStores::default();
    deliver(&mut stores, "voice_user_joined", &first("voice_user_joined"));
    deliver(&mut stores, "voice_room_created", &first("voice_room_created"));
    assert_eq!(stores.extra.voice_rooms["1000000000000000009"]["open"], true);
    deliver(&mut stores, "voice_room_closed", &first("voice_room_closed"));
    assert!(stores.extra.voice_rooms.is_empty());
    assert!(stores.voice_states["1000000000000000001"].get("7").is_none(), "nobody stays in a closed room");
}

#[test]
fn role_events_update_the_role_store() {
    let mut stores = GatewayStores::default();
    let guild = "1000000000000000001";
    deliver(&mut stores, "role_created", &first("role_created"));
    assert_eq!(stores.guild_roles[guild]["9"]["name"], "Mod");
    deliver(&mut stores, "role_updated", &first("role_updated"));
    assert_eq!(stores.guild_roles[guild]["9"]["name"], "Moderatör");
    assert_eq!(stores.guild_roles[guild]["9"]["position"], 2);
    deliver(&mut stores, "role_deleted", &first("role_deleted"));
    assert!(stores.guild_roles[guild].get("9").is_none());
}

#[test]
fn friend_events_keep_requests_counters_notes_and_favourites() {
    let mut stores = GatewayStores::default();
    deliver(&mut stores, "friend_request_sent", &first("friend_request_sent"));
    assert!(stores.incoming_requests.contains_key("7"));
    deliver(&mut stores, "friend_request_responded", &first("friend_request_responded"));
    assert!(!stores.incoming_requests.contains_key("7"), "a response closes the request");
    deliver(&mut stores, "pending_count_updated", &first("pending_count_updated"));
    deliver(&mut stores, "sent_count_updated", &first("sent_count_updated"));
    assert_eq!((stores.extra.pending_requests_count, stores.extra.sent_requests_count), (Some(3), Some(2)));
    deliver(&mut stores, "friend_note_updated", &first("friend_note_updated"));
    deliver(&mut stores, "friend_favorite_updated", &first("friend_favorite_updated"));
    assert_eq!(stores.extra.friend_notes["7"].as_deref(), Some("iyi biri"));
    assert!(stores.extra.friend_favorites.contains("7"));
    deliver(&mut stores, "friend_removed", &first("friend_removed"));
    assert!(stores.extra.friend_notes.is_empty() && stores.extra.friend_favorites.is_empty());
}

#[test]
fn blocking_and_unblocking_a_user() {
    let mut stores = GatewayStores::default();
    deliver(&mut stores, "user_blocked", &first("user_blocked"));
    assert!(stores.blocked_users.contains_key("7"));
    deliver(&mut stores, "user_unblocked", &first("user_unblocked"));
    assert!(!stores.blocked_users.contains_key("7"));
}

#[test]
fn unread_counts_reach_the_read_state() {
    let mut stores = GatewayStores::default();
    deliver(&mut stores, "channel_unread_update", &first("channel_unread_update"));
    assert_eq!((stores.reads["1000000000000000002"].unread, stores.reads["1000000000000000002"].mentions), (3, 1));
    deliver(&mut stores, "guild_unread_update", &first("guild_unread_update"));
    assert_eq!(stores.reads["1000000000000000003"].unread, 2, "the per-channel counts of a guild update are applied");
}

#[test]
fn presence_batches_update_every_user() {
    let mut stores = GatewayStores::default();
    deliver(&mut stores, "presence_batch_update", &first("presence_batch_update"));
    assert_eq!(stores.presence["7"]["status"], "online");
    assert_eq!(stores.presence["8"]["status"], "offline");
}

#[test]
fn a_call_goes_through_its_states() {
    let mut stores = GatewayStores::default();
    deliver(&mut stores, "call_incoming", &first("call_incoming"));
    assert_eq!(stores.extra.calls["c1"]["state"], "ringing");
    deliver(&mut stores, "call_accepted", &first("call_accepted"));
    assert_eq!(stores.extra.calls["c1"]["state"], "active");
    deliver(&mut stores, "call_user_joined", &first("call_user_joined"));
    assert!(stores.extra.calls["c1"]["joined"].as_array().is_some_and(|joined| joined.len() == 2));
    deliver(&mut stores, "call_user_left", &first("call_user_left"));
    assert_eq!(stores.extra.calls["c1"]["joined"].as_array().map(Vec::len), Some(1));
    deliver(&mut stores, "call_ended", &first("call_ended"));
    assert_eq!(stores.extra.calls["c1"]["state"], "ended");
}

#[test]
fn guild_events_patch_details_invites_and_member_lists() {
    let mut stores = GatewayStores::default();
    let guild = "1000000000000000001";
    deliver(&mut stores, "guild_updated", &first("guild_updated"));
    assert_eq!(stores.guild_details[guild]["name"], "Yeni Ad");
    deliver(&mut stores, "avatar_uploaded", &first("avatar_uploaded"));
    assert_eq!(stores.guild_details[guild]["avatar_url"], "https://cdn/g.png");
    deliver(&mut stores, "avatar_deleted", &first("avatar_deleted"));
    assert!(stores.guild_details[guild]["avatar_url"].is_null());
    deliver(&mut stores, "guild_ownership_transferred", &first("guild_ownership_transferred"));
    assert_eq!(stores.guild_details[guild]["owner_id"], "7");
    deliver(&mut stores, "invite_created", &first("invite_created"));
    deliver(&mut stores, "invite_used", &first("invite_used"));
    assert_eq!(stores.extra.guild_invites[guild]["i1"]["uses"], 1);
    deliver(&mut stores, "invite_deleted", &first("invite_deleted"));
    assert!(stores.extra.guild_invites[guild].is_empty());
    deliver(&mut stores, "member_joined", &first("member_joined"));
    assert!(stores.extra.members_dirty.contains(guild));
    deliver(&mut stores, "guild_created", &first("guild_created"));
    assert!(stores.extra.guild_refresh.contains("1000000000000000020"));
}

#[test]
fn forum_events_reach_the_forum_stores() {
    let mut stores = GatewayStores::default();
    let channel = "1000000000000000012";
    deliver(&mut stores, "forum_post_created", &first("forum_post_created"));
    deliver(&mut stores, "forum_post_voted", &first("forum_post_voted"));
    deliver(&mut stores, "forum_post_reply_count", &first("forum_post_reply_count"));
    assert_eq!(stores.forum_threads[channel]["700"]["score"], 3);
    assert_eq!(stores.forum_threads[channel]["700"]["reply_count"], 5);
    deliver(&mut stores, "forum_settings_updated", &first("forum_settings_updated"));
    assert_eq!(stores.extra.forum_settings[channel]["require_tag"], true);
    deliver(&mut stores, "forum_tags_updated", &first("forum_tags_updated"));
    assert_eq!(stores.extra.forum_tags[channel][0]["name"], "soru");
    deliver(&mut stores, "forum_post_deleted", &first("forum_post_deleted"));
    assert!(stores.forum_threads[channel].get("700").is_none());
}

#[test]
fn account_events_reach_their_stores() {
    let mut stores = GatewayStores::default();
    deliver(&mut stores, "subscription_updated", &first("subscription_updated"));
    assert_eq!(stores.subscription.as_ref().map(|row| row["status"].clone()), Some(json!("active")));
    deliver(&mut stores, "client_version_updated", &first("client_version_updated"));
    assert_eq!(stores.extra.client_version["windows"]["latest"], "1.4.2");
    deliver(&mut stores, "changelog_updated", &first("changelog_updated"));
    assert_eq!(stores.extra.changelog_version, Some(12));
    deliver(&mut stores, "moderation_updated", &first("moderation_updated"));
    assert!(stores.moderation.is_some());
    deliver(&mut stores, "bot_created", &first("bot_created"));
    assert_eq!(stores.extra.developer_events.len(), 1);
}
