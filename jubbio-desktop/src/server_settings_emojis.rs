//! EmojiManagement.tsx: PNG/GIF uploads, tier slots, shared edit/delete dialogs and gateway store sync.
use crate::{
    home::HomeView,
    input::{Edited, Submit, TextInput},
    rest::{
        types::emoji::{GuildEmoji, GuildEmojiUpdatePayload},
        Upload,
    },
    theme::{alpha, Theme},
    ui::{icon, Button, ButtonVariant, ConfirmDialog, Dialog},
};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, SharedString, Window};
use std::sync::Arc;
mod upload;
mod view;

pub struct EmojisState {
    pub emojis: Option<Vec<GuildEmoji>>,
    pub confirm_delete: Option<String>,
    pub rename: Option<(String, Entity<TextInput>)>,
    upload: Option<(Arc<Upload>, Arc<gpui::Image>, Entity<TextInput>)>,
    busy: bool,
    request: u64,
    error: Option<String>,
    scrolls: [gpui::UniformListScrollHandle; 2],
}
fn valid_name(name: &str) -> bool {
    (2..=32).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
impl HomeView {
    pub(crate) fn ss_emojis_fixture(&mut self, cx: &mut Context<Self>) {
        self.ss_emojis_ensure_loaded(cx);
        let es = self.server_settings.as_mut().unwrap().emojis.as_mut().unwrap();
        es.request = crate::navigation::next_request_epoch();
        es.emojis = Some(Vec::new());
    }
    pub(crate) fn ss_emojis_ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.server_settings.as_ref().is_none_or(|s| s.emojis.is_some()) {
            return;
        }
        self.server_settings.as_mut().unwrap().emojis = Some(EmojisState {
            emojis: None,
            confirm_delete: None,
            rename: None,
            upload: None,
            busy: false,
            request: 0,
            error: None,
            scrolls: Default::default(),
        });
        self.ss_load_emojis(cx);
    }
    fn ss_load_emojis(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_mut() else {
            return;
        };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        let Some(es) = state.emojis.as_mut() else { return };
        es.error = None;
        es.request = crate::navigation::next_request_epoch();
        let request = es.request;
        let target = guild.clone();
        self.run_in_background(
            move |api| crate::rest::emojis::list_guild_emojis(&api, &target),
            move |this, result, cx| {
                let Some(es) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.emojis.as_mut())
                    .filter(|e| e.request == request)
                else {
                    return;
                };
                match result {
                    Ok(rows) => {
                        let store = this.stores.guild_emojis.entry(guild).or_default();
                        store.clear();
                        for row in &rows {
                            if let Ok(value) = serde_json::to_value(row) {
                                store.insert(row.id.clone(), value);
                            }
                        }
                        es.emojis = Some(rows);
                    }
                    Err(error) => es.error = Some(error.message),
                }
                cx.notify();
            },
            cx,
        );
    }
    fn ss_emoji_slots(&self) -> usize {
        let tier = self
            .server_settings
            .as_ref()
            .and_then(|s| self.stores.guild_fuel.get(&s.guild_id))
            .and_then(|f| crate::wire::uint(&f["boost_tier"]))
            .unwrap_or(0);
        match tier {
            1 => 100,
            2 => 150,
            3 => 250,
            _ => 50,
        }
    }
    pub(crate) fn ss_emoji_event(&mut self, kind: &str, data: &serde_json::Value, cx: &mut Context<Self>) -> bool {
        if !matches!(kind, "guild_emoji_create" | "guild_emoji_update" | "guild_emoji_delete") {
            return false;
        }
        let Some(guild) = crate::wire::id(&data["guild_id"]) else {
            return false;
        };
        let patch = data.get("emoji").filter(|v| v.is_object()).unwrap_or(data);
        let Some(id) = crate::wire::id(&data["emoji_id"]).or_else(|| crate::wire::id(&patch["id"])) else {
            return false;
        };
        let Some(es) = self
            .server_settings
            .as_mut()
            .filter(|s| s.guild_id == guild)
            .and_then(|s| s.emojis.as_mut())
        else {
            return false;
        };
        es.request = crate::navigation::next_request_epoch();
        let rows = es.emojis.get_or_insert_with(Vec::new);
        if kind.ends_with("delete") {
            rows.retain(|e| e.id != id);
            if es.rename.as_ref().is_some_and(|(rid, _)| rid == &id) {
                es.rename = None;
            }
            if es.confirm_delete.as_ref() == Some(&id) {
                es.confirm_delete = None;
            }
        } else {
            let mut value = rows
                .iter()
                .find(|e| e.id == id)
                .and_then(|e| serde_json::to_value(e).ok())
                .unwrap_or(serde_json::json!({"id":id}));
            crate::wire::merge(&mut value, patch);
            if let Ok(emoji) = serde_json::from_value::<GuildEmoji>(value) {
                if let Some(row) = rows.iter_mut().find(|e| e.id == id) {
                    *row = emoji;
                } else {
                    rows.push(emoji);
                }
            }
        }
        cx.notify();
        true
    }
    fn ss_emoji_name_input(&self, name: &str, cx: &mut Context<Self>) -> Entity<TextInput> {
        let value = name.to_owned();
        let input = cx.new(|cx| {
            let mut i = TextInput::new("emoji_name", false, cx)
                .with_max_len(32)
                .with_max_bytes(32)
                .with_char_filter(|c| c.is_ascii_alphanumeric() || c == '_')
                .with_text_size(14.0);
            i.set_text(&value, cx);
            i
        });
        cx.subscribe(&input, |_, _, _: &Edited, cx| cx.notify()).detach();
        cx.subscribe(&input, |this, _, _: &Submit, cx| this.ss_emoji_commit(cx))
            .detach();
        input
    }
    fn ss_emoji_open_edit(&mut self, id: String, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.ss_emoji_name_input(&name, cx);
        input.read(cx).focus(window);
        if let Some(es) = self
            .server_settings
            .as_mut()
            .and_then(|s| s.emojis.as_mut())
            .filter(|e| !e.busy)
        {
            es.rename = Some((id, input));
            cx.notify();
        }
    }
    pub(crate) fn ss_emoji_close(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(es) = self.server_settings.as_mut().and_then(|s| s.emojis.as_mut()) else {
            return false;
        };
        let open = es.upload.is_some() || es.rename.is_some() || es.confirm_delete.is_some();
        if open && !es.busy {
            es.upload = None;
            es.rename = None;
            es.confirm_delete = None;
            cx.notify();
        }
        open
    }
    fn ss_emoji_commit(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        if !self.resolved_guild_access(&guild).has(1 << 42) {
            return;
        }
        let Some(es) = state.emojis.as_ref().filter(|e| !e.busy) else {
            return;
        };
        let (id, input, file) = if let Some((file, _, input)) = &es.upload {
            (None, input.clone(), Some(file.clone()))
        } else if let Some((id, input)) = &es.rename {
            (Some(id.clone()), input.clone(), None)
        } else {
            return;
        };
        let name = input.read(cx).text().to_owned();
        if !valid_name(&name) {
            self.toast(
                crate::auth::ToastKind::Error,
                crate::i18n::tr("serverSettings.emojis.invalidName"),
                "",
                cx,
            );
            return;
        }
        if id.as_ref().is_some_and(|id| {
            es.emojis
                .as_ref()
                .into_iter()
                .flatten()
                .any(|e| &e.id == id && e.name == name)
        }) {
            self.ss_emoji_close(cx);
            return;
        }
        self.server_settings.as_mut().unwrap().emojis.as_mut().unwrap().busy = true;
        let target = guild.clone();
        self.run_in_background(
            move |api| match file {
                Some(file) => crate::rest::emojis::create_guild_emoji(&api, &target, &name, &file),
                None => crate::rest::emojis::update_guild_emoji(
                    &api,
                    &target,
                    id.as_deref().unwrap(),
                    &GuildEmojiUpdatePayload { name },
                ),
            },
            move |this, result, cx| {
                let Some(es) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.emojis.as_mut())
                else {
                    return;
                };
                es.busy = false;
                match result {
                    Ok(emoji) => {
                        if let Ok(value) = serde_json::to_value(&emoji) {
                            this.stores
                                .guild_emojis
                                .entry(guild)
                                .or_default()
                                .insert(emoji.id.clone(), value);
                        }
                        let rows = es.emojis.get_or_insert_with(Vec::new);
                        if let Some(e) = rows.iter_mut().find(|e| e.id == emoji.id) {
                            *e = emoji;
                        } else {
                            rows.push(emoji);
                        }
                        es.upload = None;
                        es.rename = None;
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, &error.message, "", cx),
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }
    fn ss_emoji_delete(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        if !self.resolved_guild_access(&guild).has(1 << 42) {
            return;
        }
        let Some(es) = self
            .server_settings
            .as_mut()
            .and_then(|s| s.emojis.as_mut())
            .filter(|e| !e.busy)
        else {
            return;
        };
        let Some(id) = es.confirm_delete.clone() else { return };
        es.busy = true;
        let target = guild.clone();
        let eid = id.clone();
        self.run_in_background(
            move |api| crate::rest::emojis::delete_guild_emoji(&api, &target, &eid),
            move |this, result, cx| {
                let Some(es) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.emojis.as_mut())
                else {
                    return;
                };
                es.busy = false;
                match result {
                    Ok(()) => {
                        if let Some(rows) = es.emojis.as_mut() {
                            rows.retain(|e| e.id != id);
                        }
                        if let Some(rows) = this.stores.guild_emojis.get_mut(&guild) {
                            rows.remove(&id);
                        }
                        es.confirm_delete = None;
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, &error.message, "", cx),
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }
}
