//! Read-only server navigation shared by Discover and role preview. The local
//! channel selection, scroll state and timeline never enter the member cache.
use super::{DiscoveryGuild, HomeView};
use crate::{
    app_api::{Channel as ServerChannel, ChannelCategory, GuildSummary},
    navigation::next_request_epoch,
    server::sidebar::SidebarRow,
};
use gpui::{px, Context, ListAlignment, ListState};
use reqwest::Method;
use serde::Deserialize;
use std::collections::HashSet;
use std::time::Duration;

mod role;
mod role_forum;
mod view;
mod access;
use access::{valid_id, ChannelAccess};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);

fn discovery_ban(error: &crate::api::ApiError) -> Option<&serde_json::Value> {
    (error.status == Some(403) && error.code.as_deref() == Some("DISCOVERY_GUILD_BANNED"))
        .then(|| &error.details["appeal"])
}

#[cfg(test)]
#[test]
fn discovery_ban_requires_exact_code_and_status() {
    let mut error = crate::api::ApiError::local("denied");
    error.details = serde_json::json!({"appeal":{"guild_id":"91"}});
    error.status = Some(403);
    assert!(discovery_ban(&error).is_none());
    error.code = Some("DISCOVERY_GUILD_BANNED".into());
    assert_eq!(discovery_ban(&error).unwrap()["guild_id"], "91");
    error.status = Some(404);
    assert!(discovery_ban(&error).is_none());
}

#[derive(Deserialize)]
struct Channels {
    join_requirements: Option<crate::rest::guilds::JoinRequirements>,
    guild: GuildInfo,
    channels: Vec<Channel>,
}

enum Directory {
    Banned(serde_json::Value),
    Requirements(crate::rest::guilds::JoinRequirements),
    Ready(Channels),
    Unavailable,
}

fn directory_access(expected: &str, result: Result<Channels, crate::api::ApiError>) -> Directory {
    match result {
        Err(error) => match discovery_ban(&error) {
            Some(appeal) => Directory::Banned(appeal.clone()),
            None => Directory::Unavailable,
        },
        Ok(mut directory) if directory.guild.id == expected => match directory.join_requirements.take() {
            Some(notice) if matches!(notice.code.as_str(), "GUILD_JOIN_REQUIREMENTS" | "GUILD_JOIN_CHECK_UNAVAILABLE") => Directory::Requirements(notice),
            Some(_) => Directory::Unavailable,
            None if directory.guild.join_type <= 2 => {
                let mut seen = HashSet::new();
                let join_type = directory.guild.join_type;
                directory.channels.retain(|ch| ch.access.readable(&ch.id, join_type) && seen.insert(ch.id.clone()));
                Directory::Ready(directory)
            }
            None => Directory::Unavailable,
        },
        _ => Directory::Unavailable,
    }
}

#[cfg(test)]
#[test]
fn admission_precedes_channel_projection_and_is_scoped_to_the_requested_guild() {
    use serde_json::json;
    let mut data = json!({
        "guild":{"id":"91","name":"Readers","member_count":1,"join_type":0},
        "channels":[{"id":"14","name":"hidden","type":"rules"}],
        "join_requirements":{"code":"GUILD_JOIN_REQUIREMENTS","missing":["email","two_factor"]}
    });
    let check = |id: &str, data: &serde_json::Value| {
        directory_access(id, Ok(serde_json::from_value(data.clone()).unwrap()))
    };
    assert!(matches!(check("91", &data), Directory::Requirements(n) if n.missing.len() == 2));
    assert!(matches!(check("92", &data), Directory::Unavailable));
    data["join_requirements"] = json!({"code":"GUILD_JOIN_CHECK_UNAVAILABLE"});
    assert!(matches!(check("91", &data), Directory::Requirements(_)));
    data["join_requirements"] = json!({"code":"UNRECOGNIZED"});
    assert!(matches!(check("91", &data), Directory::Unavailable));
    data["join_requirements"] = serde_json::Value::Null;
    assert!(matches!(check("91", &data), Directory::Ready(d) if d.channels.len() == 1));

    let mut error = crate::api::ApiError::local("");
    error.status = Some(403);
    error.code = Some("DISCOVERY_GUILD_BANNED".into());
    error.details = json!({"appeal":{"guild_id":"91"},"join_requirements":{"missing":["email"]}});
    assert!(matches!(directory_access("91", Err(error)), Directory::Banned(a) if a["guild_id"] == "91"));
    assert!(matches!(directory_access("91", Err(crate::api::ApiError::local(""))), Directory::Unavailable));
}

#[derive(Deserialize)]
struct GuildInfo {
    id: String,
    name: String,
    description: Option<String>,
    member_count: i64,
    avatar_url: Option<String>,
    banner_url: Option<String>,
    join_type: u8,
}

#[derive(Deserialize)]
struct Channel {
    id: String,
    name: String,
    category_id: Option<String>,
    category_name: Option<String>,
    topic: Option<String>,
    #[serde(flatten)]
    access: ChannelAccess,
    #[serde(skip)]
    role: Option<role::Visible>,
}

#[derive(Deserialize)]
struct Page {
    messages: Vec<Message>,
    has_more: bool,
    next_before: Option<String>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct Message {
    id: String,
    #[serde(default)]
    author_id: i64,
    username: String,
    display_name: Option<String>,
    avatar_url: Option<String>,
    content: String,
    created_at: String,
    edited_at: Option<String>,
    #[serde(default)]
    is_bot: bool,
    #[serde(default)]
    has_attachments: bool,
}

pub(crate) struct Guest {
    viewer: i64,
    role: Option<role::Role>,
    guild: DiscoveryGuild,
    join_type: Option<u8>,
    sidebar: GuestSidebar,
    channels: Vec<Channel>,
    channel_request: Option<u64>,
    unavailable: bool,
    timeline: Timeline,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Gate {
    Requirements,
    Appeal,
}

/// A blocked directory may be checked again, but it must never be returned by
/// server_preview(). Keep only the original listing and last selected channel.
pub(super) struct Review {
    gate: Gate,
    viewer: i64,
    guild: DiscoveryGuild,
    selected: Option<String>,
    request: Option<u64>,
}

// The normal virtual sidebar consumes these rows. Both modes omit member actions.
pub(crate) struct GuestSidebar {
    pub(crate) list: ListState,
    pub(crate) rows: Vec<SidebarRow>,
    pub(crate) categories: Vec<ChannelCategory>,
    pub(crate) selected: Option<String>,
    collapsed: HashSet<String>,
}

impl GuestSidebar {
    fn new() -> Self {
        Self {
            list: ListState::new(1, ListAlignment::Top, px(160.)),
            rows: vec![SidebarRow::Header],
            categories: Vec::new(),
            selected: None,
            collapsed: HashSet::new(),
        }
    }

    fn sync(&mut self, channels: &[Channel]) {
        self.categories.clear();
        self.rows.clear();
        self.rows.push(SidebarRow::Header);
        for channel in channels {
            let category_id = channel.category_id.as_deref().unwrap_or("0");
            let global = category_id == "0";
            let folded = !global && self.collapsed.contains(category_id);
            if self.categories.last().is_none_or(|c| c.category_id != category_id) {
                if !global {
                    self.rows.push(SidebarRow::Category {
                        category: self.categories.len(),
                        folded,
                        manage: false,
                    });
                }
                self.categories.push(ChannelCategory {
                    category_id: category_id.to_owned(),
                    category_name: channel.category_name.clone().unwrap_or_default(),
                    ..Default::default()
                });
            }
            if folded && self.selected.as_deref() != Some(&channel.id) {
                continue;
            }
            let index = self.categories.len() - 1;
            let category = &mut self.categories[index];
            self.rows.push(SidebarRow::Channel {
                category: index,
                channel: category.channels.len(),
                manage: false,
                move_members: false,
                global,
                has_participants: false,
            });
            if let Some(role) = &channel.role {
                category.channels.push(role.row.clone());
                continue;
            }
            category.channels.push(ServerChannel {
                id: channel.id.clone(),
                name: channel.name.clone(),
                channel_type: channel.access.kind.clone(),
                topic: channel.topic.clone(),
                category_id: channel.category_id.clone(),
                ..Default::default()
            });
        }
        self.rows.push(SidebarRow::Bottom(112.));
        if self.rows.len() != self.list.item_count() {
            self.list.reset(self.rows.len());
        }
    }
}

struct Timeline {
    forum: role_forum::Forum,
    age: Option<&'static str>,
    remember_age: bool,
    rows: Vec<Message>,
    list: ListState,
    next_before: Option<String>,
    request: Option<u64>,
    latest_floor: Option<i64>,
    failed: bool,
}

impl Default for Timeline {
    fn default() -> Self {
        Self {
            forum: role_forum::Forum::default(),
            age: None,
            remember_age: false,
            rows: Vec::new(),
            list: ListState::new(0, ListAlignment::Bottom, px(250.)),
            next_before: None,
            request: None,
            latest_floor: None,
            failed: false,
        }
    }
}

impl Timeline {
    fn apply(&mut self, mut page: Page, before: Option<&str>) {
        self.failed = false;
        let cursor = page
            .next_before
            .or_else(|| page.messages.first().map(|msg| msg.id.clone()))
            .filter(|id| page.has_more && valid_id(id) && Some(id.as_str()) != before);
        if before.is_some() {
            // An older page is prepended without moving the visible message.
            let known: std::collections::HashSet<_> = self.rows.iter().map(|m| &m.id).collect();
            page.messages.retain(|m| !known.contains(&m.id));
            self.next_before = cursor;
            if !page.messages.is_empty() {
                self.list.scroll_to(self.list.logical_scroll_top());
                self.list.splice(0..0, page.messages.len());
                page.messages.append(&mut self.rows);
                self.rows = page.messages;
            }
            return;
        }

        // The cursor is the oldest server row BEFORE block filtering.
        // Replace that entire range even if every message in it was hidden.
        let floor = cursor.as_deref().and_then(|id| id.parse::<i64>().ok());
        let keep = floor
            .filter(|id| {
                self.latest_floor == Some(*id)
                    || self
                        .rows
                        .last()
                        .is_some_and(|m| m.id.parse::<i64>().is_ok_and(|last| last >= *id))
            })
            .map(|id| {
                self.rows
                    .partition_point(|m| m.id.parse::<i64>().is_ok_and(|old| old < id))
            })
            .unwrap_or(0);
        self.latest_floor = floor;
        if keep == 0 {
            self.next_before = cursor;
        }
        if self.rows[keep..] == page.messages {
            return;
        }
        let at_bottom = self.rows.is_empty() || self.list.is_at_bottom(px(4.));
        let anchor = self.list.logical_scroll_top();
        let anchor_id = self.rows.get(anchor.item_ix).map(|m| m.id.clone());
        self.rows.truncate(keep);
        self.rows.extend(page.messages);
        self.list.splice(keep..self.list.item_count(), self.rows.len() - keep);
        if at_bottom {
            self.list.scroll_to_bottom();
        } else if let Some(index) = anchor_id.and_then(|id| self.rows.iter().position(|m| m.id == id)) {
            self.list.scroll_to(gpui::ListOffset {
                item_ix: index,
                ..anchor
            });
        }
    }
}

impl HomeView {
    #[cfg(debug_assertions)]
    fn bench_preview_timeline() -> Timeline {
        let mut timeline = Timeline::default();
        timeline.apply(serde_json::from_value(serde_json::json!({
            "has_more":false,
            "messages":[
                {"id":"701","author_id":12,"username":"ada","display_name":"Ada","content":"Merhaba, atölye için kayıt gerekiyor mu?","created_at":"2026-12-20T16:31:00Z"},
                {"id":"702","author_id":17,"username":"deniz","display_name":"Deniz","content":"Herkes katılabilir. Bu akşam profil tasarımlarını konuşacağız.","created_at":"2026-12-20T16:34:00Z"},
                {"id":"703","author_id":17,"username":"deniz","display_name":"Deniz","content":"Taslağın varsa yanına almayı unutma.","created_at":"2026-12-20T16:34:20Z"}
            ]
        })).unwrap(), None);
        timeline
    }

    #[cfg(debug_assertions)]
    pub(crate) fn bench_public_preview(&mut self, viewer: i64, cx: &mut Context<Self>) {
        use super::{DiscoverState, Scope, Fetch};
        use gpui::AppContext;
        let channels: Vec<Channel> = serde_json::from_value(serde_json::json!([
            {"id":"910","name":"genel","type":"text","category_id":"99","category_name":"Topluluk","topic":"Tanışma ve sohbet"},
            {"id":"911","name":"duyurular","type":"announcement","category_id":"99","category_name":"Topluluk"},
            {"id":"912","name":"kurallar","type":"rules","category_id":"99","category_name":"Topluluk"}
        ])).unwrap();
        let timeline = Self::bench_preview_timeline();
        let mut sidebar = GuestSidebar::new();
        sidebar.selected = Some("910".into());
        sidebar.sync(&channels);
        self.server = None;
        self.discover = Some(DiscoverState {
            instance: next_request_epoch(), checking_guest: false, review: None,
            guest: Some(Guest {
                viewer, role: None, guild: DiscoveryGuild {
                    id: "901".into(), name: "Tasarım Topluluğu".into(), member_count: 1290, ..Default::default()
                }, join_type: Some(0), sidebar, channels, channel_request: None, unavailable: false, timeline,
            }),
            categories: Fetch::Ready(Vec::new()), featured_official: None, featured_developer: None,
            guilds: Fetch::Ready(Vec::new()), next_cursor: None, has_more: false, loading_more: false,
            scope: Scope::Home, query: String::new(), search: cx.new(|cx| crate::input::TextInput::new("", false, cx)),
            search_expanded: false, search_closing: false, scroll: gpui::ScrollHandle::new(), epoch: 0, cat_bar_width: 0.,
        });
    }

    #[cfg(debug_assertions)]
    pub(crate) fn bench_unavailable_preview(&mut self, viewer: i64, cx: &mut Context<Self>) {
        self.bench_public_preview(viewer, cx);
        self.apply_discovery_directory(Directory::Unavailable, cx);
    }

    fn server_preview(&self) -> Option<&Guest> {
        let viewer = self.data()?.me.id;
        self.guild_suggestions.role.as_ref().or_else(|| {
            let page = self.discover.as_ref()?;
            // A revoked or pending directory may be retried. It cannot keep
            // the preview banner, empty sidebar or old server header mounted.
            page.guest.as_ref().filter(|g| !page.checking_guest && g.join_type.is_some())
        }).filter(|g| g.viewer == viewer)
    }

    fn server_preview_mut(&mut self) -> Option<&mut Guest> {
        if let Some(role) = &mut self.guild_suggestions.role {
            return Some(role);
        }
        self.discover.as_mut()?.guest.as_mut()
    }

    pub(crate) fn discovery_sidebar(&self) -> Option<&GuestSidebar> {
        self.server_preview().map(|g| &g.sidebar)
    }

    pub(crate) fn discovery_sidebar_guild(&self) -> Option<GuildSummary> {
        let guest = self.server_preview()?;
        if guest.role.is_none() && guest.join_type.is_none() {
            return None;
        }
        let guild = &guest.guild;
        Some(GuildSummary {
            id: guild.id.clone(),
            name: guild.name.clone(),
            avatar_url: guild.avatar_url.clone(),
            banner_url: guild.banner_url.clone(),
            member_count: Some(guild.member_count),
            ..Default::default()
        })
    }

    pub(crate) fn toggle_discovery_category(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(g) = self.server_preview_mut() else { return };
        if !g.sidebar.collapsed.remove(id) {
            g.sidebar.collapsed.insert(id.to_owned());
        }
        g.sidebar.sync(&g.channels);
        cx.notify();
    }

    pub(crate) fn has_discovery_guest(&self) -> bool {
        !self.is_role_preview() && self.server_preview().is_some()
    }

    pub(crate) fn has_server_preview(&self) -> bool {
        self.server_preview().is_some()
    }

    pub(crate) fn discovery_check_open(&self) -> bool {
        self.discover.as_ref().is_some_and(|page| {
            page.checking_guest || page.guest.as_ref().is_some_and(|g| g.join_type.is_none())
                || self.discovery_requirements_open() || self.discovery_appeal_guild().is_some()
        })
    }

    pub(crate) fn drop_discovery_guest(&mut self) {
        self.guild_suggestions.role = None;
        if self.discovery_requirements_open() {
            self.guild_preview = None;
        }
        self.dismiss_discovery_appeal();
        if let Some(guest) = self.discover.as_mut().and_then(|page| {
            page.checking_guest = false;
            page.review = None;
            page.guest.take()
        }) {
            // A late join response must not pull the user away from a new page.
            if self
                .guild_preview
                .as_ref()
                .is_some_and(|p| p.direct_join && p.guild.id == guest.guild.id)
            {
                self.guild_preview = None;
            }
        }
    }

    pub(crate) fn close_discovery_guest(&mut self, cx: &mut Context<Self>) {
        self.drop_discovery_guest();
        cx.notify();
    }

    /// Both retry and a return from account settings recheck the read-only directory.
    /// Opening it consumes the dialog epoch before starting the GET. A second callback,
    /// navigation away, or a new dialog for the same guild cannot reuse that epoch.
    pub(crate) fn recheck_discovery_requirements(&mut self, epoch: u64, cx: &mut Context<Self>) {
        if self.settings.is_some()
            || self.discovery_requirements_epoch() != Some(epoch)
            || !self.discover.as_ref().is_some_and(|page| !page.checking_guest && page.guest.is_none())
        {
            return;
        }
        if let Some(state) = self.guild_preview.as_ref() {
            self.open_discovery_guest(state.guild.clone(), cx);
        }
    }

    pub(super) fn open_discovery_guest(&mut self, guild: DiscoveryGuild, cx: &mut Context<Self>) {
        if !valid_id(&guild.id) {
            return;
        }
        let Some(viewer) = self.data().map(|d| d.me.id).filter(|id| *id > 0) else { return };
        let mut sidebar = GuestSidebar::new();
        if let Some(review) = self.discover.as_mut().and_then(|p| p.review.take())
            .filter(|r| r.viewer == viewer && r.guild.id == guild.id) {
            sidebar.selected = review.selected;
        }
        self.dismiss_discovery_appeal();
        if self.discovery_requirements_open() {
            self.close_guild_preview(cx);
        }
        let Some(page) = self.discover.as_mut() else { return };
        // The catalog keeps its scroll position until access is resolved.
        // No provisional server title, preview banner or sidebar is mounted.
        page.checking_guest = true;
        page.guest = Some(Guest {
            viewer,
            role: None,
            guild,
            join_type: None,
            channels: Vec::new(),
            channel_request: None,
            sidebar,
            unavailable: false,
            timeline: Timeline::default(),
        });
        self.refresh_discovery_guest(None, true, cx);
    }

    pub(crate) fn clear_discovery_requirements_review(&mut self) {
        if let Some(page) = self.discover.as_mut() {
            if page.review.as_ref().is_some_and(|r| r.gate == Gate::Requirements) {
                page.review = None;
            }
        }
    }

    fn review_epoch(&self, review: &Review) -> Option<u64> {
        if self.settings.is_some() || self.data()?.me.id != review.viewer {
            return None;
        }
        match review.gate {
            Gate::Requirements if self.guild_preview.as_ref()?.guild.id == review.guild.id => self.discovery_requirements_epoch(),
            Gate::Appeal if self.discovery_appeal_guild()? == review.guild.id => self.discovery_appeal_epoch(),
            _ => None,
        }
    }

    /// Recheck only the directory. A background poll must never join, submit an
    /// appeal, blur an input, or reopen a dialog dismissed during the request.
    fn poll_discovery_review(&mut self, guild: Option<&str>, invalidate: bool, cx: &mut Context<Self>) {
        let Some(review) = self.discover.as_ref().and_then(|p| p.review.as_ref()) else { return };
        if guild.is_some_and(|id| id != review.guild.id) || (!invalidate && review.request.is_some()) {
            return;
        }
        let Some(epoch) = self.review_epoch(review) else { return };
        let id = review.guild.id.clone();
        let token = next_request_epoch();
        if let Some(review) = self.discover.as_mut().and_then(|p| p.review.as_mut()) {
            review.request = Some(token);
        }
        let path = format!("/api/v1/discovery/guilds/{id}/channels");
        self.run_in_background(
            move |api| api.silent_json_with_timeout::<Channels>(Method::GET, &path, None, Some(REQUEST_TIMEOUT)),
            move |this, response, cx| {
                let Some(review) = this.discover.as_mut().and_then(|p| p.review.as_mut())
                    .filter(|r| r.request == Some(token)) else { return };
                review.request = None;
                let Some(review) = this.discover.as_ref().and_then(|p| p.review.as_ref()) else { return };
                if this.review_epoch(review) != Some(epoch) || !this.tools_online() { return; }
                let directory = directory_access(&id, response);
                match directory {
                    Directory::Banned(ref appeal) if review.gate == Gate::Appeal => {
                        this.open_discovery_appeal(&id, appeal, cx);
                        return;
                    }
                    Directory::Requirements(notice) if review.gate == Gate::Requirements => {
                        this.show_join_requirements(review.guild.clone(), notice, true, cx);
                        return;
                    }
                    // A transient error cannot replace an in-progress appeal.
                    Directory::Unavailable if review.gate == Gate::Appeal => return,
                    _ => {}
                }
                let Some(review) = this.discover.as_mut().and_then(|p| p.review.take()) else { return };
                this.close_discovery_guest(cx);
                let Some(page) = this.discover.as_mut() else { return };
                let mut sidebar = GuestSidebar::new();
                sidebar.selected = review.selected;
                page.guest = Some(Guest {
                    viewer: review.viewer,
                    role: None,
                    guild: review.guild,
                    join_type: None,
                    channels: Vec::new(),
                    channel_request: None,
                    sidebar,
                    unavailable: false,
                    timeline: Timeline::default(),
                });
                this.apply_discovery_directory(directory, cx);
            },
            cx,
        );
    }

    pub(crate) fn discovery_join_denied(&mut self, notice: crate::rest::guilds::JoinRequirements, cx: &mut Context<Self>) {
        self.apply_discovery_directory(Directory::Requirements(notice), cx);
    }

    fn apply_discovery_directory(&mut self, directory: Directory, cx: &mut Context<Self>) {
        let Some(page) = self.discover.as_mut() else { return };
        let Some(g) = page.guest.as_mut() else { return };
        page.checking_guest = false;
        g.channel_request = None;
        match directory {
            Directory::Banned(_) | Directory::Requirements(_) => {
                let review = Review {
                    gate: if matches!(directory, Directory::Banned(_)) { Gate::Appeal } else { Gate::Requirements },
                    viewer: g.viewer,
                    guild: g.guild.clone(),
                    selected: g.sidebar.selected.clone(),
                    request: None,
                };
                self.close_discovery_guest(cx);
                if let Directory::Banned(appeal) = directory {
                    self.open_discovery_appeal(&review.guild.id, &appeal, cx);
                } else if let Directory::Requirements(notice) = directory {
                    self.show_join_requirements(review.guild.clone(), notice, true, cx);
                }
                if self.review_epoch(&review).is_some() {
                    if let Some(page) = self.discover.as_mut() {
                        page.review = Some(review);
                    }
                }
                return;
            }
            Directory::Ready(data) => {
                g.unavailable = false;
                g.guild.name = data.guild.name;
                g.guild.description = data.guild.description;
                g.guild.avatar_url = data.guild.avatar_url;
                g.guild.banner_url = data.guild.banner_url;
                g.guild.member_count = data.guild.member_count;
                g.join_type = Some(data.guild.join_type);
                g.channels = data.channels;
                if !g.channels.iter().any(|ch| Some(&ch.id) == g.sidebar.selected.as_ref()) {
                    g.sidebar.selected = g.channels.first().map(|ch| ch.id.clone());
                    g.timeline = Timeline::default();
                }
            }
            Directory::Unavailable => {
                g.channels.clear();
                g.join_type = None;
                g.timeline = Timeline::default();
                g.unavailable = true;
            }
        }
        g.sidebar.sync(&g.channels);
        self.load_discovery_messages(false, cx);
        cx.notify();
    }

    /// Refresh on the shared timer. Permission changes,
    /// disconnect and resume revoke the previous snapshot immediately.
    pub(crate) fn refresh_discovery_guest(&mut self, guild: Option<&str>, invalidate: bool, cx: &mut Context<Self>) {
        if self.is_role_preview() {
            return self.refresh_role_preview(guild, invalidate, cx);
        }
        let online = self.realtime.snapshot_ready
            && self.realtime.error.is_none()
            && self.realtime.status == crate::gateway::ConnectionStatus::Connected
            && self.data().is_some();
        if self.discover.as_ref().is_some_and(|p| p.review.is_some()) {
            if online {
                self.poll_discovery_review(guild, invalidate, cx);
            } else if let Some(review) = self.discover.as_mut().and_then(|p| p.review.as_mut()) {
                review.request = None;
            }
            return;
        }
        let viewer = self.data().map(|d| d.me.id);
        let Some(guest) = self.server_preview_mut() else {
            return;
        };
        if viewer != Some(guest.viewer) {
            return self.close_discovery_guest(cx);
        }
        if guild.is_some_and(|id| id != guest.guild.id) || (!invalidate && guest.channel_request.is_some()) {
            return;
        }
        if invalidate || !online {
            guest.timeline = Timeline::default();
            guest.channels.clear();
            guest.sidebar.sync(&[]);
            guest.join_type = None;
            guest.channel_request = None;
            guest.unavailable = !online;
            cx.notify();
        }
        if !online {
            if let Some(page) = self.discover.as_mut() {
                page.checking_guest = false;
            }
            return;
        }

        let token = next_request_epoch();
        guest.channel_request = Some(token);
        let path = format!("/api/v1/discovery/guilds/{}/channels", guest.guild.id);
        self.run_in_background(
            move |api| api.silent_json_with_timeout::<Channels>(Method::GET, &path, None, Some(REQUEST_TIMEOUT)),
            move |this, response, cx| {
                let Some(g) = this.discover.as_ref().and_then(|p| p.guest.as_ref())
                    .filter(|g| g.channel_request == Some(token)) else {
                    return;
                };
                if !this.tools_online() || this.data().is_none_or(|d| d.me.id != g.viewer) {
                    return this.close_discovery_guest(cx);
                }
                // Keep the catalog in place until admission succeeds. Never create
                // a sidebar, fetch messages or publish a header for a rejected check.
                let directory = directory_access(&g.guild.id, response);
                this.apply_discovery_directory(directory, cx);
            },
            cx,
        );
    }

    pub(crate) fn select_discovery_channel(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(g) = self.server_preview_mut() else { return };
        if g.sidebar.selected.as_deref() == Some(id) || !g.channels.iter().any(|ch| ch.id == id) {
            return;
        }
        g.sidebar.selected = Some(id.to_owned());
        if !g.sidebar.collapsed.is_empty() {
            g.sidebar.sync(&g.channels);
        }
        g.timeline = Timeline::default();
        self.load_discovery_messages(false, cx);
        cx.notify();
    }

    fn load_discovery_messages(&mut self, older: bool, cx: &mut Context<Self>) {
        if self.is_role_preview() {
            return self.load_role_history(older, cx);
        }
        let Some(g) = self.server_preview_mut() else { return };
        let Some(id) = g.sidebar.selected.as_ref() else { return };
        if g.timeline.request.is_some() || !g.channels.iter().any(|ch| &ch.id == id) {
            return;
        }
        let before = if older { g.timeline.next_before.clone() } else { None };
        if older && before.is_none() {
            return;
        }
        let token = next_request_epoch();
        g.timeline.request = Some(token);
        g.timeline.failed = false;
        let mut path = format!(
            "/api/v1/discovery/guilds/{}/channels/{id}/messages?limit=40",
            g.guild.id
        );
        if let Some(cursor) = &before {
            path.push_str("&before=");
            path.push_str(cursor);
        }
        cx.notify();
        self.run_in_background(
            move |api| api.silent_json_with_timeout::<Page>(Method::GET, &path, None, Some(REQUEST_TIMEOUT)),
            move |this, response, cx| {
                let Some(g) = this.server_preview_mut().filter(|g| g.timeline.request == Some(token)) else {
                    return;
                };
                g.timeline.request = None;
                match response {
                    Ok(page) => g.timeline.apply(page, before.as_deref()),
                    Err(err) => {
                        g.timeline = Timeline {
                            failed: true,
                            ..Default::default()
                        };
                        if matches!(err.status, Some(401 | 403 | 404 | 410)) {
                            g.channels.clear();
                            g.sidebar.sync(&[]);
                            g.join_type = None;
                            g.channel_request = None;
                            g.unavailable = true;
                        }
                    }
                }
                cx.notify();
            },
            cx,
        );
    }

    fn join_discovery_guest(&mut self, cx: &mut Context<Self>) {
        if self.is_role_preview() || self.guild_preview.is_some() {
            return;
        }
        let Some(guest) = self.server_preview() else { return };
        if !matches!(guest.join_type, Some(0 | 2)) {
            return;
        }
        let guild = guest.guild.clone();
        if let Some(index) = self.data().and_then(|d| d.guilds.iter().position(|g| g.id == guild.id)) {
            self.select_by_user(Some(index), cx);
            return;
        }
        // Reuse the Feed's direct-join path. Only an application or a
        // pending request needs a dialog, never the preview itself.
        self.open_guild_preview(guild, cx);
        if let Some(state) = self.guild_preview.as_mut() {
            state.direct_join = true
        }
        self.guild_preview_join(cx);
        if self.guild_preview.as_ref().is_some_and(|s| !s.loading) {
            self.close_guild_preview(cx);
        }
    }
}

#[cfg(test)]
#[test]
fn discover_guest_refresh_respects_filtered_rows_and_cursor() {
    use serde_json::json;
    let page = |ids: &[&str], cursor: Option<&str>| {
        let messages: Vec<_> = ids
            .iter()
            .map(|id| json!({"id":id,"username":"guest","content":"ok","created_at":"2026-01-01T00:00:00Z"}))
            .collect();
        serde_json::from_value::<Page>(json!({"messages":messages,"has_more":cursor.is_some(),"next_before":cursor}))
            .unwrap()
    };
    let mut t = Timeline::default();
    t.apply(page(&["71", "72"], Some("70")), None);
    t.apply(page(&["10", "15"], None), Some("70"));
    assert_eq!(t.rows.len(), 4);
    t.apply(page(&["72"], Some("70")), None);
    assert_eq!(
        t.rows.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
        ["10", "15", "72"]
    );
    t.apply(page(&[], Some("70")), None);
    assert_eq!(t.rows.len(), 2);
    assert!(t.next_before.is_none());
    t.apply(page(&[], Some("90")), None);
    assert!(t.rows.is_empty());
    assert_eq!(t.next_before.as_deref(), Some("90"));
    t.apply(page(&[], Some("90")), Some("90"));
    assert!(t.next_before.is_none());
}
