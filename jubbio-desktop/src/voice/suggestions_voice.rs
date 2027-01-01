//! Native consent flows use the real HomeView and only loopback HTTP.
//! Do not start LiveKit, a WebView or a capture device in these tests.
use super::{dm_social, VoiceStatus};
use crate::{
    home::HomeView,
    navigation::{suggestion_fixture, suggestion_response, SuggestionServer},
};
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};
use serde_json::json;
use std::sync::{Arc, Mutex};

pub(super) const INVITE: &str = "51bb0e9e-e790-4b27-8b14-8b5e74ec71f3";
const ENDPOINT: &str = "/api/v1/voice/call/a670d165-71af-4d1e-bf5e-df85a272db80/social-room";

pub(super) fn mock(states: &'static [&'static str]) -> (SuggestionServer, Arc<Mutex<Vec<serde_json::Value>>>) {
    let log = Arc::new(Mutex::new(Vec::new()));
    let requests = Arc::clone(&log);
    let server = SuggestionServer::with_request(move |path, body| {
        if path != ENDPOINT {
            return suggestion_response(path);
        }
        let mut rows = requests.lock().unwrap();
        let state = states.get(rows.len()).copied().unwrap_or("gone");
        rows.push(body);
        ("200 OK", json!({"state": state, "id": INVITE}))
    });
    (server, log)
}

fn redraw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear());
}

fn setup<'a>(cx: &'a mut TestAppContext, server: &SuggestionServer) -> (Entity<HomeView>, &'a mut VisualTestContext) {
    let (view, cx) = suggestion_fixture(cx, server);
    view.update(cx, |this, cx| {
        this.seed_dm_social_call();
        assert!(this.social_action_available());
        assert!(!this.dm_social_authorized());
        cx.notify();
    });
    (view, cx)
}

#[gpui::test]
fn confirm_is_local_and_cancel_closes_the_server_invitation(cx: &mut TestAppContext) {
    let (server, events) = mock(&["waiting", "gone"]);
    let (view, cx) = setup(cx, &server);
    view.update(cx, |v, cx| v.start_dm_social(cx));
    redraw(cx);
    assert!(!server.saw(ENDPOINT));
    let confirm = cx.debug_bounds("submit-dm-social-affirm").expect("local confirmation");
    cx.simulate_click(confirm.center(), Modifiers::none());
    redraw(cx);
    assert!(cx.debug_bounds("submit-dm-social-affirm").is_none());
    view.update(cx, |v, _| assert!(v.voice.social.is_none()));
    let cancel = cx.debug_bounds("submit-dm-social-cancel").expect("pending invitation");
    cx.simulate_click(cancel.center(), Modifiers::none());
    redraw(cx);
    let sent = events.lock().unwrap().clone();
    assert_eq!(
        sent,
        vec![
            json!({"action":"offer","sid":"local-1"}),
            json!({"action":"leave","sid":"local-1","id":INVITE}),
        ]
    );
    view.update(cx, |v, _| {
        assert!(v.voice.status == VoiceStatus::Joined);
        assert!(!v.dm_social_authorized());
    });
}

#[gpui::test]
fn only_the_current_friend_can_prompt_and_revocation_dismisses_it(cx: &mut TestAppContext) {
    let (server, events) = mock(&["incoming", "gone"]);
    let (view, cx) = setup(cx, &server);
    view.update(cx, |v, cx| {
        let s = &mut v.voice.snapshot;
        assert!(!dm_social::receive_hint(
            s,
            "7771",
            "old-peer".into(),
            INVITE.as_bytes()
        ));
        assert!(!dm_social::receive_hint(s, "10", "peer-1".into(), INVITE.as_bytes()));
        assert!(dm_social::receive_hint(s, "7771", "peer-1".into(), INVITE.as_bytes()));
        assert!(!dm_social::receive_hint(s, "7771", "peer-1".into(), INVITE.as_bytes()));
        cx.notify();
    });
    redraw(cx);
    redraw(cx);
    assert!(cx.debug_bounds("submit-dm-social-affirm").is_some());
    view.update(cx, |v, cx| {
        assert!(!v.dm_social_authorized());
        v.stores.blocked_users.insert("7771".into(), json!({"user_id":7771}));
        assert!(!v.social_action_available());
        cx.notify();
    });
    redraw(cx);
    redraw(cx);
    assert!(cx.debug_bounds("submit-dm-social-affirm").is_none());
    assert_eq!(
        *events.lock().unwrap(),
        vec![
            json!({"action":"check","sid":"local-1","id":INVITE}),
            json!({"action":"leave","sid":"local-1","id":INVITE}),
        ]
    );
}

#[gpui::test]
fn a_reconnect_cannot_reuse_a_confirm_button_or_offer_a_group_room(cx: &mut TestAppContext) {
    let (server, _) = mock(&[]);
    let (view, cx) = setup(cx, &server);
    view.update(cx, |v, cx| v.start_dm_social(cx));
    redraw(cx);
    assert!(cx.debug_bounds("submit-dm-social-affirm").is_some());
    view.update(cx, |v, cx| {
        v.voice.snapshot.reconnect_generation += 1;
        cx.notify();
    });
    redraw(cx);
    assert!(cx.debug_bounds("submit-dm-social-affirm").is_none());
    view.update(cx, |v, cx| {
        v.call.call.as_mut().unwrap().group = true;
        assert!(!v.social_action_available());
        v.start_dm_social(cx);
        assert!(v.dm_social_prompt(cx).is_none());
        v.call.call.as_mut().unwrap().group = false;
        v.voice.snapshot.remote_members = Default::default();
        assert!(!v.social_action_available());
    });
    assert!(!server.saw(ENDPOINT));
}
