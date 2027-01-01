//! New-device warnings are scoped to both the account and the active session.
use crate::{
    app_api::AppApi,
    home::HomeView,
    i18n::tr,
    theme::{alpha, tw, Theme},
    ui::{icon, SimpleTooltip},
};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight};
use reqwest::Method;
use serde::Deserialize;
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

const PATH: &str = "/api/v1/auth/device-alerts";
type Owner = (i64, u64);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Alert {
    id: String,
    browser: String,
    os: String,
    created_at: String,
}

fn valid_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(pos, b)| {
            if matches!(pos, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

impl Alert {
    fn description(&self) -> String {
        let device = [self.browser.trim(), self.os.trim()]
            .into_iter()
            .filter(|value| !value.is_empty() && *value != "Unknown")
            .collect::<Vec<_>>()
            .join(" · ");
        let device = if device.is_empty() {
            tr("newDeviceAlert.unknown")
        } else {
            &device
        };
        let time = chrono::DateTime::parse_from_rfc3339(&self.created_at)
            .map(|at| crate::dates::date_time(&at.with_timezone(&chrono::Local), crate::dates::DateStyle::Medium))
            .unwrap_or_else(|_| crate::dates::timestamp(&self.created_at));
        format!("{device} · {time}")
    }
}

#[derive(Deserialize)]
struct Feed {
    alerts: Vec<Alert>,
}

#[derive(Deserialize)]
struct Ack {
    success: bool,
}

#[derive(Default)]
pub(crate) struct Inbox {
    owner: Option<Owner>,
    alerts: Vec<Alert>,
    seen: HashSet<String>,
    loading: bool,
    checked: bool,
    active: bool,
    saving: bool,
    failed: bool,
    next: Option<Instant>,
}

impl Inbox {
    fn bind(&mut self, owner: Owner) {
        if self.owner != Some(owner) {
            *self = Self {
                owner: Some(owner),
                ..Self::default()
            };
        }
    }

    fn accept(&mut self, owner: Owner, feed: Option<Feed>) {
        if self.owner != Some(owner) {
            return;
        }
        self.loading = false;
        self.checked = true;
        if let Some(feed) = feed {
            let previous = self.alerts.first().map(|a| a.id.as_str());
            let alerts: Vec<_> = feed
                .alerts
                .into_iter()
                .filter(|alert| valid_id(&alert.id) && !self.seen.contains(&alert.id))
                .take(20)
                .collect();
            if previous != alerts.first().map(|a| a.id.as_str()) {
                self.failed = false;
            }
            self.alerts = alerts;
        }
    }

    fn finish_ack(&mut self, owner: Owner, id: String, ok: bool) {
        if self.owner != Some(owner) {
            return;
        }
        self.saving = false;
        self.failed = !ok && self.alerts.first().is_some_and(|a| a.id == id);
        if ok {
            self.alerts.retain(|a| a.id != id);
            self.seen.insert(id);
        }
    }
}

fn get(api: AppApi) -> Result<Feed, crate::api::ApiError> {
    api.silent_json_with_timeout(Method::GET, PATH, None, Some(Duration::from_secs(10)))
}

impl HomeView {
    #[cfg(any(test, debug_assertions))]
    pub(crate) fn bench_device_alert(&mut self, failed: bool) {
        let Some(owner) = self.alert_owner() else { return };
        self.device_alerts.bind(owner);
        self.device_alerts.accept(
            owner,
            Some(Feed {
                alerts: vec![Alert {
                    id: "10000000-0000-4000-8000-000000000001".into(),
                    browser: "Jubbio Desktop".into(),
                    os: "Windows 11".into(),
                    created_at: "2026-12-31T10:30:00Z".into(),
                }],
            }),
        );
        self.device_alerts.failed = failed;
    }

    fn alert_owner(&self) -> Option<Owner> {
        self.data().map(|data| (data.me.id, self.realtime.generation))
    }

    pub(crate) fn refresh_device_alerts(&mut self, active: bool, cx: &mut Context<Self>) {
        let Some(owner) = self.alert_owner() else { return };
        self.device_alerts.bind(owner);
        let inbox = &mut self.device_alerts;
        let resumed = active && !inbox.active;
        inbox.active = active;
        if !active || inbox.loading || (!resumed && inbox.next.is_some_and(|next| next > Instant::now())) {
            return;
        }
        inbox.loading = true;
        inbox.next = Some(Instant::now() + Duration::from_secs(60));
        self.run_in_background(
            get,
            move |this, result, cx| {
                if this.alert_owner() != Some(owner) {
                    return;
                }
                this.device_alerts.accept(owner, result.ok());
                cx.notify();
            },
            cx,
        );
        // A redraw fetches the next batch only when the window is active.
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(60)).await;
            let _ = this.update(cx, |this, cx| {
                if this.alert_owner() == Some(owner) {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn acknowledge_device_alert(&mut self, owner: Owner, id: String, cx: &mut Context<Self>) {
        if self.alert_owner() != Some(owner)
            || self.device_alerts.saving
            || !valid_id(&id)
            || !self.device_alerts.alerts.first().is_some_and(|a| a.id == id)
        {
            return;
        }
        self.device_alerts.saving = true;
        self.device_alerts.failed = false;
        let path = format!("{PATH}/{id}");
        self.run_in_background(
            move |api| {
                api.silent_json_with_timeout::<Ack>(
                    Method::PATCH,
                    &path,
                    Some(&serde_json::json!({})),
                    Some(Duration::from_secs(10)),
                )
            },
            move |this, result, cx| {
                if this.alert_owner() != Some(owner) {
                    return;
                }
                this.device_alerts
                    .finish_ack(owner, id, result.is_ok_and(|ack| ack.success));
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn allow_optional_banners(&self) -> bool {
        self.alert_owner().is_none_or(|owner| {
            let inbox = &self.device_alerts;
            inbox.owner == Some(owner) && inbox.checked && inbox.alerts.is_empty()
        })
    }

    pub(crate) fn checking_device_alerts(&self) -> bool {
        self.alert_owner().is_some_and(|owner| {
            let inbox = &self.device_alerts;
            inbox.owner == Some(owner) && inbox.loading && !inbox.checked
        })
    }

    // The security notice and the optional notice share the same strip.
    // On narrow windows the action wraps below the description.
    pub(crate) fn notice_height(&self) -> f32 {
        if self.viewport_w < 640. { 106. } else { 52. }
    }

    pub(crate) fn device_alert_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let owner = self.alert_owner()?;
        if self.device_alerts.owner != Some(owner) || self.settings_open() {
            return None;
        }
        let current = self.device_alerts.alerts.first()?;
        let id = current.id.clone();
        let rtl = crate::i18n::rtl();
        let narrow = self.viewport_w < 640.;
        let ink = if Theme::is_dark() {
            tw::amber_200()
        } else {
            tw::amber_700()
        };
        let manage = div()
            .id("device-alert-manage")
            .debug_selector(|| "device-alert-session-action".into())
            .flex_none()
            .max_w_full()
            .rounded_full()
            .px(px(12.))
            .py(px(5.))
            .text_size(px(12.))
            .line_height(px(16.))
            .text_center()
            .font(crate::theme::inter(FontWeight::SEMIBOLD))
            .text_color(tw::black())
            .bg(tw::amber_400())
            .cursor_pointer()
            .hover(|d| d.bg(tw::amber_300()))
            .child(tr("newDeviceAlert.manage"))
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.alert_owner() != Some(owner) || this.settings_open() {
                    return;
                }
                this.open_settings(cx);
                this.settings_select_tab(crate::user_settings::Tab::Privacy, cx);
                if let Some(settings) = this.settings.as_mut() {
                    settings.jump_to_section = Some("session-management");
                }
            }));
        let acknowledge = div()
            .id("device-alert-read")
            .debug_selector(|| "device-alert-dismiss-action".into())
            .flex_none()
            .size(px(32.))
            .rounded(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .simple_tooltip("device-alert-dismiss-tip", tr("newDeviceAlert.dismiss"))
            .when(self.device_alerts.saving, |d| d.opacity(0.5))
            .when(!self.device_alerts.saving, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(alpha(tw::amber_500(), 0.10)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.acknowledge_device_alert(owner, id.clone(), cx);
                    }))
            })
            .child(icon("icons/lucide-x.svg", 16., alpha(ink, 0.7)));
        let details = div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .min_w_0()
            .when(narrow, |d| d.w_full())
            .when(!narrow, |d| d.flex_1())
            .child(
                div()
                    .flex()
                    .when(narrow, |d| d.flex_wrap())
                    .items_baseline()
                    .gap_x(px(8.))
                    .gap_y(px(2.))
                    .when(rtl, |d| d.flex_row_reverse())
                    .child(
                        div()
                            .flex_none()
                            .max_w_full()
                            .truncate()
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .child(tr("newDeviceAlert.title")),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .max_w_full()
                            .truncate()
                            .text_color(ink)
                            .child(current.description()),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(Theme::text_secondary())
                    .child(tr("newDeviceAlert.warning")),
            )
            .when(self.device_alerts.failed, |d| {
                d.child(
                    div()
                        .debug_selector(|| "device-alert-failed".into())
                        .mt(px(2.))
                        .text_size(px(12.))
                        .text_color(ink)
                        .child(tr("newDeviceAlert.failed")),
                )
            });
        Some(
            div()
                .debug_selector(|| "device-alert-banner".into())
                .min_h(px(self.notice_height()))
                .w_full()
                .min_w_0()
                .flex_none()
                .flex()
                .gap(px(if narrow { 10. } else { 12. }))
                .when(rtl, |d| d.flex_row_reverse())
                .when(narrow, |d| d.items_start().px(px(8.)))
                .when(!narrow, |d| d.items_center().px(px(12.)))
                .py(px(8.))
                .bg(alpha(tw::amber_500(), 0.10))
                .text_color(Theme::text_primary())
                .text_size(px(13.))
                .line_height(px(18.))
                .child(icon(crate::ui::action_icons::SECURITY_WARNING, 20., tw::amber_500()).flex_none())
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .flex()
                        .when(narrow, |d| {
                            d.flex_col()
                                .gap(px(8.))
                                .when(rtl, |d| d.items_end())
                                .when(!rtl, |d| d.items_start())
                        })
                        .when(!narrow, |d| {
                            d.gap(px(16.)).items_center().when(rtl, |d| d.flex_row_reverse())
                        })
                        .child(details)
                        .child(manage),
                )
                .child(acknowledge)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const FIRST: &str = "10000000-0000-4000-8000-000000000001";
    const SECOND: &str = "20000000-0000-4000-8000-000000000002";
    fn feed() -> Option<Feed> {
        Some(Feed {
            alerts: [FIRST, SECOND]
                .into_iter()
                .map(|id| Alert {
                    id: id.into(),
                    browser: "Jubbio Desktop".into(),
                    os: "Windows".into(),
                    created_at: "2026-12-27T17:50:23Z".into(),
                })
                .collect(),
        })
    }
    #[test]
    fn optional_promos_wait_for_first_read_and_rebind_on_session_change() {
        let mut inbox = Inbox::default();
        inbox.bind((1, 1));
        assert!(!inbox.checked);
        inbox.accept((1, 1), None);
        assert!(inbox.checked && inbox.alerts.is_empty());
        inbox.accept((1, 1), feed());
        assert!(inbox.checked && !inbox.alerts.is_empty());
        inbox.bind((1, 2));
        inbox.accept((1, 1), feed());
        assert!(!inbox.checked && inbox.alerts.is_empty());
    }

    #[test]
    fn slow_list_cannot_restore_acknowledged_device() {
        let mut inbox = Inbox::default();
        inbox.bind((1, 1));
        inbox.accept((1, 1), feed());
        inbox.finish_ack((1, 1), FIRST.into(), false);
        assert!(inbox.failed);
        inbox.accept((1, 1), None);
        assert_eq!(inbox.alerts[0].id, FIRST);
        inbox.finish_ack((1, 1), FIRST.into(), true);
        inbox.accept((1, 1), feed());
        assert_eq!(inbox.alerts.len(), 1);
        assert_eq!(inbox.alerts[0].id, SECOND);
        assert!(!inbox.failed);
    }
    #[test]
    fn switching_accounts_and_reconnecting_discard_inflight_results() {
        let mut inbox = Inbox::default();
        inbox.bind((1, 1));
        inbox.accept((1, 1), feed());
        inbox.bind((2, 2));
        inbox.accept((1, 1), feed());
        assert!(inbox.alerts.is_empty());
        inbox.bind((1, 3));
        inbox.finish_ack((1, 1), FIRST.into(), true);
        inbox.accept((1, 3), feed());
        assert_eq!(inbox.alerts.len(), 2);
        assert!(inbox.seen.is_empty());
    }
    #[test]
    fn ack_only_accepts_a_single_uuid_path_segment() {
        assert!(valid_id(FIRST));
        for value in ["", "not-a-uuid", "../devices", "10000000-0000-4000-8000-00000000000/"] {
            assert!(!valid_id(value));
        }
    }
}
