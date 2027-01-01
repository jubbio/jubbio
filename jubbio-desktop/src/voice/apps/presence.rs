use super::{model, App, HomeView};
use gpui::{AppContext, Context};
use serde_json::Value;
use std::time::Duration;

pub(in crate::voice) fn remote_app(sid: &str, metadata: &str) -> Option<App> {
    let info = serde_json::from_str::<Value>(metadata).ok()?;
    model::peer_app(sid, info["voice_app_sid"].as_str(), info["voice_app"].as_str())
}

#[derive(Clone, PartialEq, Eq)]
struct Publication {
    guild: String,
    channel: String,
    sid: String,
    reconnect: u64,
    app: Option<App>,
}

#[derive(Default)]
pub(super) struct Presence {
    desired: Option<Publication>,
    writing: Option<u64>,
    retry: u32,
}

impl HomeView {
    pub(super) fn active_voice_app(&self) -> Option<App> {
        model::effective_app(self.watch_presence(), self.tuval_ready(), self.voice.social.is_some())
    }

    pub(in crate::voice) fn sync_app_presence(&mut self, cx: &mut Context<Self>) {
        let app = self.active_voice_app();
        let voice = &self.voice;
        let snapshot = &voice.snapshot;
        let (Some(guild), Some(channel)) = (voice.guild_id.as_deref(), voice.channel_id.as_deref()) else {
            return;
        };
        if guild.starts_with("dm-call-")
            || snapshot.local_sid.is_empty()
            || (app.is_none() && voice.panel.apps.presence.desired.is_none())
        {
            return;
        }
        if voice.panel.apps.presence.desired.as_ref().is_some_and(|old| {
            old.app == app
                && old.sid == snapshot.local_sid
                && old.channel == channel
                && old.guild == guild
                && old.reconnect == snapshot.reconnect_generation
        }) {
            return;
        }
        let publish = Publication {
            guild: guild.into(),
            channel: channel.into(),
            sid: snapshot.local_sid.clone(),
            reconnect: snapshot.reconnect_generation,
            app,
        };
        let state = &mut self.voice.panel.apps.presence;
        state.desired = Some(publish);
        state.retry = 0;
        if state.writing.is_none() {
            self.publish_voice_app(cx);
        }
    }

    /// Only one request at a time. A switch while a POST is pending supersedes
    /// its retry and publishes the newest value immediately after that POST.
    fn publish_voice_app(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let state = &mut self.voice.panel.apps.presence;
        let Some(next) = state.desired.clone() else { return };
        if next.guild.parse::<u64>().is_err() || next.channel.parse::<u64>().is_err() {
            return;
        }
        let request = crate::navigation::next_request_epoch();
        state.writing = Some(request);
        let path = format!("/api/v1/voice/rooms/{}/{}/media-state", next.guild, next.channel);
        let body = serde_json::json!({
            "voice_app": next.app.map_or("", App::id),
            "participant_sid": next.sid,
        });
        let work = cx.background_spawn(async move {
            crate::app_api::AppApi::for_session(session, 0)?.silent_json_with_timeout::<Value>(
                reqwest::Method::POST,
                &path,
                Some(&body),
                Some(Duration::from_secs(5)),
            )
        });
        cx.spawn(async move |view, cx| {
            let result = work.await;
            let Ok(delay) = view.update(cx, |this, _| {
                let state = &mut this.voice.panel.apps.presence;
                if state.writing != Some(request) {
                    return None;
                }
                if state.desired.as_ref() != Some(&next) {
                    return Some(Duration::ZERO);
                }
                if result.is_err_and(|err| !matches!(err.status, Some(400 | 401 | 403))) && state.retry < 2 {
                    state.retry += 1;
                    return Some(Duration::from_millis(400 * u64::from(state.retry)));
                }
                state.writing = None;
                if next.app.is_none() {
                    state.desired = None;
                }
                None
            }) else {
                return;
            };
            let Some(delay) = delay else { return };
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let _ = view.update(cx, |this, cx| {
                let state = &mut this.voice.panel.apps.presence;
                if state.writing != Some(request) {
                    return;
                }
                state.writing = None;
                if this.voice.status == super::VoiceStatus::Joined
                    && state.desired.as_ref().is_some_and(|p| {
                        p.sid == this.voice.snapshot.local_sid
                            && this.voice.guild_id.as_ref() == Some(&p.guild)
                            && this.voice.channel_id.as_ref() == Some(&p.channel)
                    })
                {
                    this.publish_voice_app(cx);
                } else {
                    state.desired = None;
                }
            });
        })
        .detach();
    }
}
