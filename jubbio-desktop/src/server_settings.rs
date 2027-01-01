//! The server settings panel (`components/app/server/ServerSettingsPanel.tsx` +
//! `SettingPanelLayout.tsx`, and the `settings/*` tab components; Slint secondary reference).
//!
//! Opened from the server rail's right-click menu ("Sunucu Ayarları") by an owner or a member with
//! the right permission. A full-screen overlay (React `fixed inset-0 z-60`): a dimmed backdrop, a
//! `max-w-7xl` card with a header (title + ID copy + ESC/close), a 280px grouped tab nav on the
//! left, and the active tab's content on the right, with a sticky "unsaved changes" bar.
//!
//! React is the source of truth. Page-specific state and handlers live in the adjacent modules;
//! the General page uses the shared native picker/cropper and JSON or multipart saves.
use crate::home::HomeView;
use crate::input::{Edited, TextInput};
use crate::rest::guilds::GuildGeneralSettings;
use crate::theme::{alpha, tw, Theme};
use crate::ui::{icon, ConfirmDialog};
use gpui::{
    div, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString,
    Window,
};
use std::collections::HashMap;
mod general;
mod general_view;
mod bans;
mod audit;
mod audit_options;
mod audit_view;
pub(crate) mod sensitive;
mod discovery;
mod orientation;

const NAME_MAX: usize = 64;
const DESC_MAX: usize = 190;

/// One left-nav tab (React `SettingPanelTab`). `group` heads a section; `sub_items` show under the
/// active tab.
#[derive(Clone)]
pub struct Tab {
    pub id: &'static str,
    pub label: String,
    pub icon: &'static str,
    pub group: String,
    pub sub_items: Vec<(&'static str, String)>,
    pub hide_title: bool,
    /// Amber "premium" styling (Theme tab).
    pub premium: bool,
}

impl Tab {
    pub(crate) fn new(id: &'static str, label: &str, icon: &'static str, group: &str) -> Self {
        Self {
            id,
            label: label.to_owned(),
            icon,
            group: group.to_owned(),
            sub_items: Vec::new(),
            hide_title: false,
            premium: false,
        }
    }
    fn sub(mut self, items: &[(&'static str, &str)]) -> Self {
        self.sub_items = items.iter().map(|(id, label)| (*id, label.to_string())).collect();
        self
    }
    fn premium(mut self) -> Self {
        self.premium = true;
        self
    }
}

/// Loaded-once general-settings form state (React `GeneralSettings`): the editable values plus the
/// baseline they are compared against for the dirty flag.
#[derive(Clone, Default)]
pub struct GeneralForm {
    pub loaded: bool,
    pub avatar_url: Option<String>,
    pub banner_url: Option<String>,
    pub splash_url: Option<String>,
    pub discovery_splash_url: Option<String>,
    pub media: [general::MediaDraft; 4],
    pub error: Option<String>,
    pub is_public: bool,
    pub is_discoverable: bool,
    pub hide_offline: bool,
    pub notification_level: i64,
    // baseline for dirty compare
    pub base_name: String,
    pub base_desc: String,
    pub base_is_public: bool,
    pub base_is_discoverable: bool,
    pub base_hide_offline: bool,
    pub base_notification_level: i64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum UploadTarget {
    General(usize),
    RoleIcon,
}

/// Open/close + transient UI state of the server settings panel.
pub struct ServerSettingsState {
    pub instance: u64,
    pub guild_id: String,
    pub guild_name: String,
    pub guild_avatar: Option<String>,
    pub is_owner: bool,
    pub access: crate::permissions::GuildAccess,
    pub applications_open: bool,
    pub applications: Option<crate::guild_actions::applications::Applications>,
    pub active: &'static str,
    pub saving: bool,
    pub content_scroll: gpui::ScrollHandle,
    pub nav_scroll: gpui::ScrollHandle,
    /// The shared panel's shake / copy / save-bar animations.
    pub motion: jubbio_ui::setting_panel::PanelMotion,
    // General tab fields
    pub name: Entity<TextInput>,
    pub desc: Entity<TextInput>,
    pub general: GeneralForm,
    pub(crate) server_tag: Option<crate::server_tag::Editor>,
    pub general_crop: Option<crate::user_settings_profile_dialogs::CropState>,
    pub upload_picker: Option<UploadTarget>,
    pub tier_error: Option<String>,
    pub general_members: Option<(i64, i64)>,
    pub general_revision: u64,
    /// The preview aside's sticky state: height of its grid row and its eased top offset.
    pub general_row: std::rc::Rc<std::cell::Cell<f32>>,
    pub general_aside_top: std::rc::Rc<std::cell::Cell<f32>>,
    pub create_channel: Option<crate::server::sidebar::SidebarDialog>,
    /// Roles tab state (`server_settings_roles.rs`); `None` until the tab is first opened.
    pub roles: Option<crate::server_settings_roles::RolesState>,
    /// Members tab state (`server_settings_members.rs`); `None` until the tab is first opened.
    pub members: Option<crate::server_settings_members::MembersState>,
    pub bans: Option<bans::BansState>,
    pub audit: Option<audit::AuditState>,
    pub discovery: Option<discovery::DiscoveryState>,
    pub orientation: Option<orientation::OrientationState>,
    modal_background: Option<jubbio_ui::Frozen>,
    /// Invites tab state (`server_settings_invites.rs`); `None` until the tab is first opened.
    pub invites: Option<crate::server_settings_invites::InvitesState>,
    /// Community tab state (`server_settings_community.rs`); `None` until the tab is first opened.
    pub community: Option<crate::server_settings_community::CommunityState>,
    /// Emoji tab state (`server_settings_emojis.rs`); `None` until the tab is first opened.
    pub emojis: Option<crate::server_settings_emojis::EmojisState>,
    /// Partnership tab state (`server_settings_partnership.rs`); `None` until the tab is first opened.
    pub partnership: Option<crate::server_settings_partnership::PartnershipState>,
    /// Template tab state (`server_settings_template.rs`); `None` until the tab is first opened.
    pub template: Option<crate::server_settings_template::TemplateState>,
    /// Ownership tab state (`server_settings_ownership.rs`); `None` until the tab is first opened.
    pub ownership: Option<crate::server_settings_ownership::OwnershipState>,
    /// Password / Google / 2FA confirmation of "transfer ownership" and "delete server".
    pub sensitive: Option<sensitive::Sensitive>,
    /// Theme tab state (`server_settings_theme.rs`); `None` until the tab is first opened.
    pub theme: Option<crate::server_settings_theme::ThemeState>,
    /// Creator-stream tab state (`server_settings_creator.rs`); `None` until the tab is first opened.
    pub creator: Option<crate::server_settings_creator::CreatorState>,
    /// Whether this guild is a creator server (shows the creator-stream tab).
    pub is_creator: bool,
    /// Onboarding / join-method tab state (`server_settings_onboarding.rs`); `None` until first open.
    pub onboarding: Option<crate::server_settings_onboarding::OnboardingState>,
}

impl ServerSettingsState {
    fn new(
        guild_id: String,
        guild_name: String,
        guild_avatar: Option<String>,
        is_owner: bool,
        initial: &'static str,
        cx: &mut Context<HomeView>,
    ) -> Self {
        let name = cx.new(|cx| {
            TextInput::new(
                crate::i18n::tr("serverSettings.general.namePlaceholder"),
                false,
                cx,
            )
            .with_max_len(NAME_MAX)
            .with_max_bytes(NAME_MAX * 4)
            .with_placeholder_alpha(1.0)
        });
        let desc = cx.new(|cx| {
            TextInput::new(
                crate::i18n::tr("serverSettings.general.descriptionPlaceholder"),
                false,
                cx,
            )
            .with_max_len(DESC_MAX)
            .with_max_bytes(DESC_MAX * 4)
            .with_multiline()
            .with_placeholder_alpha(1.0)
        });
        cx.subscribe(&name, |this, _, _: &Edited, cx| {
            if this.server_settings.is_some() {
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&desc, |this, _, _: &Edited, cx| {
            if this.server_settings.is_some() {
                cx.notify();
            }
        })
        .detach();
        Self {
            instance: 0,
            guild_id,
            guild_name,
            guild_avatar,
            is_owner,
            access: crate::permissions::GuildAccess::default(),
            applications_open: false,
            applications: None,
            active: initial,
            saving: false,
            content_scroll: gpui::ScrollHandle::new(),
            nav_scroll: gpui::ScrollHandle::new(),
            motion: Default::default(),
            name,
            desc,
            general: GeneralForm::default(),
            server_tag: None,
            general_crop: None,
            upload_picker: None,
            tier_error: None,
            general_members: None,
            general_revision: 0,
            general_row: std::rc::Rc::new(std::cell::Cell::new(0.0)),
            general_aside_top: std::rc::Rc::new(std::cell::Cell::new(f32::NAN)),
            create_channel: None,
            roles: None,
            members: None,
            bans: None,
            audit: None,
            discovery: None,
            orientation: None,
            modal_background: None,
            invites: None,
            community: None,
            emojis: None,
            partnership: None,
            template: None,
            ownership: None,
            sensitive: None,
            theme: None,
            creator: None,
            is_creator: false,
            onboarding: None,
        }
    }

    /// React tab order, filtered using the current guild permission snapshot.
    fn tabs(&self) -> Vec<Tab> {
        let tr = crate::i18n::tr;
        let g_general = tr("serverSettings.groups.general");
        let g_members = tr("serverSettings.groups.memberManagement");
        let g_custom = tr("serverSettings.groups.customization");
        let g_access = tr("serverSettings.groups.accessDiscovery");
        let g_danger = tr("serverSettings.groups.dangerZone");

        let mut tabs = vec![
            Tab::new("general", tr("serverSettings.tabs.general"), "icons/solar-settings-bold.svg", g_general)
                .sub(&[
                    ("general-basic", tr("serverSettings.generalSub.basic")),
                    ("general-visuals", tr("serverSettings.generalSub.visuals")),
                    ("general-visibility", tr("serverSettings.generalSub.visibility")),
                ]),
            Tab { hide_title: true, ..Tab::new("server-tag", tr("serverTag.title"), "icons/solar-tag-bold-duotone.svg", g_general) },
            Tab::new("community", tr("serverSettings.tabs.community"), "icons/solar-global-bold-duotone.svg", g_general),
            Tab::new("members", tr("serverSettings.tabs.members"), "icons/solar-users-group-rounded-bold-duotone.svg", g_members),
            Tab::new("roles", tr("serverSettings.tabs.roles"), "icons/solar-shield-bold-duotone.svg", g_members),
            Tab::new("bans", tr("serverSettings.tabs.bans"), "icons/solar-forbidden-bold-duotone.svg", g_members),
            Tab::new("stickers", tr("stickers.title"), "icons/sticker.svg", g_custom),
            Tab::new("soundboard", tr("soundboard.title"), "icons/solar-soundwave-bold-duotone.svg", g_custom),
            Tab::new("emojis", tr("serverSettings.tabs.emojis"), "icons/solar-emoji-funny-circle-bold.svg", g_custom),
            Tab::new("theme", tr("serverSettings.tabs.theme"), "icons/solar-palette-bold-duotone.svg", g_custom).premium(),
            Tab::new("audit-log", tr("serverSettings.tabs.auditLog"), "icons/solar-shield-bold-duotone.svg", tr("serverSettings.groups.auditSecurity")),
            Tab::new("invites", tr("serverSettings.tabs.invites"), "icons/lucide-user-plus.svg", g_access),
            Tab::new("template", tr("serverSettings.tabs.template"), "icons/solar-layers-bold-duotone.svg", g_access),
            Tab::new("onboarding", tr("serverSettings.tabs.onboarding"), "icons/lucide-user-plus.svg", g_access),
            Tab::new("orientation", tr("serverSettings.tabs.orientation"), "icons/solar-book-bookmark-bold-duotone.svg", g_access),
            Tab::new("partnership", tr("serverSettings.tabs.partnership"), "icons/solar-users-group-rounded-bold-duotone.svg", g_access),
        ];
        if self.is_owner && self.is_creator {
            let g_creator = tr("serverSettings.groups.creatorPanel");
            tabs.push(Tab::new("creator-stream", tr("serverSettings.tabs.creatorStream"), "icons/solar-videocamera-record-bold-duotone.svg", g_creator));
        }
        if self.is_owner {
            tabs.push(Tab::new("ownership", tr("serverSettings.tabs.ownership"), "icons/solar-crown-bold-duotone.svg", g_danger));
        }
        tabs.retain(|tab| match tab.id {
            "ownership"|"template"|"partnership"|"creator-stream" => self.access.owner || self.access.owner_bypass,
            "server-tag" => self.access.has(crate::permissions::ADMINISTRATOR),
            "roles" => self.access.has(1 << 41),
            "orientation" => self.access.has(1 << 5) && self.access.has(1 << 41),
            "bans" => self.access.has(1 << 2),
            "audit-log" => self.access.has(1 << 7),
            "emojis" | "soundboard" => self.access.has(1 << 42),
            "stickers" => self.access.has(1 << 42),
            "invites" => self.access.has(1),
            "general"|"community"|"members"|"onboarding"|"theme" => self.access.has(1 << 5),
            _ => false,
        });
        tabs
    }


    /// React dirty flag for the active tab (only General is form-editable here).
    pub(crate) fn dirty(&self, cx: &Context<HomeView>) -> bool {
        if self.active != "general" || !self.general.loaded {
            return false;
        }
        let g = &self.general;
        self.name.read(cx).text() != g.base_name
            || self.desc.read(cx).text() != g.base_desc
            || g.is_public != g.base_is_public
            || g.is_discoverable != g.base_is_discoverable
            || g.hide_offline != g.base_hide_offline
            || g.notification_level != g.base_notification_level
            || g.media.iter().any(|media| media.upload.is_some() || media.removed)
    }
}

impl HomeView {
    pub(crate) fn bench_server_settings(&mut self, tab: &str, cx: &mut Context<Self>) {
        self.ss_fixture(cx);
        let state = self.server_settings.as_mut().unwrap();
        state.is_creator = true;
        let (tab, step) = match tab {
            "orientation-roles" => ("orientation", 1),
            "orientation-guide" => ("orientation", 2),
            "orientation-review" => ("orientation", 3),
            "partnership-platforms" => ("partnership", 1),
            "partnership-details" => ("partnership", 2),
            _ => (tab, 0),
        };
        let (tab, loaded) = tab.strip_suffix("-loaded").map_or((tab, false), |tab| (tab, true));
        state.active = state.tabs().into_iter().find(|item| item.id == tab).expect("invalid server benchmark tab").id;
        if tab == "orientation" {
            self.bench_orientation_step(step);
        }
        if loaded || (tab == "partnership" && step > 0) {
            self.bench_load_server_tab(tab, step, cx);
        }
    }

    /// Offline visual QA entry, used only by the explicit JUBBIO_BENCH server-settings fixture.
    pub(crate) fn ss_fixture(&mut self, cx: &mut Context<Self>) {
        let mut state = ServerSettingsState::new("qa-guild".into(), "Jubbio Tasarım".into(), None, true, "general", cx);
        state.instance = self.guild_access_sync.instance();
        state.access = crate::permissions::GuildAccess { owner: true, bits: crate::permissions::ALL, owner_bypass: false };
        apply_general(&mut state, &GuildGeneralSettings { name: "Jubbio Tasarım".into(), description: Some("Birlikte üreten, paylaşan ve öğrenen bir topluluk.".into()), is_public: true, ..Default::default() }, cx);
        state.general_members = Some((1284, 86));
        self.server_settings = Some(state);
        self.guild_rows.insert("qa-guild".into(), serde_json::json!({"id":"qa-guild","owner_id":"1","channels":[{"id":"qa-chat","name":"genel-sohbet","type":"text"},{"id":"qa-design","name":"tasarım","type":"text"},{"id":"qa-rules","name":"kurallar","type":"rules"}]}));
        self.ss_orientation_fixture();
        self.stores.guild_fuel.insert("qa-guild".into(), serde_json::json!({"boost_tier":3}));
        self.ss_bans_fixture(cx); self.ss_audit_fixture(cx); self.ss_emojis_fixture(cx);
        self.ss_roles_ensure_loaded(cx);
        if let Some(rs) = self.server_settings.as_mut().and_then(|s|s.roles.as_mut()) { rs.request = crate::navigation::next_request_epoch(); rs.roles = Some(vec![crate::server_settings_roles::Role { icon: None, id: "everyone".into(), name: "all".into(), color: 0, position: 0, permissions: 1024, hoist: false, mentionable: false, is_default: true }]); }
        self.server_settings.as_mut().unwrap().community = Some(crate::server_settings_community::CommunityState { loaded: true, error: None, text_channels: Vec::new(), rules_channel: None, is_community: false, system_channel_id: None, system_flags: 0, boost_channel_id: None, base_is_community: false, base_system_channel_id: None, base_system_flags: 0, base_boost_channel_id: None, saving: false });
    }
    /// Opens the server settings panel for `guild_id` on the General tab and loads its data.
    pub(crate) fn open_server_settings(&mut self, guild_id: String, cx: &mut Context<Self>) {
        let access = self.resolved_guild_access(&guild_id);
        if !access.can_settings() { return; }
        let (name, avatar, is_owner, is_creator) = self
            .data()
            .and_then(|data| data.guilds.iter().find(|g| g.id == guild_id))
            .map(|g| (g.name.clone(), g.avatar_url.clone(), g.is_owner == Some(true), g.is_creator == Some(true)))
            .unwrap_or_else(|| {
                (crate::i18n::tr("serverSettings.serverFallback").to_owned(), None, false, false)
            });
        let mut state = ServerSettingsState::new(guild_id.clone(), name, avatar, is_owner, "general", cx);
        state.instance = self.guild_access_sync.instance();
        state.access = access;
        state.is_owner = access.owner || access.owner_bypass;
        state.is_creator = is_creator;
        if !state.tabs().iter().any(|tab| tab.id == state.active) {
            state.active = state.tabs().first().map_or("",|tab|tab.id);
        }
        let load_general = state.active == "general";
        self.server_settings = Some(state);
        if load_general { self.load_server_settings_general(guild_id.clone(), cx); }
        self.ss_general_load_members(guild_id, cx);
        cx.notify();
    }

    pub(crate) fn close_server_settings(&mut self, cx: &mut Context<Self>) {
        if self.server_settings.is_some() {
            self.server_settings = None;
            // the stream preview of the creator tab is a native view
            crate::video::hide_stream();
            cx.notify();
        }
    }

    /// Loads the general settings (React `getGuildGeneralSettings`) in the background and fills the form.
    fn load_server_settings_general(&mut self, guild_id: String, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(instance) = self.server_settings.as_ref().filter(|s|s.guild_id==guild_id).map(|s|s.instance) else {return};
        let generation = self.realtime.generation;
        let revision = self.server_settings.as_ref().map_or(0, |s| s.general_revision);
        if let Some(state) = self.server_settings.as_mut() { state.general.error = None; }
        let task = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::guilds::get_guild_general_settings(&api, &guild_id)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if this.realtime.generation!=generation {return;}
                let Some(state) = this.server_settings.as_mut().filter(|s|s.instance==instance) else { return };
                if state.general_revision != revision { return; }
                if let Ok(data) = result {
                    apply_general(state, &data, cx);
                    cx.notify();
                } else if let Err(error) = result {
                    state.general.error = Some(error.message);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// GeneralSettings uses JSON for fields and multipart for media, like the React panel.
    pub(crate) fn save_server_settings(&mut self, cx: &mut Context<Self>) {
        self.ss_general_save(cx);
    }

    /// Reverts the General form to its baseline.
    pub(crate) fn reset_server_settings(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_mut() else { return };
        if state.active != "general" {
            return;
        }
        let base_name = state.general.base_name.clone();
        let base_desc = state.general.base_desc.clone();
        state.name.update(cx, |input, cx| input.set_text(&base_name, cx));
        state.desc.update(cx, |input, cx| input.set_text(&base_desc, cx));
        state.general.is_public = state.general.base_is_public;
        state.general.is_discoverable = state.general.base_is_discoverable;
        state.general.hide_offline = state.general.base_hide_offline;
        state.general.notification_level = state.general.base_notification_level;
        state.general.media = Default::default();
        state.general.error = None;
        state.general_crop = None;
        state.upload_picker = None;
        cx.notify();
    }

    /// True while the active tab has unsaved edits (General or Community).
    pub(crate) fn ss_any_dirty(&self, cx: &Context<Self>) -> bool {
        self.server_settings.as_ref().is_some_and(|state| self.ss_tab_dirty(state.active, cx))
    }

    fn state_is_other_tab(&self, id: &'static str) -> bool {
        self.server_settings.as_ref().is_some_and(|state| state.active != id)
    }

    pub(crate) fn select_server_tab(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if !self.server_settings.as_ref().is_some_and(|state| state.tabs().iter().any(|tab| tab.id == id)) { return; }
        // React blocks a tab switch while the current tab is dirty (shake + toast).
        if self.state_is_other_tab(id) && self.ss_block_navigation(cx) {
            return;
        }
        let Some(state) = self.server_settings.as_mut() else { return };
        if state.active != id {
            state.server_tag = None;
            state.active = id;
            state.content_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
            crate::video::hide_stream();
            cx.notify();
        }
        let load = (id=="general" && !state.general.loaded).then(||state.guild_id.clone());
        if let Some(guild)=load {self.load_server_settings_general(guild,cx);}
    }
}

/// Copies a loaded `GuildGeneralSettings` into the form state and its baseline.
fn apply_general(state: &mut ServerSettingsState, data: &GuildGeneralSettings, cx: &mut Context<HomeView>) {
    let name = decode_entities(&data.name);
    let desc = decode_entities(data.description.as_deref().unwrap_or(""));
    state.name.update(cx, |input, cx| input.set_text(&name, cx));
    state.desc.update(cx, |input, cx| input.set_text(&desc, cx));
    let level = data.default_notification_level.unwrap_or(0);
    state.guild_name = name.clone();
    state.general = GeneralForm {
        loaded: true,
        avatar_url: data.avatar_url.clone(),
        banner_url: data.banner_url.clone(),
        splash_url: data.splash_url.clone(),
        discovery_splash_url: data.discovery_splash_url.clone(),
        media: Default::default(),
        error: None,
        is_public: data.is_public,
        is_discoverable: data.is_discoverable,
        hide_offline: data.hide_offline,
        notification_level: level,
        base_name: name,
        base_desc: desc,
        base_is_public: data.is_public,
        base_is_discoverable: data.is_discoverable,
        base_hide_offline: data.hide_offline,
        base_notification_level: level,
    };
    state.guild_avatar = data.avatar_url.clone();
}

/// HTML-entity decode of what the backend escapes (React `decodeHtmlEntities`, which lets a browser parse the text): one
/// pass, so `&amp;lt;` becomes `&lt;` and not `<`; numeric entities (`&#39;`, `&#x2F;`) and the common named ones.
pub(crate) fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        match entity_at(tail) {
            Some((decoded, length)) => {
                out.push(decoded);
                rest = &tail[length..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The entity at the start of `tail` (which begins with `&`) and its length in bytes.
fn entity_at(tail: &str) -> Option<(char, usize)> {
    let end = tail.find(';').filter(|end| *end <= 10)?;
    let name = &tail[1..end];
    let decoded = if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse::<u32>().ok()?,
        };
        // a browser turns NUL and surrogates into the replacement character
        char::from_u32(code).filter(|c| *c != '\0').unwrap_or('\u{FFFD}')
    } else {
        match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            "nbsp" => '\u{a0}',
            _ => return None,
        }
    };
    Some((decoded, end + 1))
}

#[cfg(test)]
mod entity_tests {
    use super::decode_entities;

    #[test]
    fn decodes_what_the_backend_escapes() {
        assert_eq!(decode_entities("https:&#x2F;&#x2F;kick.com&#x2F;x"), "https://kick.com/x");
        assert_eq!(decode_entities("it&#39;s &amp; &lt;b&gt; &quot;q&quot;"), "it's & <b> \"q\"");
        assert_eq!(decode_entities("&#47;&#X2f;&#x1F600;"), "//\u{1F600}");
    }

    #[test]
    fn decodes_once_and_leaves_the_rest_alone() {
        assert_eq!(decode_entities("&amp;lt;"), "&lt;");
        let untouched = "a & b &c; &#; &#x; &unknown; &#99999999999; tail&";
        assert_eq!(decode_entities(untouched), untouched);
        assert_eq!(decode_entities("&#0;&#xD800;"), "\u{FFFD}\u{FFFD}");
        assert_eq!(decode_entities("ünï &#x2F; çö"), "ünï / çö");
        assert_eq!(decode_entities(""), "");
    }
}

// ---------------------------------------------------------------------------
// Rendering — the panel chrome + the active tab content.
// ---------------------------------------------------------------------------

impl HomeView {
    /// The full-screen server settings overlay, or `None` when closed.
    pub(crate) fn server_settings_layer(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let guild = self.server_settings.as_ref()?.guild_id.clone();
        let access = self.resolved_guild_access(&guild);
        if !access.can_settings() { self.server_settings = None; return None; }
        if let Some(state) = self.server_settings.as_mut() {
            state.access = access;
            state.is_owner = access.owner || access.owner_bypass;
            if !state.tabs().iter().any(|tab| tab.id == state.active) {
                state.server_tag = None;
                state.active = state.tabs().first().map_or("",|tab|tab.id);
            }
        }
        let active = self.server_settings.as_ref().map(|s| s.active).unwrap_or("general");
                let (dirty, saving) = (self.ss_tab_dirty(active, cx), self.ss_tab_saving(active));

        let (title, guild_id, guild_avatar, tabs, content_scroll, nav_scroll) = {
            let state = self.server_settings.as_ref()?;
            (
                state.guild_name.clone(),
                state.guild_id.clone(),
                state.guild_avatar.clone(),
                crate::ui::setting_panel::panel_tabs(state.tabs()),
                state.content_scroll.clone(),
                state.nav_scroll.clone(),
            )
        };
        let content = self.ss_body(window, cx);
        let theme_badge = if self.ss_theme_tier(&guild_id) {
            crate::ui::setting_panel::PanelBadge::Pill("Tier 3".to_owned())
        } else {
            crate::ui::setting_panel::PanelBadge::Lock
        };
        let tabs: Vec<_> = tabs
            .into_iter()
            .map(|mut tab| {
                if tab.id == "theme" {
                    tab.badge = theme_badge.clone();
                }
                tab
            })
            .collect();
        let initials: SharedString = title.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default().into();
        let title_icon: AnyElement = match guild_avatar.as_deref().and_then(|url| self.images.get(url, 28, cx)) {
            Some(image) => gpui::img(image).size(px(28.0)).rounded(px(8.0)).object_fit(gpui::ObjectFit::Cover).into_any_element(),
            None => div()
                .text_size(px(12.0))
                .line_height(px(16.0))
                .font(crate::theme::inter(FontWeight::BOLD))
                .text_color(Theme::text_primary())
                .child(initials)
                .into_any_element(),
        };
        let frame = self.server_settings.as_mut()?.motion.frame(dirty);
        let mut panel = crate::ui::setting_panel::SettingPanelLayout::new(crate::ui::setting_panel::labels())
            .rtl(crate::i18n::rtl())
            .title(title)
            .title_icon(title_icon)
            .entity_id(guild_id)
            .tabs(tabs)
            .active(active)
            .content(content)
            .own_scroll(active == "audit-log")
            .scroll_handles(&content_scroll, &nav_scroll)
            .dirty(dirty)
            .saving(saving)
            .motion(frame, window)
            .on_select(std::rc::Rc::new(|id, this, window, cx| {
                this.select_server_tab(id, cx);
                if this.server_settings.as_ref().is_some_and(|s| s.active == id) { this.focus_handle.focus(window); }
            }))
            .on_close(std::rc::Rc::new(|this, _, cx| this.ss_try_close(cx)))
            .on_escape(std::rc::Rc::new(|this, window, cx| {
                this.ss_escape(cx);
                this.focus_handle.focus(window);
            }))
            .on_copy(std::rc::Rc::new(|this, _, cx| {
                let Some(state) = this.server_settings.as_mut() else { return };
                let id = state.guild_id.clone();
                state.motion.copied();
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(id.clone()));
                let message = crate::i18n::format("settings.idCopied", &[("type", crate::i18n::tr("settings.entityServer"))]);
                this.toast(crate::auth::ToastKind::Success, &message, &id, cx);
                cx.notify();
            }))
            .on_save(std::rc::Rc::new(|this, _, cx| {
                if let Some(tab) = this.server_settings.as_ref().map(|s| s.active) {
                    this.ss_tab_save(tab, cx);
                }
            }))
            .on_revert(std::rc::Rc::new(|this, _, cx| {
                if let Some(tab) = this.server_settings.as_ref().map(|s| s.active) {
                    this.ss_tab_revert(tab, cx);
                }
            }));
        if let Some(confirm) = self.ss_role_confirm_delete(cx) {
            panel = panel.overlay(confirm);
        }
        if let Some(dialog) = self.ss_role_members_dialog(cx) {
            panel = panel.overlay(dialog);
        }
        if let Some(dialog) = self.ss_general_media_dialog(window, cx) {
            panel = panel.overlay(dialog);
        }
        if let Some(dialog) = self.channel_sidebar_dialog(cx) { panel = panel.overlay(dialog); }
        if let Some(dialog) = self.app_install_dialog(cx) { panel = panel.overlay(dialog); }
        let mut freeze_content = false;
        if let Some(dialog) = self.ss_members_dialog(cx) {
            panel = panel.overlay(dialog);
            freeze_content = true;
        }
        if let Some(dialog) = self.ss_bans_dialog(cx) { panel = panel.overlay(dialog); }
        if active == "server-tag" {
            if let Some(dialog) = self.guild_actions_layer(cx) { panel = panel.overlay(dialog); }
        }
        if active == "soundboard" {
            if let Some(dialog) = self.voice_sound_add_dialog(cx) { panel = panel.overlay(dialog); freeze_content = true; }
        }
        if active == "stickers" {
            if let Some(dialog) = self.sticker_dialog(true, cx) { panel = panel.overlay(dialog); }
        }
        if let Some(dialog) = self.ss_emoji_dialog(cx) {
            panel = panel.overlay(dialog);
            freeze_content = true;
        }
        if let Some(dialog) = self.ss_template_confirm(cx) { panel = panel.overlay(dialog); }
        if let Some(dialog) = self.ss_invites_dialog(cx) {
            panel = panel.overlay(dialog);
            freeze_content = true;
        }
        if let Some(dialog) = self.ss_orientation_preview(window, cx) {
            panel = panel.overlay(dialog);
            freeze_content = true;
        }
        for dialog in self.ss_orientation_dialogs(window, cx) {
            panel = panel.overlay(dialog);
            freeze_content = true;
        }
        if let Some(dialog) = self.ss_ownership_dialog(cx) { panel = panel.overlay(dialog); }
        if let Some(dialog) = self.ss_sensitive_dialog(cx) { panel = panel.overlay(dialog); }
        if self.server_settings.as_ref().is_some_and(|s| s.is_owner) {
            let row = self.ss_delete_server_row(cx);
            panel = panel.danger(crate::i18n::tr("serverSettings.groups.dangerZone").to_owned(), row);
        }
        if let Some(state) = self.server_settings.as_mut() {
            if freeze_content {
                let frozen = state.modal_background.get_or_insert_with(|| jubbio_ui::Frozen::new(cx)).clone();
                panel = panel.freeze_content(frozen);
            } else {
                state.modal_background = None;
            }
        }
        Some(panel.render(cx))
    }

    /// Width of the content column in this window. The scroll handle's bounds belong to the previous frame, so a page
    /// that picks its layout from them keeps the old one after a resize. Mirrors `SettingPanelLayout`: 16px margins,
    /// a 1px card border, navigation and a column of at most 896px with 24px padding.
    pub(crate) fn ss_content_width(&self) -> f32 {
        crate::ui::setting_panel::body_width(self.viewport_w).min(848.)
    }

    /// True (with the shared panel's shake and a warning) while the tab is saving or has unsaved edits.
    pub(crate) fn ss_block_navigation(&mut self, cx: &mut Context<Self>) -> bool {
        if self.server_settings.is_none() {
            return false;
        }
        if self.server_settings.as_mut().is_some_and(|s| s.tier_error.take().is_some()) { cx.notify(); return true; }
        if self.server_settings.as_ref().is_some_and(|s| s.create_channel.is_some()) { self.ss_close_create_channel(cx); return true; }
        if self.server_settings.as_ref().and_then(|s| s.members.as_ref()).is_some_and(|m| m.kick.is_some() || m.remove_role.is_some()) { self.ss_members_close_dialog(cx); return true; }
        let saving = self.server_settings.as_ref().is_some_and(|state| self.ss_tab_saving(state.active));
        if saving {
            return true;
        }
        if !self.ss_any_dirty(cx) {
            return false;
        }
        if let Some(state) = self.server_settings.as_mut() {
            state.motion.warn();
        }
        self.toast(crate::auth::ToastKind::Warning, &crate::i18n::tr("settings.unsavedWarning"), "", cx);
        cx.notify();
        true
    }

    fn ss_try_close(&mut self, cx: &mut Context<Self>) {
        if !self.ss_block_navigation(cx) {
            self.close_server_settings(cx);
        }
    }

    /// Esc: the innermost open thing first, the panel last.
    pub(crate) fn ss_escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self.server_settings.is_none() {
            return false;
        }
        if self.server_settings.as_ref().is_some_and(|s| s.active == "server-tag") && self.escape_tag_editor(cx) { return true; }
        if self.ss_sensitive_close(cx) { return true; }
        if self.ss_ownership_close_picker(cx) { return true; }
        if self.ss_bans_close_overlay(cx) { return true; }
        if self.server_settings.as_ref().is_some_and(|s| s.active == "soundboard") && self.close_sound_editor(cx) { return true; }
        if self.server_settings.as_ref().is_some_and(|s| s.active == "stickers") && self.close_sticker_dialog(true, cx) { return true; }
        if self.ss_emoji_close(cx) { return true; }
        if self.ss_audit_close_filter(cx) { return true; }
        if self.ss_template_close_overlay(cx) { return true; }
        if self.ss_invites_close_overlay(cx) { return true; }
        if self.ss_orientation_close_dialog(cx) { return true; }
        if self.ss_orientation_close_preview(cx) { return true; }
        if let Some(ms) = self.server_settings.as_mut().filter(|s| s.active == "members").and_then(|s| s.members.as_mut()).filter(|m| m.kick.is_none() && m.remove_role.is_none()) {
            if ms.assigner_open.take().is_some() || std::mem::take(&mut ms.assigner_bulk) || ms.more_roles.take().is_some() { cx.notify(); return true; }
            if ms.search_open {
                self.ss_member_close_search(cx); return true;
            }
        }
        if self.server_settings.as_ref().is_some_and(|s| s.general_crop.is_some()) {
            self.profile_close_dialog(cx);
            return true;
        }
        if self.server_settings.as_mut().is_some_and(|s| s.upload_picker.take().is_some()) {
            cx.notify();
            return true;
        }
        if let Some(roles) = self.server_settings.as_mut().and_then(|s| s.roles.as_mut()) {
            if roles.confirm_delete.is_some() {
                roles.confirm_delete = None;
                cx.notify();
                return true;
            }
        }
        self.ss_try_close(cx);
        true
    }

    /// Role delete confirmation dialog (React `ConfirmDialog`), rendered on top of the panel.
    fn ss_role_confirm_delete(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let role_id = self
            .server_settings
            .as_ref()
            .and_then(|s| s.roles.as_ref())
            .and_then(|r| r.confirm_delete.clone())?;
        let name = self
            .server_settings
            .as_ref()
            .and_then(|s| s.roles.as_ref())
            .and_then(|r| r.roles.as_ref())
            .and_then(|roles| roles.iter().find(|x| x.id == role_id))
            .map(|x| x.name.clone())
            .unwrap_or_default();

        let tr = crate::i18n::tr;
        let dismiss = cx.entity();
        Some(
            ConfirmDialog::new("ss-role-del", tr("roles.deleteConfirmTitle"))
                .icon("icons/solar-trash-bin-trash-bold-duotone.svg")
                .danger()
                .body(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(4.0))
                                .text_size(px(14.0))
                                .line_height(px(20.0))
                                .text_color(Theme::text_tertiary())
                                .child(div().text_color(tw::red_400()).font(crate::theme::inter(FontWeight::SEMIBOLD)).child(SharedString::from(name.clone())))
                                .child(SharedString::from(crate::i18n::format("roles.deleteConfirmDescription", &[("name", "")]).trim().to_owned())),
                        )
                        .child(
                            div()
                                .mt(px(12.0))
                                .p(px(12.0))
                                .rounded(px(8.0))
                                .border_1()
                                .border_color(alpha(tw::red_500(), 0.2))
                                .bg(alpha(tw::red_500(), 0.1))
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .line_height(px(20.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(tw::red_400())
                                        .child(tr("roles.deleteWarning")),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(4.0))
                                        .child(div().text_size(px(12.0)).line_height(px(16.0)).text_color(alpha(tw::red_400(), 0.8)).child(SharedString::from(format!("• {}", tr("roles.deleteWarningPermanent")))))
                                        .child(div().text_size(px(12.0)).line_height(px(16.0)).text_color(alpha(tw::red_400(), 0.8)).child(SharedString::from(format!("• {}", tr("roles.deleteWarningMembers")))))
                                        .child(div().text_size(px(12.0)).line_height(px(16.0)).text_color(alpha(tw::red_400(), 0.8)).child(SharedString::from(format!("• {}", tr("roles.deleteWarningPermissions")))))
                                        .child(div().text_size(px(12.0)).line_height(px(16.0)).text_color(alpha(tw::red_400(), 0.8)).child(SharedString::from(format!("• {}", tr("roles.deleteWarningChannels"))))),
                                ),
                        ),
                )
                .confirm_label(tr("roles.confirmDelete"))
                .cancel_label(tr("roles.cancel"))
                .on_dismiss(move |_, cx| {
                    dismiss.update(cx, |this, cx| {
                        if let Some(rs) = this.server_settings.as_mut().and_then(|s| s.roles.as_mut()) {
                            rs.confirm_delete = None;
                            cx.notify();
                        }
                    });
                })
                .on_cancel(cx.listener(|this, _, _, cx| {
                    if let Some(rs) = this.server_settings.as_mut().and_then(|s| s.roles.as_mut()) {
                        rs.confirm_delete = None;
                        cx.notify();
                    }
                }))
                .on_confirm(cx.listener(move |this, _, _, cx| {
                    this.ss_role_delete(role_id.clone(), cx);
                }))
                .into_any_element(),
        )
    }

    /// The body of the active tab (the shared panel supplies the title row, scrolling and the save bar).
    fn ss_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let active = self.server_settings.as_ref().map_or("", |state| state.active);
        self.ss_tab_body(active, window, cx)
    }
}

// ---------------------------------------------------------------------------
// Tab bodies.
// ---------------------------------------------------------------------------


/// A thin separator line (React `<Separator>` with `bg-surface-overlay/70`).
pub(crate) fn separator() -> AnyElement {
    crate::ui::Separator::horizontal().color(alpha(Theme::surface_overlay(), 0.7)).into_any_element()
}

/// A character counter (React `{len}/{max}`): amber past 85%, red at the cap.
pub(crate) fn counter(len: usize, max: usize) -> AnyElement {
    let color = if len >= max {
        tw::red_400()
    } else if len as f32 >= max as f32 * 0.85 {
        tw::amber_400()
    } else {
        Theme::text_muted()
    };
    div()
        .flex()
        .justify_end()
        .text_size(px(11.0))
        .text_color(color)
        .child(SharedString::from(format!("{len}/{max}")))
        .into_any_element()
}

impl HomeView {

    pub(crate) fn ss_general(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.ss_general_page(window, cx)
    }

    /// Safety fallback for a tab id with no body (should not happen — every declared tab is
    /// dispatched in `ss_content`). Keeps the panel navigable rather than panicking.
    pub(crate) fn ss_placeholder(&mut self, _id: &'static str, _cx: &mut Context<Self>) -> AnyElement {
        ss_coming_soon()
    }
}



/// Shared "this tab's full port is pending" body.
fn ss_coming_soon() -> AnyElement {
    div()
        .py(px(48.0))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.0))
        .child(icon("icons/solar-settings-bold.svg", 40.0, Theme::text_muted()))
        .child(
            div()
                .text_size(px(14.0))
                .text_color(Theme::text_muted())
                .child(SharedString::from(crate::i18n::tr("serverSettings.comingSoon"))),
        )
        .into_any_element()
}
