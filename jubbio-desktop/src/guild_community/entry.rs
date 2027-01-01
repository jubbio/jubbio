use super::*;
use crate::permissions::{CONNECT, VIEW_CHANNEL};

mod room_dialog;
mod visibility;
mod policy;

type Continue = Box<dyn FnOnce(&mut HomeView, &mut Context<HomeView>)>;

pub(super) struct Door {
    guild: String,
    id: String,
    token: u64,
    join: bool,
    next: Continue,
    stage: Step,
    remember_age: bool,
    submitting: bool,
    password: Entity<TextInput>,
    busy: bool,
    error: Option<&'static str>,
}

pub(super) struct Lock {
    guild: String,
    id: String,
    token: u64,
    password: Entity<TextInput>,
    data: Option<Entry>,
    confirm_remove: bool,
    error: Option<&'static str>,
    busy: bool,
}

struct Answer {
    entry: Entry,
    rows: Option<Vec<ChannelCategory>>,
    lease: Lease,
}

#[derive(Deserialize)]
struct RoomList {
    rooms: Vec<Room>,
}

fn secret(cx: &mut Context<HomeView>) -> Entity<TextInput> {
    // The server limits UTF-8 bytes. Keep overlong input invalid instead of
    // silently authenticating or saving a truncated prefix.
    let field = cx.new(|cx| TextInput::new("", true, cx));
    cx.subscribe(&field, |this, input, _: &Edited, cx| {
        if let Some(door) = this.guild_community.door.as_mut().filter(|d| d.password == input) {
            door.error = None;
            cx.notify();
        }
        if let Some(lock) = this.guild_community.lock.as_mut().filter(|l| l.password == input) {
            lock.error = None;
            cx.notify();
        }
    }).detach();
    cx.subscribe(&field, |this, input, _: &crate::input::Submit, cx| {
        if this.guild_community.door.as_ref().is_some_and(|d| d.password == input && d.stage == Step::AskPassword) {
            this.room_confirm(cx);
        } else if this.guild_community.lock.as_ref().is_some_and(|l| l.password == input && !l.confirm_remove) {
            this.save_lock(false, cx);
        }
    }).detach();
    cx.subscribe(&field, |this, input, _: &crate::input::Cancel, cx| {
        if this.guild_community.door.as_ref().is_some_and(|d| d.password == input)
            || this.guild_community.lock.as_ref().is_some_and(|l| l.password == input) {
            this.close_room_layer(cx);
        }
    }).detach();
    field
}

fn entry_path(guild: &str, id: &str) -> Option<String> {
    // Existing navigation fixtures use labels in views; they must still pass
    // through the same authenticated HTTP admission gate in UI tests.
    #[cfg(test)]
    let (guild, id) = match (guild, id) {
        ("qa-guild" | "qa-other", "qa-lobby" | "qa-chat" | "qa-voice") => (
            if guild == "qa-guild" { "91001" } else { "91002" },
            match id {
                "qa-lobby" => "92001",
                "qa-chat" => "92002",
                _ => "92003",
            },
        ),
        other => other,
    };
    (valid_id(guild) && valid_id(id)).then(|| format!("/api/v1/guilds/{guild}/rooms/{id}/entry"))
}

fn read_access(
    api: &AppApi,
    guild: &str,
    id: &str,
    password: Option<String>,
    reload: bool,
) -> Result<Answer, ApiError> {
    let path = entry_path(guild, id).ok_or_else(|| ApiError::local("invalid room"))?;
    if let Some(password) = password {
        let answer: Value = api.silent_json(Method::POST, &path, Some(&json!({"password":password})))?;
        if answer["admitted"] != true {
            return Err(ApiError::local("denied"));
        }
    }
    let clock = Lease::start();
    let entry: Entry = api.silent_json(Method::GET, &path, None)?;
    if !entry.admitted {
        return Ok(Answer {
            entry,
            rows: None,
            lease: clock,
        });
    }
    // Re-read visibility after unlock. A missing lock entry is not a permanent lease.
    let lease = if entry.protected {
        let data: RoomList = api.silent_json(Method::GET, &format!("/api/v1/guilds/{guild}/tools"), None)?;
        let room = data
            .rooms
            .into_iter()
            .find(|r| r.id == id && r.admitted)
            .ok_or_else(|| ApiError::local("denied"))?;
        clock
            .limit(room.admission_ms)
            .ok_or_else(|| ApiError::local("expired"))?
    } else {
        clock
    };
    let rows = if entry.protected || reload {
        Some(api.list_channels(guild)?)
    } else {
        None
    };
    Ok(Answer { entry, rows, lease })
}

fn gate_channel<'a>(rows: &'a [ChannelCategory], id: &str) -> Option<&'a Channel> {
    rows.iter().flat_map(|g| &g.channels).find(|r| r.id == id)
}

fn deny_key(error: &ApiError) -> &'static str {
    match error.status {
        Some(429) => "guildTools.wait",
        Some(400 | 403) => "guildTools.wrong",
        _ => "guildTools.roomError",
    }
}

impl HomeView {
    #[cfg(debug_assertions)]
    pub(crate) fn sync_bench_community(&mut self, cx: &mut Context<Self>) {
        self.sync_room_scope(cx);
    }

    #[cfg(debug_assertions)]
    pub(crate) fn bench_room_prompt(&mut self, case: &str, guild: String, cx: &mut Context<Self>) {
        self.guild_community.door = Some(Door {
            guild, id: "483".into(), token: next_request_epoch(), join: false,
            next: Box::new(|_, _| {}), submitting: false, busy: false, remember_age: false,
            stage: match case { "guild-nav-age" => Step::AskAge, "guild-nav-minor" => Step::Minor, _ => Step::AskPassword },
            error: (case == "guild-nav-wrong").then_some("guildTools.wrong"),
            password: secret(cx),
        });
    }

    pub(crate) fn preview_age_approved(&self, guild: &str, id: &str) -> bool {
        self.data().is_some_and(|d| d.me.id == self.guild_community.account)
            && self.guild_community.approved.contains(&(guild.to_owned(), id.to_owned()))
    }

    pub(crate) fn remembers_age_prompt(&self, guild: &str, id: &str) -> bool {
        self.data().is_some_and(|d| d.me.id == self.guild_community.account)
            && self.guild_community.remembered.contains(guild, id)
    }

    pub(crate) fn acknowledge_channel_age(&mut self, guild: String, id: String, remember: bool) {
        if self.data().is_some_and(|d| d.me.id == self.guild_community.account) {
            if remember {
                self.guild_community.remembered.remember((guild.clone(), id.clone()));
            }
            self.guild_community.approved.insert((guild, id));
        }
    }

    pub(crate) fn preview_age_message(status: Option<&str>) -> &'static str {
        Step::age_status(status).age_message().unwrap_or("guildTools.ageUnavailable")
    }

    pub(crate) fn room_mask(&self, guild: &str, ch: &Channel, bit: u64) -> bool {
        ch.effective_permissions
            .map(|bits| crate::permissions::has(bits, bit))
            .unwrap_or_else(|| self.resolved_guild_access(guild).has(bit))
    }

    pub(crate) fn current_room(&self, guild: &str, id: &str) -> Option<Channel> {
        if self.channel_sidebar_guild().as_deref() == Some(guild) {
            if let Some(Fetch::Ready(rows)) = self.server.as_ref().map(|s| &s.channels) {
                return gate_channel(rows, id).cloned();
            }
        }
        gate_channel(&self.known_channels(guild)?, id).cloned()
    }

    pub(super) fn sync_room_scope(&mut self, cx: &mut Context<Self>) {
        let account = self.data().map(|d| d.me.id).unwrap_or_default();
        if self.guild_community.account != account {
            self.guild_community = State {
                account,
                remembered: age_preference::Remembered::load(account),
                ..Default::default()
            };
        }
        if self
            .guild_community
            .door
            .as_ref()
            .is_some_and(|d| self.channel_sidebar_guild().as_ref() != Some(&d.guild))
        {
            self.guild_community.door = None;
        }
        if self
            .guild_community
            .suspended
            .as_ref()
            .is_some_and(|(g, _)| self.channel_sidebar_guild().as_ref() != Some(g))
        {
            self.guild_community.suspended = None;
        }
        if self
            .guild_community
            .lock
            .as_ref()
            .is_some_and(|lock| !self.lock_scope(&lock.guild, &lock.id))
        {
            self.guild_community.lock = None;
        }
        let expired = self
            .guild_community
            .leases
            .iter()
            .filter(|(_, (_, lease))| lease.expired())
            .map(|(k, _)| k.clone())
            .collect::<Vec<_>>();
        for (guild, id) in expired {
            self.revoke_room(&guild, &id, cx);
        }
    }

    pub(crate) fn guild_open_voice(&mut self, guild: String, id: String, name: String, cx: &mut Context<Self>) {
        let args = (guild.clone(), id.clone(), name.clone());
        if self.guard_room(
            &guild,
            &id,
            true,
            move |this, cx| this.guild_open_voice(args.0, args.1, args.2, cx),
            cx,
        ) {
            return;
        }
        self.open_channel_by_user(id.clone(), cx);
        if !self.voice.is_in(&id) {
            self.sidebar_join_voice(guild, id, name, cx);
        }
    }

    pub(crate) fn guard_selected_room(
        &mut self,
        id: &str,
        after: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(guild) = self.channel_sidebar_guild() else {
            return true;
        };
        self.guard_room(&guild, id, false, after, cx)
    }

    /// On approved re-entry the one-use permit also covers the nested
    /// open_channel -> load messages, and voice sidebar -> voice join call.
    pub(crate) fn guard_room(
        &mut self,
        guild: &str,
        id: &str,
        join: bool,
        after: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> bool {
        self.sync_room_scope(cx);
        let key = (guild.to_owned(), id.to_owned());
        if self.guild_community.permit.as_ref() == Some(&key) {
            return false;
        }
        self.guild_community.suspended = None;
        self.guild_community.door = None;
        if self.channel_sidebar_guild().as_deref() != Some(guild) {
            return true;
        }
        let channel = self.current_room(guild, id);
        let protected = self.protected_rooms(guild);
        let lock = protected.and_then(|list| list.iter().find(|r| r.id == id));
        if channel.is_none() && lock.is_none() {
            if self.room_open(guild, id) {
                self.revoke_room(guild, id, cx);
            }
            return true;
        }
        let restricted = channel.as_ref().is_some_and(|c| c.is_nsfw) || lock.is_some_and(|r| r.is_nsfw);
        let directory_known = protected.is_some();
        let admission = lock.map(|r| (r.admitted, r.admission_ms));
        let age = restricted && !self.guild_community.approved.contains(&key);
        let needs_check = lock.is_some()
            || channel
                .as_ref()
                .is_some_and(|c| matches!(c.channel_type.as_str(), "voice" | "text"));
        if !needs_check && !age {
            return false;
        }
        if age && self.room_open(guild, id) {
            self.revoke_room(guild, id, cx);
        }
        if entry_path(guild, id).is_none() || !self.tools_online() {
            return true;
        }
        // A fresh, permanent administrator exemption can avoid an extra entry
        // request. A timed password grant is always validated again on entry.
        if let Some(channel) = channel.as_ref() {
            let access = self.resolved_guild_access(guild);
            let administrator = access.owner || (access.has(crate::permissions::ADMINISTRATOR)
                && self.room_mask(guild, channel, crate::permissions::ADMINISTRATOR));
            let fresh = !self.history_permissions_pending(guild)
                && !self.channel_sync.history_loading(guild)
                && self.data().is_some_and(|d| d.guilds.iter().any(|g| g.id == guild))
                && directory_known;
            if policy::exempt(
                fresh, administrator, restricted,
                self.room_mask(guild, channel, VIEW_CHANNEL) && (!join || self.room_mask(guild, channel, CONNECT)),
                admission,
            ) {
                self.record_room_pass(key, next_request_epoch(), Lease::start(), cx);
                return false;
            }
        }
        let token = next_request_epoch();
        let door = Door {
            guild: key.0,
            id: key.1,
            token,
            join,
            next: Box::new(after),
            submitting: false,
            remember_age: false,
            stage: if age { Step::CheckingAge } else { Step::AskPassword },
            password: secret(cx),
            busy: false,
            error: None,
        };
        self.guild_community.door = Some(door);
        if age {
            self.check_room_age(cx);
        } else {
            self.check_room(None, cx);
        }
        cx.notify();
        true
    }

    fn check_room_age(&mut self, cx: &mut Context<Self>) {
        let Some(door) = self.guild_community.door.as_mut() else { return };
        door.stage = Step::CheckingAge;
        let token = door.token;
        cx.notify();
        self.run_in_background(
            move |api| api.silent_json::<Value>(Method::GET, "/api/v1/auth/me/channel-age", None),
            move |this, result, cx| {
                this.sync_room_scope(cx);
                let Some(door) = this.guild_community.door.as_mut()
                    .filter(|d| d.token == token && d.stage == Step::CheckingAge) else { return };
                door.stage = Step::age_status(result.as_ref().ok().and_then(|v| v["status"].as_str()));
                if door.stage == Step::AskAge && this.guild_community.remembered.contains(&door.guild, &door.id) {
                    return this.room_confirm(cx);
                }
                cx.notify();
            },
            cx,
        );
    }

    fn check_room(&mut self, password: Option<String>, cx: &mut Context<Self>) {
        let Some(door) = self.guild_community.door.as_mut().filter(|d| !d.busy) else {
            return;
        };
        if password.as_ref().is_some_and(|p| !password_valid(p, false)) {
            door.error = Some("guildTools.wrong");
            cx.notify();
            return;
        }
        let (guild, id, token) = (door.guild.clone(), door.id.clone(), door.token);
        door.busy = true;
        door.submitting = password.is_some();
        door.error = None;
        door.password = secret(cx);
        cx.notify();
        let submitted = password.is_some();
        let reload = password.is_some() || self.current_room(&guild, &id).is_none();
        let revision = self.channel_sync.room_revision(&guild);
        self.run_in_background(
            move |api| read_access(&api, &guild, &id, password, reload),
            move |this, result, cx| {
                if result.as_ref().is_ok_and(|answer| answer.rows.is_some()) {
                    if let Some(door) = this.guild_community.door.as_mut().filter(|door| door.token == token) {
                        if this.channel_sync.room_revision(&door.guild) != revision {
                            // A different room changed during this check. Read the
                            // new list again without resubmitting the password.
                            door.busy = false;
                            this.check_room(None, cx);
                            return;
                        }
                    }
                }
                this.finish_room_check(token, submitted, result, cx);
            },
            cx,
        );
    }

    fn finish_room_check(
        &mut self,
        token: u64,
        submitted: bool,
        result: Result<Answer, ApiError>,
        cx: &mut Context<Self>,
    ) {
        self.sync_room_scope(cx);
        if !self.guild_community.door.as_ref().is_some_and(|d| d.token == token) {
            return;
        }
        let mut door = self.guild_community.door.take().unwrap();
        let (guild, id) = (door.guild.clone(), door.id.clone());
        let key = (guild.clone(), id.clone());
        door.busy = false;
        cx.notify();
        let answer = match result {
            Ok(answer) => answer,
            Err(err) => {
                self.revoke_room(&guild, &id, cx);
                if submitted && door.stage == Step::AskPassword {
                    door.error = Some(deny_key(&err));
                    self.guild_community.door = Some(door);
                } else {
                    self.toast(crate::auth::ToastKind::Error, tr("guildTools.roomError"), "", cx);
                }
                return;
            }
        };
        let ch = match answer.rows.as_ref() {
            Some(rows) => gate_channel(rows, &id).cloned(),
            None => self.current_room(&guild, &id),
        };
        let step = check(
            &answer.entry,
            ch.as_ref().is_some_and(|c| self.room_mask(&guild, c, VIEW_CHANNEL)),
            ch.as_ref().is_some_and(|c| self.room_mask(&guild, c, CONNECT)),
            door.join,
            ch.as_ref().is_some_and(|c| c.is_nsfw),
            self.guild_community.approved.contains(&key),
        );
        if step == Step::Denied || answer.lease.expired() || !self.tools_online() {
            self.revoke_room(&guild, &id, cx);
            self.toast(crate::auth::ToastKind::Error, tr("guildTools.roomError"), "", cx);
            return;
        }
        if step != Step::Approved {
            if step == Step::AskPassword {
                self.revoke_room(&guild, &id, cx);
                if submitted {
                    door.error = Some("guildTools.wrong");
                }
            }
            let needs_age = step == Step::AskAge;
            door.stage = step;
            self.guild_community.door = Some(door);
            if needs_age {
                self.check_room_age(cx);
            }
            return;
        }
        if let Some(mut groups) = answer.rows {
            crate::server::order(&mut groups);
            self.reconcile_visible_rooms(&guild, &groups, cx);
            if let Some(s) = self.server.as_mut() {
                s.set_channels(Fetch::Ready(groups));
            }
            self.channel_sync.mark_stale(&guild);
            self.refresh_guild_admin_tools(cx);
        }
        self.record_room_pass(key, token, answer.lease, cx);
        self.run_room_action(door, cx);
    }

    fn run_room_action(&mut self, door: Door, cx: &mut Context<Self>) {
        if self.channel_sidebar_guild().as_ref() != Some(&door.guild) || !self.tools_online() {
            return;
        }
        self.guild_community.permit = Some((door.guild, door.id));
        (door.next)(self, cx);
        self.guild_community.permit = None;
        cx.notify();
    }

    fn room_confirm(&mut self, cx: &mut Context<Self>) {
        let Some(door) = self.guild_community.door.as_ref().filter(|d| !d.busy) else {
            return;
        };
        if door.stage == Step::AskPassword {
            let password = door.password.read(cx).text().to_owned();
            return self.check_room(Some(password), cx);
        }
        if door.stage == Step::AgeUnavailable {
            return self.check_room_age(cx);
        }
        if door.stage != Step::AskAge {
            return;
        }
        let key = (door.guild.clone(), door.id.clone());
        self.acknowledge_channel_age(key.0.clone(), key.1.clone(), door.remember_age);
        let channel = self.current_room(&key.0, &key.1);
        if channel.is_none_or(|c| matches!(c.channel_type.as_str(), "text" | "voice")) {
            self.check_room(None, cx);
        } else if let Some(door) = self.guild_community.door.take() {
            self.run_room_action(door, cx);
        }
    }

    fn record_room_pass(&mut self, key: (String, String), token: u64, lease: Lease, cx: &mut Context<Self>) {
        self.guild_community.leases.insert(key.clone(), (token, lease));
        if let Some(delay) = lease.remaining() {
            cx.spawn(async move |this, cx| {
                gpui::Timer::after(delay).await;
                let _ = this.update(cx, |this, cx| {
                    if this.guild_community.leases.get(&key).is_some_and(|(t, _)| *t == token) {
                        this.revoke_room(&key.0, &key.1, cx);
                        if this.channel_sidebar_guild().as_ref() == Some(&key.0) {
                            this.refresh_guild_admin_tools(cx);
                        }
                    }
                });
            })
            .detach();
        }
    }

    fn room_open(&self, guild: &str, id: &str) -> bool {
        self.channel_sidebar_guild().as_deref() == Some(guild)
            && self
                .server
                .as_ref()
                .is_some_and(|s| s.channel.as_deref() == Some(id) || s.forum.as_ref().is_some_and(|f| f.channel == id))
    }

    fn revoke_room(&mut self, guild: &str, id: &str, cx: &mut Context<Self>) {
        let key = (guild.to_string(), id.to_string());
        self.clear_stream_previews(Some(guild), Some(id));
        if self
            .forward
            .as_ref()
            .is_some_and(|f| f.source_guild_id == guild && f.source_channel_id == id)
        {
            self.close_forward(cx);
        }
        if self.guild_community.suspended.as_ref() == Some(&key) {
            self.guild_community.suspended = None;
        }
        self.guild_community.leases.remove(&key);
        if self.room_open(guild, id) {
            if self
                .app_channel
                .as_ref()
                .is_some_and(|app| app.guild == guild && app.channel == id)
            {
                self.app_dispose(cx);
            }
            if self.forum_edit.as_ref().is_some_and(|form| form.channel == id) {
                self.close_forum_edit(cx);
            }
            if self.forum_create.as_ref().is_some_and(|form| form.channel == id) {
                self.close_forum_create(cx);
            }
            if self.gallery.take().is_some() {
                crate::video::hide();
            }
            self.realtime.history_epoch = self.realtime.history_epoch.wrapping_add(1);
            if let Some(s) = self.server.as_mut() {
                s.channel = None;
                s.forum = None;
                s.messages = Fetch::Loading;
                s.members = Fetch::Loading;
                s.messages_list.reset(0);
                s.members_list.reset(0);
                s.members_keys.clear();
                s.channel_topic_open_for = None;
            }
            self.message_pins = Default::default();
            self.close_search(cx);
            self.dismiss_attachment_preview(cx);
            self.sync_gateway_subscriptions();
        }
        if self.voice.guild_id.as_deref() == Some(guild) && self.voice.is_in(id) {
            self.leave_voice(cx);
        }
        cx.notify();
    }

    pub(crate) fn room_permissions_changed(&mut self, kind: &str, data: &Value, cx: &mut Context<Self>) {
        let target = crate::wire::id(&data["guild_id"]);
        if kind.contains("member_")
            && crate::wire::id(&data["user_id"]).is_some_and(|id| id != self.guild_community.account.to_string())
        {
            return;
        }
        let patch = data.get("changes").or_else(|| data.get("channel")).unwrap_or(data);
        let channel = crate::wire::id(&data["channel_id"]).or_else(|| crate::wire::id(&patch["id"]));
        let room_event = matches!(
            kind,
            "channel_updated" | "channel_deleted" | "guild_channel_updated" | "guild_channel_deleted"
        );
        let affected = |g: &str, id: &str| {
            target.as_deref().is_none_or(|v| v == g) && (!room_event || channel.as_deref().is_none_or(|v| v == id))
        };
        if !room_event {
            self.clear_stream_previews(target.as_deref(), None);
        }
        if room_event {
            let restricted = patch
                .get("is_nsfw")
                .or_else(|| patch.get("nsfw"))
                .and_then(Value::as_bool);
            let deleted = kind.ends_with("_deleted");
            if restricted.is_some() || deleted {
                // Full channel updates repeat is_nsfw even when only the topic changed.
                if deleted || restricted == Some(false) {
                    self.guild_community.approved.retain(|(g, id)| !affected(g, id));
                }
                if let (Some(guild), Some(id)) = (&target, &channel) {
                    if let Some(flag) = restricted {
                        if self.channel_sidebar_guild().as_ref() == Some(guild) {
                            if let Some(Fetch::Ready(rows)) = self.server.as_mut().map(|s| &mut s.channels) {
                                if let Some(ch) = rows.iter_mut().flat_map(|g| &mut g.channels).find(|r| &r.id == id) {
                                    ch.is_nsfw = flag;
                                }
                            }
                        }
                    }
                    // Forums and app channels have no password lease but an age
                    // restriction must immediately hide their content as well.
                    if deleted || (restricted == Some(true) && !self.preview_age_approved(guild, id)) {
                        self.revoke_room(guild, id, cx);
                    }
                }
            }
        }
        if self
            .guild_community
            .door
            .as_ref()
            .is_some_and(|d| affected(&d.guild, &d.id))
        {
            self.guild_community.door = None;
        }
        let keys = self
            .guild_community
            .leases
            .keys()
            .filter(|(g, id)| affected(g, id))
            .cloned()
            .collect::<Vec<_>>();
        for (guild, id) in keys {
            let key = (guild.clone(), id.clone());
            let open = self.room_open(&guild, &id) || self.guild_community.suspended.as_ref() == Some(&key);
            let voice = self.voice.is_in(&id);
            if !open && !voice {
                self.guild_community.leases.remove(&(guild, id));
                continue;
            }
            // Hide cached messages as soon as a lock can have changed. While
            // re-checking, never let an old response override a newer decision.
            if open && matches!(kind, "guild_tools_changed" | "tools_changed") {
                if self.gallery.take().is_some() {
                    crate::video::hide();
                }
                self.guild_community.suspended = Some(key.clone());
                self.realtime.history_epoch = self.realtime.history_epoch.wrapping_add(1);
                if let Some(s) = self.server.as_mut() {
                    s.channel = None;
                    s.messages = Fetch::Loading;
                    s.members = Fetch::Loading;
                    s.messages_list.reset(0);
                    s.members_list.reset(0);
                    s.members_keys.clear();
                }
                self.message_pins = Default::default();
                self.close_search(cx);
                self.dismiss_attachment_preview(cx);
                self.sync_gateway_subscriptions();
            }
            let token = next_request_epoch();
            if let Some((last, _)) = self.guild_community.leases.get_mut(&key) {
                *last = token;
            }
            self.run_in_background(
                move |api| read_access(&api, &guild, &id, None, true),
                move |this, result, cx| {
                    if !this
                        .guild_community
                        .leases
                        .get(&key)
                        .is_some_and(|(last, _)| *last == token)
                    {
                        return;
                    }
                    let (guild, id) = (&key.0, &key.1);
                    let Ok(answer) = result else {
                        return this.revoke_room(guild, id, cx);
                    };
                    let Some(ch) = answer.rows.as_ref().and_then(|rows| gate_channel(rows, id)) else {
                        return this.revoke_room(guild, id, cx);
                    };
                    if answer.lease.expired()
                        || check(
                            &answer.entry,
                            this.room_mask(guild, ch, VIEW_CHANNEL),
                            this.room_mask(guild, ch, CONNECT),
                            this.voice.is_in(id),
                            ch.is_nsfw,
                            this.guild_community.approved.contains(&key),
                        ) != Step::Approved
                    {
                        return this.revoke_room(guild, id, cx);
                    }
                    if this.guild_community.suspended.as_ref() == Some(&key) {
                        this.guild_community.suspended = None;
                        if this.channel_sidebar_guild().as_ref() == Some(guild)
                            && this
                                .server
                                .as_ref()
                                .is_some_and(|s| s.channel.is_none() && s.orientation.is_none())
                        {
                            this.load_channel_messages(id.clone(), cx);
                        }
                    }
                    this.record_room_pass(key, token, answer.lease, cx);
                    cx.notify();
                },
                cx,
            );
        }
    }

    fn lock_scope(&self, guild: &str, id: &str) -> bool {
        self.channel_settings.as_ref().is_some_and(|s| {
            s.active == "general"
                && s.guild_id == guild
                && s.channel_id == id
                && matches!(s.channel_type.as_str(), "voice" | "text")
                && s.general.loaded
        }) && self.resolved_guild_access(guild).has(crate::permissions::MANAGE_CHANNELS)
            && self.current_room(guild, id).is_some_and(|ch| {
                ch.parent_id.is_none() && (self.resolved_guild_access(guild).owner
                    || self.room_mask(guild, &ch, VIEW_CHANNEL) && self.room_mask(guild, &ch, crate::permissions::MANAGE_CHANNELS))
            })
    }

    pub(crate) fn community_channel_fields(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.channel_settings.as_ref()?;
        if !state.general.loaded || state.channel_type == "url" {
            return None;
        }
        let guild = state.guild_id.clone();
        let id = state.channel_id.clone();
        let mut body = column()
            .child(
                row()
                    .child(crate::ui::icon(
                        crate::ui::action_icons::SECURITY_WARNING,
                        16.,
                        Theme::status_warning(),
                    ))
                    .child(note(tr("guildTools.restricted")).flex_1())
                    .child(
                        div().flex_none().debug_selector(|| "room-age-switch".into())
                        .child(Switch::new("room-18", state.general.nsfw)
                            .disabled(state.saving)
                            .on_toggle(cx.listener(|this, _, _, cx| {
                                if let Some(s) = this.channel_settings.as_mut().filter(|s| !s.saving) {
                                    s.general.nsfw = !s.general.nsfw;
                                    cx.notify();
                                }
                            }))),
                    ),
            )
            .child(note(tr("guildTools.ageDescription")));
        if self.lock_scope(&guild, &id) {
            body = body.child(self.room_lock_settings(guild, id, state.saving, cx));
        }
        Some(body.into_any_element())
    }

    fn show_lock(&mut self, guild: &str, id: &str, cx: &mut Context<Self>) {
        if !self.lock_scope(guild, id) || !valid_id(guild) || !valid_id(id) || !self.tools_online() {
            return;
        }
        let token = next_request_epoch();
        self.guild_community.lock = Some(Lock {
            guild: guild.to_owned(),
            id: id.to_owned(),
            token,
            password: secret(cx),
            data: None,
            confirm_remove: false,
            error: None,
            busy: true,
        });
        let path = format!("/api/v1/guilds/{guild}/rooms/{id}/entry");
        self.run_in_background(
            move |api| api.silent_json::<Entry>(Method::GET, &path, None),
            move |this, result, cx| {
                let Some(lock) = this.guild_community.lock.as_mut().filter(|l| l.token == token) else {
                    return;
                };
                lock.busy = false;
                match result {
                    Ok(data) => lock.data = Some(data),
                    Err(_) => lock.error = Some("guildTools.roomError"),
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    fn save_lock(&mut self, remove: bool, cx: &mut Context<Self>) {
        let Some(lock) = self.guild_community.lock.as_ref() else {
            return;
        };
        if lock.busy || lock.data.is_none() || lock.confirm_remove != remove
            || remove && !lock.data.as_ref().is_some_and(|entry| entry.protected)
            || !self.lock_scope(&lock.guild, &lock.id) || !self.tools_online() {
            return;
        }
        let lock = self.guild_community.lock.as_mut().unwrap();
        let password = lock.password.read(cx).text().to_owned();
        if !remove && !password_valid(&password, true) {
            lock.error = Some("guildTools.passwordSize");
            cx.notify();
            return;
        }
        lock.busy = true;
        lock.error = None;
        lock.password = secret(cx);
        let body = if remove {
            json!({"remove":true})
        } else {
            json!({"password":password})
        };
        let path = format!("/api/v1/guilds/{}/rooms/{}/entry", lock.guild, lock.id);
        let token = lock.token;
        let guild = lock.guild.clone();
        cx.notify();
        self.run_in_background(
            move |api| api.silent_json::<Value>(Method::PUT, &path, Some(&body)),
            move |this, result, cx| {
                if result.as_ref().is_ok_and(|data| data["protected"] == !remove) {
                    if this.guild_community.lock.as_ref().is_some_and(|l| l.token == token) {
                        this.guild_community.lock = None;
                    }
                    this.guild_admin_changed("guild_tools_changed", &json!({"guild_id":guild}), cx);
                    this.toast(crate::auth::ToastKind::Success, tr("guildTools.saved"), "", cx);
                } else if let Some(lock) = this.guild_community.lock.as_mut().filter(|l| l.token == token) {
                    lock.busy = false;
                    lock.error = Some("guildTools.roomError");
                }
                cx.notify();
            },
            cx,
        );
    }

    fn close_room_layer(&mut self, cx: &mut Context<Self>) {
        self.guild_community.door = None;
        self.guild_community.lock = None;
        cx.notify();
    }
}
