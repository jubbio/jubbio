//! The user settings panel (React `components/app/user/UserSettingsPanel.tsx` +
//! `components/app/server/SettingPanelLayout.tsx`): a full-screen modal over a dark backdrop with a
//! left tab navigation (grouped) and a scrollable content region on the right, plus a sticky
//! save/revert bar when the active page is dirty.
//!
//! React is the single source of truth; the Slint client is the secondary visual reference. The
//! panel is rendered as an overlay layer on top of the home shell (like `profile_modal`), opened by
//! the settings gear / user menu and closed with the X button or by clicking the backdrop.
//!
//! Scope of this port: Profile, Server profiles, Referrals, Privacy, Blocked users, Voice,
//! Notifications, Appearance, Language & time, Connections, Game activity, Overlay, Developer,
//! Device management, Name style, Badge visibility, plus the 2FA / delete-account / backup-codes
//! modals. Out of scope (separate workers): Subscription / Nexus, Admin / Moderation.
mod layout;
#[allow(dead_code)] // its section on the appearance page is commented out for now
mod app_icon;
mod hooks;
mod fuel;

pub(crate) fn settings_indicator() -> impl IntoElement {
    div()
        .absolute()
        .right(px(-1.0))
        .top(px(-1.0))
        .size(px(11.0))
        .rounded_full()
        .border_2()
        .border_color(Theme::surface_base())
        .bg(gpui::rgb(0xef4444))
}

pub(crate) use crate::scroll_cull::{cull, page};

#[path = "user_settings_devices.rs"]
pub(crate) mod devices_page;
#[path = "user_settings_deleted.rs"]
mod deleted_page;
#[path = "user_settings_whats_new.rs"]
mod whats_new_page;
#[path = "user_settings_choices.rs"]
mod choices_page;
#[path = "user_settings_appearance.rs"]
mod appearance_page;
#[path = "user_settings_blocked.rs"]
mod blocked_page;
#[path = "user_settings_connections.rs"]
mod connections_page;
pub(crate) use connections_page::surface as connection_surface;
#[path = "user_settings_privacy.rs"]
mod privacy_page;
#[path = "user_settings_referral.rs"]
mod referral_page;
#[path = "user_settings_server_profile.rs"]
mod server_profile_page;
pub(crate) use server_profile_page::Picked;
use crate::home::HomeView;
use crate::rest::settings_model::{AppearanceSettingsPatch, NotificationSettingsPatch, Patch};
use crate::theme::{alpha, Theme};
use crate::ui::{icon, IosSwitch, Slider};
use gpui::{
    div, prelude::*, px, AnyElement, Context, FontWeight, ScrollHandle, SharedString,
    Window,
};

/// A single settings tab in the left navigation: exactly the `tabs` array of the web's
/// `UserSettingsPanel.tsx`, in the same order. Name style, badge visibility and the device list are
/// sections of the Profile / Privacy pages there, not tabs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Profile,
    ServerProfiles,
    Referrals,
    Subscription,
    Fuel,
    Privacy,
    Family,
    BlockedUsers,
    Voice,
    Notifications,
    Appearance,
    LanguageTime,
    Connections,
    GameActivity,
    Overlay,
    Developer,
    DeletedServers,
    WhatsNew,
}

/// Sections of the Privacy page listed under its tab (`subItems`), in page order.
pub const PRIVACY_SUB_ITEMS: [(&str, &str); 3] = [
    ("privacy-data", "settings.privacySubData"),
    ("security", "settings.privacySubSecurity"),
    ("session-management", "settings.privacySubSession"),
];

impl Tab {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Tab::Profile => "profile",
            Tab::ServerProfiles => "server-profiles",
            Tab::Referrals => "referrals",
            Tab::Subscription => "subscription",
            Tab::Fuel => "fuel",
            Tab::Privacy => "privacy",
            Tab::Family => "family",
            Tab::BlockedUsers => "blocked-users",
            Tab::Voice => "voice",
            Tab::Notifications => "notifications",
            Tab::Appearance => "appearance",
            Tab::LanguageTime => "language-time",
            Tab::Connections => "connections",
            Tab::GameActivity => "game-activity",
            Tab::Overlay => "overlay",
            Tab::Developer => "developer",
            Tab::DeletedServers => "deleted-servers",
            Tab::WhatsNew => "whats-new",
        }
    }

    pub(crate) fn from_id(id: &str) -> Option<Tab> {
        TABS.iter().copied().find(|tab| tab.id() == id)
    }

    /// The Iconify icon of the web tab (`solar:*-bold-duotone`) and its `iconProps` size.
    fn icon(self) -> (&'static str, f32) {
        match self {
            Tab::Profile => ("icons/solar-user-bold-duotone.svg", 16.0),
            Tab::ServerProfiles => ("icons/solar-server-bold-duotone.svg", 20.0),
            Tab::Referrals => ("icons/solar-users-group-rounded-bold-duotone.svg", 16.0),
            // The web shows the Nexus badge picture (24px); see `panel_tabs`.
            Tab::Subscription => ("", 24.0),
            Tab::Fuel => ("icons/solar-gas-station-bold-duotone.svg", 18.0),
            Tab::Privacy => ("icons/solar-shield-bold-duotone.svg", 16.0),
            Tab::Family => ("icons/solar-users-group-two-rounded-bold-duotone.svg", 16.0),
            Tab::BlockedUsers => ("icons/solar-forbidden-bold-duotone.svg", 16.0),
            Tab::Voice => ("icons/solar-microphone-bold-duotone.svg", 16.0),
            Tab::Notifications => ("icons/solar-bell-bold-duotone.svg", 16.0),
            Tab::Appearance => ("icons/solar-palette-bold-duotone.svg", 16.0),
            Tab::LanguageTime => ("icons/solar-global-bold-duotone.svg", 16.0),
            Tab::Connections => ("icons/solar-link-bold-duotone.svg", 16.0),
            Tab::GameActivity => ("icons/solar-gamepad-bold-duotone.svg", 16.0),
            Tab::Overlay => ("icons/solar-layers-bold-duotone.svg", 16.0),
            Tab::Developer => ("icons/solar-code-bold-duotone.svg", 16.0),
            Tab::DeletedServers => ("icons/solar-trash-bin-trash-bold-duotone.svg", 16.0),
            Tab::WhatsNew => ("icons/solar-stars-bold-duotone.svg", 16.0),
        }
    }

    /// `(label key, group key)` of the web `t(...)` calls.
    fn keys(self) -> (&'static str, &'static str) {
        match self {
            Tab::Profile => ("settings.profile", "settings.accountGroup"),
            Tab::ServerProfiles => ("settings.serverProfiles", "settings.accountGroup"),
            Tab::Referrals => ("referrals.title", "settings.accountGroup"),
            Tab::Subscription => ("settings.subscription", "settings.accountGroup"),
            Tab::Fuel => ("fuel.management.title", "settings.accountGroup"),
            Tab::Privacy => ("settings.privacy", "settings.privacySecurityGroup"),
            Tab::Family => ("profileFamily.title", "settings.privacySecurityGroup"),
            Tab::BlockedUsers => ("settings.blockedUsers", "settings.privacySecurityGroup"),
            Tab::Voice => ("settings.voice", "settings.appSettingsGroup"),
            Tab::Notifications => ("settings.notifications", "settings.appSettingsGroup"),
            Tab::Appearance => ("settings.appearance", "settings.appSettingsGroup"),
            Tab::LanguageTime => ("settings.languageTime", "settings.appSettingsGroup"),
            Tab::Connections => ("settings.connections", "settings.integrationsGroup"),
            Tab::GameActivity => ("settings.gameActivity", "settings.integrationsGroup"),
            Tab::Overlay => ("settings.overlayLabel", "settings.advancedGroup"),
            Tab::Developer => ("settings.advanced", "settings.advancedGroup"),
            Tab::DeletedServers => ("settings.deletedServers", "settings.dataManagementGroup"),
            Tab::WhatsNew => ("changelog.whatsNew", "settings.aboutGroup"),
        }
    }

    fn label(self) -> String {
        crate::i18n::tr(self.keys().0).to_owned()
    }

    fn group(self) -> String {
        crate::i18n::tr(self.keys().1).to_owned()
    }
}

/// The tabs in display order, as in the web array. Game activity is `import.meta.env.DEV` only
/// there, so it is part of debug builds only here.
pub(crate) const TABS: &[Tab] = &[
    Tab::Profile,
    Tab::ServerProfiles,
    Tab::Referrals,
    Tab::Subscription,
    Tab::Fuel,
    Tab::Privacy,
    Tab::Family,
    Tab::BlockedUsers,
    Tab::Voice,
    Tab::Notifications,
    Tab::Appearance,
    Tab::LanguageTime,
    Tab::Connections,
    Tab::GameActivity,
    Tab::Overlay,
    Tab::Developer,
    Tab::DeletedServers,
    Tab::WhatsNew,
];


/// Open state + transient UI of the settings panel. `None` on `HomeView` means closed.
pub struct SettingsState {
    pub active: Tab,
    /// Scroll handle for the right content region (thin overlay scrollbar).
    pub content_scroll: ScrollHandle,
    /// Deep links (device alerts, guild admission checks) are consumed after the target page is ready.
    pub(crate) jump_to_section: Option<&'static str>,
    pub(crate) verification: Option<VerificationTarget>,
    /// Only a settings panel opened from a Discover admission dialog can resume that check.
    pub(crate) discovery_return: Option<u64>,
    /// Scroll handle for the left tab navigation.
    pub nav_scroll: ScrollHandle,
    /// Whether the active page has unsaved changes (shows the save/revert bar).
    pub dirty: bool,
    /// A save is in flight (disables the save button, shows the spinner label).
    pub saving: bool,
    /// Appearance page working copy (compared against the stored settings for dirty tracking).
    pub appearance: AppearanceDraft,
    /// Developer page working copy.
    pub developer: DeveloperDraft,
    pub(crate) developer_actions: Option<Box<crate::developer_actions::Console>>,
    /// Language & time page working copy.
    pub language_time: LanguageTimeDraft,
    /// Own badges shared by the visibility controls and both profile previews.
    pub badges: Option<crate::home::Fetch<Vec<crate::rest::badge::ManagedBadge>>>,
    /// Keep badge requests alive across tab and guild changes, until this panel closes.
    pub(crate) tag_picker: crate::server_tag::Picker,
    badge_task: Option<gpui::Task<()>>,
    /// Badge id currently being toggled (shows a spinner), React `saving`.
    pub badge_saving: Option<i64>,
    /// Connections page: fetched linked accounts.
    /// The Connections page: providers, open row, dialog, running requests.
    pub connections_ui: connections_page::ConnectionsUi,
    pub(crate) sharing: crate::profile_suggestions::SharingEditor,
    pub(crate) account_options: crate::account_suggestions::AccountSettings,
    pub connections: Option<crate::home::Fetch<Vec<crate::rest::connections::UserConnection>>>,
    /// Game activity page: fetched settings (master toggle + per-game list).
    pub game_activity: Option<crate::home::Fetch<crate::rest::game_activity::GameSettingsResponse>>,
    /// A game-activity toggle write is in flight (blocks concurrent toggles).
    pub game_busy: bool,
    pub game_search: Option<crate::activity::settings::GameSearch>,
    /// Profile page working copy (display name + bio inputs, originals for dirty tracking).
    pub profile: Option<ProfileDraft>,
    /// Server profiles page working copy.
    pub server_profile: Option<server_profile_page::ServerProfileDraft>,
    /// Blocked-users page: the id currently being unblocked (shows a spinner).
    pub unblocking: Option<i64>,
    fuel: fuel::FuelSettings,
    pub blocked_ui: blocked_page::BlockedUi,
    pub deleted_ui: deleted_page::DeletedUi,
    pub whats_new_ui: whats_new_page::WhatsNewUi,
    /// Privacy page: fetched privacy dashboard (analytics/marketing/DM + 2FA status).
    pub privacy: Option<crate::home::Fetch<crate::rest::user::PrivacyDashboardResponse>>,
    /// Privacy page working copy (saved with the save bar) and the inline password / Google forms.
    pub privacy_draft: Option<privacy_page::PrivacyDraft>,
    pub privacy_form: Option<privacy_page::SecurityForm>,
    /// Device management page: fetched active sessions.
    pub sessions: Option<crate::home::Fetch<Vec<crate::rest::sessions::Session>>>,
    /// The devices, session statistics and their dialogs.
    pub devices: devices_page::DevicesState,
    /// Referral page: fetched referral/points summary.
    pub referral: Option<crate::home::Fetch<crate::rest::referrals::ReferralSummary>>,
    pub referral_error: Option<String>,
    pub referral_refresh: Option<gpui::Task<()>>,
    pub referral_request: u64,
    /// Referral page: the copy / error status line (React `notice`).
    pub referral_notice: Option<String>,
    /// The security sub-modal open on top of the panel (2FA / password / email / backup / delete).
    pub modal: Option<crate::user_settings_modals::SettingsModal>,
    /// Carries the devices, the privacy status and the security dialogs for the account-restriction page; no panel.
    pub hidden: bool,
    /// Epoch bumped on every tab (re)load so a late async response for an old tab is dropped.
    pub fetch_epoch: u64,
    /// Shell animation / interaction state shared by all settings panels.
    pub motion: jubbio_ui::setting_panel::PanelMotion,
    /// Invalidates asynchronous page responses independently of the layout animation.
    pub page_instance: std::time::Instant,
    /// The navigation, replayed while it does not change.
    pub nav_frozen: Option<crate::ui::Frozen>,
    pub logout_confirm: bool,
    /// Dialog opened from the Profile page (upload type, crop, colour picker, username).
    pub profile_dialog: Option<crate::user_settings_profile_dialogs::ProfileDialog>,
    /// Voice page working copy (React `VoiceSettings` local state).
    pub voice: crate::user_settings_voice::VoiceDraft,
    /// Voice page device enumeration.
    pub voice_devices: Option<crate::home::Fetch<crate::voice::devices::Devices>>,
    /// Running microphone test (streams stop when dropped).
    pub voice_mic: Option<crate::voice::mic_test::Test>,
    /// Repaints the meter while the test runs.
    pub voice_mic_task: Option<gpui::Task<()>>,
    /// Shortcut capture / conflict flash state.
    pub voice_shortcut: crate::user_settings_voice::ShortcutState,
    /// Overlay page working copy and its shortcut editor.
    pub overlay: crate::overlay::page::OverlayDraft,
    pub overlay_capture: crate::overlay::page::Capture,
}

/// Profile page working copy. The display-name and bio editors are live `TextInput` entities, so
/// dirty tracking compares their current text against the originals captured when the page opened.
pub struct ProfileDraft {
    pub decorations: bool,
    pub effects: crate::profile_effects::Editor,
    pub display_name: gpui::Entity<crate::input::TextInput>,
    pub bio: gpui::Entity<crate::input::TextInput>,
    pub pronouns: gpui::Entity<crate::input::TextInput>,
    pub orig_display_name: String,
    pub orig_bio: String,
    pub orig_pronouns: String,
    /// Cover: a preset slug, a `#rrggbb` colour, an http URL or empty (web `formData.banner`).
    pub banner: String,
    pub orig_banner: String,
    /// `#rrggbb|#rrggbb` profile theme or empty (web `formData.profile_theme`).
    pub theme: String,
    pub orig_theme: String,
    pub show_email: bool,
    /// Pending picture edits: removal flags and a cropped upload (name + PNG/JPEG/GIF bytes).
    pub avatar_removed: bool,
    pub avatar_upload: Option<(String, Vec<u8>)>,
    pub avatar_preview: Option<std::sync::Arc<gpui::RenderImage>>,
    pub banner_removed: bool,
    pub banner_upload: Option<(String, Vec<u8>)>,
    pub banner_preview: Option<std::sync::Arc<gpui::RenderImage>>,
    /// Custom status bubble editing (web `CustomStatusBubble`).
    pub status_editing: bool,
    pub status_input: gpui::Entity<crate::input::TextInput>,
    pub status_emoji: String,
}

pub(crate) struct VerificationTarget {
    pub(crate) focus: gpui::FocusHandle,
    highlighted: bool,
}

impl VerificationTarget {
    pub(crate) fn ring(&self, radius: f32) -> Option<gpui::Div> {
        self.highlighted.then(|| {
            div().absolute().inset_0().rounded(px(radius)).border_2()
                .border_color(Theme::accent_primary())
                .debug_selector(|| "settings-verification-highlight".into())
        })
    }
}

impl SettingsState {
    /// Keep the row measurable while the panel opens, even if a second layout
    /// pass runs before the platform dispatches the scroll callback.
    pub(crate) fn revealing_verification(&self) -> bool {
        self.verification.as_ref().is_some_and(|target| target.highlighted)
    }

    pub(crate) fn scroll_to_requested_section(&mut self, window: &mut Window, cx: &mut Context<HomeView>) {
        let Some(section) = self.jump_to_section.take() else { return };
        let scroll = self.content_scroll.clone();
        if !matches!(section, "email-verification" | "two-factor") {
            window.on_next_frame(move |window, _| {
                jubbio_ui::setting_panel::scroll_to_section(&scroll, section);
                window.refresh();
            });
            return;
        }

        // A verification link targets a row inside a section. Aligning the row
        // to the top would let the next section take over the navigation.
        let focus = cx.focus_handle();
        let weak = focus.downgrade();
        let pending = weak.clone();
        self.verification = Some(VerificationTarget { focus, highlighted: true });
        window.on_next_frame(move |window, _| {
            let Some(handle) = weak.upgrade() else { return };
            let Some(row) = jubbio_ui::anchor::bounds(section) else { return };
            let delta = row.center().y - scroll.bounds().center().y;
            let y = (scroll.offset().y - delta).clamp(-scroll.max_offset().height, px(0.));
            scroll.set_offset(gpui::point(px(0.), y));
            window.focus(&handle);
            window.refresh();
        });
        cx.spawn(async move |home, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(1800)).await;
            let Some(focus) = pending.upgrade() else { return };
            let _ = home.update(cx, |home, cx| {
                if let Some(target) = home.settings.as_mut().and_then(|s| s.verification.as_mut())
                    .filter(|target| target.focus == focus)
                {
                    target.highlighted = false;
                    cx.notify();
                }
            });
        }).detach();
    }

    pub fn new() -> Self {
        Self {
            active: Tab::Profile,
            content_scroll: ScrollHandle::new(),
            jump_to_section: None,
            verification: None,
            discovery_return: None,
            nav_scroll: ScrollHandle::new(),
            dirty: false,
            saving: false,
            appearance: AppearanceDraft::default(),
            developer: DeveloperDraft::default(),
            developer_actions: None,
            language_time: LanguageTimeDraft::default(),
            badges: None,
            tag_picker: Default::default(),
            badge_task: None,
            badge_saving: None,
            connections: None,
            connections_ui: Default::default(),
            sharing: Default::default(),
            account_options: Default::default(),
            game_activity: None,
            game_busy: false,
            game_search: None,
            profile: None,
            server_profile: None,
            unblocking: None,
            fuel: Default::default(),
            blocked_ui: Default::default(),
            deleted_ui: Default::default(),
            whats_new_ui: Default::default(),
            privacy: None,
            privacy_draft: None,
            privacy_form: None,
            sessions: None,
            devices: Default::default(),
            referral: None,
            referral_error: None,
            referral_refresh: None,
            referral_request: 0,
            referral_notice: None,
            modal: None,
            hidden: false,
            fetch_epoch: 0,
            motion: Default::default(),
            page_instance: std::time::Instant::now(),
            nav_frozen: None,
            logout_confirm: false,
            profile_dialog: None,
            voice: Default::default(),
            voice_devices: None,
            voice_mic: None,
            voice_mic_task: None,
            voice_shortcut: Default::default(),
            overlay: Default::default(),
            overlay_capture: Default::default(),
        }
    }
}

/// Language & time page working copy.
#[derive(Clone, Default)]
pub struct LanguageTimeDraft {
    pub language: String,     // A supported locale from React's language registry, or "auto".
    pub clock_format: String, // "24h" | "12h"
    pub orig_language: String,
    pub orig_clock_format: String,
}

impl LanguageTimeDraft {
    pub fn is_dirty(&self) -> bool {
        self.language != self.orig_language || self.clock_format != self.orig_clock_format
    }
}

/// Appearance page working copy (React local state mirrored from the store).
#[derive(Clone, Default)]
pub struct AppearanceDraft {
    pub navigation_layout: String, // "horizontal" | "vertical"
    pub font_size: String,         // "small" | "medium" | "large"
    pub message_density: String,   // "comfortable" | "compact"
    pub theme: String,             // "dark" | "dark_v2" | "light" | "system" | "custom"
    pub accent_color: Option<String>,
    pub color_mode: String,
    pub color_intensity: String,
    pub original: AppearanceOriginal,
}

#[derive(Clone, Default)]
pub struct AppearanceOriginal {
    pub navigation_layout: String,
    pub font_size: String,
    pub message_density: String,
    pub theme: String,
    pub accent_color: Option<String>,
    pub color_mode: String,
    pub color_intensity: String,
}

impl AppearanceDraft {
    pub fn is_dirty(&self) -> bool {
        self.navigation_layout != self.original.navigation_layout
            || self.font_size != self.original.font_size
            || self.message_density != self.original.message_density
            || self.theme != self.original.theme
            || self.accent_color != self.original.accent_color
            || self.color_mode != self.original.color_mode
            || self.color_intensity != self.original.color_intensity
    }
}

/// Developer page working copy.
#[derive(Clone, Default)]
pub struct DeveloperDraft {
    pub effects: bool,
    pub orig_effects: bool,
    pub role_icon_autoplay: bool,
    pub orig_role_icon_autoplay: bool,
    pub developer_mode: bool,
    pub show_friend_suggestions: bool,
    pub orig_developer_mode: bool,
    pub orig_show_friend_suggestions: bool,
    /// "Start with the computer" (OS store; applied at once like the web switch). `None` until read.
    pub auto_launch: Option<bool>,
}

impl DeveloperDraft {
    pub fn is_dirty(&self) -> bool {
        self.effects != self.orig_effects
            || self.role_icon_autoplay != self.orig_role_icon_autoplay
            || self.developer_mode != self.orig_developer_mode
            || self.show_friend_suggestions != self.orig_show_friend_suggestions
    }
}

fn tr(key: &'static str) -> SharedString {
    SharedString::from(crate::i18n::tr(key).to_owned())
}

impl HomeView {
    /// Opens the user settings panel on the default first tab (Profile), loading the page's
    /// working copy from the stored settings. Deliberately does NOT reopen the last tab (the web's
    /// `userSettingsLastTab`): the owner wants a predictable default page on every open.
    /// Whether the settings panel is on screen (a hidden state only serves the account-restriction page).
    pub(crate) fn settings_open(&self) -> bool {
        self.settings.as_ref().is_some_and(|state| !state.hidden)
    }

    /// The state behind the restriction page's security section: the Privacy data loads, nothing is drawn.
    pub(crate) fn open_settings_hidden(&mut self, cx: &mut Context<Self>) {
        let mut state = SettingsState::new();
        state.active = Tab::Privacy;
        state.hidden = true;
        self.settings = Some(state);
        self.settings_kick_fetch(cx);
        cx.notify();
    }

    pub fn open_settings(&mut self, cx: &mut Context<Self>) {
        self.refresh_subscription_status(cx);
        let mut state = SettingsState::new();
        self.load_settings_page(&mut state);
        self.settings = Some(state);
        self.menu_open = false;
        self.menu_confirm = false;
        self.status_open = false;
        self.user_menu_state.sub = None;
        self.user_menu_state.editing = false;
        self.settings_kick_fetch(cx);
        self.refresh_frozen_shell(cx);
        cx.notify();
    }

    fn settings_fetch_badges(&mut self, session: crate::C, cx: &mut Context<Self>) {
        use crate::home::Fetch;
        let Some(state) = self.settings.as_mut() else { return };
        if state.badge_saving.is_some() || matches!(state.badges, Some(Fetch::Loading))
            || (state.active == Tab::ServerProfiles && matches!(state.badges, Some(Fetch::Ready(_))))
        {
            return;
        }
        state.badges = Some(Fetch::Loading);
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::badge::get_own_badges(&api)
        });
        state.badge_task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.settings.as_mut() {
                    state.badges = Some(match result {
                        Ok(resp) => Fetch::Ready(resp.badges),
                        Err(e) => Fetch::Failed(e.message),
                    });
                }
                cx.notify();
            });
        }));
    }

    /// The active sessions for the Privacy page's "session management" section (web `DeviceManagement`).
    fn settings_fetch_sessions(&mut self, session: crate::C, epoch: u64, cx: &mut Context<Self>) {
        if let Some(state) = self.settings.as_mut() {
            state.sessions = Some(crate::home::Fetch::Loading);
        }
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::sessions::get_sessions(&api)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.settings.as_mut() {
                    if state.fetch_epoch != epoch {
                        return;
                    }
                    state.sessions = Some(match result {
                        Ok(resp) => crate::home::Fetch::Ready(resp.sessions),
                        Err(e) => crate::home::Fetch::Failed(e.message),
                    });
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Starts any async fetch the active tab needs (badges, connections), bumping the epoch so a
    /// late response for a tab the user already left is dropped.
    fn settings_kick_fetch(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.settings.as_mut() else { return };
        let active = state.active;
        state.fetch_epoch += 1;
        let epoch = state.fetch_epoch;
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        self.settings_tab_fetch(active, session, epoch, cx);
    }

    fn close_settings(&mut self, cx: &mut Context<Self>) {
        self.settings_stop_voice_mic_test();
        self.settings = None;
        cx.notify();
    }

    /// Reads the stored settings JSON into the active page's working copy.
    fn load_settings_page(&self, state: &mut SettingsState) {
        self.settings_tab_load(state);
    }

    pub(crate) fn settings_select_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        let Some(state) = self.settings.as_ref() else { return };
        // The web only scrolls to the top when the active tab is selected again.
        if state.active == tab {
            state.content_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
            cx.notify();
            return;
        }
        if state.dirty {
            return;
        }
        self.settings_tab_leave(tab);
        if let Some(state) = self.settings.as_mut() {
            state.active = tab;
            state.jump_to_section = None;
            state.verification = None;
            state.dirty = false;
            state.motion.tab_changed();
            state.page_instance = std::time::Instant::now();
            state.content_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
        }
        self.load_settings_page_mut();
        self.settings_kick_fetch(cx);
        cx.notify();
    }

    fn load_settings_page_mut(&mut self) {
        if let Some(mut state) = self.settings.take() {
            self.load_settings_page(&mut state);
            self.settings = Some(state);
        }
    }

    pub(crate) fn settings_recompute_dirty(&mut self) {
        let Some(state) = self.settings.as_mut() else { return };
        state.dirty = Self::settings_tab_dirty(state);
    }

    /// Persists the active page (the save bar's Save button).
    fn settings_save(&mut self, cx: &mut Context<Self>) {
        if self.settings.as_ref().is_none_or(|state| state.saving) {
            return;
        }
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        self.settings_tab_save(session, cx);
    }


    fn settings_persist_language_time(
        &mut self,
        session: crate::C,
        patch: AppearanceSettingsPatch,
        cx: &mut Context<Self>,
    ) {
        let generation = self.realtime.generation;
        let language = patch.language.clone();
        let clock = patch.clock_format.clone();
        if let Some(state) = self.settings.as_mut() {
            state.saving = true;
        }
        cx.notify();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::settings::update_appearance_settings(&api, patch).map(|_| ())
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation { return; }
                if let Some(state) = this.settings.as_mut() {
                    state.saving = false;
                    if result.is_ok() && state.active == Tab::LanguageTime {
                        let d = &mut state.language_time;
                        if let Some(language) = &language { d.orig_language = language.clone(); }
                        if let Some(clock) = &clock { d.orig_clock_format = clock.clone(); }
                        state.dirty = d.is_dirty();
                    }
                }
                match result {
                    Ok(()) => {
                        if let Some(language) = &language { crate::i18n::set_language(language); }
                        if let Some(data) = this.data_mut() {
                            let settings = &mut data.me.settings;
                            if !settings.is_object() { *settings = serde_json::json!({}); }
                            if !settings["appearance"].is_object() { settings["appearance"] = serde_json::json!({}); }
                            if let Some(language) = language { settings["appearance"]["language"] = language.into(); }
                            if let Some(clock) = clock { settings["appearance"]["clockFormat"] = clock.into(); }
                        }
                    }
                    Err(_) => this.toast(crate::auth::ToastKind::Error, tr("languageTime.saveFailed").as_ref(), "", cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn settings_persist_appearance(
        &mut self,
        session: crate::C,
        patch: AppearanceSettingsPatch,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.settings.as_mut() else { return };
        let d = &state.appearance;
        let submitted = AppearanceOriginal {
            navigation_layout: d.navigation_layout.clone(),
            font_size: d.font_size.clone(),
            message_density: d.message_density.clone(),
            theme: d.theme.clone(),
            accent_color: d.accent_color.clone(),
            color_mode: d.color_mode.clone(),
            color_intensity: d.color_intensity.clone(),
        };
        let generation = self.realtime.generation;
        state.saving = true;
        cx.notify();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::settings::update_appearance_settings(&api, patch).map(|_| ())
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let ok = result.is_ok();
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation { return; }
                if let Some(state) = this.settings.as_mut() {
                    state.saving = false;
                    if ok && state.active == Tab::Appearance {
                        state.appearance.original = submitted.clone();
                        state.dirty = state.appearance.is_dirty();
                    }
                }
                if ok {
                    this.settings_sync_stored_settings(submitted);
                } else {
                    // React: toast.error(t('appearance.saveFailed'))
                    this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("appearance.saveFailed"), "", cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn settings_persist_developer(
        &mut self,
        session: crate::C,
        developer: Option<bool>,
        suggestions: Option<bool>,
        cx: &mut Context<Self>,
    ) {
        use crate::rest::settings_model::{HomeSettingsPatch, MobileSettingsPatch, UserSettingsPatch};

        let patch = UserSettingsPatch {
            appearance: developer.map(|value| AppearanceSettingsPatch {
                developer_mode: Some(value),
                ..Default::default()
            }),
            mobile: suggestions.map(|value| MobileSettingsPatch {
                home: Some(HomeSettingsPatch {
                    show_friend_suggestions: Some(value),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        let generation = self.realtime.generation;
        if let Some(state) = self.settings.as_mut() {
            state.saving = true;
        }
        cx.notify();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::settings::update_settings(&api, &patch, None)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation {
                    return;
                }
                if let Some(state) = this.settings.as_mut() {
                    state.saving = false;
                    if result.is_ok() && state.active == Tab::Developer {
                        let d = &mut state.developer;
                        if let Some(developer) = developer {
                            d.orig_developer_mode = developer;
                        }
                        if let Some(suggestions) = suggestions {
                            d.orig_show_friend_suggestions = suggestions;
                        }
                        state.dirty = d.is_dirty();
                    }
                }
                match result {
                    Ok(_) => {
                        if let Some(data) = this.data_mut() {
                            let settings = &mut data.me.settings;
                            if let Some(developer) = developer {
                                if !settings.is_object() {
                                    *settings = serde_json::json!({});
                                }
                                if !settings["appearance"].is_object() {
                                    settings["appearance"] = serde_json::json!({});
                                }
                                settings["appearance"]["developerMode"] = developer.into();
                            }
                            if let Some(suggestions) = suggestions {
                                crate::home_data::set_show_friend_suggestions(settings, suggestions);
                            }
                        }
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Mirrors the just-saved values into the in-memory `me.settings` JSON so the rest of the app
    /// (e.g. the nav layout read by `shell.rs`) reflects the change without a refetch.
    fn settings_sync_stored_settings(&mut self, d: AppearanceOriginal) {
        if let Some(data) = self.data_mut() {
            let settings = &mut data.me.settings;
            if !settings.is_object() {
                *settings = serde_json::json!({});
            }
            let appearance = settings
                .as_object_mut()
                .unwrap()
                .entry("appearance")
                .or_insert_with(|| serde_json::json!({}));
            if !appearance.is_object() { *appearance = serde_json::json!({}); }
            if let Some(obj) = appearance.as_object_mut() {
                obj.insert("navigationLayout".into(), serde_json::Value::String(d.navigation_layout));
                obj.insert("fontSize".into(), serde_json::Value::String(d.font_size));
                obj.insert("messageDensity".into(), serde_json::Value::String(d.message_density));
                obj.insert("theme".into(), serde_json::Value::String(d.theme));
                obj.insert("accentColor".into(), match d.accent_color {
                    Some(hue) => serde_json::Value::String(hue),
                    None => serde_json::Value::Null,
                });
                obj.insert("colorMode".into(), serde_json::Value::String(d.color_mode));
                obj.insert("colorIntensity".into(), serde_json::Value::String(d.color_intensity));
            }
        }
    }

    fn settings_revert(&mut self, cx: &mut Context<Self>) {
        if self.settings.as_ref().is_some_and(|state| state.saving) { return; }
        self.settings_tab_revert(cx);
        if let Some(state) = self.settings.as_mut() {
            state.dirty = false;
        }
        cx.notify();
    }
}

// ---------------------------------------------------------------------------
// Page bodies
// ---------------------------------------------------------------------------


/// A rounded card wrapping rows with dividers (React `rounded-xl ... divide-y`).
pub(crate) fn card(children: Vec<AnyElement>) -> gpui::Div {
    // One flex column that is the card itself: rows stretch to its width on their own. (A block child with a
    // percentage width inside a content-sized parent shrank to its content whenever a row's text was short.)
    let mut card = div()
        .w_full()
        .flex()
        .flex_col()
        .rounded(px(12.0))
        .border_1()
        .border_color(Theme::border_default())
        .bg(alpha(Theme::surface_overlay(), 0.4))
        .overflow_hidden();
    for (index, child) in children.into_iter().enumerate() {
        if index > 0 {
            card = card.child(div().w_full().h(px(1.0)).bg(Theme::border_default()));
        }
        card = card.child(child);
    }
    card
}

impl HomeView {
    fn settings_page_body(&mut self, active: Tab, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.settings_tab_body(active, _window, cx)
    }

    /// A toggle row (icon disc + title + description + iOS switch), React `ToggleRow`.
    pub(crate) fn settings_toggle_row(
        &self,
        id: &'static str,
        icon_path: &'static str,
        title: SharedString,
        desc: SharedString,
        checked: bool,
        disabled: bool,
        on_toggle: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on_toggle = std::rc::Rc::new(on_toggle);
        let listener = cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
            if !disabled {
                on_toggle(this, cx);
            }
        });
        jubbio_ui::SwitchCard::new(id, title, checked)
            .description(desc)
            .icon(icon_path)
            .row()
            .disabled(disabled)
            .on_toggle(move |e, w, c| listener(e, w, c))
            .into_any_element()
    }

    // --- Notifications (React NotificationSoundSettings) ---
    fn settings_notifications_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let settings = self.data().map(|d| d.me.settings.clone()).unwrap_or(serde_json::Value::Null);
        let enable_sound = settings
            .pointer("/notifications/enableSound")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let mute_invisible = settings
            .pointer("/notifications/muteSoundsWhenInvisible")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let saving = self.notification_save_generation == Some(self.realtime.generation);
        let toggles = {
            let block = page::cull(window, cx, "notif-toggles");
            let body = block.visible.then(|| {
            let sound_row = self.settings_toggle_row(
                "notif-sound",
                "icons/solar-bell-bold-duotone.svg",
                tr("settings.notificationSounds"),
                tr("settings.notificationSoundsDesc"),
                enable_sound,
                saving,
                move |this, cx| {
                    this.settings_save_notification(
                        NotificationSettingsPatch { enable_sound: Some(!enable_sound), ..Default::default() },
                        cx,
                    );
                },
                cx,
            );
            let invisible_row = self.settings_toggle_row(
                "notif-mute-invisible",
                "icons/solar-eye-closed-bold-duotone.svg",
                tr("settings.muteSoundsWhenInvisible"),
                tr("settings.muteSoundsWhenInvisibleDesc"),
                mute_invisible,
                saving || !enable_sound,
                move |this, cx| {
                    this.settings_save_notification(
                        NotificationSettingsPatch {
                            mute_sounds_when_invisible: Some(!mute_invisible),
                            ..Default::default()
                        },
                        cx,
                    );
                },
                cx,
            );
                card(vec![sound_row, invisible_row]).into_any_element()
            });
            block.wrap(body)
        };

        page::page()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(tr("settings.notifications")),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(Theme::text_muted())
                            .child(tr("settings.notificationsDesc")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(toggles)
                    .child(
                        div()
                            .mt(px(12.0))
                            .px(px(4.0))
                            .flex()
                            .items_start()
                            .gap(px(8.0))
                            .child(icon("icons/solar-bell-off-bold-duotone.svg", 16.0, crate::theme::tw::red_400()))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(Theme::text_muted())
                                    .child(tr("settings.dndSoundsNote")),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// Notification toggles save immediately (React updates optimistically, no save bar).
    fn settings_save_notification(&mut self, patch: NotificationSettingsPatch, cx: &mut Context<Self>) {
        let generation = self.realtime.generation;
        if self.notification_save_generation == Some(generation) {
            return;
        }
        let Some(data) = self.data_mut() else { return };
        let changes = [
            ("enableSound", patch.enable_sound),
            ("muteSoundsWhenInvisible", patch.mute_sounds_when_invisible),
        ];
        if !data.me.settings.is_object() {
            data.me.settings = serde_json::json!({});
        }
        let notifications = &mut data.me.settings["notifications"];
        if !notifications.is_object() {
            *notifications = serde_json::json!({});
        }
        let object = notifications.as_object_mut().unwrap();
        let previous: Vec<_> = changes.into_iter().filter_map(|(key, value)| {
            let optimistic = serde_json::Value::Bool(value?);
            let previous = object.insert(key.to_owned(), optimistic.clone());
            Some((key, optimistic, previous))
        }).collect();
        self.notification_save_generation = Some(generation);
        cx.notify();
        self.run_in_background(
            move |api| crate::rest::settings::update_notification_settings(&api, patch),
            move |this, result, cx| {
                this.notification_save_generation = None;
                if result.is_err() {
                    if let Some(object) = this.data_mut().and_then(|data| {
                        data.me.settings.get_mut("notifications")?.as_object_mut()
                    }) {
                        for (key, optimistic, previous) in previous {
                            if object.get(key) == Some(&optimistic) {
                                if let Some(value) = previous {
                                    object.insert(key.to_owned(), value);
                                } else {
                                    object.remove(key);
                                }
                            }
                        }
                    }
                    this.toast(crate::auth::ToastKind::Error, &tr("settings.notificationsSaveError"), "", cx);
                }
                cx.notify();
            },
            cx,
        );
    }

    // --- Developer (React DeveloperSettings) ---
    fn settings_developer_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if let Some(console) = self.developer_console(cx) {
            return page::page().child(console).into_any_element();
        }
        let (dev, sug, saving) = {
            let state = self.settings.as_ref().unwrap();
            (state.developer.developer_mode, state.developer.show_friend_suggestions, state.saving)
        };

        let draft = &self.settings.as_ref().unwrap().developer;
        let (effects, autoplay) = (draft.effects, draft.role_icon_autoplay);
        let performance = {
            let block = page::cull(window, cx, "performance");
            let body = block.visible.then(|| div()
                .flex().flex_col()
                .child(crate::ui::SectionHeader::new(tr("settings.performance"))
                    .icon("icons/solar-cpu-bolt-bold-duotone.svg")
                    .description(tr("settings.performanceDesc")).mb(16.0).element())
                .child(card(vec![
                    self.settings_toggle_row(
                        "show-profile-effects", "icons/solar-stars-bold-duotone.svg",
                        tr("settings.showProfileEffects"), tr("settings.showProfileEffectsDesc"),
                        effects, saving, move |this, cx| {
                            if let Some(state) = this.settings.as_mut() { state.developer.effects = !effects; }
                            this.settings_recompute_dirty();
                            cx.notify();
                        }, cx,
                    ),
                    self.settings_toggle_row(
                        "role-icon-autoplay", "icons/solar-play-circle-bold-duotone.svg",
                        tr("settings.roleIconAutoplay"), tr("settings.roleIconAutoplayDesc"),
                        autoplay, saving, move |this, cx| {
                            if let Some(state) = this.settings.as_mut() { state.developer.role_icon_autoplay = !autoplay; }
                            this.settings_recompute_dirty();
                            cx.notify();
                        }, cx,
                    ),
                ])).into_any_element());
            block.wrap(body)
        };

        let dev_section = {
            let block = page::cull(window, cx, "dev");
            let body = block.visible.then(|| div()
            .flex()
            .flex_col()
            .child({
                let header = crate::ui::SectionHeader::new(tr("settings.developer"))
                    .icon("icons/solar-settings-bold-duotone.svg")
                    .description(tr("settings.developerDesc"))
                    .mb(16.0);
                let header = if dev { header.action(self.developer_apps_button(cx)) } else { header };
                header.element()
            })
            .child(card(vec![self.settings_toggle_row(
                "dev-mode",
                "icons/solar-settings-bold-duotone.svg",
                tr("settings.developerMode"),
                tr("settings.developerModeDesc"),
                dev,
                saving,
                move |this, cx| {
                    if let Some(state) = this.settings.as_mut() {
                        state.developer.developer_mode = !dev;
                    }
                    this.settings_recompute_dirty();
                    cx.notify();
                },
                cx,
            )])).into_any_element());
            block.wrap(body)
        };


        let home_section = {
            let block = page::cull(window, cx, "home");
            let body = block.visible.then(|| div()
            .flex()
            .flex_col()
            .child(crate::ui::SectionHeader::new(tr("settings.homePage")).icon("icons/solar-users-group-rounded-bold-duotone.svg").description(tr("settings.homePageDesc")).mb(16.0).element())
            .child(card(vec![self.settings_toggle_row(
                "dev-friend-suggestions",
                "icons/solar-users-group-rounded-bold-duotone.svg",
                tr("settings.showFriendSuggestions"),
                tr("settings.showFriendSuggestionsDesc"),
                sug,
                saving,
                move |this, cx| {
                    if let Some(state) = this.settings.as_mut() {
                        state.developer.show_friend_suggestions = !sug;
                    }
                    this.settings_recompute_dirty();
                    cx.notify();
                },
                cx,
            )])).into_any_element());
            block.wrap(body)
        };


        // DeveloperSettings.tsx "Uygulama": the autostart switch of the desktop shell
        let auto_launch = {
            let state = self.settings.as_mut().unwrap();
            *state.developer.auto_launch.get_or_insert_with(crate::os::autostart::enabled)
        };
        let desktop_section = {
            let block = page::cull(window, cx, "desktop");
            let body = block.visible.then(|| div()
            .flex()
            .flex_col()
            .child(crate::ui::SectionHeader::new(tr("settings.desktopApplication")).icon("icons/solar-monitor-bold-duotone.svg").description(tr("settings.desktopApplicationDesc")).mb(16.0).element())
            .child(card(vec![self.settings_toggle_row(
                "dev-auto-launch",
                "icons/solar-monitor-bold-duotone.svg",
                tr("settings.autoLaunch"),
                tr("settings.autoLaunchDesc"),
                auto_launch,
                false,
                move |this, cx| {
                    crate::os::autostart::set_enabled(!auto_launch);
                    let actual = crate::os::autostart::enabled();
                    if let Some(state) = this.settings.as_mut() {
                        state.developer.auto_launch = Some(actual);
                    }
                    if actual == auto_launch {
                        this.toast(crate::auth::ToastKind::Error, tr("settings.saveError").as_ref(), "", cx);
                    }
                    cx.notify();
                },
                cx,
            )])).into_any_element());
            block.wrap(body)
        };
        page::page()
            .child(desktop_section)
            .child(dev_section)
            .child(performance)
            .child(home_section)
            .into_any_element()
    }

}

// ---------------------------------------------------------------------------
// Appearance page (React AppearanceSettings) — theme / nav layout / font / density.
// Custom accent color (Nexus) is out of scope here (Subscription worker owns Nexus gating).
// ---------------------------------------------------------------------------

impl HomeView {
    fn settings_appearance_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let section = |title, description, icon, group| {
            div()
                .child(crate::ui::SectionHeader::new(title).icon(icon).description(description).mb(16.0).element())
                .child(group)
                .into_any_element()
        };
        page::page()
            .lazy_isolated(page::cull(window, cx, "theme"), || section(
                tr("appearance.themeTitle"),
                tr("appearance.themeDesc"),
                "icons/lucide-palette.svg",
                div().flex().flex_col().child(self.theme_group(cx)).child(self.custom_color_card(cx)).into_any_element(),
            ))
            // The app icon picker is hidden for now. Uncomment to bring it back.
            // .lazy_isolated(page::cull(window, cx, "desktop-icon"), || section(
            //     tr("desktopIcon.title"),
            //     tr("desktopIcon.description"),
            //     "icons/solar-gallery-bold-duotone.svg",
            //     self.settings_app_icon(cx),
            // ))
            .lazy_isolated(page::cull(window, cx, "nav"), || section(
                tr("appearance.navigationLayout"),
                tr("appearance.navigationLayoutDesc"),
                "icons/lucide-panel-top.svg",
                self.nav_group(cx),
            ))
            .lazy_isolated(page::cull(window, cx, "font"), || section(
                tr("appearance.fontSize"),
                tr("appearance.fontSizeDesc"),
                "icons/lucide-type.svg",
                self.font_group(cx),
            ))
            .lazy_isolated(page::cull(window, cx, "density"), || section(
                tr("appearance.messageDensity"),
                tr("appearance.messageDensityDesc"),
                "icons/lucide-align-left.svg",
                self.density_group(cx),
            ))
            .into_any_element()
    }

    pub(super) fn apply_appearance_draft(&mut self, cx: &mut Context<Self>) {
        // the page behind the panel is a frozen copy of the last frame: a theme change has to rebuild it, or the preview
        // would only recolour the settings panel
        self.thaw_shell();
        cx.refresh_windows();
        if let Some(state) = self.settings.as_ref() {
            let d = &state.appearance;
            crate::theme::apply(&d.theme, d.accent_color.as_deref().and_then(|hue| hue.parse().ok()), &d.color_mode, &d.color_intensity, crate::theme::system_is_light(cx.window_appearance()));
            // The font size previews live too, like the web's `app-font-*` class on <html>.
            if crate::theme::apply_font_size(&d.font_size) {
                cx.refresh_windows();
            }
        }
    }

}

// ---------------------------------------------------------------------------
// Language & time page (React LanguageTimeSettings).
// Saving persists `appearance.language` and switches the running UI live (`i18n::set_language`).
// ---------------------------------------------------------------------------

impl HomeView {
    fn settings_language_time_page(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let rtl = crate::i18n::rtl();
        let section = |title: &'static str, desc: &'static str, path: &'static str, group: AnyElement| {
            div().min_w_0().flex().flex_col()
                .child(crate::ui::SectionHeader::new(tr(title))
                    .rtl(rtl).icon(path).description(tr(desc)).mb(23.).element())
                .child(group)
        };
        div().w_full().min_w_0().flex().flex_col().gap(px(32.))
            .child(section("languageTime.language", "languageTime.languageDesc",
                "icons/solar-global-bold-duotone.svg", self.language_group(cx)))
            .child(div().h(px(1.)).w_full().bg(alpha(Theme::surface_overlay(), 0.7)))
            .child(section("languageTime.clockFormat", "languageTime.clockFormatDesc",
                "icons/solar-clock-circle-bold-duotone.svg", self.clock_group(cx)))
            .into_any_element()
    }
}

// ---------------------------------------------------------------------------
// Shared fetch-state UI (loading spinner / error row / empty row).
// ---------------------------------------------------------------------------

fn loading_row(label: SharedString) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .py(px(16.0))
        .text_size(px(14.0))
        .text_color(Theme::text_muted())
        .child(crate::ui::spinner("settings-fetch-spinner", 16.0, Theme::text_muted()))
        .child(label)
        .into_any_element()
}

fn error_row(label: SharedString) -> AnyElement {
    div()
        .p(px(16.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(Theme::border_default())
        .text_size(px(14.0))
        .text_color(Theme::text_secondary())
        .child(label)
        .into_any_element()
}

fn empty_row(label: SharedString) -> AnyElement {
    div()
        .p(px(16.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(Theme::border_default())
        .text_size(px(14.0))
        .text_color(Theme::text_muted())
        .child(label)
        .into_any_element()
}

// ---------------------------------------------------------------------------
// Badge visibility page (React BadgeVisibilitySettings).
// ---------------------------------------------------------------------------

impl HomeView {
    pub(crate) fn settings_badge_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let lang = crate::i18n::language();
        let saving = self.settings.as_ref().unwrap().badge_saving;
        // Fetch<T> is not Clone; snapshot the Ready payload into an owned Vec (Vec: Clone) and a
        // 3-way state so the render below does not hold a borrow of `self.settings`.
        let (ready, failed): (Option<Vec<crate::rest::badge::ManagedBadge>>, bool) =
            match self.settings.as_ref().unwrap().badges.as_ref() {
                Some(crate::home::Fetch::Ready(badges)) => (Some(badges.clone()), false),
                Some(crate::home::Fetch::Failed(_)) => (None, true),
                _ => (None, false),
            };
        let body: AnyElement = match (ready, failed) {
            (Some(badges), _) if badges.is_empty() => empty_row(tr("badgeVisibility.empty")),
            (Some(badges), _) => {
                let rows: Vec<AnyElement> = badges
                    .iter()
                    .map(|badge| self.settings_badge_row(badge, lang, saving, cx))
                    .collect();
                // `divide-y rounded-xl border bg-surface-raised`
                let mut col = div().w_full().flex().flex_col();
                for (index, row) in rows.into_iter().enumerate() {
                    if index > 0 {
                        col = col.child(div().h(px(1.0)).bg(Theme::border_default()));
                    }
                    col = col.child(row);
                }
                div()
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(Theme::border_default())
                    .bg(Theme::surface_raised())
                    .overflow_hidden()
                    .child(col)
                    .into_any_element()
            }
            (None, true) => error_row(tr("badgeVisibility.loadError")),
            (None, false) => loading_row(tr("badgeVisibility.loading")),
        };

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(crate::ui::SectionHeader::new(tr("badgeVisibility.title")).icon("icons/solar-medal-ribbons-star-bold-duotone.svg").description_opt(Some(tr("badgeVisibility.description")).filter(|d| !d.is_empty())).mb(0.0).desc_gap(4.0).element())
            .child(body)
            .into_any_element()
    }

    fn settings_badge_row(
        &mut self,
        badge: &crate::rest::badge::ManagedBadge,
        lang: &str,
        saving: Option<i64>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = badge.id;
        let hidden = badge.hidden;
        let name = badge
            .name_translations
            .as_ref()
            .and_then(|m| m.get(lang).or_else(|| m.get("en")))
            .cloned()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| badge.name.clone());
        let description = badge
            .description_translations
            .as_ref()
            .and_then(|m| m.get(lang).or_else(|| m.get("en")))
            .cloned()
            .or_else(|| badge.description.clone())
            .unwrap_or_default();
        let icon_el = self.avatar_shaped(badge.icon_url.as_deref(), &name, 32.0, 12.0, Some(6.0), cx);
        let is_saving = saving == Some(id);

        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .px(px(12.0))
            .py(px(10.0))
            .child(div().flex_none().when(hidden, |d| d.opacity(0.4)).child(icon_el))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_primary())
                                    .child(SharedString::from(name.clone())),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .text_size(px(11.0))
                                    .text_color(Theme::text_tertiary())
                                    .child(icon(
                                        if hidden {
                                            "icons/solar-eye-closed-bold-duotone.svg"
                                        } else {
                                            "icons/solar-eye-bold-duotone.svg"
                                        },
                                        12.0,
                                        Theme::text_tertiary(),
                                    ))
                                    .child(if hidden {
                                        tr("badgeVisibility.hidden")
                                    } else {
                                        tr("badgeVisibility.visible")
                                    }),
                            ),
                    )
                    .when(!description.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(px(11.0))
                                .text_color(Theme::text_muted())
                                .child(SharedString::from(description)),
                        )
                    }),
            )
            .when(is_saving, |d| {
                d.child(crate::ui::spinner(
                    SharedString::from(format!("badge-spin-{id}")),
                    16.0,
                    Theme::text_muted(),
                ))
            })
            .child({
                let listener = cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    this.settings_toggle_badge(id, hidden, cx);
                });
                // `size="sm"`, disabled while any badge is being saved (React `disabled={saving !== null}`)
                IosSwitch::new(SharedString::from(format!("badge-switch-{id}")), !hidden)
                    .size(crate::ui::SwitchSize::Sm)
                    .disabled(saving.is_some())
                    .on_toggle(move |e, w, c| listener(e, w, c))
            })
            .into_any_element()
    }

    /// Persists a badge visibility change (React `toggle` → `updateVisibility(hiddenIds)`).
    fn settings_toggle_badge(&mut self, id: i64, visible: bool, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(state) = self.settings.as_mut() else { return };
        if state.badge_saving.is_some() {
            return;
        }
        // Build the new hidden-id list from the current badges.
        let Some(crate::home::Fetch::Ready(badges)) = state.badges.as_ref() else { return };
        let hidden: Vec<i64> = badges
            .iter()
            .filter(|b| if b.id == id { !visible } else { b.hidden })
            .map(|b| b.id)
            .collect();
        state.badge_saving = Some(id);
        cx.notify();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::badge::update_visibility(&api, &hidden)
        });
        state.badge_task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.settings.as_mut() {
                    state.badge_saving = None;
                    if let Ok(resp) = result {
                        state.badges = Some(crate::home::Fetch::Ready(resp.badges));
                    }
                }
                cx.notify();
            });
        }));
    }
}

// ---------------------------------------------------------------------------
// Game activity page (React GameActivitySettings).
// Master toggle + per-game visibility list, each toggle saving immediately. The scanner is in
// `activity`, as are the card of the game being played, the search and the note.
// ---------------------------------------------------------------------------

impl HomeView {
    fn settings_game_activity_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (show_activity, games, failed, loaded): (bool, Vec<crate::rest::game_activity::GameSetting>, bool, bool) =
            match self.settings.as_ref().unwrap().game_activity.as_ref() {
                Some(crate::home::Fetch::Ready(resp)) => (resp.show_activity, resp.game_settings.clone(), false, true),
                Some(crate::home::Fetch::Failed(_)) => (false, Vec::new(), true, true),
                _ => (false, Vec::new(), false, false),
            };

        if !loaded {
            return div()
                .flex()
                .justify_center()
                .py(px(80.0))
                .child(crate::ui::spinner("ga-spinner", 24.0, Theme::text_muted()))
                .into_any_element();
        }
        if failed {
            return error_row(tr("settings.gameActivityLoadError")).into_any_element();
        }

        // Master toggle.
        let master = card(vec![self.settings_toggle_row(
            "ga-master",
            "icons/solar-eye-bold-duotone.svg",
            tr("settings.showGameActivity"),
            tr("settings.showGameActivityDesc"),
            show_activity,
            false,
            move |this, cx| this.settings_toggle_game_activity(!show_activity, cx),
            cx,
        )]);
        // A Flatpak sandbox cannot see the games' processes, so detection is not offered there.
        let sandboxed = crate::platform::flatpak();
        let master = if sandboxed {
            div()
                .text_size(px(12.0))
                .text_color(Theme::text_muted())
                .child(if crate::i18n::language() == "tr" {
                    "Flatpak sürümü oyunları otomatik algılayamaz (uygulama kutusu diğer süreçleri göremez). Oyun etkinliğini masaüstü sürümünden ya da elle ekleyerek kullanabilirsin."
                } else {
                    "The Flatpak version cannot detect games automatically (the sandbox cannot see other processes)."
                })
                .into_any_element()
        } else {
            master.into_any_element()
        };

        let scanner = (show_activity && !sandboxed).then(|| {
            let scanning = self.realtime.games.scanning;
            div()
                .mt(px(12.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_size(px(12.0))
                .text_color(Theme::text_muted())
                .child(if scanning {
                    crate::ui::spinner("ga-scanning", 12.0, Theme::text_muted()).into_any_element()
                } else {
                    div().size(px(8.0)).rounded_full().bg(crate::theme::alpha(crate::theme::tw::emerald_400(), 0.6)).into_any_element()
                })
                .child(tr(if scanning { "settings.scanningProcesses" } else { "settings.scannerActive" }))
        });

        // Per-game list.
        let games_section: AnyElement = if games.is_empty() {
            div()
                .py(px(32.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.0))
                .child(icon("icons/solar-gamepad-bold.svg", 40.0, Theme::text_muted()))
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(Theme::text_muted())
                        .child(tr("settings.noGamesDetected")),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(Theme::text_muted())
                        .child(tr("settings.noGamesDetectedDesc")),
                )
                .into_any_element()
        } else {
            let rows: Vec<AnyElement> = games
                .iter()
                .map(|game| {
                    let game_id = game.game_id;
                    let show = game.show_in_status;
                    let icon_el = self.avatar_shaped(game.icon_url.as_deref(), &game.name, 32.0, 12.0, Some(6.0), cx);
                    let name = game.name.clone();
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .px(px(12.0))
                        .py(px(10.0))
                        .map(|d| if show_activity { d } else { d.opacity(0.5) })
                        .child(div().flex_none().child(icon_el))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(14.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_primary())
                                .truncate()
                                .child(SharedString::from(name)),
                        )
                        .child(icon(
                            if show { "icons/solar-eye-bold-duotone.svg" } else { "icons/solar-eye-closed-bold-duotone.svg" },
                            16.0,
                            Theme::text_muted(),
                        ))
                        .child({
                            let listener = cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                if show_activity {
                                    this.settings_toggle_game(game_id, !show, cx);
                                }
                            });
                            IosSwitch::new(SharedString::from(format!("ga-game-{game_id}")), show)
                                .on_toggle(move |e, w, c| listener(e, w, c))
                        })
                        .into_any_element()
                })
                .collect();
            card(rows).into_any_element()
        };

        page::page()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(crate::ui::SectionHeader::new(tr("settings.showGameActivity")).icon("icons/solar-gamepad-bold.svg").description(tr("settings.gameActivityDesc")).mb(16.0).element())
                    .child(master)
                    .children(self.game_playing_card(cx))
                    .children(scanner),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(crate::ui::SectionHeader::new(tr("settings.gameVisibility")).icon("icons/solar-eye-closed-bold-duotone.svg").description(tr("settings.gameVisibilityDesc")).mb(16.0).element())
                    .child(games_section),
            )
            .children(self.game_search_section(cx))
            .child(self.game_activity_note())
            .into_any_element()
    }

    fn settings_toggle_game_activity(&mut self, show: bool, cx: &mut Context<Self>) {
        let Some(state) = self.settings.as_mut() else { return };
        if state.game_busy {
            return;
        }
        if let Some(crate::home::Fetch::Ready(resp)) = state.game_activity.as_mut() {
            resp.show_activity = show;
        }
        state.game_busy = true;
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        self.set_show_activity(show, cx);
        cx.notify();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::game_activity::toggle_activity(&api, show)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.settings.as_mut() {
                    state.game_busy = false;
                    if result.is_err() {
                        if let Some(crate::home::Fetch::Ready(resp)) = state.game_activity.as_mut() {
                            resp.show_activity = !show;
                        }
                    }
                }
                match result {
                    Ok(()) => this.show_activity_saved(show),
                    Err(_) => this.set_show_activity(!show, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn settings_toggle_game(&mut self, game_id: i64, show: bool, cx: &mut Context<Self>) {
        let Some(state) = self.settings.as_mut() else { return };
        if state.game_busy {
            return;
        }
        if let Some(crate::home::Fetch::Ready(resp)) = state.game_activity.as_mut() {
            if let Some(g) = resp.game_settings.iter_mut().find(|g| g.game_id == game_id) {
                g.show_in_status = show;
            }
        }
        state.game_busy = true;
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        self.set_game_visibility(game_id, show);
        cx.notify();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::game_activity::toggle_game_visibility(&api, game_id, show)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.settings.as_mut() {
                    state.game_busy = false;
                    if result.is_err() {
                        if let Some(crate::home::Fetch::Ready(resp)) = state.game_activity.as_mut() {
                            if let Some(game) = resp.game_settings.iter_mut().find(|game| game.game_id == game_id) {
                                game.show_in_status = !show;
                            }
                        }
                    }
                }
                match result {
                    Ok(()) => this.game_visibility_saved(game_id, show),
                    Err(_) => this.set_game_visibility(game_id, !show),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

// ---------------------------------------------------------------------------
// Name style page (React NameStyleSettings). Nexus-gated chips that save the choice immediately
// (no save bar), updating the shared name-style store so every name display reflects it.
// shortcut: the fancy per-style fonts (Playfair, Press Start 2P, …) are not bundled in the GPUI
// client, so chips render in Inter; the SELECTION still persists and the backend applies the font
// wherever it is available. Wire the bundled fonts when they ship with the client.
// ---------------------------------------------------------------------------

impl HomeView {
    pub(crate) fn settings_name_style_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let me_id = self.data().map(|d| d.me.id).unwrap_or(0);
        let (name, avatar) = self
            .data()
            .map(|d| {
                let me = &d.me;
                (
                    me.display_name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| me.username.clone()),
                    me.avatar_url.clone(),
                )
            })
            .unwrap_or_default();
        let sample = if name.is_empty() { "Jubbio".to_owned() } else { name };
        // Current selection from the shared store (None = default), mirroring React `user.name_style`.
        let current: Option<String> = self.stores.name_style(me_id).flatten().map(str::to_owned);

        // Live preview row: avatar + sample name + skeleton lines (React preview card).
        let avatar_el = self.avatar(avatar.as_deref(), &sample, 40.0, 15.0, cx);
        let preview = div()
            .w_full().min_w_0()
            .flex()
            .items_start()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(14.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_base())
            .child(div().flex_none().child(avatar_el))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(15.0))
                                    .line_height(px(22.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_primary())
                                    .truncate()
                                    .child(crate::name_style::name(me_id, sample.clone())),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(Theme::text_muted())
                                    .child("12:34"),
                            ),
                    )
                    .child(div().h(px(8.0)).w(relative_frac(0.8)).rounded_full().bg(alpha(Theme::surface_overlay(), 0.8)))
                    .child(div().h(px(8.0)).w(relative_frac(0.6)).rounded_full().bg(alpha(Theme::surface_overlay(), 0.6))),
            );

        // Chips: Default + each style.
        let mut chips = div().w_full().min_w_0().flex().flex_row().flex_wrap().gap(px(8.0));
        let default_selected = current.is_none();
        chips = chips.child(self.settings_name_style_chip(
            "default",
            // React shows the name itself in the interface font on the default chip (the label is only its aria-label)
            sample.clone().into_any_element(),
            default_selected,
            None,
            cx,
        ));
        for id in crate::name_style::ids() {
            let selected = current.as_deref() == Some(id);
            chips = chips.child(self.settings_name_style_chip(
                id,
                crate::name_style::styled(id, sample.clone()),
                selected,
                Some(id.to_owned()),
                cx,
            ));
        }

        let has_nexus = self.has_nexus();
        let lock = (!has_nexus).then(|| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(12.0))
                .bg(alpha(Theme::surface_base(), 0.4))
                .child(
                    div()
                        .id("name-style-unlock")
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .px(px(14.0))
                        .py(px(8.0))
                        .rounded_full()
                        .bg(Theme::accent_primary())
                        .text_size(px(11.0))
                        .line_height(px(16.5))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(Theme::on_accent_button())
                        .cursor_pointer()
                        .child(icon("icons/solar-lock-bold-duotone.svg", 12.0, Theme::on_accent_button()))
                        .child(tr("profile.unlockWithNexus"))
                        .on_click(cx.listener(|this, _, _, cx| this.open_nexus_by_user(cx))),
                )
        });

        div()
            .w_full()
            .child(crate::ui::SectionHeader::new(tr("profile.nameStyle")).icon("icons/solar-text-field-focus-bold-duotone.svg").description_opt(Some(tr("profile.nameStyleDesc")).filter(|d| !d.is_empty())).mb(12.0).desc_gap(2.0).chip("NEXUS").element())
            .child(
                div().w_full().min_w_0()
                    .relative()
                    .child(
                        div().w_full().min_w_0()
                            .when(!has_nexus, |d| d.opacity(0.6))
                            .child(preview)
                            .child(div().mt(px(12.0)).child(chips)),
                    )
                    .children(lock),
            )
            .into_any_element()
    }

    fn settings_name_style_chip(
        &self,
        id: &'static str,
        label: AnyElement,
        selected: bool,
        style: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id(SharedString::from(format!("name-style-{id}")))
            .h(px(40.0))
            .max_w(px(220.0))
            .px(px(16.0))
            .flex()
            .items_center()
            .rounded_full()
            .border_1()
            .cursor_pointer()
            .map(|el| {
                if selected {
                    el.border_color(Theme::accent_primary()).bg(Theme::accent_subtle())
                } else {
                    el.border_color(Theme::border_default())
                        .bg(alpha(Theme::surface_raised(), 0.6))
                        .hover(|s| s.bg(Theme::interactive_hover()).border_color(Theme::border_strong()))
                }
            })
            .on_click(cx.listener(move |this, _, _, cx| this.settings_set_name_style(style.clone(), cx)))
            .child(
                div()
                    .max_w(px(188.0))
                    .text_size(px(15.0))
                    .line_height(px(22.0))
                    .text_color(if selected { Theme::accent_primary_text() } else { Theme::text_primary() })
                    .truncate()
                    .child(label),
            )
            .into_any_element()
    }

    fn settings_set_name_style(&mut self, style: Option<String>, cx: &mut Context<Self>) {
        let me_id = self.data().map(|d| d.me.id).unwrap_or(0);
        if me_id == 0 || !self.has_nexus() {
            return;
        }
        let current = self.stores.name_style(me_id).flatten().map(str::to_owned);
        if current == style {
            return;
        }
        // Optimistic: update the shared store so the preview + every name display flips now.
        self.stores.set_name_style(me_id, style.clone());
        crate::name_style::set(me_id, style.as_deref());
        cx.notify();
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let style_arg = style.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::name_style::set_own(&api, style_arg.as_deref())
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(resp) => {
                        crate::name_style::set(me_id, resp.name_style.as_deref());
                        this.stores.set_name_style(me_id, resp.name_style)
                    }
                    Err(_) => {
                        // rollback, and tell the person
                        crate::name_style::set(me_id, current.as_deref());
                        this.stores.set_name_style(me_id, current);
                        this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("profile.nameStyleUpdateFailed"), "", cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

/// `relative()` fraction helper (GPUI `relative(f)` for a width fraction of the parent).
fn relative_frac(f: f32) -> gpui::DefiniteLength {
    gpui::relative(f)
}

// ---------------------------------------------------------------------------
// Profile page (React ProfileSettings).
// Ported: avatar + banner live preview (read-only), display-name and bio editors (saved via
// update_profile_json through the save bar), and the inline name-style chips.
// shortcut: avatar/banner UPLOAD (file picker + crop), the username/email change dialogs (2FA +
// OTP), custom-status editing and the Nexus profile-theme gradient are not ported — they need a
// native file picker, OTP modals and Nexus gating. The avatar/banner here are preview-only.
// ---------------------------------------------------------------------------

impl HomeView {
}

// ---------------------------------------------------------------------------
// Blocked users page (React BlockedUsersSettings).
// The blocked list is already maintained by the gateway store (`stores.blocked_users`), so this
// reads from there and unblocks via the REST endpoint; the gateway's `user_unblocked` event then
// prunes the row. Group re-entry blocks are fetched separately on the Groups tab.
// ---------------------------------------------------------------------------

impl HomeView {
    fn settings_unblock_user(&mut self, user_id: i64, cx: &mut Context<Self>) {
        let Some(state) = self.settings.as_mut() else { return };
        if state.unblocking.is_some() {
            return;
        }
        let instance = state.page_instance;
        state.unblocking = Some(user_id);
        cx.notify();
        self.run_in_background(
            move |api| crate::rest::auth::unblock_user(&api, user_id).map(|_| ()),
            move |this, _, cx| {
                if let Some(state) = this.settings.as_mut().filter(|s| s.page_instance == instance && s.unblocking == Some(user_id)) {
                    state.unblocking = None;
                    cx.notify();
                }
            },
            cx,
        );
    }
}

// ---------------------------------------------------------------------------
// Privacy page (React PrivacySettings).
// Ported: the data-privacy toggles (analytics / marketing) and the "who can DM me" selector, each
// saving the full privacy object immediately, plus a read-only 2FA status line.
// shortcut: the 2FA enable/disable + backup-codes flow, password change, Google linking, session
// management and the data-export download are not ported here (they need OTP modals, a password
// dialog and a file download). The 2FA state is shown read-only so the user still sees it.
// ---------------------------------------------------------------------------

impl HomeView {
}

// ---------------------------------------------------------------------------
// Device management page (React DeviceManagement): active sessions with "end session" + "end all".
// ---------------------------------------------------------------------------

impl HomeView {
}
