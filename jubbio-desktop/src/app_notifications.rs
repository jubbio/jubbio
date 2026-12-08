//! React `useAppNotifications`: what applications (bots) send us, as a toast with a sound, a desktop popup while the
//! window is out of sight, and the acknowledgement that it was shown.

use crate::home::HomeView;
use crate::theme::{inter, Theme};
use gpui::{div, prelude::*, px, Context, FontWeight, SharedString};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

const REMEMBERED: usize = 1000;

#[derive(Default)]
pub(crate) struct AppNotifications {
    user: i64,
    seen: HashSet<String>,
    seen_order: VecDeque<String>,
    /// Per `application:channel`: the toast on screen and when the last desktop popup went out.
    toasts: HashMap<String, u64>,
    popups: HashMap<String, Instant>,
    synced: Option<Instant>,
}

#[derive(Debug, PartialEq)]
struct Notification {
    id: String,
    application: String,
    guild: String,
    channel: String,
    title: String,
    body: String,
}

fn millis(value: &Value) -> i64 {
    value.as_str().and_then(|text| chrono::DateTime::parse_from_rfc3339(text).ok()).map_or(0, |time| time.timestamp_millis())
}

/// Whether this one is new to us: not shown or read, a well-formed id, and not cleared in the inbox.
fn accept(raw: &Value, markers: &Value) -> Option<Notification> {
    let set = |value: &Value| value.as_str().is_some_and(|text| !text.is_empty());
    if set(&raw["displayed_at"]) || set(&raw["read_at"]) {
        return None;
    }
    let id = raw["id"].as_str().filter(|id| id.len() == 36 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f' | b'-')))?;
    let title = raw["title"].as_str()?;
    let body = raw["body"].as_str()?;
    let markers = markers.get("data").unwrap_or(markers);
    let key = format!("app:{id}");
    let marked = markers["entries"]
        .as_array()
        .and_then(|entries| entries.iter().find(|entry| entry["id"].as_str() == Some(&key)))
        .is_some_and(|entry| entry["viewed"] == true || entry["dismissed"] == true);
    let created = millis(&raw["created_at"]);
    if marked || (created > 0 && (created <= millis(&markers["viewed_before"]) || created <= millis(&markers["dismissed_before"]))) {
        return None;
    }
    let text = |key: &str| crate::wire::id(&raw[key]).unwrap_or_default();
    Some(Notification {
        id: id.to_owned(),
        application: text("application_id"),
        guild: text("guild_id"),
        channel: text("channel_id"),
        title: title.to_owned(),
        body: body.to_owned(),
    })
}

impl HomeView {
    fn app_notification_state(&mut self) -> Option<&mut AppNotifications> {
        let user = self.data()?.me.id;
        let state = &mut self.realtime.app_notifications;
        if state.user != user {
            *state = AppNotifications { user, ..Default::default() };
        }
        Some(state)
    }

    pub(crate) fn app_notification(&mut self, raw: &Value, cx: &mut Context<Self>) {
        // do not disturb
        if self.status == 2 {
            return;
        }
        let Some(item) = accept(raw, &self.inbox.markers) else { return };
        let Some(state) = self.app_notification_state() else { return };
        if !state.seen.insert(item.id.clone()) {
            return;
        }
        state.seen_order.push_back(item.id.clone());
        while state.seen_order.len() > REMEMBERED {
            if let Some(oldest) = state.seen_order.pop_front() {
                state.seen.remove(&oldest);
            }
        }
        crate::voice::sfx::notification(70.0);

        let group = format!("app:{}:{}", item.application, item.channel);
        let target = (Some(item.guild.clone()).filter(|guild| !guild.is_empty()), item.channel.clone());
        let previous = self.realtime.app_notifications.toasts.remove(&group);
        let host = self.toast_host(cx);
        let (title, body) = (SharedString::from(item.title.clone()), SharedString::from(item.body.clone()));
        let open = target.clone();
        let toast = host.update(cx, |host, cx| {
            if let Some(previous) = previous {
                host.dismiss(previous, cx);
            }
            host.push_card(
                move |_| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .text_size(px(13.0))
                                .child(div().font(inter(FontWeight::MEDIUM)).text_color(Theme::text_primary()).child(title.clone()))
                                .child(div().text_color(Theme::text_secondary()).child(body.clone())),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_size(px(12.0))
                                .font(inter(FontWeight::MEDIUM))
                                .text_color(Theme::accent_primary())
                                .child(crate::i18n::tr("linkDialog.open")),
                        )
                        .into_any_element()
                },
                Some(std::rc::Rc::new(move |_: &mut gpui::Window, cx: &mut gpui::App| {
                    crate::os::notifications::request_open(open.clone());
                    cx.refresh_windows();
                })),
                Some(Duration::from_secs(4)),
                cx,
            )
        });
        self.realtime.app_notifications.toasts.insert(group.clone(), toast);

        // only a window that cannot be seen gets a desktop popup, once per five seconds and group
        #[cfg(windows)]
        let hidden = crate::os::tray::main_window_hidden();
        #[cfg(not(windows))]
        let hidden = !self.auth.window_active;
        let popups = &mut self.realtime.app_notifications.popups;
        if hidden && popups.get(&group).is_none_or(|last| last.elapsed() > Duration::from_secs(5)) {
            if popups.len() >= REMEMBERED {
                popups.clear();
            }
            popups.insert(group, Instant::now());
            self.desktop_notification(
                jubbio_ui::DesktopNotification::new(item.title.clone(), item.body.clone(), String::new()),
                Some(target),
                cx,
            );
        }

        let ack = json!({ "id": item.id });
        self.run_in_background(
            move |api| crate::rest::hooks::use_app_notifications::acknowledge_notification(&api, Some(&ack)),
            |_, _, _| {},
            cx,
        );
    }

    /// What arrived while we were away. As in the web, only where the application platform is switched on.
    pub(crate) fn app_notifications_sync(&mut self, cx: &mut Context<Self>) {
        if !std::env::var("JUBBIO_APP_PLATFORM_ENABLED").is_ok_and(|value| value == "true") {
            return;
        }
        let Some(state) = self.app_notification_state() else { return };
        if state.synced.is_some_and(|at| at.elapsed() < Duration::from_secs(10)) {
            return;
        }
        state.synced = Some(Instant::now());
        self.run_in_background(
            |api| crate::rest::hooks::use_app_notifications::sync_inbox(&api),
            |this, result, cx| {
                let Ok(response) = result else { return };
                let rows = response
                    .data
                    .iter()
                    .filter_map(|row| serde_json::to_value(row).ok())
                    .filter(|row| row["displayed_at"].is_null())
                    .filter(|row| !row["id"].as_str().is_some_and(|id| this.realtime.app_notifications.seen.contains(id)))
                    .take(5)
                    .collect::<Vec<_>>();
                for row in rows {
                    this.app_notification(&row, cx);
                }
            },
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shown_read_cleared_and_malformed_ones_are_skipped() {
        let id = "0f8fad5b-d9cb-469f-a165-70867728950e";
        let row = json!({"id": id, "title": "t", "body": "b", "created_at": "2026-01-02T00:00:00Z"});
        assert!(accept(&row, &Value::Null).is_some());
        let mut read = row.clone();
        read["read_at"] = json!("2026-01-02T00:00:00Z");
        assert!(accept(&read, &Value::Null).is_none());
        assert!(accept(&row, &json!({"dismissed_before": "2026-02-01T00:00:00Z"})).is_none());
        assert!(accept(&row, &json!({"entries": [{"id": format!("app:{id}"), "viewed": true}]})).is_none());
        assert!(accept(&json!({"id": "1", "title": "t", "body": "b"}), &Value::Null).is_none());
    }
}
