//! ServerButton.tsx context menu, in source order, with shared permission gates.
use super::*;
use crate::i18n::tr;

impl HomeView {
    pub(crate) fn message_developer_mode(&self) -> bool {
        self.data().is_some_and(|d| {
            d.me.settings
                .pointer("/appearance/developerMode")
                .and_then(Value::as_bool)
                == Some(true)
        })
    }
    pub fn open_rail_menu(&mut self, index: usize, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(guild) = self.guild_id(index) else { return };
        self.queue_guild_permission_refresh(&guild, cx);
        let entries = self.rail_menu_entries(&guild);
        self.show_menu(
            crate::menus::Owner::Rail(guild, index),
            entries,
            Vec::new(),
            at,
            window,
            cx,
        );
    }

    pub(crate) fn rail_menu_entries(&self, guild: &str) -> Vec<MenuEntry> {
        let access = self.resolved_guild_access(guild);
        let settings = self.stores.guild_notifications.get(guild).unwrap_or(&Value::Null);
        let default_level = self
            .data()
            .and_then(|d| d.guilds.iter().find(|g| g.id == guild))
            .and_then(|g| g.default_notification_level)
            .unwrap_or(0);
        let level = settings["notification_level"].as_i64().unwrap_or(default_level);
        let marks = self.marks_of(guild);
        let dev = self.message_developer_mode();
        let mut entries = vec![
            MenuEntry::item("mark-read", tr("server.markAsRead"))
                .icon("icons/lucide-check-check.svg")
                .disabled(!marks.unread && marks.mentions == 0),
            MenuEntry::separator(),
            MenuEntry::item("fuel", tr("fuel.title")).icon("icons/solar-gas-station-bold-duotone.svg"),
            MenuEntry::separator(),
        ];
        if access.can_invite() {
            entries.push(
                MenuEntry::item("invite", tr("server.inviteToServer"))
                    .icon("icons/solar-user-plus-bold-duotone.svg")
                    .accent(),
            );
            entries.push(MenuEntry::separator());
        }
        let mut notifications = vec![
            MenuEntry::item("level:0", tr("notifications.allMessages"))
                .icon("icons/solar-bell-bold-duotone.svg")
                .radio(level == 0)
                .keep_open(),
            MenuEntry::item("level:1", tr("notifications.onlyMentions"))
                .icon("icons/lucide-at-sign.svg")
                .radio(level == 1)
                .keep_open(),
            MenuEntry::item("level:2", tr("notifications.nothing"))
                .icon("icons/solar-bell-off-bold-duotone.svg")
                .radio(level == 2)
                .keep_open(),
            MenuEntry::separator(),
        ];
        for (field, key, default) in [
            ("suppress_everyone", "notifications.suppressAll", false),
            ("suppress_roles", "notifications.suppressRoles", false),
            ("mobile_push", "notifications.mobilePush", true),
        ] {
            notifications.push(
                MenuEntry::item(format!("toggle:{field}"), tr(key))
                    .checked(settings[field].as_bool().unwrap_or(default))
                    .keep_open(),
            );
        }
        entries.push(
            MenuEntry::item("notifications", tr("notifications.settings"))
                .icon("icons/solar-bell-bold-duotone.svg")
                .submenu(notifications)
                .submenu_width(256.0),
        );
        if settings["muted"] == true {
            entries.push(
                MenuEntry::item("unmute", tr("notifications.unmute"))
                    .description(tr("notifications.mutedIndefinitely"))
                    .icon("icons/solar-volume-cross-bold-duotone.svg"),
            );
        } else {
            let mut mute = Vec::new();
            for (minutes, key) in [
                (15, "notifications.duration15min"),
                (60, "notifications.duration1h"),
                (480, "notifications.duration8h"),
                (1440, "notifications.duration24h"),
            ] {
                mute.push(
                    MenuEntry::item(format!("mute:{minutes}"), tr(key))
                        .icon("icons/solar-clock-circle-bold-duotone.svg"),
                );
            }
            mute.push(MenuEntry::separator());
            mute.push(
                MenuEntry::item("mute:0", tr("notifications.durationIndefinite"))
                    .icon("icons/solar-volume-cross-bold-duotone.svg")
                    .destructive(),
            );
            entries.push(
                MenuEntry::item("mute", tr("notifications.muteServer"))
                    .icon("icons/solar-volume-bold-duotone.svg")
                    .submenu(mute)
                    .submenu_width(224.0),
            );
        }
        entries.push(MenuEntry::separator());
        if !access.owner {
            entries.push(
                MenuEntry::item("leave", tr("server.leaveServer"))
                    .icon("icons/solar-logout-2-bold-duotone.svg")
                    .destructive(),
            );
            if access.can_settings() || dev {
                entries.push(MenuEntry::separator());
            }
        }
        let pending = self.stores.pending_applications.get(guild).copied().unwrap_or(0);
        if access.can_applications() && pending > 0 {
            entries.push(
                MenuEntry::item("applications", tr("serverSettings.onboarding.pendingApplications"))
                    .icon("icons/solar-user-check-rounded-bold-duotone.svg")
                    .badge(if pending > 99 {
                        "99+".to_owned()
                    } else {
                        pending.to_string()
                    }),
            );
        }
        if access.can_settings() {
            entries.push(
                MenuEntry::item("server-settings", tr("server.serverSettings"))
                    .icon("icons/solar-settings-bold-duotone.svg"),
            );
        }
        if dev {
            entries
                .push(MenuEntry::item("copy-id", tr("server.copyServerId")).icon("icons/solar-copy-bold-duotone.svg"));
        }
        entries
    }

    pub(crate) fn rail_picked(
        &mut self,
        guild: String,
        _index: usize,
        action: &str,
        menu: &Entity<Menu>,
        cx: &mut Context<Self>,
    ) {
        // Re-resolve by stable ID on every action: the rail can reorder and permissions can change
        // while the menu is open. Backend authorization remains authoritative.
        if !self.data().is_some_and(|d| d.guilds.iter().any(|g| g.id == guild)) {
            return;
        }
        let access = self.resolved_guild_access(&guild);
        match action {
            "mark-read" => self.mark_server_read(guild, cx),
            "fuel" => self.open_guild_fuel(guild, cx),
            "invite" if access.can_invite() => self.open_guild_invite(guild, cx),
            "server-settings" if access.can_settings() => self.open_server_settings(guild, cx),
            "applications" if access.can_applications() => self.open_guild_applications(guild, cx),
            "leave" if !access.owner => self.confirm_leave_server(guild, cx),
            "copy-id" if self.message_developer_mode() => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(guild));
                self.toast(crate::auth::ToastKind::Success, tr("server.serverIdCopied"), "", cx);
            }
            "unmute" => self.update_notifications(guild, serde_json::json!({"muted":false}), cx),
            other => {
                let patch = if let Some(level) = other
                    .strip_prefix("level:")
                    .and_then(|v| v.parse::<i64>().ok())
                    .filter(|n| (0..=2).contains(n))
                {
                    Some(serde_json::json!({"notification_level":level}))
                } else if let Some(field) = other
                    .strip_prefix("toggle:")
                    .filter(|v| ["suppress_everyone", "suppress_roles", "mobile_push"].contains(v))
                {
                    let old = self
                        .stores
                        .guild_notifications
                        .get(&guild)
                        .and_then(|v| v[field].as_bool())
                        .unwrap_or(field == "mobile_push");
                    let mut patch = serde_json::Map::new();
                    patch.insert(field.to_owned(), Value::Bool(!old));
                    Some(Value::Object(patch))
                } else if let Some(minutes) = other
                    .strip_prefix("mute:")
                    .and_then(|v| v.parse::<i64>().ok())
                    .filter(|n| [0, 15, 60, 480, 1440].contains(n))
                {
                    Some(if minutes == 0 {
                        serde_json::json!({"muted":true})
                    } else {
                        serde_json::json!({"muted":true,"mute_until":(chrono::Utc::now()+chrono::Duration::minutes(minutes)).to_rfc3339_opts(chrono::SecondsFormat::Millis,true)})
                    })
                } else {
                    None
                };
                if let Some(patch) = patch {
                    self.update_notifications(guild.clone(), patch, cx);
                    let entries = if self.sidebar_header_menu_is_open() {
                        self.sidebar_header_menu_entries(&guild)
                    } else {
                        self.rail_menu_entries(&guild)
                    };
                    menu.update(cx, |menu, cx| menu.refresh_entries(entries, cx));
                }
            }
        }
    }
}
