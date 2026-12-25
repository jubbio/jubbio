//! Endpoint functions. Each one names the route it calls, mirroring the web app's `src/api/*.ts`.
//! Paths are relative to the gateway. All calls send the Bearer token.

use reqwest::Method;
use serde_json::Value;

use super::{
    ApiError, AppApi, AppInstallation, Channel, ChannelCategory, CreateChannelBody, CurrentUser, DMChannel,
    EditMessageBody, Envelope, Friend, FriendRequest, FriendRequestBody, FriendRequestResponse, FriendSuggestions,
    GuildNotificationSettings, GuildSummary, MarkMentionsBody, MentionCount, MentionsQuery, MentionsResponse, Message,
    MessageQuery, MessagesPage, Paged, PendingCount, RemoveFriendResponse, RespondFriendRequestBody, SendDmBody,
    SendMessageBody, UnreadsResponse,
};

fn page_params(page: u32, per_page: u32) -> Vec<(&'static str, String)> {
    vec![("page", page.to_string()), ("per_page", per_page.to_string())]
}

fn message_query_params(q: &MessageQuery) -> Vec<(&'static str, String)> {
    let mut v: Vec<(&'static str, String)> = Vec::new();
    if let Some(l) = q.limit {
        v.push(("limit", l.to_string()));
    }
    if let Some(b) = &q.before {
        v.push(("before", b.clone()));
    }
    if let Some(a) = &q.after {
        v.push(("after", a.clone()));
    }
    if let Some(a) = &q.around {
        v.push(("around", a.clone()));
    }
    v
}

#[cfg(test)]
mod dashboard_tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::Duration;

    #[test]
    fn dashboard_reads_profile_and_saves_only_the_changed_fields() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for index in 0..2 {
                let (mut socket, _) = listener.accept().unwrap();
                socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut bytes = Vec::new();
                let header_end = loop {
                    let mut buffer = [0u8; 1024];
                    let len = socket.read(&mut buffer).unwrap();
                    assert!(len > 0);
                    bytes.extend_from_slice(&buffer[..len]);
                    if let Some(end) = bytes.windows(4).position(|v| v == b"\r\n\r\n") {
                        break end + 4;
                    }
                };
                let headers = String::from_utf8_lossy(&bytes[..header_end]).to_lowercase();
                assert!(headers.contains("authorization: bearer test-session"));
                assert!(headers.contains("x-client-type: desktop-app"));
                let size: usize = headers
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length: "))
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                while bytes.len() < header_end + size {
                    let mut buffer = [0u8; 1024];
                    let len = socket.read(&mut buffer).unwrap();
                    assert!(len > 0);
                    bytes.extend_from_slice(&buffer[..len]);
                }
                let body = if index == 0 {
                    assert!(headers.starts_with("get /api/v1/auth/me "));
                    r#"{"id":7,"username":"test","settings":{"mobile":{"home":{"dashboard":{"notes":"previous","widgets":[{"id":"clock"}]}}}}}"#
                } else {
                    assert!(headers.starts_with("patch /api/v1/auth/me/settings "));
                    let json: Value = serde_json::from_slice(&bytes[header_end..header_end + size]).unwrap();
                    assert_eq!(
                        json,
                        serde_json::json!({ "mobile": { "home": { "dashboard": { "notes": "new note" } } } })
                    );
                    r#"{"settings":{}}"#
                };
                write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
            }
        });
        let api = AppApi::with_base(base, "test-session").unwrap();
        let profile = api.current_user().unwrap();
        assert_eq!(crate::home_data::dashboard(&profile.settings).1, "previous");
        api.save_dashboard(&serde_json::json!({ "notes": "new note" })).unwrap();
        server.join().unwrap();
    }
}

impl AppApi {
    /// Same partial settings format as `settingsAPI.updateHomeSettings`.
    pub fn save_dashboard(&self, patch: &Value) -> Result<(), ApiError> {
        self.run_unit(
            self.request(Method::PATCH, "/api/v1/auth/me/settings")
                .json(&serde_json::json!({ "mobile": { "home": { "dashboard": patch } } })),
        )
    }

    pub fn scheduled_messages(&self) -> Result<super::ScheduledMessages, ApiError> {
        self.get("/api/v1/scheduled-messages", vec![])
    }

    // ---- Current user ----

    /// `GET /api/v1/auth/me`
    pub fn current_user(&self) -> Result<CurrentUser, ApiError> {
        self.get("/api/v1/auth/me", vec![])
    }

    pub fn latest_desktop_changelog(&self) -> Result<Option<Value>, ApiError> {
        let mut response: Value = self
            .execute_react(
                "changelog.fetchLatestChangelog",
                super::react::Request {
                    values: &[("platform", Some(Value::String("desktop".into())))],
                    ..Default::default()
                },
            )?
            .json()?;
        Ok(response
            .as_object_mut()
            .and_then(|row| row.remove("entry"))
            .filter(|entry| entry.is_object()))
    }

    pub fn user_fuel(&self) -> Result<Value, ApiError> {
        self.execute_react("fuel.getUserFuel", Default::default())?.json()
    }

    pub fn guild_onboarding(&self, guild: &str) -> Result<Value, ApiError> {
        self.execute_react(
            "onboarding.getOnboarding",
            super::react::Request {
                bindings: &[("id", guild)],
                ..Default::default()
            },
        )?
        .json()
    }

    /// `GET /api/v1/auth/me/pending-count`
    pub fn pending_friend_request_count(&self) -> Result<PendingCount, ApiError> {
        self.get("/api/v1/auth/me/pending-count", vec![])
    }

    // ---- Guilds ----

    /// `GET /api/v1/guilds`. Accepts a bare array or `{ guilds: [...] }` / `{ data: [...] }`,
    /// and drops entries without an id or name (as `listGuildsStandardized` does).
    pub fn list_guilds(&self) -> Result<Vec<GuildSummary>, ApiError> {
        let raw: Value = self.get("/api/v1/guilds", vec![])?;
        let items: Vec<Value> = match raw {
            Value::Array(a) => a,
            Value::Object(mut o) => match o.remove("guilds").or_else(|| o.remove("data")) {
                Some(Value::Array(a)) => a,
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        let mut guilds: Vec<GuildSummary> = serde_json::from_value(Value::Array(items))
            .map_err(|e| ApiError::local(crate::i18n::format("auth.unexpectedError", &[("e", &(e).to_string())])))?;
        guilds.retain(|g| !g.id.is_empty() && !g.name.is_empty());
        Ok(guilds)
    }

    /// `GET /api/v1/guilds/{guild_id}`
    pub fn get_guild(&self, guild_id: &str) -> Result<GuildSummary, ApiError> {
        self.get(&format!("/api/v1/guilds/{guild_id}"), vec![])
    }

    /// `GET /api/v1/guilds/{guild_id}/channels` (channels grouped by category).
    /// `GET /api/v1/guilds/{g}/members/channel/{c}`: the sidebar list, grouped by presence and role
    /// (web `getGuildMembers` with a channel). Kept raw: the groups differ for online and offline.
    pub fn channel_members(&self, guild_id: &str, channel_id: &str, cursor: Option<&str>) -> Result<Value, ApiError> {
        self.get(
            &format!("/api/v1/guilds/{guild_id}/members/channel/{channel_id}"),
            cursor.map(|cursor| vec![("cursor", cursor.to_owned())]).unwrap_or_default(),
        )
    }

    pub fn list_channels(&self, guild_id: &str) -> Result<Vec<ChannelCategory>, ApiError> {
        self.get(&format!("/api/v1/guilds/{guild_id}/channels"), vec![])
    }

    /// Resolves readable topic identities, including already-read topics.
    pub(crate) fn forum_topic_page(
        &self,
        guild: &str,
        channel: &str,
        before: Option<&str>,
    ) -> Result<crate::rest::forum::GetForumReadStatesLegacyResponse, ApiError> {
        self.get(
            &format!("/api/v1/channels/{guild}/{channel}/forum/read-states"),
            before.into_iter().map(|cursor| ("before", cursor.to_owned())).collect(),
        )
    }

    // ---- Guild channel messages ----

    /// `GET /api/v1/guilds/{guild_id}/channels/{channel_id}/messages?limit&before&after&around`
    pub fn list_messages(
        &self,
        guild_id: &str,
        channel_id: &str,
        query: &MessageQuery,
    ) -> Result<MessagesPage, ApiError> {
        self.history_page(
            &format!("/api/v1/guilds/{guild_id}/channels/{channel_id}/messages"),
            query,
        )
    }

    fn history_page(&self, path: &str, query: &MessageQuery) -> Result<MessagesPage, ApiError> {
        let text = self.exec(self.request(Method::GET, path).query(&message_query_params(query)))?;
        serde_json::from_str(&text).map_err(|err| {
            // Serde error text can include private message contents. Keep only the category and position.
            crate::diagnostics::record(&format!(
                "history decode category={:?} line={} column={}", err.classify(), err.line(), err.column()
            ));
            let mut error = ApiError::local(crate::i18n::tr("chat.historyLoadFailed"));
            error.code = Some("HISTORY_DECODE".into());
            error
        })
    }

    /// `POST /api/v1/guilds/{guild_id}/channels/{channel_id}/messages` (JSON body, no attachments).
    pub fn send_message(&self, guild_id: &str, channel_id: &str, body: &SendMessageBody) -> Result<Message, ApiError> {
        let path = format!("/api/v1/guilds/{guild_id}/channels/{channel_id}/messages");
        self.run(self.request(Method::POST, &path).json(body))
    }

    /// `PATCH /api/v1/guilds/{guild_id}/channels/{channel_id}/messages/{message_id}`
    pub fn edit_message(
        &self,
        guild_id: &str,
        channel_id: &str,
        message_id: &str,
        body: &EditMessageBody,
    ) -> Result<Message, ApiError> {
        let path = format!("/api/v1/guilds/{guild_id}/channels/{channel_id}/messages/{message_id}");
        self.run(self.request(Method::PATCH, &path).json(body))
    }

    /// `DELETE /api/v1/guilds/{guild_id}/channels/{channel_id}/messages/{message_id}`
    pub fn delete_message(&self, guild_id: &str, channel_id: &str, message_id: &str) -> Result<(), ApiError> {
        let path = format!("/api/v1/guilds/{guild_id}/channels/{channel_id}/messages/{message_id}");
        self.run_unit(self.request(Method::DELETE, &path))
    }

    /// The response names only rows actually deleted in this channel.
    pub(crate) fn delete_message_batch(&self, guild: Option<&str>, channel: &str, ids: &[String], clear: bool) -> Result<Vec<String>, ApiError> {
        #[derive(serde::Deserialize)]
        struct Deleted {
            deleted_ids: Vec<String>,
        }
        let path = match guild {
            Some(guild) => format!("/api/v1/guilds/{guild}/channels/{channel}/messages/bulk-delete"),
            None => format!("/api/v1/dm/{channel}/messages/bulk-delete"),
        };
        let mut payload = serde_json::json!({ "messages": ids });
        if clear { payload["clear_count"] = serde_json::json!(ids.len()); }
        let response: Deleted = self.run(self.request(Method::POST, &path).json(&payload))?;
        Ok(response.deleted_ids)
    }

    /// `GET /api/v1/guilds/{guild_id}/channels/{channel_id}/messages/pinned` (web `getPinnedMessages`).
    /// The route returns a bare array of message items, newest pin first.
    pub fn list_dm_pinned_messages(&self, channel_id: &str) -> Result<Vec<Message>, ApiError> {
        self.get(&format!("/api/v1/dm/{channel_id}/messages/pinned"), vec![])
    }

    pub fn list_pinned_messages(&self, guild_id: &str, channel_id: &str) -> Result<Vec<Message>, ApiError> {
        self.get(
            &format!("/api/v1/guilds/{guild_id}/channels/{channel_id}/messages/pinned"),
            vec![],
        )
    }

    /// `DELETE /api/v1/guilds/{guild_id}/channels/{channel_id}/messages/{message_id}/pin`
    /// (web `unpinChannelMessage`). The response message item is discarded; callers refresh the list.
    pub fn unpin_message(&self, guild_id: &str, channel_id: &str, message_id: &str) -> Result<(), ApiError> {
        let path = format!("/api/v1/guilds/{guild_id}/channels/{channel_id}/messages/{message_id}/pin");
        self.run_unit(self.request(Method::DELETE, &path))
    }

    /// `PUT /api/v1/guilds/{guild_id}/channels/{channel_id}/messages/{message_id}/pin`
    /// (web `pinChannelMessage`). The response message item is discarded; callers refresh the list.
    pub fn pin_message(&self, guild_id: &str, channel_id: &str, message_id: &str) -> Result<(), ApiError> {
        let path = format!("/api/v1/guilds/{guild_id}/channels/{channel_id}/messages/{message_id}/pin");
        self.run_unit(self.request(Method::PUT, &path))
    }

    // ---- DM channels and DM messages ----

    /// `GET /api/v1/users/@me/channels`
    pub fn list_dm_channels(&self) -> Result<Vec<DMChannel>, ApiError> {
        self.get("/api/v1/users/@me/channels", vec![])
    }

    /// `PATCH /api/v1/auth/me/presence-status` (1 online, 2 dnd, 3 idle, 4 invisible).
    pub fn update_presence_status(&self, status: i64) -> Result<(), ApiError> {
        let body = serde_json::json!({ "presence_status": status });
        self.run_unit(
            self.request(Method::PATCH, "/api/v1/auth/me/presence-status")
                .json(&body),
        )
    }

    /// `POST /api/v1/users/@me/channels` as the web's multipart form (recipients[], is_group, name).
    /// The group avatar file is not sent: the native client has no file picker yet.
    pub fn create_group_dm(&self, recipients: &[String], name: Option<&str>) -> Result<DMChannel, ApiError> {
        const BOUNDARY: &str = "----JubbioGroupDM7MA4YWxkTrZu0gW";
        let mut body = String::new();
        let mut field = |key: &str, value: &str| {
            body.push_str(&format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{key}\"\r\n\r\n{value}\r\n"
            ));
        };
        for id in recipients {
            field("recipients[]", id);
        }
        field("is_group", "true");
        if let Some(name) = name.map(str::trim).filter(|name| !name.is_empty()) {
            field("name", name);
        }
        body.push_str(&format!("--{BOUNDARY}--\r\n"));
        let request = self
            .request(Method::POST, "/api/v1/users/@me/channels")
            .header(
                reqwest::header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(body);
        self.run(request)
    }

    // ---- Server folders ----

    /// `POST /api/v1/users/@me/guild-folders`
    pub fn create_guild_folder(&self, name: &str, color: i64) -> Result<Value, ApiError> {
        let body = serde_json::json!({ "name": name, "color": color });
        self.run(
            self.request(Method::POST, "/api/v1/users/@me/guild-folders")
                .json(&body),
        )
    }

    /// `PATCH /api/v1/users/@me/guild-folders/{folder_id}`
    pub fn update_guild_folder(&self, folder_id: &str, name: &str, color: i64) -> Result<Value, ApiError> {
        let body = serde_json::json!({ "name": name, "color": color });
        self.run(
            self.request(Method::PATCH, &format!("/api/v1/users/@me/guild-folders/{folder_id}"))
                .json(&body),
        )
    }

    /// `PATCH /api/v1/users/@me/guild-list/{id}/position`; `folder` is only sent for servers
    /// (`Some(None)` leaves the folder).
    pub fn move_guild_list_item(
        &self,
        id: &str,
        prev: Option<&str>,
        next: Option<&str>,
        folder: Option<Option<&str>>,
    ) -> Result<crate::rest::guilds::UpdateItemPositionResponse, ApiError> {
        let mut body = serde_json::json!({ "prev_item_id": prev, "next_item_id": next });
        if let Some(folder) = folder {
            body["folder_id"] = serde_json::json!(folder);
        }
        self.run(
            self.request(Method::PATCH, &format!("/api/v1/users/@me/guild-list/{id}/position"))
                .json(&body),
        )
    }

    /// `DELETE /api/v1/users/@me/guild-folders/{folder_id}`
    pub fn delete_guild_folder(&self, folder_id: &str) -> Result<(), ApiError> {
        self.run_unit(self.request(Method::DELETE, &format!("/api/v1/users/@me/guild-folders/{folder_id}")))
    }

    // ---- Creators (feed) ----

    /// `GET /api/v1/creators/home`; servers without it answer 404/405 and the two lists are fetched
    /// separately, shaped like the sections of the home response.
    pub fn creators_home(&self) -> Result<Value, ApiError> {
        match self.get::<Value>("/api/v1/creators/home", vec![]) {
            Ok(value) => Ok(value),
            Err(error) if matches!(error.status, Some(404 | 405)) => {
                let section = |result: Result<Value, ApiError>| match result {
                    Ok(value) => serde_json::json!({ "status": 200, "data": { "creators": value["creators"] } }),
                    Err(_) => serde_json::json!({ "status": 503, "data": null }),
                };
                let live = section(self.get("/api/v1/creators/live", vec![]));
                let featured = section(self.get("/api/v1/creators/featured", vec![]));
                Ok(serde_json::json!({ "sections": { "live": live, "featured": featured } }))
            }
            Err(error) => Err(error),
        }
    }

    /// `GET /api/v1/creators/live` (`getLiveCreators`)
    pub fn creators_live(&self) -> Result<Vec<Value>, ApiError> {
        let value: Value = self.get("/api/v1/creators/live", vec![])?;
        Ok(value["creators"].as_array().cloned().unwrap_or_default())
    }

    // ---- Tasks and referrals ----

    /// `GET /api/v1/auth/referrals`
    pub fn referral_summary(&self) -> Result<Value, ApiError> {
        self.get("/api/v1/auth/referrals", vec![])
    }

    /// `POST /api/v1/auth/tasks/claim`
    pub fn claim_task(&self, task: &str, day: &str) -> Result<Value, ApiError> {
        let body = serde_json::json!({ "taskId": task, "day": day });
        self.run(self.request(Method::POST, "/api/v1/auth/tasks/claim").json(&body))
    }

    /// `POST /api/v1/auth/referrals/redeem`
    pub fn redeem_package(&self, package: &str, key: &str, cost: i64) -> Result<Value, ApiError> {
        let body = serde_json::json!({ "packageId": package, "idempotencyKey": key, "expectedCost": cost });
        self.run(self.request(Method::POST, "/api/v1/auth/referrals/redeem").json(&body))
    }

    /// `GET /api/v1/auth/me/companion/catalog` (`res.data.catalog`)
    pub fn companion_catalog(&self) -> Result<Value, ApiError> {
        let value: Value = self.get("/api/v1/auth/me/companion/catalog", vec![])?;
        Ok(value["catalog"].clone())
    }

    // ---- Discovery ----

    /// `GET /api/v1/discovery/categories`
    pub fn discovery_categories(&self) -> Result<Vec<Value>, ApiError> {
        let value: Value = self.get("/api/v1/discovery/categories", vec![])?;
        Ok(value.as_array().cloned().unwrap_or_default())
    }

    /// `GET /api/v1/discovery` (home feed, or one category)
    pub fn discovery_guilds(&self, category: Option<&str>, cursor: Option<&str>) -> Result<Value, ApiError> {
        let mut params = Vec::new();
        if let Some(category) = category {
            params.push(("category_id", category.to_owned()));
        }
        if let Some(cursor) = cursor {
            params.push(("cursor", cursor.to_owned()));
        }
        self.get("/api/v1/discovery", params)
    }

    /// `GET /api/v1/discovery/search`
    pub fn discovery_search(&self, query: &str, cursor: Option<&str>) -> Result<Value, ApiError> {
        let mut params = vec![("q", query.to_owned())];
        if let Some(cursor) = cursor {
            params.push(("cursor", cursor.to_owned()));
        }
        self.get("/api/v1/discovery/search", params)
    }

    /// `GET /api/v1/discovery/featured`
    pub fn discovery_featured(&self) -> Result<Value, ApiError> {
        self.get("/api/v1/discovery/featured", vec![])
    }

    /// `POST /api/v1/guilds/{guild_id}/join`
    pub fn join_guild(&self, guild_id: &str) -> Result<Value, ApiError> {
        self.run(self.request(Method::POST, &format!("/api/v1/guilds/{guild_id}/join")))
    }

    // ---- Create and join a server ----

    /// `POST /api/v1/guilds`
    pub fn create_guild(&self, body: &Value) -> Result<Value, ApiError> {
        self.run(self.request(Method::POST, "/api/v1/guilds").json(body))
    }

    /// `GET /api/v1/templates/{code}` (`res.data.template || res.data`)
    pub fn template_by_code(&self, code: &str) -> Result<Value, ApiError> {
        let value: Value = self.get(&format!("/api/v1/templates/{code}"), vec![])?;
        Ok(if value["template"].is_object() {
            value["template"].clone()
        } else {
            value
        })
    }

    /// `GET /api/v1/discord-templates/{code}`
    pub fn discord_template(&self, code: &str) -> Result<Value, ApiError> {
        let value: Value = self.get(&format!("/api/v1/discord-templates/{code}"), vec![])?;
        Ok(value["template"].clone())
    }

    /// `POST /api/v1/templates/{code}/use`
    pub fn use_template(&self, code: &str, name: &str) -> Result<Value, ApiError> {
        let body = serde_json::json!({ "name": name });
        self.run(
            self.request(Method::POST, &format!("/api/v1/templates/{code}/use"))
                .json(&body),
        )
    }

    /// `POST /api/v1/discord-templates/{code}/use`
    pub fn import_discord_template(&self, code: &str, name: &str) -> Result<Value, ApiError> {
        let body = serde_json::json!({ "name": name });
        self.run(
            self.request(Method::POST, &format!("/api/v1/discord-templates/{code}/use"))
                .json(&body),
        )
    }

    /// `GET /api/v1/invites/{code}`. Federated codes (`instance:code`) are not supported.
    pub fn invite_by_code(&self, code: &str) -> Result<Value, ApiError> {
        if code.contains(':') {
            return Err(ApiError {
                status: Some(404),
                code: None,
                message: String::new(),
                retry_after: None,
                details: Value::Null,
            });
        }
        self.get(&format!("/api/v1/invites/{code}"), vec![])
    }

    /// `POST /api/v1/invites/{code}/join`
    pub fn join_by_invite(&self, code: &str) -> Result<Value, ApiError> {
        self.run(self.request(Method::POST, &format!("/api/v1/invites/{code}/join")))
    }

    pub fn application_inbox(&self,before: Option<&str>)->Result<Value,ApiError>{
        let mut params=vec![("include_read","true".to_owned())];if let Some(before)=before{params.push(("before",before.to_owned()));}
        self.get("/api/v1/apps/inbox",params)
    }
    pub fn read_application_inbox(&self,id:&str)->Result<(),ApiError>{
        self.run_unit(self.request(Method::POST,&format!("/api/v1/apps/inbox/{id}/read")))
    }
    pub fn read_application_inbox_all(&self,before:&Value)->Result<(),ApiError>{
        self.run_unit(self.request(Method::POST,"/api/v1/apps/inbox/read-all").json(&serde_json::json!({"before":before})))
    }
    // ---- Inbox ----

    /// `GET /api/v1/users/@me/inbox-state`
    pub fn inbox_state(&self) -> Result<Value, ApiError> {
        self.get("/api/v1/users/@me/inbox-state", vec![])
    }

    /// `PATCH /api/v1/users/@me/inbox-state`
    pub fn patch_inbox_state(&self, action: &str, ids: &[String]) -> Result<Value, ApiError> {
        let body = serde_json::json!({ "action": action, "ids": ids });
        self.run(self.request(Method::PATCH, "/api/v1/users/@me/inbox-state").json(&body))
    }

    /// `POST /api/v1/users/@me/inbox/read-all` (`markInboxAllAsRead`, without the application inbox)
    pub fn inbox_read_all(&self) -> Result<Value, ApiError> {
        let body = serde_json::json!({ "include_apps": false });
        self.run(
            self.request(Method::POST, "/api/v1/users/@me/inbox/read-all")
                .json(&body),
        )
    }

    /// `GET /api/v1/users/@me/community-invites`
    pub fn community_invites(&self, before: Option<&str>) -> Result<Value, ApiError> {
        self.get(
            "/api/v1/users/@me/community-invites",
            before
                .map(|before| vec![("before", before.to_owned())])
                .unwrap_or_default(),
        )
    }

    /// `GET /api/v1/users/@me/invite-messages`
    pub fn invite_messages(&self, before: Option<&str>) -> Result<Value, ApiError> {
        self.get(
            "/api/v1/users/@me/invite-messages",
            before
                .map(|before| vec![("before", before.to_owned())])
                .unwrap_or_default(),
        )
    }

    /// `GET /api/v1/users/@me/bookmarks`
    pub fn bookmarks(&self, before: Option<&str>) -> Result<Value, ApiError> {
        let mut params = vec![("limit", "25".to_owned())];
        if let Some(before) = before {
            params.push(("before", before.to_owned()));
        }
        self.get("/api/v1/users/@me/bookmarks", params)
    }

    /// `DELETE /api/v1/users/@me/bookmarks/{message_id}`
    pub fn remove_bookmark(&self, message_id: &str) -> Result<(), ApiError> {
        self.run_unit(self.request(Method::DELETE, &format!("/api/v1/users/@me/bookmarks/{message_id}")))
    }

    // ---- Server header menu ----

    /// `GET /api/v1/users/@me/guilds/{guild_id}/settings`
    pub fn guild_notification_settings(&self, guild_id: &str) -> Result<GuildNotificationSettings, ApiError> {
        self.get(&format!("/api/v1/users/@me/guilds/{guild_id}/settings"), vec![])
    }

    /// `PATCH /api/v1/users/@me/guilds/{guild_id}/settings`
    pub fn update_guild_notification_settings(
        &self,
        guild_id: &str,
        updates: &Value,
    ) -> Result<GuildNotificationSettings, ApiError> {
        self.run(
            self.request(Method::PATCH, &format!("/api/v1/users/@me/guilds/{guild_id}/settings"))
                .json(updates),
        )
    }

    /// `POST /api/v1/guilds/{guild_id}/ack` (`acknowledgeGuildChannels`)
    pub fn ack_guild_channels(&self, guild_id: &str, channel_ids: &[String]) -> Result<(), ApiError> {
        let body = serde_json::json!({ "channel_ids": channel_ids });
        self.run_unit(
            self.request(Method::POST, &format!("/api/v1/guilds/{guild_id}/ack"))
                .json(&body),
        )
    }

    /// `POST /api/v1/guilds/{guild_id}/leave`
    pub fn leave_guild(&self, guild_id: &str) -> Result<(), ApiError> {
        self.run_unit(self.request(Method::POST, &format!("/api/v1/guilds/{guild_id}/leave")))
    }

    // ---- Channel and category creation ----

    /// `POST /api/v1/guilds/{guild_id}/channels`
    pub fn create_channel(&self, guild_id: &str, body: &CreateChannelBody) -> Result<Channel, ApiError> {
        self.run(
            self.request(Method::POST, &format!("/api/v1/guilds/{guild_id}/channels"))
                .json(body),
        )
    }

    /// `POST /api/v1/guilds/{guild_id}/categories`
    pub fn create_category(&self, guild_id: &str, name: &str) -> Result<(), ApiError> {
        let body = serde_json::json!({ "name": name });
        self.run_unit(
            self.request(Method::POST, &format!("/api/v1/guilds/{guild_id}/categories"))
                .json(&body),
        )
    }

    /// `GET /api/v1/apps/guilds/{guild_id}/installations` (`appsAPI.installations`)
    pub fn app_installations(&self, guild_id: &str) -> Result<Vec<AppInstallation>, ApiError> {
        let envelope: Envelope<Vec<AppInstallation>> =
            self.get(&format!("/api/v1/apps/guilds/{guild_id}/installations"), vec![])?;
        Ok(envelope.data)
    }

    /// `GET /api/v1/users/{user_id}/dm`
    pub fn dm_channel_for_user(&self, user_id: i64) -> Result<DMChannel, ApiError> {
        self.get(&format!("/api/v1/users/{user_id}/dm"), vec![])
    }

    /// `GET /api/v1/dm/{channel_id}/messages?limit&before&after&around`
    pub fn list_dm_messages(&self, channel_id: &str, query: &MessageQuery) -> Result<MessagesPage, ApiError> {
        self.history_page(&format!("/api/v1/dm/{channel_id}/messages"), query)
    }

    /// `POST /api/v1/messages/dm` (creates or reuses the 1:1 DM and sends the message).
    pub fn send_dm(&self, recipient_user_id: i64, content: &str) -> Result<Message, ApiError> {
        let body = SendDmBody {
            recipient_user_id: recipient_user_id.to_string(),
            content: content.to_string(),
        };
        self.run(self.request(Method::POST, "/api/v1/messages/dm").json(&body))
    }

    /// `POST /api/v1/messages/dm/{channel_id}` (JSON body, no attachments). `mentions`, `command`,
    /// `poll` are not used by the web DM path; leave them `None`.
    pub fn send_dm_to_channel(&self, channel_id: &str, body: &SendMessageBody) -> Result<Message, ApiError> {
        self.run(
            self.request(Method::POST, &format!("/api/v1/messages/dm/{channel_id}"))
                .json(body),
        )
    }

    /// `PATCH /api/v1/dm/{channel_id}/messages/{message_id}`
    pub fn edit_dm_message(
        &self,
        channel_id: &str,
        message_id: &str,
        body: &EditMessageBody,
    ) -> Result<Message, ApiError> {
        let path = format!("/api/v1/dm/{channel_id}/messages/{message_id}");
        self.run(self.request(Method::PATCH, &path).json(body))
    }

    /// `DELETE /api/v1/dm/{channel_id}/messages/{message_id}`
    pub fn delete_dm_message(&self, channel_id: &str, message_id: &str) -> Result<(), ApiError> {
        let path = format!("/api/v1/dm/{channel_id}/messages/{message_id}");
        self.run_unit(self.request(Method::DELETE, &path))
    }

    // ---- Friends ----

    /// `GET /api/v1/friends?page&per_page`
    pub fn list_friends(&self, page: u32, per_page: u32) -> Result<Paged<Friend>, ApiError> {
        self.get("/api/v1/friends", page_params(page, per_page))
    }

    /// `GET /api/v1/friends/search?q&page&per_page`
    pub fn search_friends(&self, q: &str, page: u32, per_page: u32) -> Result<Paged<Friend>, ApiError> {
        let mut params = vec![("q", q.to_string())];
        params.extend(page_params(page, per_page));
        self.get("/api/v1/friends/search", params)
    }

    /// `GET /api/v1/friends/requests?page&per_page` (incoming requests; web fetches pages of 50 and loops)
    pub fn list_friend_requests(&self, page: u32, per_page: u32) -> Result<Paged<FriendRequest>, ApiError> {
        self.get("/api/v1/friends/requests", page_params(page, per_page))
    }

    /// `GET /api/v1/friends/requests/sent`
    pub fn list_sent_friend_requests(&self) -> Result<Paged<FriendRequest>, ApiError> {
        self.get("/api/v1/friends/requests/sent", vec![])
    }

    /// `POST /api/v1/friends/requests` with `{ username }`
    pub fn send_friend_request(&self, username: &str) -> Result<FriendRequestResponse, ApiError> {
        let body = FriendRequestBody {
            username: username.to_string(),
        };
        self.run(self.request(Method::POST, "/api/v1/friends/requests").json(&body))
    }

    /// `PUT /api/v1/friends/requests/{request_id}` with `{ status }` ("accepted" or "rejected")
    pub fn respond_friend_request(&self, request_id: &str, status: &str) -> Result<FriendRequestResponse, ApiError> {
        let body = RespondFriendRequestBody {
            status: status.to_string(),
        };
        self.run(
            self.request(Method::PUT, &format!("/api/v1/friends/requests/{request_id}"))
                .json(&body),
        )
    }

    /// `DELETE /api/v1/friends/requests/{request_id}` (cancel a sent or incoming request)
    pub fn cancel_friend_request(&self, request_id: &str) -> Result<FriendRequestResponse, ApiError> {
        self.run(self.request(Method::DELETE, &format!("/api/v1/friends/requests/{request_id}")))
    }

    /// `DELETE /api/v1/friends/{friend_id}`
    pub fn remove_friend(&self, friend_id: i64) -> Result<RemoveFriendResponse, ApiError> {
        self.run(self.request(Method::DELETE, &format!("/api/v1/friends/{friend_id}")))
    }

    /// `GET /api/v1/friends/mutual/{user_id}`
    pub fn mutual_friends(&self, user_id: i64) -> Result<Value, ApiError> {
        self.get(&format!("/api/v1/friends/mutual/{user_id}"), vec![])
    }

    /// `GET /api/v1/users/{user_id}/mutual-guilds?detailed=true`
    pub fn mutual_guilds(&self, user_id: i64) -> Result<Value, ApiError> {
        self.get(
            &format!("/api/v1/users/{user_id}/mutual-guilds"),
            vec![("detailed", "true".to_owned())],
        )
    }

    /// `GET /api/v1/auth/users/{user_id}/badges`
    pub fn user_badges(&self, user_id: i64) -> Result<Value, ApiError> {
        self.get(&format!("/api/v1/auth/users/{user_id}/badges"), vec![])
    }

    /// `GET /api/v1/connections/user/{user_id}`
    pub fn public_connections(&self, user_id: i64) -> Result<Value, ApiError> {
        self.get(&format!("/api/v1/connections/user/{user_id}"), vec![])
    }

    /// `GET /api/v1/friends/{friend_id}/note`
    pub fn friend_note(&self, friend_id: i64) -> Result<Value, ApiError> {
        self.get(&format!("/api/v1/friends/{friend_id}/note"), vec![])
    }

    /// `PATCH /api/v1/friends/{friend_id}/note`
    pub fn save_friend_note(&self, friend_id: i64, note: &str) -> Result<Value, ApiError> {
        let body = serde_json::json!({ "note": note });
        self.run(
            self.request(Method::PATCH, &format!("/api/v1/friends/{friend_id}/note"))
                .json(&body),
        )
    }

    /// `DELETE /api/v1/friends/{friend_id}/note`
    pub fn delete_friend_note(&self, friend_id: i64) -> Result<Value, ApiError> {
        self.run(self.request(Method::DELETE, &format!("/api/v1/friends/{friend_id}/note")))
    }

    /// `POST /api/v1/reports/users/{user_id}`
    pub fn report_user(&self, user_id: i64, body: &Value) -> Result<Value, ApiError> {
        self.run(
            self.request(Method::POST, &format!("/api/v1/reports/users/{user_id}"))
                .json(body),
        )
    }

    /// `GET /api/v1/friends/suggestions`
    pub fn friend_suggestions(&self) -> Result<FriendSuggestions, ApiError> {
        self.get("/api/v1/friends/suggestions", vec![])
    }

    // ---- Notifications (inbox mentions and unreads) ----

    /// `GET /api/v1/users/@me/mentions?limit&before&filter`
    pub fn list_mentions(&self, q: &MentionsQuery) -> Result<MentionsResponse, ApiError> {
        let mut params: Vec<(&'static str, String)> = vec![("limit", q.limit.unwrap_or(25).to_string())];
        if let Some(b) = &q.before {
            params.push(("before", b.clone()));
        }
        if let Some(f) = &q.filter {
            params.push(("filter", f.clone()));
        }
        self.get("/api/v1/users/@me/mentions", params)
    }

    /// `GET /api/v1/users/@me/mentions/count`
    pub fn unread_mention_count(&self) -> Result<i64, ApiError> {
        let c: MentionCount = self.get("/api/v1/users/@me/mentions/count", vec![])?;
        Ok(c.count)
    }

    /// `POST /api/v1/users/@me/mentions/read` with `{ mention_ids }`
    pub fn mark_mentions_read(&self, mention_ids: &[String]) -> Result<(), ApiError> {
        let body = MarkMentionsBody {
            mention_ids: mention_ids.to_vec(),
        };
        self.run_unit(
            self.request(Method::POST, "/api/v1/users/@me/mentions/read")
                .json(&body),
        )
    }

    /// `POST /api/v1/users/@me/mentions/read-all`
    pub fn mark_all_mentions_read(&self) -> Result<(), ApiError> {
        self.run_unit(self.request(Method::POST, "/api/v1/users/@me/mentions/read-all"))
    }

    /// `GET /api/v1/users/@me/unreads?channel_ids=a,b,...` (at most 50 ids, as the web app sends)
    pub fn list_unreads(&self, channel_ids: &[String]) -> Result<UnreadsResponse, ApiError> {
        if channel_ids.is_empty() {
            return Ok(UnreadsResponse::default());
        }
        let joined = channel_ids.iter().take(50).cloned().collect::<Vec<String>>().join(",");
        self.get("/api/v1/users/@me/unreads", vec![("channel_ids", joined)])
    }
}
