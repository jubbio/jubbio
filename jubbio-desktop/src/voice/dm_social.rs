//! Private rooms reuse the social viewport, with an extra per-call handshake.
//! No message, preference or permission is stored on disk.
mod policy;

use super::{engine, VoiceStatus};
use crate::{
    auth::ToastKind,
    home::HomeView,
    i18n::tr,
    theme::Theme,
    ui::{Btn, BtnKind, Dialog},
};
use gpui::{div, prelude::*, px, AnyElement, Context, Window};
use policy::{Action, Approval, Scope, Stage};
use reqwest::Method;
use serde_json::json;
use std::time::{Duration, Instant};

pub(super) const TOPIC: &str = "jubbio.dm.social-consent.v1";

#[derive(Clone)]
pub(super) struct Hint {
    at: Instant,
    id: String,
    peer: String,
    sid: String,
    reconnect: u64,
}

pub(super) fn receive_hint(s: &mut engine::Snapshot, peer: &str, sid: String, payload: &[u8]) -> bool {
    let Ok(id) = std::str::from_utf8(payload) else {
        return false;
    };
    if s.phase != engine::Phase::Connected
        || !policy::uuid(id)
        || s.remote_members.len() != 1
        || !s.remote_members.get(peer).is_some_and(|p| p.sid == sid)
        || s.dm_social_hint
            .as_ref()
            .is_some_and(|h| h.at.elapsed() < Duration::from_millis(800))
    {
        return false;
    }
    s.dm_social_hint = Some(Hint {
        id: id.to_owned(),
        peer: peer.to_owned(),
        sid,
        at: Instant::now(),
        reconnect: s.reconnect_generation,
    });
    true
}

#[derive(Default)]
pub(super) struct Gate {
    scope: Option<Scope>,
    approval: Approval,
    epoch: u64,
    checking: bool,
    last_hint: Option<Instant>,
    open: bool,
}

#[derive(serde::Deserialize)]
struct Reply {
    state: String,
    #[serde(default)]
    id: String,
}

#[cfg(any(test, debug_assertions))]
impl HomeView {
    pub(super) fn seed_dm_social_call(&mut self) {
        use crate::{
            app_api::{DMChannel, DMParticipant, Friend},
            dm_call::{CallInfo, CallStatus},
        };
        use std::sync::Arc;
        const CALL: &str = "a670d165-71af-4d1e-bf5e-df85a272db80";
        let data = self.data_mut().unwrap();
        let me = data.me.id.to_string();
        data.friends = vec![Friend {
            friend_id: 7771,
            ..Default::default()
        }];
        data.dms = vec![DMChannel {
            channel_id: "8801".into(),
            participant: Some(DMParticipant {
                user_id: 7771,
                display_name: "Ece Aydın".into(),
                ..Default::default()
            }),
            ..Default::default()
        }];
        self.call.status = CallStatus::Ongoing;
        self.call.call = Some(CallInfo {
            id: CALL.into(),
            channel_id: "8801".into(),
            group: false,
        });
        self.voice_prepare_join("dm-call-8801".into(), "8801".into(), "DM".into());
        self.voice.status = VoiceStatus::Joined;
        let s = &mut self.voice.snapshot;
        s.phase = engine::Phase::Connected;
        s.identity = me;
        s.dm_room = format!("call_dm_8801_{CALL}");
        s.local_sid = "local-1".into();
        s.remote_members = Arc::new(
            [(
                "7771".into(),
                engine::RemoteMember {
                    name: "Ece Aydın".into(),
                    sid: "peer-1".into(),
                    joined_at_ms: 4,
                },
            )]
            .into_iter()
            .collect(),
        );
    }

    #[cfg(debug_assertions)]
    pub(crate) fn bench_dm_social(&mut self, cx: &mut Context<Self>) {
        self.seed_dm_social_call();
        self.start_dm_social(cx);
    }
}

#[cfg(test)]
#[gpui::test]
fn accepted_social_invitation_is_bound_to_friend_and_session(cx: &mut gpui::TestAppContext) {
    use super::suggestions_voice::{mock, INVITE};
    use crate::navigation::suggestion_fixture;
    // Keep the receiver off-screen so that approval cannot open a WebView or audio device.
    let (server, events) = mock(&["incoming", "active"]);
    let (window, cx) = suggestion_fixture(cx, &server);
    let session = window.update(cx, |view, _| view.data().unwrap().session.clone());
    let receiver = cx.update(|_, cx| cx.new(|cx| {
        let mut view = HomeView::create(cx, false);
        view.bench_start("shell".into(), cx);
        view.bench = None;
        view.data_mut().unwrap().session = session;
        view.seed_dm_social_call();
        view
    }));
    receiver.update(cx, |view, cx| {
        assert!(!view.dm_social_authorized());
        view.dm_social_request(Action::Check, INVITE.into(), cx);
    });
    cx.run_until_parked();
    receiver.update(cx, |view, cx| {
        assert!(view.dm_social_prompt(cx).is_some());
        assert!(!view.dm_social_authorized());
        view.dm_social_request(Action::Accept, "wrong-invite".into(), cx);
        assert!(!view.voice.dm_social.checking);
        view.dm_social_request(Action::Accept, INVITE.into(), cx);
    });
    cx.run_until_parked();
    receiver.update(cx, |view, _| {
        assert!(view.dm_social_authorized());
        assert!(view.voice.dm_social.open);
        view.voice.snapshot.reconnect_generation += 1;
        assert!(!view.dm_social_authorized());
        view.voice.snapshot.reconnect_generation -= 1;
        view.data_mut().unwrap().friends.clear();
        assert!(!view.dm_social_authorized());
    });
    assert_eq!(*events.lock().unwrap(), [
        json!({"action":"check","sid":"local-1","id":INVITE}),
        json!({"action":"accept","sid":"local-1","id":INVITE}),
    ]);
}

impl Gate {
    fn current(&self, scope: Option<&Scope>) -> bool {
        self.scope.is_some() && self.scope.as_ref() == scope && !self.approval.expired(Instant::now())
    }

    fn approved(&self, scope: Option<&Scope>) -> bool {
        self.approval.stage == Stage::Active && self.current(scope)
    }
}

impl HomeView {
    fn dm_social_scope(&self) -> Option<Scope> {
        let channel = self.voice.guild_id.as_deref()?.strip_prefix("dm-call-")?;
        let call = self.call.call.as_ref()?;
        let snap = &self.voice.snapshot;
        if channel.is_empty()
            || call.group
            || call.channel_id != channel
            || self.call.status != crate::dm_call::CallStatus::Ongoing
            || self.voice.channel_id.as_deref() != Some(channel)
            || self.voice.status != VoiceStatus::Joined
            || snap.phase != engine::Phase::Connected
            || snap.remote_members.len() != 1
            || snap.local_sid.is_empty()
        {
            return None;
        }
        let id = policy::call_id(&snap.dm_room, channel)?;
        let data = self.data()?;
        let dm = data.dms.iter().find(|dm| dm.channel_id == channel && !dm.is_group)?;
        let p = dm.participant.as_ref()?;
        let peer = p.user_id.to_string();
        let remote = snap.remote_members.get(&peer)?;
        if data.me.id == p.user_id
            || snap.identity != data.me.id.to_string()
            || remote.sid.is_empty()
            || p.is_bot == Some(true)
            || p.is_blocked == Some(true)
            || p.is_blocked_by == Some(true)
            || p.is_blocked_by_me == Some(true)
            || p.is_blocking_me == Some(true)
            || self.stores.blocked_users.contains_key(&peer)
            || !data
                .friends
                .iter()
                .any(|f| f.friend_id == p.user_id && !f.is_blocked && !f.is_blocked_by)
        {
            return None;
        }
        Some(Scope {
            account: data.me.id,
            session: self.realtime.generation,
            reconnect: snap.reconnect_generation,
            call: id.to_owned(),
            sid: snap.local_sid.clone(),
            peer,
            peer_sid: remote.sid.clone(),
        })
    }

    pub(crate) fn social_action_available(&self) -> bool {
        self.dm_call_channel().is_none() || self.dm_social_scope().is_some()
    }

    pub(super) fn dm_social_authorized(&self) -> bool {
        self.dm_call_channel().is_none() || self.voice.dm_social.approved(self.dm_social_scope().as_ref())
    }

    pub(super) fn start_dm_social(&mut self, cx: &mut Context<Self>) {
        let Some(scope) = self.dm_social_scope() else { return };
        let gate = &mut self.voice.dm_social;
        if gate.approval.stage == Stage::Idle && !gate.checking {
            gate.scope = Some(scope);
            gate.approval.stage = Stage::Confirm;
            gate.epoch = crate::navigation::next_request_epoch();
            cx.notify();
        }
    }

    fn send_social_hint(&self, scope: &Scope, id: String) {
        if let Some(engine) = &self.voice.engine {
            if self.dm_social_scope().as_ref() == Some(scope) {
                engine.send(engine::Command::DmSocialHint {
                    peer: scope.peer.clone(),
                    sid: scope.peer_sid.clone(),
                    id,
                });
            }
        }
    }

    pub(super) fn clear_dm_social(&mut self, notify: bool, cx: &mut Context<Self>) {
        if self.voice.dm_social.scope.is_none() {
            return;
        }
        let old = std::mem::take(&mut self.voice.dm_social);
        self.voice.dm_social.last_hint = old.last_hint;
        if old.approval.stage == Stage::Active && self.voice.social.is_some() {
            self.close_social(cx);
        }
        cx.notify();
        let id = old.approval.id;
        let Some(scope) = old.scope else { return };
        if !notify
            || id.is_empty()
            || self.realtime.generation != scope.session
            || self.data().map(|d| d.me.id) != Some(scope.account)
        {
            return;
        }
        let path = format!("/api/v1/voice/call/{}/social-room", scope.call);
        let body = json!({"action":"leave","sid":scope.sid,"id":id});
        self.run_in_background(
            move |api| {
                api.silent_json_with_timeout::<Reply>(Method::POST, &path, Some(&body), Some(Duration::from_secs(3)))
            },
            move |this, reply, _| {
                if reply.is_ok() {
                    this.send_social_hint(&scope, id);
                }
            },
            cx,
        );
    }

    pub(crate) fn pump_dm_social(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.voice.dm_social.scope.is_none() && self.dm_call_channel().is_none() {
            return;
        }
        let scope = self.dm_social_scope();
        if self.voice.dm_social.scope.is_some() && !self.voice.dm_social.current(scope.as_ref()) {
            self.clear_dm_social(true, cx);
        }
        if self.voice.social.is_some() && !self.dm_social_authorized() {
            self.close_social(cx);
        }
        // Only consume a fresh LiveKit signal once. In particular, a newly
        // unblocked friend cannot cause a cached invitation to reappear.
        if let Some(hint) = self.voice.snapshot.dm_social_hint.as_ref() {
            let gate = &mut self.voice.dm_social;
            if gate.last_hint != Some(hint.at) {
                gate.last_hint = Some(hint.at);
                if scope
                    .as_ref()
                    .is_some_and(|s| s.peer == hint.peer && s.peer_sid == hint.sid && s.reconnect == hint.reconnect)
                    && hint.at.elapsed() < policy::CHECK_EVERY
                    && !gate.checking
                    && gate.approval.may_check(&hint.id)
                {
                    self.dm_social_request(Action::Check, hint.id.clone(), cx);
                }
            }
        }
        if self.voice.dm_social.open && self.voice.dm_social.approved(scope.as_ref()) {
            self.voice.dm_social.open = false;
            if self.voice.social.is_none() {
                self.toggle_social(window, cx);
            }
        }
    }

    fn dm_social_request(&mut self, action: Action, id: String, cx: &mut Context<Self>) {
        let Some(scope) = self.dm_social_scope() else { return };
        let gate = &mut self.voice.dm_social;
        if gate.checking || (gate.scope.is_some() && !gate.current(Some(&scope))) {
            return;
        }
        if !(match action {
            Action::Offer => gate.approval.stage == Stage::Confirm && id.is_empty(),
            Action::Accept => gate.approval.stage == Stage::Incoming && gate.approval.id == id,
            Action::Check => gate.approval.may_check(&id),
        }) {
            return;
        }
        let epoch = crate::navigation::next_request_epoch();
        gate.epoch = epoch;
        gate.scope = Some(scope.clone());
        gate.checking = true;
        let path = format!("/api/v1/voice/call/{}/social-room", scope.call);
        let mut body = json!({"action":action.name(),"sid":scope.sid});
        if !id.is_empty() {
            body["id"] = json!(id);
        }
        let started = Instant::now();
        self.run_in_background(
            move |api| {
                api.silent_json_with_timeout::<Reply>(Method::POST, &path, Some(&body), Some(policy::REQUEST_TIMEOUT))
            },
            move |this, reply, cx| {
                if this.voice.dm_social.epoch != epoch {
                    return;
                }
                if this.dm_social_scope().as_ref() != Some(&scope) {
                    this.clear_dm_social(true, cx);
                    return;
                }
                let gate = &mut this.voice.dm_social;
                gate.checking = false;
                let was = gate.approval.stage;
                let reply = match reply {
                    Ok(value) => value,
                    Err(error) => {
                        if was != Stage::Idle {
                            let key = if error.status == Some(429) {
                                "dmSocial.cooldown"
                            } else {
                                "dmSocial.unavailable"
                            };
                            this.toast(ToastKind::Error, tr(key), "", cx);
                        }
                        this.clear_dm_social(true, cx);
                        return;
                    }
                };
                if !gate
                    .approval
                    .advance(action, &id, &reply.state, &reply.id, started, Instant::now())
                {
                    if was == Stage::Waiting {
                        this.toast(ToastKind::Info, tr("dmSocial.ended"), "", cx);
                    }
                    this.clear_dm_social(false, cx);
                    return;
                }
                gate.open |= was != Stage::Active && gate.approval.stage == Stage::Active;
                if gate.approval.stage == Stage::Waiting || action == Action::Accept {
                    this.send_social_hint(&scope, reply.id.clone());
                }
                // The epoch invalidates old timers when a packet arrives or the
                // local user dismisses the dialog before a late response.
                cx.spawn(async move |view, cx| {
                    cx.background_executor().timer(policy::CHECK_EVERY).await;
                    let _ = view.update(cx, |this, cx| {
                        if this.voice.dm_social.epoch != epoch {
                            return;
                        }
                        if !this.voice.dm_social.current(this.dm_social_scope().as_ref()) {
                            this.clear_dm_social(true, cx);
                        } else {
                            this.dm_social_request(Action::Check, reply.id, cx);
                        }
                    });
                })
                .detach();
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(super) fn dm_social_prompt(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let gate = &self.voice.dm_social;
        let (message, label) = match gate.approval.stage {
            Stage::Confirm => ("dmSocial.confirm", "dmSocial.invite"),
            Stage::Waiting => ("dmSocial.waiting", ""),
            Stage::Incoming => ("dmSocial.incoming", "dmSocial.enter"),
            _ => return None,
        };
        if !gate.current(self.dm_social_scope().as_ref()) {
            return None;
        }
        let channel = self.voice.channel_id.as_deref()?;
        let peer = self
            .data()?
            .dms
            .iter()
            .find(|dm| dm.channel_id == channel)?
            .participant
            .as_ref()?;
        let name = if peer.display_name.is_empty() {
            &peer.username
        } else {
            &peer.display_name
        };
        let stage = gate.approval.stage;
        let id = gate.approval.id.clone();
        let view = cx.entity();
        let epoch = gate.epoch;
        let cancel = if stage == Stage::Incoming {
            "dm.decline"
        } else {
            "common.cancel"
        };
        Some(
            Dialog::new("dm-social-invitation")
                .max_width(440.0)
                .on_dismiss(move |_, cx| {
                    view.update(cx, |this, cx| {
                        if this.voice.dm_social.epoch == epoch {
                            this.clear_dm_social(true, cx);
                        }
                    })
                })
                .child(
                    div()
                        .p(px(18.0))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(div().text_size(px(18.0)).child(tr("dmSocial.title")))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .text_color(Theme::text_secondary())
                                .child(crate::i18n::format(message, &[("name", name.as_str())])),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .justify_end()
                                .gap(px(8.0))
                                .child(
                                    Btn::new("dm-social-cancel", tr(cancel))
                                        .kind(BtnKind::Secondary)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if this.voice.dm_social.epoch == epoch {
                                                this.clear_dm_social(true, cx);
                                            }
                                        })),
                                )
                                .children((stage != Stage::Waiting).then(|| {
                                    Btn::new("dm-social-affirm", tr(label))
                                        .disabled(gate.checking)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if this.voice.dm_social.epoch == epoch {
                                                let action = if stage == Stage::Incoming {
                                                    Action::Accept
                                                } else {
                                                    Action::Offer
                                                };
                                                this.dm_social_request(action, id.clone(), cx);
                                            }
                                        }))
                                })),
                        ),
                )
                .into_any_element(),
        )
    }
}
