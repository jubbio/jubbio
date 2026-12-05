//! The client half of an app channel (`AppChannelView.tsx` effect): launch + ticket refresh, the bridge calls of
//! the app (`rpc` switch), version pinning of rooms and the lifecycle of the view. The page side is
//! `tools/app-host.js`; `video/app_host.rs` carries the messages.
use crate::app_channel::AppChannel;
use crate::home::HomeView;
use crate::rest::apps::AppLaunch;
use crate::video::app_host::{self, Event};
use gpui::Context;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) fn removed() -> &'static str {
    crate::i18n::tr("appChannel.removed")
}

fn open_failed() -> &'static str {
    crate::i18n::tr("appChannel.openFailed")
}

static SESSIONS: AtomicU64 = AtomicU64::new(1);

/// Called with the outcome of a launch: `Ok` or the error code.
pub(crate) type Waiter = Box<dyn FnOnce(&mut HomeView, Result<(), String>, &mut Context<HomeView>)>;

/// `launch` failed: the web maps the HTTP status when the platform sends no code.
fn launch_code(error: &crate::api::ApiError) -> String {
    error.code.clone().unwrap_or_else(|| {
        match error.status {
            Some(401) => "UNAUTHENTICATED",
            Some(403) => "PERMISSION_DENIED",
            Some(404) => "NOT_FOUND",
            Some(429) => "RATE_LIMITED",
            _ => "SERVICE_UNAVAILABLE",
        }
        .to_owned()
    })
}

fn is_fatal(code: &str) -> bool {
    matches!(code, "UNAUTHENTICATED" | "PERMISSION_DENIED" | "NOT_FOUND" | "VERSION_CONFLICT")
}

/// `readDeviceAppTheme`: the theme of the client as the app sees it.
fn device_theme() -> (&'static str, Value) {
    use crate::theme::Theme;
    let css = |color: gpui::Rgba| {
        format!(
            "#{:02x}{:02x}{:02x}",
            (color.r * 255.0).round() as u8,
            (color.g * 255.0).round() as u8,
            (color.b * 255.0).round() as u8
        )
    };
    let light = Theme::kind() == crate::theme::ThemeKind::Light;
    (
        if light { "light" } else { "dark" },
        json!({
            "background": css(Theme::surface_base()),
            "surface": css(Theme::surface_raised()),
            "elevated": css(Theme::surface_overlay()),
            "text": css(Theme::text_primary()),
            "muted": css(Theme::text_muted()),
            "border": css(Theme::border_default()),
            "accent": css(Theme::accent_primary()),
            "accentText": css(Theme::on_accent_button()),
        }),
    )
}

impl AppChannel {
    /// The context the app sees (`themedContext`): the launch context, the device theme, the pinned room.
    fn app_context(&self, launch: &AppLaunch) -> Value {
        let mut context = serde_json::to_value(&launch.context).unwrap_or_else(|_| json!({}));
        let (theme, colors) = device_theme();
        if let Some(object) = context.as_object_mut() {
            object.insert("theme".into(), json!(theme));
            object.insert("themeColors".into(), colors);
            if let Some((room, role)) = &self.room_selection {
                object.insert("initialRoom".into(), json!({ "roomId": room, "role": role }));
            }
        }
        context
    }
}

impl HomeView {
    /// Starts the view of the open app channel: a new session, a launch, then the page.
    pub(crate) fn app_start(&mut self, guild: String, channel: String, room_selection: Option<(String, String)>, retry: u32, cx: &mut Context<Self>) {
        if !self.moderation_allows(crate::moderation_ui::Action::AppUse, Some(&guild)) { return; }
        self.app_close_view();
        let session = SESSIONS.fetch_add(1, Ordering::Relaxed);
        let chat_open = self.app_channel.as_ref()
            .is_some_and(|app| app.guild == guild && app.channel == channel && app.chat_open);
        self.app_channel = Some(AppChannel {
            guild,
            channel,
            session,
            launch: None,
            release: None,
            ticket: String::new(),
            loading: true,
            error: String::new(),
            chat_open,
            menu_open: false,
            frame_loaded: false,
            rooms: Vec::new(),
            room_selection,
            retry,
            refreshing: None,
            last_theme: String::new(),
            opened_at: None,
            transport: None,
            voice_request: None,
            voice_pending: false,
            owned_voice: None,
            voice_timer: None,
        });
        self.app_ensure_pump(cx);
        self.app_refresh(
            Box::new(move |this, result, cx| {
                let Some(app) = this.app_channel.as_mut().filter(|app| app.session == session) else { return };
                app.loading = false;
                if let Err(code) = result {
                    if app.error.is_empty() {
                        app.error = if code.is_empty() { open_failed().to_owned() } else { code };
                    }
                    cx.notify();
                    return;
                }
                this.app_open_page(cx);
            }),
            cx,
        );
    }

    /// Registers the page of the launched app (the native view is placed while the pane paints).
    fn app_open_page(&mut self, cx: &mut Context<Self>) {
        let Some(app) = self.app_channel.as_mut() else { return };
        let Some(launch) = app.launch.clone() else { return };
        let context = app.app_context(&launch);
        app.last_theme = context["themeColors"].to_string();
        app_host::register(app.session, &launch.entry_url, &launch.manifest.name, &context);
        if app.transport.is_none() {
            app.transport = Some(crate::app_transport::start(app.session));
        }
        app.opened_at = Some(std::time::Instant::now());
        app_host::note(format!("page registered for session {} → {}", app.session, launch.entry_url));
        cx.notify();
    }

    /// `refresh()`: launches again for a fresh ticket (the first launch of the view included).
    pub(crate) fn app_refresh(&mut self, then: Waiter, cx: &mut Context<Self>) {
        let Some(app) = self.app_channel.as_mut() else { return };
        if let Some(waiters) = app.refreshing.as_mut() {
            waiters.push(then);
            return;
        }
        app.refreshing = Some(vec![then]);
        let (guild, channel, session) = (app.guild.clone(), app.channel.clone(), app.session);
        let room = app.rooms.first().cloned().or_else(|| app.room_selection.as_ref().map(|(room, _)| room.clone()));
        self.run_in_background(
            move |api| crate::rest::apps::launch(&api, &guild, &channel, room.as_deref()).map(|launch| launch.data),
            move |this, result, cx| this.app_refreshed(session, result, cx),
            cx,
        );
    }

    fn app_refreshed(&mut self, session: u64, result: Result<AppLaunch, crate::api::ApiError>, cx: &mut Context<Self>) {
        let Some(app) = self.app_channel.as_mut().filter(|app| app.session == session) else { return };
        let waiters = app.refreshing.take().unwrap_or_default();
        let finish = |this: &mut Self, waiters: Vec<Waiter>, result: Result<(), String>, cx: &mut Context<Self>| {
            for waiter in waiters {
                waiter(this, result.clone(), cx);
            }
        };
        let launch = match result {
            Ok(launch) => launch,
            Err(error) => {
                let code = launch_code(&error);
                let message = error.code.clone().unwrap_or_else(|| crate::i18n::tr("appChannel.serviceUnavailable").to_owned());
                if is_fatal(&code) {
                    app.error = removed().to_owned();
                    app.launch = None;
                    self.app_close_view_keep_state();
                    cx.notify();
                }
                let shown = if is_fatal(&code) { code } else { message };
                finish(self, waiters, Err(shown), cx);
                return;
            }
        };
        if let Some(release) = app.release.as_ref() {
            if launch.context.application_id != release.context.application_id
                || launch.context.application_version != release.context.application_version
            {
                let provided = release.provider.as_deref() == Some("jubbio");
                if provided && app.rooms.is_empty() && app.room_selection.is_none() {
                    // 'Güncel oyun sürümü açılıyor…': the view starts again on the current release
                    let (guild, channel, retry) = (app.guild.clone(), app.channel.clone(), app.retry + 1);
                    finish(self, waiters, Err("DISPOSED".to_owned()), cx);
                    self.app_start(guild, channel, None, retry, cx);
                    return;
                }
                app.error = removed().to_owned();
                app.launch = None;
                self.app_close_view_keep_state();
                finish(self, waiters, Err("VERSION_CONFLICT".to_owned()), cx);
                cx.notify();
                return;
            }
        }
        app.ticket = launch.ticket.clone();
        let first = app.release.is_none();
        if first {
            app.release = Some(launch.clone());
        }
        app.launch = Some(launch.clone());
        if !first {
            let context = app.app_context(&launch);
            let session = app.session;
            app_host::eval(session, format!("window.__jb&&window.__jb.context({context})"));
        }
        finish(self, waiters, Ok(()), cx);
    }

    /// Stops the page and the native view of the open session.
    fn app_close_view_keep_state(&mut self) {
        if let Some(app) = self.app_channel.as_mut() {
            app_host::unregister(app.session);
            app.transport = None;
            app.voice_request = None;
            app.voice_pending = false;
            app.voice_timer = None;
        }
        app_host::close();
    }

    /// Ends the view for good: leaves the rooms of a Jubbio game (`releaseRooms`) and drops the page.
    pub(crate) fn app_close_view(&mut self) {
        let Some(app) = self.app_channel.as_ref() else { return };
        let (guild, ticket, rooms, provided) = (
            app.guild.clone(),
            app.ticket.clone(),
            app.rooms.clone(),
            app.release.as_ref().is_some_and(|release| release.provider.as_deref() == Some("jubbio")),
        );
        let _ = guild;
        if provided && !ticket.is_empty() && !rooms.is_empty() {
            if let Some(session) = self.data().map(|data| data.session.clone()) {
                std::thread::spawn(move || {
                    let Ok(api) = crate::app_api::AppApi::for_session(session, 0) else { return };
                    for room in rooms {
                        let _ = scoped(&api, &ticket, "rooms/leave", &json!({ "roomId": room }), "POST");
                    }
                });
            }
        }
        self.app_close_view_keep_state();
    }

    /// The channel was left: everything of the view ends.
    pub(crate) fn app_dispose(&mut self, cx: &mut Context<Self>) {
        self.app_close_view();
        self.app_channel = None;
        self.app_pump = None;
        cx.notify();
    }

    /// Leaving the app channel (or the server) ends the view; called every frame.
    pub(crate) fn app_housekeeping(&mut self, cx: &mut Context<Self>) {
        let Some(app) = self.app_channel.as_ref() else { return };
        // A reload of the channel list must not end the view: only another channel or server does.
        let channel = self.server.as_ref().and_then(|state| state.channel.clone());
        let guild = self.server.as_ref().and_then(|state| self.data().and_then(|data| data.guilds.get(state.guild)).map(|guild| guild.id.clone()));
        if channel.as_deref() != Some(app.channel.as_str()) || guild.as_deref() != Some(app.guild.as_str()) {
            self.app_dispose(cx);
        }
    }

    /// Whether the native view may be on screen: nothing covers the window and no dialog of the view is open.
    pub(crate) fn app_native_visible(&self) -> bool {
        self.native_surface_clear()
            && self.app_inbox.is_none()
            && self.app_binding.is_none()
            && self.member_journey.is_none()
            && self.server.as_ref().is_none_or(|state| state.channel_sidebar_dialog.is_none())
            && self.app_channel.as_ref().is_none_or(|app| app.voice_request.is_none())
            && self.open_app_scope().is_some()
    }

    // --- the event pump --------------------------------------------------------------------------------------

    fn app_ensure_pump(&mut self, cx: &mut Context<Self>) {
        if self.app_pump.is_some() {
            return;
        }
        self.app_pump = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(std::time::Duration::from_millis(30)).await;
            let alive = this.update(cx, |this, cx| {
                this.app_pump_events(cx);
                this.app_channel.is_some()
            });
            if !alive.unwrap_or(false) {
                break;
            }
        }));
    }

    fn app_pump_events(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.app_channel.as_ref().map(|app| app.session) else { return };
        for event in app_host::drain() {
            match event {
                Event::Trace(text) => app_host::note(text),
                Event::Loaded(id) if id == session => {
                    if let Some(app) = self.app_channel.as_mut() {
                        app.frame_loaded = true;
                    }
                    app_host::note("frame loaded");
                    cx.notify();
                }
                Event::Attached(id) if id == session => app_host::note("app attached to the bridge"),
                Event::Rpc { session: id, id: call, method, params } if id == session => {
                    app_host::trace(format!("rpc {method} {call}"));
                    self.app_rpc(call, method, params, cx);
                }
                Event::Abort { session: id, id: call } if id == session => self.app_abort(&call, cx),
                Event::Channel { session: id, name, data } if id == session => {
                    // `events` of AppChannelView: what the app is told about its channel
                    let (event, data) = match name.as_str() {
                        "document_changed" => ("document.changed", data),
                        "rooms_changed" => ("rooms.changed", data),
                        "status" => ("lifecycle.changed", json!({ "connection": data })),
                        "clock" => ("clock.updated", data),
                        _ => continue,
                    };
                    app_host::eval(session, format!("window.__jb&&window.__jb.event({},{data})", json!(event)));
                }
                Event::NeedCredentials(id) if id == session => {
                    self.app_refresh(
                        Box::new(move |this, result, _cx| {
                            let Some(app) = this.app_channel.as_ref().filter(|app| app.session == id) else { return };
                            let answer = match (result, app.launch.as_ref()) {
                                (Ok(()), Some(launch)) => Ok((launch.event_endpoint.clone(), launch.ticket.clone())),
                                (Err(code), _) => Err(code),
                                _ => Err("SERVICE_UNAVAILABLE".to_owned()),
                            };
                            if let Some(transport) = app.transport.as_ref() {
                                transport.credentials(answer);
                            }
                        }),
                        cx,
                    );
                }
                _ => {}
            }
        }
        // A frame that never reports its load must not leave the view hidden for good.
        if let Some(app) = self.app_channel.as_mut() {
            if !app.frame_loaded && app.opened_at.is_some_and(|at| at.elapsed() > std::time::Duration::from_secs(3)) {
                app.frame_loaded = true;
                app_host::note("the frame did not report its load in 3 s; showing the view anyway");
                cx.notify();
            }
        }
        // `observeDeviceAppTheme`: a changed theme reaches the app as a new context
        if let Some(app) = self.app_channel.as_mut() {
            if let Some(launch) = app.launch.clone().filter(|_| app.release.is_some()) {
                let context = app.app_context(&launch);
                let colors = context["themeColors"].to_string();
                if colors != app.last_theme {
                    app.last_theme = colors;
                    app_host::eval(app.session, format!("window.__jb&&window.__jb.context({context})"));
                }
            }
        }
    }

    // --- the bridge calls ---------------------------------------------------------------------------------------

    fn app_ok(&self, call: &str, value: Value) {
        if let Some(app) = self.app_channel.as_ref() {
            app_host::reply(app.session, call, true, &value);
        }
    }

    fn app_err(&self, call: &str, code: &str) {
        if let Some(app) = self.app_channel.as_ref() {
            app_host::reply(app.session, call, false, &json!({ "code": code }));
        }
    }

    /// The `rpc` switch of `AppChannelView`.
    fn app_rpc(&mut self, call: String, method: String, params: Value, cx: &mut Context<Self>) {
        if self.app_channel.as_ref().is_some_and(|app| !self.moderation_allows(crate::moderation_ui::Action::AppUse, Some(&app.guild))) {
            self.app_err(&call, "APP_ACCESS_REVOKED");
            return;
        }
        let text = |key: &str| params[key].as_str().map(str::to_owned);
        match method.as_str() {
            "rooms.list" => self.app_request(call, "rooms".into(), json!({}), "GET", None, cx),
            "rooms.create" => self.app_request(call, "rooms".into(), params, "POST", None, cx),
            "rooms.close" => self.app_request(call, "rooms/close".into(), params, "POST", None, cx),
            "rooms.delete" => self.app_request(call, "rooms/delete".into(), params, "POST", None, cx),
            "rooms.join" => {
                let role = text("role").filter(|role| matches!(role.as_str(), "player" | "spectator"));
                match (text("roomId"), role) {
                    (Some(room), Some(role)) => self.app_request(call, "rooms/join".into(), params, "POST", Some(Follow::Join { room, role }), cx),
                    _ => self.app_err(&call, "BAD_REQUEST"),
                }
            }
            "rooms.leave" => {
                let room = params["roomId"].as_str().map(str::to_owned).unwrap_or_else(|| params["roomId"].to_string());
                self.app_request(call, "rooms/leave".into(), json!({ "roomId": room }), "POST", Some(Follow::Leave { room }), cx)
            }
            "rooms.command" => {
                let joined = text("roomId")
                    .is_some_and(|room| self.app_channel.as_ref().is_some_and(|app| app.rooms.contains(&room)));
                if joined {
                    self.app_request(call, "rooms/command".into(), params, "POST", None, cx)
                } else {
                    self.app_err(&call, "PERMISSION_DENIED")
                }
            }
            "documents.get" => self.app_request(call, "documents/get".into(), params, "POST", None, cx),
            "documents.update" => self.app_request(call, "documents/update".into(), params, "POST", None, cx),
            "jobs.list" => self.app_request(call, "jobs".into(), json!({}), "GET", None, cx),
            "jobs.create" => self.app_request(call, "jobs".into(), params, "POST", None, cx),
            "notifications.send" => self.app_request(call, "notifications".into(), params, "POST", None, cx),
            "jobs.delete" => match text("jobId").filter(|id| is_uuid(id)) {
                Some(id) => self.app_request(call, format!("jobs/{id}"), json!({}), "DELETE", None, cx),
                None => self.app_err(&call, "BAD_REQUEST"),
            },
            "voice.join" | "voice.leave" => self.app_voice(call, method, params, cx),
            _ => self.app_err(&call, "PERMISSION_DENIED"),
        }
    }

    /// `request()`: a scoped call with the ticket; an expired ticket is renewed once.
    fn app_request(&mut self, call: String, path: String, params: Value, method: &'static str, follow: Option<Follow>, cx: &mut Context<Self>) {
        self.app_request_try(call, path, params, method, follow, false, cx)
    }

    #[allow(clippy::too_many_arguments)]
    fn app_request_try(&mut self, call: String, path: String, params: Value, method: &'static str, follow: Option<Follow>, retried: bool, cx: &mut Context<Self>) {
        let Some(app) = self.app_channel.as_ref() else { return };
        let session = app.session;
        if app.ticket.is_empty() {
            self.app_refresh(
                Box::new(move |this, result, cx| match result {
                    Ok(()) => this.app_request_try(call, path, params, method, follow, retried, cx),
                    Err(code) => this.app_err(&call, &code),
                }),
                cx,
            );
            return;
        }
        let ticket = app.ticket.clone();
        let (work_path, work_params) = (path.clone(), params.clone());
        self.run_in_background(
            move |api| scoped(&api, &ticket, &work_path, &work_params, method),
            move |this, result, cx| {
                if !this.app_channel.as_ref().is_some_and(|app| app.session == session) {
                    return;
                }
                match result {
                    Ok(data) => this.app_answered(call, data, follow, cx),
                    Err(error) => {
                        let code = error.code.clone().unwrap_or_else(|| "SERVICE_UNAVAILABLE".to_owned());
                        let provided = this
                            .app_channel
                            .as_ref()
                            .and_then(|app| app.release.as_ref())
                            .is_some_and(|release| release.provider.as_deref() == Some("jubbio"));
                        if code == "VERSION_CONFLICT" && provided {
                            // the current release replaces the one this view opened
                            let Some(app) = this.app_channel.as_ref() else { return };
                            let (guild, channel, retry) = (app.guild.clone(), app.channel.clone(), app.retry + 1);
                            this.app_err(&call, "DISPOSED");
                            this.app_start(guild, channel, None, retry, cx);
                            return;
                        }
                        if code != "UNAUTHENTICATED" || retried {
                            this.app_err(&call, &code);
                            return;
                        }
                        this.app_refresh(
                            Box::new(move |this, result, cx| match result {
                                Ok(()) => this.app_request_try(call, path, params, method, follow, true, cx),
                                Err(code) => this.app_err(&call, &code),
                            }),
                            cx,
                        );
                    }
                }
            },
            cx,
        );
    }

    /// What a successful call changes in the view (`rooms.join` / `rooms.leave`).
    fn app_answered(&mut self, call: String, data: Value, follow: Option<Follow>, cx: &mut Context<Self>) {
        match follow {
            None => self.app_ok(&call, data),
            Some(Follow::Join { room, role }) => {
                let Some(app) = self.app_channel.as_mut() else { return };
                let pinned_version = app.release.as_ref().map(|release| release.context.application_version.clone()).unwrap_or_default();
                if data["applicationVersion"].as_str().unwrap_or_default() != pinned_version {
                    // the room runs on another version: the view reopens on it (`setRoomSelection`)
                    let (guild, channel, retry) = (app.guild.clone(), app.channel.clone(), app.retry);
                    self.app_start(guild, channel, Some((room, role)), retry, cx);
                    return;
                }
                if !app.rooms.contains(&room) {
                    app.rooms.push(room);
                }
                self.app_ok(&call, data);
            }
            Some(Follow::Leave { room }) => {
                let Some(app) = self.app_channel.as_mut() else { return };
                app.rooms.retain(|id| *id != room);
                if app.room_selection.as_ref().is_some_and(|(selected, _)| *selected == room) {
                    // the pinned room ended: the view reopens on the current release
                    let (guild, channel, retry) = (app.guild.clone(), app.channel.clone(), app.retry);
                    self.app_ok(&call, data);
                    self.app_start(guild, channel, None, retry, cx);
                    return;
                }
                if app.rooms.is_empty() {
                    // drop the room-pinned grant before the lobby asks for its list
                    self.app_refresh(
                        Box::new(move |this, _result, _cx| this.app_ok(&call, data)),
                        cx,
                    );
                    return;
                }
                self.app_ok(&call, data);
            }
        }
    }

    /// The page gave up on a call: a pending voice consent ends (`signal.addEventListener('abort', cancel)`).
    fn app_abort(&mut self, call: &str, cx: &mut Context<Self>) {
        if self.app_channel.as_ref().and_then(|app| app.voice_request.as_ref()).is_some_and(|request| request.call == call) {
            self.app_voice_answer(false, cx);
        }
    }

    /// `voice.join` / `voice.leave`.
    fn app_voice(&mut self, call: String, method: String, params: Value, cx: &mut Context<Self>) {
        let Some(app) = self.app_channel.as_mut() else { return };
        if method == "voice.leave" {
            // `leaveAppVoice`: only the session the app owns
            let owned = app.owned_voice.clone();
            let live = owned.as_deref().is_some_and(|channel| self.voice.is_in(channel));
            let Some(channel) = owned.filter(|_| live) else {
                self.app_err(&call, "PERMISSION_DENIED");
                return;
            };
            let _ = channel;
            self.leave_voice(cx);
            if let Some(app) = self.app_channel.as_mut() {
                app.owned_voice = None;
                app_host::reply_void(app.session, &call);
            }
            return;
        }
        if app.voice_pending {
            self.app_err(&call, "RATE_LIMITED");
            return;
        }
        app.voice_pending = true;
        let session = app.session;
        let guild = app.guild.clone();
        // `voice/authorize`: the platform names the target; the user has to agree
        let (work_params, ticket) = (params, app.ticket.clone());
        let (answer_call, authorize_guild) = (call.clone(), guild.clone());
        self.run_in_background(
            move |api| scoped(&api, &ticket, "voice/authorize", &work_params, "POST"),
            move |this, result, cx| {
                let Some(app) = this.app_channel.as_mut().filter(|app| app.session == session) else { return };
                match result {
                    Ok(target) => {
                        let channel = target["channelId"].as_str().unwrap_or_default().to_owned();
                        let name = target["name"].as_str().unwrap_or_default().to_owned();
                        app.voice_request = Some(VoiceRequest { call: answer_call, guild: authorize_guild, channel, name });
                        // 30 s to answer (`timer = setTimeout(cancel, 30000)`)
                        app.voice_timer = Some(cx.spawn(async move |this, cx| {
                            cx.background_executor().timer(std::time::Duration::from_secs(30)).await;
                            let _ = this.update(cx, |this, cx| this.app_voice_answer(false, cx));
                        }));
                    }
                    Err(error) => {
                        app.voice_pending = false;
                        let code = error.code.clone().unwrap_or_else(|| "SERVICE_UNAVAILABLE".to_owned());
                        this.app_err(&answer_call, &code);
                    }
                }
                cx.notify();
            },
            cx,
        );
    }

    /// "Katıl" / "Vazgeç": the consent dialog's answer.
    pub(crate) fn app_voice_answer(&mut self, accepted: bool, cx: &mut Context<Self>) {
        let Some(app) = self.app_channel.as_mut() else { return };
        let Some(request) = app.voice_request.take() else { return };
        app.voice_timer = None;
        cx.notify();
        if !accepted {
            app.voice_pending = false;
            let session = app.session;
            app_host::reply(session, &request.call, false, &json!({ "code": "PERMISSION_DENIED" }));
            return;
        }
        // `joinAppVoice`: join, then wait until the voice session is up (30 s)
        let session = app.session;
        app.voice_pending = true;
        self.join_voice(request.guild.clone(), request.channel.clone(), request.name.clone(), cx);
        let started = std::time::Instant::now();
        let (channel, call) = (request.channel, request.call);
        if let Some(app) = self.app_channel.as_mut() {
            app.voice_timer = Some(cx.spawn(async move |this, cx| loop {
                cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
                let done = this.update(cx, |this, cx| {
                    let Some(app) = this.app_channel.as_mut().filter(|app| app.session == session) else { return true };
                    let ours = this.voice.guild_id.is_some() && this.voice.channel_id.as_deref() == Some(channel.as_str());
                    let outcome = if !ours || this.voice.status == crate::voice::VoiceStatus::Idle {
                        Some(Err("SERVICE_UNAVAILABLE"))
                    } else if this.voice.status == crate::voice::VoiceStatus::Joined {
                        Some(Ok(()))
                    } else if started.elapsed() > std::time::Duration::from_secs(30) {
                        Some(Err("TIMEOUT"))
                    } else {
                        None
                    };
                    let Some(outcome) = outcome else { return false };
                    app.voice_pending = false;
                    match outcome {
                        Ok(()) => {
                            app.owned_voice = Some(channel.clone());
                            app_host::reply(session, &call, true, &json!({ "channelId": channel, "connected": true }));
                        }
                        Err(code) => app_host::reply(session, &call, false, &json!({ "code": code })),
                    }
                    cx.notify();
                    true
                });
                if done.unwrap_or(true) {
                    break;
                }
            }));
        }
    }
}

/// `voiceRequest`: what the consent dialog asks.
pub(crate) struct VoiceRequest {
    pub(crate) call: String,
    pub(crate) guild: String,
    pub(crate) channel: String,
    pub(crate) name: String,
}

/// What a call does to the view once it succeeded.
pub(crate) enum Follow {
    Join { room: String, role: String },
    Leave { room: String },
}

fn is_uuid(value: &str) -> bool {
    value.len() == 36 && value.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase() || c == '-')
}

/// `scopedAppRequest`: one call with the ticket; the platform wraps the answer as `{ success, data }`.
fn scoped(api: &crate::app_api::AppApi, ticket: &str, path: &str, params: &Value, method: &str) -> Result<Value, crate::api::ApiError> {
    let body: Value = crate::rest::apps::scoped_app_request(api, api.base(), ticket, path, ticket, params, Some(method), None)?;
    if body["success"] == Value::Bool(false) {
        return Err(crate::api::ApiError {
            status: None,
            code: Some(body["code"].as_str().unwrap_or("SERVICE_UNAVAILABLE").to_owned()),
            message: String::new(),
            retry_after: None,
            details: Value::Null,
        });
    }
    Ok(body.get("data").cloned().unwrap_or(Value::Null))
}
