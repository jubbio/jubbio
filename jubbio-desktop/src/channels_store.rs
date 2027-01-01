//! A server's channel list, socket first (Slint client `home_navigation::show_guild_channels`).
//! READY carries every guild's channels and categories; they are kept as they arrived
//! (`HomeView::guild_rows`) and the list is built from there. REST only confirms it, and only when
//! the web would fetch too (`guild_channels::GuildChannels::plan`): the guild has no data, its data
//! is marked stale, or it is older than five minutes.
use crate::app_api::{AppApi, ChannelCategory};
use crate::guild_channels::{access_hint, Fetch as Plan, Trigger, REFRESH_DELAY};
use crate::home::{Fetch, HomeView};
use crate::wire::{id, merge};
use gpui::{AppContext as _, Context};
use serde_json::{json, Value};
use std::time::Instant;

impl HomeView {
    /// The READY rows of the guilds, replaced by every full snapshot.
    pub(crate) fn store_guild_rows(&mut self, core: &Value) {
        if core["guilds"].is_array() {
            crate::gw_stores::replace(&mut self.guild_rows, &core["guilds"], "id");
            // READY is authoritative for the themes of the servers
            for details in self.stores.guild_details.values_mut() {
                if let Some(map) = details.as_object_mut() {
                    map.remove("theme_config");
                }
            }
            self.channel_sync.snapshot_received(Instant::now());
            self.seed_guild_permissions();
        }
    }

    /// The channels of a guild from the store: the last REST result, else built from its READY row.
    pub(crate) fn known_channels(&self, guild: &str) -> Option<Vec<ChannelCategory>> {
        self.channel_sync.list(guild).cloned().or_else(|| {
            let me = self.data()?.me.id.to_string();
            let access=self.resolved_guild_access(guild);
            crate::wire::channels_with_permissions(self.guild_rows.get(guild)?, &me,(access.bits,access.owner||access.owner_bypass))
        })
    }

    /// Shows the channels of the open server: from the store at once, then a request only when
    /// `plan` says the web would make one.
    pub(crate) fn show_guild_channels(&mut self, index: usize, trigger: Trigger, cx: &mut Context<Self>) {
        let Some(guild) = self
            .data()
            .and_then(|data| data.guilds.get(index))
            .map(|guild| guild.id.clone())
        else {
            return;
        };
        let known = self.known_channels(&guild);
        self.queue_guild_permission_refresh(&guild,cx);
        let plan = self.channel_sync.plan(&guild, known.is_some(), trigger, Instant::now());
        if std::env::var_os("JUBBIO_TRACE_CHANNELS").is_some() {
            eprintln!("channels {guild}: known={} plan={plan:?}", known.is_some());
        }
        if let Some(categories) = known {
            self.apply_channels(index, categories, cx);
        }
        match plan {
            Plan::None => {}
            Plan::Blocking if self.channel_sync.begin(&guild) => self.fetch_channels(guild, cx),
            Plan::Silent if self.channel_sync.begin(&guild) => match trigger {
                Trigger::Enter => self.fetch_channels(guild, cx),
                // bursts of access events become one request
                Trigger::Event { .. } => {
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(REFRESH_DELAY).await;
                        let _ = this.update(cx, |this, cx| this.fetch_channels(guild, cx));
                    })
                    .detach();
                }
            },
            _ => {}
        }
    }

    /// Remembers `channel` as the one to open the next time this server is entered.
    pub(crate) fn remember_server_channel(&self, channel: &str) {
        let Some(index) = self.server.as_ref().map(|state| state.guild) else { return };
        let Some(data) = self.data() else { return };
        if let Some(guild) = data.guilds.get(index) {
            crate::server::remember_channel(data.me.id, &guild.id, channel);
        }
    }

    /// Puts a list on the open server page and opens a channel when none is open yet.
    pub(crate) fn apply_channels(&mut self, index: usize, mut categories: Vec<ChannelCategory>, cx: &mut Context<Self>) {
        crate::server::order(&mut categories);
        if !self.server.as_ref().is_some_and(|state| state.guild == index) {
            return;
        }
        let guild = self
            .data()
            .and_then(|data| data.guilds.get(index))
            .map(|guild| guild.id.clone());
        if let Some(guild) = &guild {
            self.reconcile_visible_rooms(guild, &categories, cx);
        }
        let pending = guild.as_deref().and_then(|guild| {
            let forum_topics = &self.forum_unread;
            self.nav.take_guild_channel(guild, |channel| {
                let parent = forum_topics.get(channel).filter(|topic| topic.guild == guild)
                    .map(|topic| topic.forum.as_str()).unwrap_or(channel);
                categories
                    .iter()
                    .any(|category| category.channels.iter().any(|row| row.id == parent && row.channel_type != "url"))
            })
        });
        let user = self.data().map(|data| data.me.id);
        let Some(state) = self.server.as_mut() else { return };
        let open = state.forum.as_ref().map(|forum| forum.channel.clone()).or_else(|| state.channel.clone()).filter(|open| {
            categories
                .iter()
                .any(|category| category.channels.iter().any(|channel| &channel.id == open && channel.channel_type != "url"))
        });
        let first = pending.or_else(|| {
            open.is_none()
                .then(|| guild.as_deref().and_then(|guild| crate::server::entry_channel(user, guild, &categories)))
                .flatten()
        });
        // Removing the last chat must not leave its messages under a link-only list.
        if open.is_none() && first.is_none() && crate::url_channel::links_only(&categories) {
            state.channel = None;
            state.forum = None;
        }
        state.set_channels(Fetch::Ready(categories));
        if state.orientation.is_some() {
            cx.notify();
            return;
        }
        if let Some(channel) = first {
            if let Some(topic) = self.forum_unread.get(&channel).filter(|topic| guild.as_deref() == Some(topic.guild.as_str())).cloned() {
                self.open_sidebar_thread(topic.forum, topic.post, cx);
                return;
            }
            if let Some(guild) = self.data().and_then(|d| d.guilds.get(index)).map(|g| g.id.clone()) {
                self.nav.annotate(&guild, &channel);
            }
            let is_forum = self.server.as_ref().is_some_and(|state| {
                matches!(&state.channels, Fetch::Ready(categories) if categories.iter().any(|category| category.channels.iter().any(|row| row.id == channel && row.channel_type == "forum")))
            });
            if is_forum {
                self.open_forum_channel(channel, cx);
            } else {
                self.open_channel(channel, cx);
            }
        }
        cx.notify();
    }

    /// `GET /guilds/{id}/channels`, run once per burst (`begin` was taken by the caller).
    fn fetch_channels(&mut self, guild: String, cx: &mut Context<Self>) {
        let Some(session) = self.data().filter(|data| data.guilds.iter().any(|row| row.id == guild)).map(|data| data.session.clone()) else {
            self.channel_sync.finish(&guild, None, Instant::now());
            return;
        };
        let generation = self.realtime.generation;
        let revision = self.channel_sync.room_revision(&guild);
        let id = guild.clone();
        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            api.list_channels(&id)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation || this.channel_sync.snapshot_epoch() != revision.0 {
                    // The new account or READY owns its own in-flight request.
                    return;
                }
                if !this.data().is_some_and(|data| data.guilds.iter().any(|row| row.id == guild)) {
                    return;
                }
                if this.channel_sync.room_revision(&guild) != revision {
                    this.channel_sync.finish(&guild, None, Instant::now());
                    if this.channel_sidebar_guild().as_ref() == Some(&guild) && this.channel_sync.begin(&guild) {
                        this.fetch_channels(guild, cx);
                    }
                    return;
                }
                match result {
                    Ok(categories) => {
                        let again = this
                            .channel_sync
                            .finish(&guild, Some(categories.clone()), Instant::now());
                        let open = this.server.as_ref().map(|state| state.guild);
                        let still = open.filter(|open| {
                            this.data()
                                .and_then(|d| d.guilds.get(*open))
                                .is_some_and(|g| g.id == guild)
                        });
                        if let Some(open) = still {
                            this.apply_channels(open, categories, cx);
                        }
                        if again && this.channel_sync.begin(&guild) {
                            this.fetch_channels(guild, cx);
                        }
                    }
                    Err(error) => {
                        this.channel_sync.finish(&guild, None, Instant::now());
                        let still_open = this.active_route();
                        if let Some(state) = this.server.as_mut().filter(|_| matches!(
                            &still_open, crate::navigation::Route::Guild(id, _) | crate::navigation::Route::GuildOrientation(id, _) if id == &guild
                        )) {
                            if !matches!(state.channels, Fetch::Ready(_)) {
                                state.set_channels(Fetch::Failed(error.message));
                            }
                        }
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    /// A channel / category event: the store follows it (Slint `patch_channel`), the open guild
    /// re-shows its list, and REST confirms only when access may have changed.
    pub(crate) fn channel_event(&mut self, kind: &str, data: &Value, cx: &mut Context<Self>) {
        let Some(gid) = id(&data["guild_id"]) else { return };
        let me = self.data().map(|d| d.me.id.to_string());
        let hint = access_hint(kind, data, me.as_deref());
        self.patch_channel(&gid, kind, data);
        if data["permission_updated"] == true || hint.as_ref().is_some_and(|h| h.revalidate
            && !matches!(kind, "channel_created" | "category_created" | "role_created"))
        {
            self.channel_sync.hold_history(&gid);
        }
        let index = self.server.as_ref().and_then(|state| {
            let open = self.data()?.guilds.get(state.guild)?;
            (open.id == gid).then_some(state.guild)
        });
        let Some(index) = index else {
            if hint.is_some() || data["permission_updated"] == true {
                self.channel_sync.mark_stale(&gid);
            }
            return;
        };
        let revalidate = hint.as_ref().is_none_or(|hint| hint.revalidate) || data["permission_updated"] == true;
        if hint.is_some() {
            self.channel_sync.mark_stale(&gid);
        }
        self.show_guild_channels(index, Trigger::Event { revalidate }, cx);
    }

    fn invalidate_channels(&mut self, gid: &str) {
        self.channel_sync.mark_stale(gid);
        if let Some(guild) = self.guild_rows.get_mut(gid) {
            guild["channels"] = Value::Null;
        }
    }

    fn patch_channel(&mut self, gid: &str, kind: &str, data: &Value) {
        if data["permission_updated"] == true || data["has_access"] == false {
            self.invalidate_channels(gid);
            return;
        }
        // React `handlePermissionUpdated`: the event carries what we may now do in this channel
        if kind == "permission_updated" && data["scope"] == "channel" {
            let mask = crate::permissions::mask(&data["effective_permissions"]);
            if let (Some(cid), Some(mask)) = (id(&data["target_id"]), mask) {
                self.channel_sync.set_permissions(gid, &cid, mask);
                let rows = self.guild_rows.get_mut(gid).and_then(|guild| guild["channels"].as_array_mut());
                if let Some(row) = rows.into_iter().flatten().find(|row| id(&row["id"]).as_ref() == Some(&cid)) {
                    row["effective_permissions"] = serde_json::json!(mask);
                }
                self.message_ui.permission_cache = None;
            }
            return;
        }
        let is_category = kind.starts_with("category_");
        let (list, key, nested) = if is_category {
            ("categories", "category_id", "category")
        } else {
            ("channels", "channel_id", "channel")
        };
        let patch = data.get("changes").or_else(|| data.get(nested)).unwrap_or(data);
        let Some(cid) = id(&data[key]).or_else(|| id(&patch["id"])) else {
            return;
        };
        if !is_category {
            self.channel_sync.apply_update(gid, &cid, patch);
        }
        let Some(rows) = self
            .guild_rows
            .get_mut(gid)
            .and_then(|guild| guild[list].as_array_mut())
        else {
            return;
        };
        let mut invalidate = false;
        if kind.ends_with("_deleted") {
            rows.retain(|row| id(&row["id"]).as_ref() != Some(&cid));
            // the gateway may move or remove the children when a category is deleted
            invalidate = is_category;
        } else if let Some(row) = rows.iter_mut().find(|row| id(&row["id"]).as_ref() == Some(&cid)) {
            merge(row, patch);
            invalidate = patch.get("permission_overrides").is_some() || patch.get("parent_id").is_some();
        } else if kind.ends_with("_created") && patch["name"].is_string() {
            let mut row = patch.clone();
            row["id"] = json!(cid);
            rows.push(row);
        } else {
            invalidate = true;
        }
        if invalidate {
            self.invalidate_channels(gid);
        }
    }
}
