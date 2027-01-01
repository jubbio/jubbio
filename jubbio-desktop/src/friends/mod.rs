//! Friends page projection and account-scoped actions (port of `jubbio-native/src/friends.rs`).
//! Lists come from the friends REST list plus the gateway stores (presence, requests, blocks).
pub(crate) mod status;
mod view;

use crate::app_api::{react::Request, AppApi, Friend};
use crate::auth::ToastKind;
use crate::home::HomeView;
use crate::input::{Edited, Submit, TextInput};
use crate::ui::{Menu, MenuEntry};
use gpui::{prelude::*, Context, Entity, Pixels, Point, Window};
use serde_json::Value;
use std::collections::HashMap;

/// Tab order when none was chosen: the first one that has entries.
const PRIORITY: [&str; 5] = ["online", "pending", "all", "sent", "blocked"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Confirm {
    Remove,
    Block,
    Unblock,
}

pub struct FriendsUi {
    selected: String,
    /// The user picked the tab; otherwise it follows `PRIORITY` as lists fill in.
    manual: bool,
    pub search: Entity<TextInput>,
    /// The search text, lower-cased.
    query: String,
    /// An account action is in flight.
    pub(crate) busy: bool,
    /// Optimistic favourite flags. `None` keeps the request locked after the gateway answered.
    favorites: HashMap<i64, Option<bool>>,
    /// Bumped on every socket change: a newer socket state beats a late HTTP answer.
    revision: u64,
    /// Pending remove/block confirmation: the kind, the target user id, and the username to show
    /// (resolved from the DM participant when the target is not in the friends list).
    pub confirm: Option<(Confirm, i64, String)>,
    pub add_open: bool,
    pub add_input: Entity<TextInput>,
    /// Friend whose menu is open (its card stays highlighted).
    menu_friend: Option<i64>,
    /// Scroll handle for the active virtualized list (only one tab's list is mounted at a time),
    /// so the thin overlay scrollbar can read its position.
    pub(crate) list_scroll: gpui::UniformListScrollHandle,
}

impl FriendsUi {
    pub fn new(cx: &mut Context<HomeView>) -> Self {
        let search = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("friends.searchPlaceholder"), false, cx).with_placeholder_alpha(1.0)
        });
        let add_input = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("friends.usernamePlaceholder"), false, cx).with_placeholder_alpha(0.6)
        });
        cx.subscribe(&search, |this, input, _: &Edited, cx| {
            this.friends_ui.query = input.read(cx).text().to_lowercase();
            cx.notify();
        })
        .detach();
        cx.subscribe(&add_input, |_, _, _: &Edited, cx| cx.notify()).detach();
        cx.subscribe(&add_input, |this, _, _: &Submit, cx| this.friend_add_submit(cx)).detach();
        Self {
            selected: "all".into(),
            manual: false,
            search,
            query: String::new(),
            busy: false,
            favorites: HashMap::new(),
            revision: 0,
            confirm: None,
            add_open: false,
            add_input,
            menu_friend: None,
            list_scroll: gpui::UniformListScrollHandle::new(),
        }
    }

    fn select_available(&mut self, counts: &[usize; 5]) {
        let available = |tab: &str| PRIORITY.iter().position(|id| *id == tab).is_some_and(|index| counts[index] > 0);
        if !self.manual || !available(&self.selected) {
            self.selected = PRIORITY
                .iter()
                .enumerate()
                .find(|(index, _)| counts[*index] > 0)
                .map_or("all", |(_, tab)| *tab)
                .into();
        }
    }

    /// A friends-list event from the socket changed the state under any pending answer.
    pub fn socket_changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

}

fn matches(query: &str, name: &str, username: &str) -> bool {
    query.trim().is_empty() || name.to_lowercase().contains(query) || username.to_lowercase().contains(query)
}

fn request_id(row: &Value) -> Option<String> {
    crate::gateway::id_string(row.get("request_id")).or_else(|| crate::gateway::id_string(row.get("id")))
}

/// What a card shows of a friend.
#[derive(Clone)]
pub(crate) struct Card {
    pub id: i64,
    pub name: String,
    pub username: String,
    pub avatar: Option<String>,
    pub presence: i32,
    pub mobile_online: bool,
    pub favorite: bool,
    pub blocked_me: bool,
    pub can_message: bool,
    pub status: status::StatusLine,
}

#[derive(Clone)]
pub(crate) struct RequestCard {
    pub request_id: String,
    pub name: String,
    pub username: String,
    pub avatar: Option<String>,
    pub message: String,
}

pub(crate) struct Tab {
    pub id: &'static str,
    pub label: &'static str,
    pub count: usize,
}

#[derive(Default)]
pub(crate) struct Lists {
    pub friends: Vec<usize>,
    pub requests: Vec<RequestCard>,
    pub tabs: Vec<Tab>,
    pub selected: String,
}

/// 1 online, 2 idle, 3 do not disturb, 0 offline (`dashboard::presence`).
fn presence_of(presence: Option<&crate::app_api::Presence>) -> i32 {
    match presence.map(|value| value.status.as_str()) {
        Some("online") => 1,
        Some("idle") => 2,
        Some("dnd") => 3,
        _ => 0,
    }
}

impl HomeView {
    /// Status line of any user: the socket's presence first, then what the DM list knows.
    fn status_for(&self, friend: &Friend) -> status::StatusLine {
        let user = friend.friend_id;
        let id = user.to_string();
        let dm = {
            self.display_dms()
                .iter()
                .filter_map(|dm| dm.participant.as_ref())
                .find(|person| person.user_id == user)
                .and_then(|person| person.custom_status.as_ref())
                .or(friend.custom_status.as_ref())
                .map(|custom| serde_json::json!({ "custom_status": custom }))
        };
        let stores = self.display_stores();
        status::status_line(stores.presence.get(&id), stores.users.get(&id), dm.as_ref())
    }

    fn card_of(&self, friend: &Friend) -> Card {
        let user = &friend.friend_metadata;
        let name = if user.display_name.is_empty() { &user.username } else { &user.display_name };
        let existing = self.display_dms().iter().any(|dm| {
            !dm.is_group && dm.participant.as_ref().is_some_and(|peer| peer.user_id == friend.friend_id)
        });
        let favorite = match self.friends_ui.favorites.get(&friend.friend_id) {
            Some(Some(optimistic)) => *optimistic,
            _ => friend.is_favorite,
        };
        Card {
            id: friend.friend_id,
            name: name.clone(),
            username: user.username.clone(),
            avatar: user.avatar_url.clone(),
            presence: presence_of(friend.presence.as_ref()),
            mobile_online: friend.presence.as_ref().is_some_and(|p| p.mobile_online == Some(true)),
            favorite,
            blocked_me: friend.is_blocked_by,
            can_message: existing || user.allow_direct_messages.as_deref() != Some("none"),
            status: self.status_for(friend),
        }
    }

    fn request_rows(&self, incoming: bool) -> Vec<Value> {
        let source = if incoming { &self.stores.incoming_requests } else { &self.stores.outgoing_requests };
        let mut rows: Vec<Value> = source.values().filter(|row| request_id(row).is_some()).cloned().collect();
        rows.sort_by_key(request_id);
        rows
    }

    fn request_of(row: &Value) -> Option<RequestCard> {
        let id = request_id(row)?;
        let name = row["display_name"]
            .as_str()
            .filter(|name| !name.is_empty())
            .or_else(|| row["username"].as_str())
            .unwrap_or_default();
        Some(RequestCard {
            request_id: id,
            name: name.to_owned(),
            username: row["username"].as_str().unwrap_or_default().to_owned(),
            avatar: row["avatar_url"].as_str().filter(|url| !url.is_empty()).map(str::to_owned),
            message: row["message"].as_str().unwrap_or_default().to_owned(),
        })
    }

    /// Projects friends, requests and blocks into the tabs of the page.
    pub(crate) fn friends_lists(&mut self) -> Lists {
        // Count all tabs, but only sort the selected one. GPUI requests the
        // actual cards (including DM/status lookups) for visible rows only.
        let query = self.friends_ui.query.clone();
        let mut counts = [0usize; 5];
        let mut filtered = [0usize; 5];
        for friend in self.display_friends() {
            let person = &friend.friend_metadata;
            let hit = usize::from(matches(&query, &person.display_name, &person.username));
            let tab = if friend.is_blocked { 4 } else { 2 };
            counts[tab] += 1;
            filtered[tab] += hit;
            if !friend.is_blocked && presence_of(friend.presence.as_ref()) != 0 {
                counts[0] += 1;
                filtered[0] += hit;
            }
        }
        let stores = self.display_stores();
        let request_matches = |row: &Value| {
            matches(&query, row["display_name"].as_str().unwrap_or_default(), row["username"].as_str().unwrap_or_default())
        };
        for (tab, rows) in [(1, &stores.incoming_requests), (3, &stores.outgoing_requests)] {
            for row in rows.values().filter(|row| request_id(row).is_some()) {
                counts[tab] += 1;
                filtered[tab] += usize::from(request_matches(row));
            }
        }
        self.friends_ui.select_available(&counts);
        let selected = self.friends_ui.selected.as_str();
        let mut friends = Vec::new();
        let mut requests = Vec::new();
        if matches!(selected, "pending" | "sent") {
            let stores = self.display_stores();
            let source = if selected == "pending" { &stores.incoming_requests } else { &stores.outgoing_requests };
            requests.extend(source.values().filter(|row| request_matches(row)).filter_map(Self::request_of));
            requests.sort_by(|a, b| a.request_id.cmp(&b.request_id));
        } else {
            let rows = self.display_friends();
            for (index, friend) in rows.iter().enumerate() {
                let in_tab = match selected {
                    "online" => !friend.is_blocked && presence_of(friend.presence.as_ref()) != 0,
                    "blocked" => friend.is_blocked,
                    _ => !friend.is_blocked,
                };
                let person = &friend.friend_metadata;
                if in_tab && matches(&query, &person.display_name, &person.username) {
                    friends.push(index);
                }
            }
            friends.sort_by_key(|&index| {
                let friend = &rows[index];
                !self.friends_ui.favorites.get(&friend.friend_id).copied().flatten().unwrap_or(friend.is_favorite)
            });
        }
        let labels = [
            crate::i18n::tr("common.online"),
            crate::i18n::tr("friends.pending"),
            crate::i18n::tr("friends.all"),
            crate::i18n::tr("friends.sent"),
            crate::i18n::tr("friends.blocked"),
        ];
        let tabs = PRIORITY
            .iter()
            .enumerate()
            .filter(|(index, _)| counts[*index] > 0)
            .map(|(index, id)| Tab { id, label: labels[index], count: filtered[index] })
            .collect();
        Lists { friends, requests, tabs, selected: self.friends_ui.selected.clone() }
    }

    // ----- menu --------------------------------------------------------------------------------

    fn friend_menu_entries(&mut self, id: i64, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let Some(friend) = self.data().and_then(|data| data.friends.iter().find(|f| f.friend_id == id)) else {
            return Vec::new();
        };
        let card = self.card_of(friend);
        // Build invite submenu with server avatars pre-loaded from the image cache.
        let invites: Vec<MenuEntry> = self
            .data()
            .map(|data| {
                data.guilds
                    .iter()
                    .filter(|guild| self.resolved_guild_access(&guild.id).can_invite())
                    .map(|guild| (guild.id.clone(), guild.name.clone(), guild.avatar_url.clone()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
            .into_iter()
            .map(|(guild_id, guild_name, avatar_url)| {
                let img = avatar_url
                    .as_deref()
                    .and_then(|url| self.images.get(url, 44, cx)); // 22px × PIXEL_RATIO=2
                MenuEntry::item(format!("invite:{guild_id}"), guild_name.clone())
                    .guild_avatar(img, guild_name)
            })
            .collect();
        let mut rows = vec![MenuEntry::item("profile", crate::i18n::tr("friends.showProfile"))
            .icon("icons/solar-user-bold-duotone.svg")];
        if card.can_message {
            rows.push(
                MenuEntry::item("open", crate::i18n::tr("friends.sendMessage"))
                    .icon("icons/solar-chat-round-dots-bold-duotone.svg"),
            );
        }
        rows.push(MenuEntry::separator());
        rows.push(
            MenuEntry::item("note", crate::i18n::tr("friends.addNote"))
                .icon("icons/solar-file-text-bold-duotone.svg")
                .description(crate::i18n::tr("chat.onlyYouCanSee")),
        );
        let mut favorite = MenuEntry::item(
            "favorite",
            if card.favorite { crate::i18n::tr("friends.removeFromFavorites") } else { crate::i18n::tr("friends.addToFavorites") },
        )
        .icon("icons/solar-star-bold-duotone.svg");
        if card.favorite {
            favorite = favorite.accent();
        }
        rows.push(favorite);
        if !invites.is_empty() {
            rows.push(MenuEntry::separator());
            rows.push(
                MenuEntry::item("invite", crate::i18n::tr("friends.inviteToServer"))
                    .icon("icons/lucide-plus.svg")
                    .accent()
                    .submenu(invites),
            );
        }
        rows.push(MenuEntry::separator());
        rows.push(
            MenuEntry::item("confirm-remove", crate::i18n::tr("friends.removeFriend"))
                .icon("icons/solar-user-minus-bold-duotone.svg"),
        );
        rows.push(
            MenuEntry::item("confirm-block", crate::i18n::tr("friends.block"))
                .icon("icons/solar-forbidden-bold-duotone.svg")
                .destructive(),
        );
        rows
    }

    /// Opens the friend's menu at `at` (right click, or under the "more" button).
    pub(crate) fn open_friend_menu(&mut self, id: i64, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let entries = self.friend_menu_entries(id, cx);
        if entries.is_empty() {
            return;
        }
        self.friends_ui.menu_friend = Some(id);
        self.show_menu(crate::menus::Owner::Friend(id), entries, Vec::new(), at, window, cx);
    }

    pub(crate) fn friend_menu_closed(&mut self) {
        self.friends_ui.menu_friend = None;
    }

    pub(crate) fn friend_picked(&mut self, id: i64, action: &str, _menu: &Entity<Menu>, cx: &mut Context<Self>) {
        self.friends_action(action, &id.to_string(), cx);
    }

    /// Opens the remove/block confirm dialog for a target that may not be in the friends list
    /// (the DM profile panel). The username is taken from the open DM participant so the dialog
    /// reads correctly for a non-friend. Mirrors the native `confirm()` in `profile.rs`.
    pub(crate) fn dm_confirm(&mut self, which: Confirm, id: i64, cx: &mut Context<Self>) {
        let username = self
            .data()
            .and_then(|data| data.friends.iter().find(|f| f.friend_id == id).map(|f| f.friend_metadata.username.clone()))
            .or_else(|| {
                self.data().and_then(|data| {
                    data.dms
                        .iter()
                        .filter_map(|dm| dm.participant.as_ref())
                        .find(|p| p.user_id == id)
                        .map(|p| p.username.clone())
                })
            })
            .unwrap_or_default();
        self.friends_ui.confirm = Some((which, id, username));
        cx.notify();
    }

    /// Opens the unblock confirmation with an explicit username (blocked card / profile modal).
    pub(crate) fn confirm_unblock(
        &mut self,
        id: i64,
        username: impl Into<String>,
        cx: &mut Context<Self>,
    ) {
        self.friends_ui.confirm = Some((Confirm::Unblock, id, username.into()));
        cx.notify();
    }

    /// Looks up the pending friend-request id (incoming or outgoing) for a peer user id.
    pub(crate) fn request_id_for(&self, user_id: i64, incoming: bool) -> Option<String> {
        let source = if incoming { &self.stores.incoming_requests } else { &self.stores.outgoing_requests };
        source.get(&user_id.to_string()).and_then(request_id)
    }

    // ----- actions -----------------------------------------------------------------------------

    pub(crate) fn friends_tab(&mut self, tab: &str, cx: &mut Context<Self>) {
        if PRIORITY.contains(&tab) {
            self.friends_ui.selected = tab.to_owned();
            self.friends_ui.manual = true;
            cx.notify();
        }
    }

    /// Opens the DM with a user, creating the channel when there is none yet.
    pub(crate) fn open_dm_with(&mut self, user_id: i64, cx: &mut Context<Self>) {
        let Some(data) = self.data() else { return };
        if user_id <= 0 || user_id == data.me.id {
            return;
        }
        let existing = data.dms.iter().position(|dm| !dm.is_group && dm.participant.as_ref().is_some_and(|p| p.user_id == user_id));
        if let Some(index) = existing {
            self.open_dm_by_user(index, cx);
            return;
        }
        self.run_in_background(
            move |api| api.dm_channel_for_user(user_id),
            move |this, result, cx| match result {
                Ok(channel) if !channel.is_group && !channel.channel_id.is_empty()
                    && channel.participant.as_ref().is_some_and(|p| p.user_id == user_id) => {
                    let channel_id = channel.channel_id.clone();
                    let index = this.data_mut().map(|data| {
                        if let Some(position) = data.dms.iter().position(|dm| dm.channel_id == channel_id) {
                            position
                        } else {
                            data.dms.push(channel);
                            data.dms.len() - 1
                        }
                    });
                    if let Some(index) = index {
                        this.open_dm_by_user(index, cx);
                    }
                }
                Ok(_) | Err(_) => {},
            },
            cx,
        );
    }

    /// The effective favourite flag for a friend (optimistic override, else the gateway row).
    pub(crate) fn friend_is_favorite(&self, id: i64) -> bool {
        self.friends_ui
            .favorites
            .get(&id)
            .copied()
            .flatten()
            .or_else(|| self.data().and_then(|data| data.friends.iter().find(|f| f.friend_id == id).map(|f| f.is_favorite)))
            .unwrap_or(false)
    }

    pub(crate) fn friend_can_open(&self, id: i64) -> bool {
        self.data().is_some_and(|data| {
            data.friends.iter().any(|friend| {
                friend.friend_id == id
                    && !friend.is_blocked
                    && (friend.friend_metadata.allow_direct_messages.as_deref() != Some("none")
                        || data.dms.iter().any(|dm| !dm.is_group && dm.participant.as_ref().is_some_and(|p| p.user_id == id)))
            })
        })
    }

    /// One entry point for everything the page can do (kinds as in the Slint `friends-action`).
    pub(crate) fn friends_action(&mut self, kind: &str, value: &str, cx: &mut Context<Self>) {
        if kind == "send" {
            if !self.guard_moderation(crate::moderation_ui::Action::FriendRequest, None, cx) { return; }
            let own = self.data().map(|data| data.me.username.clone()).unwrap_or_default();
            let message = request_reason(value, &own);
            if !message.is_empty() {
                self.toast(ToastKind::Error, crate::i18n::tr("dm.friendRequestFailed"), message, cx);
                return;
            }
        }
        match kind {
            // Right-click "show profile": open the centered profile modal for this friend.
            "profile" => {
                if let Ok(id) = value.parse::<i64>() {
                    // Friends are users (not bots), so is_bot = false; is_self guards the fetch.
                    let is_self = self.data().is_some_and(|data| data.me.id == id);
                    self.open_profile_modal_for(id, false, is_self, cx);
                }
                return;
            }
            // "Not ekle": open the profile modal with the note editor already open + focused.
            "note" => {
                if let Ok(id) = value.parse::<i64>() {
                    let is_self = self.data().is_some_and(|data| data.me.id == id);
                    self.open_profile_modal_for(id, false, is_self, cx);
                    self.open_profile_note(cx);
                    cx.notify();
                }
                return;
            }
            "confirm-remove" | "confirm-block" => {
                if let Ok(id) = value.parse::<i64>() {
                    if let Some(username) = self.data().and_then(|data| {
                        data.friends
                            .iter()
                            .find(|f| f.friend_id == id)
                            .map(|f| f.friend_metadata.username.clone())
                    }) {
                        let which = if kind == "confirm-remove" { Confirm::Remove } else { Confirm::Block };
                        self.friends_ui.confirm = Some((which, id, username));
                        cx.notify();
                    }
                }
                return;
            }
            "open" => {
                if let Ok(id) = value.parse::<i64>() {
                    if self.friend_can_open(id) {
                        self.open_dm_with(id, cx);
                    }
                }
                return;
            }
            "tab" => return self.friends_tab(value, cx),
            _ => {}
        }
        let Some(action) = self.resolve_action(kind, value) else { return };
        if let Action::Favorite(id, desired) = action {
            self.update_favorite(id, desired, cx);
            return;
        }
        if self.friends_ui.busy || self.data().is_none() {
            return;
        }
        self.friends_ui.busy = true;
        let revision = self.friends_ui.revision;
        cx.notify();
        let work = action.clone();
        self.run_in_background(
            move |api| work.execute(&api),
            move |this, result, cx| {
                this.friends_ui.busy = false;
                        match result {
                    Ok(()) => {
                        this.apply_success(&action, revision);
                        if matches!(action, Action::Send(_)) {
                            this.friends_ui.add_open = false;
                            this.friends_ui.add_input.update(cx, |input, cx| input.clear(cx));
                        }
                        if matches!(action, Action::Remove(_) | Action::Block(_) | Action::Unblock(_)) {
                            this.friends_ui.confirm = None;
                        }
                    }
                    Err(_) => {},
                }
                cx.notify();
            },
            cx,
        );
    }

    fn resolve_action(&self, kind: &str, value: &str) -> Option<Action> {
        if kind == "send" {
            let username = value.trim();
            return (!username.is_empty()).then(|| Action::Send(username.into()));
        }
        if matches!(kind, "accept" | "reject" | "cancel") {
            let incoming = kind != "cancel";
            return self
                .request_rows(incoming)
                .iter()
                .any(|row| request_id(row).as_deref() == Some(value))
                .then(|| {
                    if kind == "cancel" {
                        Action::Cancel(value.into())
                    } else {
                        Action::Respond(value.into(), kind == "accept")
                    }
                });
        }
        let id = value.parse::<i64>().ok().filter(|id| *id > 0)?;
        if kind == "block" {
            return (!self.stores.blocked_users.contains_key(&id.to_string())).then_some(Action::Block(id));
        }
        let data = self.data()?;
        let friend = data.friends.iter().find(|friend| friend.friend_id == id)?;
        match kind {
            "favorite" if !friend.is_blocked => {
                let current = match self.friends_ui.favorites.get(&id) {
                    Some(Some(optimistic)) => *optimistic,
                    _ => friend.is_favorite,
                };
                Some(Action::Favorite(id, !current))
            }
            "remove" => Some(Action::Remove(id)),
            "unblock" if friend.is_blocked => Some(Action::Unblock(id)),
            _ => kind
                .strip_prefix("invite:")
                .filter(|guild| self.resolved_guild_access(guild).can_invite())
                .map(|guild| Action::Invite(id, guild.to_string())),
        }
    }

    fn apply_success(&mut self, action: &Action, revision: u64) {
        // A newer socket event is authoritative, even if the HTTP answer arrives later.
        if self.friends_ui.revision != revision {
            return;
        }
        match action {
            Action::Favorite(..) | Action::Send(_) | Action::Invite(..) => {}
            Action::Remove(id) => {
                if let Some(data) = self.data_mut() {
                    data.friends.retain(|friend| friend.friend_id != *id);
                }
            }
            Action::Block(id) => {
                if let Some(friend) = self.data_mut().and_then(|d| d.friends.iter_mut().find(|f| f.friend_id == *id)) {
                    friend.is_blocked = true;
                }
                self.stores.blocked_users.insert(id.to_string(), serde_json::json!({ "user_id": id }));
            }
            Action::Unblock(id) => {
                if let Some(friend) = self.data_mut().and_then(|d| d.friends.iter_mut().find(|f| f.friend_id == *id)) {
                    friend.is_blocked = false;
                }
                self.stores.blocked_users.remove(&id.to_string());
            }
            Action::Respond(id, _) | Action::Cancel(id) => {
                self.stores.incoming_requests.retain(|_, row| request_id(row).as_ref() != Some(id));
                self.stores.outgoing_requests.retain(|_, row| request_id(row).as_ref() != Some(id));
            }
        }
    }

    fn update_favorite(&mut self, id: i64, desired: bool, cx: &mut Context<Self>) {
        if self.data().is_none() || self.friends_ui.favorites.contains_key(&id) {
            return;
        }
        self.friends_ui.favorites.insert(id, Some(desired));
        cx.notify();
        let action = Action::Favorite(id, desired);
        self.run_in_background(
            move |api| action.execute(&api),
            move |this, result, cx| {
                let optimistic = this.friends_ui.favorites.remove(&id).flatten();
                if result.is_ok() && optimistic.is_some() {
                    if let Some(friend) = this.data_mut().and_then(|d| d.friends.iter_mut().find(|f| f.friend_id == id)) {
                        friend.is_favorite = desired;
                    }
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(crate) fn friend_add_submit(&mut self, cx: &mut Context<Self>) {
        let username = self.friends_ui.add_input.read(cx).text().to_owned();
        let own = self.data().map(|data| data.me.username.clone()).unwrap_or_default();
        if self.friends_ui.busy || !request_reason(&username, &own).is_empty() {
            return;
        }
        self.friends_action("send", &username, cx);
    }
}

fn request_reason(username: &str, own_handle: &str) -> &'static str {
    let username = username.trim();
    if username.is_empty() {
        crate::i18n::tr("friends.usernameRequired")
    } else if username.to_lowercase() == own_handle.trim_start_matches('@').to_lowercase() {
        crate::i18n::tr("friends.cannotAddYourself")
    } else {
        ""
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Action {
    Send(String),
    Favorite(i64, bool),
    Remove(i64),
    Unblock(i64),
    Block(i64),
    Invite(i64, String),
    Respond(String, bool),
    Cancel(String),
}

impl Action {
    fn execute(&self, api: &AppApi) -> Result<(), crate::api::ApiError> {
        match self {
            Self::Send(username) => {
                api.send_friend_request(username)?;
            }
            Self::Respond(id, accepted) => {
                api.respond_friend_request(id, if *accepted { "accepted" } else { "rejected" })?;
            }
            Self::Cancel(id) => {
                api.cancel_friend_request(id)?;
            }
            Self::Remove(id) => {
                api.remove_friend(*id)?;
            }
            Self::Block(id) => {
                api.execute_react(
                    "auth.AuthAPI.blockUser",
                    Request { values: &[("userId", Some(serde_json::json!(id)))], ..Default::default() },
                )?
                .json::<Value>()?;
            }
            Self::Invite(id, guild) => {
                let id = id.to_string();
                api.execute_react(
                    "invites.sendGuildInvite",
                    Request {
                        bindings: &[("guildId", guild), ("userId", &id)],
                        values: &[("payload", Some(serde_json::json!({})))],
                        ..Default::default()
                    },
                )?
                .json::<Value>()?;
            }
            Self::Favorite(id, favorite) => {
                let id = id.to_string();
                let endpoint = if *favorite { "friends.addToFavorites" } else { "friends.removeFromFavorites" };
                api.execute_react(endpoint, Request { bindings: &[("friendId", &id)], ..Default::default() })?
                    .json::<Value>()?;
            }
            Self::Unblock(id) => {
                let id = id.to_string();
                api.execute_react(
                    "auth.AuthAPI.unblockUser",
                    Request { bindings: &[("userId", &id)], ..Default::default() },
                )?
                .json::<Value>()?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> (Vec<&'static str>, [usize; 5]) {
        (PRIORITY.to_vec(), [0; 5])
    }

    /// `select_available` without gpui entities: the same rule on a bare pair.
    fn pick(selected: &str, manual: bool, counts: &[usize; 5]) -> String {
        let available = |tab: &str| PRIORITY.iter().position(|id| *id == tab).is_some_and(|index| counts[index] > 0);
        if !manual || !available(selected) {
            PRIORITY.iter().enumerate().find(|(index, _)| counts[*index] > 0).map_or("all", |(_, tab)| *tab).into()
        } else {
            selected.into()
        }
    }

    #[test]
    fn priority_picks_the_first_tab_with_entries() {
        let _ = state();
        assert_eq!(pick("all", false, &[0, 1, 2, 0, 0]), "pending");
        assert_eq!(pick("all", false, &[1, 1, 2, 0, 0]), "online");
        assert_eq!(pick("all", true, &[2, 1, 2, 0, 0]), "all");
        assert_eq!(pick("online", true, &[0, 2, 3, 1, 1]), "pending");
        assert_eq!(pick("online", true, &[0; 5]), "all");
    }

    #[test]
    fn search_is_case_insensitive_and_empty_keeps_all() {
        assert!(matches("ark", "Arkadaş", "peer"));
        assert!(matches("peer", "Arkadaş", "PEER"));
        assert!(matches("  ", "Arkadaş", "peer"));
        assert!(!matches("missing", "Arkadaş", "peer"));
    }
}
