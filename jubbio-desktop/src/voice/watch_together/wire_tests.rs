use super::{player_state, retire_player, Player, WatchSnapshot, PLAYER};
use serde_json::json;

#[test]
fn watch_is_available_in_every_guild_voice_room() {
    for social in [false, true] {
        for guild in ["12", "123456789012345678", "568556917736087552"] {
            assert!(super::enabled_in(guild, social));
        }
        assert!(!super::enabled_in("", social));
        assert!(!super::enabled_in("dm-call-42", social));
    }
}

#[test]
fn service_fractional_clock_keeps_the_session_and_strict_nonce() {
    let mut snapshot = json!({
        "active": true, "video_id": "sample12345", "by": "135",
        "nonce": 1_789_123_456_789_i64, "playing": true, "pos": 92.04121,
        "can_control": false,
    });
    let decoded = serde_json::from_value::<WatchSnapshot>(snapshot.clone()).unwrap();
    assert!(decoded.active && decoded.playing && !decoded.can_control);
    assert_eq!(decoded.pos, 92);
    assert_eq!(decoded.nonce, Some(1_789_123_456_789));
    snapshot["pos"] = json!("112.8");
    assert_eq!(
        serde_json::from_value::<WatchSnapshot>(snapshot.clone()).unwrap().pos,
        112
    );
    snapshot["nonce"] = json!(4.25);
    assert!(serde_json::from_value::<WatchSnapshot>(snapshot).is_err());
}

#[test]
fn player_reports_are_bound_to_current_key_revision_and_controls() {
    let key = 81_023;
    let desired = json!({"id": "sample12345", "epoch": 100, "controls": false});
    *PLAYER.lock().unwrap() = Some(Player {
        key,
        desired: desired.clone(),
        progress: None,
    });
    let report = br#"{"epoch":100,"time":60,"duration":1000,"change":false,"seek":true}"#;
    assert_eq!(player_state(key - 1, report), serde_json::Value::Null);
    for body in [
        &report[..],
        &br#"{"epoch":99,"time":3,"duration":55}"#[..],
        &br#"{"epoch":100,"time":-1,"duration":55}"#[..],
        &br#"{"epoch":100,"time":60,"duration":172800}"#[..],
        &[b' '; 513][..],
    ] {
        assert_eq!(player_state(key, body), desired);
        assert!(PLAYER.lock().unwrap().as_ref().unwrap().progress.is_none());
    }
    let update = br#"{"epoch":100,"time":62,"duration":1000}"#;
    player_state(key, update);
    assert_eq!(PLAYER.lock().unwrap().as_ref().unwrap().progress.unwrap().time, 62);
    PLAYER.lock().unwrap().as_mut().unwrap().desired["controls"] = json!(true);
    player_state(key, report);
    player_state(key, update);
    let action = PLAYER.lock().unwrap().as_ref().unwrap().progress.unwrap();
    assert_eq!((action.change, action.time, action.seek), (Some(false), 60, true));
    // Dismissing another view must not stop this player. Switching the
    // current projection removes its state before a replacement can paint.
    retire_player(Some(key - 1));
    assert_eq!(player_state(key, &[])["controls"], true);
    retire_player(Some(key));
    assert_eq!(player_state(key, report), serde_json::Value::Null);
}
