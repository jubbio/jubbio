//! Read acknowledgements use the navigation fixture's disposable loopback API.
//! Key choices are seeded in memory to leave account preferences untouched.
use super::*;

fn press(chord: &str) -> gpui::KeyDownEvent {
    gpui::KeyDownEvent {
        keystroke: gpui::Keystroke::parse(chord).unwrap(),
        is_held: false,
    }
}

#[gpui::test]
fn guild_mark_shortcut_respects_modal_focus_and_preserves_new_arrivals_on_failure(cx: &mut TestAppContext) {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let seen = requests.clone();
    let server = MockServer::with_request(move |path, body| {
        if path == "/api/v1/guilds/qa-guild/ack" {
            let mut calls = seen.lock().unwrap();
            calls.push(body);
            let ok = calls.len() > 1;
            return ("200 OK", json!({"success":ok,"channels_acked":if ok {1} else {0}}));
        }
        response(path)
    });
    let (view, cx) = fixture(cx, &server);
    let key = press("alt-shift-r");
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.unread.message("qa-lobby", Some("qa-guild"), true);
            view.unread.message("qa-chat", Some("qa-guild"), false);
            view.seed_read_shortcut_for_test("off");
            assert!(!view.mark_active_chat(&key, cx));
            view.seed_read_shortcut_for_test("Alt+Shift+R");
            view.inbox.open = true;
            assert!(!view.mark_active_chat(&key, cx));
            view.inbox.open = false;
            view.seed_attachment_preview_for_test("qa-lobby");
            assert!(!view.mark_active_chat(&key, cx));
            assert!(view.dismiss_attachment_preview(cx));
            let mut held = press("alt-shift-r");
            held.is_held = true;
            assert!(!view.mark_active_chat(&held, cx));
            assert!(!view.mark_active_chat(&press("alt-shift-y"), cx));
            assert_eq!(view.unread.channel("qa-lobby").unread, 1);
            assert!(view.global_shortcut(&key, window, false, cx));
            assert_eq!(view.unread.channel("qa-lobby").unread, 0);
            assert!(view.mark_active_chat(&key, cx)); // one in-flight request per channel
            view.unread.message("qa-lobby", Some("qa-guild"), false);
        });
    });
    cx.run_until_parked();
    assert_eq!(requests.lock().unwrap().as_slice(), &[json!({"channel_ids":["qa-lobby"]})]);
    view.update(cx, |view, cx| {
        let restored = view.unread.channel("qa-lobby");
        assert_eq!((restored.unread, restored.mentions), (2, 1));
        view.seed_read_shortcut_for_test("Shift+F8");
        assert!(!view.mark_active_chat(&key, cx));
        assert!(view.mark_active_chat(&press("shift-f8"), cx));
    });
    cx.run_until_parked();
    assert_eq!(requests.lock().unwrap().len(), 2);
    view.read_with(cx, |view, _| {
        assert_eq!(view.unread.channel("qa-lobby").unread, 0);
        assert_eq!(view.unread.channel("qa-lobby").mentions, 0);
        assert_eq!(view.unread.channel("qa-chat").unread, 1);
    });
}

#[gpui::test]
fn dm_mark_shortcut_uses_latest_and_cannot_rewind_the_read_marker(cx: &mut TestAppContext) {
    const ACK: &str = "/api/v1/dm/42/messages/latest/ack";
    let server = MockServer::with_response(|path| match path {
        ACK => ("200 OK", json!({"success":true,"unread_count":2,"mention_count":1,"last_read_message_id":"110"})),
        path if path.starts_with("/api/v1/dm/42/messages?") => ("200 OK", json!({"messages":[],"page_info":{}})),
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    view.update(cx, |view, cx| {
        view.realtime.status = crate::gateway::ConnectionStatus::Connected;
        view.open_dm_by_user(0, cx);
    });
    cx.run_until_parked();
    let count = || server.requests.lock().unwrap().iter().filter(|path| path.as_str() == ACK).count();
    let before = count();
    for (index, (previous, expected)) in [("101", "110"), ("120", "120")].into_iter().enumerate() {
        view.update(cx, |view, cx| {
            assert_eq!(view.open_scope(), Some((None, "42".into())));
            assert!(view.open_rows().is_some());
            view.data_mut().unwrap().dms[0].last_read_message_id = Some(previous.into());
            view.unread.message("42", None, false);
            view.seed_read_shortcut_for_test("Alt+Shift+Y");
            assert!(view.mark_active_chat(&press("alt-shift-y"), cx));
        });
        cx.run_until_parked();
        assert_eq!(count(), before + index + 1);
        view.read_with(cx, |view, _| {
            assert_eq!(view.data().unwrap().dms[0].last_read_message_id.as_deref(), Some(expected));
            let remaining = view.unread.channel("42");
            assert_eq!((remaining.unread, remaining.mentions), (2, 1));
        });
    }
}
