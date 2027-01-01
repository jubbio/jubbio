//! The large centered user-profile modal (`components/app/ProfileModal.tsx`,
//! `jubbio-native/ui/profile_modal.slint` `ProfileModal`): a 736px two-column card shown over a
//! dark backdrop when the user clicks a person (the DM header avatar/name or the DM profile panel
//! avatar).
//!
//! Left column (main profile): banner (16:6) with the favorite / message / block action buttons at
//! the top-left, the overlapping 120px avatar with its presence badge, the custom-status bubble,
//! the name (+ owner crown / bot badge) and `@username`, the right-side action (edit for yourself,
//! a menu for a bot, the `FriendActionButtons` state machine otherwise, unblock when blocked), the
//! incoming-request banner, the badges grid, the "about me" bio card, the mutual-friends/servers
//! tabs with their list and the live activity card. Right column: linked accounts and their empty state.
//!
//! The identity is resolved from the open DM participant or synthesized from the friends / message
//! author / presence stores. Everything user-specific (badges, mutual friends/servers, connections,
//! the friend note, and the join/account dates when a server context provides a member detail) is
//! fetched into `ProfileModalState` when the modal opens, so it always belongs to the opened user
//! rather than to the open conversation.
mod note_state;
mod layout;
mod bot;
mod store;
mod note;
use std::time::Instant;
use crate::app_api::{AppApi, DMParticipant};
use crate::dm_profile::FriendState;
use crate::profile_theme::Palette;
use crate::home::HomeView;
use crate::input::{Edited, TextInput};
use crate::rest::connections::UserConnection;
use crate::rest::friends::MutualFriendItem;
use crate::rest::guilds::MutualGuildItem;
use crate::rest::badge::UserBadge;
use crate::theme::{alpha, tw, Theme};
use crate::ui::icon;
use crate::ui::menu::Quick;
use crate::ui::presence::centered_presence_badge;
use crate::ui::{GifHover, MenuEntry, SimpleTooltip};
use crate::menus::Owner;
use gpui::{
    div, img, point, prelude::*, px, AnyElement, Context,
    Entity, FontWeight, ObjectFit, Rgba, SharedString, Window,
};

/// Open/close + transient UI state of the profile modal. The identity it was opened for is
/// `user_id`; a late connections/guilds response for a different id is dropped.
pub struct ProfileModalState {
    pub user_id: i64,
    /// Resolved once at open so every section uses the same identity (React's `isBot`).
    pub is_bot: bool,
    /// Mutual tab: `true` = friends, `false` = servers.
    pub friends_tab: bool,
    pub bio_expanded: bool,
    pub history_expanded: bool,
    /// True until the connections fetch resolves; the right column shows skeleton rows meanwhile.
    pub connections_loading: bool,
    pub connections: Vec<UserConnection>,
    pub guilds_loading: bool,
    pub guilds: Vec<MutualGuildItem>,
    /// API total, which can exceed the returned list (React's `mutualGuildsCount`).
    pub guilds_count: i64,
    pub badges_loading: bool,
    pub badges: Vec<UserBadge>,
    pub mutual_loading: bool,
    pub mutual: Vec<MutualFriendItem>,
    pub mutual_count: i64,
    /// Each open instance owns its request lifecycle, draft and disclosure animation.
    instance: u64,
    note: note_state::NoteEditor,
    note_cache_revision: Option<u64>,
    guild_id: Option<String>,
    pub note_input: Option<Entity<TextInput>>,
    /// Scroll handles for the modal's scrollable regions (thin overlay scrollbar).
    pub left_scroll: gpui::ScrollHandle,
    pub mutual_scroll: gpui::ScrollHandle,
    pub connections_scroll: gpui::ScrollHandle,
    /// The connection whose name was just copied (a check shows for two seconds).
    pub copied: Option<String>,
    /// Join / account dates (`get_guild_member_detail`). React only receives these from a server
    /// context, so they stay `None` when the modal opens from the friends/DM pages.
    pub guild_joined_at: Option<String>,
    pub account_created_at: Option<String>,
}

/// Provider disc colour + glyph colour for a known connection kind (`connectionIcons` in the web).
/// Returns `None` for an unknown provider so the row falls back to a letter disc.
fn connection_style(kind: &str) -> Option<(Rgba, Rgba)> {
    let hex = |rgb: u32| -> Rgba { gpui::rgb(rgb) };
    Some(match kind {
        "spotify" => (hex(0x1DB954), tw::white()),
        "github" => (tw::white(), hex(0x333333)),
        "twitch" => (hex(0x9146FF), tw::white()),
        "steam" => (hex(0x171a21), tw::white()),
        "xbox" => (hex(0x107C10), tw::white()),
        "epicgames" => (hex(0x2a2a2a), tw::white()),
        "kick" => (tw::black(), hex(0x53FC18)),
        "battlenet" => (hex(0x148EFF), tw::white()),
        "roblox" => (hex(0xE2231A), tw::white()),
        _ => return None,
    })
}

/// A `#rrggbb` banner value (React `resolveBannerColor` handles hex banners).
fn hex_color(value: &str) -> Option<Rgba> {
    let digits = value.trim().trim_start_matches('#');
    (digits.len() == 6).then(|| u32::from_str_radix(digits, 16).ok()).flatten().map(gpui::rgb)
}

/// The two ends of a banner preset (`bannerPresets.ts`). A solid preset returns the same colour
/// twice; `None` falls back to the lime gradient. `night`'s middle stop is dropped (two-stop
/// gradient), which is visually close at banner size.
pub(crate) fn banner_colors(value: &str) -> Option<(Rgba, Rgba)> {
    if let Some(color) = hex_color(value) {
        return Some((color, color));
    }
    let stops = crate::user_settings_profile::banner_fill(value)?;
    Some((*stops.first()?, *stops.last()?))
}

/// "9 Kas 2024" — React `toLocaleDateString(language, {day:'numeric', month:'short', year:'numeric'})`.
fn short_date(value: &str) -> Option<String> {
    let parsed = chrono::DateTime::parse_from_rfc3339(value).ok()?;
    let local = parsed.with_timezone(&chrono::Local).date_naive();
    use chrono::Datelike;
    Some(crate::dates::label(crate::dates::Ymd { y: local.year(), m: local.month(), d: local.day() }, crate::dates::DateStyle::Medium))
}

/// SVG path for a known connection kind (icons bundled under `icons/connections/`).
fn connection_icon(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "spotify" => "icons/connections/spotify.svg",
        "github" => "icons/connections/github.svg",
        "twitch" => "icons/connections/twitch.svg",
        "steam" => "icons/connections/steam.svg",
        "xbox" => "icons/connections/xbox.svg",
        "epicgames" => "icons/connections/epicgames.svg",
        "kick" => "icons/connections/kick.svg",
        "battlenet" => "icons/connections/battlenet.svg",
        "roblox" => "icons/connections/roblox.svg",
        _ => return None,
    })
}

impl HomeView {
    /// Opens the profile modal for the open DM's participant, resets its UI state and fetches the
    /// connections + mutual guilds for the right column. A no-op when there is no one-to-one DM
    /// participant to show.
    pub(crate) fn open_profile_modal(&mut self, cx: &mut Context<Self>) {
        let Some((person, is_self)) = self.data().and_then(|data| {
            let index = self.dm.as_ref()?.index;
            let dm = data.dms.get(index)?;
            let person = dm.participant.as_ref().filter(|_| !dm.is_group)?.clone();
            let is_self = data.me.id == person.user_id;
            Some((person, is_self))
        }) else {
            return;
        };
        let user_id = person.user_id;
        let is_bot = person.is_bot == Some(true);
        self.open_profile_modal_for(user_id, is_bot, is_self, cx);
    }

    /// Opens the profile modal for a specific user id (e.g. the friends page's right-click "show
    /// profile"), independent of any open DM. `is_self` suppresses the connections/guilds fetch, as
    /// the DM path does. Mirrors `open_profile_modal`'s state setup and background load.
    /// The server member row the open guild already knows, including join/account dates that the
    /// web passes straight into `ProfileModal` as props.
    fn current_server_member(&self, user_id: i64) -> Option<crate::server::Member> {
        let server = self.server.as_ref()?;
        let crate::home::Fetch::Ready(lines) = &server.members else { return None; };
        lines.iter().find_map(|line| match line {
            crate::server::Line::Member(member) if member.user_id == user_id => Some(member.clone()),
            _ => None,
        })
    }

    pub(crate) fn open_profile_modal_for(&mut self, user_id: i64, is_bot: bool, is_self: bool, cx: &mut Context<Self>) {
        if self.data().is_none() { return; }
        let is_bot = is_bot || self.participant_from_any(user_id).is_some_and(|person| person.is_bot == Some(true));
        // React gets the join/account dates as props from the server member/voice surfaces; the
        // native equivalent is a member-detail fetch, which only has a guild while a server is open.
        let guild_id = match self.active_route() {
            crate::navigation::Route::Guild(id, _) | crate::navigation::Route::GuildOrientation(id, _) => Some(id),
            _ => None,
        };
        // React resolves `userType` from the friend stores; the modal only needs "is a friend".
        // A blocked row is not a friend for note/friend-action purposes.
        let is_friend = self.data().is_some_and(|data| {
            data.friends.iter().any(|friend| friend.friend_id == user_id && !friend.is_blocked)
        });
        // React passes `targetUserIdForMutual` only for a visible non-blocked user; a blocked
        // profile renders without badges / mutuals / connections.
        // React's own-profile menu shows the user's badges, so the modal asks for them for self too.
        let blocked = self.profile_blocked(user_id);
        let want_data = !is_self && !blocked;
        let want_note = is_friend && !is_self && !blocked;
        let member = self.current_server_member(user_id);
        let (member_joined, member_created) = member
            .map(|member| (member.joined_at, member.account_created_at))
            .unwrap_or((None, None));
        static NEXT_INSTANCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let instance = NEXT_INSTANCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let note_input = want_data.then(|| self.pm_note_input(user_id, instance, cx));
        self.profile_modal = Some(ProfileModalState {
            user_id,
            is_bot,
            friends_tab: !is_bot,
            bio_expanded: false,
            history_expanded: false,
            connections_loading: !blocked,
            connections: Vec::new(),
            guilds_loading: want_data,
            guilds: Vec::new(),
            guilds_count: 0,
            badges_loading: !blocked,
            badges: Vec::new(),
            mutual_loading: want_data && !is_bot,
            mutual: Vec::new(),
            mutual_count: 0,
            instance,
            note: note_state::NoteEditor::new(want_note),
            note_cache_revision: None,
            guild_id: guild_id.clone(),
            note_input,
            left_scroll: gpui::ScrollHandle::new(),
            mutual_scroll: gpui::ScrollHandle::new(),
            connections_scroll: gpui::ScrollHandle::new(),
            copied: None,
            guild_joined_at: member_joined,
            account_created_at: member_created,
        });
        let mut sections = Vec::new();
        if !blocked {
            sections.extend([crate::profile_store::Section::Badges, crate::profile_store::Section::Connections]);
        }
        if want_data {
            sections.push(crate::profile_store::Section::Guilds);
            if !is_bot { sections.push(crate::profile_store::Section::Friends); }
            if want_note { sections.push(crate::profile_store::Section::Note); }
        }
        if let Some(guild) = guild_id { sections.push(crate::profile_store::Section::MemberDetails(guild)); }
        self.ensure_profile_sections(user_id, sections, cx);
    }

    /// Closes the profile modal.
    pub(crate) fn close_profile_modal(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.profile_modal.as_ref().map(|s| s.user_id) { self.forget_profile_card(id); }
        if self.profile_modal.is_some() {
            self.profile_modal = None;
            cx.notify();
        }
    }

    /// Live presence for a user from the socket store, used as a fallback when a source carries no
    /// presence of its own (friend rows do; message authors and DM participants-without-presence
    /// do not).
    fn presence_from_store(&self, user_id: i64) -> Option<crate::app_api::Presence> {
        self.stores
            .presence
            .get(&user_id.to_string())
            .and_then(|row| serde_json::from_value(row.clone()).ok())
    }

    /// Builds a `DMParticipant` from the friends list. Presence falls back to the socket store.
    fn participant_from_friend(&self, user_id: i64) -> Option<DMParticipant> {
        let friend = self.data()?.friends.iter().find(|f| f.friend_id == user_id)?.clone();
        let meta = &friend.friend_metadata;
        Some(DMParticipant {
            staff_badge: None,
            is_bot: None,
            application_id: None,
            user_id,
            username: meta.username.clone(),
            display_name: meta.display_name.clone(),
            avatar_url: meta.avatar_url.clone(),
            banner_url: meta.banner_url.clone(),
            profile_theme: meta.profile_theme.clone(),
            bio: meta.bio.clone(),
            pronouns: meta.pronouns.clone(),
            muted_until: None,
            last_read_message_id: None,
            allow_direct_messages: meta.allow_direct_messages.clone(),
            is_blocked: Some(friend.is_blocked),
            is_blocked_by: Some(friend.is_blocked_by),
            is_blocked_by_me: Some(friend.is_blocked),
            is_blocking_me: Some(friend.is_blocked_by),
            presence: friend.presence.clone().or_else(|| self.presence_from_store(user_id)),
            custom_status: friend.custom_status.clone(),
        })
    }

    /// Finds a message author (`UserMeta`) with this id in the open channel or DM. `UserMeta` has
    /// only id/username/display_name/avatar/color, so banner/bio/theme stay empty — the modal still
    /// shows the header, and the connections/guilds fetch fills the right column by id.
    fn author_meta(&self, user_id: i64) -> Option<crate::app_api::UserMeta> {
        let from = |rows: &[crate::app_api::Message]| -> Option<crate::app_api::UserMeta> {
            rows.iter()
                .filter_map(|m| m.author.as_ref())
                .find(|a| a.id == user_id)
                .cloned()
        };
        let server_hit = self.server.as_ref().and_then(|state| match &state.messages {
            crate::home::Fetch::Ready(rows) => from(rows),
            _ => None,
        });
        server_hit.or_else(|| {
            self.dm.as_ref().and_then(|state| match &state.messages {
                crate::home::Fetch::Ready(rows) => from(rows),
                _ => None,
            })
        })
    }

    /// Builds a `DMParticipant` from a message author's `UserMeta`.
    fn participant_from_author(&self, user_id: i64) -> Option<DMParticipant> {
        let meta = self.author_meta(user_id)?;
        Some(DMParticipant {
            staff_badge: None,
            is_bot: None,
            application_id: None,
            user_id,
            username: meta.username.clone(),
            display_name: meta.display_name.clone().unwrap_or_default(),
            avatar_url: meta.avatar_url.clone(),
            banner_url: None,
            profile_theme: None,
            bio: None,
            pronouns: None,
            muted_until: None,
            last_read_message_id: None,
            allow_direct_messages: None,
            is_blocked: Some(false),
            is_blocked_by: Some(false),
            is_blocked_by_me: Some(self.stores.blocked_users.contains_key(&user_id.to_string())),
            is_blocking_me: Some(false),
            presence: self.presence_from_store(user_id),
            custom_status: None,
        })
    }

    /// Builds a minimal `DMParticipant` for a user only known to the presence/users store (no
    /// friend row, no visible message author). Name falls back to the users store when present.
    fn participant_from_store(&self, user_id: i64) -> Option<DMParticipant> {
        let key = user_id.to_string();
        let user = self.stores.users.get(&key);
        let presence = self.presence_from_store(user_id);
        // Only synthesize if we know *something* about the user, so an unknown id does not open a
        // blank modal.
        if user.is_none() && presence.is_none() {
            return None;
        }
        let str_field = |keys: &[&str]| -> String {
            user.and_then(|u| keys.iter().filter_map(|k| u[*k].as_str()).find(|s| !s.is_empty()))
                .unwrap_or_default()
                .to_owned()
        };
        Some(DMParticipant {
            staff_badge: None,
            is_bot: None,
            application_id: None,
            user_id,
            username: str_field(&["username"]),
            display_name: str_field(&["display_name", "username"]),
            avatar_url: user.and_then(|u| u["avatar_url"].as_str().filter(|s| !s.is_empty()).map(str::to_owned)),
            banner_url: None,
            profile_theme: None,
            bio: None,
            pronouns: user.and_then(|u| u["pronouns"].as_str().map(str::to_owned)),
            muted_until: None,
            last_read_message_id: None,
            allow_direct_messages: None,
            is_blocked: Some(false),
            is_blocked_by: Some(false),
            is_blocked_by_me: Some(self.stores.blocked_users.contains_key(&key)),
            is_blocking_me: Some(false),
            presence,
            custom_status: None,
        })
    }

    /// Resolve from all account data, then overlay explicit fields from the live user store.
    /// The selected conversation does not constrain which user's profile can be opened.
    pub(crate) fn participant_from_any(&self, user_id: i64) -> Option<DMParticipant> {
        let own = self.data().map(|data| &data.me).filter(|me| me.id == user_id).map(|me| DMParticipant {
            user_id, username: me.username.clone(), display_name: me.display_name.clone().unwrap_or_else(|| me.username.clone()),
            avatar_url: me.avatar_url.clone(), banner_url: me.banner_url.clone(), profile_theme: me.profile_theme.clone(),
            bio: me.bio.clone(), pronouns: me.pronouns.clone(), custom_status: self.self_custom_status(), ..Default::default()
        });
        let peers: Vec<&DMParticipant> = self.data().map(|data| data.dms.iter()
            .flat_map(|dm| dm.participant.iter().chain(dm.participants.iter()))
            .filter(|person| person.user_id == user_id).collect()).unwrap_or_default();
        let member = self.server_member_identity(user_id);
        let detail = match self.active_route() {
            crate::navigation::Route::Guild(guild, _) | crate::navigation::Route::GuildOrientation(guild, _) => self.stores.profiles.users.get(&user_id)
                .and_then(|profile| profile.member_details.get(&guild)),
            _ => None,
        };
        let mut person = own.or_else(|| self.participant_from_friend(user_id))
            .or_else(|| peers.first().map(|person| (*person).clone()))
            .or_else(|| self.participant_from_store(user_id))
            .or_else(|| self.participant_from_author(user_id))
            .or_else(|| self.group_member_identity(user_id))
            .or_else(|| member.clone())
            .or_else(|| detail.map(|_| DMParticipant { user_id, ..Default::default() }))?;
        for peer in peers { crate::profile_store::fill_identity(&mut person, peer); }
        if let Some(group) = self.group_member_identity(user_id) {
            crate::profile_store::fill_identity(&mut person, &group);
        }
        if let Some(member) = member { crate::profile_store::fill_identity(&mut person, &member); }
        if let Some(detail) = self.dm.as_ref().and_then(|dm| dm.group_members.as_ref())
            .and_then(|group| self.stores.profiles.users.get(&user_id)?.group_member_details.get(&group.channel))
        {
            crate::profile_store::overlay_identity(&mut person, detail);
        }
        if person.username.is_empty() || person.display_name.is_empty() || person.avatar_url.is_none() {
            if let Some(author) = self.participant_from_author(user_id) { crate::profile_store::fill_identity(&mut person, &author); }
        }
        if let Some(detail) = detail {
            crate::profile_store::overlay_identity(&mut person, detail);
            if let Some(mut presence) = detail.get("presence")
                .and_then(|value| serde_json::from_value::<crate::app_api::Presence>(value.clone()).ok())
            {
                presence.mobile_online = presence.mobile_online.or(person.presence.as_ref().and_then(|p| p.mobile_online));
                person.presence = Some(presence);
            }
        }
        if let Some(user) = self.stores.users.get(&user_id.to_string()) {
            crate::profile_store::overlay_identity(&mut person, user);
        }
        // The local account can be newer than the cached member detail. Guild overrides win.
        let server_profile = detail.and_then(|row| row.get("server_profile"));
        if let Some(value) = server_profile.and_then(|p| p["pronouns"].as_str()).filter(|s| !s.is_empty()) {
            person.pronouns = Some(value.to_owned());
        } else if let Some(me) = self.data().map(|data| &data.me).filter(|me| me.id == user_id) {
            person.pronouns.clone_from(&me.pronouns);
        }
        if let Some(banner) = server_profile.and_then(|p| p["banner_url"].as_str()).filter(|s| !s.is_empty()) {
            person.banner_url = Some(banner.to_owned());
        } else if let Some(me) = self.data().map(|data| &data.me).filter(|me| me.id == user_id) {
            person.banner_url.clone_from(&me.banner_url);
        }
        if let Some(theme) = server_profile.and_then(|p| p["profile_theme"].as_str()) {
            person.profile_theme = Some(theme.to_owned());
        }
        if let Some(presence) = self.presence_from_store(user_id) { person.presence = Some(presence); }
        if let Some(presence) = self.stores.presence.get(&user_id.to_string()) {
            if let Some(custom) = presence.get("custom_status").or_else(|| presence.get("customStatus")) {
                person.custom_status = (!custom.is_null()).then(|| custom.clone());
            }
        }
        Some(person)
    }

    /// The profile-modal overlay layer: `None` when closed, otherwise a dark full-screen backdrop
    /// (dismiss on press) centering the 736px card. Rendered on top of everything via `deferred`
    /// with a priority above the dialogs/menus.
    pub(crate) fn profile_modal_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        // React caps the card at `max-h-[85vh]`.
        let max_h = window.viewport_size().height * 0.85;
        let user_id = self.profile_modal.as_ref()?.user_id;
        // The participant + friendship + self flag. Preferred source is the open DM (keeps the DM
        // header path identical), otherwise synthesize a `DMParticipant` from any source that knows
        // this user (friends, open channel/DM message authors, server members, presence store), so
        // the modal opens from every entry point the way React's `ProfileModal` does.
        let mut person = self.participant_from_any(user_id)?;
        if self.profile_modal.as_ref()?.is_bot { person.is_bot = Some(true); }
        let bot_scope = self.profile_modal.as_ref()?.guild_id.clone();
        let is_self = self.data().is_some_and(|data| data.me.id == user_id);
        let member = self.current_server_member(user_id);
        let server_owner = member.as_ref().is_some_and(|member| member.owner);
        let member_dates = member.as_ref().map(|member| (member.joined_at.clone(), member.account_created_at.clone()));
        if let Some((joined, created)) = member_dates {
            if let Some(state) = self.profile_modal.as_mut() {
                if state.guild_joined_at.is_none() { state.guild_joined_at = joined; }
                if state.account_created_at.is_none() { state.account_created_at = created; }
            }
        }
        let owner = server_owner || self.data().is_some_and(|data| data.dms.iter().any(|dm| !dm.is_group && dm.participant.as_ref().is_some_and(|p| p.user_id == user_id) && dm.owner_id == Some(user_id)));
        let palette = Palette::new(person.profile_theme.as_deref());
        let friend = self.dm_friend_state(&person);
        let effects = crate::profile_effects::visible(if friend.is_blocked || person.is_bot == Some(true) { 0 } else { user_id });

        // Slint `Dialog` (non plain): a 1px gradient ring around a 15px translucent surface; the
        // left column is the themed frame (3px pad, 12px inner corner) or plain, the right column
        // sits on the card in `surface-base/30`. GPUI's rounded `overflow_hidden` does not clip a
        // child's own painted background or image to the outer corners, so every element that
        // paints to a card corner carries that corner's radius itself.
        let themed = palette.themed;
        let pad = if themed { 3.0 } else { 0.0 };
        let banner_radius = if themed { 12.0 } else { 15.0 };
        let layout = layout::ProfileLayout::fit(f32::from(window.viewport_size().width));
        let left_width = (layout.column - pad * 2.0).max(1.0);
        let sections = self.profile_sections(
            &person,
            &palette.at(0.60),
            crate::profile_suggestions::ProfileSurface::Modal,
            cx,
        );
        let banner = self.pm_banner(&person, &palette, is_self, &friend, banner_radius, left_width, layout.stacked, sections.last_seen, cx);
        let name_block = self.pm_name_block(&person, &palette.at(0.38), owner, is_self, &friend, cx);
        let badges = self.pm_badges(&palette.at(0.52), cx);
        let sharing_allowed = self.profile_card_allowed(&person);
        let trophies = (sharing_allowed && person.is_bot != Some(true))
            .then(|| self.member_trophies(bot_scope.as_deref(), person.user_id, "modal", &palette.at(0.55)))
            .flatten().map(|row| div().px(px(20.)).pb(px(12.)).child(row));
        let voice_app = bot_scope.as_deref()
            .filter(|_| sharing_allowed && person.is_bot != Some(true))
            .and_then(|guild| self.voice_profile_app(guild, &person.user_id.to_string(), cx))
            .map(|row| div().px(px(20.0)).pb(px(12.0)).child(row));
        let activity = self.activity_of(person.user_id).filter(|_| sharing_allowed).map(|activity| {
            div().px(px(20.0)).pb(px(12.0)).child(self.activity_card("profile-modal", &activity, cx))
        });
        let bio = person
            .bio
            .as_deref()
            .filter(|b| !b.trim().is_empty())
            .map(|b| self.pm_bio(b, &palette.at(0.62), cx));
        // Sample the note editor / dates at their own gradient position (React's ProfileThemeSurface
        // recolours each element from the colour behind it).
        let note = self.pm_note_editor(&palette.at(0.72), window, cx);
        let dates = self.pm_dates(&palette.at(0.78), sections.created);
        let tabs = (!is_self).then(|| self.pm_mutual_tabs(&palette.at(0.82), cx));

        let left_handle = self.profile_modal.as_ref().map(|s| s.left_scroll.clone()).unwrap_or_default();
        // Give the scrollport an explicit content width. Narrow windows scroll
        // the profile and the linked accounts together, as on the web.
        let content = div().w(px(left_width)).flex_none().flex().flex_col()
            .child(banner)
            .child(name_block)
            .children(self.bot_profile_panel(&person, bot_scope, "modal", &palette.at(0.5), cx))
            .children(badges)
            .children(trophies)
            .children(voice_app)
            .children(activity)
            .children(sections.showcase.map(|card| div().px(px(20.0)).pb(px(12.0)).child(card)))
            .children(bio.map(|b| div().px(px(20.0)).pb(px(12.0)).child(b)))
            .children(note)
            .children(dates)
            .children(tabs);
        let left_scroll = if layout.stacked {
            content.into_any_element()
        } else {
            div().flex_1().min_h_0().flex().flex_col()
                .child(div().id("pm-left-scroll").flex_1().min_h_0().overflow_y_scroll()
                    .track_scroll(&left_handle).child(content))
                .into_any_element()
        };

        let inner_radius = if themed { 12.0 } else { 15.0 };
        let left_inner = div()
            .when(layout.stacked, |d| d.flex_none())
            .when(!layout.stacked, |d| d.flex_1().min_h_0())
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded_tl(px(inner_radius))
            .when(layout.stacked, |d| d.rounded_tr(px(inner_radius)))
            .when(!layout.stacked, |d| d.rounded_bl(px(inner_radius)))
            .when(themed, |d| {
                d.bg(gpui::linear_gradient(
                    180.0,
                    gpui::linear_color_stop(palette.top, 0.0),
                    gpui::linear_color_stop(palette.bottom, 1.0),
                ))
            })
            .child(left_scroll);
        let left = div()
            .w(px(layout.column))
            .flex_none()
            .flex()
            .flex_col()
            .p(px(pad))
            .rounded_tl(px(15.0))
            .when(layout.stacked, |d| d.rounded_tr(px(15.)))
            .when(!layout.stacked, |d| d.rounded_bl(px(15.)))
            .when(themed, |d| {
                d.bg(gpui::linear_gradient(
                    180.0,
                    gpui::linear_color_stop(palette.top, 0.0),
                    gpui::linear_color_stop(palette.bottom, 1.0),
                ))
            })
            .child(left_inner)
            .relative()
            .children(crate::profile_effects::opening(
                effects, user_id, "modal", 0,
                gpui::Corners {
                    top_left: px(inner_radius),
                    top_right: px(if layout.stacked { inner_radius } else { 0. }),
                    bottom_left: px(if layout.stacked { 0. } else { inner_radius }),
                    bottom_right: px(0.),
                },
            ));

        // Right column (activity / connections). Its own root rounds the two right corners.
        let right = self.pm_right_column(sections.sites, layout, cx);

        // The shared `Dialog` (gradient ring, surface, close button, scrim). It dismisses on a
        // whole click: opening the modal from a menu item must not close it with that same press.
        let row = div().relative().w_full().max_h(max_h).flex();
        let row = if layout.stacked {
            row.id("pm-left-scroll").flex_col().overflow_y_scroll().track_scroll(&left_handle)
                .child(left).child(right).into_any_element()
        } else {
            row.child(left).child(right).into_any_element()
        };
        Some(
            crate::ui::dialog::Dialog::new("profile-modal")
                .max_width(layout.outer)
                .priority(200)
                .dismiss_on_click()
                .on_dismiss({
                    let view = cx.entity();
                    move |_, cx| view.update(cx, |this, cx| this.close_profile_modal(cx))
                })
                .child(row)
                .into_any_element(),
        )
    }

    /// A member's account date takes precedence over the public profile card.
    fn pm_dates(&self, palette: &Palette, card_date: Option<String>) -> Option<AnyElement> {
        let state = self.profile_modal.as_ref()?;
        if self.profile_blocked(state.user_id) {
            return None;
        }
        let (joined, created) = if state.guild_id.is_some() {
            (
                state.guild_joined_at.as_deref().and_then(short_date),
                state.account_created_at.as_deref().and_then(Self::profile_account_date).or(card_date),
            )
        } else {
            (None, card_date)
        };
        if joined.is_none() && created.is_none() {
            return None;
        }
        let paired = joined.is_some() && created.is_some();
        let entry = |id: &'static str, label: &'static str, date: String| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .flex_1()
                .min_w_0()
                .flex()
                .when(paired, |d| d.flex_col().gap(px(4.0)))
                .when(!paired, |d| d.flex_wrap().items_center().justify_between().gap_x(px(12.0)).gap_y(px(4.0)))
                .child(div().min_w_0().whitespace_normal().text_color(palette.tertiary()).child(crate::i18n::tr(label)))
                .child(div().flex_none().text_color(palette.secondary())
                    .font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM))).child(date))
        };
        Some(
            div()
                .mx(px(20.0))
                .pb(px(12.0))
                .pt(px(12.0))
                .border_t_1()
                .border_color(palette.line_soft)
                .flex_none()
                .flex()
                .items_end()
                .gap(px(16.0))
                .text_size(px(12.0))
                .line_height(px(16.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .children(joined.map(|date| entry("pm-join-date", "profileModal.serverJoin", date)))
                .children(created.map(|date| entry("pm-created-date", "profileModal.accountCreation", date)))
                .into_any_element(),
        )
    }

    /// Banner (16:6) + the top-left action buttons + the overlapping 120px avatar + custom status.
    fn pm_banner(
        &mut self,
        person: &DMParticipant,
        palette: &Palette,
        is_self: bool,
        friend: &FriendState,
        radius: f32,
        width: f32,
        stacked: bool,
        last_seen: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = if person.display_name.is_empty() { person.username.clone() } else { person.display_name.clone() };
        let name = if name.trim().is_empty() { crate::i18n::tr("profileModal.user").to_owned() } else { name };
        // Live presence overrides the snapshot. React maps invisible to offline and streaming /
        // mobile to online before choosing the badge colour.
        let store_presence = self.presence_from_store(person.user_id);
        let status = store_presence
            .as_ref()
            .map(|p| p.status.clone())
            .or_else(|| person.presence.as_ref().map(|p| p.status.clone()));
        let presence = match status.as_deref() {
            Some("online") | Some("streaming") | Some("mobile") => 1,
            Some("idle") => 2,
            Some("dnd") => 3,
            _ => 0,
        };
        let mobile = store_presence.as_ref().and_then(|p| p.mobile_online).unwrap_or(false)
            || person.presence.as_ref().is_some_and(|p| p.mobile_online == Some(true));

        // Banner image, else a preset/hex colour, else the gradient fallback (16:6 of the 445px
        // column ≈ 167px tall). React only treats `http…` values as images.
        let banner_value = person.banner_url.as_deref().filter(|url| !url.is_empty());
        let banner_image = banner_value
            .filter(|url| url.starts_with("http"))
            .and_then(|url| self.images.get_cover_playing(url, width as u32, (width * 6.0 / 16.0).round() as u32, true, cx));
        // `w_full`: the banner children are all absolutely positioned, so it must be given a width
        // explicitly or it collapses (the panel's narrow-banner bug applies here too).
        // Top-left corner follows the card's 16px radius (the banner is the card's top-left edge).
        let mut strip = div().relative().w_full().h(px(width * 6.0 / 16.0)).flex_none().overflow_hidden().rounded_tl(px(radius))
            .when(stacked, |d| d.rounded_tr(px(radius)));
        strip = match banner_image {
            // Round the image's own top-left corner too: GPUI's parent `overflow_hidden` does not
            // reliably clip an absolutely-positioned `img` to the corner radius, so the banner
            // image showed a square top-left corner past the card's 16px radius (user report).
            Some(picture) => strip.child(
                crate::media::picture(picture, "profile-modal-banner").absolute().inset_0().size_full().object_fit(ObjectFit::Cover).rounded_tl(px(radius))
                    .when(stacked, |d| d.rounded_tr(px(radius))),
            ),
            None => {
                let (from, to) = banner_value
                    .and_then(banner_colors)
                    .unwrap_or((alpha(tw::lime_400(), 0.15), Theme::surface_base()));
                strip.bg(gpui::linear_gradient(
                    135.0,
                    gpui::linear_color_stop(from, 0.0),
                    gpui::linear_color_stop(to, 1.0),
                ))
            }
        };
        // The darkening overlay is also absolutely positioned, so it must round its own top-left
        // corner too or it paints a square corner over the rounded banner image.
        strip = strip.child(div().absolute().inset_0().rounded_tl(px(radius))
            .when(stacked, |d| d.rounded_tr(px(radius))).bg(gpui::linear_gradient(
            180.0,
            gpui::linear_color_stop(alpha(tw::black(), 0.1), 0.0),
            gpui::linear_color_stop(alpha(tw::black(), 0.0), 1.0),
        )));

        // Top-left banner action buttons: favorite (friend only, inert here), message, block.
        let mut actions = div().absolute().left(px(10.0)).top(px(10.0)).flex().gap(px(4.0));
        let action_btn = |id: &'static str, svg: &'static str, active: bool| {
            div()
                .id(id)
                .size(px(28.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.0))
                .border_1()
                .border_color(alpha(tw::white(), 0.2))
                .bg(alpha(tw::black(), 0.4))
                .cursor_pointer()
                .hover(|s| s.bg(alpha(tw::black(), 0.6)))
                .child(icon(svg, 14.0, if active { tw::amber_400() } else { alpha(tw::white(), 0.8) }))
        };
        if !is_self && friend.is_friend {
            let id = person.user_id;
            let favorite = self.friend_is_favorite(id);
            let favorite_tip = crate::i18n::tr(if favorite { "profileModal.removeFromFavorites" } else { "profileModal.addToFavorites" });
            actions = actions.child(
                action_btn("pm-fav", "icons/solar-star-bold-duotone.svg", favorite)
                    .simple_tooltip("pm-fav-tip", favorite_tip)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.friends_action("favorite", &id.to_string(), cx);
                    })),
            );
            // React hides the message button when DMs are disabled and no channel exists.
            if person.is_bot != Some(true) && self.friend_can_open(id) {
                actions = actions.child(
                    action_btn("pm-msg", "icons/solar-chat-round-dots-bold-duotone.svg", false)
                        .simple_tooltip("pm-msg-tip", crate::i18n::tr("profileModal.sendMessage"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.close_profile_modal(cx);
                            this.open_dm_with(id, cx);
                        })),
                );
            }
        }
        if !is_self && !friend.is_blocked {
            let id = person.user_id;
            actions = actions.child(
                action_btn("pm-block", "icons/solar-forbidden-bold-duotone.svg", false)
                    .simple_tooltip("pm-block-tip", crate::i18n::tr("profileModal.block"))
                    // React keeps the profile open under the shared confirm dialog.
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.dm_confirm(crate::friends::Confirm::Block, id, cx);
                    })),
            );
        }
        strip = strip.child(actions);

        // Avatar: 120px disc, ring-coloured by presence, overlapping the banner by -60px, opened to
        // the modal already — clicking it does nothing further.
        // Avatar: 112px image inside a 120px disc (4px presence ring). React drops the 6px
        // `border-subtle` frame on themed surfaces, so the image fills the disc there; unthemed
        // avatars keep the 100px image + border. The old 100px image on a themed avatar left a
        // white `surface-raised` ring between the image and the presence ring (user report).
        let effects = crate::profile_effects::visible(if friend.is_blocked || person.is_bot == Some(true) { 0 } else { person.user_id });
        let decorated = effects.0[1].is_some();
        let face_size = if palette.themed || decorated { 112.0 } else { 100.0 };
        let face = self.avatar_animated(person.avatar_url.as_deref(), &name, face_size, 24.0, cx);
        let ring = match presence {
            1 => tw::green_500(),
            2 => tw::yellow_500(),
            3 => tw::red_500(),
            _ => alpha(palette.raised, 0.95),
        };
        let avatar = div().relative().min_h(px(if decorated { 80. } else { 72. })).flex_none().child(
            div()
                .absolute()
                .left(px(if decorated { 32. } else { 16. }))
                .top(px(-60.0))
                .size(px(120.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(if decorated { palette.raised } else { ring })
                .shadow(vec![gpui::BoxShadow {
                    color: alpha(tw::black(), 0.3).into(),
                    offset: point(px(0.0), px(10.0)),
                    blur_radius: px(20.0),
                    spread_radius: px(0.0),
                }])
                .child(
                    div()
                        .size(px(112.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(if palette.themed { palette.raised } else { Theme::border_subtle() })
                        .child(div().size(px(face_size)).rounded_full().overflow_hidden().flex().items_center().justify_center().bg(palette.raised).child(face)),
                )
                .when(decorated, |slot| slot.child(
                    div().absolute().left(px(4.)).top(px(4.)).size(px(112.))
                        .children(crate::profile_effects::frame(effects, 112., true))
                ))
                .when(!friend.is_blocked, |d| {
                    d.child(
                        // The badge frame: for the DOT it is a `surface`-coloured ring-disc the dot
                        // sits in. For the MOBILE phone there is NO disc — the phone draws its own
                        // `surface` body and taller shape, so a circle behind it just reads as a
                        // leftover dot style (user report). So only the dot gets the rounded_full
                        // backing; the phone sits in a plain transparent box.
                        div()
                            .absolute()
                            .left(px(84.0))
                            .top(px(90.0))
                            .size(px(30.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(!mobile && matches!(presence, 1..=3), |d| d.rounded_full().bg(palette.raised))
                            .child(centered_presence_badge(presence, mobile, 24.0, 3.0, palette.raised)),
                    )
                }),
        );

        let offline = !is_self && matches!(status.as_deref(), None | Some("offline" | "invisible"));
        let bubble = self.profile_header_status(person, offline, last_seen, palette, cx).map(|status| {
            div().min_w_0().mr(px(16.0)).max_w(px(240.0))
                .when(width < 350., |d| d.ml(px(16.)).pt(px(if decorated { 80. } else { 68. })))
                .when(width >= 350., |d| d.ml(px(if decorated { 172. } else { 156. })).mt(px(-24.)))
                .child(status)
        });
        div().relative().flex_none().child(strip).child(avatar.children(bubble)).into_any_element()
    }

    /// Name + `@username` (+ owner crown / bot badge), and the right-side action column (edit /
    /// bot menu / FriendActionButtons / unblock). Followed by the incoming-request banner.
    fn pm_name_block(
        &mut self,
        person: &DMParticipant,
        palette: &Palette,
        owner: bool,
        is_self: bool,
        friend: &FriendState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = if person.display_name.is_empty() { person.username.clone() } else { person.display_name.clone() };
        let name = if name.trim().is_empty() { crate::i18n::tr("profileModal.user").to_owned() } else { name };
        let is_bot = person.is_bot == Some(true);

        // The name sizes to its content so the note toggle (and badges) sit right next to it,
        // instead of a flex-1 name pushing them to the far edge of the card.
        let mut name_row = div().flex().items_center().gap(px(8.0)).child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(18.0))
                .line_height(px(24.0))
                .font(crate::theme::inter(FontWeight::BOLD))
                .text_color(palette.ink)
                .child(crate::name_style::name(person.user_id, name)),
        );
        if is_bot && !friend.is_blocked && self.stores.profiles.verified_bot(person.user_id) {
            name_row = name_row.child(crate::ui::user_badges::verified_bot_mark("profile", 14.0));
        }
        if owner {
            name_row = name_row.child(icon("icons/solar-crown-bold.svg", 16.0, tw::amber_400()));
        }
        if is_bot {
            name_row = name_row.child(
                div()
                    .h(px(18.0))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(6.0))
                    .rounded(px(6.0))
                    .bg(alpha(tw::emerald_500(), 0.15))
                    .child(icon("icons/dm-app-badge.svg", 14.0, tw::emerald_400()))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(tw::emerald_400())
                            .child(SharedString::from(crate::i18n::tr("userDetailsPopover.app"))),
                    ),
            );
        }
        if !is_self && friend.is_friend {
            let note_open = self.profile_modal.as_ref().is_some_and(|s| s.note.is_open());
            let ink = if note_open {
                palette.accent_text()
            } else if palette.themed {
                palette.soft
            } else {
                Theme::text_muted()
            };
            name_row = name_row.child(
                div()
                    .id("pm-note-toggle")
                    .size(px(22.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .when(note_open, |d| d.bg(alpha(palette.inset, 0.6)))
                    .hover(|d| d.bg(alpha(palette.inset, 0.4)))
                    .simple_tooltip("pm-note-tip", crate::i18n::tr("profileModal.note"))
                    .child(icon("icons/solar-file-text-bold-duotone.svg", 14.0, ink))
                    .on_click(cx.listener(|this, _, window, cx| this.pm_toggle_note(window, cx))),
            );
        }

        let mut identity = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(name_row);
        if !person.username.is_empty() {
            identity = identity.child(
                div()
                    .mt(px(2.0))
                    .truncate()
                    .text_size(px(14.0))
                    // React `text-sm` leading (14/20): keep @username tight under the name.
                    .line_height(px(20.0))
                    .text_color(palette.tertiary())
                    .child(SharedString::from(format!("@{}", person.username))),
            );
        }

        identity = identity.children(crate::profile_theme::pronouns(person.pronouns.as_deref(), palette.ink));

        // Right-side action.
        let action: Option<AnyElement> = if is_self {
            // React's self card carries the "Edit profile" button (closes the modal, opens settings).
            Some(
                div()
                    .id("pm-edit-profile")
                    .h(px(28.0))
                    .px(px(10.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(palette.line)
                    .bg(palette.overlay)
                    .cursor_pointer()
                    .hover(|s| s.bg(palette.hover))
                    .child(icon(
                        "icons/solar-pen-bold-duotone.svg",
                        14.0,
                        palette.secondary(),
                    ))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(palette.ink)
                            .child(SharedString::from(crate::i18n::tr("profileModal.editProfile"))),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_profile_modal(cx);
                        this.open_settings(cx);
                    }))
                    .into_any_element(),
            )
        } else if friend.is_blocked {
            let id = person.user_id;
            let username = person.username.clone();
            Some(
                div()
                    .id("pm-unblock")
                    .h(px(28.0))
                    .px(px(12.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(palette.line)
                    .bg(palette.overlay)
                    .cursor_pointer()
                    .hover(|s| s.bg(palette.hover))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(palette.soft_body())
                            .child(SharedString::from(crate::i18n::tr("profileModal.unblock"))),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.confirm_unblock(id, username.clone(), cx)))
                    .into_any_element(),
            )
        } else {
            Some(self.pm_action_buttons(person, palette, friend, false, cx))
        };

        let mut block = div()
            .px(px(20.0))
            .pt(px(12.0))
            .pb(px(4.0))
            .flex()
            .items_start()
            .gap(px(8.0))
            .child(identity)
            .children(action.map(|a| div().flex_none().child(a)));

        // Incoming friend-request banner.
        if friend.is_received_pending && !is_self && !is_bot {
            block = div().flex().flex_col().child(block).child(
                div().px(px(20.0)).pb(px(8.0)).child(self.pm_incoming_banner(person, palette)),
            );
        }
        block.into_any_element()
    }

    /// The incoming-friend-request banner (shared shape with the side panel's).
    fn pm_incoming_banner(&self, person: &DMParticipant, palette: &Palette) -> AnyElement {
        let accent = if palette.themed { palette.soft } else { Theme::accent_primary() };
        let accent_text = if palette.themed { palette.soft } else { Theme::accent_primary() };
        div()
            .w_full()
            .h(px(54.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .px(px(12.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(alpha(accent, 0.2))
            .bg(alpha(accent, 0.08))
            .child(
                div()
                    .size(px(32.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.0))
                    .bg(alpha(accent, 0.15))
                    .child(icon("icons/lucide-user-plus.svg", 16.0, accent_text)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(palette.ink)
                            .child(SharedString::from(crate::i18n::format("dm.incomingFriendRequest", &[("username", &person.username)]))),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(11.0))
                            .line_height(px(16.0))
                            .text_color(palette.muted())
                            .child(SharedString::from(crate::i18n::tr("dm.incomingFriendRequestDesc"))),
                    ),
            )
            .child(icon("icons/lucide-arrow-up.svg", 24.0, accent_text))
            .into_any_element()
    }

    /// The FriendActionButtons state machine for the modal: the joined state button + the 3-dot
    /// menu. Routes to the same friend-action machinery the side panel uses.
    pub(crate) fn pm_action_buttons(
        &mut self,
        person: &DMParticipant,
        palette: &Palette,
        friend: &FriendState,
        popover_style: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = person.user_id;
        let person = person.clone();
        let busy = self.friends_ui.busy;
        let raised = popover_style && Theme::is_dark();
        let button = |id_str: &'static str,
                      label: Option<&'static str>,
                      svg: &'static str,
                      icon_size: f32,
                      fill: Rgba,
                      ink: Rgba,
                      border: Option<Rgba>,
                      left_r: f32,
                      right_r: f32| {
            let mut b = div()
                .id(id_str)
                .debug_selector(|| id_str.into())
                .h(px(28.0))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .rounded_l(px(left_r))
                .rounded_r(px(right_r))
                .bg(fill)
                .cursor_pointer()
                .when(label.is_none(), |d| d.w(px(28.0)).flex_none())
                .when(label.is_some(), |d| d.px(px(8.0)))
                .when_some(border, |d, color| d.border_1().border_color(color))
                .when(popover_style && border.is_none(), |d| d.border_1().border_color(alpha(ink, 0.22)))
                .when(raised, |d| d.border_color(alpha(ink, 0.22)).border_raised());
            b = b.child(icon(svg, icon_size, ink));
            if let Some(label) = label {
                b = b.child(
                    div()
                        .when(popover_style, |label| label.whitespace_nowrap())
                        .text_size(px(11.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(ink)
                        .child(SharedString::from(crate::i18n::tr(label))),
                );
            }
            b.hover(move |s| s.bg(palette.hover_from(fill)))
        };

        let own_card = popover_style && self.data().is_some_and(|data| data.me.id == id);
        let own_guild = self.user_popover.as_ref()
            .filter(|card| own_card && card.user_id == id)
            .and_then(|card| card.member_guild.clone());
        let has_menu = !own_card || own_guild.is_some() || self.message_developer_mode();
        let is_bot = person.is_bot == Some(true);
        let menu_friend = friend.clone();
        let more = crate::ui::anchor::anchored(
            "pm-fa-more",
            // Share the separator in both themes. A negative margin here
            // makes Taffy underestimate the group's intrinsic width.
            button("pm-fa-more", None, "icons/solar-menu-dots-bold.svg", 16.0, palette.overlay, palette.ink, Some(palette.line), 6.0, 6.0)
                .when(!is_bot, |button| button.rounded_l(px(0.)).border_l_0())
                .simple_tooltip("pm-fa-more-tip", crate::i18n::tr("friends.moreOptions")),
        )
        .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
            // FriendActionButtons DropdownMenu: below the trigger, align="end" (right edge
            // aligned), sideOffset 5 (cursor unused). Falls back to the cursor only until the
            // trigger has been painted once.
            let at = match crate::ui::anchor::bounds("pm-fa-more") {
                Some(b) => point(b.right() - px(crate::ui::Menu::WIDTH), b.bottom() + px(5.0)),
                None => {
                    let p = event.position();
                    point((p.x - px(crate::ui::Menu::WIDTH)).max(px(8.0)), p.y + px(8.0))
                }
            };
            if own_card {
                let mut rows = Vec::new();
                if own_guild.is_some() {
                    rows.push(MenuEntry::item("edit", crate::i18n::tr("server.editServerProfile"))
                        .icon("icons/lucide-pencil.svg"));
                }
                if this.message_developer_mode() {
                    if !rows.is_empty() { rows.push(MenuEntry::separator()); }
                    rows.push(MenuEntry::item("copy-id", crate::i18n::tr("server.copyUserId"))
                        .icon("icons/lucide-copy.svg"));
                }
                if !rows.is_empty() {
                    let owner = Owner::SidebarMember(crate::members_sidebar::MemberSurface::Server, id, own_guild.clone());
                    this.show_menu(owner, rows, Vec::new(), at, window, cx);
                }
                return;
            }
            this.pm_open_more_menu(id, &menu_friend, is_bot, at, window, cx);
        }));
        if own_card {
            let edit = button("pm-fa-edit", None, "icons/solar-pen-bold-duotone.svg", 16.0,
                palette.overlay, palette.ink, Some(palette.line), 6.0, if has_menu { 0.0 } else { 6.0 })
                .simple_tooltip("pm-fa-edit-tip", crate::i18n::tr("profileModal.editProfile"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.close_user_popover(cx);
                    this.open_settings(cx);
                }));
            return div().flex().flex_none().items_center().child(edit).when(has_menu, |row| row.child(more))
                .into_any_element();
        }
        if is_bot {
            return more.into_any_element();
        }

        // The popover's identity column yields space to the whole button group,
        // including the menu trigger and any translated request label.
        let mut row = div().flex().items_center().when(popover_style, |row| row.flex_none());
        if friend.is_friend {
            let p = person.clone();
            row = row.child(
                button("pm-fa-friend", Some("friends.yourFriend"), "icons/lucide-check.svg", 14.0, palette.accent(), palette.on_accent(), None, 6.0, 0.0)
                    .on_click(cx.listener(move |this, _, _, cx| this.pm_friend_action(&p, "remove", cx))),
            );
        } else if friend.is_received_pending {
            let accept = person.clone();
            let reject = person.clone();
            row = row
                .child(
                    button("pm-fa-accept", Some("friends.acceptRequest"), "icons/lucide-check.svg", 14.0, palette.accent(), palette.on_accent(), None, 6.0, 6.0)
                        .when(busy, |d| d.opacity(0.5))
                        .on_click(cx.listener(move |this, _, _, cx| this.pm_friend_action(&accept, "accept", cx))),
                )
                .child(div().w(px(6.0)).flex_none())
                .child(
                    button("pm-fa-reject", None, "icons/lucide-x.svg", 16.0, alpha(palette.inset, 0.6), palette.soft_body(), None, 6.0, 0.0)
                        .simple_tooltip(
                            "pm-fa-reject-tip",
                            crate::i18n::tr("friends.rejectRequest"),
                        )
                        .when(busy, |d| d.opacity(0.5))
                        .on_click(cx.listener(move |this, _, _, cx| this.pm_friend_action(&reject, "reject", cx))),
                );
        } else if friend.is_sent_pending {
            let p = person.clone();
            row = row.child(
                button("pm-fa-cancel", Some("friends.cancelRequest"), "icons/lucide-check.svg", 14.0, palette.overlay, palette.ink, Some(palette.line), 6.0, 0.0)
                    .when(busy, |d| d.opacity(0.5))
                    .on_click(cx.listener(move |this, _, _, cx| this.pm_friend_action(&p, "cancel", cx))),
            );
        } else {
            let p = person.clone();
            row = row.child(
                button("pm-fa-add", None, "icons/lucide-user-plus.svg", 16.0, palette.overlay, palette.ink, Some(palette.line), 6.0, 0.0)
                    .simple_tooltip("pm-fa-add-tip", crate::i18n::tr("friends.add"))
                    .when(busy, |d| d.opacity(0.5))
                    .on_click(cx.listener(move |this, _, _, cx| this.pm_friend_action(&p, "add", cx))),
            );
        }
        row.child(more).into_any_element()
    }

    /// Fires a friend action from the modal (shares the side panel's request-id resolution).
    fn pm_friend_action(&mut self, person: &DMParticipant, kind: &str, cx: &mut Context<Self>) {
        if self.friends_ui.busy && kind != "remove" {
            return;
        }
        match kind {
            "add" => self.friends_action("send", &person.username, cx),
            "cancel" => {
                if let Some(request) = self.request_id_for(person.user_id, false) {
                    self.friends_action("cancel", &request, cx);
                }
            }
            "accept" => {
                if let Some(request) = self.request_id_for(person.user_id, true) {
                    self.friends_action("accept", &request, cx);
                }
            }
            "reject" => {
                if let Some(request) = self.request_id_for(person.user_id, true) {
                    self.friends_action("reject", &request, cx);
                }
            }
            "remove" => self.dm_confirm(crate::friends::Confirm::Remove, person.user_id, cx),
            _ => {}
        }
    }

    /// The modal's 3-dot menu (message / block|unblock / remove), mirroring the web dropdown.
    fn pm_open_more_menu(
        &mut self,
        id: i64,
        friend: &FriendState,
        is_bot: bool,
        at: gpui::Point<gpui::Pixels>,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let mut rows = Vec::new();
        // Bots can start a DM without a friendship and have no friendship actions.
        if is_bot || self.friend_can_open(id) {
            rows.push(MenuEntry::item("message", crate::i18n::tr("profileModal.sendMessage")).icon("icons/solar-chat-round-dots-bold-duotone.svg"));
        }
        if is_bot {
            return self.show_menu(Owner::ProfileModal(id), rows, Vec::new(), at, window, cx);
        }
        if friend.is_blocked {
            rows.push(MenuEntry::item("unblock", crate::i18n::tr("friends.unblock")).icon("icons/solar-forbidden-bold-duotone.svg"));
        } else {
            rows.push(MenuEntry::item("block", crate::i18n::tr("friends.block")).icon("icons/solar-forbidden-bold-duotone.svg").destructive());
        }
        rows.push(MenuEntry::item("report", crate::i18n::tr("report.reportUser")).icon("icons/solar-flag-bold-duotone.svg").destructive());
        if friend.is_friend {
            rows.push(MenuEntry::item("remove", crate::i18n::tr("friends.removeFriend")).icon("icons/solar-user-minus-bold-duotone.svg").destructive());
        }
        self.show_menu(Owner::ProfileModal(id), rows, Vec::<Quick>::new(), at, window, cx);
    }

    /// Routes a pick from the modal's 3-dot menu.
    pub(crate) fn profile_modal_picked(&mut self, id: i64, action: &str, cx: &mut Context<Self>) {
        match action {
            "message" => {
                if self.user_popover.as_ref().is_some_and(|popover| popover.user_id == id) {
                    self.close_user_popover(cx);
                }
                self.close_profile_modal(cx);
                self.open_dm_with(id, cx);
            }
            "block" => self.dm_confirm(crate::friends::Confirm::Block, id, cx),
            "remove" => self.dm_confirm(crate::friends::Confirm::Remove, id, cx),
            "unblock" => self.dm_confirm(crate::friends::Confirm::Unblock, id, cx),
            "report" => self.open_report_user(id, cx),
            _ => {}
        }
    }

    /// Shared badge row; the profile modal only supplies its data and outer spacing.
    fn pm_badges(&mut self, palette: &Palette, _cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.profile_modal.as_ref()?;
        if !state.badges_loading && state.badges.is_empty() { return None }
        Some(div().px(px(20.0)).pb(px(12.0)).child(
            crate::ui::UserBadges::new("profile-modal", state.user_id, state.badges.clone(), state.badges_loading)
                .skeleton_color(alpha(palette.inset, 0.5))
        ).into_any_element())
    }

    /// The "about me" bio card with the show-more toggle. The bio text uses the full message
    /// renderer (`chat::text::render` — the web's `BioRenderer`): markdown, clickable links/URLs,
    /// emoji, mentions and timestamps, with a show-more toggle for long bios.
    fn pm_bio(&mut self, bio: &str, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        // the backend sends the bio HTML-escaped (`&#x2F;` for `/`); the web's BioRenderer decodes it first
        let bio = crate::server_settings::decode_entities(bio);
        let bio = bio.as_str();
        const LINE_HEIGHT: f32 = 18.0;
        let expanded = self.profile_modal.as_ref().is_some_and(|s| s.bio_expanded);
        let lines = bio.lines().count() + bio.chars().count() / 50;
        let long = lines > 3 || bio.chars().count() > 150;
        let body = crate::chat::text::pre_line(self, cx, "pm-bio", bio, crate::chat::text::Style { size: 13.0, color: palette.soft_body(), link_color: Some(palette.link), link_hover: Some(palette.link_hover), ..crate::chat::text::Style::bio() }, LINE_HEIGHT);
        // Expanded text flows naturally into the modal's outer scrollport.
        let bio_box = div()
            .w_full()
            .flex_none()
            .when(!expanded, |d| d.max_h(px(60.0)).overflow_hidden())
            .child(body);

        let mut card = div()
            .p(px(12.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(palette.line_soft)
            .bg(alpha(palette.inset, 0.15))
            .flex()
            .flex_col()
            .child(
                div()
                    .mb(px(6.0))
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(palette.muted())
                    .child(SharedString::from(crate::i18n::tr("profileModal.aboutMe"))),
            )
            .child(bio_box);
        if long {
            card = card.child(
                div()
                    .id("pm-bio-toggle")
                    .mt(px(4.0))
                    .text_size(px(11.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(palette.ink)
                    // React: `underline underline-offset-2`.
                    .underline()
                    .cursor_pointer()
                    // No press feedback: this is a plain text toggle, it must not scale down.
                    .press_scale(false)
                    .child(SharedString::from(crate::i18n::tr(if expanded { "userDetailsPopover.showLess" } else { "userDetailsPopover.showMore" })))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(state) = this.profile_modal.as_mut() {
                            state.bio_expanded = !state.bio_expanded;
                        }
                        cx.notify();
                    })),
            );
        }
        card.into_any_element()
    }

    /// Mutual friends / servers tabs and the active list (reuses the mutual friends loaded into
    /// `DmState::profile`; mutual guilds come from the modal's own fetch).
    fn pm_mutual_tabs(&mut self, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let (friends_tab, is_bot) = self
            .profile_modal
            .as_ref()
            .map(|s| (s.friends_tab, s.is_bot))
            .unwrap_or((true, false));
        let (mutual_loading, mutual, mutual_count) = self
            .profile_modal
            .as_ref()
            .map(|s| (s.mutual_loading, s.mutual.clone(), s.mutual_count))
            .unwrap_or((false, Vec::new(), 0));
        let (guilds_loading, guilds, guilds_count) = self
            .profile_modal
            .as_ref()
            .map(|s| (s.guilds_loading, s.guilds.clone(), s.guilds_count))
            .unwrap_or((false, Vec::new(), 0));
        let friends_count = mutual_count.max(mutual.len() as i64) as usize;
        let servers_count = guilds_count.max(guilds.len() as i64) as usize;

        let tab = |id: &'static str, label: &'static str, count: usize, active: bool| {
            let line = palette.accent();
            div()
                .id(id)
                .h(px(36.0))
                .px(px(12.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .relative()
                .cursor_pointer()
                .child(
                    div()
                        .text_size(px(12.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(if active { palette.ink } else { palette.muted() })
                        .child(SharedString::from(crate::i18n::tr(label))),
                )
                .when(count > 0, |d| {
                    d.child(
                        div()
                            .min_w(px(18.0))
                            .h(px(18.0))
                            .px(px(6.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(9.0))
                            .bg(alpha(palette.inset, 0.6))
                            .text_size(px(10.0))
                            .text_color(palette.secondary())
                            .child(SharedString::from(count.to_string())),
                    )
                })
                .when(active, |d| d.child(div().absolute().bottom_0().left(px(12.0)).right(px(12.0)).h(px(2.0)).rounded(px(1.0)).bg(line)))
        };

        // React hides the mutual-friends tab for bots.
        let friends_tab = friends_tab && !is_bot;
        let mut tabs_row = div().h(px(36.0)).pl(px(12.0)).flex().items_center();
        if !is_bot {
            tabs_row = tabs_row.child(
                tab("pm-tab-friends", "profileModal.tabMutualFriends", friends_count, friends_tab)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(s) = this.profile_modal.as_mut() {
                            s.friends_tab = true;
                        }
                        cx.notify();
                    })),
            );
        }
        tabs_row = tabs_row.child(
            tab("pm-tab-servers", "profileModal.tabMutualServers", servers_count, !friends_tab)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.profile_modal.as_mut() {
                        s.friends_tab = false;
                    }
                    cx.notify();
                })),
        );

        // Active list.
        let loading = if friends_tab { mutual_loading } else { guilds_loading };
        // React keys the empty state off the API count, not the returned list length.
        let filled = if friends_tab { friends_count > 0 } else { servers_count > 0 };
        let body: AnyElement = if !filled {
            div()
                .h(px(84.0))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(14.0))
                .text_color(palette.muted())
                .child(SharedString::from(if loading {
                    "...".to_owned()
                } else {
                    crate::i18n::tr(if friends_tab { "profileModal.noMutualFriends" } else { "profileModal.noMutualServers" }).to_owned()
                }))
                .into_any_element()
        } else if friends_tab {
            self.pm_mutual_friends_list(&mutual, palette, cx)
        } else {
            self.pm_mutual_guilds_list(&guilds, guilds_count, palette, cx)
        };

        let mutual_handle = self.profile_modal.as_ref().map(|s| s.mutual_scroll.clone()).unwrap_or_default();
        div()
            .flex()
            .flex_col()
            .child(div().h(px(1.0)).bg(palette.line_soft))
            .child(tabs_row)
            .child(
                div()
                    .relative()
                    .max_h(px(176.0))
                    .child(
                        div()
                            .id("pm-mutual-scroll")
                            .w_full()
                            .flex_none()
                            .flex()
                            .flex_col()
                            .max_h(px(176.0))
                            .overflow_y_scroll()
                            .track_scroll(&mutual_handle)
                            .child(body),
                    )
                    .child(crate::ui::scrollbar::div_scrollbar("pm-mutual-scrollbar", &mutual_handle)),
            )
            .into_any_element()
    }

    fn pm_mutual_friends_list(&mut self, mutual: &[MutualFriendItem], palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let mut list = div().w_full().flex_none().flex().flex_col();
        for friend in mutual {
            let meta = friend.friend_metadata.as_ref();
            let name = meta
                .map(|m| if m.display_name.is_empty() { m.username.clone() } else { m.display_name.clone() })
                .or_else(|| friend.username.clone())
                .unwrap_or_default();
            let handle = meta.map(|m| m.username.clone()).or_else(|| friend.username.clone()).unwrap_or_default();
            let avatar = friend.avatar_url.clone().or_else(|| meta.and_then(|m| m.avatar_url.clone()));
            let key = format!("pm-mutual-friend-{}", friend.friend_id);
            let face = self.avatar_in_row(&key, avatar.as_deref(), &name, 32., 12., None, cx);
            let face = crate::profile_effects::avatar(friend.friend_id, 32., face, crate::ui::gif::hovered(&key));
            list = list.child(div().id(SharedString::from(key.clone())).gif_hover(key)
                .child(self.pm_mutual_row(face, name, Some(handle), false, palette)));
        }
        list.into_any_element()
    }

    fn pm_mutual_guilds_list(
        &mut self,
        guilds: &[MutualGuildItem],
        count: i64,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut list = div().w_full().flex_none().flex().flex_col();
        for guild in guilds {
            let face = self.avatar_shaped(guild.avatar_url.as_deref(), &guild.name, 32.0, 12.0, Some(12.0), cx);
            let row = self.pm_mutual_row(face, guild.name.clone(), None, true, palette);
            // React navigates to the mutual server (closing the modal first).
            let guild_id = guild.id.clone();
            list = list.child(
                div()
                    .id(SharedString::from(format!("pm-mutual-guild-{}", guild_id)))
                    .flex_none()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let position = this
                            .data()
                            .and_then(|data| data.guilds.iter().position(|g| g.id == guild_id));
                        if let Some(position) = position {
                            this.close_profile_modal(cx);
                            this.select_by_user(Some(position), cx);
                        }
                    }))
                    .child(row),
            );
        }
        if count > guilds.len() as i64 {
            let more = crate::i18n::format(
                "dm.andMoreServers",
                &[("count", &(count - guilds.len() as i64).to_string())],
            );
            list = list.child(
                div()
                    .h(px(32.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.0))
                    .text_color(palette.muted())
                    .child(SharedString::from(more)),
            );
        }
        list.into_any_element()
    }

    /// One row of the mutual friends / servers list (px-5 py-2, divide-y, hover fill).
    fn pm_mutual_row(&self, face: AnyElement, name: String, handle: Option<String>, is_guild: bool, palette: &Palette) -> AnyElement {
        let text_col = div().min_w_0().flex_1().flex().flex_col().justify_center().child(
            div().truncate().text_size(px(14.0)).line_height(px(20.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(palette.ink).child(SharedString::from(name)),
        );
        let text_col = match handle {
            Some(handle) => text_col.child(
                div().truncate().text_size(px(12.0)).line_height(px(16.0)).text_color(palette.muted()).child(SharedString::from(format!("@{handle}"))),
            ),
            None => text_col,
        };
        div()
            .h(px(53.0))
            .flex_none()
            .px(px(18.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .border_b_1()
            .border_color(palette.line_soft)
            .hover(|s| s.bg(palette.hover))
            .child(
                div()
                    .size(px(36.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(if is_guild { px(14.0) } else { px(18.0) })
                    .bg(palette.line_soft)
                    .when(is_guild, |avatar| avatar.overflow_hidden())
                    .child(face),
            )
            .child(text_col)
            .when(is_guild, |d| d.child(icon("icons/lucide-arrow-right.svg", 16.0, palette.muted())))
            .into_any_element()
    }

    /// The right column: the connections tab (activity is not modelled for a DM participant, so the
    /// column shows only the connections tab) with the connections list or the empty state.
    fn pm_right_column(&mut self, sites: Vec<crate::profile_suggestions::PublicSite>, layout: layout::ProfileLayout, cx: &mut Context<Self>) -> AnyElement {
        let connections = self
            .profile_modal
            .as_ref()
            .map(|s| s.connections.iter().filter(|row| row.is_visible).cloned().collect::<Vec<_>>())
            .unwrap_or_default();
        let links = self.public_site_rows(sites, &connections, None, cx);
        let connections_loading = self.profile_modal.as_ref().is_some_and(|s| s.connections_loading);

        let account_height = layout::ProfileLayout::accounts_height(connections.len() + links.len(), connections_loading);
        let header = div()
            .h(px(41.0))
            .flex_none()
            .pt(px(8.0))
            .pl(px(13.0))
            .flex()
            .items_center()
            .child(
                div().h(px(33.0)).relative().flex().items_center()
                    .text_size(px(11.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_primary())
                    .child(SharedString::from(crate::i18n::tr("profileModal.connections")))
                    .child(div().absolute().bottom_0().left_0().right_0().h(px(2.0))
                        .rounded(px(1.0)).bg(Theme::accent_primary())),
            );
        let body: AnyElement = if connections_loading && links.is_empty() {
            // Content-matching skeleton rows while the connections fetch is in flight.
            let mut list = div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .px(px(10.0))
                .pt(px(8.0))
                .pb(px(12.0));
            for i in 0..3 {
                list = list.child(self.pm_connection_skeleton_row(i));
            }
            list.into_any_element()
        } else if connections.is_empty() && links.is_empty() {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .pb(px(16.0))
                .child(icon("icons/solar-link-broken-bold-duotone.svg", 60.0, alpha(Theme::text_muted(), 0.4)))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_muted())
                        .child(SharedString::from(crate::i18n::tr("profileModal.noConnections"))),
                )
                .into_any_element()
        } else {
            let conn_handle = self.profile_modal.as_ref().map(|s| s.connections_scroll.clone()).unwrap_or_default();
            let mut list = div()
                .id("pm-conn-scroll")
                .flex_1()
                .overflow_y_scroll()
                .track_scroll(&conn_handle)
                .flex()
                .flex_col()
                .gap(px(2.0))
                .px(px(10.0))
                .pt(px(8.0))
                .pb(px(12.0));
            for conn in &connections {
                list = list.child(self.pm_connection_row(conn, cx));
            }
            list = list.children(links);
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(list)
                .child(crate::ui::scrollbar::div_scrollbar("pm-conn-scrollbar", &conn_handle))
                .into_any_element()
        };

        div()
            .when(layout.stacked, |d| d.w(px(layout.column)).h(px(account_height)).rounded_bl(px(15.)).border_t_1())
            .when(!layout.stacked, |d| d.w(px(289.)).rounded_tr(px(15.)).border_l_1())
            .flex_none()
            .flex()
            .flex_col()
            .rounded_br(px(15.0))
            .border_color(Theme::border_subtle())
            .bg(alpha(Theme::surface_base(), 0.3))
            .child(header)
            .child(div().h(px(1.0)).bg(Theme::border_subtle()))
            .child(body)
            .into_any_element()
    }
    /// One connection row (Slint `ProfileModal` connection list): the provider picture or the
    /// provider's own disc with its glyph, a small provider badge on a picture, username + provider
    /// name, and a copy affordance (shown on hover, a check once copied) when there is no profile URL.
    /// Static content-matching skeleton for the connections list (48px row: 32px disc + two bars).
    fn pm_connection_skeleton_row(&mut self, index: usize) -> AnyElement {
        div()
            .id(SharedString::from(format!("pm-conn-skel-{}", index)))
            .h(px(48.0))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.0))
            .px(px(8.0))
            .child(
                div()
                    .size(px(32.0))
                    .flex_none()
                    .rounded_full()
                    .bg(alpha(Theme::surface_inset(), 0.5)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(div().w(px(120.0)).h(px(14.0)).rounded(px(4.0)).bg(alpha(Theme::surface_overlay(), 0.5)))
                    .child(div().w(px(80.0)).h(px(11.0)).rounded(px(4.0)).bg(alpha(Theme::surface_overlay(), 0.4))),
            )
            .into_any_element()
    }

    fn pm_connection_row(&mut self, conn: &UserConnection, cx: &mut Context<Self>) -> AnyElement {
        let kind = conn.r#type.as_str();
        let style = connection_style(kind);
        let svg = connection_icon(kind);
        let avatar = conn
            .provider_avatar
            .as_deref()
            .filter(|url| !url.is_empty())
            .and_then(|url| self.images.get(url, 32, cx));
        let has_avatar = avatar.is_some();
        // `provider(kind)`: known providers carry their own colours, the rest a neutral disc.
        let (disc_bg, glyph_ink) = style.unwrap_or((gpui::rgb(0x666666), tw::white()));

        let disc = {
            let mut d = div()
                .size(px(32.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .overflow_hidden()
                .bg(if has_avatar { Theme::surface_inset() } else { disc_bg });
            match (avatar, svg) {
                (Some(picture), _) => d = d.child(img(picture).size(px(32.0)).object_fit(ObjectFit::Cover).rounded_full()),
                (None, Some(svg)) if style.is_some() => d = d.child(icon(svg, 14.0, glyph_ink)),
                _ => {
                    d = d.child(
                        div()
                            .text_size(px(10.0))
                            .font(crate::theme::inter(FontWeight::BOLD))
                            .text_color(tw::white())
                            .child(SharedString::from(conn.name.chars().next().map(|c| c.to_string()).unwrap_or_default())),
                    )
                }
            }
            d
        };
        // React: 14px badge at right/bottom -2px, surrounded by a 2px outer ring.
        // This 18px wrapper includes that ring, so its outer edges sit at -4px.
        let badge = (has_avatar && style.is_some()).then(|| {
            div()
                .absolute()
                .right(px(-4.0))
                .bottom(px(-4.0))
                .size(px(18.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(Theme::surface_raised())
                .child(
                    div()
                        .size(px(14.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(disc_bg)
                        .children(svg.map(|svg| icon(svg, 8.0, glyph_ink))),
                )
        });

        let username = if conn.provider_username.is_empty() { conn.name.clone() } else { conn.provider_username.clone() };
        let profile_url = conn
            .metadata
            .as_ref()
            .and_then(|m| m.get("profile_url"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let copied = self.profile_modal.as_ref().is_some_and(|s| s.copied.as_deref() == Some(conn.id.as_str()));
        let group = SharedString::from(format!("pm-conn-group-{}", conn.id));

        let mut row = div()
            .id(SharedString::from(format!("pm-conn-{}", conn.id)))
            .group(group.clone())
            .relative()
            .h(px(48.0))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.0))
            .px(px(8.0))
            .rounded(px(12.0))
            .cursor_pointer()
            .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.5)))
            .child(div().relative().size(px(32.0)).flex_none().child(disc).children(badge))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .child(div().truncate().text_size(px(11.0)).line_height(px(15.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::text_secondary()).child(SharedString::from(username.clone())))
                    .child(div().truncate().text_size(px(10.0)).line_height(px(14.0)).text_color(Theme::text_muted()).child(SharedString::from(conn.name.clone()))),
            );
        match profile_url {
            // Slint's ProfileModal routes `open-link` through the leave-site dialog.
            Some(url) => {
                row = row.on_click(cx.listener(move |this, _, _, cx| this.confirm_external_url(url.clone(), cx)));
            }
            None => {
                let id = conn.id.clone();
                let copy = username;
                row = row
                    .child(
                        div()
                            .flex_none()
                            .when(!copied, |d| d.opacity(0.0).group_hover(group.clone(), |s| s.opacity(1.0)))
                            .child(if copied {
                                icon("icons/lucide-check.svg", 14.0, tw::green_400())
                            } else {
                                icon("icons/solar-copy-bold-duotone.svg", 14.0, Theme::text_muted())
                            }),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy.clone()));
                        if let Some(state) = this.profile_modal.as_mut() {
                            state.copied = Some(id.clone());
                        }
                        let reset = id.clone();
                        cx.spawn(async move |this, cx| {
                            cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
                            this.update(cx, |this, cx| {
                                if let Some(state) = this.profile_modal.as_mut() {
                                    if state.copied.as_deref() == Some(reset.as_str()) {
                                        state.copied = None;
                                    }
                                }
                                cx.notify();
                            })
                            .ok();
                        })
                        .detach();
                        cx.notify();
                    }));
            }
        }
        row.into_any_element()
    }
}
