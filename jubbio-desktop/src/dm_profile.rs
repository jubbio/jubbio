//! The right-hand DM profile panel of a one-to-one conversation (`components/app/DMUserProfile.tsx`,
//! `jubbio-native/ui/dm_profile.slint` `DmUserProfile`): the w-80 (308px with the page padding) card
//! that sits where the server page shows its member list.
//!
//! Top to bottom: a banner (the participant's banner image, else a gradient fallback) with the avatar
//! overlapping it and a presence badge; the custom-status bubble to the right of the avatar; the name
//! (+ a crown for a server owner) and `@username`; a bot card for a bot account; the (skeleton)
//! friend-action buttons; the badges grid; the mutual-friends stack; the bio with show-more; and the
//! (skeleton) friend-note box. The data all comes from the already-loaded `DMParticipant`, except the
//! badges and mutual friends, which are fetched per open DM into `ProfileData`.
//!
//! The friend-action buttons and the note editor are drawn as visual skeletons here: the port's
//! priority is the visual match and the correct display of the data that already exists. Wiring them
//! to the live friend-request / block / note state machine (`friends::mod`) is a follow-up; the
//! layout and sizes are in place so that work is additive.
use crate::app_api::DMParticipant;
use crate::friends::Confirm;
use crate::home::HomeView;
use crate::input::{Edited, TextInput};
use crate::menus::Owner;
use crate::profile_theme::Palette;
use crate::rest::badge::UserBadge;
use crate::rest::friends::MutualFriendItem;
use crate::theme::{alpha, tw, Theme};
use crate::ui::icon;
use crate::ui::presence::presence_badge;
use crate::ui::menu::Quick;
use crate::ui::{MenuEntry, SimpleTooltip};
use gpui::{
    div, ease_in_out, point, prelude::*, px, Animation, AnimationExt, AnyElement, Context, ElementId, Entity,
    FontWeight, ObjectFit, Rgba, SharedString,
};

/// Open/close width gate for the shared DM side panel. The inner content is rendered at a fixed
/// width per conversation type. Only the clipping wrapper changes width so the
/// content is revealed/hidden by a clip, never re-laid-out (no squish). Mirrors the `slide`/`fade`/
/// `pill` thread-locals in `friends/view.rs`: `with_animation` replays its 0→1 delta on every
/// (re)mount, so the gate must report `Animate` for the whole DURATION window after the open flag
/// actually flips, and `Static` otherwise — a scroll / data refresh that does not flip `open` keeps
/// the settled width and never retriggers the slide. Render-thread only, so a thread-local suffices.
pub(crate) mod panel {
    use std::cell::RefCell;
    use std::time::{Duration, Instant};

    pub const DURATION: Duration = Duration::from_millis(180);
    /// The settled open width of the clipping wrapper (the panel card is 308px + its 12px right
    /// padding = 320px, React `w-80`).
    pub const PANEL_W: f32 = 320.0;

    thread_local! {
        static STATE: RefCell<Option<(bool, Instant)>> = const { RefCell::new(None) };
    }

    pub enum Phase {
        /// Paint statically at this width (no animation element): target width when open, 0.0 when closed.
        Static(f32),
        /// Tween the wrapper width from `from` to `to` over DURATION.
        Animate { from: f32, to: f32 },
    }

    /// Clear the slide state so the next render settles in place with no animation. Called when a
    /// DM is opened, so switching conversations shows the panel in its final open/closed state
    /// instantly (the slide is only for the header toggle, not for opening a DM).
    pub fn reset() {
        STATE.with(|state| *state.borrow_mut() = None);
    }

    /// Report the width phase for this render given the current `open` flag. The window only
    /// (re)starts when `open` actually flips.
    pub fn target(open: bool, width: f32) -> Phase {
        let settled = if open { width } else { 0.0 };
        // A timestamp already outside the animation window, so a render that only SETTLES in place
        // (first mount / fresh open) never trips the "still inside the window" branch below and
        // replays a slide the user did not trigger — the open-time blink. A real flip stamps a
        // fresh `now` and does animate.
        let settled_at = Instant::now().checked_sub(DURATION).unwrap_or_else(Instant::now);
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            match *state {
                // First render: settle in place, no slide (fresh mount / first open).
                None => {
                    *state = Some((open, settled_at));
                    Phase::Static(settled)
                }
                // Flag just flipped: slide from the opposite width to the new settled width.
                Some((was, _)) if was != open => {
                    *state = Some((open, Instant::now()));
                    Phase::Animate { from: if open { 0.0 } else { width }, to: settled }
                }
                // Unchanged, still inside the window: keep tweening to the settled width.
                Some((_, since)) if since.elapsed() < DURATION => {
                    Phase::Animate { from: if open { 0.0 } else { width }, to: settled }
                }
                // Unchanged, window elapsed: settle.
                Some(_) => Phase::Static(settled),
            }
        })
    }
}

/// The persisted "show the DM user-profile panel" preference (React `DMPage`'s `showUserProfile`,
/// stored in `localStorage`). A single global flag — React does not key it per user — kept in
/// `Jubbio/ui-prefs.json` in the per-OS preferences directory alongside the rail's
/// `folders-*.json` (`rail::store_path`). Read
/// once at startup into `HomeView::dm_profile_open` so the panel opens straight into its last state
/// with no slide, and written whenever the header toggle flips it.
pub(crate) mod pref {
    use serde_json::{json, Value};

    const KEY: &str = "showUserProfile";
    /// React defaults `showUserProfile` to true (the panel is shown) when nothing is stored.
    const DEFAULT: bool = true;

    fn store_path() -> Option<std::path::PathBuf> {
        Some(crate::platform::prefs_dir()?.join("ui-prefs.json"))
    }

    fn read_doc() -> Value {
        store_path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}))
    }

    /// The stored panel-open preference, or the React default when nothing is saved.
    pub fn show_user_profile() -> bool {
        read_doc()[KEY].as_bool().unwrap_or(DEFAULT)
    }

    /// Persist the panel-open preference. Best-effort: a write failure (e.g. no home directory) is ignored,
    /// exactly like the rail's folder-state save.
    pub fn set_show_user_profile(open: bool) {
        let Some(path) = store_path() else { return };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let mut doc = read_doc();
        doc[KEY] = Value::Bool(open);
        if let Ok(text) = serde_json::to_string(&doc) {
            let _ = std::fs::write(path, text);
        }
    }
}

/// Badges and mutual friends of the open DM's participant, loaded once per conversation, plus the
/// per-panel UI state (bio expand, note editor) that React keys by `channel_id`.
#[derive(Default)]
pub struct ProfileData {
    /// The participant id this data was fetched for; a late response for a different id is dropped.
    pub user_id: i64,
    pub badges_loading: bool,
    pub badges: Vec<UserBadge>,
    pub mutual_loading: bool,
    pub mutual_count: i64,
    pub mutual: Vec<MutualFriendItem>,
    /// Bio show-more state (collapsed by default on a new peer, like `DMBioSection`).
    pub bio_expanded: bool,
    pub history_expanded: bool,
    /// The friend note: the editor, its loaded/saved state and whether a save/delete is in flight.
    pub note: Option<Entity<TextInput>>,
    /// The note text currently in the editor (mirrored on each edit for the counter/validation).
    pub note_text: String,
    /// A note was saved on the server (shows the Delete action).
    pub note_saved: bool,
    /// A save or delete is in flight.
    pub note_busy: bool,
    pub(crate) note_dirty: bool,
    pub(crate) note_cache_revision: Option<u64>,
}


/// The friendship state of the DM participant, from the friends list and the request / block
/// stores — the `ProfileUserData` flags the Slint `FriendActionButtons` branches on.
#[derive(Default, Clone)]
pub(crate) struct FriendState {
    pub is_friend: bool,
    pub is_sent_pending: bool,
    pub is_received_pending: bool,
    pub is_blocked: bool,
}

impl HomeView {
    /// Fetches the open DM participant's badges and mutual friends into `DmState::profile`. Called
    /// from `open_dm`; a response that arrives after the user switched conversations is dropped by
    /// comparing the participant id.
    pub(crate) fn load_dm_profile(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(person) = self.data().and_then(|data| {
            let dm = data.dms.get(index)?;
            dm.participant.as_ref().filter(|_| !dm.is_group).cloned()
        }) else {
            return;
        };
        let user_id = person.user_id;
        let is_self = self.data().map(|data| data.me.id) == Some(user_id);
        // A bot or yourself: React skips the friend-detection, mutual and note calls. Badges are
        // skipped for yourself (`useUserBadges(..., !isSelf)`) but loaded for a bot.
        let want_mutual = !is_self && person.is_bot != Some(true);
        let is_friend = self.dm_is_friend(user_id);
        // The note editor (friends only, like `can-note` in the Slint). Reset per conversation.
        let note = (is_friend && !is_self).then(|| {
            let input = cx.new(|cx| TextInput::new(crate::i18n::tr("dm.notePlaceholder"), false, cx).with_multiline().with_max_len(190));
            cx.subscribe(&input, move |this: &mut Self, input, _: &Edited, cx| {
                if let Some(state) = this.dm.as_mut() {
                    state.profile.note_text = input.read(cx).text().to_owned();
                    state.profile.note_dirty = true;
                }
                cx.notify();
            })
            .detach();
            input
        });
        if let Some(state) = self.dm.as_mut() {
            state.profile = ProfileData {
                user_id,
                badges_loading: !is_self,
                mutual_loading: want_mutual,
                note,
                ..Default::default()
            };
        }
        let mut sections = Vec::new();
        if !is_self { sections.push(crate::profile_store::Section::Badges); }
        if want_mutual { sections.push(crate::profile_store::Section::Friends); }
        if is_friend && !is_self { sections.push(crate::profile_store::Section::Note); }
        self.ensure_profile_sections(user_id, sections, cx);
    }

    /// Whether the open DM participant is a (non-blocked) friend, from the friends list.
    fn dm_is_friend(&self, user_id: i64) -> bool {
        self.data()
            .is_some_and(|data| data.friends.iter().any(|f| f.friend_id == user_id && !f.is_blocked))
    }

    /// Resolves the friendship state of the DM participant from the friends list and the request /
    /// block stores — mirrors React's `isFriendState` / `isSentPending` / `isReceivedPending` /
    /// `isBlockedByMe`.
    pub(crate) fn dm_friend_state(&self, person: &DMParticipant) -> FriendState {
        let id = person.user_id;
        let key = id.to_string();
        let is_friend = self.dm_is_friend(id);
        let is_blocked = person.is_blocked_by_me == Some(true) || self.stores.blocked_users.contains_key(&key);
        FriendState {
            is_friend,
            // A pending request only counts when not already a friend (React gates on `!isFriendState`).
            is_sent_pending: !is_friend && self.stores.outgoing_requests.contains_key(&key),
            is_received_pending: !is_friend && self.stores.incoming_requests.contains_key(&key),
            is_blocked,
        }
    }

    /// The DM panel's 3-dot menu entries: the Slint `panel_menu` — block/unblock, report, and
    /// remove when the peer is a friend (no "send message" entry, unblock replaces block).
    fn dm_more_menu(&self, friend: &FriendState) -> Vec<MenuEntry> {
        let mut rows = Vec::new();
        if friend.is_blocked {
            rows.push(MenuEntry::item("unblock", crate::i18n::tr("friends.unblock")).icon("icons/solar-forbidden-bold-duotone.svg"));
        } else {
            rows.push(
                MenuEntry::item("block", crate::i18n::tr("friends.block"))
                    .icon("icons/solar-forbidden-bold-duotone.svg")
                    .destructive(),
            );
        }
        rows.push(
            MenuEntry::item("report", crate::i18n::tr("report.reportUser"))
                .icon("icons/solar-flag-bold-duotone.svg")
                .destructive(),
        );
        if friend.is_friend {
            rows.push(
                MenuEntry::item("remove", crate::i18n::tr("friends.removeFriend"))
                    .icon("icons/solar-user-minus-bold-duotone.svg")
                    .destructive(),
            );
        }
        // React `FriendActionButtons`: "Copy user ID" at the end, developer mode only
        if self.message_developer_mode() {
            rows.push(MenuEntry::separator());
            rows.push(
                MenuEntry::item("copy-user-id", crate::i18n::tr("friends.copyUserId"))
                    .icon("icons/solar-copy-bold-duotone.svg"),
            );
        }
        rows
    }

    /// Opens the DM panel's 3-dot menu at the window position `at`.
    fn open_dm_more_menu(&mut self, id: i64, friend: &FriendState, at: gpui::Point<gpui::Pixels>, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let entries = self.dm_more_menu(friend);
        if entries.is_empty() {
            return;
        }
        self.show_menu(Owner::DmProfile(id), entries, Vec::<Quick>::new(), at, window, cx);
    }

    /// Routes a pick from the DM panel's 3-dot menu to the shared friend-action machinery.
    pub(crate) fn dm_profile_picked(&mut self, id: i64, action: &str, cx: &mut Context<Self>) {
        match action {
            // Block and remove go through the shared confirm dialog, which works for non-friends.
            "block" => self.dm_confirm(Confirm::Block, id, cx),
            "remove" => self.dm_confirm(Confirm::Remove, id, cx),
            "unblock" => self.dm_confirm(Confirm::Unblock, id, cx),
            // Reporting opens the generic report dialog for this user (web `ReportUserDialog`).
            "report" => self.open_report_user(id, cx),
            "copy-user-id" if self.message_developer_mode() => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(id.to_string()));
                self.toast(crate::auth::ToastKind::Success, &crate::i18n::tr("dm.userIdCopied"), "", cx);
            }
            _ => {}
        }
    }

    /// Fires the friend-add / accept / reject / cancel action for the DM participant, resolving the
    /// request id from the stores where one is needed.
    fn dm_friend_action(&mut self, person: &DMParticipant, kind: &str, cx: &mut Context<Self>) {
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
            "remove" => self.dm_confirm(Confirm::Remove, person.user_id, cx),
            "block" => self.dm_confirm(Confirm::Block, person.user_id, cx),
            "unblock" => self.dm_confirm(Confirm::Unblock, person.user_id, cx),
            _ => {}
        }
    }

    /// Id-only friend actions (block/unblock), used by the bot banner button.
    fn dm_friend_action_by_id(&mut self, id: i64, kind: &str, cx: &mut Context<Self>) {
        match kind {
            "block" => self.dm_confirm(Confirm::Block, id, cx),
            "unblock" => self.dm_confirm(Confirm::Unblock, id, cx),
            _ => {}
        }
    }

    /// Saves the friend note for the DM participant (`validateNoteForSave`: 1-190 chars once
    /// trimmed; an empty trimmed note deletes it instead, like the web).
    fn dm_save_note(&mut self, user_id: i64, cx: &mut Context<Self>) {
        let text = self.dm.as_ref().map(|s| s.profile.note_text.trim().to_owned()).unwrap_or_default();
        if text.is_empty() { self.dm_delete_note(user_id, cx); return; }
        if text.chars().count() > 190 || self.dm.as_ref().is_some_and(|s| s.profile.note_busy) { return; }
        if let Some(state) = self.dm.as_mut() { state.profile.note_busy = true; }
        let submitted = text.clone();
        self.run_in_background(move |api| crate::rest::friends::save_friend_note(&api, user_id, &text), move |this, result, cx| {
            if let Some(state) = this.dm.as_mut().filter(|s| s.profile.user_id == user_id) {
                state.profile.note_busy = false;
                if result.is_ok() {
                    state.profile.note_saved = true;
                    if state.profile.note_text.trim() == submitted { state.profile.note_dirty = false; }
                }
            }
            if result.is_ok() { this.stores.profiles.save_note(user_id, Some(submitted)); }
            this.sync_profile_views(user_id, cx);
            cx.notify();
        }, cx);
        cx.notify();
    }

    fn dm_delete_note(&mut self, user_id: i64, cx: &mut Context<Self>) {
        if self.dm.as_ref().is_some_and(|s| s.profile.note_busy) { return; }
        let previous = self.dm.as_ref().map(|s| s.profile.note_text.clone()).unwrap_or_default();
        if let Some(state) = self.dm.as_mut() { state.profile.note_busy = true; }
        self.run_in_background(move |api| crate::rest::friends::delete_friend_note(&api, user_id), move |this, result, cx| {
            if let Some(state) = this.dm.as_mut().filter(|s| s.profile.user_id == user_id) {
                state.profile.note_busy = false;
                if result.is_ok() {
                    state.profile.note_saved = false;
                    if state.profile.note_text == previous {
                        state.profile.note_dirty = false;
                        state.profile.note_text.clear();
                        if let Some(input) = state.profile.note.clone() { input.update(cx, |input, cx| input.clear(cx)); }
                    }
                }
            }
            if result.is_ok() { this.stores.profiles.save_note(user_id, None); }
            this.sync_profile_views(user_id, cx);
            cx.notify();
        }, cx);
        cx.notify();
    }

    pub(crate) fn dm_side_panel_width(&self) -> f32 {
        if self.dm.as_ref().is_some_and(|dm| dm.group_members.is_some()) {
            crate::server::CHANNEL_SIDE_PANEL_WIDTH
        } else {
            panel::PANEL_W
        }
    }

    /// Like React's ChannelSidePanel, profile and search share one animated width.
    pub(crate) fn dm_side_panel(&mut self, has_participant: bool, cx: &mut Context<Self>) -> AnyElement {
        let searching = self.search_visible();
        let group = self.dm.as_ref().is_some_and(|dm| dm.group_members.is_some());
        let width = self.dm_side_panel_width();
        let phase = panel::target(searching || ((has_participant || group) && self.dm_profile_open), width);
        if let panel::Phase::Static(0.0) = phase {
            return div().w(px(0.0)).h_full().flex_none().into_any_element();
        }
        let inner = if searching {
            self.search_panel(cx)
        } else if group {
            self.group_members_panel(cx)
        } else if has_participant {
            self.dm_profile_card(cx)
        } else {
            div().into_any_element()
        };
        // The child goes on the wrapper BEFORE `with_animation` (which consumes the element and no
        // longer accepts children); only the wrapper's width changes per frame.
        let wrapper = div().h_full().flex_none().overflow_hidden()
            .child(div().w(px(width)).h_full().child(inner));
        return match phase {
            panel::Phase::Static(w) => wrapper.w(px(w)).into_any_element(),
            panel::Phase::Animate { from, to } => wrapper
                .with_animation(
                    ElementId::Name("dm-side-panel-width".into()),
                    Animation::new(panel::DURATION).with_easing(ease_in_out),
                    move |el, delta| el.w(px(from + (to - from) * delta)),
                )
                .into_any_element(),
        };
    }

    /// The fixed-width (320px) profile card content. Always rendered at full width; the width
    /// animation lives in `dm_side_panel`'s clipping wrapper, so this never re-lays-out.
    fn dm_profile_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some((person, is_self, owner)) = self.dm.as_ref().and_then(|state| {
            let index = state.index;
            let data = self.data()?;
            let dm = data.dms.get(index)?;
            let person = dm.participant.clone()?;
            let is_self = data.me.id == person.user_id;
            let owner = dm.owner_id == Some(person.user_id);
            Some((person, is_self, owner))
        }) else {
            return div().w(px(308.0)).h_full().flex_none().into_any_element();
        };
        let person = self.participant_from_any(person.user_id).unwrap_or(person);
        let palette = Palette::new(person.profile_theme.as_deref());

        let friend = self.dm_friend_state(&person);
        let effects = crate::profile_effects::visible(if friend.is_blocked || person.is_bot == Some(true) { 0 } else { person.user_id });

        // Banner + avatar + custom status.
        let sections = self.profile_sections(&person, &palette.at(0.6), crate::profile_suggestions::ProfileSurface::Dm, cx);
        let banner = self.profile_banner(&person, &palette, is_self, &friend, sections.last_seen, cx);
        // Name block (name, handle, bot card, friend-action buttons + 3-dot menu).
        let name_block = self.profile_name_block(&person, &palette.at(0.28), owner, is_self, &friend, cx);
        // Badges, mutual friends, bio, note.
        let badges = self.profile_badges(is_self, &palette.at(0.4), cx);
        let info = self.profile_info(&person, is_self, &friend, &palette.at(0.6), sections, cx);

        // The scrollable card column, with a thin overlay scrollbar.
        let profile_scroll = self.dm_profile_scroll.clone();
        let column = div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("dm-profile-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&profile_scroll)
                    .flex()
                    .flex_col()
                    .child(banner)
                    .child(name_block)
                    .children(self.bot_profile_panel(&person, None, "dm", &palette.at(0.4), cx))
                    .children(badges)
                    .child(info),
            )
            .child(crate::ui::scrollbar::div_scrollbar("dm-profile-scrollbar", &profile_scroll));

        // p-px gradient ring when themed, else a border-subtle outline (dm_profile.slint).
        let card = div()
            .size_full()
            .rounded(px(8.0))
            .overflow_hidden()
            .flex()
            .flex_col()
            .when(palette.themed, |d| {
                d.p(px(1.0)).bg(gpui::linear_gradient(
                    180.0,
                    gpui::linear_color_stop(palette.top, 0.0),
                    gpui::linear_color_stop(palette.bottom, 1.0),
                ))
            })
            .when(!palette.themed, |d| d.border_1().border_color(Theme::border_subtle()))
            .child(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .rounded(px(7.0))
                    .overflow_hidden()
                    .bg(palette.raised)
                    .when(palette.themed, |d| {
                        d.bg(gpui::linear_gradient(
                            180.0,
                            gpui::linear_color_stop(palette.top, 0.0),
                            gpui::linear_color_stop(palette.bottom, 1.0),
                        ))
                    })
                    .child(column)
                    .relative()
                    .children(crate::profile_effects::opening(
                        effects, person.user_id, "dm-profile", 0,
                        gpui::Corners::all(px(7.)),
                    )),
            );

        div()
            .w(px(308.0))
            .h_full()
            .flex_none()
            .py(px(12.0))
            .pr(px(12.0))
            .child(card)
            .into_any_element()
    }

    /// Banner (h-28), the overlapping avatar with its presence badge, the bot block/unblock button
    /// at the top-right (bot only), and the custom-status bubble.
    fn profile_banner(
        &mut self,
        person: &DMParticipant,
        palette: &Palette,
        is_self: bool,
        friend: &FriendState,
        last_seen: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = if person.display_name.is_empty() { &person.username } else { &person.display_name };
        // Live presence overrides the DM snapshot, like React's `usePresence`.
        let status = self
            .stores
            .presence
            .get(&person.user_id.to_string())
            .and_then(|row| row["status"].as_str().map(str::to_owned))
            .or_else(|| person.presence.as_ref().map(|p| p.status.clone()));
        let presence = match status.as_deref() {
            Some("online") => 1,
            Some("idle") => 2,
            Some("dnd") => 3,
            _ => 0,
        };
        let mobile = person.presence.as_ref().is_some_and(|p| p.mobile_online == Some(true));

        // Banner image, else the lime→overlay→base gradient fallback.
        let banner_image = person
            .banner_url
            .as_deref()
            .filter(|url| !url.is_empty())
            .and_then(|url| self.images.get_cover_playing(url, 300, 112, true, cx));
        // `w_full` is required: every banner child (image, overlays, avatar, bot button) is
        // absolutely positioned, so without an explicit width the banner collapses to zero and only
        // spreads when a wide sibling (an expanded bio) stretches the column — the task's
        // "banner stays narrow until Show more" bug. A full width makes it span the card always.
        // The top radii sit on the banner AND every full-bleed child (like the self-menu banner):
        // `overflow_hidden` alone does not clip absolutely positioned children at the corners.
        let mut banner = div()
            .relative()
            .w_full()
            .h(px(112.0))
            .flex_none()
            .overflow_hidden()
            .rounded_tl(px(7.0))
            .rounded_tr(px(7.0));
        banner = match banner_image {
            Some(picture) => banner.child(crate::media::picture(picture,format!("dm-profile-banner-{}",person.user_id)).absolute().inset_0().size_full().object_fit(ObjectFit::Fill).rounded_tl(px(7.0)).rounded_tr(px(7.0))),
            None => banner.bg(gpui::linear_gradient(
                135.0,
                gpui::linear_color_stop(alpha(tw::lime_400(), 0.15), 0.0),
                gpui::linear_color_stop(Theme::surface_base(), 1.0),
            )),
        };
        // A faint top shadow, like React's black/10 overlay.
        banner = banner.child(div().absolute().inset_0().rounded_tl(px(7.0)).rounded_tr(px(7.0)).bg(gpui::linear_gradient(
            180.0,
            gpui::linear_color_stop(alpha(tw::black(), 0.1), 0.0),
            gpui::linear_color_stop(alpha(tw::black(), 0.0), 1.0),
        )));

        // Bot banner block/unblock button (top-right), like `dm_profile.slint`'s `ban-touch`.
        if person.is_bot == Some(true) && !is_self {
            let id = person.user_id;
            let blocked = friend.is_blocked;
            banner = banner.child(
                div()
                    .id("dm-profile-ban")
                    .absolute()
                    .right(px(12.0))
                    .top(px(12.0))
                    .size(px(32.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(alpha(tw::white(), 0.15))
                    .bg(alpha(tw::black(), 0.4))
                    .cursor_pointer()
                    .hover(|s| s.bg(alpha(tw::black(), 0.6)))
                    .child(icon("icons/solar-forbidden-bold-duotone.svg", 16.0, alpha(tw::white(), 0.8)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let kind = if blocked { "unblock" } else { "block" };
                        this.dm_friend_action_by_id(id, kind, cx);
                    })),
            );
        }

        // Avatar (size-16) overlapping the banner by -mt-8, with a 3px raised ring. Clicking it
        // opens the large profile modal (React/Slint: the DM profile avatar is a profile-modal
        // trigger).
        let effects = crate::profile_effects::visible(if friend.is_blocked || person.is_bot == Some(true) { 0 } else { person.user_id });
        let decorated = effects.0[1].is_some();
        let face_size = if decorated { 64. } else { 58. };
        let face = self.avatar_animated(person.avatar_url.as_deref(), name, face_size, 16.0, cx);
        let avatar = div()
            .relative()
            .px(px(20.0))
            .child(
                div()
                    .id("dm-profile-avatar")
                    .relative()
                    .mt(px(-32.0))
                    .size(px(64.0))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| this.open_profile_modal(cx)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(palette.raised)
                    .child(
                        div()
                            .size(px(face_size))
                            .rounded_full()
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(palette.raised)
                            .child(face)
                            // Hover dark overlay (`group-hover/avatar:bg-black/30`): a transparent
                            // disc that darkens on hover so the avatar reads as clickable (it opens
                            // the profile modal). Matches React/Slint, which show no icon.
                            .child(
                                div()
                                    .id("dm-profile-avatar-overlay")
                                    .absolute()
                                    .inset_0()
                                    .rounded_full()
                                    .bg(alpha(tw::black(), 0.0))
                                    .hover(|s| s.bg(alpha(tw::black(), 0.3))),
                            ),
                    )
                    .children(crate::profile_effects::frame(effects, 64.0, true))
                    .child(
                        div()
                            .absolute()
                            .left(px(44.0))
                            .top(px(46.0))
                            .size(px(22.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            // The ring-disc only exists behind a visible dot; offline leaves no notch.
                            .when(matches!(presence, 1..=3), |d| d.rounded_full().bg(palette.raised))
                            .child(presence_badge(presence, mobile, 16.0, 1.0, palette.raised)),
                    ),
            );

        let offline = !is_self && matches!(status.as_deref(), None | Some("offline" | "invisible"));
        let bubble = self.profile_header_status(person, offline, last_seen, palette, cx).map(|status| {
            div().flex_1().min_w_0().max_w(px(188.0)).ml(px(if decorated { 0. } else { -8. })).mr(px(16.0)).mt(px(-12.0)).child(status)
        });

        div()
            .relative()
            .flex_none()
            .child(banner)
            .child(div().flex().items_start().when(decorated, |row| row.pb(px(4.))).child(avatar.flex_none()).children(bubble))
            .into_any_element()
    }

    /// Name + `@username` (+ owner crown), the bot card, the friend-action buttons and, when it is a
    /// received request, the incoming-request banner (`dm_profile.slint`).
    fn profile_name_block(
        &mut self,
        person: &DMParticipant,
        palette: &Palette,
        owner: bool,
        is_self: bool,
        friend: &FriendState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = if person.display_name.is_empty() { person.username.clone() } else { person.display_name.clone() };
        let handle = format!("@{}", person.username);

        let name_row = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(18.0))
                    .line_height(px(24.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(palette.ink)
                    .child(crate::name_style::name(person.user_id, name)),
            )
            .when(person.is_bot == Some(true) && !friend.is_blocked && self.stores.profiles.verified_bot(person.user_id), |row| {
                row.child(crate::ui::user_badges::verified_bot_mark("dm-profile", 14.0))
            })
            .when(owner, |row| {
                row.child(icon("icons/lucide-crown.svg", 16.0, tw::amber_400()))
            });

        let handle_row = div()
            .mt(px(2.0))
            .truncate()
            .text_size(px(12.0))
            // Pin the 12px line box so @username sits tight under the name (GPUI phi() otherwise spreads it).
            .line_height(px(16.0))
            .text_color(palette.tertiary())
            .child(SharedString::from(handle));

        let mut block = div()
            .px(px(20.0))
            .pt(px(12.0))
            .pb(px(16.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("dm-profile-name")
                            .cursor_pointer()
                            .hover(|s| s.underline())
                            .child(name_row)
                            .on_click(cx.listener(|this, _, _, cx| this.open_profile_modal(cx))),
                    )
                    .child(handle_row)
                    .children(crate::profile_theme::pronouns(person.pronouns.as_deref(), palette.ink)),
            );

        // Bot card: an "App" badge, the bot description, and the copyable application id.
        if person.is_bot == Some(true) {
            block = block.child(self.profile_bot_card(person, palette));
        }

        // FriendActionButtons: the joined state button + the 3-dot menu. Hidden for yourself and
        // for bots, exactly like `dm_profile.slint`.
        if !is_self && person.is_bot != Some(true) {
            block = block.child(self.profile_action_buttons(person, palette, friend, cx));
        }

        // IncomingFriendRequestBanner (mt-3): shown when this is an incoming request.
        if friend.is_received_pending && !is_self && person.is_bot != Some(true) {
            block = block.child(self.profile_incoming_banner(person, palette));
        }

        block.into_any_element()
    }

    /// The incoming-friend-request banner (`IncomingFriendRequestBanner`): an icon tile, a
    /// title with the username and a subtitle, and the up-arrow pointing at the accept button.
    fn profile_incoming_banner(&self, person: &DMParticipant, palette: &Palette) -> AnyElement {
        let accent = if palette.themed { palette.soft } else { Theme::accent_primary() };
        let accent_text = palette.accent_text();
        div()
            .mt(px(3.0))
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
                            .child(SharedString::from(crate::i18n::format(
                                "dm.incomingFriendRequest",
                                &[("username", &person.username)],
                            ))),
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

    fn profile_bot_card(&mut self, person: &DMParticipant, palette: &Palette) -> AnyElement {
        let app_badge = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(6.0))
            .h(px(20.0))
            .rounded(px(6.0))
            .bg(alpha(tw::emerald_500(), 0.15))
            .child(icon("icons/dm-app-badge.svg", 14.0, tw::emerald_400()))
            .child(
                div()
                    .text_size(px(10.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(tw::emerald_400())
                    .child(SharedString::from(crate::i18n::tr("userDetailsPopover.app"))),
            );

        let mut card = div()
            .w_full()
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(palette.line_soft)
            .bg(alpha(palette.overlay, 0.6))
            .child(div().flex().items_center().child(app_badge))
            .child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(palette.soft_body())
                    .child(SharedString::from(crate::i18n::tr("dm.botDescription"))),
            );

        if let Some(app_id) = person.application_id.as_deref().filter(|id| !id.is_empty()) {
            let app_id = app_id.to_owned();
            let copy = app_id.clone();
            card = card.child(
                div()
                    .id("dm-profile-app-id")
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .py(px(8.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(palette.line_soft)
                    .bg(alpha(palette.inset, 0.5))
                    .cursor_pointer()
                    .hover(|s| s.bg(alpha(palette.inset, 0.7)))
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    // Pin line boxes so the label+id sit tight (GPUI phi() otherwise spreads them).
                                    .line_height(px(14.0))
                                    .text_color(Theme::text_muted())
                                    .child(SharedString::from(crate::i18n::tr("dm.botApplicationId"))),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(palette.soft_body())
                                    .child(SharedString::from(app_id)),
                            ),
                    )
                    .child(icon("icons/solar-copy-bold-duotone.svg", 16.0, Theme::text_muted()))
                    .on_click(move |_, _, cx: &mut gpui::App| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy.clone()));
                    }),
            );
        }
        card.into_any_element()
    }

    /// The `FriendActionButtons` state machine (`FriendActionButtons.tsx` /
    /// `profile_modal.slint`): the joined friend-state button on the left and the 3-dot "more"
    /// button on the right that opens the DM panel menu. The left side is:
    /// - friend → "Your friend" (click asks to remove);
    /// - received request → Accept + reject (a joined pair);
    /// - sent request → "Cancel request";
    /// - otherwise → an add-friend icon button.
    fn profile_action_buttons(
        &mut self,
        person: &DMParticipant,
        palette: &Palette,
        friend: &FriendState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = person.user_id;
        let person = person.clone();

        // A joined button: a fill that goes to `hover`, optional label + icon, selectable radii.
        let button = |id_str: &'static str,
                      label: Option<&'static str>,
                      svg: &'static str,
                      icon_size: f32,
                      fill: Rgba,
                      ink: Rgba,
                      border: Option<Rgba>,
                      left_r: f32,
                      right_r: f32,
                      stretch: bool| {
            let mut b = div()
                .id(id_str)
                .h(px(32.0))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .rounded_l(px(left_r))
                .rounded_r(px(right_r))
                .bg(fill)
                .cursor_pointer()
                .when(stretch, |d| d.flex_1())
                .when(!stretch && label.is_none(), |d| d.w(px(32.0)).flex_none())
                .when(!stretch && label.is_some(), |d| d.px(px(8.0)))
                .when_some(border, |d, color| d.border_1().border_color(color));
            b = b.child(icon(svg, icon_size, ink));
            if let Some(label) = label {
                b = b.child(
                    div()
                        .text_size(px(11.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(ink)
                        .child(SharedString::from(crate::i18n::tr(label))),
                );
            }
            b.hover(move |s| s.bg(palette.hover_from(fill)))
        };

        let mut row = div().w_full().flex().items_center().gap(px(0.0));

        if friend.is_friend {
            let p = person.clone();
            row = row.child(
                button("dm-fa-friend", Some("friends.yourFriend"), "icons/lucide-check.svg", 14.0, palette.accent(), palette.on_accent(), None, 6.0, 0.0, true)
                    .on_click(cx.listener(move |this, _, _, cx| this.dm_friend_action(&p, "remove", cx))),
            );
        } else if friend.is_received_pending {
            let accept = person.clone();
            let reject = person.clone();
            // Accept + reject joined pair, then a 6px gap before the more button (matches Slint).
            row = row
                .child(
                    button("dm-fa-accept", Some("friends.acceptRequest"), "icons/lucide-check.svg", 14.0, palette.accent(), palette.on_accent(), None, 6.0, 6.0, true)
                        .on_click(cx.listener(move |this, _, _, cx| this.dm_friend_action(&accept, "accept", cx))),
                )
                .child(div().w(px(6.0)).flex_none())
                .child(
                    button("dm-fa-reject", None, "icons/lucide-x.svg", 16.0, alpha(palette.inset, 0.6), palette.soft_body(), None, 6.0, 0.0, false)
                        .on_click(cx.listener(move |this, _, _, cx| this.dm_friend_action(&reject, "reject", cx))),
                );
        } else if friend.is_sent_pending {
            let p = person.clone();
            row = row.child(
                button("dm-fa-cancel", Some("friends.cancelRequest"), "icons/lucide-check.svg", 14.0, palette.overlay, palette.ink, Some(palette.line), 6.0, 0.0, true)
                    .on_click(cx.listener(move |this, _, _, cx| this.dm_friend_action(&p, "cancel", cx))),
            );
        } else {
            let p = person.clone();
            row = row.child(
                button("dm-fa-add", None, "icons/lucide-user-plus.svg", 16.0, palette.overlay, palette.ink, Some(palette.line), 6.0, 0.0, true)
                    .on_click(cx.listener(move |this, _, _, cx| this.dm_friend_action(&p, "add", cx))),
            );
        }

        // The 3-dot "more" button (replaces the old copy-id button): opens the DM panel menu.
        let friend = friend.clone();
        row = row.child(
            crate::ui::anchor::anchored(
                "dm-fa-more",
                button("dm-fa-more", None, "icons/solar-menu-dots-bold.svg", 16.0, palette.overlay, palette.ink, Some(palette.line), 0.0, 6.0, false)
                    .border_l_0(),
            )
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                // FriendActionButtons DropdownMenu: below the trigger, align="end" (right edge
                // aligned), sideOffset 5 (cursor unused). Falls back to the cursor only until the
                // trigger has been painted once.
                let at = match crate::ui::anchor::bounds("dm-fa-more") {
                    Some(b) => point(b.right() - px(crate::ui::Menu::WIDTH), b.bottom() + px(5.0)),
                    None => {
                        let p = event.position();
                        point((p.x - px(crate::ui::Menu::WIDTH)).max(px(8.0)), p.y + px(8.0))
                    }
                };
                this.open_dm_more_menu(id, &friend, at, window, cx);
            })),
        );

        row.into_any_element()
    }

    /// Shared badge row; the DM panel keeps its own fetch and surrounding spacing.
    fn profile_badges(&mut self, is_self: bool, palette: &Palette, _cx: &mut Context<Self>) -> Option<AnyElement> {
        if is_self { return None }
        let profile = &self.dm.as_ref()?.profile;
        if !profile.badges_loading && profile.badges.is_empty() { return None }
        Some(div().px(px(20.0)).pb(px(16.0)).child(
            crate::ui::UserBadges::new("dm-profile", profile.user_id, profile.badges.clone(), profile.badges_loading)
                .skeleton_color(alpha(palette.inset, 0.5))
        ).into_any_element())
    }

    /// Let a short profile fill the scrollport so the final date sits at its bottom.
    /// Longer profiles keep the date in the flow after the private note.
    fn profile_info(
        &mut self,
        person: &DMParticipant,
        is_self: bool,
        friend: &FriendState,
        palette: &Palette,
        sections: crate::profile_suggestions::ProfileSections,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut info = div()
            .flex_grow()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(16.0));

        // Mutual friends (only for a non-self friend; shown when the list is non-empty).
        if let Some(mutual) = self.profile_mutual(is_self, palette, cx) {
            info = info.child(mutual);
        }

        // ActivityCard (px-5, the game being played).
        if let Some(activity) = self.activity_of(person.user_id).filter(|_| self.profile_card_allowed(person)) {
            let card = self.activity_card("dm-profile", &activity, cx);
            info = info.child(card);
        }
        info = info.children(sections.showcase);

        // Bio with expand/collapse.
        if let Some(bio) = person.bio.as_deref().filter(|bio| !bio.trim().is_empty()) {
            info = info.child(self.profile_bio(bio, palette, cx));
        }

        if !sections.sites.is_empty() {
            let links = self.public_site_rows(sections.sites, &[], Some(palette), cx);
            info = info.child(
                div().border_t_1().border_color(palette.line_soft).pt(px(12.0))
                    .child(div().mb(px(6.0)).text_size(px(12.0)).text_color(palette.muted())
                        .child(SharedString::from(crate::i18n::tr("profileModal.connections"))))
                    .children(links),
            );
        }

        // Note editor (friends only, `can-note = is-friend && !is-self`).
        if friend.is_friend && !is_self {
            info = info.child(self.profile_note(person.user_id, palette, cx));
        }

        div()
            .flex_grow()
            .flex_shrink_0()
            .px(px(20.0))
            .pb(px(20.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(info)
            .children(sections.created.map(|date| {
                let colors = palette.at(0.95);
                div()
                    .id("dm-profile-created-date")
                    .debug_selector(|| "dm-profile-created-date".into())
                    .flex_none()
                    .min_w_0()
                    .border_t_1()
                    .border_color(colors.line_soft)
                    .pt(px(12.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .text_color(colors.secondary())
                            .child(crate::i18n::tr("profileModal.accountCreation")),
                    )
                    .child(
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .text_size(px(13.0))
                            .line_height(px(18.0))
                            .font(crate::theme::inter(gpui::FontWeight::MEDIUM))
                            .text_color(colors.ink)
                            .child(date),
                    )
            }))
            .into_any_element()
    }

    fn profile_mutual(&mut self, is_self: bool, palette: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        if is_self {
            return None;
        }
        let (loading, count, mutual) = self
            .dm
            .as_ref()
            .map(|state| (state.profile.mutual_loading, state.profile.mutual_count, state.profile.mutual.clone()))
            .unwrap_or((false, 0, Vec::new()));
        if loading {
            let stack = div().flex().items_center().gap(px(2.0)).children((0..3).map(|i| {
                div()
                    .size(px(24.0))
                    .rounded_full()
                    .when(i > 0, |d| d.ml(px(-8.0)))
                    .border_2()
                    .border_color(palette.raised)
                    .bg(alpha(palette.inset, 0.35))
            }));
            return Some(div().flex().items_center().gap(px(8.0)).child(stack).into_any_element());
        }
        if count <= 0 && mutual.is_empty() {
            return None;
        }
        let mut stack = div().flex().items_center();
        for (i, friend) in mutual.iter().take(3).enumerate() {
            let meta = friend.friend_metadata.as_ref();
            let name = meta
                .map(|m| if m.display_name.is_empty() { m.username.clone() } else { m.display_name.clone() })
                .unwrap_or_default();
            let avatar = friend
                .avatar_url
                .clone()
                .or_else(|| meta.and_then(|m| m.avatar_url.clone()));
            let face = self.avatar(avatar.as_deref(), &name, 20.0, 10.0, cx);
            let mut cell = div()
                .id(SharedString::from(format!("dm-mutual-{}", friend.friend_id)))
                .size(px(24.0))
                .flex()
                .items_center()
                .justify_center()
                .when(i > 0, |d| d.ml(px(-8.0)))
                .rounded_full()
                .border_2()
                .border_color(palette.raised)
                .bg(palette.inset)
                .overflow_hidden();
            // The web wraps each mutual avatar in a `SimpleTooltip` showing `@username`.
            let label = friend.tooltip_label();
            if !label.is_empty() {
                cell = cell.simple_tooltip_at(
                    SharedString::from(format!("dm-mutual-tip-{}", friend.friend_id)),
                    [label],
                    crate::ui::Side::Bottom,
                );
            }
            stack = stack.child(cell.child(face));
        }
        let label = crate::i18n::format(
            "dm.mutualFriends",
            &[("count", &count.max(mutual.len() as i64).to_string())],
        );
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(stack)
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(palette.tertiary())
                        .child(SharedString::from(label)),
                )
                .into_any_element(),
        )
    }

    /// Bio (`DMBioSection`): a border-top title and the bio text, collapsed to a whole number of
    /// lines with a "show more / show less" toggle when it overflows. The text is rendered with the
    /// full message renderer (`chat::text::render` — the web's `BioRenderer`): markdown (bold,
    /// italic, code, headings, lists, quotes, spoilers), clickable links/URLs (open on click; the
    /// off-site link-warning dialog is a separate task), emoji, mentions and timestamps.
    ///
    /// Collapsed height is `LINE_HEIGHT * N` so a partial line never peeks through. The
    /// overflow toggle is detected from the line/character count
    /// (shortcut: no pixel measurement; revisit if the toggle ever mis-fires for a borderline bio).
    fn profile_bio(&mut self, bio: &str, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        // the backend sends the bio HTML-escaped (`&#x2F;` for `/`); the web's BioRenderer decodes it first
        let bio = crate::server_settings::decode_entities(bio);
        let bio = bio.as_str();
        const LINE_HEIGHT: f32 = 18.0;
        const COLLAPSED_LINES: f32 = 3.0;
        let expanded = self.dm.as_ref().is_some_and(|s| s.profile.bio_expanded);
        // ~44 chars per 308px line at 13px; three lines is the collapse threshold.
        let lines = bio.lines().count() + bio.chars().count() / 44;
        let long = lines > 3 || bio.chars().count() > 132;
        // Whole-line multiples only: collapsed shows exactly COLLAPSED_LINES rows, expanded caps at
        // a line multiple too (176 ≈ 9.78 lines → 9 lines) to avoid cutting a line in half.
        let shown_max = if expanded { LINE_HEIGHT * 9.0 } else { LINE_HEIGHT * COLLAPSED_LINES };
        // The bio body: the markdown/link/emoji flow wrapped in a flex-wrap row, clipped to the
        // line-multiple height.
        let body = crate::chat::text::pre_line(self, cx, "dm-profile-bio", bio, crate::chat::text::Style { size: 13.0, color: palette.soft_body(), link_color: Some(palette.link), link_hover: Some(palette.link_hover), ..crate::chat::text::Style::bio() }, LINE_HEIGHT);
        let bio_box = div()
            .relative()
            .max_h(px(shown_max))
            .overflow_hidden()
            .child(body);

        let mut section = div()
            .pt(px(16.0))
            .border_t_1()
            .border_color(palette.line_soft)
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .mb(px(4.0))
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(palette.tertiary())
                    .child(SharedString::from(crate::i18n::tr("dm.aboutMe"))),
            )
            .child(bio_box);

        if long {
            section = section.child(
                div()
                    .id("dm-profile-bio-toggle")
                    .mt(px(4.0))
                    .text_size(px(11.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(palette.ink)
                    .cursor_pointer()
                    // No press feedback: this is a plain text toggle, it must not scale down.
                    .press_scale(false)
                    .child(SharedString::from(crate::i18n::tr(if expanded {
                        "userDetailsPopover.showLess"
                    } else {
                        "userDetailsPopover.showMore"
                    })))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(state) = this.dm.as_mut() {
                            state.profile.bio_expanded = !state.profile.bio_expanded;
                        }
                        cx.notify();
                    })),
            );
        }
        section.into_any_element()
    }

    /// Note editor (friends only): the title + "only you can see", the text field, and the
    /// character counter with the Save / Delete actions, wired to `saveFriendNote` /
    /// `deleteFriendNote` (`DMUserProfile`'s note section).
    fn profile_note(&mut self, user_id: i64, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let (editor, text, saved, busy) = self
            .dm
            .as_ref()
            .map(|s| (s.profile.note.clone(), s.profile.note_text.clone(), s.profile.note_saved, s.profile.note_busy))
            .unwrap_or((None, String::new(), false, false));
        let count = text.chars().count();
        let valid = (1..=190).contains(&count);
        let accent = palette.accent_text();

        let mut save_row = div().flex().items_center().justify_between().child(
            div()
                .text_size(px(11.0))
                .font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL)))
                .text_color(if count > 0 && count < 5 {
                    tw::red_400()
                } else if palette.themed {
                    palette.soft
                } else {
                    Theme::text_muted()
                })
                .child(SharedString::from(format!("{count}/190"))),
        );

        let mut actions = div().flex().items_center().gap(px(8.0));
        if saved {
            actions = actions.child(
                div()
                    .id("dm-profile-note-delete")
                    .text_size(px(13.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(tw::red_400())
                    .opacity(if busy { 0.5 } else { 1.0 })
                    .when(!busy, |d| d.cursor_pointer())
                    .child(SharedString::from(crate::i18n::tr(if busy { "dm.noteDeleting" } else { "dm.noteDelete" })))
                    .on_click(cx.listener(move |this, _, _, cx| this.dm_delete_note(user_id, cx))),
            );
        }
        actions = actions.child(
            div()
                .id("dm-profile-note-save")
                .text_size(px(13.0))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(accent)
                .opacity(if valid && !busy { 1.0 } else { 0.3 })
                .when(valid && !busy, |d| d.cursor_pointer())
                .child(SharedString::from(crate::i18n::tr(if busy { "dm.noteSaving" } else { "dm.noteSave" })))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let ok = this.dm.as_ref().is_some_and(|s| {
                        let n = s.profile.note_text.chars().count();
                        (1..=190).contains(&n) && !s.profile.note_busy
                    });
                    if ok {
                        this.dm_save_note(user_id, cx);
                    }
                })),
        );
        save_row = save_row.child(actions);

        div()
            .pt(px(16.0))
            .border_t_1()
            .border_color(palette.line_soft)
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(palette.tertiary())
                            .child(SharedString::from(crate::i18n::tr("dm.note"))),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(palette.muted())
                            .child(SharedString::from(crate::i18n::tr("dm.noteOnlyYou"))),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(px(80.0))
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(palette.line_soft)
                    .bg(palette.inset)
                    .text_size(px(13.0))
                    .text_color(palette.soft_body())
                    .when_some(editor, |d, input| d.child(input)),
            )
            .child(save_row)
            .into_any_element()
    }
}


