//! An alternate projection of the real server. Only the permission snapshot
//! uses the selected role. Every history request is still made by the signed-in
//! user and passes the normal room, membership, admission and age checks.
use super::*;
use crate::{
    app_api::{MessageQuery, MessagesPage},
    chat::message_policy::{
        channel_has_permission, message_author_id, message_order_key, READ_MESSAGE_HISTORY, SEND_MESSAGES, VIEW_CHANNEL,
    },
    i18n::tr,
    permissions::CONNECT,
    theme::Theme,
    ui::{icon, tooltip::SimpleTooltip},
};
use gpui::{div, prelude::*};

pub(super) struct Role {
    id: String,
    name: String,
    choices: Vec<(String, String, u32)>,
}

#[derive(Deserialize)]
struct Book {
    groups: Vec<Group>,
}

#[derive(Deserialize)]
struct Group {
    id: String,
    name: String,
    view: bool,
    channels: Vec<Room>,
}

#[derive(Deserialize)]
struct Room {
    id: String,
    name: String,
    #[serde(rename = "type")]
    kind: String,
    view: bool,
    send: bool,
    connect: bool,
    #[serde(default)]
    read_history: bool,
    #[serde(default)]
    permissions: String,
    #[serde(default)]
    locked: bool,
    #[serde(default)]
    is_nsfw: bool,
    #[serde(default)]
    is_private: bool,
    avatar_url: Option<String>,
    topic: Option<String>,
}

pub(super) struct Visible {
    pub(super) row: ServerChannel,
    locked: bool,
    read_history: bool,
    send: bool,
    connect: bool,
}

impl Visible {
    fn text(&self) -> bool {
        matches!(self.row.channel_type.as_str(), "text" | "announcement" | "rules")
    }

    pub(super) fn forum(&self) -> bool {
        self.row.channel_type == "forum"
    }

    fn preferred(&self) -> bool {
        self.text() && !self.locked && !self.row.is_nsfw
    }

    /// Rooms whose chat the web previews under a line that says whether the role may connect.
    fn voice(&self) -> bool {
        matches!(self.row.channel_type.as_str(), "voice" | "stage")
    }

    /// React `RoleVoiceStatus`.
    pub(super) fn voice_status(&self) -> Option<gpui::Div> {
        let (label, glyph, ink) = if self.connect {
            ("roleView.canConnect", "icons/solar-volume-loud-bold-duotone.svg", Theme::accent_primary_text())
        } else {
            ("roleView.noConnect", crate::ui::action_icons::LOCK, Theme::text_tertiary())
        };
        self.voice().then(|| div().debug_selector(move || format!("role-voice-{label}"))
            .w_full().flex_none().flex().items_center().gap(px(8.)).px(px(16.)).py(px(8.))
            .border_b_1().border_color(Theme::border_subtle())
            .text_size(px(12.)).line_height(px(16.)).font(crate::theme::inter(gpui::FontWeight::MEDIUM))
            .text_color(Theme::text_secondary())
            .child(icon(glyph, 16., ink))
            .child(div().min_w_0().child(tr(label))))
    }

    pub(super) fn composer(&self) -> gpui::Div {
        if self.forum() {
            return div();
        }
        let label = if self.send {
            "roleView.readOnly"
        } else {
            "roleView.noSend"
        };
        let column = div().debug_selector(move || format!("role-composer-{label}"))
            .w_full().flex_none().p(px(12.)).flex().flex_col();
        if !self.send {
            return column.child(div().w_full().rounded(px(8.)).border_1().border_color(Theme::border_default())
                .bg(crate::theme::alpha(Theme::surface_overlay(), 0.4)).p(px(12.))
                .flex().items_center().gap(px(12.))
                .child(icon(crate::ui::action_icons::LOCK, 28., Theme::text_tertiary()))
                .child(div().flex_1().min_w_0()
                    .child(div().text_size(px(14.)).line_height(px(20.)).text_color(Theme::text_secondary())
                        .font(crate::theme::inter(gpui::FontWeight::MEDIUM)).child(tr("chat.noPermissionSend")))
                    .child(div().text_size(px(12.)).line_height(px(16.)).text_color(Theme::text_tertiary()).child(tr(label)))));
        }
        // An inert copy of the message box: no drafts, attachments or typing events.
        column
            .child(div().w_full().flex().items_center().gap(px(12.)).p(px(12.)).rounded(px(12.))
                .bg(Theme::surface_overlay())
                .child(icon(crate::ui::action_icons::PREVIEW, 20., Theme::text_tertiary()))
                .child(div().flex_1().min_w_0().truncate().text_size(px(14.)).line_height(px(20.))
                    .text_color(Theme::text_tertiary())
                    .child(crate::i18n::format("chat.placeholderChannel", &[("name", &self.row.name)]))))
            .child(div().mt(px(6.)).px(px(4.)).text_size(px(12.)).line_height(px(16.))
                .text_color(Theme::text_tertiary()).child(tr(label)))
    }
}

impl Book {
    fn visible(self, mut lookup: impl FnMut(&str) -> Option<ServerChannel>) -> Vec<Channel> {
        let mut channels = Vec::new();
        let mut seen = HashSet::new();
        for group in self.groups {
            let category = group.id != "0";
            if category && (!group.view || !valid_id(&group.id)) {
                continue;
            }
            for room in group.channels {
                let mask = room.permissions.parse::<u64>().ok()
                    .filter(|_| room.permissions.bytes().all(|b| b.is_ascii_digit()));
                if !valid_id(&room.id) || !room.view || !channel_has_permission(mask, VIEW_CHANNEL)
                    || !matches!(room.kind.as_str(), "text" | "announcement" | "rules" | "voice" | "stage" | "forum" | "stream" | "app" | "url")
                    || !seen.insert(room.id.clone()) {
                    continue;
                }
                // Keep native icons, topics, password and age indicators. A
                // missing row can be listed but never grants history access.
                let mut row = lookup(&room.id).unwrap_or_default();
                row.id.clone_from(&room.id);
                row.name.clone_from(&room.name);
                row.channel_type = room.kind;
                row.category_id = category.then(|| group.id.clone());
                row.effective_permissions = mask;
                row.is_private = room.is_private;
                row.is_nsfw |= room.is_nsfw;
                row.topic = room.topic.filter(|_| !room.locked);
                row.avatar_url = room.avatar_url;
                let topic = row.topic.clone();
                channels.push(Channel {
                    access: ChannelAccess::default(),
                    id: room.id,
                    name: room.name,
                    category_id: row.category_id.clone(),
                    category_name: category.then(|| group.name.clone()),
                    topic,
                    role: Some(Visible {
                        row,
                        locked: room.locked,
                        send: room.send && channel_has_permission(mask, SEND_MESSAGES),
                        connect: room.connect && channel_has_permission(mask, CONNECT),
                        read_history: room.read_history && channel_has_permission(mask, READ_MESSAGE_HISTORY),
                    }),
                });
            }
        }
        channels
    }
}

impl HomeView {
    fn check_preview_age(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self.guild_suggestions.role.as_mut() else { return };
        if view.timeline.age.is_some() { return; }
        let token = next_request_epoch();
        view.timeline = Timeline {
            request: Some(token),
            age: Some("common.loading"),
            ..Default::default()
        };
        self.run_in_background(
            move |api| api.silent_json_with_timeout::<serde_json::Value>(
                Method::GET, "/api/v1/auth/me/channel-age", None, Some(REQUEST_TIMEOUT)),
            move |this, result, cx| {
                if this.role_history_notice() != Some("guildTools.restricted") { return; }
                let Some(view) = this.guild_suggestions.role.as_mut()
                    .filter(|v| v.timeline.request == Some(token)) else { return };
                view.timeline.request = None;
                view.timeline.age = Some(Self::preview_age_message(result.as_ref().ok().and_then(|v| v["status"].as_str())));
                let remembered = this.guild_suggestions.role.as_ref().is_some_and(|role| {
                    role.timeline.age == Some("guildTools.ageWarning")
                        && role.sidebar.selected.as_ref().is_some_and(|id| this.remembers_age_prompt(&role.guild.id, id))
                });
                if remembered {
                    return this.preview_age_action(false, cx);
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(super) fn preview_age_action(&mut self, cancel: bool, cx: &mut Context<Self>) {
        if self.role_history_notice() != Some("guildTools.restricted") { return; }
        let Some(view) = self.guild_suggestions.role.as_mut() else { return };
        if cancel {
            if let Some(other) = view.channels.iter()
                .find(|c| c.role.as_ref().is_some_and(|r| !r.locked && !r.row.is_nsfw))
                .map(|c| c.id.clone()) {
                return self.select_discovery_channel(&other, cx);
            }
            return self.close_role_preview(cx);
        }
        match view.timeline.age {
            Some("guildTools.ageWarning") => {
                let Some(id) = view.sidebar.selected.clone() else { return };
                let guild = view.guild.id.clone();
                let remember = std::mem::take(&mut view.timeline.remember_age);
                view.timeline.age = None;
                self.acknowledge_channel_age(guild, id, remember);
                self.load_role_history(false, cx);
            }
            Some("guildTools.ageUnavailable") => {
                view.timeline.age = None;
                self.check_preview_age(cx);
            }
            _ => return,
        }
        cx.notify();
    }

    pub(crate) fn is_role_preview(&self) -> bool {
        self.guild_suggestions.role.is_some()
    }

    #[cfg(debug_assertions)]
    pub(crate) fn bench_navigation_role(&mut self, guild: String, viewer: i64) {
        if guild != "qa-guild" || viewer != 1 || !self.data().is_some_and(|d| d.session.base() == "http://127.0.0.1:9") {
            return;
        }
        self.realtime.snapshot_ready = true;
        self.realtime.error = None;
        self.realtime.status = crate::gateway::ConnectionStatus::Connected;
        let channels = [
            ("482", "tasarım", "text"),
            ("485", "duyurular", "announcement"),
            ("486", "kurallar", "rules"),
            ("483", "atölye", "voice"),
            ("484", "oyun-gecesi", "voice"),
        ].into_iter().map(|(id, name, kind)| Room {
            id: id.into(), name: name.into(), kind: kind.into(), view: true,
            send: kind == "text", connect: kind == "voice", read_history: true,
            permissions: u64::MAX.to_string(), locked: id == "483", is_nsfw: false,
            is_private: false, avatar_url: None, topic: (id == "482").then(|| "Tanışma ve sohbet".into()),
        }).collect();
        let channels = Book { groups: vec![Group { id: "481".into(), name: "Topluluk".into(), view: true, channels }] }
            .visible(|id| self.current_room(&guild, id));
        let mut sidebar = GuestSidebar::new();
        sidebar.selected = Some("482".into());
        sidebar.sync(&channels);
        self.guild_suggestions.role = Some(Guest {
            viewer,
            role: Some(Role { id: "901".into(), name: "Üye".into(),
                choices: vec![("901".into(), "Üye".into(), 0xa78bfa), ("902".into(), "Sanatçı".into(), 0x38bdf8)] }),
            guild: DiscoveryGuild { id: guild, name: "Jubbio Tasarım".into(), member_count: 1290, ..Default::default() },
            join_type: None, sidebar, channels, channel_request: None, unavailable: false,
            timeline: Self::bench_preview_timeline(),
        });
    }

    pub(crate) fn role_preview_locked(&self, id: &str) -> bool {
        self.guild_suggestions.role.as_ref().is_some_and(|v| {
            v.channels
                .iter()
                .any(|c| c.id == id && c.role.as_ref().is_some_and(|r| r.locked))
        })
    }

    pub(crate) fn preview_role_name(&self) -> Option<&str> {
        Some(&self.server_preview()?.role.as_ref()?.name)
    }

    pub(crate) fn role_preview_bar(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let state = self.server_preview()?.role.as_ref()?;
        let (_, _, color) = state.choices.iter().find(|(id, _, _)| id == &state.id)?;
        let status = crate::i18n::format("roleView.active", &[("name", self.preview_role_name()?)]);
        let mut select = crate::ui::Select::new("preview-role-select", Some(gpui::SharedString::from(state.id.clone())))
            .bare(crate::theme::alpha(Theme::accent_primary(), 0.1), Theme::accent_primary_text())
            .small().height(28.).placeholder(tr("roleView.change"));
        for (id, name, _) in &state.choices {
            select = select.option(id.clone(), if id == &state.id { status.clone() } else { name.clone() });
        }
        let this = cx.entity();
        let select = select.on_change(move |id, _, cx| {
            this.update(cx, |home, cx| home.change_preview_role(id.as_ref(), cx));
        });
        let role_color = if *color == 0 { Theme::accent_primary_text() } else { gpui::rgb(*color) };
        Some(div()
            .mx(px(8.)).mb(px(8.)).rounded(px(8.)).flex_none().px(px(16.)).py(px(6.))
            .flex().items_center().justify_center().gap(px(12.))
            .bg(Theme::accent_subtle())
            .child(icon(crate::ui::action_icons::PREVIEW, 16., Theme::accent_primary_text()))
            .child(div().size(px(10.)).flex_none().rounded_full().bg(role_color))
            .child(div().id("role-preview-status").min_w_0().max_w(gpui::relative(0.55)).ml(px(-14.)).flex().overflow_hidden()
                .simple_tooltip("role-preview-status-hint", status)
                .debug_selector(|| "role-preview-selector".into()).child(select)))
    }

    fn change_preview_role(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(view) = self.guild_suggestions.role.as_ref() else { return };
        if !self.role_available(&view.guild.id) || self.data().is_none_or(|d| d.me.id != view.viewer) {
            return self.close_role_preview(cx);
        }
        let Some(role) = self.guild_suggestions.role.as_mut().and_then(|v| v.role.as_mut()) else { return };
        let Some((next, name, _)) = role.choices.iter().find(|(choice, _, _)| choice == id && id != role.id) else { return };
        role.id.clone_from(next);
        role.name.clone_from(name);
        self.refresh_role_preview(None, true, cx);
    }

    pub(crate) fn close_role_preview(&mut self, cx: &mut Context<Self>) {
        // No server, user permission, history cursor or navigation entry
        // was overwritten. Dropping this local projection restores all four.
        self.guild_suggestions.role = None;
        cx.notify();
    }

    pub(crate) fn preview_guild_role(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        let Some(settings) = self.server_settings.as_ref().filter(|s| s.active == "roles") else {
            return;
        };
        let guild_id = &settings.guild_id;
        if !valid_id(&id) || !valid_id(guild_id) || !self.resolved_guild_access(guild_id).has(1 << 41) {
            return;
        }
        let mut choices = settings.roles.as_ref().and_then(|roles| roles.roles.as_ref()).into_iter()
            .flatten().filter(|role| valid_id(&role.id))
            .map(|role| (role.id.clone(), if role.name == "all" { "@all".to_owned() } else { role.name.clone() },
                (role.color & 0xffffff) as u32))
            .collect::<Vec<_>>();
        let name = if name == "all" { "@all".to_owned() } else { name };
        if !choices.iter().any(|(choice, _, _)| choice == &id) {
            choices.push((id.clone(), name.clone(), 0));
        }
        let Some(original) = self.data().and_then(|d| d.guilds.iter().find(|g| &g.id == guild_id)) else {
            return;
        };
        let Some(viewer) = self.data().map(|d| d.me.id).filter(|id| *id > 0) else { return };
        let guild = DiscoveryGuild {
            id: original.id.clone(),
            name: original.name.clone(),
            avatar_url: original.avatar_url.clone(),
            banner_url: original.banner_url.clone(),
            member_count: original.member_count.unwrap_or_default(),
            ..Default::default()
        };
        let mut sidebar = GuestSidebar::new();
        if self.channel_sidebar_guild().as_deref() == Some(guild_id.as_str()) {
            sidebar.selected = self.server.as_ref().and_then(|s| s.channel.clone());
        }
        self.close_server_settings(cx);
        self.guild_suggestions.role = Some(Guest {
            viewer,
            role: Some(Role { id, name, choices }),
            guild,
            join_type: None,
            sidebar,
            channels: Vec::new(),
            channel_request: None,
            unavailable: false,
            timeline: Timeline::default(),
        });
        self.refresh_role_preview(None, true, cx);
    }

    fn role_available(&self, guild: &str) -> bool {
        self.tools_online()
            && self.data().is_some_and(|d| d.guilds.iter().any(|g| g.id == guild))
            && self.resolved_guild_access(guild).has(1 << 41)
    }

    pub(super) fn refresh_role_preview(&mut self, guild: Option<&str>, invalidate: bool, cx: &mut Context<Self>) {
        let Some(view) = self.guild_suggestions.role.as_ref() else {
            return;
        };
        if guild.is_some_and(|id| id != view.guild.id) || (!invalidate && view.channel_request.is_some()) {
            return;
        }
        let online = self.role_available(&view.guild.id);
        let Some(view) = self.guild_suggestions.role.as_mut() else {
            return;
        };
        let Some(role) = &view.role else { return };
        if invalidate || !online {
            view.channel_request = None;
            view.unavailable = !online;
            view.channels.clear();
            view.sidebar.sync(&[]);
            view.timeline = Timeline::default();
            cx.notify();
        }
        if !online {
            return;
        }
        let token = next_request_epoch();
        view.channel_request = Some(token);
        let guild = view.guild.id.clone();
        let path = format!("/api/v1/guilds/{guild}/roles/{}/preview", role.id);
        self.run_in_background(
            move |api| api.silent_json_with_timeout::<Book>(Method::GET, &path, None, Some(REQUEST_TIMEOUT)),
            move |this, result, cx| {
                if !this
                    .guild_suggestions
                    .role
                    .as_ref()
                    .is_some_and(|v| v.channel_request == Some(token))
                {
                    return;
                }
                let visible = result
                    .ok()
                    .filter(|_| this.role_available(&guild))
                    .map(|book| book.visible(|id| this.current_room(&guild, id)));
                let Some(view) = this.guild_suggestions.role.as_mut() else {
                    return;
                };
                view.channel_request = None;
                view.unavailable = visible.is_none();
                view.channels = visible.unwrap_or_default();
                if !view
                    .channels
                    .iter()
                    .any(|c| Some(&c.id) == view.sidebar.selected.as_ref())
                {
                    view.sidebar.selected = view
                        .channels
                        .iter()
                        .find(|ch| ch.role.as_ref().is_some_and(|r| r.preferred() && r.read_history))
                        .or_else(|| view.channels.iter().find(|ch| ch.role.as_ref().is_some_and(Visible::preferred)))
                        .or_else(|| view.channels.first())
                        .map(|c| c.id.clone());
                    view.timeline = Timeline::default();
                }
                view.sidebar.sync(&view.channels);
                this.load_role_history(false, cx);
                cx.notify();
            },
            cx,
        );
    }

    pub(super) fn role_history_notice(&self) -> Option<&'static str> {
        let denied = Some("roleView.inactive");
        let Some(view) = &self.guild_suggestions.role else {
            return denied;
        };
        let Some(role) = view
            .channels
            .iter()
            .find(|c| Some(&c.id) == view.sidebar.selected.as_ref())
            .and_then(|c| c.role.as_ref())
        else {
            return denied;
        };
        if !self.role_available(&view.guild.id) || self.data().is_none_or(|d| d.me.id != view.viewer) {
            return Some("roleView.error");
        }
        if role.locked {
            return Some("roleView.locked");
        }
        if !role.read_history && (role.text() || role.forum() || role.voice()) && !role.row.is_nsfw {
            return Some("roleView.noHistory");
        }
        let Some(actual) = self.current_room(&view.guild.id, &role.row.id) else {
            return denied;
        };
        if actual.channel_type != role.row.channel_type || !self.room_mask(&view.guild.id, &actual, VIEW_CHANNEL) {
            return denied;
        }
        if (actual.is_nsfw || role.row.is_nsfw) && !self.preview_age_approved(&view.guild.id, &role.row.id) {
            return Some("guildTools.restricted");
        }
        if !role.text() && !role.forum() && !role.voice() && role.row.channel_type != "stream" {
            return denied;
        }
        if !role.read_history {
            return Some("roleView.noHistory");
        }
        if !self.room_history_preview_allowed(Some(&view.guild.id), &role.row.id) {
            return denied;
        }
        None
    }

    pub(super) fn load_role_history(&mut self, older: bool, cx: &mut Context<Self>) {
        let reason = self.role_history_notice();
        if reason == Some("guildTools.restricted") {
            return self.check_preview_age(cx);
        }
        let allowed = reason.is_none();
        let Some(view) = self.guild_suggestions.role.as_mut() else {
            return;
        };
        if !allowed {
            view.timeline = Timeline::default();
            return;
        }
        if view.timeline.request.is_some() {
            return;
        }
        let Some(id) = view.sidebar.selected.clone() else {
            return;
        };
        if view.channels.iter().find(|c| c.id == id).and_then(|c| c.role.as_ref()).is_some_and(Visible::forum) {
            return self.load_preview_forum(older, cx);
        }
        let before = if older { view.timeline.next_before.clone() } else { None };
        if older && before.is_none() {
            return;
        }
        let guild = view.guild.id.clone();
        let query = MessageQuery {
            before: before.clone(),
            ..MessageQuery::history_page()
        };
        let token = next_request_epoch();
        view.timeline.request = Some(token);
        view.timeline.failed = false;
        self.run_in_background(
            move |api| {
                api.list_messages(&guild, &id, &query)
                    .map(|page| project_history(page, &guild, &id))
            },
            move |this, response, cx| {
                let allowed = this.role_history_notice().is_none();
                let Some(view) = this
                    .guild_suggestions
                    .role
                    .as_mut()
                    .filter(|v| v.timeline.request == Some(token))
                else {
                    return;
                };
                view.timeline.request = None;
                match response {
                    Ok(page) if allowed => view.timeline.apply(page, before.as_deref()),
                    _ => {
                        view.timeline = Timeline {
                            failed: true,
                            ..Default::default()
                        }
                    }
                }
                cx.notify();
            },
            cx,
        );
    }
}

fn project_history(mut page: MessagesPage, guild: &str, id: &str) -> Page {
    page.messages.sort_by_cached_key(message_order_key);
    // No member interaction payloads, private commands, forwarded content,
    // attachment URLs, reactions or message controls enter the projection.
    let messages = page
        .messages
        .into_iter()
        .filter(|m| {
            m.channel_id == id
                && (m.guild_id.is_empty() || m.guild_id == guild)
                && !m.ephemeral
                && m.deleted_at.is_none()
                && m.forwarded_from.is_none()
        })
        .map(|m| {
            let author_id = message_author_id(&m).parse().unwrap_or_default();
            let author = m.author.unwrap_or_default();
            Message {
                id: m.id,
                author_id,
                username: author.username,
                display_name: author.display_name,
                avatar_url: author.avatar_url,
                content: m.content,
                created_at: m.created_at,
                edited_at: m.edited_at,
                is_bot: m.application_id.is_some() || m.message_type == "bot",
                has_attachments: !m.attachments.is_empty() || !m.sticker_items.is_empty(),
            }
        })
        .collect();
    Page {
        messages,
        has_more: page.page_info.has_next,
        next_before: (!page.page_info.next_cursor.is_empty()).then_some(page.page_info.next_cursor),
    }
}

#[cfg(test)]
#[test]
fn role_projection_requires_valid_masks_categories_and_distinct_supported_channels() {
    use serde_json::json;
    let row = |id: &str, kind: &str, mask: &str| json!({
        "id":id,"name":"room","type":kind,"permissions":mask,"view":true,
        "read_history":true,"send":true,"connect":true
    });
    let directory = serde_json::from_value::<Book>(json!({"groups":[
        {"id":"1","name":"hidden","view":false,"channels":[row("15","text","68608")]},
        {"id":"0","name":"public","view":false,"channels":[
            row("10","text","68608"),row("10","voice","1024"),row("11","text","bad"),
            row("12","app","+1024"),row("13","thread","1024"),row("14","text","0"),
            row("16","forum","1024"),row("17","voice","1049600")
        ]}
    ]})).unwrap();
    let result = directory.visible(|_| None);
    assert_eq!(result.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["10", "16", "17"]);
    let room = result[0].role.as_ref().unwrap();
    assert!(room.send && room.read_history && !room.connect);
    assert!(!result[1].role.as_ref().unwrap().read_history);
    assert!(result[2].role.as_ref().unwrap().connect);
    assert!(result.iter().all(|c| c.category_id.is_none()));
}
