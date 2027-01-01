//! InviteManagement.tsx: searchable/sortable table, live events, shared create/edit/delete dialogs and vanity URL.
use crate::{
    home::HomeView,
    input::{Edited, TextInput},
    rest::invites::{CreateInvitePayload, Invite, UpdateInvitePayload},
    theme::{alpha, Theme},
    ui::{Button, ButtonVariant, ConfirmDialog, Dialog, Field, Select},
};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, SharedString, Window};
use serde_json::{json, Value};
mod dialogs;
mod share;
mod view;

pub(crate) enum WidgetDraft {
    Selected(String), // An empty code disables the widget on save.
    Manual(Entity<TextInput>),
}

pub struct InvitesState {
    pub invites: Option<Vec<Invite>>,
    pub(crate) widget_draft: Option<WidgetDraft>,
    error: Option<String>,
    request: u64,
    search: Entity<TextInput>,
    sort: (&'static str, bool),
    busy: bool,
    edit: Option<Invite>,
    create: bool,
    edit_max: Entity<TextInput>,
    expiry: String,
    pub confirm_delete: Option<String>,
    copied: Option<String>,
    copy_request: u64,
    vanity: Entity<TextInput>,
    vanity_base: String,
    vanity_busy: bool,
    vanity_error: Option<String>,
    vanity_loaded: bool,
    vanity_copied: bool,
    search_open: bool,
    share: Option<share::ShareState>,
}
impl InvitesState {
    pub(crate) fn widget_load_failed(&self) -> bool {
        self.error.is_some()
    }

    pub(crate) fn widget_codes(&self) -> Option<impl Iterator<Item = &str>> {
        let rows = self.invites.as_ref().filter(|_| self.error.is_none())?;
        Some(rows.iter()
            .filter(|invite| invite.is_active != Some(false) && !expired(invite) && !full(invite))
            .map(|invite| invite.code.as_str()))
    }
}

fn expired(inv: &Invite) -> bool {
    inv.expires_at
        .as_deref()
        .and_then(|v| chrono::DateTime::parse_from_rfc3339(v).ok())
        .is_some_and(|d| d <= chrono::Utc::now())
}
fn uses(inv: &Invite) -> i64 {
    inv.uses.unwrap_or(inv.used_count).max(inv.used_count)
}
fn full(inv: &Invite) -> bool {
    inv.max_uses.is_some_and(|max| max > 0 && uses(inv) >= max)
}
fn creator(inv: &Invite) -> String {
    if inv.created_by.display_name.is_empty() {
        inv.created_by.username.clone()
    } else {
        inv.created_by.display_name.clone()
    }
}
fn normalize(mut inv: Invite) -> Invite {
    let count = uses(&inv);
    inv.used_count = count;
    inv.uses = Some(count);
    inv
}
fn expiry_option(value: &str) -> Option<Option<String>> {
    if value == "keep" {
        None
    } else if value == "remove" {
        Some(None)
    } else {
        value
            .parse::<i64>()
            .ok()
            .filter(|h| [1, 6, 12, 24, 168, 720].contains(h))
            .map(|hours| {
                Some(
                    (chrono::Utc::now() + chrono::Duration::hours(hours))
                        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                )
            })
    }
}
impl HomeView {
    #[cfg(debug_assertions)]
    pub(crate) fn bench_widget_invite(&mut self, cx: &mut Context<Self>) {
        self.bench_server_settings("invites", cx);
        self.install_role_fixture(&[]);
        self.ss_invites_ensure_loaded(cx);
        let state = self.server_settings.as_mut().unwrap().invites.as_mut().unwrap();
        state.request = crate::navigation::next_request_epoch();
        state.vanity_loaded = true;
        state.vanity_error = None;
        state.error = None;
        state.invites = Some(vec![Invite {
            id: "521".into(), code: "Studio48".into(), used_count: 14,
            created_by: crate::rest::invites::InviteCreatedBy2 {
                id: 42, username: "deniz".into(), display_name: "Deniz".into(),
                ..Default::default()
            },
            created_at: "2026-12-18T10:00:00Z".into(), is_active: Some(true),
            ..Default::default()
        }]);
    }

    pub(crate) fn bench_invite_fixture(&mut self, cx: &mut Context<Self>) {
        self.ss_invites_ensure_loaded(cx);
        let state = self.server_settings.as_mut().unwrap().invites.as_mut().unwrap();
        state.request = crate::navigation::next_request_epoch();
        state.error = None;
        state.invites = Some((1..=20).map(|i| Invite {
            id: format!("qa-invite-{i}"), code: format!("qa-invite-{i}"),
            used_count: i, created_at: "2026-11-20T10:00:00Z".into(), ..Default::default()
        }).collect());
    }

    pub(crate) fn bench_invite_dialog(&mut self, dialog: &str, cx: &mut Context<Self>) {
        self.bench_invite_fixture(cx);
        let state = self.server_settings.as_mut().unwrap().invites.as_mut().unwrap();
        match dialog {
            "invite-delete" => state.confirm_delete = Some("qa-invite-1".into()),
            "invite-edit" => state.edit = state.invites.as_ref().and_then(|rows| rows.first().cloned()),
            _ => state.create = true,
        }
    }

    pub(crate) fn ss_invites_ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.server_settings.as_ref().is_none_or(|s| s.invites.is_some()) {
            return;
        }
        let search =
            cx.new(|cx| TextInput::new(crate::i18n::tr("serverSettings.invites.searchPlaceholder"), false, cx));
        let edit_max = cx.new(|cx| {
            TextInput::new(
                crate::i18n::tr("serverSettings.invites.editMaxUsesPlaceholder"),
                false,
                cx,
            )
            .with_max_len(10)
        });
        let vanity =
            cx.new(|cx| TextInput::new(crate::i18n::tr("serverSettings.invites.vanityPlaceholder"), false, cx));
        for input in [&search, &edit_max, &vanity] {
            cx.subscribe(input, |_, _, _: &Edited, cx| cx.notify()).detach();
        }
        self.server_settings.as_mut().unwrap().invites = Some(InvitesState {
            invites: None,
            widget_draft: None,
            error: None,
            request: 0,
            search,
            sort: ("created_at", true),
            busy: false,
            edit: None,
            create: false,
            edit_max,
            expiry: "keep".into(),
            confirm_delete: None,
            copied: None,
            copy_request: 0,
            vanity,
            vanity_base: String::new(),
            vanity_busy: false,
            vanity_error: None,
            vanity_loaded: false,
            vanity_copied: false,
            search_open: false,
            share: None,
        });
        if std::env::var("JUBBIO_BENCH").ok().as_deref() == Some("server-settings")
            && self.server_settings.as_ref().is_some_and(|s| s.guild_id == "qa-guild")
        {
            let i = self.server_settings.as_mut().unwrap().invites.as_mut().unwrap();
            i.invites = Some([("jubbio-design", 12, 100), ("welcome", 3, 0)].iter().map(|(code, uses, max)| serde_json::from_value(serde_json::json!({"id":code,"code":code,"used_count":uses,"max_uses":max,"created_at":"2026-11-20T10:00:00Z","created_by":{"username":"jubbio","display_name":"Jubbio Ekibi"}})).unwrap()).collect());
            i.vanity_loaded = true;
            return;
        }
        self.ss_invites_load(cx);
        self.ss_invites_vanity_load(cx);
    }
    pub(crate) fn ss_invites_load(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.server_settings.as_mut() else { return };
        let (guild, instance) = (s.guild_id.clone(), s.instance);
        let Some(i) = s.invites.as_mut() else { return };
        i.request = crate::navigation::next_request_epoch();
        i.error = None;
        let request = i.request;
        let target = guild.clone();
        self.run_in_background(
            move |api| crate::rest::invites::get_guild_invites(&api, &target),
            move |this, result, cx| {
                let Some(i) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.invites.as_mut())
                    .filter(|i| i.request == request)
                else {
                    return;
                };
                match result {
                    Ok(response) => i.invites = Some(response.invites.into_iter().map(normalize).collect()),
                    Err(error) => i.error = Some(error.message),
                }
                cx.notify();
            },
            cx,
        );
    }
    fn ss_invites_has_tier(&self, guild: &str) -> bool {
        self.stores
            .guild_fuel
            .get(guild)
            .and_then(|s| crate::wire::uint(&s["boost_tier"]))
            .unwrap_or(0)
            >= 3
    }
    fn ss_invites_vanity_load(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.server_settings.as_ref() else { return };
        let (guild, instance) = (s.guild_id.clone(), s.instance);
        if !self.ss_invites_has_tier(&guild) {
            return;
        }
        let target = guild.clone();
        self.run_in_background(
            move |api| crate::rest::guilds::get_guild_general_settings(&api, &target),
            move |this, result, cx| {
                let Some(i) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.invites.as_mut())
                else {
                    return;
                };
                i.vanity_loaded = true;
                match result {
                    Ok(settings) => {
                        i.vanity_base = settings.vanity_url_code.as_str().unwrap_or_default().to_owned();
                        let base = i.vanity_base.clone();
                        i.vanity.update(cx, |input, cx| input.set_text(&base, cx));
                    }
                    Err(error) => i.vanity_error = Some(error.message),
                }
                cx.notify();
            },
            cx,
        );
    }
    fn ss_invites_vanity_save(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.server_settings.as_ref() else { return };
        let (guild, instance) = (s.guild_id.clone(), s.instance);
        if !self.ss_invites_has_tier(&guild) || !self.resolved_guild_access(&guild).has(1) {
            return;
        }
        let Some(i) = self
            .server_settings
            .as_mut()
            .and_then(|s| s.invites.as_mut())
            .filter(|i| !i.vanity_busy && i.vanity_loaded)
        else {
            return;
        };
        let code = i.vanity.read(cx).text().trim().to_lowercase();
        if code == i.vanity_base || !code.is_empty() && code.chars().count() < 3 {
            return;
        }
        i.vanity_busy = true;
        i.vanity_error = None;
        let target = guild.clone();
        let submitted = code.clone();
        self.run_in_background(
            move |api| {
                crate::rest::guilds::update_general_settings_json(
                    &api,
                    &target,
                    &std::collections::HashMap::from([(
                        "vanity_url_code".into(),
                        // The guild endpoint interprets an empty string as a clear.
                        json!(submitted),
                    )]),
                )
            },
            move |this, result, cx| {
                let Some(i) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.invites.as_mut())
                else {
                    return;
                };
                i.vanity_busy = false;
                match result {
                    Ok(_) => {
                        i.vanity_base = code.clone();
                        i.vanity.update(cx, |input, cx| input.set_text(&code, cx));
                    }
                    Err(error) => {
                        i.vanity_error = Some(error.message.clone());
                    }
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }
    pub(crate) fn ss_invite_event(&mut self, kind: &str, data: &Value, cx: &mut Context<Self>) -> bool {
        if !matches!(
            kind,
            "invite_created" | "invite_updated" | "invite_deleted" | "invite_used"
        ) {
            return false;
        }
        let Some(guild) = crate::wire::id(&data["guild_id"]) else {
            return false;
        };
        let Some(i) = self
            .server_settings
            .as_mut()
            .filter(|s| s.guild_id == guild)
            .and_then(|s| s.invites.as_mut())
        else {
            return false;
        };
        let id = crate::wire::id(&data["invite_id"]);
        let code = data["invite_code"].as_str();
        let rows = i.invites.get_or_insert_with(Vec::new);
        match kind {
            "invite_created" | "invite_updated" => {
                if let Ok(inv) = serde_json::from_value::<Invite>(data.get("invite").unwrap_or(data).clone()) {
                    let inv = normalize(inv);
                    if let Some(row) = rows.iter_mut().find(|r| r.id == inv.id) {
                        *row = inv;
                    } else {
                        rows.insert(0, inv);
                    }
                }
            }
            "invite_deleted" => {
                rows.retain(|r| Some(&r.id) != id.as_ref());
                if i.edit.as_ref().is_some_and(|r| Some(&r.id) == id.as_ref()) {
                    i.edit = None;
                }
                if i.confirm_delete.as_ref() == id.as_ref() {
                    i.confirm_delete = None;
                }
            }
            "invite_used" => {
                for inv in rows
                    .iter_mut()
                    .filter(|r| Some(&r.id) == id.as_ref() || code == Some(r.code.as_str()))
                {
                    let count = uses(inv) + 1;
                    inv.used_count = count;
                    inv.uses = Some(count);
                }
            }
            _ => {}
        }
        cx.notify();
        true
    }
    fn ss_invite_open(&mut self, invite: Option<Invite>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.server_settings.as_ref() else { return };
        if invite.is_some() && !self.resolved_guild_access(&s.guild_id).has(1 << 5) {
            return;
        }
        let Some(i) = self
            .server_settings
            .as_mut()
            .and_then(|s| s.invites.as_mut())
            .filter(|i| !i.busy)
        else {
            return;
        };
        let max = invite
            .as_ref()
            .and_then(|r| r.max_uses)
            .filter(|n| *n > 0)
            .map(|n| n.to_string())
            .unwrap_or_default();
        i.edit_max.update(cx, |input, cx| input.set_text(&max, cx));
        i.expiry = if invite.is_some() { "keep" } else { "remove" }.into();
        i.create = invite.is_none();
        i.edit = invite;
        i.edit_max.read(cx).focus(window);
        cx.notify();
    }
    fn ss_invite_commit(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.server_settings.as_ref() else { return };
        let (guild, instance) = (s.guild_id.clone(), s.instance);
        let Some(i) = s.invites.as_ref().filter(|i| !i.busy && (i.create || i.edit.is_some())) else {
            return;
        };
        let creating = i.create;
        if !self
            .resolved_guild_access(&guild)
            .has(if creating { 1 } else { 1 << 5 })
        {
            return;
        }
        let text = i.edit_max.read(cx).text().trim();
        let max = if text.is_empty() {
            0
        } else {
            let Ok(max) = text.parse::<i64>() else { return };
            if max < 0 {
                return;
            }
            max
        };
        let existing = i.edit.clone();
        let expiry = expiry_option(&i.expiry);
        let payload = UpdateInvitePayload {
            max_uses: existing
                .as_ref()
                .filter(|e| e.max_uses.unwrap_or(0) != max)
                .map(|_| max),
            expires_at: expiry.clone(),
        };
        if !creating && payload.max_uses.is_none() && payload.expires_at.is_none() {
            self.ss_invites_close_overlay(cx);
            return;
        }
        self.server_settings.as_mut().unwrap().invites.as_mut().unwrap().busy = true;
        let target = guild.clone();
        self.run_in_background(
            move |api| {
                if creating {
                    crate::rest::invites::create_guild_invite(
                        &api,
                        &target,
                        Some(&CreateInvitePayload {
                            invite_code: None,
                            max_uses: (max > 0).then_some(max),
                            expires_at: expiry.flatten(),
                        }),
                    )
                    .map(|r| r.invite)
                } else {
                    crate::rest::invites::update_guild_invite(&api, &target, &existing.unwrap().id, &payload)
                        .map(|r| r.invite)
                }
            },
            move |this, result, cx| {
                let Some(i) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.invites.as_mut())
                else {
                    return;
                };
                i.busy = false;
                match result {
                    Ok(inv) => {
                        let inv = normalize(inv);
                        let rows = i.invites.get_or_insert_with(Vec::new);
                        if let Some(row) = rows.iter_mut().find(|r| r.id == inv.id) {
                            *row = inv;
                        } else {
                            rows.insert(0, inv);
                        }
                        i.create = false;
                        i.edit = None;
                    }
                    Err(_) => {}
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }
    fn ss_invite_delete(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.server_settings.as_ref() else { return };
        let (guild, instance) = (s.guild_id.clone(), s.instance);
        if !self.resolved_guild_access(&guild).has(1 << 5) {
            return;
        }
        let Some(i) = self
            .server_settings
            .as_mut()
            .and_then(|s| s.invites.as_mut())
            .filter(|i| !i.busy)
        else {
            return;
        };
        let Some(id) = i.confirm_delete.clone() else { return };
        i.busy = true;
        let target = guild.clone();
        let request = id.clone();
        self.run_in_background(
            move |api| crate::rest::invites::delete_guild_invite(&api, &target, &request),
            move |this, result, cx| {
                let Some(i) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.invites.as_mut())
                else {
                    return;
                };
                i.busy = false;
                match result {
                    Ok(_) => {
                        if let Some(rows) = i.invites.as_mut() {
                            rows.retain(|r| r.id != id);
                        }
                        i.confirm_delete = None;
                        this.toast(
                            crate::auth::ToastKind::Success,
                            crate::i18n::tr("serverSettings.invites.deleteSuccess"),
                            "",
                            cx,
                        );
                    }
                    Err(_) => {}
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }
    pub(crate) fn ss_invites_close_overlay(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(i) = self.server_settings.as_mut().and_then(|s| s.invites.as_mut()) else {
            return false;
        };
        if i.share.is_some() {
            return self.ss_invite_share_close(cx);
        }
        let Some(i) = self.server_settings.as_mut().and_then(|s| s.invites.as_mut()) else { return false };
        let open = i.create || i.edit.is_some() || i.confirm_delete.is_some();
        if open && !i.busy {
            i.create = false;
            i.edit = None;
            i.confirm_delete = None;
            cx.notify();
        }
        open
    }
    /// Closes the search box and shows every invite again.
    pub(super) fn ss_invites_close_search(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(i) = self.server_settings.as_mut().and_then(|s| s.invites.as_mut()) else { return false };
        let was = i.search_open || !i.search.read(cx).text().is_empty();
        i.search_open = false;
        i.search.update(cx, |input, cx| input.set_text("", cx));
        cx.notify();
        was
    }
    fn ss_vanity_copy(&mut self, code: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(format!("jubbio.net/{code}")));
        let Some(s) = self.server_settings.as_mut() else { return };
        let instance = s.instance;
        if let Some(i) = s.invites.as_mut() {
            i.vanity_copied = true;
        }
        self.toast(crate::auth::ToastKind::Success, crate::i18n::tr("serverSettings.invites.vanityCopied"), "", cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(i) = this.server_settings.as_mut().filter(|s| s.instance == instance).and_then(|s| s.invites.as_mut()) {
                    i.vanity_copied = false;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }
    fn ss_invite_copy(&mut self, code: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(format!("jubbio.net/{code}")));
        let Some(s) = self.server_settings.as_mut() else { return };
        let instance = s.instance;
        let Some(i) = s.invites.as_mut() else { return };
        i.copied = Some(code);
        i.copy_request = crate::navigation::next_request_epoch();
        let request = i.copy_request;
        self.toast(
            crate::auth::ToastKind::Success,
            crate::i18n::tr("serverSettings.invites.copySuccess"),
            "",
            cx,
        );
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(i) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.instance == instance)
                    .and_then(|s| s.invites.as_mut())
                    .filter(|i| i.copy_request == request)
                {
                    i.copied = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }
}
