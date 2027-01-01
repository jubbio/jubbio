use super::*;
use crate::i18n::{format, tr};
use crate::rest::types::unread::UpdateChannelNotificationRequest;
use chrono::{DateTime, Duration, Local, Utc};

const BELL: &str = "icons/solar-bell-bold-duotone.svg";
const BELL_OFF: &str = "icons/solar-bell-off-bold-duotone.svg";
const NOTIFICATION_BUTTON: &str = "channel-notifications-button";
const NOTIFICATION_WIDTH: f32 = 232.0;
const MUTE_DURATIONS: [(&str, &str, i64); 4] = [
    ("mute-15", "notifications.duration15min", 15),
    ("mute-60", "notifications.duration1h", 60),
    ("mute-480", "notifications.duration8h", 480),
    ("mute-1440", "notifications.duration24h", 1440),
];

fn mute_deadline(value: &Value) -> Option<DateTime<Utc>> {
    if let Some(seconds) = value.as_i64().or_else(|| value.as_str()?.parse().ok()) {
        return DateTime::from_timestamp(seconds, 0);
    }
    DateTime::parse_from_rfc3339(value.as_str()?)
        .ok()
        .map(|date| date.to_utc())
}

pub(crate) fn mute_state(row: Option<&Value>) -> (bool, Option<DateTime<Utc>>) {
    let Some(row) = row else { return (false, None) };
    let deadline = mute_deadline(&row["mute_until"]);
    let muted = row["muted"].as_bool().unwrap_or(false) && deadline.is_none_or(|deadline| deadline > Utc::now());
    (muted, deadline)
}

impl HomeView {
    pub(crate) fn open_channel_topic(&mut self, cx: &mut Context<Self>) {
        if let Some(server) = self.server.as_mut() {
            server.channel_topic_open_for.clone_from(&server.channel);
            cx.notify();
        }
    }

    pub(crate) fn channel_topic_layer(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let server = self.server.as_mut()?;
        let opened_for = server.channel_topic_open_for.as_deref()?;
        if server.channel.as_deref() != Some(opened_for) || server.orientation.is_some() {
            server.channel_topic_open_for = None;
            return None;
        }
        let Fetch::Ready(categories) = &server.channels else { return None };
        let channel_id = server.forum.as_ref().map_or(opened_for, |forum| forum.channel.as_str());
        let channel = categories
            .iter()
            .flat_map(|category| &category.channels)
            .find(|channel| channel.id == channel_id);
        let Some((channel, topic)) = channel.and_then(|channel| {
            channel.topic.as_deref().filter(|topic| !topic.trim().is_empty())
                .map(|topic| (channel, topic.replace("\r\n", "\n").replace('\r', "\n")))
        }) else {
            server.channel_topic_open_for = None;
            return None;
        };
        let title = channel.name.clone();
        let icon_path = channel_icon(channel);
        let key = format!("channel-topic-{channel_id}");
        let content = crate::chat::text::pre_line(
            self,
            cx,
            &key,
            &topic,
            crate::chat::text::Style {
                size: 14.0,
                color: Theme::text_secondary(),
                ..crate::chat::text::Style::body()
            },
            22.0,
        );
        let home = cx.weak_entity();
        Some(
            crate::ui::Dialog::new("channel-topic-dialog")
                .plain()
                .corner_radius(16.0)
                .priority(205)
                .on_dismiss(move |_, cx| {
                    let _ = home.update(cx, |this, cx| {
                        if let Some(server) = this.server.as_mut() {
                            server.channel_topic_open_for = None;
                        }
                        cx.notify();
                    });
                })
                .child(
                    div().flex().items_center().gap(px(10.0))
                        .pl(px(20.0)).pr(px(56.0)).py(px(19.0))
                        .border_b_1().border_color(Theme::border_default())
                        .child(
                            div().size(px(36.0)).flex_none().flex().items_center().justify_center()
                                .rounded(px(8.0)).bg(Theme::surface_overlay())
                                .child(crate::ui::icon(icon_path, 20.0, Theme::text_secondary())),
                        )
                        .child(
                            div().flex_1().min_w_0().truncate().text_size(px(16.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::text_primary())
                                .child(SharedString::from(title)),
                        ),
                )
                .child(
                    div().id("channel-topic-body")
                        .w_full()
                        .max_h((window.viewport_size().height - px(136.0)).clamp(px(60.0), px(360.0)))
                        .overflow_y_scroll().px(px(20.0)).py(px(16.0))
                        .child(content),
                )
                .into_any_element(),
        )
    }

    pub(crate) fn server_members_visible(&self) -> bool {
        self.server
            .as_ref()
            .is_some_and(|server| server.show_members.unwrap_or(self.viewport_w >= 1024.0)
                || self.tour_target_is(crate::app_tour::Target::Members))
    }

    pub(crate) fn channel_header_actions(
        &mut self,
        forum_index: bool,
        forum_thread: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (Some(guild), channel) = self.open_scope()? else {
            return None;
        };
        let pins = (!forum_index && self.message_channel_permission(65_536)).then(|| self.pins_trigger(cx));
        let in_app_chat = self.app_uses_floating_chat();
        let in_room_chat = in_app_chat || self.open_voice_scope().is_some();
        let search = (!forum_index && !in_room_chat).then(|| self.search_trigger(cx));
        let close = in_room_chat.then(|| Self::room_chat_close_key(in_app_chat, cx));
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(2.0))
                .flex_none()
                .children(pins)
                .child(self.channel_notification_trigger(guild, channel, cx))
                .when(!in_room_chat, |actions| actions.child(self.channel_members_trigger(forum_thread, cx)))
                .children(search)
                .children(close)
                .into_any_element(),
        )
    }

    pub(crate) fn room_chat_close_key(app: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = if app { "app-chat-close" } else { "voice-chat-close" };
        div()
            .id(id)
            .size(px(36.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.0))
            .cursor_pointer()
            .hover(|style| style.bg(Theme::interactive_hover()))
            .child(crate::ui::icon("icons/lucide-x.svg", 16.0, Theme::text_tertiary()))
            .simple_tooltip(id, tr("server.closeChat"))
            .on_click(cx.listener(move |this, _, _, cx| {
                if app {
                    this.set_app_chat_open(false, cx);
                } else {
                    this.voice.panel.chat_open = false;
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    fn channel_members_trigger(&self, disabled: bool, cx: &mut Context<Self>) -> AnyElement {
        let searching = self.search_visible();
        let open = self.server_members_visible() && !searching;
        let tip = if disabled {
            "server.memberListUnavailableInThread"
        } else if open {
            "server.hideMemberList"
        } else {
            "server.showMemberList"
        };
        div()
            .debug_selector(|| "channel-members-button".into())
            .id("channel-members-button")
            .size(px(36.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.0))
            .when(disabled, |button| button.opacity(0.5))
            .when(!disabled, |button| {
                button
                    .cursor_pointer()
                    .hover(|style| style.bg(Theme::interactive_hover()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let show = this.search_visible() || !this.server_members_visible();
                        if this.search_visible() {
                            this.close_search(cx);
                        }
                        if let Some(server) = &mut this.server {
                            server.show_members = Some(show);
                        }
                        cx.notify();
                    }))
            })
            .simple_tooltip_at(
                "channel-members-button",
                [SharedString::from(tr(tip))],
                crate::ui::tooltip::Side::Bottom,
            )
            .child(crate::ui::icon(
                "icons/solar-users-group-rounded-bold.svg",
                20.0,
                Theme::text_tertiary(),
            ))
            .into_any_element()
    }

    fn channel_notification_trigger(&self, guild: String, channel: String, cx: &mut Context<Self>) -> AnyElement {
        let open = self.channel_notification_menu(&channel).is_some();
        let (muted, _) = mute_state(self.stores.channel_notifications.get(&channel));
        div()
            .id(NOTIFICATION_BUTTON)
            .relative()
            .size(px(32.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.0))
            .cursor_pointer()
            .when(open, |button| button.bg(Theme::interactive_active()))
            .hover(|style| style.bg(Theme::interactive_hover()))
            .simple_tooltip_at(
                NOTIFICATION_BUTTON,
                [SharedString::from(tr("notifications.settings"))],
                crate::ui::tooltip::Side::Bottom,
            )
            .child(crate::ui::anchor::surface_probe(NOTIFICATION_BUTTON))
            .child(crate::ui::icon(
                if muted { BELL_OFF } else { BELL },
                20.0,
                // Same tone as the pins / members / search keys next to it.
                if muted {
                    Theme::text_muted()
                } else {
                    Theme::text_tertiary()
                },
            ))
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                let at = crate::ui::anchor::bounds(NOTIFICATION_BUTTON)
                    .map(|bounds| gpui::point(bounds.right() - px(NOTIFICATION_WIDTH), bounds.bottom() + px(8.0)))
                    .unwrap_or_else(|| event.position());
                let entries = this.channel_notification_entries(&channel);
                this.show_menu(
                    crate::menus::Owner::ChannelNotifications(guild.clone(), channel.clone()),
                    entries,
                    Vec::new(),
                    at,
                    window,
                    cx,
                );
            }))
            .into_any_element()
    }

    pub(super) fn channel_notification_entries(&self, channel: &str) -> Vec<MenuEntry> {
        let row = self.stores.channel_notifications.get(channel);
        let level = row.and_then(|row| row["notification_level"].as_i64()).unwrap_or(-1);
        let pending = self.stores.channel_notification_pending.contains(channel);
        let mut entries = vec![];
        for (value, key, icon) in [
            (
                -1,
                "notifications.inheritFromServer", "icons/solar-settings-bold-duotone.svg",
            ),
            (0, "notifications.allMessages", BELL),
            (1, "notifications.onlyMentions", crate::ui::action_icons::MENTION),
            (2, "notifications.nothing", BELL_OFF),
        ] {
            entries.push(
                MenuEntry::item(format!("level-{value}"), tr(key))
                    .icon(icon)
                    .radio(level == value)
                    .keep_open()
                    .disabled(pending),
            );
        }
        entries.push(MenuEntry::separator());
        let (muted, deadline) = mute_state(row);
        if muted {
            let description = match deadline {
                Some(date) => format(
                    "notifications.mutedUntil",
                    &[("date", &crate::dates::date_time(&date.with_timezone(&Local), crate::dates::DateStyle::DayMonth))],
                ),
                None => tr("notifications.mutedIndefinitely").to_owned(),
            };
            entries.push(
                MenuEntry::item("unmute", tr("server.unmuteChannel"))
                    .icon("icons/solar-volume-cross-bold-duotone.svg")
                    .description(description)
                    .disabled(pending),
            );
        } else {
            let mut durations: Vec<_> = MUTE_DURATIONS
                .iter()
                .map(|(action, key, _)| MenuEntry::item(*action, tr(key)).icon("icons/solar-clock-circle-bold-duotone.svg"))
                .collect();
            durations.push(MenuEntry::separator());
            durations.push(
                MenuEntry::item("mute-indefinitely", tr("notifications.durationIndefinite"))
                    .icon("icons/solar-volume-cross-bold-duotone.svg")
                    .destructive(),
            );
            entries.push(
                MenuEntry::item("mute", tr("server.muteChannel"))
                    .icon("icons/solar-volume-bold-duotone.svg")
                    .disabled(pending)
                    .submenu_width(208.0)
                    .submenu(durations),
            );
        }
        entries
    }

    fn refresh_channel_notification_menu(&mut self, channel: &str, cx: &mut Context<Self>) {
        if let Some((menu, kind)) = self.channel_notification_menu_entity(channel) {
            let entries = if let Some(kind) = kind {
                self.channel_sidebar_menu_entries(channel, kind)
            } else {
                self.channel_notification_entries(channel)
            };
            menu.update(cx, |menu, cx| menu.set_entries(entries, cx));
        }
        cx.notify();
    }

    pub(crate) fn channel_notification_picked(
        &mut self,
        guild: String,
        channel: String,
        action: &str,
        cx: &mut Context<Self>,
    ) {
        if self.channel_sidebar_guild().as_deref() != Some(guild.as_str()) {
            return;
        }
        let previous = self.stores.channel_notifications.get(&channel).cloned();
        let mut optimistic = previous
            .clone()
            .unwrap_or_else(|| serde_json::json!({ "channel_id": channel }));
        let request = if let Some(level) = action
            .strip_prefix("level-")
            .and_then(|value| value.parse::<i64>().ok())
        {
            if optimistic["notification_level"].as_i64().unwrap_or(-1) == level {
                return;
            }
            optimistic["notification_level"] = level.into();
            UpdateChannelNotificationRequest {
                notification_level: Some(level),
                ..Default::default()
            }
        } else {
            let (muted, deadline) = match action {
                "unmute" => (false, None),
                "mute-indefinitely" => (true, None),
                _ => {
                    let Some((_, _, minutes)) = MUTE_DURATIONS.iter().find(|(key, _, _)| *key == action) else {
                        return;
                    };
                    (true, Some(Utc::now() + Duration::minutes(*minutes)))
                }
            };
            optimistic["muted"] = muted.into();
            optimistic["mute_until"] = deadline.map(|date| date.timestamp()).into();
            UpdateChannelNotificationRequest {
                muted: Some(muted),
                mute_until: deadline.map(|date| date.to_rfc3339()),
                ..Default::default()
            }
        };
        if !self.stores.channel_notification_pending.insert(channel.clone()) {
            return;
        }
        self.stores
            .channel_notifications
            .insert(channel.clone(), optimistic.clone());
        self.refresh_channel_notification_menu(&channel, cx);
        let target = channel.clone();
        self.run_in_background(
            move |api| crate::rest::unread::update_channel_notification_settings(&api, &guild, &target, &request),
            move |this, result, cx| {
                this.stores.channel_notification_pending.remove(&channel);
                if this.stores.channel_notifications.get(&channel) == Some(&optimistic) {
                    let next = match result {
                        Ok(row) => Some(serde_json::json!({
                            "channel_id": channel,
                            "notification_level": row.notification_level,
                            "muted": row.muted,
                            "mute_until": row.mute_until,
                        })),
                        Err(_) => previous,
                    };
                    if let Some(next) = next {
                        this.stores.channel_notifications.insert(channel.clone(), next);
                    } else {
                        this.stores.channel_notifications.remove(&channel);
                    }
                }
                this.refresh_channel_notification_menu(&channel, cx);
            },
            cx,
        );
    }
}
