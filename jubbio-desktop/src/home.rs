//! The signed-in shell: server rail on the left; next to it either the home columns (direct messages and
//! the friends list) or a server page (`server.rs`). Data comes from the same REST calls as the Slint
//! client (`dashboard.rs`), loaded on background threads.
use crate::app_api::{
    AppApi, ChannelCategory, ChatScope, CurrentUser, DMChannel, Friend, GuildSummary, Message, MessageQuery,
    OutgoingMessage,
};
use crate::chat::messages::ChatHistory;
use crate::input::{Cancel, Submit, TextInput};
use crate::media::Images;
use crate::session::RestoreError;
use crate::theme::Theme;
use crate::ui::GifHover;
use gpui::{
    div, list, prelude::*, px, AnyElement, Context, ElementId, FontWeight, IntoElement, ListAlignment, ListState,
    MouseButton, ObjectFit, Render, Rgba, ScrollHandle, SharedString, Window,
};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Instant;

/// Retry only the first history read. The caller still checks the session and
/// history epoch before applying the page after a channel or account switch.
async fn initial_history(
    session: crate::C,
    guild: Option<&str>,
    channel: &str,
) -> Result<crate::app_api::MessagesPage, crate::app_api::ApiError> {
    use std::time::Duration;
    let query = MessageQuery::history_page();
    let mut delays = [400, 1200].into_iter();
    loop {
        let result = AppApi::for_session(session.clone(), 0).and_then(|api| match guild {
            Some(guild) => api.list_messages(guild, channel, &query),
            None => api.list_dm_messages(channel, &query),
        });
        let Err(error) = &result else { return result };
        let scope = if guild.is_some() { "guild" } else { "dm" };
        let reason = match error.code.as_deref() {
            Some(code @ ("AUTHORIZATION_UNAVAILABLE" | "CLIENT_TRANSPORT_ERROR" | "HISTORY_DECODE"
                | "SESSION_INVALID" | "AUTH_REFRESH_UNAVAILABLE")) => code,
            _ if error.status.is_some() => "http",
            _ => "local",
        };
        crate::diagnostics::record(&format!(
            "history scope={scope} attempt={} status={:?} reason={reason}", 3 - delays.len(), error.status
        ));
        let Some(ms) = delays.next() else { return result };
        let delay = match error.status {
            Some(429) => match error.retry_after {
                Some(wait) if wait <= Duration::from_secs(5) => wait.max(Duration::from_millis(ms)),
                _ => return result,
            },
            Some(408 | 500 | 502 | 503 | 504) => Duration::from_millis(ms),
            None if matches!(reason, "CLIENT_TRANSPORT_ERROR" | "AUTH_REFRESH_UNAVAILABLE") => Duration::from_millis(ms),
            _ => return result,
        };
        gpui::Timer::after(delay).await;
    }
}

pub struct HomeData {
    pub session: crate::C,
    pub me: CurrentUser,
    pub guilds: Vec<GuildSummary>,
    pub dms: Vec<DMChannel>,
    pub friends: Vec<Friend>,
}

#[derive(Clone)]
pub enum Fetch<T> {
    Loading,
    Failed(String),
    Ready(T),
}

/// Infinite-scroll "load older messages" state for one open channel/DM (React `useChatMessages`
/// `pageInfo` + `isLoadingOlder`). Lives beside the message list so it survives re-renders.
///
/// `has_more` mirrors React `pageInfo.has_next`: true while older messages may still be fetched.
/// Default is false so the first page's `page_info` turns it on explicitly; `oldest_cursor` is the
/// before-cursor for the next older page (`page_info.next_cursor`). `epoch` is bumped on every
/// channel/DM switch and first-page (re)load so a late older-page response for a channel the user
/// already left is dropped.
#[derive(Default)]
pub struct Pagination {
    pub has_more: bool,
    pub loading_older: bool,
    pub oldest_cursor: Option<String>,
    pub epoch: u64,
    /// The id and item-index of the first (oldest) rendered MESSAGE at the last paint, so
    /// `sync_chat_list` can tell a front insert (older page and/or the oldest-page header)
    /// from a channel switch / newest append, and `splice` exactly the
    /// changed leading rows instead of `reset` — the splice shifts the scroll anchor so the view
    /// does not jump when the list grows upward. `last_first_index` is how many leading rows sat
    /// above that message last paint (the splice's `old_range` width).
    pub last_first_id: Option<String>,
    /// The newest rendered message, used to distinguish real appends from prepended history.
    pub last_last_id: Option<String>,
    pub last_first_index: usize,
    pub last_item_count: usize,
    /// Identity hash of every row at the last paint, to tell exactly which rows changed.
    pub last_keys: Vec<u64>,
    /// The `epoch` the list was last sized for. A different epoch means the messages were replaced
    /// (channel switch, fresh first page, "around" page), so the list restarts from scratch.
    pub synced_epoch: Option<u64>,
    /// The last first-page load marked an unread divider the list should open at (consumed once).
    pub reveal_marker: bool,
    pub jump: Option<String>,
    pub around_history: bool,
    pub loading_newer: bool,
    pub newer_arrived: bool,
    pub preserve_tail: bool,
    pub newer_retry: Option<Instant>,
    pub highlight: Option<(String, Instant)>,
}

/// A server page: its channels, the open channel and that channel's messages.
pub struct ServerState {
    pub guild: usize,
    pub channels: Fetch<Vec<ChannelCategory>>,
    pub channel: Option<String>,
    pub messages: Fetch<ChatHistory>,
    pub scroll: ScrollHandle,
    /// Persistent, variable-height virtualized message list (`chat/messages.rs`). Kept on the state
    /// so measured item heights and scroll position survive presence/typing re-renders; only
    /// `reset` when the item COUNT changes (channel switch or a new message), which with
    /// `ListAlignment::Bottom` sticks the view to the newest message — matching the old
    /// `scroll_to_bottom()` behaviour. `list()` draws only viewport + overdraw items.
    pub messages_list: ListState,
    /// "Load older messages" pagination state for the open channel (see [`Pagination`]).
    pub pagination: Pagination,
    pub members: Fetch<Vec<crate::server::Line>>,
    pub show_members: Option<bool>,
    /// Scroll handles for the channel list and member list (thin overlay scrollbar).
    pub(crate) channels_list: ListState,
    pub(crate) sidebar_rows: Vec<crate::server::sidebar::SidebarRow>,
    pub(crate) sidebar_row_keys: Vec<crate::server::sidebar::SidebarRowKey<'static>>,
    pub(crate) sidebar_layout: Option<crate::server::sidebar::SidebarLayout>,
    pub(crate) joined_request: crate::server::sidebar::JoinedRequest,
    pub(crate) collapsed_categories: std::collections::HashSet<String>,
    pub(crate) channel_sidebar_dialog: Option<crate::server::sidebar::SidebarDialog>,
    pub(crate) channel_topic_open_for: Option<String>,
    pub(crate) url_channel: Option<crate::url_channel::Prompt>,
    pub(crate) sidebar_show_all_channels: bool,
    pub(crate) orientation: Option<crate::server::sidebar::OrientationPanel>,
    pub members_list: ListState,
    pub(crate) members_keys: crate::members_sidebar::MemberKeys,
    pub members_cursor: Option<String>,
    pub(crate) member_pages: crate::members_presence::MemberPages,
    pub members_request: u64,
    pub members_loading_more: bool,
    /// Member count to restore after a refresh so pages loaded by scrolling are not lost.
    pub members_target: usize,
    /// Forum state for the open channel. `Some` only while the open channel is a forum (`forum.rs`,
    /// React `ForumPanel`): holds the post list, tags, settings and the open post (detail view).
    /// `None` for a text channel. When a forum post is open, `channel` above is swapped to the
    /// post's `thread_channel_id` so the chat composer and message load target the thread, exactly
    /// as React renders the `Chat` component with the thread channel id.
    pub forum: Option<crate::forum::ForumState>,
}

impl ServerState {
    pub(crate) fn set_channels(&mut self, channels: Fetch<Vec<ChannelCategory>>) {
        if self.url_channel.as_ref().is_some_and(|p| !crate::url_channel::contains(&channels, &p.channel)) {
            self.url_channel = None;
        }
        self.channels = channels;
        self.joined_request = Default::default();
        self.sidebar_layout = None;
    }
}

/// How long the jump-to-message highlight wash stays on a row (React uses 2500ms).
pub const HIGHLIGHT_MS: u128 = 2500;

/// An open direct message conversation.
pub struct DmState {
    pub index: usize,
    pub messages: Fetch<ChatHistory>,
    pub scroll: ScrollHandle,
    /// Persistent virtualized message list — see [`ServerState::messages_list`].
    pub messages_list: ListState,
    /// "Load older messages" pagination state for the open DM (see [`Pagination`]).
    pub pagination: Pagination,
    /// The participant's badges and mutual friends for the right-hand profile panel. Fetched once
    /// per open DM and reset here, so switching to another conversation reloads them (React keys
    /// `DMUserProfile` by `channel_id`). The `i64` is the participant the data was fetched for, to
    /// drop a late response that arrives after the user switched DMs.
    pub profile: crate::dm_profile::ProfileData,
    pub group_members: Option<crate::group_members::GroupMembers>,
}

pub enum Load {
    Loading,
    /// No saved login: the sign-in screen is not ported yet.
    SignedOut,
    Failed(String),
    Ready(HomeData),
}

pub struct HomeView {
    pub(crate) home_sidebar: crate::sidebar::State,
    pub(crate) characters: Option<crate::tasks::characters::State>,
    pub(crate) load: Load,
    pub(crate) startup: crate::startup::Startup,
    /// Window-level focus handle. Clicking on any non-interactive area focuses this,
    /// which moves focus away from any TextInput (blur on click-outside).
    pub focus_handle: gpui::FocusHandle,
    /// `None` is the home tile, `Some(i)` the i-th server.
    pub selected: Option<usize>,
    pub server: Option<ServerState>,
    pub dm: Option<DmState>,
    pub images: Images,
    pub composer: gpui::Entity<TextInput>,
    /// Unsent composer text per channel (React `draftStore`) and the channel the composer currently shows.
    pub(crate) drafts: crate::drafts::Drafts,
    pub draft_scope: Option<String>,
    pub(crate) stream_panel: Option<crate::stream_channel::StreamPanel>,
    pub(crate) app_channel: Option<crate::app_channel::AppChannel>,
    pub(crate) app_pump: Option<gpui::Task<()>>,
    pub(crate) app_inbox: Option<crate::app_channel::AppInbox>,
    pub(crate) app_binding: Option<crate::channel_settings::AppBinding>,
    pub(crate) voice_rec: Option<crate::chat::voice_message::VoiceRec>,
    pub(crate) message_search: crate::chat::search::SearchState,
    pub(crate) message_pins: crate::chat::pins::PinsState,
    pub(crate) inbox: crate::inbox::InboxUi,
    pub(crate) composer_attachments: std::collections::HashMap<String, Vec<std::path::PathBuf>>,
    pub gateway: Option<crate::gateway::Gateway>,
    pub(crate) realtime: crate::realtime::RealtimeState,
    pub auth: crate::auth::AuthUi,
    pub(crate) device_alerts: crate::device_alerts::Inbox,
    pub(crate) api_feedback_task: Option<gpui::Task<()>>,
    pub unread: crate::unread::Unread,
    pub(crate) panes: Option<crate::panes::Panes>,
    pub(crate) gallery: Option<crate::gallery::Gallery>,
    pub(crate) gallery_focus: gpui::FocusHandle,
    /// Width of the window in px, kept for layouts sized in `vw` (attachment grids).
    pub(crate) viewport_w: f32,
    pub(crate) viewport_h: f32,
    pub(crate) scale_factor: f32,
    pub(crate) reaction_hover: crate::reaction_hover::ReactionSummaries,
    /// READY rows of the guilds (channels and categories included), the source of the channel lists.
    pub(crate) guild_rows: HashMap<String, serde_json::Value>,
    pub(crate) guild_access_sync: crate::guild_access::Sync,
    pub(crate) guild_actions: crate::guild_actions::State,
    /// The armed round of the name-style requests (`name_style/pump.rs`).
    pub(crate) tag_refresh: Option<gpui::Task<()>>,
    pub(crate) name_style_timer: Option<gpui::Task<()>>,
    /// The self-update (`updater/`).
    pub(crate) updater: crate::updater::Updater,
    pub(crate) overlay: crate::overlay::runtime::State,
    pub(crate) forum_unread: crate::forum_unread::State,
    /// `NotInListBar`: the request that adds the open channel to the member's list is running.
    pub(crate) not_in_list_busy: bool,
    pub(crate) channel_sync: crate::guild_channels::GuildChannels,
    pub(crate) user_popover: Option<crate::user_popover::UserPopoverState>,
    pub(crate) member_edit: Option<crate::members_sidebar::edit::MemberEdit>,
    /// The user panel's menu: open, asking to confirm the log out, status list open, current status.
    pub menu_open: bool,
    pub menu_confirm: bool,
    pub status_open: bool,
    pub status: i64,
    pub(crate) user_menu_state: crate::user_menu::UserMenuState,
    pub(crate) profile_suggestions: crate::profile_suggestions::ProfileSuggestions,
    /// Everything the gateway sends besides messages: folders, notification settings, voice states.
    pub stores: crate::gw_stores::GatewayStores,
    pub expanded: HashSet<String>,
    pub open_menu: Option<crate::menus::OpenMenu>,
    pub(crate) dm_menu: crate::dm_cards::menu::State,
    pub(crate) announcements: crate::chat::announcement::State,
    pub(crate) message_ui: crate::chat::message_overlays::State,
    pub nav: crate::navigation::History,
    pub(crate) route_motion: crate::navigation::RouteMotion,
    pub shell: crate::shell::Shell,
    /// Whether the right-hand DM profile panel is shown (React `DMPage` `showUserProfile`, default
    /// open on a desktop-width window). The DM header's users-group "toggle profile" button
    /// (`chat/messages.rs`) flips this, and `render_body`'s DM branch binds the panel's visibility
    /// to it.
    pub dm_profile_open: bool,
    pub friends_ui: crate::friends::FriendsUi,
    /// A refresh of the member list is queued (presence or membership changed).
    pub members_stale: bool,
    pub reply: Option<crate::actions::Reply>,
    pub editing: Option<String>,
    /// Channel that accepts files dropped anywhere in the window; set while the chat body renders.
    pub(crate) chat_drop_target: std::cell::RefCell<Option<String>>,
    /// React `mentionOnReply` toggle in the reply bar (default on). When on, replying to someone
    /// else's message pings them. In-memory; React persists it to localStorage.
    pub mention_on_reply: bool,
    /// Last time a typing event was POSTed for the open channel, to throttle like React (~once / 3s).
    pub last_typing_sent: Option<std::time::Instant>,
    /// Spoilers that were clicked open and code blocks that were expanded.
    pub revealed: HashSet<String>,
    /// Typing indicators: channel_id → (user_id → last_typed_at). Entries older than 10 s are stale.
    pub typing: HashMap<String, HashMap<String, Instant>>,
    /// `rememberPendingDMPreview`: the preview of a message that arrived before its conversation is known (newest 50).
    pub(crate) pending_dm_previews: Vec<(String, crate::app_api::DMLastMessage)>,
    /// The centered user-profile modal (`profile_modal.rs`, React `ProfileModal` / Slint
    /// `ProfileModal`): `Some` while open, holding the user it was opened for and its transient UI
    /// state. Opened by clicking a person (DM header avatar/name, DM profile panel avatar).
    pub profile_modal: Option<crate::profile_modal::ProfileModalState>,
    /// The "find or start a chat" dialog (`start_chat.rs`): `Some` while open.
    pub start_chat: Option<crate::start_chat::StartChatState>,
    /// The Jubit tasks & rewards page (`tasks.rs`, React `TasksContent`): `Some` while that page
    /// is the open body. Mutually exclusive with `server`/`dm` (opening it clears both).
    pub tasks: Option<crate::tasks::TasksState>,
    /// The live feed page (`feed.rs`, React `LiveFeed`): `Some` while that page is the open body.
    /// Mutually exclusive with `server`/`dm`/`tasks` (opening any clears it, and opening it clears
    /// them).
    pub feed: Option<crate::feed::FeedState>,
    /// The home dashboard page (`dashboard.rs`, React `Dashboard`): `Some` while that page is the
    /// open body. Mutually exclusive with `server`/`dm`/`tasks`/`feed` (opening any clears it, and
    /// opening it clears them).
    pub home_dash: Option<crate::dashboard::DashboardState>,
    /// The server-discovery page (`discover.rs`, React `DiscoverPage`): `Some` while that page is
    /// the open body. Mutually exclusive with the other body pages (opening any clears it, and
    /// opening it clears them).
    pub discover: Option<crate::discover::DiscoverState>,
    /// The app Store page (`app_store.rs`, React `StorePage`): `Some` while that page is the open
    /// body. Mutually exclusive with the other body pages (opening any clears it, and opening it
    /// clears them).
    pub store: Option<crate::app_store::StoreState>,
    /// The store app-detail sub-page (`store_detail.rs`, React `StoreAppDetailPage`): `Some` while
    /// a store card has been opened. It overlays the store page (`store` stays `Some` so returning
    /// shows the same store scroll position); `None` = the store list is showing.
    pub store_detail: Option<crate::store_detail::StoreDetailState>,
    pub(crate) bot_consent: Option<crate::store_oauth::installations::Consent>,
    pub(crate) store_oauth: Option<crate::store_oauth::StoreOAuth>,
    /// The Jubbio Nexus subscription page (`nexus.rs`, React `NexusContent`): `Some` while that
    /// page is the open body. Mutually exclusive with the other body pages.
    pub nexus: Option<crate::nexus::NexusState>,
    /// The "new group" dialog (`create_group.rs`): `Some` while open.
    pub create_group: Option<crate::create_group::CreateGroupState>,
    /// The "edit group DM" dialog (`edit_group.rs`): `Some` while open.
    pub edit_group: Option<crate::edit_group::EditGroupState>,
    /// The "add server" dialog (`create_server.rs`): `Some` while open.
    pub create_server: Option<crate::create_server::CreateServerState>,
    /// The forum create-post dialog (`forum.rs` `ForumCreateState`): `Some` while open.
    pub forum_create: Option<crate::forum::ForumCreateState>,
    /// The forum edit-post dialog (`forum.rs` `ForumEditState`): `Some` while open.
    pub forum_edit: Option<crate::forum::ForumEditState>,
    /// The URL queued for the leave-site warning dialog (`link_warning.rs`): `Some` while the dialog
    /// is shown. A link click sets this instead of opening the URL; "Open" opens it and clears it.
    pub pending_external_url: Option<reqwest::Url>,
    /// The report (şikayet) dialog (`report_dialog.rs`): `Some` while open, holding the target
    /// (message or user) and the transient reason/description state.
    pub report: Option<crate::report_dialog::ReportState>,
    /// The forward-message dialog (`forward_dialog.rs`): `Some` while open, holding the source
    /// message and the transient target-picker state.
    pub forward: Option<crate::forward_dialog::ForwardState>,
    /// The guild-preview / join-flow dialog (`guild_preview.rs`, React `GuildPreviewModal` +
    /// `ApplicationFormDialog`): `Some` while open, opened by clicking a non-member discover card.
    pub(crate) tag_preview_request: Option<(u64, String)>,
    pub guild_preview: Option<crate::guild_preview::GuildPreviewState>,
    pub(crate) guild_suggestions: crate::guild_suggestions::State,
    pub(crate) guild_admin_tools: crate::guild_admin_tools::State,
    pub(crate) guild_shared: Option<Box<crate::shared_guild_actions::Panel>>,
    pub(crate) guild_community: crate::guild_community::State,
    /// The page behind an open overlay, replayed instead of drawn again (`shell_cache.rs`).
    pub(crate) frozen_shell: Option<crate::shell_cache::FrozenShell>,
    /// The frame bench (`JUBBIO_BENCH`), when it runs.
    pub bench: Option<crate::bench::Bench>,
    /// The server-invite dialog opened by a Jubbio invite link (`invite_modal.rs`).
    pub invite_modal: Option<crate::invite_modal::InviteModalState>,
    /// The Ctrl+K quick switcher (`quick_switcher.rs`).
    pub(crate) quick: Option<crate::quick_switcher::Quick>,
    /// The Ctrl+/ keyboard shortcuts overview (`shortcuts.rs`).
    pub(crate) shortcuts_open: bool,
    pub(crate) app_tour: crate::app_tour::TourState,
    /// Scroll of the navigation rail / bottom strip (only one is shown); the app tour reveals its targets.
    pub(crate) rail_scroll: gpui::ScrollHandle,
    pub(crate) rail_drag: crate::rail::RailDrag,
    /// Create / edit folder dialog (`folder_modal.rs`).
    pub(crate) folder_modal: Option<crate::folder_modal::FolderModal>,
    /// The server whose current timeout is shown in the dialog.
    pub(crate) timeout_modal: Option<String>,
    pub(crate) timeout_modal_timer: Option<gpui::Task<()>>,
    /// Account sanctions, composer notice, appeals (`moderation_ui.rs`).
    pub(crate) moderation: Option<crate::moderation_ui::ModerationState>,
    /// "Verify e-mail" request in flight (`banners.rs`).
    pub(crate) email_verification_sending: bool,
    pub(crate) promo_dismissed: Option<(i64, Option<u64>)>,
    /// "What is new" slides (`changelog_ui.rs`).
    pub(crate) changelog: Option<crate::changelog_ui::ChangelogState>,
    /// The reaction-detail dialog (`chat/reactions_dialog.rs`): `Some` while open.
    pub reactions_dialog: Option<crate::chat::reactions_dialog::ReactionsDialogState>,
    /// Persistent scroll + measurement state for the home sidebar's single scrollable list (nav at
    /// index 0, DM cards 1..=n). Kept across renders so the scroll position and per-item heights
    /// survive presence/typing re-renders; only `reset` when the item COUNT actually changes
    /// (`dm_list_len`), never on every frame — a reset drops wheel events until the next paint,
    /// which was the cause of the earlier jerky scroll.
    dm_list: ListState,
    /// The item count the `dm_list` was last sized to (1 + DM rows). A change means the set of rows
    /// changed and the list must be `reset`; an unchanged count means only data within rows moved.
    dm_list_len: usize,
    pub(crate) dm_row_order: crate::dm_cards::DmRowOrder,
    /// Scroll handle for the DM profile side panel's scrollable card column (thin overlay scrollbar).
    pub(crate) dm_profile_scroll: ScrollHandle,
    /// The user settings panel (`user_settings.rs`, React `UserSettingsPanel` +
    /// `SettingPanelLayout`): `Some` while the full-screen settings modal is open. Opened by the
    /// settings gear / user menu; rendered as an overlay layer on top of every body page.
    pub settings: Option<crate::user_settings::SettingsState>,
    pub(crate) crop_atlas_image: Option<std::sync::Arc<gpui::RenderImage>>,
    pub(crate) notification_save_generation: Option<u64>,
    /// The onboarding journey of a member who still has to answer (`member_journey.rs`).
    pub member_journey: Option<crate::member_journey::MemberJourney>,
    /// Servers whose journey was already tried this session.
    pub journey_attempted: std::collections::HashSet<String>,
    /// The server settings panel (`server_settings.rs`, React `ServerSettingsPanel`): `Some` while
    /// the full-screen overlay is open, opened from the server rail's right-click menu.
    pub server_settings: Option<crate::server_settings::ServerSettingsState>,
    /// The channel settings panel (`channel_settings.rs`, React `ChannelSettingsPanel`): `Some`
    /// while open, opened from a channel row's right-click menu.
    pub channel_settings: Option<crate::channel_settings::ChannelSettingsState>,
    /// The category settings panel (`category_settings.rs`, React `CategorySettingsPanel`): `Some`
    /// while open, opened from a category header's right-click menu.
    pub category_settings: Option<crate::category_settings::CategorySettingsState>,
    /// Local voice-session UI state (`voice.rs`, React `voiceStore`): the channel we joined, the
    /// connection status, and the self mute/deafen toggles. The authoritative per-guild roster of
    /// who is in which voice channel lives in `stores.voice_states`; this is only the current
    /// user's own session and the toggle state the HUD renders.
    pub voice: crate::voice::VoiceUi,
    /// DM and group-DM calls (`callStore`).
    pub call: crate::dm_call::CallUi,
}

/// The red count of unread mentions or messages (`ActionButton` badge: min 20px, "9+" above nine), as the kit's
/// `UnreadBadge` in the box and ring that screen uses.
pub fn count_badge(count: u64, ring: Rgba) -> crate::ui::UnreadBadge {
    crate::ui::UnreadBadge::new(0, count).cap(9).metrics(20.0, 20.0, 11.0, 5.0).bold().ring(ring, 2.0)
}

pub fn initial(name: &str) -> SharedString {
    name.chars()
        .next()
        .map(|ch| ch.to_uppercase().to_string())
        .unwrap_or_default()
        .into()
}

/// `DMChannel` title: a group's name or the other person.
pub(crate) fn dm_title(dm: &DMChannel) -> String {
    if dm.is_group {
        if let Some(name) = dm.name.as_deref().filter(|name| !name.is_empty()) {
            return name.to_owned();
        }
        return dm
            .participants
            .iter()
            .map(|user| {
                if user.display_name.is_empty() {
                    user.username.as_str()
                } else {
                    user.display_name.as_str()
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
    }
    dm.participant
        .as_ref()
        .map(|user| {
            if user.display_name.is_empty() {
                user.username.clone()
            } else {
                user.display_name.clone()
            }
        })
        .unwrap_or_default()
}

fn first_unread_in_page(rows: &[Message], after: Option<Option<u64>>) -> Option<&str> {
    let after = after?;
    rows.iter().filter_map(|message| {
        let id = message.id.parse::<u64>().ok()?;
        after.is_none_or(|last| id > last).then_some((id, message.id.as_str()))
    }).min_by_key(|&(id, _)| id).map(|(_, id)| id)
}

fn latest_ack_id(rows: &[Message]) -> Option<String> {
    rows.iter().max_by_key(|row| row.id.parse::<u64>().unwrap_or_default()).map(|row| row.id.clone())
}

pub fn load_data(session: crate::C, me: CurrentUser) -> Result<HomeData, RestoreError> {
    Ok(HomeData {
        session,
        me,
        guilds: Vec::new(),
        dms: Vec::new(),
        friends: Vec::new(),
    })
}

/// Height of the title bar inside the app.
const TITLE_BAR_IN_APP: f32 = 40.0;

impl HomeView {
    #[cfg(test)]
    pub(crate) fn create(cx: &mut Context<Self>, restore: bool) -> Self {
        Self::build(cx, restore, None)
    }

    pub fn new(cx: &mut Context<Self>, restore: Option<crate::startup::Restore>) -> Self {
        Self::build(cx, true, restore)
    }

    /// The message field of a chat. A thread beside its channel has one of its own.
    pub(crate) fn new_composer(cx: &mut Context<Self>) -> gpui::Entity<TextInput> {
        let composer = cx.new(|cx| TextInput::new("", false, cx).with_inline_emojis().with_composer_mode());
        cx.subscribe(&composer, |this, input, _: &Submit, cx| {
            if this.activate_composer(&input, cx) { this.send(cx); }
        })
        .detach();
        cx.subscribe(&composer, |this, input, _: &Cancel, cx| {
            if this.activate_composer(&input, cx) { this.cancel_compose(cx); }
        })
        .detach();
        // React fires `onTyping` on every keystroke; we throttle the POST to ~once / 3s.
        cx.subscribe(&composer, |this, input, _: &crate::input::Edited, cx| {
            // Restoring a draft edits the field too, and must not change which chat is in use.
            let channel = (this.composer != input).then(|| this.parked_channel().map(str::to_owned)).flatten();
            if this.composer == input || channel.is_some() {
                this.in_pane(channel.as_deref(), |this| if this.composer == input { this.on_composer_edited(cx) });
            }
        })
        .detach();
        composer
    }

    fn build(cx: &mut Context<Self>, restore: bool, pending: Option<crate::startup::Restore>) -> Self {
        let composer = Self::new_composer(cx);
        // Key bindings run before key listeners, so the suggestion list reads Up/Down/Enter/Tab/Escape in an
        // interceptor (before the input's own Enter action would send the message).
        let weak = cx.weak_entity();
        cx.intercept_keystrokes(move |event, window, cx| {
            let _ = weak.update(cx, |this, cx| {
                if this.app_tour.is_active() { return; }
                this.activate_focused_composer(window, cx);
                if this.search_visible() && this.message_search.search_input.read(cx).is_focused(window) {
                    this.search_keyboard(event.keystroke.key.as_str(), window, cx);
                    return;
                }
                if this.composer_autocomplete_key(&event.keystroke, window, cx) {
                    cx.stop_propagation();
                }
            });
        })
        .detach();
        cx.on_app_quit(|view, _| {
            view.drafts.flush();
            view.flush_startup();
            std::future::ready(())
        }).detach();
        cx.on_release(|view, _| {
            view.drafts.flush();
            view.flush_startup();
        }).detach();
        let auth = crate::auth::AuthUi::new(cx);
        let friends_ui = crate::friends::FriendsUi::new(cx);
        let mut view = Self {
            home_sidebar: Default::default(),
            characters: None,
            load: Load::Loading,
            startup: Default::default(),
            focus_handle: cx.focus_handle(),
            selected: None,
            server: None,
            dm: None,
            images: Images::default(),
            composer,
            drafts: Default::default(),
            draft_scope: None,
            voice_rec: None,
            stream_panel: None,
            app_channel: None,
            app_pump: None,
            app_inbox: None,
            app_binding: None,
            message_pins: Default::default(),
            message_search: crate::chat::search::SearchState::new(cx),
            inbox: Default::default(),
            composer_attachments: Default::default(),
            gateway: None,
            realtime: Default::default(),
            auth,
            device_alerts: Default::default(),
            api_feedback_task: None,
            unread: Default::default(),
            panes: None,
            gallery: None,
            gallery_focus: cx.focus_handle(),
            viewport_w: 1280.0,
            viewport_h: 800.0,
            scale_factor: 1.0,
            reaction_hover: Default::default(),
            announcements: Default::default(),
            message_ui: Default::default(),
            guild_rows: HashMap::new(),
            guild_access_sync: Default::default(),
            guild_actions: Default::default(),
            tag_refresh: None,
            name_style_timer: None,
            updater: Default::default(),
            overlay: Default::default(),
            forum_unread: Default::default(),
            not_in_list_busy: false,
            channel_sync: Default::default(),
            user_popover: None,
            member_edit: None,
            menu_open: false,
            menu_confirm: false,
            status_open: false,
            user_menu_state: Default::default(),
            profile_suggestions: Default::default(),
            status: 1,
            stores: Default::default(),
            expanded: HashSet::new(),
            open_menu: None,
            dm_menu: Default::default(),
            nav: Default::default(),
            route_motion: Default::default(),
            shell: Default::default(),
            dm_profile_open: crate::dm_profile::pref::show_user_profile(),
            friends_ui,
            members_stale: false,
            reply: None,
            editing: None,
            chat_drop_target: std::cell::RefCell::new(None),
            mention_on_reply: true,
            last_typing_sent: None,
            revealed: HashSet::new(),
            typing: HashMap::new(),
            pending_dm_previews: Vec::new(),
            profile_modal: None,
            start_chat: None,
            tasks: None,
            feed: None,
            home_dash: None,
            discover: None,
            store: None,
            store_detail: None,
            bot_consent: None,
            store_oauth: None,
            nexus: None,
            create_group: None,
            edit_group: None,
            create_server: None,
            forum_create: None,
            forum_edit: None,
            pending_external_url: None,
            report: None,
            forward: None,
            tag_preview_request: None,
            guild_preview: None,
            guild_suggestions: Default::default(),
            guild_admin_tools: Default::default(),
            guild_shared: None,
            guild_community: Default::default(),
            frozen_shell: None,
            bench: None,
            invite_modal: None,
            quick: None,
            shortcuts_open: false,
            app_tour: Default::default(),
            rail_scroll: gpui::ScrollHandle::new(),
            rail_drag: Default::default(),
            folder_modal: None,
            timeout_modal: None,
            timeout_modal_timer: None,
            moderation: None,
            email_verification_sending: false,
            promo_dismissed: None,
            changelog: None,
            reactions_dialog: None,
            dm_list: ListState::new(0, ListAlignment::Top, px(0.0)),
            dm_list_len: 0,
            dm_row_order: Default::default(),
            dm_profile_scroll: ScrollHandle::new(),
            settings: None,
            crop_atlas_image: None,
            notification_save_generation: None,
            member_journey: None,
            journey_attempted: Default::default(),
            server_settings: None,
            channel_settings: None,
            category_settings: None,
            voice: crate::voice::VoiceUi::restored(),
            call: Default::default(),
        };
        if !restore {
            return view;
        }
        // Debug aid for screenshots of the sign-in screen: JUBBIO_FORCE_LOGIN=accounts|form.
        if let Ok(step) = std::env::var("JUBBIO_FORCE_LOGIN") {
            view.finish_load(Err(RestoreError::NoSession), cx);
            if step == "form" {
                view.auth.step = crate::auth::Step::Form;
            }
            return view;
        }
        if let Some(page) = crate::bench::requested() {
            view.bench_start(page, cx);
            return view;
        }
        view.startup.enable();
        view.start_restore(pending.unwrap_or_else(|| crate::startup::restore(Instant::now())), cx);
        view
    }

    /// Waits for `work` (a restore or a login) and shows its result.
    pub fn begin(&mut self, work: gpui::Task<Result<HomeData, RestoreError>>, cx: &mut Context<Self>) {
        self.reset_conversation(cx);
        self.profile_suggestions.reset_views();
        self.clear_account_suggestions();
        self.startup.reset();
        self.delay_logo(Instant::now(), cx);
        self.menu_open = false;
        self.menu_confirm = false;
        self.status_open = false;
        self.user_menu_state = Default::default();
        self.reset_account_popovers(cx);
        self.stop_gateway();
        self.prepare_route(&crate::navigation::Route::Friends, cx);
        self.nav = Default::default();
        self.guild_actions = Default::default();
        self.members_stale = false;
        self.stores = Default::default();
        self.name_style_reset();
        self.announcements = Default::default();
        self.message_ui = Default::default();
        self.home_sidebar = Default::default();
        self.characters = None;
        self.voice = crate::voice::VoiceUi::restored();
        self.unread = Default::default();
        self.dm_menu = Default::default();
        let generation = self.realtime.generation;
        self.device_alerts = Default::default();
        self.load = Load::Loading;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation == generation {
                    this.finish_load(result, cx);
                }
            });
        })
        .detach();
    }

    pub(crate) fn finish_load(&mut self, result: Result<HomeData, RestoreError>, cx: &mut Context<Self>) {
        self.device_alerts = Default::default();
        self.load = match result {
            Ok(mut data) => {
                self.adopt_cached_state(&mut data);
                self.invalidate_home_panes(cx);
                // Feature gates use the shared subscription store from the first signed-in frame.
                self.stores.subscription = data.me.subscription.clone().filter(serde_json::Value::is_object);
                self.drafts = crate::drafts::Drafts::load(crate::store::drafts_path(&crate::api::base_url(), data.me.id));
                Load::Ready(data)
            }
            Err(RestoreError::NoSession) => {
                self.startup.reset();
                self.invalidate_home_panes(cx);
                self.show_login(cx);
                Load::SignedOut
            }
            Err(RestoreError::Unavailable(message)) => Load::Failed(message),
        };
        self.merge_dm_pins();
        self.merge_dm_notifications(cx);
        if matches!(self.load, Load::Ready(_)) {
            self.nav = crate::navigation::History::starting_at(crate::navigation::Route::Home);
            self.open_home(cx);
        }
        if let Load::Ready(data) = &self.load {
            self.app_tour.enabled = true;
            self.status = crate::user_menu::status_value(&data.me.presence_status);
            self.expanded = crate::rail::load_expanded(data.me.id);
            crate::theme::apply_settings(&data.me.settings, crate::theme::system_is_light(cx.window_appearance()));
            self.voice.prefs = crate::voice::prefs::Prefs::from_settings(&data.me.settings);
            // The web's quick menu remembers the last device locally; REST wins once it has a value.
            let (input, output) = crate::voice::prefs::load_devices();
            if self.voice.prefs.input_device == crate::voice::prefs::DEFAULT {
                if let Some(id) = input {
                    self.voice.prefs.input_device = id;
                }
            }
            if self.voice.prefs.output_device == crate::voice::prefs::DEFAULT {
                if let Some(id) = output {
                    self.voice.prefs.output_device = id;
                }
            }
            crate::voice::devices::set_output(&self.voice.prefs.output_device);
            if self.voice.prefs.input_device != crate::voice::prefs::DEFAULT
                || self.voice.prefs.output_device != crate::voice::prefs::DEFAULT {
                self.refresh_voice_devices(cx);
            }
            self.moderation_start(cx);
        }
        if matches!(self.load, Load::Ready(_)) {
            self.refresh_subscription_status(cx);
            self.overlay_load(cx);
        }
        // Debug aids for screenshots: JUBBIO_OPEN_SERVER / JUBBIO_OPEN_DM open the n-th one at start.
        if let Some(index) = std::env::var("JUBBIO_OPEN_SERVER")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
        {
            self.select_by_user(Some(index), cx);
        }
        // JUBBIO_GALLERY_VIDEO=<https url> opens the gallery on that video (the player check).
        if let Ok(url) = std::env::var("JUBBIO_GALLERY_VIDEO") {
            let att = crate::app_api::Attachment {
                id: "debug".into(),
                filename: "video.mp4".into(),
                content_type: "video/mp4".into(),
                url,
                ..Default::default()
            };
            self.gallery = Some(crate::gallery::Gallery::new(std::rc::Rc::new(vec![att]),0));
        }
        if let Some(index) = std::env::var("JUBBIO_OPEN_DM")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
        {
            self.open_dm_by_user(index, cx);
        }
        // Debug aid for screenshots: JUBBIO_OPEN_STORE_APP=<app id> opens that store app's detail.
        if let Ok(app_id) = std::env::var("JUBBIO_OPEN_STORE_APP") {
            self.open_store_by_user(cx);
            self.open_store_detail(app_id, cx);
            // Debug aid for screenshots: open the install dialog even for an app the GUI gate
            // would reject (the public catalog has no GUI app to test against).
            if std::env::var_os("JUBBIO_INSTALL_OPEN").is_some() {
                self.open_install_dialog(cx);
            }
        }
        cx.notify();
    }

    /// Shows the sign-in screen after logging out.
    pub fn sign_out_screen(&mut self, cx: &mut Context<Self>) {
        self.reset_conversation(cx);
        self.profile_suggestions = Default::default();
        self.clear_account_suggestions();
        self.startup.reset();
        self.menu_open = false;
        self.menu_confirm = false;
        self.status_open = false;
        self.user_menu_state = Default::default();
        self.reset_account_popovers(cx);
        self.stop_gateway();
        self.prepare_route(&crate::navigation::Route::Friends, cx);
        self.nav = Default::default();
        self.guild_actions = Default::default();
        self.stores = Default::default();
        self.name_style_reset();
        self.announcements = Default::default();
        self.message_ui = Default::default();
        self.home_sidebar = Default::default();
        self.characters = None;
        self.voice = crate::voice::VoiceUi::restored();
        self.unread = Default::default();
        self.dm_menu = Default::default();
        self.device_alerts = Default::default();
        self.load = Load::SignedOut;
        self.show_login(cx);
        cx.notify();
    }

    /// Like `sign_out_screen` but marks the auth form with a session-expiry banner so the user
    /// understands why they were returned to the login screen (not a manual logout).
    pub fn sign_out_expired(&mut self, cx: &mut Context<Self>) {
        self.sign_out_screen(cx);
        self.auth.session_expired = true;
    }

    pub fn data_mut(&mut self) -> Option<&mut HomeData> {
        match &mut self.load {
            Load::Ready(data) => Some(data),
            _ => None,
        }
    }

    pub fn data(&self) -> Option<&HomeData> {
        match &self.load {
            Load::Ready(data) => Some(data),
            _ => None,
        }
    }

    // ---- navigation ----

    pub fn select(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        let route = match index {
            Some(index) => {
                let Some(guild) = self.data().and_then(|data| data.guilds.get(index)) else {
                    return;
                };
                crate::navigation::Route::Guild(guild.id.clone(), None)
            }
            None => crate::navigation::Route::Friends,
        };
        self.prepare_route(&route, cx);
        self.selected = index;
        self.server = None;
        if let Some(index) = index {
            self.server = Some(ServerState {
                guild: index,
                channels: Fetch::Loading,
                channel: None,
                messages: Fetch::Loading,
                scroll: ScrollHandle::new(),
                messages_list: ListState::new(0, ListAlignment::Bottom, px(0.0)),
                pagination: Pagination::default(),
                members: Fetch::Loading,
                show_members: None,
                channels_list: ListState::new(0, ListAlignment::Top, px(112.0)),
                sidebar_rows: Vec::new(),
                sidebar_row_keys: Vec::new(),
                sidebar_layout: None,
                joined_request: Default::default(),
                collapsed_categories: crate::server::sidebar::load_collapsed_categories(
                    self.data().map(|data| data.me.id),
                ),
                channel_sidebar_dialog: None,
                channel_topic_open_for: None,
                url_channel: None,
                sidebar_show_all_channels: false,
                orientation: None,
                members_list: crate::members_sidebar::list_state(),
                members_keys: Default::default(),
                members_cursor: None,
                member_pages: Default::default(),
                members_request: 0,
                members_loading_more: false,
                members_target: 0,
                forum: None,
            });
            self.show_guild_channels(index, crate::guild_channels::Trigger::Enter, cx);
        }
        self.sync_gateway_subscriptions();
        cx.notify();
    }

    /// Posts the composer's draft and shows a local row until the server confirms it.
    pub(crate) fn send(&mut self, cx: &mut Context<Self>) {
        self.send_with_stickers(Vec::new(), cx);
    }

    pub(crate) fn send_with_stickers(&mut self, stickers: Vec<crate::app_api::stickers::Sticker>, cx: &mut Context<Self>) {
        if self.composer_is_restricted() || self.composer_retry_remaining().is_some()
            || !self.message_channel_permission(crate::chat::message_policy::SEND_MESSAGES) {
            return;
        }
        if self.open_scope().is_some_and(|(_, ch)| self.private_preview_selected(&ch)) { return; }
        if !stickers.is_empty() && self.has_composer_command(cx) { return; }
        if stickers.is_empty() && self.send_composer_command(cx) { return; }
        let text = self.composer.read(cx).text().trim().to_owned();
        self.send_prepared_text(text, stickers, cx);
    }

    pub(crate) fn send_prepared_text(&mut self, text: String, stickers: Vec<crate::app_api::stickers::Sticker>, cx: &mut Context<Self>) {
        let content = crate::chat::emoji::to_shortcodes(&text);
        let limit = self.composer_message_limit();
        if text.encode_utf16().count() > limit || content.len() > limit * 4 {
            let description = if content.len() > limit * 4 { "chat.upload.tooLongBytes" } else { "chat.upload.tooLong" };
            self.toast(crate::auth::ToastKind::Error, crate::i18n::tr(description), "", cx);
            return;
        }
        let Some((guild, channel)) = self.open_scope() else { return };
        if self.private_preview_selected(&channel) || self.message_ui.composer_sending.contains_key(&channel) { return; }
        if !stickers.is_empty() && (self.editing.is_some() || self.composer_attachments.get(&channel).is_some_and(|files| !files.is_empty())) { return; }
        // Keep the preview visible with upload progress until the request settles.
        let from_preview = self.editing.is_none() && self.preview_open_for(&channel)
            && self.composer_attachments.get(&channel).is_some_and(|files| !files.is_empty());
        let files = if self.editing.is_some() { Vec::new() }
            else if from_preview { self.composer_attachments.get(&channel).cloned().unwrap_or_default() }
            else { self.composer_attachments.remove(&channel).unwrap_or_default() };
        if text.is_empty() && files.is_empty() && stickers.is_empty() { return; }
        if from_preview { self.message_ui.preview_sends.insert(channel.clone()); } else { self.dismiss_attachment_preview(cx); }
        let filenames = files.iter().filter_map(|path| {
            self.message_ui.attachment_names.get(&(channel.clone(), path.clone()))
                .map(|name| (path.clone(), name.clone()))
        }).collect();
        let reply = self.reply.take();
        let editing = self.editing.take();
        if editing.is_some() {
            self.restore_composer_draft(cx);
        } else if !from_preview {
            // React: the preview's caption stays in the box until the request settles
            self.clear_composer_command();
            self.clear_message_draft(&channel, cx);
        }
        self.last_typing_sent = None;
        let expiry = if editing.is_none() { self.composer_expiry() } else { (None, None) };
        if editing.is_none() && !from_preview {
            self.clear_composer_expiry();
        }
        let mention_here = std::mem::take(&mut self.message_ui.composer_mention_here)
            && (self.dm.as_ref().is_some_and(|dm| dm.group_members.is_some()) || self.message_channel_permission(524288))
            && text.split_whitespace().any(|word| word == "@here");
        let mention_everyone = std::mem::take(&mut self.message_ui.composer_mention_everyone)
            && guild.is_some() && self.message_channel_permission(524288) && text.split_whitespace().any(|word| word == "@everyone");
        let mentions = (mention_here || mention_everyone).then_some(crate::rest::message::MentionPayload {
            mention_here: mention_here.then_some(true),
            everyone: mention_everyone.then_some(true),
            ..Default::default()
        });
        let draft = crate::chat::composer::PendingSend {
            text, content, files, filenames, reply, editing, expiry, mentions, stickers,
            ..crate::chat::composer::PendingSend::new()
        };
        self.send_chat_draft(guild, channel, draft, cx);
    }

    pub(crate) fn send_chat_draft(&mut self, guild: Option<String>, channel: String, draft: crate::chat::composer::PendingSend, cx: &mut Context<Self>) {
        if !self.guard_message_moderation(guild.as_deref(), cx) { return; }
        let Some(data) = self.data() else { return };
        let session = data.session.clone();
        let retrying = self.message_ui.failed_sends.get(&channel)
            .is_some_and(|rows| rows.iter().any(|failed| failed.id == draft.id));
        let preview = (!retrying && draft.editing.is_none())
            .then(|| Rc::new(draft.preview(&data.me, &channel, guild.as_deref())));
        let crate::chat::composer::PendingSend { content, files, filenames, editing, expiry, nonce, direct, mentions, gif, stickers, .. } = draft.clone();
        let gif_share_session = gif.is_some().then(|| session.clone());
        let reply_to_id = draft.reply.as_ref().map(|reply| reply.id.clone());
        let progress = (!files.is_empty()).then(|| std::sync::Arc::new(std::sync::atomic::AtomicU8::new(0)));
        let blocks_composer = editing.is_some() || progress.is_some();
        if blocks_composer {
            self.message_ui.composer_sending.insert(channel.clone(), progress.clone());
        }
        if retrying { self.message_ui.retrying_failed_sends.insert(draft.id); }
        if draft.editing.is_none() {
            self.message_ui.pending_receipts.insert((channel.clone(), nonce.clone()), false);
        }
        if let Some(preview) = preview {
            self.message_ui.pending_messages.entry(channel.clone()).or_default().push(preview);
            if self.open_scope().is_some_and(|(_, open)| open == channel) {
                if let Some(state) = self.server.as_ref() {
                    state.messages_list.scroll_to_bottom();
                } else if let Some(state) = self.dm.as_ref() {
                    state.messages_list.scroll_to_bottom();
                }
            }
        }
        cx.notify();
        let sent_expiry = expiry.clone();
        let sent_channel = channel.clone();
        let sent_guild = guild.clone();
        let generation = self.realtime.generation;
        let worker_progress = progress.clone();
        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            let scope = match &guild {
                Some(guild) => ChatScope::Guild {
                    guild_id: guild,
                    channel_id: &channel,
                },
                None => ChatScope::Dm { channel_id: &channel },
            };
            match editing {
                Some(message_id) => match &guild {
                    Some(guild) => crate::rest::message::edit_channel_message(
                        &api,
                        guild,
                        &channel,
                        &message_id,
                        &crate::rest::message::EditMessagePayload {
                            content,
                            mentions,
                        },
                    )
                    .map(|_| serde_json::Value::Null),
                    None => crate::rest::dm::edit_dm_message(
                        &api,
                        &channel,
                        &message_id,
                        &crate::rest::dm::EditDMMessagePayload {
                            content,
                            ..Default::default()
                        },
                    )
                    .map(|_| serde_json::Value::Null),
                },
                None if !files.is_empty() => {
                    let progress = worker_progress.map(|state| {
                        std::sync::Arc::new(move |value| state.store(value, std::sync::atomic::Ordering::Relaxed))
                            as std::sync::Arc<dyn Fn(u8) + Send + Sync>
                    });
                    crate::chat::composer::send_files(&api, guild.as_deref(), &channel, content, reply_to_id, files,
                        crate::chat::composer::SendAttachmentOptions { expiry, progress, filenames, nonce: Some(nonce), direct: Some(direct), mentions })
                }
                None => api.post_message(
                    scope,
                    &OutgoingMessage {
                        sticker_ids: stickers.into_iter().map(|item| item.id).collect(),
                        content,
                        reply_to_id,
                        expires_in_seconds: expiry.0,
                        expires_at: expiry.1,
                        nonce: Some(nonce),
                        gif: gif.map(|gif| serde_json::json!({
                            "url": gif.url, "width": gif.width, "height": gif.height,
                            "filename": format!("{}.gif", gif.id),
                        })),
                        mentions,
                    },
                ),
            }
        });
        let ticker = progress.map(|progress| {
            let channel = sent_channel.clone();
            cx.spawn(async move |this, cx| {
                let mut old = 0;
                loop {
                    cx.background_executor().timer(std::time::Duration::from_millis(120)).await;
                    let next = progress.load(std::sync::atomic::Ordering::Relaxed);
                    if next == old { continue; }
                    old = next;
                    if !this.update(cx, |this, cx| {
                        if this.realtime.generation != generation { return false; }
                        if this.open_scope().is_some_and(|(_, open)| open == channel) { cx.notify(); }
                        true
                    }).unwrap_or(false) { break; }
                }
            })
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            drop(ticker);
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation {
                    return;
                }
                if blocks_composer {
                    this.message_ui.composer_sending.remove(&sent_channel);
                }
                let from_preview = blocks_composer && this.message_ui.preview_sends.remove(&sent_channel);
                let acknowledged = this.message_ui.pending_receipts
                    .remove(&(sent_channel.clone(), draft.nonce.clone())).unwrap_or(false);
                if from_preview {
                    // React `handleSendFromPreview`: sent or failed, the files and the caption go and
                    // the preview closes; a failure stays in the list as a red message
                    this.finish_preview_send(&sent_channel, &draft.files, cx);
                    let open = this.open_scope().as_ref() == Some(&(sent_guild.clone(), sent_channel.clone()));
                    if open {
                        this.clear_message_draft(&sent_channel, cx);
                        if (result.is_ok() || acknowledged) && this.composer_expiry() == sent_expiry {
                            this.clear_composer_expiry();
                        }
                    } else {
                        this.set_message_draft(&sent_channel, "", cx);
                    }
                }
                this.remove_pending_message(&sent_channel, &draft.nonce);
                this.message_ui.retrying_failed_sends.remove(&draft.id);
                let mut response = match result {
                    Ok(response) => response,
                    Err(_) if acknowledged => serde_json::Value::Null,
                    Err(error) => {
                        if sent_guild.is_none() {
                            if let Some(code) = &error.code { this.record_dm_send_denial(&sent_channel, code, cx); }
                        }
                        if let Some(delay) = error.retry_after {
                            this.start_composer_retry(sent_channel.clone(), delay, cx);
                        }
                        let new_message = draft.editing.is_none();
                        if !retrying && draft.editing.is_some() && this.open_scope().is_some_and(|(_, channel)| channel == sent_channel)
                            && this.composer.read(cx).text().is_empty() {
                            this.composer.update(cx, |input, cx| input.set_text(&draft.text, cx));
                            this.reply = draft.reply;
                            this.editing = draft.editing;
                            this.message_ui.composer_mention_here = draft.mentions.is_some()
                                && draft.text.split_whitespace().any(|word| word == "@here");
                            this.message_ui.composer_mention_everyone = draft.mentions.is_some()
                                && draft.text.split_whitespace().any(|word| word == "@everyone");
                        } else if !retrying {
                            this.message_ui.failed_sends.entry(sent_channel.clone()).or_default().push(draft);
                        }
                        // React: a failed send only turns red in the list; a rate limit also warns with
                        // the server's own message (a retry stays silent). Edits are left to the shared handler.
                        if new_message && !retrying && error.status == Some(429) {
                            let warning = if error.code.as_deref() == Some("GROUP_MENTION_RATE_LIMIT") {
                                crate::i18n::tr("groupAccess.cooldown")
                            } else { &error.message };
                            this.toast(crate::auth::ToastKind::Warning, warning, "", cx);
                        }
                        cx.notify();
                        eprintln!("send failed: {}", error.message);
                        return;
                    }
                };
                if retrying { this.take_failed_send(&sent_channel, draft.id); }
                this.release_clipboard_attachments(&draft.files);
                for path in &draft.files {
                    this.message_ui.attachment_names.remove(&(sent_channel.clone(), path.clone()));
                }
                let confirmed_id = crate::wire::id(&response["id"]).filter(|id| !id.is_empty());
                let confirmed = acknowledged || confirmed_id.is_some();
                if let Some(message) = confirmed_id {
                    if draft.editing.is_none() {
                        response["nonce"] = draft.nonce.clone().into();
                    }
                    if crate::wire::id(&response["author_id"]).is_none_or(|id| id.is_empty()) {
                        if let Some(data) = this.data() {
                            response["author_id"] = data.me.id.into();
                            if !response["author"].is_object() {
                                response["author"] = serde_json::json!({
                                    "id": data.me.id, "username": data.me.username,
                                    "display_name": data.me.display_name, "avatar_url": data.me.avatar_url,
                                });
                            }
                        }
                    }
                    if crate::wire::id(&response["channel_id"]).is_none_or(|id| id.is_empty()) {
                        response["channel_id"] = sent_channel.clone().into();
                    }
                    if let Some(guild) = &sent_guild {
                        if crate::wire::id(&response["guild_id"]).is_none_or(|id| id.is_empty()) {
                            response["guild_id"] = guild.clone().into();
                        }
                        this.record_sidebar_onboarding_activity(guild.clone(), &sent_channel, Some(message), cx);
                    }
                    this.apply(vec![crate::gateway::parse_event("message_created", response)], cx);
                }
                if let (Some(session), Some(gif)) = (gif_share_session, draft.gif) {
                    cx.background_spawn(async move {
                        if let Ok(api) = AppApi::for_session(session, 0) {
                            let query = (!gif.query.is_empty()).then_some(gif.query.as_str());
                            let _ = crate::rest::tenor::register_share(&api, &gif.id, query);
                        }
                    }).detach();
                }
                cx.notify();
                if confirmed || this.realtime.status == crate::gateway::ConnectionStatus::Connected {
                    return;
                }
                // Only a disconnected transport needs a history fallback.
                if this.open_scope().as_ref() != Some(&(sent_guild, sent_channel.clone())) {
                    return;
                }
                if this.server.as_ref().and_then(|state| state.channel.as_deref()) == Some(sent_channel.as_str()) {
                    this.load_channel_messages(sent_channel, cx);
                } else if let Some(index) = this.dm.as_ref().map(|state| state.index) {
                    this.open_dm_history(index, true, cx);
                }
            });
        })
        .detach();
    }

    pub(crate) fn open_dm(&mut self, index: usize, cx: &mut Context<Self>) {
        self.open_dm_history(index, false, cx);
    }

    pub(crate) fn open_dm_history(&mut self, index: usize, reload: bool, cx: &mut Context<Self>) {
        let Some((session, channel)) = self
            .data()
            .and_then(|data| Some((data.session.clone(), data.dms.get(index)?.channel_id.clone())))
        else {
            return;
        };
        // Already viewing this exact DM: clicking its card again must not refetch messages or reset
        // the conversation state. Compare by the resolved channel_id (robust to pinned reordering)
        // against the currently open DM and no-op if they match; the card highlight is already right.
        if self
            .edit_group
            .as_ref()
            .is_some_and(|state| state.channel != channel)
        {
            self.edit_group = None;
        }
        if !reload && self
            .dm
            .as_ref()
            .and_then(|state| self.data().and_then(|data| data.dms.get(state.index)))
            .is_some_and(|open| open.channel_id == channel)
        {
            return;
        }
        let unread_after = self.unread_marker_context(&channel);
        if !reload {
            if let Some(previous) = self.dm.as_ref().and_then(|dm| Some(self.data()?.dms.get(dm.index)?.channel_id.clone())).filter(|previous| *previous != channel) {
                self.stores.clear_new_message_marker(&previous);
            }
        }
        if !reload { self.prepare_route(&crate::navigation::Route::Dm(channel.clone()), cx); }
        self.dm = Some(DmState {
            index,
            messages: Fetch::Loading,
            scroll: ScrollHandle::new(),
            messages_list: ListState::new(0, ListAlignment::Bottom, px(0.0)),
            pagination: Pagination::default(),
            profile: crate::dm_profile::ProfileData::default(),
            group_members: self.data().and_then(|data| data.dms.get(index))
                .filter(|dm| dm.is_group)
                .map(crate::group_members::GroupMembers::new),
        });
        // Opening a DM shows the profile panel in its settled state with no slide; the slide is
        // reserved for the header toggle.
        crate::dm_profile::panel::reset();
        self.sync_gateway_subscriptions();
        self.load_dm_profile(index, cx);
        self.load_group_members(cx);
        let generation = self.realtime.generation;
        self.realtime.history_epoch = self.realtime.history_epoch.wrapping_add(1);
        let history_epoch = self.realtime.history_epoch;
        let target_channel = channel.clone();
        if let Some(message) = self.take_jump_on_open(&channel) {
            // Opened at a message: fetch the page around it, not the newest page.
            self.jump_to_message(message, cx);
            cx.notify();
            return;
        }
        let work = cx.background_spawn(async move { initial_history(session, None, &channel).await });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation
                    || this.realtime.history_epoch != history_epoch
                    || !this.dm.as_ref().is_some_and(|state| {
                        this.data()
                            .and_then(|data| data.dms.get(state.index))
                            .is_some_and(|dm| dm.channel_id == target_channel)
                    })
                {
                    return;
                }
                let Some(state) = this.dm.as_mut() else {
                    return;
                };
                state.messages = match result {
                    Ok(page) => {
                        // First page: `has_next` means older messages still exist; `next_cursor`
                        // is the before-cursor for the next (older) page. A fresh page resets the
                        // pagination/render-tracking and bumps the epoch so a late older-page
                        // response for this DM cannot land after the user switches away.
                        state.pagination.has_more = page.page_info.has_next;
                        state.pagination.oldest_cursor =
                            (!page.page_info.next_cursor.is_empty()).then(|| page.page_info.next_cursor.clone());
                        state.pagination.loading_older = false;
                        state.pagination.epoch = state.pagination.epoch.wrapping_add(1);
                        state.pagination.last_first_id = None;
                        state.pagination.last_first_index = 0;
                        state.pagination.last_item_count = 0;
                        let mut rows = page.messages;
                        rows.sort_by_cached_key(crate::chat::message_policy::message_order_key);
                        state.pagination.reveal_marker = false;
                        if let Some(marker) = first_unread_in_page(&rows, unread_after) {
                            state.pagination.reveal_marker = true;
                            this.stores.mark_new_messages(&target_channel, marker);
                        }
                        Fetch::Ready(rows.into())
                    }
                    Err(error) => Fetch::Failed(error.message),
                };
                state.scroll.scroll_to_bottom();
                // The DM list acknowledges its visible tail after layout, including
                // on first load. A background fetch alone is not a read.
                this.replay_pending_messages(&target_channel, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Reloads the full DM list from the server and replaces the in-memory list.
    /// Adds a DM to the list without refetching it (React `addChannel`): the list endpoint carries
    /// the last-message previews, so a refetch would drop what the gateway already filled in. A known
    /// channel only gains the participants it lacked. A queued channel (`pending_dm`) opens at once.
    pub(crate) fn insert_dm(&mut self, mut dm: DMChannel, cx: &mut Context<Self>) -> bool {
        let channel = dm.channel_id.clone();
        if channel.is_empty() || !self.data().is_some_and(|data| dm.resolve_peer(data.me.id)) {
            if self.nav.pending_dm.as_ref() == Some(&channel) {
                self.nav.pending_dm = None;
            }
            return false;
        }
        let open = self
            .dm
            .as_ref()
            .and_then(|state| self.data().and_then(|data| data.dms.get(state.index)))
            .map(|dm| dm.channel_id.clone());
        let Some(data) = self.data_mut() else { return false };
        if let Some(known) = data.dms.iter_mut().find(|known| known.channel_id == channel) {
            if dm.notification_settings.is_some_and(|new| new.updated_at > known.notification_settings.unwrap_or_default().updated_at) {
                known.notification_settings = dm.notification_settings;
            }
            if known.participants.is_empty() {
                known.participants = dm.participants;
            }
            if known.participant.is_none() {
                known.participant = dm.participant;
            }
        } else {
            if dm.last_message.is_none() {
                if let Some(position) = self.pending_dm_previews.iter().position(|(waiting, _)| *waiting == channel) {
                    dm.last_message = Some(self.pending_dm_previews.remove(position).1);
                }
            }
            let Some(data) = self.data_mut() else { return false };
            data.dms.insert(0, dm);
        }
        self.merge_dm_pins();
        self.merge_dm_notifications(cx);
        if let Some(open) = open {
            let index = self.data().and_then(|data| data.dms.iter().position(|dm| dm.channel_id == open));
            if let (Some(index), Some(state)) = (index, self.dm.as_mut()) {
                state.index = index;
            }
        }
        if self.nav.pending_dm.as_deref() == Some(channel.as_str()) {
            self.nav.pending_dm = None;
            if let Some(index) = self.data().and_then(|d| d.dms.iter().position(|dm| dm.channel_id == channel)) {
                self.open_dm_by_user(index, cx);
            }
        }
        self.invalidate_dm_sidebar(cx);
        cx.notify();
        true
    }

    pub(crate) fn reload_dms(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        let generation = self.realtime.generation;
        let epoch = crate::navigation::next_request_epoch();
        self.nav.dm_reload_epoch = epoch;
        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            api.list_dm_channels()
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation || this.nav.dm_reload_epoch != epoch {
                    return;
                }
                if let Ok(mut dms) = result {
                    let pending = this.nav.pending_dm.take();
                    let open = this
                        .dm
                        .as_ref()
                        .and_then(|state| this.data().and_then(|data| data.dms.get(state.index)))
                        .map(|dm| dm.channel_id.clone());
                    if let Some(data) = this.data_mut() {
                        dms.retain_mut(|dm| dm.resolve_peer(data.me.id));
                        crate::startup::reconcile(&mut data.dms, dms, |row| row.channel_id.clone());
                    }
                    this.merge_dm_pins();
                    this.merge_dm_notifications(cx);
                    if let Some(channel) = open {
                        if let Some(index) = this
                            .data()
                            .and_then(|data| data.dms.iter().position(|dm| dm.channel_id == channel))
                        {
                            if let Some(state) = this.dm.as_mut() {
                                state.index = index;
                            }
                        } else {
                            this.select_by_user(None, cx);
                        }
                    }
                    // A channel queued by the start-chat dialog (a DM just created): open it now that
                    // its row exists, then clear the pending marker.
                    if let Some(channel) = pending {
                        if let Some(index) = this
                            .data()
                            .and_then(|d| d.dms.iter().position(|dm| dm.channel_id == channel))
                        {
                            this.open_dm_by_user(index, cx);
                        }
                    }
                    this.schedule_startup_save(cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Only the same account and connection may apply this response.
    pub(crate) fn reload_friends(&mut self, cx: &mut Context<Self>) {
        let generation = self.realtime.generation;
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            api.list_friends(1, 100).map(|page| page.data)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation { return; }
                if let Ok(friends) = result {
                    if let Some(data) = this.data_mut() {
                        crate::startup::reconcile(&mut data.friends, friends, |row| row.friend_id);
                    }
                    this.schedule_startup_save(cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn open_channel(&mut self, channel: String, cx: &mut Context<Self>) {
        let target = channel.clone();
        if self.guard_selected_room(&channel, move |this, cx| this.open_channel(target, cx), cx) { return; }
        if self.is_url_channel(&channel) {
            return;
        }
        self.remember_server_channel(&channel);
        let Some(state) = self.server.as_mut() else { return };
        state.url_channel = None;
        state.orientation = None;
        if self.thread_split().is_some_and(|(parent, _)| parent == channel) {
            // The channel is still on screen beside its thread.
            self.close_thread_pane(cx);
            if let Some(message) = self.take_jump_on_open(&channel) {
                self.jump_to_message(message, cx);
            }
            return;
        }
        let Some(state) = self.server.as_mut() else { return };
        // A plain chat channel: drop any forum state left from a previous forum channel. (A forum
        // post detail keeps its own `forum` state and calls `load_channel_messages` directly, so it
        // does not go through this entry point.)
        state.forum = None;
        self.load_channel_messages(channel.clone(), cx);
        self.open_waiting_thread(&channel, cx);
    }

    /// Points the open server channel at `channel` and (re)loads its messages and members. Unlike
    /// [`Self::open_channel`] this does NOT clear `state.forum`, so a forum post detail can route
    /// the chat at the post's `thread_channel_id` while keeping the forum list/post state.
    pub(crate) fn load_channel_messages(&mut self, channel: String, cx: &mut Context<Self>) {
        let unread_after = self.unread_marker_context(&channel);
        // A thread shares the page of its channel, and its member list.
        let beside = self.thread_split().is_some_and(|(_, thread)| thread == channel);
        if let Some((_, open)) = self.open_scope() {
            if open != channel {
                self.stores.clear_new_message_marker(&open);
            }
        }
        if !self.open_scope().is_some_and(|(_, open)| open == channel) {
            self.stores.clear_new_message_marker(&channel);
            self.clear_composer_expiry();
            self.reset_composer_autocomplete();
            self.clear_composer_command();
            self.message_ui.composer_mention_here = false;
            self.message_ui.composer_mention_everyone = false;
            self.dismiss_attachment_preview(cx);
        }
        let Some(state) = self.server.as_mut() else { return };
        state.channel = Some(channel.clone());
        state.pagination.jump = None;
        state.pagination.highlight = None;
        state.pagination.around_history = false;
        state.pagination.loading_newer = false;
        state.pagination.preserve_tail = false;
        state.messages = Fetch::Loading;
        if !beside {
            state.members = Fetch::Loading;
            state.members_list.reset(0);
            state.members_keys.clear();
            state.members_cursor = None;
            state.member_pages = Default::default();
            state.members_loading_more = false;
            state.members_target = 0;
        }
        // Switching channels drops the old channel's pins and closes the popover; they reload the
        // next time the popover opens for the new channel.
        self.message_pins = Default::default();
        // Switching channels closes the search panel and drops its results (search is guild-wide,
        // but the panel is channel-scoped UI; React remounts it per channel).
        let index = state.guild;
        self.sync_gateway_subscriptions();
        if !beside {
            self.load_members(index, channel.clone(), cx);
        }
        let Some((session, guild)) = self
            .data()
            .and_then(|data| Some((data.session.clone(), data.guilds.get(index)?.id.clone())))
        else {
            return;
        };
        let target = channel.clone();
        let generation = self.realtime.generation;
        self.realtime.history_epoch = self.realtime.history_epoch.wrapping_add(1);
        let history_epoch = self.realtime.history_epoch;
        let jump_on_open = self.take_jump_on_open(&channel);
        if !self.can_read_chat_history() {
            cx.notify();
            return;
        }
        if let Some(message) = jump_on_open {
            // Opened at a message: fetch the page around it, not the newest page.
            self.jump_to_message(message, cx);
            cx.notify();
            return;
        }
        let request_guild = guild.clone();
        let work = cx.background_spawn(async move { initial_history(session, Some(&guild), &target).await });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| this.in_pane(Some(&channel), |this| {
                if this.realtime.generation != generation || this.realtime.history_epoch != history_epoch {
                    return;
                }
                if !this.open_scope().is_some_and(|(guild, open)| guild.as_deref() == Some(&request_guild) && open == channel) {
                    return;
                }
                let Some(state) = this
                    .server
                    .as_mut()
                    .filter(|state| state.channel.as_deref() == Some(channel.as_str()))
                else {
                    return;
                };
                state.messages = match result {
                    Ok(page) => {
                        // First page: `has_next` means older messages still exist; `next_cursor`
                        // is the before-cursor for the next (older) page. A fresh page resets the
                        // pagination/render-tracking and bumps the epoch so a late older-page
                        // response for this channel cannot land after a channel switch.
                        state.pagination.has_more = page.page_info.has_next;
                        state.pagination.oldest_cursor =
                            (!page.page_info.next_cursor.is_empty()).then(|| page.page_info.next_cursor.clone());
                        state.pagination.loading_older = false;
                        state.pagination.epoch = state.pagination.epoch.wrapping_add(1);
                        state.pagination.last_first_id = None;
                        state.pagination.last_first_index = 0;
                        state.pagination.last_item_count = 0;
                        let mut rows = page.messages;
                        // oldest first, like the chat shows them
                        rows.sort_by_cached_key(crate::chat::message_policy::message_order_key);
                        state.pagination.reveal_marker = false;
                        if let Some(marker) = first_unread_in_page(&rows, unread_after) {
                            state.pagination.reveal_marker = true;
                            this.stores.mark_new_messages(&channel, marker);
                        }
                        Fetch::Ready(rows.into())
                    }
                    Err(error) => Fetch::Failed(error.message),
                };
                state.scroll.scroll_to_bottom();
                let latest = match &state.messages {
                    Fetch::Ready(rows) => latest_ack_id(rows),
                    _ => None,
                };
                if let Some(latest) = latest {
                    let guild = this
                        .data()
                        .and_then(|data| data.guilds.get(index))
                        .map(|guild| guild.id.clone());
                    this.acknowledge(guild, channel.clone(), latest, cx);
                }
                this.replay_pending_messages(&channel, cx);
                cx.notify();
            }));
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn unread_marker_context(&self, channel: &str) -> Option<Option<u64>> {
        if self.unread.channel(channel).unread == 0 { return None; }
        let last_read = self.stores.reads.get(channel).and_then(|read| read.last_read.as_deref())
            .or_else(|| self.data()?.dms.iter().find(|dm| dm.channel_id == channel)?.last_read_message_id.as_deref());
        Some(last_read.and_then(|id| id.parse().ok()))
    }

    /// React infinite-scroll "load older messages": fetch the next older page and PREPEND it to the
    /// open channel/DM's message list. Called from the render path when the view nears the top
    /// (`chat/messages.rs` scroll trigger). A no-op unless there is an older page (`has_more`), a
    /// before-cursor, and no older request already in flight.
    ///
    /// The on-screen message must NOT jump when the older rows are added above it; that is handled
    /// by `chat_body`, which detects the prepend (its first message id changed while the old first
    /// message is still present) and `splice(0..0, n)`s the list — the splice shifts the scroll
    /// anchor item index by `n`, keeping the viewport fixed. This function only mutates data.
    pub(crate) fn load_older_messages(&mut self, cx: &mut Context<Self>) {
        if !self.can_read_chat_history() { return; }
        // Server channel takes priority when both exist is impossible (they are mutually
        // exclusive), so branch on whichever page is open.
        if self.server.is_some() {
            self.load_older_channel_messages(cx);
        } else if self.dm.is_some() {
            self.load_older_dm_messages(cx);
        }
    }

    /// Fetch only the next contiguous page. Live events must not bridge a gap
    /// between the search result and the current tail of the conversation.
    pub(crate) fn load_newer_messages(&mut self, cx: &mut Context<Self>) {
        let Some(scope) = self.open_scope() else { return };
        let history = self.realtime.history_epoch;
        let (messages, pagination) = if let Some(state) = self.server.as_mut() {
            (&state.messages, &mut state.pagination)
        } else if let Some(state) = self.dm.as_mut() {
            (&state.messages, &mut state.pagination)
        } else { return };
        if !pagination.around_history || pagination.loading_newer || pagination.jump.is_some()
            || pagination.newer_retry.is_some_and(|until| Instant::now() < until) { return; }
        let Fetch::Ready(rows) = messages else { return };
        let Some(after) = rows.last().map(|row| row.id.clone()) else { return };
        let epoch = pagination.epoch;
        pagination.loading_newer = true;
        pagination.newer_arrived = false;
        let (guild, channel) = scope.clone();
        self.run_in_background(
            move |api| {
                let query = MessageQuery { after: Some(after), ..MessageQuery::history_page() };
                match guild {
                    Some(guild) => api.list_messages(&guild, &channel, &query),
                    None => api.list_dm_messages(&channel, &query),
                }
            },
            move |this, result, cx| {
                if this.realtime.history_epoch != history || this.open_scope().as_ref() != Some(&scope) { return; }
                let (messages, pagination) = if let Some(state) = this.server.as_mut() {
                    (&mut state.messages, &mut state.pagination)
                } else if let Some(state) = this.dm.as_mut() {
                    (&mut state.messages, &mut state.pagination)
                } else { return };
                if pagination.epoch != epoch || !pagination.around_history { return; }
                pagination.loading_newer = false;
                let Fetch::Ready(rows) = messages else { return };
                if let Ok(mut page) = result {
                    page.messages.retain(|row| row.channel_id.is_empty() || row.channel_id == scope.1);
                    Self::append_newer_page(rows, pagination, page);
                } else {
                    pagination.newer_retry = Some(Instant::now() + std::time::Duration::from_secs(3));
                }
                cx.notify();
            }, cx,
        );
    }

    fn append_newer_page(rows: &mut ChatHistory, pagination: &mut Pagination, page: crate::app_api::MessagesPage) {
        use crate::chat::message_policy::message_order_key;
        let mut seen: HashSet<String> = rows.iter().map(|row| row.id.clone()).collect();
        let mut newer: Vec<_> = page.messages.into_iter().filter(|row| seen.insert(row.id.clone())).collect();
        // A create event may race the final HTTP response. Probe once more
        // before resuming real-time appends so that event cannot be lost.
        pagination.around_history = page.page_info.has_prev || pagination.newer_arrived;
        pagination.newer_retry = None;
        if newer.is_empty() {
            if page.page_info.has_prev {
                pagination.newer_retry = Some(Instant::now() + std::time::Duration::from_secs(3));
            }
            return;
        }
        newer.sort_by_cached_key(message_order_key);
        let current = rows.edit();
        current.append(&mut newer);
        pagination.preserve_tail = true;
    }

    fn load_older_channel_messages(&mut self, cx: &mut Context<Self>) {
        let Some((cursor, channel, index, epoch)) = self.server.as_ref().and_then(|state| {
            if state.pagination.loading_older || !state.pagination.has_more {
                return None;
            }
            Some((
                state.pagination.oldest_cursor.clone()?,
                state.channel.clone()?,
                state.guild,
                state.pagination.epoch,
            ))
        }) else {
            return;
        };
        let Some((session, guild)) = self
            .data()
            .and_then(|data| Some((data.session.clone(), data.guilds.get(index)?.id.clone())))
        else {
            return;
        };
        let Some(state) = self.server.as_mut() else { return };
        state.pagination.loading_older = true;
        cx.notify();
        let before = cursor.clone();
        let target_channel = channel.clone();
        let request_guild = guild.clone();
        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            api.list_messages(
                &guild,
                &channel,
                &MessageQuery {
                    before: Some(before),
                    ..MessageQuery::history_page()
                },
            )
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| this.in_pane(Some(&target_channel), |this| {
                if !this.open_scope().is_some_and(|(guild, open)| guild.as_deref() == Some(&request_guild) && open == target_channel) {
                    return;
                }
                let Some(state) = this.server.as_mut().filter(|state| {
                    state.channel.as_deref() == Some(target_channel.as_str())
                        && state.pagination.epoch == epoch
                }) else {
                    return;
                };
                state.pagination.loading_older = false;
                match result {
                    Ok(page) => Self::prepend_older_page(&mut state.messages, &mut state.pagination, page),
                    // On failure just stop the spinner; the trigger retries on the next scroll.
                    Err(_) => {}
                }
                cx.notify();
            }));
        })
        .detach();
    }

    fn load_older_dm_messages(&mut self, cx: &mut Context<Self>) {
        let Some((cursor, index, epoch)) = self.dm.as_ref().and_then(|state| {
            if state.pagination.loading_older || !state.pagination.has_more {
                return None;
            }
            Some((
                state.pagination.oldest_cursor.clone()?,
                state.index,
                state.pagination.epoch,
            ))
        }) else {
            return;
        };
        let Some((session, channel)) = self
            .data()
            .and_then(|data| Some((data.session.clone(), data.dms.get(index)?.channel_id.clone())))
        else {
            return;
        };
        let Some(state) = self.dm.as_mut() else { return };
        state.pagination.loading_older = true;
        cx.notify();
        let target_channel = channel.clone();
        let before = cursor.clone();
        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            api.list_dm_messages(
                &channel,
                &MessageQuery {
                    before: Some(before),
                    ..MessageQuery::history_page()
                },
            )
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let still_open = this.dm.as_ref().is_some_and(|state| {
                    state.index == index
                        && state.pagination.epoch == epoch
                        && this
                            .data()
                            .and_then(|data| data.dms.get(state.index))
                            .is_some_and(|dm| dm.channel_id == target_channel)
                });
                if !still_open {
                    return;
                }
                let Some(state) = this.dm.as_mut() else { return };
                state.pagination.loading_older = false;
                match result {
                    Ok(page) => Self::prepend_older_page(&mut state.messages, &mut state.pagination, page),
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Merge one older page into the front of the loaded window and update the pagination cursor.
    /// Shared by the channel and DM older-page handlers. The page's messages are older than
    /// everything loaded; after de-duplicating against the current head (a page can overlap the
    /// cursor), they are prepended oldest-first. `has_more`/`oldest_cursor` follow the page's
    /// `page_info` (empty `next_cursor` ends the pagination).
    fn prepend_older_page(
        messages: &mut Fetch<ChatHistory>,
        pagination: &mut Pagination,
        page: crate::app_api::MessagesPage,
    ) {
        pagination.has_more = page.page_info.has_next;
        pagination.oldest_cursor = (!page.page_info.next_cursor.is_empty()).then(|| page.page_info.next_cursor.clone());
        let Fetch::Ready(current) = messages else { return };
        let existing: HashSet<&str> = current.iter().map(|m| m.id.as_str()).collect();
        let mut older: Vec<Message> = page
            .messages
            .into_iter()
            .filter(|m| !existing.contains(m.id.as_str()))
            .collect();
        if older.is_empty() {
            return;
        }
        use crate::chat::message_policy::message_order_key;
        older.sort_by_cached_key(message_order_key);
        let current = current.edit();
        let overlaps = older.last().zip(current.first()).is_some_and(|(older, first)| {
            message_order_key(older) > message_order_key(first)
        });
        older.append(current);
        if overlaps { older.sort_by_cached_key(message_order_key); }
        *current = older;
    }

    // ---- shared pieces ----

    /// A round picture, or the first letter while it is missing.
    pub fn avatar(
        &mut self,
        url: Option<&str>,
        name: &str,
        size: f32,
        text: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.avatar_impl(None, url, name, size, text, None, false, cx)
    }

    /// Like `avatar`, with rounded corners of `radius` instead of a circle.
    pub fn avatar_shaped(
        &mut self,
        url: Option<&str>,
        name: &str,
        size: f32,
        text: f32,
        radius: Option<f32>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.avatar_impl(None, url, name, size, text, radius, false, cx)
    }

    /// An avatar whose animation plays while the row `row` is hovered (the row registers itself with
    /// `.gif_hover(row)`).
    #[allow(clippy::too_many_arguments)]
    pub fn avatar_in_row(
        &mut self,
        row: &str,
        url: Option<&str>,
        name: &str,
        size: f32,
        text: f32,
        radius: Option<f32>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.avatar_impl(Some(row), url, name, size, text, radius, false, cx)
    }

    /// Profile surfaces use an ordinary animated image in React: play while mounted, not on hover.
    pub(crate) fn avatar_animated(&mut self,url:Option<&str>,name:&str,size:f32,text:f32,cx:&mut Context<Self>)->AnyElement {
        self.avatar_animated_shaped(url, name, size, text, None, cx)
    }

    pub(crate) fn avatar_animated_shaped(
        &mut self,
        url: Option<&str>,
        name: &str,
        size: f32,
        text: f32,
        radius: Option<f32>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.avatar_impl(None, url, name, size, text, radius, true, cx)
    }

    #[allow(clippy::too_many_arguments)]
    fn avatar_impl(
        &mut self,
        row: Option<&str>,
        url: Option<&str>,
        name: &str,
        size: f32,
        text: f32,
        radius: Option<f32>,
        autoplay: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // a GIF outside a hoverable row plays while the avatar itself is hovered
        let own_key = url.map(|url| SharedString::from(format!("avatar-{url}-{size}")));
        let key: Option<SharedString> = row
            .map(|row| SharedString::from(row.to_owned()))
            .or_else(|| own_key.clone());
        let playing = autoplay || key.as_ref().is_some_and(|key| crate::ui::gif::hovered(key));
        let picture = url.and_then(|url| self.images.get_playing(url, size as u32, playing, cx));
        match picture {
            Some(picture) => {
                let picture = crate::media::picture(picture, format!("gif-{}", key.clone().unwrap_or_default()))
                    .size(px(size))
                    .flex_none()
                    .object_fit(ObjectFit::Cover);
                let picture = match radius {
                    Some(radius) => picture.rounded(px(radius)).into_any_element(),
                    None => picture.rounded_full().into_any_element(),
                };
                let picture = crate::ui::Avatar::new().size(size).radius(radius.unwrap_or(size / 2.0))
                    .content(picture).into_any_element();
                match (row, own_key) {
                    (None, Some(own)) if !autoplay => div()
                        .id(ElementId::Name(own.clone()))
                        .size(px(size))
                        .flex_none()
                        .gif_hover(own)
                        .child(picture)
                        .into_any_element(),
                    _ => picture,
                }
            }
            None => crate::ui::Avatar::new().size(size).radius(radius.unwrap_or(size / 2.0))
                .fallback(initial(name)).fallback_background(Theme::surface_inset()).into_div()
                .text_size(px(text))
                .font_weight(FontWeight::BOLD)
                .into_any_element(),
        }
    }

    pub(crate) fn panes(&mut self, cx: &mut Context<Self>) -> &crate::panes::Panes {
        if self.panes.is_none() {
            let home = cx.entity().downgrade();
            self.panes = Some(crate::panes::Panes::new(home, cx));
        }
        self.panes.as_ref().unwrap()
    }

    pub(crate) fn invalidate_dm_sidebar(&self, cx: &mut Context<Self>) {
        if let Some(panes) = &self.panes {
            panes.invalidate_dm_sidebar(cx);
        }
    }

    pub(crate) fn invalidate_home_panes(&self, cx: &mut Context<Self>) {
        if let Some(panes) = &self.panes {
            panes.invalidate_rail(cx);
            panes.invalidate_dm_sidebar(cx);
        }
    }

    pub(crate) fn dm_sidebar(&mut self, with_panel: bool, cx: &mut Context<Self>) -> impl IntoElement {
        // Only the Jubbio wordmark stays pinned at the top; everything else — search + nav +
        // "Messages" title + DM cards — scrolls together as ONE list, matching React's HomeSidebar
        // where the whole content below the fixed header is a single scrollable column. The nav
        // block is item 0 and the DM cards are items 1..=n. A variable-height, virtualized `list`
        // (not `uniform_list`, which forces every row to item 0's height) keeps the DM cards
        // virtualized while the much taller nav block shares the scroll.
        //
        // `dm_list` (ListState) is persistent on the view so the scroll position and measured item
        // heights survive presence/typing re-renders. We only `reset` it when the item COUNT
        // changes (the DM set grew/shrank): a reset drops wheel events until the next paint, so
        // calling it every frame is exactly what made the scroll stutter before. When only the data
        // inside existing rows changes, the closure re-renders rows in place and scroll is untouched.
        let wordmark = self.sidebar_wordmark();
        let rows = self.dm_row_indices();
        let open = self.dm_open_index();
        let item_count = 1 + rows.len();
        if item_count != self.dm_list_len {
            self.dm_list.reset(item_count);
            self.dm_list_len = item_count;
        }
        // React `HomeSidebar`: the scroll area reserves space for the floating user panel.
        let bottom_pad = if !with_panel {
            8.0
        } else if self.voice.status == crate::voice::VoiceStatus::Joined {
            208.0
        } else {
            112.0
        };
        let this = cx.entity();
        let bar_state = self.dm_list.clone();
        let dm_list = list(self.dm_list.clone(), move |ix, window, cx| {
            this.update(cx, |view, cx| {
                if ix == 0 {
                    view.sidebar_nav(cx)
                } else {
                    let index = rows[ix - 1];
                    let Some(row) = view.dm_row_data(index) else { return div().into_any_element() };
                    let active = open == Some(index);
                    let _ = window;
                    view.dm_card(&row, active, cx)
                }
            })
        })
        .flex_1()
        .pb(px(bottom_pad));

        // The nav + DM rows share one `list()`; a thin overlay scrollbar (React `.sidebar-scrollbar`)
        // sits over it, drawn only when the rows overflow.
        let dm_scroll = div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(dm_list)
            .child(crate::ui::scrollbar(
                "home-dm-scrollbar",
                crate::ui::ScrollMetrics::from_list(&bar_state),
                crate::ui::ScrollTarget::List(bar_state.clone()),
            ));

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(Theme::surface_raised())
            .child(wordmark)
            .child(dm_scroll)
    }

    /// The bottom user panel (React `SidebarUserPanel`): presence avatar + name, then the mic /
    /// deafen / settings controls. Clicks on the card open the user menu; the controls sit above it
    /// and stop the mouse-down so only their own action fires.
    pub fn user_panel(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let (name, avatar) = self
            .display_me()
            .map(|me| {
                (
                    me.display_name
                        .clone()
                        .filter(|name| !name.is_empty())
                        .unwrap_or_else(|| me.username.clone()),
                    me.avatar_url.clone(),
                )
            })
            .unwrap_or_default();
        // `self.status` is the API value (1 online, 2 dnd, 3 idle, 4 invisible); the badge expects
        // 1 online, 2 idle, 3 dnd, 0 no dot.
        let status = self.display_status();
        let presence = match status {
            1 => 1,
            2 => 3,
            3 => 2,
            _ => 0,
        };
        let muted = self.voice.self_mute || self.voice.self_deaf;
        let deafened = self.voice.self_deaf;
        let face = self.avatar(avatar.as_deref(), &name, 40.0, 16.0, cx);
        let face = crate::profile_effects::avatar(self.data().map_or(0, |d| d.me.id), 40.0, face, true);
        let speaking = self.voice.status == crate::voice::VoiceStatus::Joined
            && self.me_id().is_some_and(|me| if muted { self.voice.playing_sound(&me) } else { self.voice.is_speaking(&me) });
        let voice_hud = self.voice_hud(cx);
        // React shows what the user is playing or listening to in place of the status text
        let own_activity = self.me_id().and_then(|id| id.parse::<i64>().ok()).and_then(|id| self.activity_of(id));
        let profile_hover_bg = crate::theme::mix(Theme::surface_overlay(), Theme::text_primary(), 0.12);
        let profile_active_bg = crate::theme::mix(Theme::surface_overlay(), Theme::text_primary(), 0.17);
        let profile_menu_open = self.menu_open && self.user_menu_state.anchor == Some(("sidebar-user-panel", true));

        let radius = 6.0;
        let key_bg = crate::theme::mix(Theme::surface_inset(), crate::theme::tw::black(), 0.25);
        let hover_bg = crate::theme::alpha(Theme::surface_inset(), 0.6);
        let key_surface = |key: gpui::Stateful<gpui::Div>, group: &'static str, active: bool| {
            key.group(group)
                .relative()
                .rounded(px(radius))
                .when(active, |key| {
                    let (rest, hover) = crate::ui::danger_button::danger_button_fills();
                    key.bg(rest)
                        .hover(move |style| style.bg(hover))
                        .child(crate::ui::raised_edge(radius).tint(crate::theme::tw::red_400()).hover_group(group))
                })
                .when(!active, |key| {
                    key.bg(key_bg)
                        .hover(move |style| style.bg(hover_bg))
                        .child(crate::ui::raised_fill(radius))
                        .child(crate::ui::raised_edge(radius).hover_group(group))
                })
        };
        let action = |id: &'static str, icon: &'static str, active: bool| {
            div()
                .id(id)
                .size(px(36.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(crate::ui::icon(
                    icon,
                    20.0,
                    if active {
                        Theme::danger()
                    } else {
                        Theme::text_secondary()
                    },
                ))
        };

        let chevron = div()
            .id("user-panel-mic-menu")
            .relative()
            .w(px(20.0))
            .h(px(36.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_r(px(radius))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, window, cx| this.open_voice_device_menu(window, cx)))
            .child(crate::ui::anchor::probe("voice-device-menu"))
            .child(crate::ui::icon(
                "icons/lucide-chevron-down.svg",
                14.0,
                if muted {
                    Theme::danger()
                } else {
                    Theme::text_secondary()
                },
            ));

        let panel =
            div()
                .id("user-panel")
                .relative()
                .flex_none()
                .w_full()
                // React row is `px-3 py-2` with a `py-1` avatar block: 40 + 8 + 16 = 64px.
                .min_h(px(64.0))
                .py(px(8.0))
                .px(px(12.0))
                .flex()
                .items_center()
                .gap(px(16.0))
                .cursor_pointer()
                // No press feedback here: React only toggles the menu, the panel must not shrink.
                .press_scale(false)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.toggle_user_menu("sidebar-user-panel", true, window, cx);
                }))
                .child(
                    // React groups avatar + text in one hoverable block (`py-1 px-1.5 -mx-1.5`).
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .rounded(px(6.0))
                        .px(px(6.0))
                        .py(px(4.0))
                        .mx(px(-6.0))
                        .when(profile_menu_open, |d| d.bg(profile_active_bg))
                        .when(!profile_menu_open, |d| d.hover(move |style| style.bg(profile_hover_bg)))
                        .child(div().relative().flex_none().rounded_full().when(speaking, |d| d.shadow(vec![
                            gpui::BoxShadow { color: Theme::accent_primary().into(), offset: gpui::point(px(0.0), px(0.0)), blur_radius: px(0.0), spread_radius: px(2.0) },
                            gpui::BoxShadow { color: crate::theme::alpha(Theme::accent_primary(), 0.6).into(), offset: gpui::point(px(0.0), px(0.0)), blur_radius: px(0.0), spread_radius: px(5.0) },
                        ])).child(face).child(
                            div().absolute().bottom(px(-1.0)).right(px(-1.0)).child(
                                crate::ui::presence::presence_badge(presence, false, 16.0, 2.0, Theme::surface_base()),
                            ),
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .line_height(px(20.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .truncate()
                                        .child(self.display_name(self.display_me().map(|me| me.id), name)),
                                )
                                .child(match own_activity {
                                    Some(activity) => crate::activity::activity_line(&activity, None),
                                    None => div()
                                        .text_size(px(11.0))
                                        .line_height(px(16.0))
                                        .text_color(Theme::text_tertiary())
                                        .truncate()
                                        .child(SharedString::from(crate::user_menu::status_label(status)))
                                        .into_any_element(),
                                }),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            // One frame for the microphone and its device menu, with separate hit targets.
                            key_surface(div().id("user-panel-mic-surface"), "user-panel-mic-surface", muted)
                                .flex_none().flex().items_center()
                                .child(
                                    action("user-panel-mic", if muted { "icons/jubbio-microphone-bold-muted-20.svg" } else { "icons/solar-microphone-bold.svg" }, muted)
                                        .rounded_l(px(radius))
                                        .on_click(cx.listener(|this, _, _, cx| this.toggle_self_mute(cx))),
                                )
                                .child(chevron),
                        )
                        .child(
                            key_surface(
                                action(
                                    "user-panel-deafen",
                                    if deafened { "icons/jubbio-headphone-off.svg" } else { "icons/jubbio-headphone.svg" },
                                    deafened,
                                ),
                                "user-panel-deafen",
                                deafened,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_self_deaf(cx))),
                        )
                        .child(
                            key_surface(
                                action("user-panel-settings", "icons/solar-settings-bold.svg", false),
                                "user-panel-settings",
                                false,
                            )
                            .relative()
                            .when(self.stores.fuel_attention, |el| el.child(crate::user_settings::settings_indicator()))
                            .on_click(cx.listener(|this, _, _, cx| this.open_settings(cx))),
                        ),
                );
        div()
            .id("user-panel-surface")
            .relative()
            // The floating surface must occlude the sidebar hitboxes, not just paint over them.
            // Apply it here so the voice HUD is covered too, and the centered variant only
            // blocks the actual panel width rather than the entire bottom strip.
            .occlude()
            .flex_none()
            .w_full()
            .flex()
            .flex_col()
            .rounded(px(12.0))
            // Fully opaque: the React panel is /90 only because it sits behind a backdrop blur,
            // which GPUI does not have, so translucency just showed the page through.
            .bg(Theme::surface_overlay())
            .border_1()
            .border_color(Theme::border_default())
            .shadow(vec![gpui::BoxShadow {
                color: crate::theme::alpha(crate::theme::tw::black(), 0.35).into(),
                offset: gpui::point(px(0.0), px(8.0)),
                blur_radius: px(24.0),
                spread_radius: px(0.0),
            }])
            .child(crate::ui::anchor::surface_probe("sidebar-user-panel"))
            .children(voice_hud)
            .child(panel)
    }

    /// The user panel centered over a full-width page (React Discover/Store: `absolute bottom-4
    /// left-1/2 w-[400px]`).
    pub(crate) fn floating_user_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .absolute()
            .bottom(px(16.0))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .px(px(16.0))
            .child(div().w(px(400.0)).max_w_full().child(self.user_panel(cx)))
            .into_any_element()
    }

    /// Bottom space the floating panel takes (64px row + 16px inset + the voice HUD when connected).
    /// React measures this with a ResizeObserver; the sizes here are fixed, so the same constant is
    /// enough. shortcut: the voice HUD height is estimated, measure it if its layout changes.
    pub(crate) fn user_panel_clearance(&self) -> f32 {
        let voice = if self.voice.status == crate::voice::VoiceStatus::Idle {
            0.0
        } else {
            96.0
        };
        80.0 + voice
    }

    /// Matches the two rows of the web SidebarUserPanel in a connected voice room.
    fn voice_hud(&mut self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        use crate::theme::{alpha, mix, tw};
        use crate::voice::VoiceStatus;
        if self.voice.status == VoiceStatus::Idle {
            return None;
        }
        let connecting = matches!(self.voice.status, VoiceStatus::Joining | VoiceStatus::Reconnecting);
        let channel = self
            .voice
            .channel_name
            .clone()
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| crate::i18n::tr("app.voicePanel.voiceChannel").to_owned());

        // `key-bg`: `color-mix(in oklab, surface-inset, black 25%)` with a `border-strong` 10 % darker hairline.
        let key_bg = mix(Theme::surface_inset(), tw::black(), 0.25);
        let key_border = mix(Theme::border_strong(), tw::black(), 0.1);
        let hover_bg = alpha(Theme::surface_inset(), 0.6);

        if connecting {
            // Joining state: three orange pulsing bars, "Bağlanıyor" and the channel.
            let bars = div().flex().items_end().gap(px(3.0)).flex_none().children([6.0_f32, 10.0, 14.0].map(|height| {
                div().w(px(4.0)).h(px(height)).rounded_full().bg(tw::orange_400())
            }));
            return Some(
                div()
                    .px(px(12.0))
                    .pt(px(12.0))
                    .pb(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .pb(px(4.0))
                            .child(bars)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .line_height(px(16.0))
                                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                            .text_color(tw::orange_400())
                                            .child(crate::i18n::tr("app.voicePanel.connecting")),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .line_height(px(14.0))
                                            .text_color(Theme::text_muted())
                                            .truncate()
                                            .child(SharedString::from(format!("#{channel}"))),
                                    ),
                            ),
                    )
                    .into_any_element(),
            );
        }

        // Row 1: connection quality bars (`excellent` 3, `good` 2, `poor` 1), channel, timer, noise key.
        let level = self.me_id().map_or(0, |me| self.voice.quality_level(&me));
        let bars = div().flex().items_end().gap(px(3.0)).flex_none().children([(1, 6.0_f32), (2, 10.0), (3, 14.0)].map(
            |(step, height)| {
                div().w(px(4.0)).h(px(height)).rounded_full().bg(if level >= step { tw::green_400() } else { Theme::surface_inset() })
            },
        ));
        let elapsed = self.voice.connected_at.map_or(0, |at| at.elapsed().as_secs());
        let (hours, minutes, seconds) = (elapsed / 3600, elapsed / 60 % 60, elapsed % 60);
        let timer = if hours > 0 { format!("{hours:02}:{minutes:02}:{seconds:02}") } else { format!("{minutes:02}:{seconds:02}") };
        let noise = self.voice.prefs.noise_suppression;
        let noise_key = div()
            .id("voice-hud-noise")
            .relative()
            .size(px(28.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.0))
            .border_1()
            .cursor_pointer()
            .when(noise, |d| d.bg(Theme::accent_subtle()).border_color(alpha(Theme::accent_primary(), 0.2)).hover(|s| s.bg(Theme::accent_subtle())))
            .when(!noise, |d| d.bg(key_bg).border_color(key_border).hover(move |s| s.bg(hover_bg)))
            .child(crate::ui::anchor::probe("voice-hud-noise"))
            .child(crate::ui::icon(
                "icons/solar-soundwave-bold.svg",
                14.0,
                if noise { Theme::accent_primary_text() } else { Theme::text_muted() },
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                this.voice.noise_open = !this.voice.noise_open;
                cx.notify();
            }));
        let row_one = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .pb(px(8.0))
            .child(bars)
            .child(
                div()
                    .id("voice-open-room")
                    .flex_1()
                    .min_w_0()
                    .cursor_pointer()
                    .text_size(px(13.0))
                    .line_height(px(20.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .hover(|s| s.underline())
                    .truncate()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, _, cx| this.open_voice_media(cx)))
                    .child(SharedString::from(format!("#{channel}"))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .flex_none()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .pl(px(4.0))
                            .pr(px(6.0))
                            .py(px(2.0))
                            .child(crate::ui::icon("icons/solar-clock-square-bold.svg", 20.0, Theme::text_muted()))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .font(gpui::font("Consolas"))
                                    .text_color(Theme::text_tertiary())
                                    .child(SharedString::from(timer)),
                            ),
                    )
                    .child(noise_key),
            );

        use crate::ui::SimpleTooltip;
        let button = |id: &'static str| div()
            .id(id)
            .debug_selector(|| id.into())
            .relative()
            .flex_1()
            .h(px(36.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.0))
            .border_1()
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let control = |id: &'static str, path: &'static str, active: bool| {
            button(id)
                .when(active, |d| d.bg(Theme::accent_subtle()).border_color(gpui::transparent_black())
                    .shadow(vec![gpui::BoxShadow {
                        color: alpha(Theme::accent_primary(), 0.5).into(),
                        offset: gpui::point(px(0.0), px(0.0)),
                        blur_radius: px(0.0),
                        spread_radius: px(2.0),
                    }]))
                .when(!active, |d| d.bg(key_bg).border_color(key_border).hover(move |s| s.bg(hover_bg)))
                .child(crate::ui::icon(path, 18.0, if active { Theme::accent_primary_text() } else { Theme::text_secondary() }))
        };
        let sounds = self.voice.has_soundboard().then(|| {
            control("voice-hud-board", "icons/lucide-audio-lines.svg", self.voice.soundboard_open)
                .child(crate::ui::anchor::probe("voice-hud-board"))
                .simple_tooltip("voice-hud-board-tip", crate::i18n::tr("soundboard.title"))
                .on_click(cx.listener(|this, _, window, cx| this.open_board_from("voice-hud-board", window, cx)))
        });
        let sharing = self.voice.screen_active();
        let share = button("voice-toggle-screen")
            .when(sharing, |d| d.bg(alpha(tw::green_500(), 0.2)).border_color(alpha(tw::green_500(), 0.2))
                .hover(|s| s.bg(alpha(tw::green_500(), 0.3))))
            .when(!sharing, |d| d.bg(key_bg).border_color(key_border).hover(move |s| s.bg(hover_bg)))
            .child(crate::ui::icon("icons/solar-monitor-bold.svg", 18.0, if sharing { tw::green_400() } else { Theme::text_secondary() }))
            .simple_tooltip("voice-hud-share-tip", crate::i18n::tr(if sharing { "app.voicePanel.stopScreenShare" } else { "app.voicePanel.startScreenShare" }))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_voice_video(true, cx)));
        let social = control("voice-toggle-social", "icons/solar-box-minimalistic-bold.svg", self.voice.social.is_some())
            .simple_tooltip("voice-toggle-social-tip", self.social_toggle_label())
            .on_click(cx.listener(|this, _, window, cx| this.toggle_social(window, cx)));
        let leave = button("voice-disconnect")
            .bg(tw::red_500())
            .border_color(alpha(tw::red_400(), 0.5))
            .hover(|s| s.bg(tw::red_600()))
            .simple_tooltip("voice-hud-leave-tip", crate::i18n::tr("app.voicePanel.leaveVoice"))
            .on_click(cx.listener(|this, _, _, cx| this.leave_voice(cx)))
            .child(crate::ui::icon("icons/solar-call-cancel-bold.svg", 20.0, tw::white()));
        let row_two = div().flex().items_center().gap(px(6.0)).children(sounds).child(share)
            .when(self.social_action_available(), |row| row.child(social)).child(leave);

        // The noise-suppression card (`NoiseSuppressionCard` in a `w-80` popover above the key).
        let card = self.voice_noise_popover("voice-hud-noise", cx);

        Some(
            div()
                .px(px(12.0))
                .pt(px(12.0))
                .pb(px(8.0))
                .child(row_one)
                .child(row_two)
                .children(card)
                .into_any_element(),
        )
    }

    /// The noise-suppression card (`NoiseSuppressionCard` in a `w-80` popover above `anchor_id`), while it is open.
    pub(crate) fn voice_noise_popover(&mut self, anchor_id: &'static str, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        use crate::theme::{alpha, darker};
        if !self.voice.noise_open {
            return None;
        }
        let noise = self.voice.prefs.noise_suppression;
        Some({
            let anchor = crate::ui::anchor::bounds(anchor_id);
            let position = anchor.map_or(gpui::point(px(0.0), px(0.0)), |bounds| {
                gpui::point(bounds.center().x - px(160.0), bounds.top() - px(8.0))
            });
            crate::ui::popover(position)
                .anchor(gpui::Corner::BottomLeft)
                .width(px(320.0))
                .bare()
                .on_dismiss({
                    let view = cx.entity();
                    move |_, cx| view.update(cx, |this, cx| {
                        this.voice.noise_open = false;
                        cx.notify();
                    })
                })
                .child(
                    div()
                        .w_full()
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(darker(Theme::surface_raised(), 0.20))
                        .shadow_lg()
                        .overflow_hidden()
                        .p(px(16.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .size(px(40.0))
                                        .flex_none()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(12.0))
                                        .bg(if noise { Theme::accent_subtle() } else { Theme::surface_overlay() })
                                        .child(crate::ui::icon(
                                            "icons/solar-soundwave-bold.svg",
                                            20.0,
                                            if noise { Theme::accent_primary_text() } else { Theme::text_muted() },
                                        )),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(13.0))
                                        .line_height(px(20.0))
                                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                        .text_color(Theme::text_primary())
                                        .child(crate::i18n::tr("voice.noiseSuppression")),
                                )
                                .child(crate::ui::Switch::new("voice-hud-noise-switch", noise).on_toggle(cx.listener(
                                    |this, _, _, cx| {
                                        let on = !this.voice.prefs.noise_suppression;
                                        this.set_voice_noise_suppression(on, cx);
                                    },
                                ))),
                        )
                        .child(
                            div()
                                .mt(px(12.0))
                                .pt(px(12.0))
                                .border_t_1()
                                .border_color(alpha(Theme::border_default(), 0.5))
                                .text_size(px(12.0))
                                .line_height(px(19.5))
                                .text_color(Theme::text_tertiary())
                                .child(crate::i18n::tr("voice.noiseSuppressionDesc")),
                        ),
                )
        }.into_any_element())
    }

    /// Builds the rich DM header model (React `DMHeader` props) for the open conversation at
    /// `index`. Reads the same stores the DM cards and friend cards use: `participant.presence`
    /// for the status dot and status line, the live `stores.presence` row for activity (a game),
    /// and the `typing` map (`channel_id → users`) for the typing indicator. Returns `None` for an
    /// out-of-range index so the header falls back to the plain title bar.
    pub(crate) fn dm_header_info(&self, index: usize) -> crate::chat::messages::DmHeaderInfo {
        use crate::chat::messages::DmHeaderInfo;
        let Some(dm) = self.data().and_then(|data| data.dms.get(index)) else {
            return DmHeaderInfo::default();
        };
        let person = dm.participant.as_ref();
        let channel_id = dm.channel_id.clone();
        // Typing: anyone (other than me) currently typing in this channel. The map is already
        // pruned to the last 10 s by the realtime handler, so a non-empty set means live typing.
        let me = self.data().map(|data| data.me.id.to_string());
        let typing_users: Vec<String> = self
            .typing
            .get(&channel_id)
            .map(|users| {
                users
                    .keys()
                    .filter(|uid| Some(uid.as_str()) != me.as_deref())
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        // Group-DM typing label: resolve user ids to names from the participant list.
        let typing_name = typing_users.first().and_then(|uid| {
            dm.participants.iter().find(|p| p.user_id.to_string() == *uid).map(|p| {
                if p.display_name.is_empty() {
                    p.username.clone()
                } else {
                    p.display_name.clone()
                }
            })
        });

        // Presence status index (1 online, 2 idle, 3 dnd, 0 offline) and whether it is known.
        let presence = person.and_then(|p| p.presence.as_ref());
        let status_str = presence.map(|p| p.status.as_str());
        let presence_idx = match status_str {
            Some("online") => 1,
            Some("idle") => 2,
            Some("dnd") => 3,
            _ => 0,
        };
        // React shows the status line only when `userStatus != null`; the GPUI presence is optional,
        // so mirror that with `has_presence`.
        let has_presence = presence.is_some();
        let mobile_online = presence.is_some_and(|p| p.mobile_online == Some(true));

        // Activity: a game the person is playing, from the accepted live presence (same source the
        // DM cards and friend cards read). Only for 1:1 DMs with a non-bot participant.
        let bot = person.is_some_and(crate::chat::conversation_tools::bot);
        let blocked = person.is_some_and(|p| self.dm_peer_blocked(p));
        let activity_name = (!dm.is_group && !bot && !blocked)
            .then(|| {
                let live = person.and_then(|p| self.stores.presence.get(&p.user_id.to_string()));
                crate::friends::status::status_line(live, None, None)
            })
            .filter(|line| line.activity)
            .map(|line| {
                let name = &line.activity_name;
                let short: String = name.chars().take(50).collect();
                if short.len() < name.len() {
                    format!("{short}…")
                } else {
                    short
                }
            })
            .unwrap_or_default();

        DmHeaderInfo {
            title: dm_title(dm),
            person_id: person.map(|p| p.user_id).filter(|_| !dm.is_group),
            avatar: if dm.is_group {
                dm.icon.clone()
            } else {
                person.and_then(|p| p.avatar_url.clone())
            },
            group: dm.is_group,
            bot,
            blocked,
            // React: no call with a bot in a 1:1 DM or among a group's people
            can_call: !bot && !blocked && !dm.participants.iter().any(crate::chat::conversation_tools::bot),
            presence: presence_idx,
            has_presence: has_presence && !blocked,
            mobile_online,
            typing: !typing_users.is_empty(),
            typing_count: typing_users.len(),
            typing_name: typing_name.unwrap_or_default(),
            activity_name,
            channel_id,
            profile_panel_open: self.dm_profile_open && !self.search_visible(),
            compact: false,
        }
    }
}

impl gpui::Focusable for HomeView {
    fn focus_handle(&self, _: &gpui::App) -> gpui::FocusHandle {
        self.focus_handle.clone()
    }
}

fn home_window_root() -> gpui::Div {
    div()
        .size_full()
        .when(crate::i18n::rtl(), |root| root.text_right())
        .font(crate::theme::inter(gpui::FontWeight::NORMAL))
        .on_action(|_: &jubbio_ui::focus::TabNext, window, cx| jubbio_ui::focus::cycle(window, cx, true))
        .on_action(|_: &jubbio_ui::focus::TabPrev, window, cx| jubbio_ui::focus::cycle(window, cx, false))
}

#[cfg(test)]
mod font_tests {
    use super::*;
    use std::{cell::Cell, rc::Rc};

    struct FontProbe(Rc<Cell<u8>>);

    struct AlignedTextProbe(Rc<std::cell::RefCell<Option<gpui::TextLayout>>>);

    impl Render for AlignedTextProbe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let content = gpui::StyledText::new("اختبار Jubbio\nab");
            self.0.replace(Some(content.layout().clone()));
            home_window_root().child(div().w(px(340.)).flex().flex_col().text_right().child(content))
        }
    }

    #[gpui::test]
    fn arabic_mixed_lines_keep_caret_and_hit_testing_at_the_painted_edge(cx: &mut gpui::TestAppContext) {
        let layout = Rc::new(std::cell::RefCell::new(None));
        let (_, cx) = cx.add_window_view(|_, _| AlignedTextProbe(layout.clone()));
        cx.update(|window, cx| window.draw(cx).clear());
        let state = layout.borrow();
        let text = state.as_ref().unwrap();
        let second = "اختبار Jubbio\n".len();
        let start = text.position_for_index(second).unwrap();
        let end = text.position_for_index(second + 2).unwrap();
        assert!(start.x > text.bounds().left() + px(30.));
        assert!((end.x - text.bounds().right()).abs() < px(1.));
        let mid = text.position_for_index(second + 1).unwrap();
        let point = gpui::point(mid.x + px(0.1), mid.y + px(1.));
        assert_eq!(text.closest_index_for_position(point), Ok(second + 1));
        assert_eq!(text.index_for_position(point), Ok(second + 1));
        assert_eq!(text.closest_index_for_position(start), Ok(second));
        assert_eq!(text.index_for_position(start), Ok(second));
        let near_end = gpui::point(end.x - px(0.1), mid.y + px(1.));
        assert_eq!(text.closest_index_for_position(near_end), Ok(second + 2));
        assert_eq!(text.index_for_position(near_end), Ok(second + 1));
    }

    impl Render for FontProbe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let painted = self.0.clone();
            home_window_root().child(gpui::deferred(
                gpui::canvas(
                    |_, window, _| {
                        let font = window.text_style().font();
                        assert_eq!(font.family.as_ref(), "Inter");
                        font
                    },
                    move |_, font, window, _| {
                        assert_eq!(window.text_style().font(), font);
                        painted.set(painted.get().saturating_add(1));
                    },
                )
                .size(px(16.0)),
            ))
        }
    }

    #[gpui::test]
    fn window_font_is_inherited_through_deferred_layout_and_paint(cx: &mut gpui::TestAppContext) {
        let painted = Rc::new(Cell::new(0));
        let (_, cx) = cx.add_window_view(|_, _| FontProbe(painted.clone()));
        cx.update(|window, cx| window.draw(cx).clear());
        assert!(painted.get() > 0);
    }
}

impl Render for HomeView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.stop_inactive_sticker();
        crate::media::begin_frame(cx);
        self.startup.first_frame();
        self.pump_dm_social(window, cx);
        self.social_window_actions(window, cx);
        self.voice_sync_window_fullscreen(window);
        self.name_style_pump(cx);
        self.updater_pump(cx);
        static TRACE_FRAMES: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        static OPEN_SETTINGS: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        static SERVER_PROFILE: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        static SETTINGS_SCROLL: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
        let started = TRACE_FRAMES.get_or_init(|| std::env::var_os("JUBBIO_TRACE_FRAMES").is_some())
            .then(std::time::Instant::now);
        let bench_started = self.bench.is_some().then(std::time::Instant::now);
        self.bench_frame(window);
        self.sync_drafts(cx);
        self.sync_conversation(window.is_window_active(), cx);
        self.apply_visible_theme(window);
        self.maybe_open_member_journey(cx);
        // TEMP-SETTINGS
        {
            static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if let Some(tab) = OPEN_SETTINGS.get_or_init(|| std::env::var("JUBBIO_OPEN_SETTINGS").ok()) {
                if self.data().is_some() && !DONE.swap(true, std::sync::atomic::Ordering::SeqCst) {
                    self.open_settings(cx);
                    if let Some(tab) = crate::user_settings::Tab::from_id(tab) {
                        self.settings_select_tab(tab, cx);
                    }
                }
            }
        }
        // TEMP-SETTINGS: open the server-profile select / pick the nth server (screenshot harness only).
        static SP_DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Some(mode) = SERVER_PROFILE.get_or_init(|| std::env::var("JUBBIO_SP").ok()).as_deref() {
            if !SP_DONE.load(std::sync::atomic::Ordering::Relaxed)
                && self.settings.as_ref().is_some_and(|state| state.server_profile.is_some())
            {
                let guilds = self.server_profile_guilds();
                if !guilds.is_empty() && !SP_DONE.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    if let Some(guild) = guilds.get(mode.parse::<usize>().unwrap_or(0)).map(|g| g.0.clone()) {
                        self.settings_pick_server_profile(guild, cx);
                    }
                }
            }
        }
        // TEMP-SETTINGS: scroll the settings content (screenshot harness only).
        let screenshot_offset = SETTINGS_SCROLL.get_or_init(|| std::env::var("JUBBIO_SETTINGS_SCROLL").ok()?.parse().ok());
        if let (Some(value), Some(state)) = (screenshot_offset, self.settings.as_ref()) {
            state.content_scroll.set_offset(gpui::point(gpui::px(0.0), gpui::px(-*value)));
        }
        self.cache_message_permissions();
        self.sync_message_selection();
        jubbio_ui::occluder::begin_frame();
        *self.chat_drop_target.borrow_mut() = None;
        self.viewport_w =f32::from(window.viewport_size().width);
        self.viewport_h = f32::from(window.viewport_size().height);
        #[cfg(debug_assertions)]
        {
            static VOICE_PREVIEW: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
            if let Some(mode) = VOICE_PREVIEW.get_or_init(|| std::env::var("JUBBIO_VOICE_PREVIEW").ok()) {
                let preview = self.voice_layout_preview(mode, window, cx);
                if let Some(started) = bench_started {
                    self.bench_rendered(started.elapsed());
                }
                return home_window_root().child(preview).into_any_element();
            }
        }
        self.scale_factor = window.scale_factor();
        let tip_layer = (!self.rail_drag.active()).then(|| crate::ui::tooltip::layer(window)).flatten();
        let moderation_blocked = self.moderation_blocks_current_scope();
        let in_app =
            !self.updater.gate && !moderation_blocked && matches!(self.load, Load::Ready(_))
                && self.realtime.snapshot_ready && self.realtime.error.is_none();
        if !in_app || self.settings_overlay_open() {
            self.rail_drag.cancel();
        }
        if !in_app || self.settings_overlay_open() || self.profile_modal.is_some() || self.gallery.is_some()
            || self.reactions_dialog.is_some() || self.open_menu.is_some() || self.menu_open
        {
            self.reaction_hover.dismiss();
        }
        if !in_app || !self.stream_native_visible_scope() {
            self.invalidate_stream_settings();
        }
        if !in_app || (!self.feed_native_visible() && !self.stream_native_visible()) {
            crate::video::hide_stream();
        }
        self.app_housekeeping(cx);
        self.voice_housekeeping(cx);
        if !in_app { self.close_social(cx); }
        self.overlay_sync_social(cx);
        if self.voice.social.is_none() && (!in_app || !self.app_native_visible()) {
            crate::video::app_host::park();
        }
        if !self.settings_overlay_open() {
            self.thaw_shell();
        }
        if let Some(updater) = self.updater_gate(cx) {
            return home_window_root()
                .flex()
                .flex_col()
                .bg(Theme::surface_base())
                .child(self.title_bar(false, window, cx))
                .child(updater)
                .into_any_element();
        }

        crate::video::begin_watch_media_frame();
        self.update_app_tour(in_app, window, cx);
        // A settings panel covers the title bar; only the window buttons stay on top of it.
        let bar_under_panel = in_app && self.settings_overlay_open();
        let preview = !moderation_blocked && self.startup_shell();
        self.sync_menu_counts(in_app && !moderation_blocked && !bar_under_panel, cx);
        if in_app && self.bench.is_none() && self.realtime.snapshot_ready {
            self.refresh_device_alerts(window.is_window_active(), cx);
        }
        let banners = if in_app || preview { self.top_banners(cx) } else { Vec::new() };
        let body = self.render_body(window, moderation_blocked, bar_under_panel, cx);
        self.route_motion.schedule(window);
        self.sync_crop_preview_atlas(window);
        let message_overlay = in_app.then(|| self.message_overlay_layer(window, cx)).flatten();
        let controls_over_panel = bar_under_panel.then(|| self.window_controls_overlay(window, cx));
        // the bar stays in the layout (the page behind the panel does not move); the body is pulled up over it
        let bar = Some(self.title_bar(in_app || preview, window, cx));
        if let Some(started) = started {
            eprintln!("render: {:.1} ms", started.elapsed().as_secs_f64() * 1000.0);
        }
        if let Some(started) = bench_started {
            self.bench_rendered(started.elapsed());
        }
        if in_app {
            home_window_root()
                .track_focus(&self.focus_handle)
                .on_modifiers_changed(cx.listener(|this, event: &gpui::ModifiersChangedEvent, _, cx| {
                    this.voice_capture_modifiers(event.modifiers, cx);
                }))
                .capture_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                    if this.rail_drag_key(event, window, cx) {
                        cx.stop_propagation();
                        return;
                    }
                    if this.app_tour.is_active() { return; }
                    // The Voice page's shortcut editor owns every key while it waits for a binding.
                    if crate::user_settings_voice::capture_active(this.settings.as_ref())
                        && this.voice_capture_key(event, cx)
                    {
                        cx.stop_propagation();
                        return;
                    }
                    if crate::overlay::page::capture_active(this.settings.as_ref()) && this.overlay_capture_key(event, cx) {
                        cx.stop_propagation();
                        return;
                    }
                    if this.quick.is_some() && matches!(event.keystroke.key.as_str(), "up" | "down") && this.quick_key(&event.keystroke.key, cx) {
                        cx.stop_propagation();
                        return;
                    }
                    let modifiers = event.keystroke.modifiers;
                    if (modifiers.control || modifiers.platform) && !modifiers.shift && !modifiers.alt && event.keystroke.key == "k" {
                        if this.quick.is_some() {
                            this.close_quick_switcher(cx);
                            cx.stop_propagation();
                            return;
                        }
                        if let Some(ms) = this.server_settings.as_mut().filter(|s| s.active == "members").and_then(|s| s.members.as_mut()).filter(|m| m.kick.is_none() && m.remove_role.is_none() && m.assigner_open.is_none()) {
                            ms.search_open = true;
                            ms.search.read(cx).focus(window);
                            cx.stop_propagation(); cx.notify(); return;
                        }
                    }
                    if (modifiers.control || modifiers.platform)
                        && !modifiers.shift && !modifiers.alt
                        && event.keystroke.key == "k"
                        && this.server_settings.is_none() && this.settings.is_none()
                        && matches!(this.active_route(), crate::navigation::Route::Friends)
                    {
                        this.friends_ui.search.read(cx).focus(window);
                        cx.stop_propagation();
                        cx.notify();
                    } else if (modifiers.control || modifiers.platform) && !modifiers.shift && !modifiers.alt && event.keystroke.key == "k" && !this.settings_open() {
                        this.toggle_quick_switcher(window, cx);
                        cx.stop_propagation();
                    } else {
                        let typing = !this.focus_handle.is_focused(window);
                        if this.global_shortcut(event, window, typing, cx) {
                            cx.stop_propagation();
                        }
                    }
                }))
                .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" && this.is_role_preview() && !this.settings_open() {
                        this.close_role_preview(cx);
                        cx.stop_propagation();
                        return;
                    }
                    if event.keystroke.key == "escape" && this.voice_escape(window, cx) { cx.stop_propagation(); return; }
                    if event.keystroke.key == "escape" && this.dismiss_message_overlay(cx) { cx.stop_propagation(); return; }
                    if this.focus_handle.is_focused(window) && event.keystroke.modifiers.control && event.keystroke.key == "c" {
                        let selected = this.selected_message_text();
                        if !selected.is_empty() { cx.write_to_clipboard(gpui::ClipboardItem::new_string(selected)); cx.stop_propagation(); }
                    }
                }))
                .on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, _, cx| {
                    let channel = this.chat_drop_target.borrow().clone();
                    if let Some(channel) = channel {
                        this.add_composer_paths(channel, paths.paths().to_vec(), cx);
                    }
                }))
                .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.message_ui.selection.dragging = false))
                .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, _| this.message_ui.selection.dragging = false))
                .flex()
                .flex_col()
                .bg(Theme::surface_base())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                        if this.app_tour.is_active() { return; }
                        if this.voice_capture_mouse(MouseButton::Left, event.modifiers, cx) {
                            cx.stop_propagation();
                            return;
                        }
                        window.focus(&this.focus_handle);
                        if !this.message_ui.selection.key.is_empty() { this.message_ui.selection = Default::default(); cx.notify(); }
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                        if this.voice_capture_mouse(MouseButton::Right, event.modifiers, cx) { cx.stop_propagation(); }
                    }),
                )
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                        if this.voice_capture_mouse(MouseButton::Middle, event.modifiers, cx) { cx.stop_propagation(); }
                    }),
                )
                .on_mouse_down(
                    MouseButton::Navigate(gpui::NavigationDirection::Back),
                    cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                        if this.voice_capture_mouse(MouseButton::Navigate(gpui::NavigationDirection::Back), event.modifiers, cx) { cx.stop_propagation(); }
                    }),
                )
                .on_mouse_down(
                    MouseButton::Navigate(gpui::NavigationDirection::Forward),
                    cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                        if this.voice_capture_mouse(MouseButton::Navigate(gpui::NavigationDirection::Forward), event.modifiers, cx) { cx.stop_propagation(); }
                    }),
                )
                .children(bar)
                .children(banners)
                .child(div().relative().flex_1().min_h_0().w_full().when(bar_under_panel, |d| d.mt(px(-TITLE_BAR_IN_APP))).child(body).child(crate::ui::scrollbar::drag_guard()))
                .children(self.dashboard_dialog_layer(window, cx))
                .children(tip_layer)
                .children(controls_over_panel)
                .children(self.voice_fullscreen_layer(cx))
                .children(self.stage_editor(cx))
                .children(self.announcement_dialog(cx))
                .children(self.voice_widget_layer(window, cx))
                .children(message_overlay)
                .children(self.quick_switcher_layer(cx))
                .children(self.shortcuts_layer(cx))
                .children(self.folder_modal_layer(cx))
                .children(self.timeout_modal_layer(cx))
                .children(self.moderation_layer(window, cx))
                .children(self.changelog_layer(window, cx))
                .children(self.app_tour_layer(cx))
                .child(self.rail_drag_layer(window, cx))
                .child(gpui::deferred(
                    gpui::canvas(|_, _, _| (), |_, _, _, _| crate::video::finish_chat_media_frame())
                        .absolute().size_0()
                ).with_priority(320))
                .child(gpui::canvas(|_, _, _| (), |_, _, _, _| crate::video::app_host::finish_frame()).absolute().size_0())
                .into_any_element()
        } else if preview {
            // Reserve exactly the same title-bar space as the interactive home.
            div()
                .size_full()
                .flex()
                .flex_col()
                .bg(Theme::surface_base())
                .font(crate::theme::inter(gpui::FontWeight::NORMAL))
                .track_focus(&self.focus_handle)
                .children(bar)
                .children(banners.into_iter().map(|banner| {
                    div().relative().w_full().flex_none().child(banner).child(div().absolute().inset_0().occlude())
                }))
                .child(div().relative().flex_1().min_h_0().w_full().child(body))
                .into_any_element()
        } else {
            home_window_root()
                .relative()
                .track_focus(&self.focus_handle)
                .when(!moderation_blocked, |root| root.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, _| {
                        window.focus(&this.focus_handle);
                    }),
                ))
                .child(body)
                .child(div().absolute().top_0().left_0().w_full().children(bar))
                .children(moderation_blocked.then(|| self.moderation_layer(window, cx)).flatten())
                .children(tip_layer)
                .into_any_element()
        }
    }
}

impl HomeView {
    fn render_body(&mut self, window: &mut Window, moderation_blocked: bool, bar_under_panel: bool, cx: &mut Context<Self>) -> AnyElement {
        self.sync_api_feedback(cx);
        self.forum_unread_discover(cx);
        let voice_layer = (!moderation_blocked).then(|| self.voice_layer(window, cx)).flatten();
        let call_layer = (!moderation_blocked).then(|| self.dm_call_layer(cx)).flatten();
        let oauth_layer = (!moderation_blocked).then(|| self.store_oauth_dialog(window, cx)).flatten();
        let update_dialog = self.updater_dialog(cx);
        self.set_toasts_active(window.is_window_active(), cx);
        #[cfg(windows)]
        {
            self.overlay.main_hwnd = crate::overlay::win_hwnd(window);
        }
        // the overlay starts from the real state: a window that was never in front gets no deactivation event to correct it
        // (on Windows the overlay's tick asks the system for the focus instead)
        #[cfg(not(windows))]
        if self.overlay.main_active != window.is_window_active() {
            self.overlay_main_active(window.is_window_active(), cx);
        }
        self.drop_left_message_marker();
        if self.realtime.activation.is_none() {
            self.realtime.activation = Some(cx.observe_window_activation(window, |this, window, cx| {
                this.set_toasts_active(window.is_window_active(), cx);
                this.overlay_main_active(window.is_window_active(), cx);
                this.sync_conversation(window.is_window_active(), cx);
                if !window.is_window_active() {
                    crate::ui::scrollbar::cancel_drag();
                    this.finish_sidebar_resize(cx);
                    this.thread_drag_finish(cx);
                    this.finish_forum_resize(cx);
                    this.finish_voice_chat_resize(cx);
                    this.voice_drawer_finish(cx);
                    this.voice_widget_release(cx);
                    this.finish_dashboard_resize(cx);
                    if this.rail_drag.cancel() { this.refresh_rail(cx); }
                }
                if window.is_window_active() {
                    this.check_session_expiry(cx);
                    this.moderation_refresh_on_focus(cx);
                    this.refresh_guild_events_on_focus(cx);
                    this.refresh_open_family(cx);
                    this.app_notifications_sync(cx);
                    if let Some(gateway) = &this.gateway {
                        gateway.probe();
                    }
                    this.acknowledge_open_channel(cx);
                }
            }));
        }
        let root = div()
            .relative()
            .flex()
            .size_full()
            // pulled up over the title bar (see `render`): the page keeps its place, the panels (absolute, inset 0) reach the top
            .when(bar_under_panel, |root| root.pt(px(TITLE_BAR_IN_APP)))
            .bg(Theme::surface_base())
            .text_color(Theme::text_primary())
            .children(voice_layer)
            .children(call_layer)
            .children(oauth_layer)
            .children((!moderation_blocked).then(||self.bot_consent_dialog(cx)).flatten())
            .children(update_dialog);
        match &self.load {
            Load::Loading | Load::Failed(_) => self.startup_view(window, cx),
            Load::SignedOut => self.login_view(window, cx),
            Load::Ready(_) if moderation_blocked => root.into_any_element(),
            Load::Ready(_) if !self.realtime.snapshot_ready || self.realtime.error.is_some() => {
                self.startup_view(window, cx)
            }
            Load::Ready(_) => {
                self.sync_guild_admin_tools(cx);
                let menu = self.menu_open.then(|| self.user_menu(window, cx));
                let rail_menu = self.menu_element(cx);
                let inbox = self.inbox_layer(window,cx);
                let friend_dialogs = self.friends_dialogs(cx);
                let dm_dialog = self.dm_card_dialog(cx);
                let profile_modal = self.profile_modal_layer(window, cx);
                let invite_modal = self.invite_modal_layer(window, cx);
                let settings = self.settings_layer(window, cx);
                let server_settings = self.server_settings_layer(window, cx);
                let channel_settings = self.channel_settings_layer(window, cx);
                let category_settings = self.category_settings_layer(window, cx);
                let user_popover = self.user_popover_layer(window, cx);
                let reaction_hover = self.reaction_hover_layer(window, cx);
                let gallery = self.gallery_layer(window, cx);
                let start_chat = self.start_chat_layer(cx);
                let create_group = self.create_group_layer(window, cx);
                let characters_dialog = self.tasks_characters_dialog(cx);
                let create_server = self.create_server_layer(cx);
                let link_warning = self.link_warning_layer(cx);
                let report = self.report_layer(cx);
                let forward = self.forward_layer(cx);
                let guild_preview = self.guild_preview_layer(cx);
                let reactions = self.reactions_dialog_layer(cx);
                self.follow_route();
                // Sonner floats above the page and takes no room.
                // Dialog backdrops are positioned relative to their parent.
                // A normal flex sibling after the shell has no width left.
                let toasts = div().absolute().inset_0().size_full()
                    .child(self.auth_toasts(cx))
                    .children(self.guild_suggestion_layer(window, cx))
                    .children(self.guild_admin_layer(cx))
                    .children(self.guild_community_layer(cx)).into_any_element();
                if self.server.is_some() || self.is_role_preview() {
                    let (sidebar, content) = self.server_page(window, cx);
                    let forum_create = self.forum_create_layer(window, cx);
                    let forum_edit = self.forum_edit_layer(window, cx);
                    let forum_delete = self.forum_delete_layer(cx);
                    let channel_topic = self.channel_topic_layer(window, cx);
                    let shell = self.compose_shell(sidebar, content, None, true, window, cx);
                    root.child(shell)
                        .children(menu)
                        .children(rail_menu)
                        .children(inbox)
                        .children(friend_dialogs)
                        .children(dm_dialog)
                        .children(user_popover)
                        .children(reaction_hover)
                        .children(gallery)
                        .children(profile_modal)
                        .children(invite_modal)
                        .children(start_chat)
                        .children(create_group)
                        .children(characters_dialog)
                        .children(create_server)
                        .children(forum_create)
                        .children(forum_edit)
                        .children(forum_delete)
                        .children(channel_topic)
                        .children(link_warning)
                        .children(report)
                        .children(forward)
                        .children(reactions)
                        .children(settings)
                        .children(server_settings)
                        .children(guild_preview)
                        .children(channel_settings)
                        .children(category_settings)
                        .child(toasts)
                        .into_any_element()
                } else if self.tasks.is_some() {
                    // The Jubit tasks & rewards page shares the home sidebar (rail + DM sidebar),
                    // like the friends page does; the tasks view fills the content region.
                    let sidebar = self.panes(cx).dm_sidebar();
                    let content = self.tasks_page(window, cx);
                    let redeem = self.tasks_redeem_dialog(cx);
                    let shell = self.compose_shell(sidebar, content, None, false, window, cx);
                    root.child(shell)
                        .children(menu)
                        .children(rail_menu)
                        .children(inbox)
                        .children(friend_dialogs)
                        .children(dm_dialog)
                        .children(user_popover)
                        .children(reaction_hover)
                        .children(gallery)
                        .children(profile_modal)
                        .children(invite_modal)
                        .children(start_chat)
                        .children(create_group)
                        .children(characters_dialog)
                        .children(create_server)
                        .children(link_warning)
                        .children(report)
                        .children(forward)
                        .children(redeem)
                        .children(settings)
                        .children(server_settings)
                        .children(guild_preview)
                        .child(toasts)
                        .into_any_element()
                } else if self.feed.is_some() {
                    // The live feed page shares the home sidebar (rail + DM sidebar), like the
                    // friends and tasks pages; the feed view fills the content region.
                    let sidebar = self.panes(cx).dm_sidebar();
                    let content = self.feed_page(window, cx);
                    let shell = self.compose_shell(sidebar, content, None, false, window, cx);
                    root.child(shell)
                        .children(menu)
                        .children(rail_menu)
                        .children(inbox)
                        .children(friend_dialogs)
                        .children(dm_dialog)
                        .children(user_popover)
                        .children(reaction_hover)
                        .children(gallery)
                        .children(profile_modal)
                        .children(invite_modal)
                        .children(start_chat)
                        .children(create_group)
                        .children(characters_dialog)
                        .children(create_server)
                        .children(link_warning)
                        .children(report)
                        .children(forward)
                        .children(settings)
                        .children(server_settings)
                        .children(guild_preview)
                        .child(toasts)
                        .into_any_element()
                } else if self.discover.is_some() {
                    // The catalog fills the screen. Opening a public guild uses the real
                    // server shell without setting member state or subscribing to channels.
                    let shell = if self.has_discovery_guest() {
                        let (sidebar, content) = self.server_page(window, cx);
                        self.compose_shell(sidebar, content, None, true, window, cx)
                    } else {
                        let content = self.discover_page(window, cx);
                        self.compose_shell_opts(div().into_any_element(), content, None, false, true, window, cx)
                    };
                    root.child(shell)
                        .children(menu)
                        .children(rail_menu)
                        .children(inbox)
                        .children(friend_dialogs)
                        .children(dm_dialog)
                        .children(user_popover)
                        .children(reaction_hover)
                        .children(gallery)
                        .children(profile_modal)
                        .children(invite_modal)
                        .children(start_chat)
                        .children(create_group)
                        .children(characters_dialog)
                        .children(create_server)
                        .children(link_warning)
                        .children(report)
                        .children(forward)
                        .children(settings)
                        .children(server_settings)
                        .children(guild_preview)
                        .child(toasts)
                        .into_any_element()
                } else if self.store.is_some() {
                    // React `StorePage` is FULL-WIDTH like `DiscoverPage`: no left content sidebar,
                    // only the 72px rail (in vertical layout). The store view fills the whole
                    // content region. The dev-server card can open the guild-preview modal. When a
                    // store card was clicked, the app-detail sub-page overlays the list instead.
                    let sidebar = div().into_any_element();
                    let content = if self.store_detail.is_some() {
                        self.store_detail_page(cx)
                    } else {
                        self.store_page(window, cx)
                    };
                    let install_dialog = self.install_dialog_root(window, cx);
                    let shell = self.compose_shell_opts(sidebar, content, None, false, true, window, cx);
                    root.child(shell)
                        .children(install_dialog)
                        .children(menu)
                        .children(rail_menu)
                        .children(inbox)
                        .children(friend_dialogs)
                        .children(dm_dialog)
                        .children(user_popover)
                        .children(reaction_hover)
                        .children(gallery)
                        .children(profile_modal)
                        .children(invite_modal)
                        .children(start_chat)
                        .children(create_group)
                        .children(characters_dialog)
                        .children(create_server)
                        .children(link_warning)
                        .children(report)
                        .children(forward)
                        .children(settings)
                        .children(server_settings)
                        .children(guild_preview)
                        .child(toasts)
                        .into_any_element()
                } else if self.nexus_page_open() {
                    // Nexus shares the home sidebar with friends, tasks and the dashboard.
                    let sidebar = self.panes(cx).dm_sidebar();
                    let content = self.nexus_page(window, cx);
                    let shell = self.compose_shell(sidebar, content, None, false, window, cx);
                    root.child(shell)
                        .children(menu)
                        .children(rail_menu)
                        .children(inbox)
                        .children(friend_dialogs)
                        .children(dm_dialog)
                        .children(user_popover)
                        .children(reaction_hover)
                        .children(gallery)
                        .children(profile_modal)
                        .children(invite_modal)
                        .children(start_chat)
                        .children(create_group)
                        .children(characters_dialog)
                        .children(create_server)
                        .children(link_warning)
                        .children(report)
                        .children(forward)
                        .children(settings)
                        .children(server_settings)
                        .children(guild_preview)
                        .child(toasts)
                        .into_any_element()
                } else if self.dashboard_is_open() {
                    // The home dashboard page shares the home sidebar (rail + DM sidebar), like the
                    // friends, tasks and feed pages; the dashboard view fills the content region.
                    let sidebar = self.panes(cx).dm_sidebar();
                    let content = self.dashboard_page(window, cx);
                    let shell = self.compose_shell(sidebar, content, None, false, window, cx);
                    root.child(shell)
                        .children(menu)
                        .children(rail_menu)
                        .children(inbox)
                        .children(friend_dialogs)
                        .children(dm_dialog)
                        .children(user_popover)
                        .children(reaction_hover)
                        .children(gallery)
                        .children(profile_modal)
                        .children(invite_modal)
                        .children(start_chat)
                        .children(create_group)
                        .children(characters_dialog)
                        .children(create_server)
                        .children(link_warning)
                        .children(report)
                        .children(forward)
                        .children(settings)
                        .children(server_settings)
                        .children(guild_preview)
                        .child(toasts)
                        .into_any_element()
                } else {
                    let vertical = self.nav_vertical();
                    let _ = vertical;
                    let sidebar = self.panes(cx).dm_sidebar();
                    // React `DMPage`: a one-to-one DM shows the w-80 `DMUserProfile` panel on the
                    // right, toggled by the header's users-group button (`dm_profile_open`). Group
                    // DMs show a members sidebar (not ported); a DM with no participant yet shows
                    // nothing. The panel is BUILT whenever the DM is a valid 1:1 conversation — the
                    // `dm_profile_open` flag is passed in and the panel animates its own width
                    // 0 ↔ 320 open/closed, so the panel must still be rendered while CLOSING.
                    let has_participant = self
                        .dm
                        .as_ref()
                        .map(|state| state.index)
                        .and_then(|index| self.data().and_then(|data| data.dms.get(index)))
                        .is_some_and(|dm| !dm.is_group && dm.participant.is_some());
                    let profile = self.dm.is_some().then(|| self.dm_side_panel(has_participant, cx));
                    let edit_group = self.edit_group_layer(window, cx);
                    let content = match self.dm.as_ref().map(|state| state.index) {
                        // React `DMPage` floating layout: header strip + chat card + profile card.
                        // `dm_floating` owns the whole content region; `compose_shell` gets no
                        // separate members pane here (that is the server layout's flush path).
                        Some(index) => {
                            let dm = self.data().and_then(|data| data.dms.get(index));
                            let title = dm.map(dm_title).unwrap_or_default();
                            let is_group = dm.map(|dm| dm.is_group).unwrap_or(false);
                            let welcome_avatar = dm.and_then(|dm| {
                                if dm.is_group {
                                    dm.icon.clone()
                                } else {
                                    dm.participant.as_ref().and_then(|p| p.avatar_url.clone())
                                }
                            });
                            let placeholder = crate::i18n::format("chat.placeholderDM", &[("name", &title)]);
                            let header = self.dm_header_info(index);
                            // Build items + meta, size the list with scroll anchoring, note whether
                            // an older page should be fetched — same path as the server channel.
                            let meta = crate::chat::messages::ChatMeta {
                                first_unread: self.stores.new_message_markers.get(&header.channel_id).cloned(),
                                welcome_name: title.clone(),
                                welcome_topic: None,
                                welcome_avatar,
                                is_dm: true,
                                is_group,
                                is_forum: false,
                                has_more: self.dm.as_ref().is_some_and(|state| state.pagination.has_more),
                                loading_older: self.dm.as_ref().is_some_and(|state| state.pagination.loading_older),
                            };
                            let own = self.data().map(|data| data.me.id.to_string());
                            let (list_state, items, error, wants_older) = match self.dm.as_mut() {
                                Some(state) => {
                                    let list_state = state.messages_list.clone();
                                    match &state.messages {
                                        Fetch::Ready(rows) => {
                                            let pending = self.message_ui.pending_messages.get(&header.channel_id)
                                                .map_or(&[][..], Vec::as_slice);
                                            let items = rows.chat_rows(&meta, pending);
                                            Self::sync_chat_list(&items, own.as_deref(), &mut state.pagination, &list_state);
                                            let wants = Self::near_top_wants_older(&state.pagination, &list_state);
                                            (list_state, Some(items), None, wants)
                                        }
                                        Fetch::Failed(error) => (list_state, None, Some(error.clone()), false),
                                        Fetch::Loading => (list_state, None, None, false),
                                    }
                                }
                                None => (ListState::new(0, ListAlignment::Bottom, px(0.0)), None, None, false),
                            };
                            if wants_older {
                                self.load_older_messages(cx);
                            }
                            self.dm_floating(placeholder, header, items, meta, error, list_state, profile, cx)
                        }
                        None => self.friends_page(window, cx),
                    };
                    let shell = self.compose_shell(sidebar, content, None, false, window, cx);
                    root.child(shell)
                        .children(menu)
                        .children(rail_menu)
                        .children(inbox)
                        .children(friend_dialogs)
                        .children(dm_dialog)
                        .children(user_popover)
                        .children(reaction_hover)
                        .children(gallery)
                        .children(profile_modal)
                        .children(invite_modal)
                        .children(start_chat)
                        .children(create_group)
                        .children(edit_group)
                        .children(characters_dialog)
                        .children(create_server)
                        .children(link_warning)
                        .children(report)
                        .children(forward)
                        .children(reactions)
                        .children(settings)
                        .children(server_settings)
                        .children(guild_preview)
                        .child(toasts)
                        .into_any_element()
                }
            }
        }
    }
}

#[test]
fn newer_history_keeps_older_cursor_and_rechecks_concurrent_arrivals() {
    use crate::app_api::{MessagesPage, PageInfo};
    let msg = |id: &str| Message { id: id.to_string(), ..Default::default() };
    let mut rows: ChatHistory = vec![msg("10")].into();
    let mut page = Pagination {
        around_history: true, has_more: true, oldest_cursor: Some("10".into()), ..Default::default()
    };
    HomeView::append_newer_page(&mut rows, &mut page, MessagesPage {
        messages: vec![msg("12"), msg("11"), msg("10"), msg("12")],
        page_info: PageInfo { has_prev: true, ..Default::default() },
    });
    assert_eq!(rows.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["10", "11", "12"]);
    assert!(page.around_history && page.has_more && page.preserve_tail);
    assert_eq!(page.oldest_cursor.as_deref(), Some("10"));
    page.newer_arrived = true;
    HomeView::append_newer_page(&mut rows, &mut page, MessagesPage::default());
    assert!(page.around_history);
    page.newer_arrived = false;
    HomeView::append_newer_page(&mut rows, &mut page, MessagesPage {
        messages: vec![msg("13")], ..Default::default()
    });
    assert!(!page.around_history);
    assert_eq!(rows.last().unwrap().id, "13");
}
