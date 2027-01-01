use crate::{
    app_api::DMChannel,
    auth::ToastKind,
    home::HomeView,
    i18n::{format, tr},
    menus::Owner,
    rest::services::dm::notifications::{
        update_dm_notifications, DMNotificationPatch, DMNotificationSettings, DMNotificationUpdate,
    },
    theme::{alpha, Theme},
    ui::{icon, MenuEntry, SimpleTooltip},
};
use chrono::{Local, Utc};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};
use serde_json::Value;
use std::time::Duration;

pub(super) const BELL: &str = "icons/solar-bell-bold-duotone.svg";
const HEADER_BELL: &str = "icons/solar-bell-bold.svg";
const OFF: &str = "icons/solar-bell-off-bold.svg";
const AT: &str = crate::ui::action_icons::MENTION;
const CALLS_MUTED: &str = "icons/solar-call-cancel-bold.svg";
const VOLUME_CROSS: &str = "icons/solar-volume-cross-bold-duotone.svg";
const BUTTON: &str = "dm-header-notifications";
const HEADER_TOOLTIP: &str = "notifications.settings";
const DURATIONS: [(i64, &str); 5] = [
    (900, "notifications.duration15min"),
    (3600, "notifications.duration1h"),
    (28800, "notifications.duration8h"),
    (86400, "notifications.duration24h"),
    (-1, "notifications.durationIndefinite"),
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Indicator {
    Muted(i64),
    MessagesOff,
    Mentions,
    CallsMuted,
    Pinned,
}

pub(super) fn indicator(settings: DMNotificationSettings) -> Option<Indicator> {
    if settings.muted_at(Utc::now().timestamp()) {
        Some(Indicator::Muted(settings.mute_until))
    } else if settings.notification_level == 2 {
        Some(Indicator::MessagesOff)
    } else if settings.notification_level == 1 {
        Some(Indicator::Mentions)
    } else {
        settings.calls_muted.then_some(Indicator::CallsMuted)
    }
}

fn header_icon(settings: DMNotificationSettings) -> (&'static str, bool) {
    match indicator(settings) {
        Some(Indicator::Muted(_) | Indicator::MessagesOff) => (OFF, true),
        _ => (HEADER_BELL, false),
    }
}

fn mute_deadline(until: i64) -> Option<String> {
    let date = chrono::DateTime::from_timestamp(until, 0).filter(|_| until > 0)?;
    let local = crate::dates::date_time(&date.with_timezone(&Local), crate::dates::DateStyle::DayMonth);
    Some(format("notifications.mutedUntil", &[("date", &local)]))
}

impl Indicator {
    pub(super) fn render(self, channel: &str, size: f32) -> AnyElement {
        let (path, label) = match self {
            Self::Muted(_) => (OFF, "dm.conversationMuted"),
            Self::MessagesOff => (OFF, "dm.messageNotificationsOff"),
            Self::Mentions => (AT, "dm.mentionsAndRepliesTooltip"),
            Self::CallsMuted => (CALLS_MUTED, "dm.callsMuted"),
            Self::Pinned => (super::PIN_ICON, "dm.conversationPinned"),
        };
        let mut lines = vec![SharedString::from(tr(label))];
        if let Self::Muted(until) = self {
            let detail = mute_deadline(until).unwrap_or_else(|| tr("notifications.durationIndefinite").to_owned());
            lines.push(SharedString::from(detail));
        }
        let key = SharedString::from(format!("dm-status-{channel}-{label}"));
        div()
            .id(key.clone())
            .debug_selector(|| format!("dm-status-{channel}-{label}"))
            .size(px(size))
            .flex_none()
            .child(icon(path, size, alpha(Theme::text_secondary(), 0.9)))
            .simple_tooltip_at(key, lines, crate::ui::tooltip::Side::Top)
            .into_any_element()
    }
}

// Only envelope flags are recipient-specific. A raw group message can mention someone else.
pub(crate) fn direct_mention(raw: &Value, me: i64, envelope: bool) -> bool {
    let me = me.to_string();
    let mine = |value: &Value| crate::wire::id(value).as_ref() == Some(&me);
    let mentions = &raw["mentions"];
    let users = if mentions.is_array() {
        mentions
    } else {
        &mentions["users"]
    };
    (envelope && raw["has_mention"] == true)
        || mine(&raw["reply_to_author"]["id"])
        || mine(&raw["reply_to"]["author"]["id"])
        || users
            .as_array()
            .into_iter()
            .flatten()
            .any(|user| mine(&user["id"]) || mine(&user["user_id"]) || mine(user))
}

impl HomeView {
    pub(crate) fn dm_notification_settings(&self, channel: &str) -> DMNotificationSettings {
        self.dm_menu
            .notifications
            .get(channel)
            .copied()
            .or_else(|| {
                self.data()?
                    .dms
                    .iter()
                    .find(|dm| dm.channel_id == channel)?
                    .notification_settings
            })
            .unwrap_or_default()
    }

    pub(crate) fn apply_dm_notification_update(&mut self, update: DMNotificationUpdate, cx: &mut Context<Self>) {
        if !self.data().is_some_and(|data| update.valid_for(data.me.id))
            || update.notification_settings.updated_at <= self.dm_notification_settings(&update.channel_id).updated_at
        {
            return;
        }
        self.dm_menu
            .notifications
            .insert(update.channel_id, update.notification_settings);
        self.merge_dm_notifications(cx);
        cx.notify();
    }

    // Preserve the latest private settings across late REST responses, READY and re-opening a hidden DM.
    pub(crate) fn merge_dm_notifications(&mut self, cx: &mut Context<Self>) {
        let mut saved = std::mem::take(&mut self.dm_menu.notifications);
        if let Some(data) = self.data_mut() {
            for dm in &mut data.dms {
                let row = dm.notification_settings.unwrap_or_default();
                if row.updated_at > saved.get(&dm.channel_id).map_or(0, |s| s.updated_at) {
                    saved.insert(dm.channel_id.clone(), row);
                } else if let Some(newer) = saved.get(&dm.channel_id) {
                    dm.notification_settings = Some(*newer);
                }
            }
        }
        self.dm_menu.notifications = saved;
        self.invalidate_dm_sidebar(cx);
        if let Some(call) = &self.call.incoming {
            if !self
                .dm_notification_settings(&call.channel_id)
                .allows_call(Utc::now().timestamp())
            {
                self.call.dismiss_incoming();
            }
        }
        // Only one timer is needed for the whole list. Delivery always checks the current time.
        self.dm_menu.expiry = self
            .dm_menu
            .notifications
            .values()
            .any(|s| s.muted && s.mute_until > Utc::now().timestamp())
            .then(|| {
                cx.spawn(async move |this, cx| loop {
                    let now = Utc::now().timestamp_millis();
                    let Ok(Some(next)) = this.update(cx, |this, cx| {
                        this.invalidate_dm_sidebar(cx);
                        cx.notify();
                        this.dm_menu
                            .notifications
                            .values()
                            .filter(|s| s.muted)
                            .map(|s| s.mute_until.saturating_mul(1000))
                            .filter(|until| *until > now)
                            .min()
                    }) else {
                        return;
                    };
                    cx.background_executor()
                        .timer(Duration::from_millis((next - now) as u64 + 1))
                        .await;
                })
            });
    }

    pub(super) fn dm_notification_entries(&self, dm: &DMChannel) -> (Vec<MenuEntry>, MenuEntry) {
        let settings = self.dm_notification_settings(&dm.channel_id);
        let busy = self.dm_menu.saving_notifications.contains(&dm.channel_id);
        let mut choices: Vec<_> = [
            (0, "notifications.allMessages", BELL),
            (1, "dm.mentionsAndReplies", AT),
            (2, "notifications.nothing", OFF),
        ]
        .into_iter()
        .map(|(level, key, icon)| {
            MenuEntry::item(format!("dm-notify-level-{level}"), tr(key))
                .icon(icon)
                .radio(settings.notification_level == level)
                .disabled(busy)
        })
        .collect();
        if !dm.participant.as_ref().is_some_and(crate::chat::conversation_tools::bot) {
            choices.push(MenuEntry::separator());
            choices.push(
                MenuEntry::item("dm-notify-calls", tr("dm.muteCalls"))
                    .icon(CALLS_MUTED)
                    .checked(settings.calls_muted)
                    .disabled(busy),
            );
        }
        let mute = if settings.muted_at(Utc::now().timestamp()) {
            let description = mute_deadline(settings.mute_until)
                .unwrap_or_else(|| tr("notifications.mutedIndefinitely").to_owned());
            MenuEntry::item("dm-notify-unmute", tr("notifications.unmute"))
                .icon(VOLUME_CROSS)
                .description(description)
                .disabled(busy)
        } else {
            let mut durations = Vec::with_capacity(DURATIONS.len() + 1);
            for (seconds, key) in DURATIONS {
                let item = MenuEntry::item(format!("dm-notify-mute-{seconds}"), tr(key));
                if seconds == -1 {
                    durations.push(MenuEntry::separator());
                    durations.push(item.icon(VOLUME_CROSS).destructive());
                } else {
                    durations.push(item.icon("icons/solar-clock-circle-bold-duotone.svg"));
                }
            }
            MenuEntry::item("dm-mute", tr("dm.muteConversation"))
                .icon("icons/solar-volume-bold-duotone.svg")
                .disabled(busy)
                .submenu_width(208.0)
                .submenu(durations)
        };
        (choices, mute)
    }

    pub(super) fn dm_notification_picked(&mut self, dm: &DMChannel, action: &str, cx: &mut Context<Self>) {
        let Some(user) = self.data().map(|data| data.me.id) else {
            return;
        };
        let current = self.dm_notification_settings(&dm.channel_id);
        let patch = match action {
            "dm-notify-calls" if dm.participant.as_ref().is_some_and(crate::chat::conversation_tools::bot) => return,
            "dm-notify-calls" => DMNotificationPatch::CallsMuted(!current.calls_muted),
            "dm-notify-unmute" => DMNotificationPatch::MuteDurationSeconds(0),
            _ => {
                if let Some(level) = action
                    .strip_prefix("dm-notify-level-")
                    .and_then(|v| v.parse::<u8>().ok())
                {
                    if level > 2 || level == current.notification_level {
                        return;
                    }
                    DMNotificationPatch::NotificationLevel(level)
                } else if let Some(seconds) = action.strip_prefix("dm-notify-mute-").and_then(|v| v.parse().ok()) {
                    if !DURATIONS.iter().any(|(s, _)| *s == seconds) {
                        return;
                    }
                    DMNotificationPatch::MuteDurationSeconds(seconds)
                } else {
                    return;
                }
            }
        };
        let channel = dm.channel_id.clone();
        if !self.dm_menu.saving_notifications.insert(channel.clone()) {
            return;
        }
        let target = channel.clone();
        self.run_in_background(
            move |api| update_dm_notifications(&api, user, &target, patch),
            move |this, result, cx| {
                this.dm_menu.saving_notifications.remove(&channel);
                match result {
                    Ok(update) => this.apply_dm_notification_update(update, cx),
                    Err(_) => this.toast(ToastKind::Error, tr("settings.notificationsSaveError"), "", cx),
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(crate) fn dm_notification_trigger(&self, channel: String, cx: &mut Context<Self>) -> AnyElement {
        let (bell, off) = header_icon(self.dm_notification_settings(&channel));
        div()
            .id(BUTTON)
            .debug_selector(|| BUTTON.into())
            .group(BUTTON)
            .relative()
            .size(px(32.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .cursor_pointer()
            .hover(|style| style.bg(Theme::interactive_hover()))
            .simple_tooltip_at(
                BUTTON,
                [SharedString::from(tr(HEADER_TOOLTIP))],
                crate::ui::tooltip::Side::Bottom,
            )
            .child(crate::ui::anchor::surface_probe(BUTTON))
            .child(icon(
                bell,
                20.,
                if off { Theme::text_muted() } else { alpha(Theme::text_primary(), 0.8) },
            ).group_hover(BUTTON, |style| style.text_color(Theme::text_primary())))
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                let Some(dm) = this
                    .data()
                    .and_then(|d| d.dms.iter().find(|dm| dm.channel_id == channel))
                else {
                    return;
                };
                let (mut entries, mute) = this.dm_notification_entries(dm);
                entries.push(MenuEntry::separator());
                entries.push(mute);
                let at = crate::ui::anchor::bounds(BUTTON)
                    .map(|b| gpui::point(b.right() - px(236.), b.bottom() + px(8.)))
                    .unwrap_or_else(|| event.position());
                this.show_menu(Owner::DmCard(channel.clone()), entries, Vec::new(), at, window, cx);
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod notification_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn indicator_follows_web_priority_and_drops_expired_mutes() {
        let mut settings = DMNotificationSettings::default();
        assert_eq!(indicator(settings), None);
        settings.calls_muted = true;
        assert_eq!(indicator(settings), Some(Indicator::CallsMuted));
        settings.notification_level = 1;
        assert_eq!(indicator(settings), Some(Indicator::Mentions));
        settings.notification_level = 2;
        assert_eq!(indicator(settings), Some(Indicator::MessagesOff));
        settings.muted = true;
        assert_eq!(indicator(settings), Some(Indicator::Muted(0)));
        settings.mute_until = 1;
        assert_eq!(indicator(settings), Some(Indicator::MessagesOff));
    }

    #[test]
    fn dm_header_bell_and_settings_hint_do_not_change_for_call_only_or_mention_mode() {
        assert_eq!(HEADER_TOOLTIP, "notifications.settings");
        for (level, muted, calls_muted, off) in [
            (0, false, false, false), (0, false, true, false), (1, false, false, false),
            (2, false, false, true), (0, true, false, true),
        ] {
            let settings = DMNotificationSettings {
                notification_level:level, muted, calls_muted, ..Default::default()
            };
            let glyph = if off { "icons/solar-bell-off-bold.svg" } else { "icons/solar-bell-bold.svg" };
            assert_eq!(header_icon(settings), (glyph,off));
        }
    }

    #[test]
    fn a_group_mention_has_to_target_the_viewer() {
        assert!(!direct_mention(&json!({"has_mention":true, "mentions":{"users":[8]}}), 7, false));
        assert!(direct_mention(&json!({"has_mention":true}), 7, true));
        assert!(direct_mention(&json!({"mentions":{"users":[{"user_id":"7"}]}}), 7, false));
        assert!(direct_mention(&json!({"mentions":[8,"7"]}), 7, false));
        assert!(direct_mention(&json!({"reply_to":{"author":{"id":7}}}), 7, false));
        assert!(!direct_mention(&json!({"reply_to_author":{"id":"17"}}), 7, true));
    }
}
