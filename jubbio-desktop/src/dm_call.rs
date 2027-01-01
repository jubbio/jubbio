//! DM and group-DM voice calls (React `callStore`, `useStartCall`, `IncomingCallNotification`, `SoloTimeoutModal`,
//! `DMCallPanel`, the call branch of `useAppEvents` and the call actions of `DMPage` / `DMHeader`).
//!
//! A call is an ordinary LiveKit room that the server hands out with a token (`start`, `accept`); the voice engine of
//! `voice.rs` joins it under the guild key `dm-call-<channel id>`, exactly like the web's `voiceStore.joinWithSession`.
//! Gateway `call_*` events keep the call state, the incoming-call card and the `active_call` of the DM rows in step.
use crate::home::HomeView;
use crate::i18n::{tr};
use crate::rest::voice::{ItemCallType, StartCallRequest};
use crate::theme::{alpha, tw, Theme};
use crate::ui::{icon, Dialog};
use crate::voice::{VoiceParticipant, VoiceStatus};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, MouseButton, SharedString};
use serde_json::{json, Value};

/// `DMCallStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CallStatus {
    #[default]
    Idle,
    Starting,
    Ringing,
    Ongoing,
    Error,
}

/// The running call (`callStore.call`).
#[derive(Clone, Debug)]
pub struct CallInfo {
    pub id: String,
    pub channel_id: String,
    pub group: bool,
}

/// `callStore.incomingCall`.
#[derive(Clone, Debug)]
pub struct Incoming {
    pub call_id: String,
    pub group: bool,
    pub channel_id: String,
}

/// The call part of `HomeView`.
#[derive(Default)]
pub struct CallUi {
    pub status: CallStatus,
    pub call: Option<CallInfo>,
    pub incoming: Option<Incoming>,
    pub error: Option<String>,
    /// `isCallExpanded`: the call view grown over the whole chat area.
    pub expanded: bool,
    /// `showSoloTimeoutModal`.
    pub solo_modal: bool,
    /// `lastCallDuration`, in seconds.
    pub last_duration: Option<u64>,
    /// An accept or decline request is in flight (`isLoading` of the incoming card).
    busy: bool,
    /// The server already ended the call: leaving the room must not tell it again (`notifyServer: false`).
    server_knows: bool,
}

impl CallUi {
    /// `status` is `starting`, `ringing` or `ongoing`.
    pub fn active(&self) -> bool {
        matches!(self.status, CallStatus::Starting | CallStatus::Ringing | CallStatus::Ongoing)
    }

    /// `callStore.reset()`: back to idle (the ringtone stops with it).
    pub(crate) fn reset(&mut self) {
        crate::voice::sfx::ring(false);
        *self = Self { last_duration: self.last_duration, ..Default::default() };
    }

    pub(crate) fn dismiss_incoming(&mut self) {
        crate::voice::sfx::ring(false);
        self.incoming = None;
    }
}

/// The voice-store key of a call room (`dm-call-<channel>`).
pub fn call_key(channel: &str) -> String {
    format!("dm-call-{channel}")
}

fn number(value: &Value) -> Option<i64> {
    value.as_i64().or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

impl HomeView {
    /// The channel of the DM call the voice session is in, if it is one.
    pub(crate) fn dm_call_channel(&self) -> Option<String> {
        self.voice.guild_id.as_deref()?.strip_prefix("dm-call-").map(str::to_owned)
    }

    fn me_number(&self) -> Option<i64> {
        self.data().map(|data| data.me.id)
    }

    /// Rewrites `active_call` of one DM row (the sidebar badge and the call panel read it).
    fn dm_set_active_call(&mut self, channel: &str, call: Option<Value>) {
        if let Some(dm) = self.data_mut().and_then(|data| data.dms.iter_mut().find(|dm| dm.channel_id == channel)) {
            dm.active_call = call;
        }
    }

    fn dm_active_call(&self, channel: &str) -> Option<Value> {
        self.data()?.dms.iter().find(|dm| dm.channel_id == channel)?.active_call.clone()
    }

    /// Name and avatar the call UI shows for a DM (`displayName`, `avatarUrl` of `DMCallPanel`; the incoming card's
    /// `callerInfo`).
    fn dm_call_peer(&self, channel: &str) -> (String, Option<String>, bool, Option<i64>) {
        let Some(dm) = self.data().and_then(|data| data.dms.iter().find(|dm| dm.channel_id == channel)) else {
            return (tr("dm.unknown").to_owned(), None, false, None);
        };
        if dm.is_group {
            let name = dm.name.clone().filter(|name| !name.is_empty()).unwrap_or_else(|| tr("dm.groupCall").to_owned());
            return (name, dm.icon.clone(), true, None);
        }
        let person = dm.participant.as_ref();
        let name = person
            .map(|person| if person.display_name.is_empty() { person.username.clone() } else { person.display_name.clone() })
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| tr("dm.unknown").to_owned());
        (name, person.and_then(|person| person.avatar_url.clone()), false, person.map(|person| person.user_id))
    }

    // ---- starting, accepting, declining, leaving ----------------------------------------------------------------

    /// `handleStartCall` of `DMHeader` + `useStartCall.initiateCall`.
    pub(crate) fn dm_call_start(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.dm.as_ref().map(|state| state.index) else { return };
        let Some(dm) = self.data().and_then(|data| data.dms.get(index)).cloned() else { return };
        let member_ids: Vec<i64> = if dm.is_group {
            dm.participants.iter().map(|person| person.user_id).collect()
        } else {
            dm.participant.iter().map(|person| person.user_id).collect()
        };
        if member_ids.is_empty() || dm.channel_id.is_empty() {
            return;
        }
        if self.call.active() {
            self.toast(crate::auth::ToastKind::Error, crate::i18n::tr("dmCall.alreadyActive"), "", cx);
            return;
        }
        // React `api/voice.ts`: a call needs `voice.join`
        if !self.guard_voice_moderation("voice.join", Some("dm-call-"), cx) {
            return;
        }
        if self.voice.status != VoiceStatus::Idle {
            self.leave_voice(cx);
        }
        self.call.status = CallStatus::Starting;
        self.call.error = None;
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let request = StartCallRequest {
            channel_id: dm.channel_id.clone(),
            call_type: if dm.is_group { ItemCallType::Gdm } else { ItemCallType::Dm },
            member_ids,
        };
        let group = dm.is_group;
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::voice::start_call(&api, &request)
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(response) => {
                    let channel = response.channel_id.clone();
                    // the sidebar shows the running call
                    this.dm_set_active_call(
                        &channel,
                        Some(json!({
                            "status": "active",
                            "initiator_id": response.initiator_id,
                            "participant_ids": [response.initiator_id],
                            "started_at": chrono::Utc::now().timestamp(),
                        })),
                    );
                    // `joined_existing`: we joined a call that was already running, so nobody is ringing
                    let joined = response.joined_existing == Some(true);
                    this.call.call = Some(CallInfo {
                        id: format!("call_{}", response.room_name),
                        channel_id: channel.clone(),
                        group,
                    });
                    this.call.status = if joined { CallStatus::Ongoing } else { CallStatus::Ringing };
                    if joined {
                        this.call.dismiss_incoming();
                    }
                    this.dm_call_join_room(&channel, group, response.token, response.e2ee_enabled == Some(true), cx);
                }
                Err(error) => {
                    this.voice.status = VoiceStatus::Idle;
                    this.call.status = CallStatus::Error;
                    let text = format!("{error} {error:?}").to_lowercase();
                    let (toast, stored) = if text.contains("network") || text.contains("timeout") {
                        (crate::i18n::tr("dmCall.networkError"), crate::i18n::tr("dmCall.networkError"))
                    } else if text.contains("unauthorized") || text.contains("401") {
                        (crate::i18n::tr("dmCall.unauthorized"), crate::i18n::tr("dmCall.unauthorized"))
                    } else if text.contains("busy") || text.contains("409") {
                        (crate::i18n::tr("dmCall.userBusy"), crate::i18n::tr("dmCall.userBusy"))
                    } else if text.contains("rate_limited") || text.contains("429") {
                        (crate::i18n::tr("dmCall.rateLimited"), crate::i18n::tr("dmCall.rateLimited"))
                    } else {
                        (crate::i18n::tr("dmCall.startFailed"), crate::i18n::tr("dmCall.startFailed"))
                    };
                    this.call.error = Some(stored.to_owned());
                    this.toast(crate::auth::ToastKind::Error, toast, "", cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// `voiceStore.joinWithSession` for a call: the room the server named, no gateway voice state.
    fn dm_call_join_room(&mut self, channel: &str, group: bool, token: String, e2ee: bool, cx: &mut Context<Self>) {
        let name = tr(if group { "dm.groupCall" } else { "dm.dmCall" }).to_owned();
        self.voice_prepare_join(call_key(channel), channel.to_owned(), name);
        // a call grants speaking, camera and screen share to everyone in it
        self.voice.can_speak = true;
        self.voice.can_video = true;
        self.voice.can_stream = true;
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let endpoint = crate::platform::env_endpoint("JUBBIO_LIVEKIT_URL", "wss://livekit.jubbio.com");
        self.start_voice_engine(endpoint, token, session, e2ee, cx);
        self.voice_join_timeout(cx);
        cx.notify();
    }

    /// `VoiceReconnectModal` for a call: a fresh token from `reconnectCall`, then the room again.
    pub(crate) fn dm_call_reconnect(&mut self, cx: &mut Context<Self>) {
        let Some(channel) = self.dm_call_channel() else { return };
        let group = self.call.call.as_ref().is_some_and(|call| call.group);
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let request = channel.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::voice::reconnect_call(&api, &request)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(response) if !response.token.is_empty() => {
                    // the old room is dead; the call itself goes on
                    this.voice.drop_engine();
                    this.call.status = CallStatus::Ongoing;
                    this.dm_call_join_room(&channel, group, response.token, response.e2ee_enabled == Some(true), cx);
                }
                _ => {
                    this.voice.reconnect = true;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// `handleAccept` of the incoming card.
    pub(crate) fn dm_call_accept(&mut self, cx: &mut Context<Self>) {
        let Some(incoming) = self.call.incoming.clone() else { return };
        if self.call.busy {
            return;
        }
        if !self.guard_voice_moderation("voice.join", Some("dm-call-"), cx) {
            return;
        }
        self.call.busy = true;
        crate::voice::sfx::ring(false);
        if self.voice.status != VoiceStatus::Idle {
            self.leave_voice(cx);
        }
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let id = incoming.call_id.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::voice::accept_call(&api, &id)
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.call.busy = false;
                match result {
                    Ok(response) => {
                        crate::voice::sfx::ring(false);
                        this.call.call = Some(CallInfo {
                            id: incoming.call_id.clone(),
                            channel_id: incoming.channel_id.clone(),
                            group: incoming.group,
                        });
                        this.call.status = CallStatus::Ongoing;
                        this.call.error = None;
                        this.call.dismiss_incoming();
                        this.dm_call_join_room(&incoming.channel_id, incoming.group, response.token, response.e2ee_enabled == Some(true), cx);
                    }
                    Err(_) => {
                        this.toast(crate::auth::ToastKind::Error, &tr("dm.callAcceptFailed"), "", cx);
                        this.call.status = CallStatus::Error;
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    /// `handleDecline` of the incoming card: the card goes away whether or not the request succeeds.
    pub(crate) fn dm_call_decline(&mut self, cx: &mut Context<Self>) {
        let Some(incoming) = self.call.incoming.clone() else { return };
        if self.call.busy {
            return;
        }
        self.call.busy = true;
        crate::voice::sfx::ring(false);
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::voice::decline_call(&api, &incoming.call_id)
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let _ = work.await;
            let _ = this.update(cx, |this, cx| {
                this.call.busy = false;
                this.call.dismiss_incoming();
                cx.notify();
            });
        })
        .detach();
    }

    /// `handleJoinCall` of `DMPage`: joins the call already running in the open DM (the accept request, by channel).
    pub(crate) fn dm_call_join_running(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.dm.as_ref().map(|state| state.index) else { return };
        let Some(dm) = self.data().and_then(|data| data.dms.get(index)).cloned() else { return };
        let channel = dm.channel_id.clone();
        if self.voice.status == VoiceStatus::Joined && self.dm_call_channel().as_deref() == Some(channel.as_str()) {
            return;
        }
        if !self.guard_voice_moderation("voice.join", Some("dm-call-"), cx) {
            return;
        }
        if self.voice.status != VoiceStatus::Idle {
            self.leave_voice(cx);
        }
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let request = channel.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::voice::accept_call(&api, &request)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Ok(response) = result {
                    this.call.call = Some(CallInfo {
                        id: channel.clone(),
                        channel_id: channel.clone(),
                        group: dm.is_group,
                    });
                    this.call.status = CallStatus::Ongoing;
                    this.call.error = None;
                    this.call.dismiss_incoming();
                    this.dm_call_join_room(&channel, dm.is_group, response.token, response.e2ee_enabled == Some(true), cx);
                }
            });
        })
        .detach();
    }

    /// Leaving the room of a call (`leaveVoiceChannel` for a `dm-call-` guild). Leaving a 1:1 call ends it for the other
    /// side too; a group call goes on for the others. `server_knows` is set when the server itself ended the call.
    pub(crate) fn dm_call_left(&mut self, cx: &mut Context<Self>) {
        let Some(channel) = self.dm_call_channel() else { return };
        let ends_for_everyone = self.call.call.as_ref().is_some_and(|call| !call.group);
        let notify = !self.call.server_knows;
        self.call.server_knows = false;
        self.call.reset();
        if notify && ends_for_everyone {
            if let Some(session) = self.data().map(|data| data.session.clone()) {
                cx.background_spawn(async move {
                    if let Ok(api) = crate::app_api::AppApi::for_session(session, 0) {
                        let _ = crate::rest::voice::end_dm_call(&api, &channel);
                    }
                })
                .detach();
            }
        }
    }

    /// `leaveDMCallVoice`: the call is over, leave its room without telling the server again.
    fn dm_call_leave_room(&mut self, channel: &str, cx: &mut Context<Self>) {
        if self.dm_call_channel().as_deref() == Some(channel) {
            self.call.server_knows = true;
            self.leave_voice(cx);
        }
    }

    // ---- gateway events ------------------------------------------------------------------------------------------

    /// The `call_*` branch of `useAppEvents`.
    pub(crate) fn dm_call_event(&mut self, kind: &str, data: &Value, cx: &mut Context<Self>) {
        let call_id = crate::wire::id(&data["call_id"]);
        let channel = crate::wire::id(&data["channel_id"]);
        let me = self.me_number();
        let matches_incoming = |call: &CallUi| {
            call.incoming.as_ref().is_some_and(|incoming| {
                call_id.as_deref() == Some(incoming.call_id.as_str()) || channel.as_deref() == Some(incoming.channel_id.as_str())
            })
        };
        let is_current = |call: &CallUi| {
            call.call.as_ref().is_some_and(|current| {
                call_id.as_deref() == Some(current.id.as_str()) || channel.as_deref() == Some(current.channel_id.as_str())
            })
        };
        match kind {
            "call_incoming" => {
                let (Some(call_id), Some(channel)) = (call_id.clone(), channel.clone()) else { return };
                let Some(initiator) = number(&data["initiator_id"]) else { return };
                self.dm_set_active_call(
                    &channel,
                    Some(json!({
                        "status": "active",
                        "initiator_id": initiator,
                        "participant_ids": [initiator],
                        "started_at": chrono::Utc::now().timestamp(),
                    })),
                );
                // our own call does not ring
                if Some(initiator) == me || data["suppress_notification"] == true
                    || !self.dm_notification_settings(&channel).allows_call(chrono::Utc::now().timestamp()) {
                    cx.notify();
                    return;
                }
                self.call.incoming = Some(Incoming {
                    call_id,
                    group: data["call_type"] == "gdm",
                    channel_id: channel,
                });
                // `isUserInDndMode()`: no ringtone while do-not-disturb
                if self.status != 2 {
                    crate::voice::sfx::ring(true);
                }
                cx.notify();
            }
            "call_accepted" => {
                if let (Some(channel), Some(user)) = (channel.clone(), number(&data["user_id"])) {
                    if let Some(mut call) = self.dm_active_call(&channel).filter(|call| !call.is_null()) {
                        let mut ids: Vec<i64> = call["participant_ids"].as_array().into_iter().flatten().filter_map(number).collect();
                        if !ids.contains(&user) {
                            ids.push(user);
                            call["participant_ids"] = json!(ids);
                            self.dm_set_active_call(&channel, Some(call));
                        }
                    }
                }
                if is_current(&self.call) {
                    self.call.status = CallStatus::Ongoing;
                }
                // answered on another device of mine: the card goes away
                if number(&data["user_id"]) == me && matches_incoming(&self.call) {
                    self.call.dismiss_incoming();
                }
                cx.notify();
            }
            "call_user_joined" => {
                let Some(channel) = channel else { return };
                let user = number(&data["user_id"]);
                let listed: Option<Vec<i64>> = data["participants"].as_array().map(|ids| {
                    let mut seen = Vec::new();
                    for id in ids.iter().filter_map(number) {
                        if !seen.contains(&id) {
                            seen.push(id);
                        }
                    }
                    seen
                });
                let updated = match self.dm_active_call(&channel).filter(|call| !call.is_null()) {
                    Some(mut call) => {
                        let ids = listed.unwrap_or_else(|| {
                            let mut ids: Vec<i64> = call["participant_ids"].as_array().into_iter().flatten().filter_map(number).collect();
                            if let Some(user) = user {
                                if !ids.contains(&user) {
                                    ids.push(user);
                                }
                            }
                            ids
                        });
                        call["participant_ids"] = json!(ids);
                        call
                    }
                    None => json!({
                        "status": "active",
                        "initiator_id": user.unwrap_or(0),
                        "participant_ids": listed.unwrap_or_else(|| user.into_iter().collect()),
                        "started_at": chrono::Utc::now().timestamp(),
                    }),
                };
                self.dm_set_active_call(&channel, Some(updated));
                cx.notify();
            }
            "call_user_left" => {
                let Some(channel) = channel else { return };
                let left = number(&data["left_user_id"]).or_else(|| number(&data["user_id"]));
                if let Some(mut call) = self.dm_active_call(&channel).filter(|call| !call.is_null()) {
                    let ids: Vec<i64> = match data["participants"].as_array() {
                        Some(list) => list.iter().filter_map(number).filter(|id| Some(*id) != left).collect(),
                        None => call["participant_ids"].as_array().into_iter().flatten().filter_map(number).filter(|id| Some(*id) != left).collect(),
                    };
                    let empty = ids.is_empty() || number(&data["remaining_count"]) == Some(0);
                    if empty {
                        self.dm_set_active_call(&channel, None);
                    } else {
                        call["participant_ids"] = json!(ids);
                        self.dm_set_active_call(&channel, Some(call));
                    }
                }
                cx.notify();
            }
            "call_ended" => {
                crate::voice::sfx::ring(false);
                if let Some(channel) = &channel {
                    self.dm_set_active_call(channel, None);
                }
                if matches_incoming(&self.call) {
                    self.call.dismiss_incoming();
                }
                let current = is_current(&self.call);
                if let Some(channel) = &channel {
                    self.dm_call_leave_room(channel, cx);
                }
                if current {
                    let solo_timeout = data["reason"] == "solo_timeout";
                    self.call.reset();
                    if let Some(seconds) = number(&data["duration_secs"]).filter(|seconds| *seconds > 0) {
                        self.call.last_duration = Some(seconds as u64);
                    }
                    // after the reset, which would clear it
                    if solo_timeout {
                        self.call.solo_modal = true;
                    }
                }
                cx.notify();
            }
            "call_declined" => {
                let nobody_left = crate::wire::uint(&data["remaining_count"]).unwrap_or(0) == 0;
                // A decline can also come from another device of the invitee.
                // Dismiss that invitation without ending a continuing group call.
                let declined_by = crate::wire::id(&data["user_id"]).or_else(|| crate::wire::id(&data["declined_by"]));
                let declined_here = declined_by.is_some() && declined_by == me.map(|id| id.to_string());
                if matches_incoming(&self.call) && (nobody_left || declined_here) {
                    self.call.dismiss_incoming();
                }
                if nobody_left {
                    if let Some(channel) = &channel {
                        self.dm_set_active_call(channel, None);
                        self.dm_call_leave_room(channel, cx);
                    }
                    if is_current(&self.call) {
                        self.call.reset();
                    }
                }
                cx.notify();
            }
            "call_missed" => {
                crate::voice::sfx::ring(false);
                if matches_incoming(&self.call) {
                    self.call.dismiss_incoming();
                }
                if let Some(channel) = &channel {
                    self.dm_set_active_call(channel, None);
                    self.dm_call_leave_room(channel, cx);
                }
                cx.notify();
            }
            _ => {}
        }
    }

    // ---- the people of the call view -----------------------------------------------------------------------------

    /// Who is in the call room: me, and whoever LiveKit lists, named from the DM (the room is not a guild channel, so
    /// there is no voice-state row). While it rings, the other person of a 1:1 call is shown as the ringing tile.
    pub(crate) fn dm_call_people(&self, channel: &str) -> Vec<VoiceParticipant> {
        let Some(dm) = self.data().and_then(|data| data.dms.iter().find(|dm| dm.channel_id == channel)) else {
            return Vec::new();
        };
        let me = self.me_id().unwrap_or_default();
        let mut ids = self.voice.room_members();
        if !ids.contains(&me) {
            ids.push(me.clone());
        }
        let ringing_peer = (self.call.status == CallStatus::Ringing && !dm.is_group)
            .then(|| dm.participant.as_ref().map(|person| person.user_id.to_string()))
            .flatten();
        if let Some(peer) = ringing_peer {
            if !ids.contains(&peer) {
                ids.push(peer);
            }
        }
        ids.into_iter()
            .map(|user_id| {
                let person = dm.participants.iter().chain(dm.participant.iter()).find(|person| person.user_id.to_string() == user_id);
                let (name, avatar) = if user_id == me {
                    self.data()
                        .map(|data| (data.me.display_name.clone().unwrap_or_else(|| data.me.username.clone()), data.me.avatar_url.clone()))
                        .unwrap_or_default()
                } else {
                    (
                        person
                            .map(|person| if person.display_name.is_empty() { person.username.clone() } else { person.display_name.clone() })
                            .unwrap_or_default(),
                        person.and_then(|person| person.avatar_url.clone()),
                    )
                };
                let mine = user_id == me;
                VoiceParticipant {
                    self_mute: mine && (self.voice.self_mute || self.voice.self_deaf),
                    self_deaf: mine && self.voice.self_deaf,
                    streaming: self.voice.has_media(&user_id, true),
                    video: self.voice.has_media(&user_id, false),
                    speaking: self.voice.is_speaking(&user_id),
                    user_id,
                    name,
                    avatar_url: avatar,
                }
            })
            .collect()
    }

    // ---- UI -------------------------------------------------------------------------------------------------------

    /// `DMCallPanel`: connecting, "join the call", or the call view itself above the chat of the open DM.
    pub(crate) fn dm_call_panel(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let index = self.dm.as_ref().map(|state| state.index)?;
        let dm = self.data().and_then(|data| data.dms.get(index)).cloned()?;
        let channel = dm.channel_id.clone();
        let (name, avatar_url, group, _user) = self.dm_call_peer(&channel);

        let in_call = self.dm_call_channel().as_deref() == Some(channel.as_str());
        let connecting = in_call && (self.voice.status == VoiceStatus::Joining || self.call.status == CallStatus::Starting);
        let connected = in_call && self.voice.status == VoiceStatus::Joined;
        let active = dm.active_call.as_ref().filter(|call| call["status"] == "active");
        let participant_count = active.map_or(0, |call| call["participant_ids"].as_array().map_or(0, Vec::len));
        let screen = active.is_some_and(|call| call["has_screen_share"] == true);

        let face = |this: &mut Self, ring: gpui::Rgba, pulse: gpui::Rgba, cx: &mut Context<Self>| -> AnyElement {
            let picture = this.avatar_shaped(avatar_url.as_deref(), &name, 44.0, 16.0, Some(22.0), cx);
            div()
                .relative()
                .flex_none()
                .child(div().absolute().top(px(-4.0)).left(px(-4.0)).size(px(52.0)).rounded_full().bg(pulse))
                .child(div().relative().size(px(44.0)).rounded_full().overflow_hidden().border_2().border_color(ring).child(picture))
                .into_any_element()
        };
        let panel = || div().w_full().flex_none().bg(alpha(Theme::surface_base(), 0.95)).border_b_1().border_color(Theme::border_default());

        if connecting {
            let face = face(self, alpha(tw::blue_500(), 0.4), alpha(tw::blue_500(), 0.2), cx);
            return Some(
                panel()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .py(px(12.0))
                            .px(px(16.0))
                            .child(face)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_size(px(14.0))
                                            .line_height(px(20.0))
                                            .font(crate::theme::inter(FontWeight::MEDIUM))
                                            .text_color(Theme::text_primary())
                                            .truncate()
                                            .child(SharedString::from(name.clone())),
                                    )
                                    .child(
                                        div()
                                            .mt(px(2.0))
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(crate::ui::spinner("dm-call-connecting", 16.0, tw::blue_500()))
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .line_height(px(16.0))
                                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                                    .text_color(tw::blue_400())
                                                    .child(tr("dm.connecting")),
                                            ),
                                    ),
                            ),
                    )
                    .into_any_element(),
            );
        }

        if active.is_some() && participant_count > 0 && !connected {
            let face = face(self, alpha(tw::green_500(), 0.4), alpha(tw::green_500(), 0.2), cx);
            let label = if participant_count == 1 {
                tr("dm.inCall").to_owned()
            } else {
                crate::i18n::format("dm.participantCount", &[("count", &participant_count.to_string())])
            };
            return Some(
                panel()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .py(px(12.0))
                            .px(px(16.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(12.0))
                                    .min_w_0()
                                    .flex_1()
                                    .child(face)
                                    .child(
                                        div()
                                            .min_w_0()
                                            .flex_1()
                                            .child(
                                                div()
                                                    .text_size(px(14.0))
                                                    .line_height(px(20.0))
                                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                                    .text_color(Theme::text_primary())
                                                    .truncate()
                                                    .child(SharedString::from(name.clone())),
                                            )
                                            .child(
                                                div()
                                                    .mt(px(2.0))
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(8.0))
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .gap(px(4.0))
                                                            .child(div().size(px(6.0)).rounded_full().bg(tw::green_500()))
                                                            .child(
                                                                div()
                                                                    .text_size(px(12.0))
                                                                    .line_height(px(16.0))
                                                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                                                    .text_color(tw::green_400())
                                                                    .child(SharedString::from(label)),
                                                            ),
                                                    )
                                                    .when(screen, |row| {
                                                        row.child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .gap(px(4.0))
                                                                .px(px(6.0))
                                                                .py(px(2.0))
                                                                .rounded(px(4.0))
                                                                .bg(alpha(tw::blue_500(), 0.2))
                                                                .border_1()
                                                                .border_color(alpha(tw::blue_500(), 0.3))
                                                                .child(icon("icons/lucide-monitor.svg", 12.0, tw::blue_400()))
                                                                .child(
                                                                    div()
                                                                        .text_size(px(10.0))
                                                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                                                        .text_color(tw::blue_400())
                                                                        .child(tr("dm.screen")),
                                                                ),
                                                        )
                                                    }),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .id("dm-call-join")
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .px(px(12.0))
                                    .py(px(8.0))
                                    .rounded_full()
                                    .bg(tw::green_600())
                                    .hover(|s| s.bg(tw::green_500()))
                                    .cursor_pointer()
                                    .shadow_lg()
                                    .text_size(px(14.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_primary())
                                    .child(icon("icons/lucide-phone.svg", 16.0, Theme::text_primary()))
                                    .child(tr("dm.joinCall"))
                                    .on_click(cx.listener(|this, _, _, cx| this.dm_call_join_running(cx))),
                            ),
                    )
                    .into_any_element(),
            );
        }

        let running = self.call.call.is_some() && self.call.status != CallStatus::Idle;
        if !(running && connected) {
            return None;
        }
        // The call view: a third of the chat area (at least 260px), or all of it when expanded.
        if self.voice.panel.fullscreen && self.voice.social.is_some() { return None; }
        let expanded = self.call.expanded || self.voice.social.is_some();
        let guild = call_key(&channel);
        let conference = self.voice_conference(&guild, &channel, &name, false, cx);
        let height = (self.viewport_h * 0.33).max(260.0);
        let _ = group;
        Some(
            div()
                .id("dm-call-view")
                .relative()
                .flex_none()
                .w_full()
                .min_h(px(260.0))
                .overflow_hidden()
                .bg(Theme::surface_base())
                .border_b_1()
                .border_color(Theme::border_default())
                .when(!expanded, |d| d.h(px(height)))
                .when(expanded, |d| d.flex_1())
                .flex()
                .child(conference)
                .child(
                    div()
                        .id("dm-call-expand")
                        .absolute()
                        .bottom(px(12.0))
                        .left(px(12.0))
                        .size(px(36.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(alpha(tw::black(), 0.5))
                        .hover(|s| s.bg(alpha(tw::black(), 0.7)))
                        .cursor_pointer()
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(icon(
                            if expanded { "icons/lucide-chevron-up.svg" } else { "icons/lucide-chevron-down.svg" },
                            20.0,
                            tw::white(),
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.call.expanded = !this.call.expanded;
                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }

    /// The window-level call dialogs: the incoming-call card and the solo-timeout notice.
    pub(crate) fn dm_call_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let incoming = self.dm_incoming_card(cx);
        let solo = self.dm_solo_timeout_modal(cx);
        if incoming.is_none() && solo.is_none() {
            return None;
        }
        Some(div().absolute().inset_0().children(incoming).children(solo).into_any_element())
    }

    /// `IncomingCallNotification`: a centred 224px card over a scrim, the caller, "Gelen Arama" and the two keys.
    fn dm_incoming_card(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let incoming = self.call.incoming.clone()?;
        let (name, avatar, _group, caller) = self.dm_call_peer(&incoming.channel_id);
        let busy = self.call.busy;
        let face = self.avatar_shaped(avatar.as_deref(), &name, 64.0, 20.0, Some(32.0), cx);
        let status = tr(if incoming.group { "dm.groupCall" } else { "dm.incomingCall" });
        let green = tw::green_500();

        let card = div()
            .id("dm-incoming-call")
            .w(px(224.0))
            .flex()
            .flex_col()
            .items_center()
            .rounded(px(16.0))
            .bg(Theme::surface_overlay())
            .border_1()
            .border_color(Theme::border_default())
            .shadow_lg()
            .occlude()
            .child(
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .pt(px(24.0))
                    .pb(px(12.0))
                    .child(div().absolute().size(px(88.0)).rounded_full().bg(alpha(green, 0.2)))
                    .child(div().absolute().size(px(104.0)).rounded_full().bg(alpha(green, 0.1)))
                    .child(
                        div()
                            .relative()
                            .size(px(64.0))
                            .rounded_full()
                            .overflow_hidden()
                            .border_2()
                            .border_color(alpha(green, 0.5))
                            .child(face),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(2.0))
                    .px(px(16.0))
                    .child(
                        div()
                            .max_w(px(180.0))
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .truncate()
                            .child(crate::name_style::name(caller, name)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(div().size(px(6.0)).rounded_full().bg(green))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .line_height(px(16.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_tertiary())
                                    .child(status),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(32.0))
                    .pt(px(16.0))
                    .pb(px(20.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .id("dm-call-decline")
                                    .size(px(44.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .bg(alpha(tw::red_500(), 0.15))
                                    .border_1()
                                    .border_color(alpha(tw::red_500(), 0.2))
                                    .when(busy, |d| d.opacity(0.5))
                                    .when(!busy, |d| d.cursor_pointer().hover(|s| s.bg(tw::red_500()).border_color(tw::red_500())))
                                    .child(icon("icons/solar-call-cancel-bold.svg", 18.0, tw::red_400()))
                                    .on_click(cx.listener(|this, _, _, cx| this.dm_call_decline(cx))),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_muted())
                                    .child(tr("common.deny")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .id("dm-call-accept")
                                    .size(px(44.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .bg(green)
                                    .shadow(vec![gpui::BoxShadow {
                                        color: alpha(green, 0.4).into(),
                                        offset: gpui::point(px(0.0), px(0.0)),
                                        blur_radius: px(16.0),
                                        spread_radius: px(2.0),
                                    }])
                                    .when(busy, |d| d.opacity(0.5))
                                    .when(!busy, |d| d.cursor_pointer().hover(|s| s.bg(tw::green_600())))
                                    .child(icon("icons/lucide-phone.svg", 18.0, tw::white()))
                                    .on_click(cx.listener(|this, _, _, cx| this.dm_call_accept(cx))),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_muted())
                                    .child(tr("friends.acceptRequest")),
                            ),
                    ),
            );

        // `fixed inset-0 z-[10000] flex items-center justify-center bg-surface-scrim`
        Some(
            gpui::deferred(
                div()
                    .id("dm-incoming-scrim")
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(alpha(tw::black(), 0.55))
                    .occlude()
                    .child(card),
            )
            .with_priority(400)
            .into_any_element(),
        )
    }

    /// `SoloTimeoutModal`: "Arama Sonlandırıldı" after the server hung up a call nobody was in.
    fn dm_solo_timeout_modal(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.call.solo_modal {
            return None;
        }
        let weak = cx.entity().downgrade();
        Some(
            Dialog::new("dm-solo-timeout")
                .bare()
                .max_width(448.0)
                .on_dismiss(move |_, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.call.solo_modal = false;
                        cx.notify();
                    });
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .rounded(px(16.0))
                        .bg(Theme::surface_raised())
                        .border_1()
                        .border_color(Theme::border_strong())
                        .shadow_lg()
                        .overflow_hidden()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .text_center()
                                .px(px(16.0))
                                .py(px(24.0))
                                .child(
                                    div()
                                        .mb(px(16.0))
                                        .size(px(56.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded_full()
                                        .bg(alpha(Theme::surface_inset(), 0.4))
                                        .border_1()
                                        .border_color(Theme::border_subtle())
                                        .child(icon("icons/lucide-clock.svg", 24.0, Theme::text_tertiary())),
                                )
                                .child(
                                    div()
                                        .text_size(px(18.0))
                                        .line_height(px(28.0))
                                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                        .text_color(Theme::text_primary())
                                        .child(tr("dm.callEnded")),
                                )
                                .child(
                                    div()
                                        .mt(px(8.0))
                                        .text_size(px(14.0))
                                        .line_height(px(20.0))
                                        .text_color(Theme::text_muted())
                                        .child(tr("dm.callEndedDesc")),
                                ),
                        )
                        .child(
                            div()
                                .px(px(16.0))
                                .py(px(16.0))
                                .border_t_1()
                                .border_color(Theme::border_subtle())
                                .child(
                                    div()
                                        .id("dm-solo-timeout-ok")
                                        .w_full()
                                        .h(px(40.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(12.0))
                                        .bg(alpha(Theme::surface_inset(), 0.4))
                                        .hover(|s| s.bg(Theme::interactive_muted()))
                                        .cursor_pointer()
                                        .text_size(px(14.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(Theme::text_secondary())
                                        .child(tr("dm.ok"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.call.solo_modal = false;
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn call_state_starts_idle_and_reset_keeps_only_the_last_duration() {
        let mut call = CallUi::default();
        assert!(!call.active());
        call.status = CallStatus::Ongoing;
        call.last_duration = Some(42);
        call.expanded = true;
        call.reset();
        assert_eq!(call.status, CallStatus::Idle);
        assert!(!call.expanded);
        assert_eq!(call.last_duration, Some(42));
    }

    #[test]
    fn call_key_matches_the_web_voice_store_key() {
        assert_eq!(call_key("123"), "dm-call-123");
    }

    #[test]
    fn numbers_read_both_json_numbers_and_strings() {
        assert_eq!(number(&json!(7)), Some(7));
        assert_eq!(number(&json!("7")), Some(7));
        assert_eq!(number(&json!(null)), None);
    }
}
