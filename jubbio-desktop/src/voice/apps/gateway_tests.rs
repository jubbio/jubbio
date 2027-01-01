use crate::gw_stores::GatewayStores;
use serde_json::json;

#[test]
fn app_updates_only_change_presence_in_the_current_room_and_session() {
    let mut store = GatewayStores::default();
    let presence = json!({
        "guild_id": "7", "channel_id": "10", "user_id": 2,
        "voice_app": "seyir", "is_streaming": true, "is_muted": false,
    });
    store.dispatch("voice_app_update", &presence, None);
    assert!(store.voice_states.is_empty());
    let joined = json!({
        "guild_id": "7", "channel_id": "10", "user_id": 2, "participant_sid": "PA1",
        "is_streaming": false, "is_muted": true,
    });
    store.dispatch("voice_user_joined", &joined, None);
    let initial = store.voice_revision;
    store.dispatch("voice_app_update", &presence, None);
    store.dispatch("voice_app_update", &presence, None);
    assert_eq!(store.voice_revision, initial + 1);
    let row = &store.voice_states["7"]["2"];
    assert_eq!(row["voice_app"], "seyir");
    assert_eq!(row["is_streaming"], false);
    assert_eq!(row["is_muted"], true);
    for (field, value) in [("voice_app", "other"), ("channel_id", "11"), ("participant_sid", "PA0")] {
        let mut next = presence.clone();
        next["voice_app"] = json!("tuval");
        next[field] = json!(value);
        store.dispatch("voice_app_update", &next, None);
        assert_eq!(store.voice_states["7"]["2"]["voice_app"], "seyir");
    }
    let mut exit = presence.clone();
    exit["voice_app"] = json!("");
    store.dispatch("voice_app_update", &exit, None);
    assert_eq!(store.voice_states["7"]["2"]["voice_app"], "");
    store.dispatch("voice_app_update", &presence, None);
    store.replace_voice_session("7", "2", "10", "PA1", "PA2", 10_000);
    assert_eq!(store.voice_states["7"]["2"]["voice_app"], "");
    store.dispatch("voice_app_update", &presence, None);
    store.dispatch(
        "voice_user_moved",
        &json!({
            "guild_id":"7", "channel_id":"10", "target_channel_id":"11", "user_id":2,
        }),
        None,
    );
    store.dispatch("voice_app_update", &presence, None);
    let moved = &store.voice_states["7"]["2"];
    assert_eq!(moved["channel_id"], "11");
    assert!(moved["voice_app"].is_null());
    store.dispatch(
        "voice_user_left",
        &json!({"guild_id":"7","channel_id":"11","user_id":2}),
        None,
    );
    store.dispatch("voice_app_update", &presence, None);
    assert!(!store.voice_states["7"].contains_key("2"));
}
