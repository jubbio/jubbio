//! The one open context menu of the window (`ui::Menu`) and who it belongs to.
use crate::app_api::Message;
use crate::home::HomeView;
use crate::ui::menu::Quick;
use crate::ui::{Menu, MenuEntry, MenuEvent};
use gpui::{prelude::*, AnyElement, Context, Entity, Pixels, Point, Window};

#[derive(Clone)]
pub enum Owner {
    BotInstall(u64, Option<Box<crate::store_oauth::installations::Options>>),
    /// The "add role" list of the member popover: guild id and the member's user id.
    PopoverRoles(String, i64),
    /// The composer's expiry (hourglass) menu.
    ComposerExpiry,
    /// A conversation card, addressed by its stable channel ID.
    DmCard(String),
    /// Server rail: guild id and its index in `HomeData::guilds`.
    Rail(String, usize),
    GuildInvite,
    MessageThread(String),
    Message(Message, Option<crate::app_api::stickers::Sticker>),
    Sticker(crate::app_api::stickers::Sticker),
    StickerPack(String),
    /// A friend (user id) of the friends page.
    Friend(i64),
    /// The DM profile panel's 3-dot "more" menu (participant user id).
    DmProfile(i64),
    /// The profile modal's 3-dot "more" menu (user id).
    ProfileModal(i64),
    /// A forum post's moderation menu (post id): right-click on a card or the detail 3-dot button.
    ForumPost(String, bool),
    /// The forum list toolbar's sort / status / layout menu.
    ForumFilter,
    /// A channel row's right-click menu: (channel id, name, channel_type).
    Channel(String, String, String),
    ChannelNotifications(String, String),
    SidebarMember(crate::members_sidebar::MemberSurface, i64, Option<String>),
    SettingsMember(String, i64),
    /// A category header's right-click menu: (category id, name).
    Category(String, String),
    ChannelSidebar,
    ChannelSidebarHeader(String, usize),
    SidebarForumThread(String, String),
    /// A folder tile of the rail: its id.
    Folder(String),
    /// The "…" key of the account-restriction page.
    Restriction,
    /// The discover filter bar's "Daha fazla" (More) overflow dropdown: picking a category that
    /// did not fit the bar. The action carries the category id (empty string = the "All" tab).
    DiscoverCategory,
    DiscoverGuild(String, String),
    /// The store filter bar's "Daha fazla" overflow dropdown: picking a content type that did not
    /// fit the bar. The action carries the content-type key.
    StoreCategory,
    Composer,
    Inbox,
    DashboardWidget(String),
    /// User settings → Server profiles: the server picker dropdown; the action carries the guild id.
    /// A voice participant tile's context menu: (user id, screen-share tile).
    VoiceTile(String, bool),
    StageMember(String, String),
    /// User-panel microphone chevron: input/output device submenus + voice settings shortcut.
    VoiceQuick,
    /// The room's "..." button: what the voice page shows.
    VoiceView,
    /// The source picker's `⋯` key: the preview-thumbnail switch.
    VoiceSharePreview,
    /// The control bar's camera chevron: device, mirror, preview, video settings.
    VoiceCamera,
    /// The control bar's stream chevron: mode, desktop audio, preview thumbnail, settings.
    VoiceStream,
    /// The control bar's split leave key: leave the call while watching a stream.
    VoiceLeave,
    /// A device row's "more" menu of the privacy page (rename / trust / remove).
    DeviceMenu,
    /// The server's fuel menu. The action is the selected placement ID.
    Fuel(String),
}

pub struct OpenMenu {
    pub(crate) menu: Entity<Menu>,
    pub(crate) owner: Owner,
}

impl HomeView {
    pub(crate) fn inbox_menu_open(&self) -> bool {
        self.open_menu.as_ref().is_some_and(|menu| matches!(menu.owner, Owner::Inbox))
    }
    pub(crate) fn rail_menu_open(&self,guild:&str)->bool {
        self.open_menu.as_ref().is_some_and(|open|matches!(&open.owner,Owner::Rail(id,_) if id==guild))
    }
    pub(crate) fn close_guild_invite_options(&mut self) {
        if self.open_menu.as_ref().is_some_and(|menu| matches!(menu.owner,Owner::GuildInvite)) { self.open_menu=None; }
    }
    pub(crate) fn refresh_rail_permissions(&mut self, cx: &mut Context<Self>) {
        if let Some((guild,menu,sidebar)) = self.open_menu.as_ref().and_then(|open| match &open.owner {
            Owner::Rail(id,_) => Some((id.clone(),open.menu.clone(),false)),
            Owner::ChannelSidebarHeader(id,_) => Some((id.clone(),open.menu.clone(),true)),
            _ => None,
        }) {
            if self.data().is_some_and(|d| d.guilds.iter().any(|g| g.id == guild)) {
                let entries = if sidebar { self.sidebar_header_menu_entries(&guild) } else { self.rail_menu_entries(&guild) };
                menu.update(cx,|menu,cx| menu.set_entries(entries,cx));
            } else { self.open_menu = None; }
        }
        cx.notify();
    }
    pub fn show_menu(
        &mut self,
        owner: Owner,
        entries: Vec<MenuEntry>,
        quick: Vec<Quick>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let restore = self.open_menu.as_ref().and_then(|open| open.menu.read(cx).restore_target()).or_else(|| window.focused(cx));
        let menu = Menu::open_with(at, entries, quick, window, cx);
        menu.update(cx, |menu, _| menu.set_rtl(crate::i18n::rtl()));
        if matches!(&owner, Owner::Sticker(_) | Owner::Message(_, Some(_))) {
            menu.update(cx, |menu,_| menu.set_width(274.0_f32.min(f32::from(window.viewport_size().width)-24.0)));
        }
        if matches!(&owner, Owner::Composer) {
            let trigger = crate::ui::anchor::bounds("composer-attach");
            menu.update(cx, |menu,_| {
                menu.set_width(288.0_f32.min(f32::from(window.viewport_size().width)-32.0));
                if let Some(trigger) = trigger { menu.place_above(trigger, 8.0, window); }
            });
        }
        if matches!(&owner, Owner::ComposerExpiry) {
            // React: `DropdownMenuContent align="end" sideOffset={8} className="min-w-44"`; the widest child is the
            // `max-w-52` note (208px) inside the `p-1` content (6px here with the panel padding).
            let trigger = crate::ui::anchor::bounds("composer-expiry-bounds");
            menu.update(cx, |menu, _| {
                menu.set_width(220.0);
                if let Some(trigger) = trigger { menu.place_above_end(trigger, 8.0, window); }
            });
        }
        if let Owner::SettingsMember(_, user) = &owner {
            // React: `DropdownMenuContent align="end" min-w-40` under the "…" trigger, sideOffset 4.
            let trigger = crate::ui::anchor::bounds(&format!("ss-member-actions-{user}"));
            menu.update(cx, |menu, _| {
                menu.set_width(160.0);
                if let Some(trigger) = trigger { menu.place_below_end(trigger, 4.0); }
            });
        }
        if matches!(&owner, Owner::Restriction) {
            // React: `DropdownMenuContent align="end" w-56` over the footer's "…" key
            let trigger = crate::ui::anchor::bounds("moderation-actions");
            menu.update(cx, |menu, _| {
                menu.set_width(224.0);
                if let Some(trigger) = trigger { menu.place_above_end(trigger, 8.0, window); }
            });
        }
        if matches!(&owner, Owner::DmCard(_) | Owner::BotInstall(..)) { menu.update(cx, |menu, _| menu.set_width(236.0)); }
        if matches!(&owner, Owner::Rail(_, _)) { menu.update(cx, |menu, _| menu.set_width(236.0)); }
        if matches!(&owner, Owner::ChannelNotifications(..)) { menu.update(cx, |menu, _| menu.set_width(232.0)); }
        if matches!(&owner, Owner::ChannelSidebarHeader(..)) { menu.update(cx, |menu, _| menu.set_width(232.0)); }
        if matches!(&owner, Owner::Channel(..) | Owner::Category(..) | Owner::ChannelSidebar) {
            menu.update(cx, |menu, _| menu.set_width(224.0));
        }
        if matches!(&owner, Owner::VoiceTile(..)) { menu.update(cx, |menu, _| menu.set_width(264.0)); }
        if matches!(&owner, Owner::VoiceQuick | Owner::VoiceView | Owner::VoiceSharePreview | Owner::VoiceCamera | Owner::VoiceStream | Owner::VoiceLeave) { menu.update(cx, |menu, _| menu.set_width(256.0)); }
        if matches!(&owner, Owner::Message(..) | Owner::Sticker(_)) {
            let width = if matches!(&owner, Owner::Message(_, None)) { 208.0 } else { 244.0 };
            menu.update(cx, |menu, _| { menu.set_width(width); menu.set_restore_target(restore.clone()); });
        }
        if matches!(&owner, Owner::StickerPack(_)) { menu.update(cx, |menu, _| menu.set_restore_target(restore)); }
        cx.subscribe_in(&menu, window, |this, menu, event: &MenuEvent, window, cx| match event {
            MenuEvent::Picked(action) => {
                if this.open_menu.as_ref().is_some_and(|open| open.menu.entity_id() == menu.entity_id()) {
                    this.menu_picked(action.to_string(), menu.clone(), window, cx);
                }
            }
            MenuEvent::Changed(action, value) => {
                if this.open_menu.as_ref().is_some_and(|open| open.menu.entity_id() == menu.entity_id()) {
                    this.menu_slider_changed(action.to_string(), *value, menu.clone(), cx);
                }
            }
            MenuEvent::Closed => {
                if !this.open_menu.as_ref().is_some_and(|open| open.menu.entity_id() == menu.entity_id()) { return; }
                this.friend_menu_closed();
                this.open_menu = None;
                cx.notify();
            }
        })
        .detach();
        self.open_menu = Some(OpenMenu { menu, owner });
        cx.notify();
    }

    fn menu_picked(&mut self, action: String, menu: Entity<Menu>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(owner) = self.open_menu.as_ref().map(|open| open.owner.clone()) else { return };
        match owner {
            Owner::BotInstall(_, data) => { if let Some(options) = data { self.bot_install_picked(*options, &action, cx); } },
            Owner::DmCard(channel) => self.dm_card_picked(channel, &action, cx),
            Owner::Rail(guild, index) => self.rail_picked(guild, index, &action, &menu, cx),
            Owner::Folder(id) => self.folder_menu_picked(id, &action, cx),
            Owner::Restriction => self.moderation_action_picked(&action, cx),
            Owner::GuildInvite => self.guild_invite_option(&action, cx),
            Owner::Sticker(item) | Owner::Message(_, Some(item)) if action == "copy-sticker" => self.copy_sticker(item, cx),
            Owner::Sticker(item) | Owner::Message(_, Some(item)) if action == "favorite-sticker" => self.favorite_sticker(item, cx),
            Owner::Sticker(_) => {}
            Owner::StickerPack(id) => {
                // The menu releases focus before the rename field requests it.
                cx.defer_in(window, move |this, window, cx| this.pack_menu_picked(&id, &action, window, cx));
            }
            Owner::MessageThread(child) => self.thread_action_picked(&child, &action, cx),
            Owner::Message(message, _) => self.message_picked(message, &action, &menu, cx),
            Owner::Friend(id) => self.friend_picked(id, &action, &menu, cx),
            Owner::DmProfile(id) => self.dm_profile_picked(id, &action, cx),
            Owner::ProfileModal(id) => self.profile_modal_picked(id, &action, cx),
            Owner::ForumPost(id, detail) => self.forum_post_picked(id, detail, &action, cx),
            Owner::ForumFilter => self.forum_filter_picked(&action, cx),
            Owner::Channel(id, name, kind) => self.channel_menu_picked(id, name, kind, &action, cx),
            Owner::ChannelNotifications(guild, channel) => self.channel_notification_picked(guild, channel, &action, cx),
            Owner::SidebarMember(_, user, guild) if action.starts_with("mention:") =>
                self.mention_sidebar_member(guild,user,&action["mention:".len()..],window,cx),
            Owner::SidebarMember(surface, user, guild) => self.sidebar_member_picked(surface, user, guild, &action, cx),
            Owner::SettingsMember(guild, user) => self.ss_member_menu_picked(&guild, user, &action, cx),
            Owner::Category(id, name) => self.category_menu_picked(id, name, &action, cx),
            Owner::ChannelSidebar => self.channel_sidebar_menu_picked(&action, cx),
            Owner::ChannelSidebarHeader(guild, index) => self.sidebar_header_picked(guild, index, &action, &menu, cx),
            Owner::SidebarForumThread(channel, post) => self.sidebar_forum_picked(channel, post, &action, &menu, cx),
            Owner::DiscoverCategory => self.discover_category_picked(&action, cx),
            Owner::DiscoverGuild(guild_id, name) => {
                if action == "discover-report" {
                    self.open_report(crate::report_dialog::ReportTarget::Guild { guild_id, name }, cx);
                }
            }
            Owner::StoreCategory => self.store_category_picked(&action, cx),
            Owner::Composer | Owner::ComposerExpiry => self.composer_attachment_picked(&action, cx),
            Owner::PopoverRoles(guild, user) => self.popover_roles_picked(guild, user, &action, cx),
            Owner::Inbox => self.inbox_menu_picked(&action,cx),
            Owner::DashboardWidget(id) => self.dashboard_widget_picked(&id,&action,cx),
            Owner::VoiceQuick => self.voice_device_menu_picked(&action, cx),
            Owner::VoiceView => self.voice_view_picked(&action, &menu, cx),
            Owner::VoiceSharePreview => self.voice_share_menu_picked(&action, &menu, cx),
            Owner::VoiceCamera => self.voice_camera_picked(&action, &menu, cx),
            Owner::VoiceStream => self.voice_stream_picked(&action, &menu, cx),
            Owner::VoiceLeave => self.voice_leave_picked(&action, cx),
            Owner::DeviceMenu => self.device_menu_picked(&action, cx),
            Owner::Fuel(guild) => self.fuel_menu_picked(&guild, action, cx),
            Owner::VoiceTile(user, screen) => self.voice_tile_picked(user, screen, &action, cx),
            Owner::StageMember(channel, user) => self.stage_member_picked(&channel, &user, &action, cx),
        }
    }

    /// A slider row of an open menu moved: only the voice tile menu has them.
    fn menu_slider_changed(&mut self, action: String, value: f32, menu: Entity<Menu>, cx: &mut Context<Self>) {
        let Some(owner) = self.open_menu.as_ref().map(|open| open.owner.clone()) else { return };
        if let Owner::VoiceTile(user, screen) = owner {
            self.voice_tile_slider(user, screen, &action, value, &menu, cx);
        }
    }

    pub(crate) fn sidebar_header_menu_is_open(&self) -> bool {
        self.open_menu.as_ref().is_some_and(|open| matches!(open.owner, Owner::ChannelSidebarHeader(..)))
    }

    pub(crate) fn channel_notification_menu(&self, channel: &str) -> Option<Entity<Menu>> {
        self.open_menu.as_ref().filter(|open| {
            matches!(&open.owner, Owner::ChannelNotifications(_, id) if id == channel)
        }).map(|open| open.menu.clone())
    }

    pub(crate) fn channel_notification_menu_entity(&self, channel: &str) -> Option<(Entity<Menu>, Option<&str>)> {
        let open = self.open_menu.as_ref()?;
        match &open.owner {
            Owner::ChannelNotifications(_, id) if id == channel => Some((open.menu.clone(), None)),
            Owner::Channel(id, _, kind) if id == channel => Some((open.menu.clone(), Some(kind.as_str()))),
            _ => None,
        }
    }

    /// The menu as a child of the window root.
    pub fn menu_element(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let actions = if self.server_settings.as_ref().is_some_and(|s| s.active == "server-tag") {
            None // The fuel dialog belongs above the tag editor.
        } else { self.guild_actions_layer(cx) };
        let transfer = self.group_transfer_dialog(cx);
        let member_edit = self.member_edit_dialog(cx);
        let sidebar_dialog = if self.server_settings.is_none() { self.channel_sidebar_dialog(cx) } else { None };
        let install_dialog = if self.server_settings.is_none() { self.app_install_dialog(cx) } else { None };
        if self.open_menu.is_none() && actions.is_none() && transfer.is_none() && member_edit.is_none() && sidebar_dialog.is_none() && install_dialog.is_none() { return None; }
        // absolute + inset_0: the dialogs inside are deferred absolute overlays sized against their
        // parent, so a plain (0-width) wrapper would collapse them to nothing.
        Some(gpui::div().absolute().inset_0().children(actions).children(transfer).children(member_edit).children(sidebar_dialog).children(install_dialog).children(self.open_menu.as_ref().map(|open| open.menu.clone())).into_any_element())
    }

    pub(crate) fn dm_card_menu_open(&self, channel: &str) -> bool {
        self.open_menu.as_ref().is_some_and(|open| matches!(&open.owner, Owner::DmCard(id) if id == channel))
    }
}
