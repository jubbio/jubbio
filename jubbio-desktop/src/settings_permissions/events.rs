//! Live settings updates preserve edits while advancing the server baselines.
use super::*;
use serde_json::Value;

impl HomeView {
    pub(crate) fn settings_channel_event(&mut self, kind: &str, data: &Value, cx: &mut Context<Self>) {
        let Some(guild) = data.get("guild_id").and_then(crate::wire::id) else {
            return;
        };
        if kind == "permission_updated" {
            let entity = data.get("target_id").and_then(crate::wire::id);
            for scope in [Scope::Channel, Scope::Category] {
                let matches = match scope {
                    Scope::Channel => {
                        data["scope"] == "channel"
                            && self
                                .channel_settings
                                .as_ref()
                                .is_some_and(|s| s.guild_id == guild && Some(&s.channel_id) == entity.as_ref())
                    }
                    Scope::Category => {
                        data["scope"] == "category"
                            && self
                                .category_settings
                                .as_ref()
                                .is_some_and(|s| s.guild_id == guild && Some(&s.category_id) == entity.as_ref())
                    }
                };
                if matches && scope.form(self).is_some_and(|f| f.loaded && !f.saving) {
                    self.permission_reload(scope, cx);
                }
            }
            return;
        }
        let changes = data.get("changes").unwrap_or(data);
        if kind == "channel_updated" {
            let id = data
                .get("channel_id")
                .or_else(|| data.get("id"))
                .and_then(crate::wire::id);
            let Some(state) = self
                .channel_settings
                .as_mut()
                .filter(|s| s.guild_id == guild && Some(&s.channel_id) == id.as_ref())
            else {
                return;
            };
            if let Some(value) = changes.get("is_private").and_then(Value::as_bool) {
                visibility(&mut state.perms, value);
            }
            if !state.general.loaded {
                return;
            }
            if let Some(value) = changes.get("name").and_then(Value::as_str) {
                let value = crate::server_settings::decode_entities(value);
                if state.name.read(cx).text() == state.general.base_name {
                    state.name.update(cx, |input, cx| input.set_text(&value, cx));
                }
                state.general.base_name = value.clone();
                state.channel_name = value;
            }
            if let Some(value) = changes.get("topic") {
                let value = crate::server_settings::decode_entities(value.as_str().unwrap_or_default());
                if state.topic.read(cx).text() == state.general.base_topic {
                    state.topic.update(cx, |input, cx| input.set_text(&value, cx));
                }
                state.general.base_topic = value;
            }
            let g = &mut state.general;
            for (field, current, base) in [
                (
                    changes
                        .get("slowmode_seconds")
                        .or_else(|| changes.get("rate_limit_per_user"))
                        .or_else(|| changes.get("slowmode")),
                    &mut g.slowmode,
                    &mut g.base_slowmode,
                ),
                (changes.get("bitrate"), &mut g.bitrate, &mut g.base_bitrate),
                (changes.get("user_limit"), &mut g.user_limit, &mut g.base_user_limit),
            ] {
                if let Some(value) = field.and_then(crate::wire::uint).map(|n| n as i64) {
                    if *current == *base {
                        *current = value;
                    }
                    *base = value;
                }
            }
            if let Some(value) = changes
                .get("is_nsfw")
                .or_else(|| changes.get("nsfw"))
                .and_then(Value::as_bool)
            {
                if g.nsfw == g.base_nsfw {
                    g.nsfw = value;
                }
                g.base_nsfw = value;
            }
            if let Some(value) = changes.get("avatar_url") {
                g.avatar_url = value.as_str().filter(|s| !s.is_empty()).map(str::to_owned);
            }
        } else if kind == "category_updated" {
            let id = data
                .get("category_id")
                .or_else(|| data.get("id"))
                .and_then(crate::wire::id);
            let Some(state) = self
                .category_settings
                .as_mut()
                .filter(|s| s.guild_id == guild && Some(&s.category_id) == id.as_ref())
            else {
                return;
            };
            if let Some(value) = changes.get("is_private").and_then(Value::as_bool) {
                visibility(&mut state.perms, value);
            }
            if let Some(value) = changes.get("name").and_then(Value::as_str) {
                let value = crate::server_settings::decode_entities(value);
                if state.name.read(cx).text() == state.base_name {
                    state.name.update(cx, |input, cx| input.set_text(&value, cx));
                }
                state.base_name = value.clone();
                state.category_name = value;
            }
        }
    }
}

fn visibility(form: &mut PermissionForm, value: bool) {
    if form.is_private == form.base_is_private {
        form.is_private = value;
    }
    form.base_is_private = value;
}
