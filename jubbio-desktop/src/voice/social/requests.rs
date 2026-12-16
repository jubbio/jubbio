use super::*;
use crate::app_api::AppApi;
use reqwest::Method;

fn segment(s: &str) -> bool {
    !s.is_empty() && s.len() <= 96 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

// This is a capability list, not a proxy for arbitrary authenticated routes.
fn allowed(method: &str, path: &str, guild: &str, channel: &str) -> bool {
    let Some(path) = path.strip_prefix("/api/v1/") else {
        return false;
    };
    let parts = path.split('/').collect::<Vec<_>>();
    if !parts.iter().all(|s| segment(s)) {
        return false;
    }
    match (method, parts.as_slice()) {
        ("GET", ["auth", "me", "companion"] | ["auth", "me", "companion", "catalog"]) => true,
        ("GET", ["auth", "users", id, "appearance"]) => id.bytes().all(|c| c.is_ascii_digit()),
        ("PUT", ["auth", "me", "companion", "appearance"]) => true,
        ("POST", ["auth", "me", "companion", "items", _, "buy"]) => true,
        (
            "POST",
            ["auth", "me", "companion", "characters", "bird" | "bean" | "round", "select-starter" | "feed" | "unlock"],
        )
        | ("PATCH", ["auth", "me", "companion", "characters", "bird" | "bean" | "round", "name"]) => true,
        ("GET", ["moderation", "social-slaps"]) => true,
        ("GET", ["guilds", g, "members", id, "permissions"]) => {
            !guild.starts_with("dm-call-") && *g == guild && id.bytes().all(|b| b.is_ascii_digit())
        }
        ("PATCH", ["auth", "me", "settings"]) => true,
        ("GET", ["apps", "voice", g, c, "table"])
        | ("POST", ["apps", "voice", g, c, "tables", "chess-1" | "okey-1" | "okey101-1", "join"])
        | ("GET", ["voice", "rooms", g, c, "slaps"])
        | ("POST", ["voice", "rooms", g, c, "cinema-lights" | "slaps"]) => {
            !guild.starts_with("dm-call-") && *g == guild && *c == channel
        }
        _ => false,
    }
}

// The room can only patch this one preference, never unrelated account settings.
fn valid_social_settings(body: &Value) -> bool {
    body["socialRooms"]["slapsEnabled"]
        .as_bool()
        .is_some_and(|enabled| body == &json!({ "socialRooms": { "slapsEnabled": enabled } }))
}

impl HomeView {
    pub(super) fn social_request(&mut self, session: u64, msg: Value, cx: &mut Context<Self>) {
        let Some(id) = msg["id"].as_u64() else { return };
        let method = msg["method"].as_str().unwrap_or_default();
        let path = msg["path"].as_str().unwrap_or_default();
        let guild = self.voice.guild_id.as_deref().unwrap_or_default();
        let channel = self.voice.channel_id.as_deref().unwrap_or_default();
        let answer = move |status: u16, data: Value| {
            let event = json!({"type":"response","id":id,"status":status,"data":data});
            app_host::eval(session, format!("window.nativeRoom?.([{event}])"));
        };
        let settings_patch = path == "/api/v1/auth/me/settings";
        if settings_patch && !valid_social_settings(&msg["body"]) {
            answer(403, json!({"code":"PERMISSION_DENIED"}));
            return;
        }
        let game_ticket = matches!(
            (method, path),
            ("POST", "/api/v1/apps/rooms/leave" | "/api/v1/apps/rooms/close")
        )
        .then(|| msg["ticket"].as_str())
        .flatten()
        .filter(|t| !t.is_empty() && !guild.starts_with("dm-call-"))
        .map(str::to_owned);
        let Some(data) = self
            .data()
            .filter(|_| game_ticket.is_some() || allowed(method, path, guild, channel))
        else {
            answer(403, json!({"code":"PERMISSION_DENIED"}));
            return;
        };
        let login = data.session.clone();
        let path = path.to_owned();
        let method = Method::from_bytes(method.as_bytes()).unwrap();
        let current = Arc::downgrade(&self.voice.social.as_ref().unwrap().bridge);
        let request = cx.background_executor().spawn(async move {
            if current.upgrade().is_none() {
                return Ok(Value::Null);
            }
            let api = if let Some(ticket) = game_ticket {
                AppApi::with_base(login.base(), ticket)?
            } else {
                AppApi::for_session(login, 0)?
            };
            if method == Method::GET {
                let mut query = vec![];
                if msg["params"]["include_catalog"] == true {
                    query.push(("include_catalog", "true".to_string()));
                    if let Some(version) = msg["params"]["catalog_version"].as_str() {
                        query.push(("catalog_version", version.to_owned()));
                    }
                }
                api.get::<Value>(&path, query)
            } else {
                api.request_json::<Value>(method, &path, &msg["body"])
            }
        });
        cx.spawn(async move |this, cx| {
            let result = request.await;
            let _ = this.update(cx, |this, _| {
                if !this.voice.social.as_ref().is_some_and(|view| view.bridge.id == session) {
                    return;
                }
                match result {
                    Ok(body) if settings_patch => {
                        let enabled = &body["settings"]["socialRooms"]["slapsEnabled"];
                        answer(200, json!({"settings":{"socialRooms":{"slapsEnabled":enabled}}}))
                    }
                    Ok(body) => answer(200, body),
                    Err(err) => answer(
                        err.status.unwrap_or(503),
                        json!({"code":err.code, "message":err.message, "details":err.details}),
                    ),
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scoped_api_only() {
        let ok = |method, path| allowed(method, path, "42", "7");
        assert!(ok("GET", "/api/v1/auth/me/companion"));
        assert!(ok("POST", "/api/v1/auth/me/companion/characters/bean/feed"));
        assert!(ok("POST", "/api/v1/apps/voice/42/7/tables/okey-1/join"));
        assert!(ok("POST", "/api/v1/voice/rooms/42/7/slaps"));
        assert!(!ok("POST", "/api/v1/voice/rooms/42/8/slaps"));
        assert!(ok("GET", "/api/v1/moderation/social-slaps"));
        assert!(ok("GET", "/api/v1/guilds/42/members/123/permissions"));
        assert!(!ok("GET", "/api/v1/guilds/43/members/123/permissions"));
        assert!(!ok("GET", "/api/v1/guilds/42/members/me/permissions"));
        assert!(!ok("POST", "/api/v1/guilds/42/members/123/permissions"));
        assert!(!ok("POST", "/api/v1/moderation/social-slaps"));
        assert!(ok("GET", "/api/v1/voice/rooms/42/7/slaps"));
        assert!(!ok("GET", "/api/v1/voice/rooms/42/8/slaps"));
        assert!(ok("PATCH", "/api/v1/auth/me/settings"));
        assert!(valid_social_settings(&json!({"socialRooms":{"slapsEnabled":false}})));
        assert!(!valid_social_settings(&json!({"socialRooms":{"slapsEnabled":"true"}})));
        assert!(!valid_social_settings(
            &json!({"socialRooms":{"slapsEnabled":true},"voice":{}})
        ));
        assert!(!ok("PATCH", "/api/v1/moderation/admin/rules/social-slaps"));
        assert!(!ok("GET", "/api/v1/auth/me"));
        assert!(!ok("POST", "/api/v1/voice/rooms/42/8/cinema-lights"));
        assert!(!ok("POST", "/api/v1/auth/me/companion/items/%2f../buy"));
        assert!(!ok("POST", "/api/v1/auth/me/companion/items/../buy"));
        assert!(!allowed(
            "POST",
            "/api/v1/voice/rooms/dm-call-7/7/cinema-lights",
            "dm-call-7",
            "7"
        ));
    }
}
