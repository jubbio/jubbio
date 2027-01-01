use super::*;

mod discovery;
mod settings;

#[derive(Deserialize)]
struct Appeal {
    id: String,
    guild_id: String,
    guild_name: String,
    user_id: i64,
    reason: String,
    reply: String,
    decision: String,
    active: bool,
}

impl Appeal {
    fn for_account(&self, account: i64) -> bool {
        account > 0 && self.user_id == account && valid_id(&self.guild_id) && match self.decision.as_str() {
            "" => self.active && self.id == "0",
            "pending" => self.active && valid_id(&self.id),
            "accepted" | "rejected" => valid_id(&self.id),
            _ => false,
        }
    }
    fn for_discovery(&self, guild: &str, account: i64) -> bool {
        self.active
            && self.user_id == account
            && account > 0
            && self.guild_id == guild
            && valid_id(guild)
            && match self.decision.as_str() {
                "" => self.id == "0",
                "pending" | "rejected" => valid_id(&self.id),
                _ => false,
            }
    }
}

#[cfg(test)]
#[test]
fn discovery_appeal_is_scoped_to_the_active_ban_and_account() {
    let mut item: Appeal = serde_json::from_value(json!({
        "id":"0", "guild_id":"91", "guild_name":"Books", "user_id":7, "reason":"",
        "reply":"", "decision":"", "active":true
    }))
    .unwrap();
    assert!(item.for_discovery("91", 7));
    assert!(!item.for_discovery("92", 7));
    assert!(!item.for_discovery("91", 8));
    assert!(appeal_payload(false, item.active, &item.decision, "", "review").is_some());
    item.id = "16".into();
    assert!(!item.for_discovery("91", 7));
    for decision in ["pending", "rejected"] {
        item.decision = decision.into();
        assert!(item.for_discovery("91", 7));
        assert!(appeal_payload(false, item.active, &item.decision, "", "repeat").is_none());
    }
    item.active = false;
    assert!(!item.for_discovery("91", 7));
}

#[cfg(test)]
#[test]
fn personal_appeals_retain_decisions_and_only_offer_open_bans() {
    let mut item: Appeal = serde_json::from_value(json!({
        "id":"0", "guild_id":"91", "guild_name":"Books", "user_id":7, "reason":"",
        "reply":"", "decision":"", "active":true
    }))
    .unwrap();
    assert!(item.for_account(7));
    assert!(!item.for_account(8));
    item.active = false;
    assert!(!item.for_account(7));
    item.id = "15".into();
    for decision in ["accepted", "rejected"] {
        item.decision = decision.into();
        assert!(item.for_account(7));
        assert!(!item.for_discovery("91", 7));
    }
    item.decision = "pending".into();
    assert!(!item.for_account(7));
    item.active = true;
    assert!(item.for_account(7));
    item.guild_id = String::new();
    assert!(!item.for_account(7));
}

#[cfg(test)]
#[test]
fn appeal_replies_are_limited_to_pending_active_items_and_utf16_capacity() {
    let reply = HomeView::appeal_reply_body;
    assert_eq!(reply(true, "pending", "accepted", "  OK  "), Some(json!({"decision":"accepted","reply":"OK"})));
    assert!(reply(true, "pending", "rejected", &"🌼".repeat(250)).is_some());
    assert!(reply(true, "pending", "rejected", &"🌼".repeat(251)).is_none());
    assert!(reply(true, "pending", "pending", "").is_none());
    assert!(reply(false, "pending", "accepted", "").is_none());
    assert!(reply(true, "rejected", "accepted", "").is_none());
}

#[derive(Deserialize)]
struct Listing {
    appeals: Vec<Appeal>,
}
pub(super) struct Appeals {
    token: u64,
    discovery: bool,
    items: Vec<(Appeal, Entity<TextInput>)>,
    busy: bool,
    error: bool,
    refresh_pending: bool,
}

fn appeal_input(height: f32, cx: &mut Context<HomeView>) -> Entity<TextInput> {
    let field = cx.new(|cx| TextInput::new("", false, cx)
        .with_multiline().with_box_height(height).with_max_len(1000));
    cx.subscribe(&field, |_, _, _: &Edited, cx| cx.notify()).detach();
    field
}

impl HomeView {
    pub(crate) fn discovery_appeal_guild(&self) -> Option<&str> {
        let a = self.guild_community.appeals.as_ref().filter(|a| a.discovery)?;
        let (item, _) = a.items.first()?;
        (self.data()?.me.id == item.user_id).then_some(item.guild_id.as_str())
    }

    pub(crate) fn discovery_appeal_epoch(&self) -> Option<u64> {
        let a = self.guild_community.appeals.as_ref().filter(|a| a.discovery && !a.busy)?;
        self.discovery_appeal_guild().map(|_| a.token)
    }

    pub(crate) fn dismiss_discovery_appeal(&mut self) {
        if self.guild_community.appeals.as_ref().is_some_and(|a| a.discovery) {
            self.guild_community.appeals = None;
        }
    }

    // Reuse the member appeal flow with only the ban returned for the clicked
    // guild. No settings navigation or request for unrelated bans is needed.
    pub(crate) fn open_discovery_appeal(&mut self, guild: &str, raw: &Value, cx: &mut Context<Self>) {
        if self.discover.is_none() || !self.tools_online() || self.has_server_preview() {
            return;
        }
        let Some(account) = self.data().map(|d| d.me.id) else {
            return;
        };
        let Some(item) = serde_json::from_value::<Appeal>(raw.clone())
            .ok()
            .filter(|a| a.for_discovery(guild, account))
        else {
            self.toast(crate::auth::ToastKind::Error, tr("common.error"), "", cx);
            return;
        };
        if self.discovery_appeal_guild() == Some(guild) {
            let a = self.guild_community.appeals.as_mut().unwrap();
            if !a.busy {
                let (previous, field) = &mut a.items[0];
                if !previous.decision.is_empty() && item.decision.is_empty() {
                    field.update(cx, |input, cx| input.set_text("", cx));
                }
                *previous = item;
                a.token = next_request_epoch();
                a.error = false;
                cx.notify();
            }
            return;
        }
        let field = appeal_input(80., cx);
        self.guild_community.appeals = Some(Appeals {
            token: next_request_epoch(),
            discovery: true,
            items: vec![(item, field)],
            busy: false,
            error: false,
            refresh_pending: false,
        });
        cx.notify();
    }

    fn appeal_available(&self, a: &Appeals) -> bool {
        if !a.discovery {
            return self.appeal_scope();
        }
        self.tools_online()
            && self.discover.is_some()
            && !self.has_server_preview()
            && self.settings.is_none()
            && self.server_settings.is_none()
            && a.items
                .first()
                .is_some_and(|(item, _)| self.data().is_some_and(|d| d.me.id == item.user_id))
    }

    fn appeal_panel_open(&self) -> bool {
        self.settings.as_ref().is_some_and(|s| !s.hidden && matches!(s.active, crate::user_settings::Tab::BlockedUsers))
    }

    fn appeal_scope(&self) -> bool {
        self.tools_online() && self.appeal_panel_open()
    }

    pub(crate) fn refresh_appeals_event(&mut self, kind: &str, _data: &Value, cx: &mut Context<Self>) {
        if kind != "guild_appeal_reviewed" || !self.appeal_scope() { return; }
        if let Some(a) = self.guild_community.appeals.as_mut().filter(|a| !a.discovery) {
            if a.busy {
                a.refresh_pending = true;
                return;
            }
            self.open_appeals(cx);
        }
    }

    fn open_appeals(&mut self, cx: &mut Context<Self>) {
        if !self.appeal_scope() { return; }
        let Some(account) = self.data().map(|d| d.me.id).filter(|id| *id > 0) else { return };
        let token = next_request_epoch();
        let items = self.guild_community.appeals.take().filter(|a| !a.discovery)
            .map(|a| a.items).unwrap_or_default();
        self.guild_community.appeals = Some(Appeals {
            token,
            discovery: false,
            items,
            busy: true,
            error: false,
            refresh_pending: false,
        });
        self.run_in_background(
            move |api| api.silent_json::<Listing>(Method::GET, "/api/v1/guild-bans", None),
            move |this, result, cx| {
                if this.data().is_none_or(|d| d.me.id != account) || !this.appeal_scope() { return; }
                let Some(a) = this.guild_community.appeals.as_mut().filter(|a| a.token == token) else { return };
                a.busy = false;
                a.error = result.is_err();
                if let Ok(data) = result {
                    let mut old = std::mem::take(&mut a.items);
                    for item in data.appeals.into_iter().filter(|item| item.for_account(account)).take(100) {
                        let field = old.iter().position(|(prev,_)| {
                            prev.guild_id == item.guild_id && prev.id == item.id && prev.user_id == account
                        }).map(|index| old.swap_remove(index).1).unwrap_or_else(|| appeal_input(60., cx));
                        a.items.push((item, field));
                    }
                }
                if a.refresh_pending { this.open_appeals(cx); }
                cx.notify();
            }, cx,
        );
        cx.notify();
    }

    pub(crate) fn appeal_reply_body(active: bool, current: &str, decision: &str, reply: &str) -> Option<Value> {
        if reply.encode_utf16().count() > 500 { return None; }
        appeal_payload(true, active, current, decision, reply)
    }

    fn submit_appeal(&mut self, token: u64, index: usize, decision: &str, cx: &mut Context<Self>) {
        let Some(a) = self
            .guild_community
            .appeals
            .as_ref()
            .filter(|a| a.token == token && !a.busy)
        else {
            return;
        };
        if !self.appeal_available(a) {
            return;
        }
        let Some((item, field)) = a.items.get(index) else {
            return;
        };
        if item.user_id != self.data().map(|d| d.me.id).unwrap_or_default()
            || field.read(cx).text().encode_utf16().count() > 1000 { return; }
        let Some(body) = appeal_payload(
            false,
            item.active,
            &item.decision,
            decision,
            field.read(cx).text().as_ref(),
        ) else {
            self.guild_community.appeals.as_mut().unwrap().error = true;
            cx.notify();
            return;
        };
        let path = format!("/api/v1/guilds/{}/appeals", item.guild_id);
        let method = Method::POST;
        let discovery = a.discovery;
        let guild_id = item.guild_id.clone();
        let account = item.user_id;
        let reason = body["reason"].as_str().unwrap_or_default().to_owned();
        let token = next_request_epoch();
        let a = self.guild_community.appeals.as_mut().unwrap();
        a.token = token;
        a.error = false;
        a.busy = true;
        cx.notify();
        self.run_in_background(
            move |api| match api.silent_json::<Value>(method, &path, Some(&body)) {
                // Another client may already have submitted the appeal.
                Err(error) if discovery && error.status == Some(409) => {
                    let listing = api.silent_json::<Listing>(Method::GET, "/api/v1/guild-bans", None)?;
                    listing
                        .appeals
                        .into_iter()
                        .find(|item| item.for_discovery(&guild_id, account) && !item.decision.is_empty())
                        .map(Some)
                        .ok_or(error)
                }
                other => other.map(|_| None),
            },
            move |this, result, cx| {
                let Some(a) = this.guild_community.appeals.as_mut().filter(|a| a.token == token) else {
                    return;
                };
                a.token = next_request_epoch();
                a.busy = false;
                a.error = result.is_err();
                if discovery {
                    if let Some((item, _)) = a.items.get_mut(index) {
                        match result {
                            Ok(Some(existing)) => *item = existing,
                            Ok(None) => {
                                item.reason = reason;
                                item.decision = "pending".into();
                            }
                            Err(_) => {}
                        }
                    }
                    cx.notify();
                    return;
                }
                let conflict = result.as_ref().is_err_and(|err| err.status == Some(409));
                let refresh = result.is_ok() || conflict || a.refresh_pending;
                if result.is_ok() {
                    if let Some((item, _)) = a.items.get_mut(index) {
                        item.reason = reason;
                        item.decision = "pending".into();
                    }
                    this.toast(crate::auth::ToastKind::Success, tr("guildTools.saved"), "", cx);
                }
                if refresh && this.appeal_scope() { this.open_appeals(cx); }
                cx.notify();
            },
            cx,
        );
    }

    pub(super) fn sync_appeals_scope(&mut self) {
        let Some(a) = self.guild_community.appeals.as_ref() else { return };
        if !self.appeal_available(a) {
            // Keep an unsent draft during a temporary disconnect, but never
            // let a previous account or a closed panel retain the editor.
            let same_account = self.data().is_some_and(|d| d.me.id == self.guild_community.account);
            let same_panel = if a.discovery {
                self.discover.is_some() && self.settings.is_none() && self.server_settings.is_none()
                    && !self.has_server_preview()
            } else {
                self.appeal_panel_open()
            };
            if !self.tools_online() && same_account && same_panel {
                let a = self.guild_community.appeals.as_mut().unwrap();
                if a.busy { a.token = next_request_epoch(); }
                a.busy = false;
                a.refresh_pending = true;
            } else {
                self.guild_community.appeals = None;
            }
        }
    }
}
