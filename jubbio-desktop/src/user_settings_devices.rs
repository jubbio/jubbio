//! The session management section of the Privacy page (React `DeviceManagement.tsx`): the session statistics,
//! the device list with its sessions, "end all sessions" and the confirmation dialogs. Texts are the web's
//! `devices` namespace.
use super::*;
use crate::input::TextInput;
use crate::rest::devices::{Device, ItemDeviceType};
use crate::rest::sessions::{Session, SessionLimit, SessionSessionType, SessionStats};
use crate::theme::tw;
use crate::ui::{ConfirmDialog, MenuEntry, Separator};
use gpui::{Entity, FontWeight, IntoElement as _};

/// What the open confirmation dialog is about.
#[derive(Clone)]
pub enum DeviceConfirm {
    RemoveDevice(Device),
    EndSession(Session),
    EndAll,
}

/// Everything the section keeps: the fetched lists and the dialogs.
#[derive(Default)]
pub struct DevicesState {
    pub devices: Option<crate::home::Fetch<Vec<Device>>>,
    pub stats: Option<SessionStats>,
    pub limit: Option<SessionLimit>,
    /// The device being renamed and its text field.
    pub renaming: Option<(String, Entity<TextInput>)>,
    pub confirm: Option<DeviceConfirm>,
    pub busy: bool,
    /// The device the open menu belongs to.
    pub menu_target: Option<Device>,
    /// The scroll position of each device's session list (a device can hold hundreds of sessions).
    pub session_scrolls: std::collections::HashMap<String, gpui::UniformListScrollHandle>,
}

/// The scrollbar id of a device's session list; scrollbars need a `'static` id, so each is made once and kept.
fn scrollbar_id_for(device: &str) -> &'static str {
    thread_local! {
        static IDS: std::cell::RefCell<std::collections::HashMap<String, &'static str>> = Default::default();
    }
    IDS.with(|ids| {
        *ids.borrow_mut()
            .entry(device.to_owned())
            .or_insert_with(|| Box::leak(format!("device-sessions-scrollbar-{device}").into_boxed_str()))
    })
}

fn t(key: &'static str) -> SharedString {
    SharedString::from(crate::i18n::tr(key).to_owned())
}

fn date(value: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|time| crate::dates::date(&time.with_timezone(&chrono::Local), crate::dates::DateStyle::Short))
        .unwrap_or_default()
}


impl HomeView {
    /// Fetches the devices and the two statistics (React `fetchDevices` / `fetchAnalytics`).
    pub(super) fn settings_fetch_devices(&mut self, session: crate::C, epoch: u64, cx: &mut Context<Self>) {
        if let Some(state) = self.settings.as_mut() {
            state.devices.devices = Some(crate::home::Fetch::Loading);
        }
        let devices = {
            let session = session.clone();
            cx.background_spawn(async move {
                let api = crate::app_api::AppApi::for_session(session, 0)?;
                crate::rest::devices::get_devices(&api).map(|response| response.devices)
            })
        };
        let analytics = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0).ok()?;
            Some((crate::rest::sessions::get_session_stats(&api).ok(), crate::rest::sessions::get_session_limit(&api).ok()))
        });
        cx.spawn(async move |this, cx| {
            let devices = devices.await;
            let analytics = analytics.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.settings.as_mut() {
                    if state.fetch_epoch != epoch {
                        return;
                    }
                    state.devices.devices = Some(match devices {
                        Ok(list) => crate::home::Fetch::Ready(list),
                        Err(error) => crate::home::Fetch::Failed(error.message),
                    });
                    if let Some((stats, limit)) = analytics {
                        state.devices.stats = stats;
                        state.devices.limit = limit;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn devices_mut(&mut self) -> Option<&mut DevicesState> {
        self.settings.as_mut().map(|state| &mut state.devices)
    }

    fn device_start_rename(&mut self, device: &Device, cx: &mut Context<Self>) {
        let name = device.name.clone();
        let input = cx.new(|cx| {
            let mut input = TextInput::new(SharedString::default(), false, cx);
            input.set_text(&name, cx);
            input
        });
        let id = device.id.clone();
        if let Some(state) = self.devices_mut() {
            state.renaming = Some((id, input));
        }
        cx.notify();
    }

    fn device_save_rename(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.settings.as_ref() else { return };
        let Some((id, input)) = state.devices.renaming.clone() else { return };
        let name = input.read(cx).text().trim().to_owned();
        if name.is_empty() || state.devices.busy {
            return;
        }
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        if let Some(state) = self.devices_mut() {
            state.busy = true;
        }
        cx.notify();
        let (request_id, request_name) = (id.clone(), name.clone());
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::devices::update_device_name(&api, &request_id, &request_name).map(|_| ())
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.devices_mut() {
                    state.busy = false;
                    if result.is_ok() {
                        if let Some(crate::home::Fetch::Ready(list)) = state.devices.as_mut() {
                            if let Some(device) = list.iter_mut().find(|device| device.id == id) {
                                device.name = name;
                            }
                        }
                        state.renaming = None;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn device_toggle_trust(&mut self, device: &Device, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let (id, trusted) = (device.id.clone(), !device.is_trusted);
        let request_id = id.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::devices::update_device_trust(&api, &request_id, trusted).map(|_| ())
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if result.is_ok() {
                    if let Some(state) = this.devices_mut() {
                        if let Some(crate::home::Fetch::Ready(list)) = state.devices.as_mut() {
                            if let Some(device) = list.iter_mut().find(|device| device.id == id) {
                                device.is_trusted = trusted;
                            }
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The confirmation dialog's confirm button.
    fn device_confirmed(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.settings.as_ref() else { return };
        let Some(confirm) = state.devices.confirm.clone() else { return };
        if state.devices.busy {
            return;
        }
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        if let Some(state) = self.devices_mut() {
            state.busy = true;
        }
        cx.notify();
        let request = confirm.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            match request {
                DeviceConfirm::RemoveDevice(device) => crate::rest::devices::remove_device(&api, &device.id).map(|_| ()),
                DeviceConfirm::EndSession(session) => crate::rest::sessions::end_session(&api, &session.id),
                DeviceConfirm::EndAll => crate::rest::sessions::end_all_sessions(&api).map(|_| ()),
            }
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let ok = result.is_ok();
                if let Some(state) = this.devices_mut() {
                    state.busy = false;
                    state.confirm = None;
                }
                if !ok {
                    cx.notify();
                    return;
                }
                match confirm {
                    DeviceConfirm::RemoveDevice(device) => {
                        if let Some(state) = this.settings.as_mut() {
                            if let Some(crate::home::Fetch::Ready(list)) = state.devices.devices.as_mut() {
                                list.retain(|item| item.id != device.id);
                            }
                            if let Some(crate::home::Fetch::Ready(list)) = state.sessions.as_mut() {
                                list.retain(|session| session.device_id != device.id);
                            }
                        }
                    }
                    DeviceConfirm::EndSession(ended) => {
                        if let Some(state) = this.settings.as_mut() {
                            if let Some(crate::home::Fetch::Ready(list)) = state.sessions.as_mut() {
                                list.retain(|session| session.id != ended.id);
                            }
                        }
                        // the statistics changed with it
                        if let (Some(session), Some(epoch)) = (this.data().map(|data| data.session.clone()), this.settings.as_ref().map(|state| state.fetch_epoch)) {
                            this.settings_fetch_devices(session, epoch, cx);
                        }
                    }
                    DeviceConfirm::EndAll => {
                        // every session is gone, this one included: back to the sign-in screen
                        this.settings = None;
                        this.sign_out(cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn settings_device_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(state) = self.settings.as_ref() else { return div().into_any_element() };
        let devices = match state.devices.devices.as_ref() {
            Some(crate::home::Fetch::Ready(list)) => Some(crate::home::Fetch::Ready(list.clone())),
            Some(crate::home::Fetch::Failed(error)) => Some(crate::home::Fetch::Failed(error.clone())),
            Some(crate::home::Fetch::Loading) => Some(crate::home::Fetch::Loading),
            None => None,
        };
        let stats = state.devices.stats.clone();
        let limit = state.devices.limit.clone();
        let sessions: Vec<Session> = match state.sessions.as_ref() {
            Some(crate::home::Fetch::Ready(list)) => list.clone(),
            _ => Vec::new(),
        };
        let renaming = state.devices.renaming.clone();
        let busy = state.devices.busy;
        let confirm = state.devices.confirm.clone();
        let current = crate::store::installation_id().map(str::to_owned);

        let mut page = div().flex().flex_col().gap(px(32.0));
        if stats.is_some() || limit.is_some() {
            let block = super::page::cull(window, cx, "device-stats");
            let stats = block.visible.then(|| self.device_stats(stats.as_ref(), limit.as_ref()));
            page = page.child(block.wrap(stats)).child(Separator::horizontal().color(alpha(Theme::surface_overlay(), 0.7)));
        }
        page = page.child(self.device_list(devices, &sessions, renaming, busy, current, window, cx));
        if let Some(confirm) = confirm {
            page = page.child(self.device_confirm_dialog(confirm, busy, cx));
        }
        page.into_any_element()
    }

    fn device_stats(&self, stats: Option<&SessionStats>, limit: Option<&SessionLimit>) -> AnyElement {
        let card = |label: &'static str, value: String, ink: gpui::Rgba| {
            div()
                .flex_1()
                .min_w(px(120.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(alpha(Theme::surface_overlay(), 0.4))
                .p(px(12.0))
                .child(
                    div()
                        .text_size(px(11.0))
                        .line_height(px(16.5))
                        .text_color(Theme::text_muted())
                        .child(SharedString::from(crate::i18n::tr(label).to_uppercase())),
                )
                .child(
                    div()
                        .mt(px(4.0))
                        .text_size(px(24.0))
                        .line_height(px(32.0))
                        .font(crate::theme::inter(FontWeight::BOLD))
                        .text_color(ink)
                        .child(SharedString::from(value)),
                )
        };
        let mut row = div().flex().flex_wrap().gap(px(12.0));
        if let Some(stats) = stats {
            row = row
                .child(card("devices.totalSessions", stats.total_sessions.to_string(), Theme::text_secondary()))
                .child(card("devices.activeStat", stats.active_sessions.to_string(), tw::green_500()))
                .child(card("devices.last24h", stats.sessions_last_24h.to_string(), tw::blue_400()));
        }
        if let Some(limit) = limit {
            let usage = limit.usage_percentage.unwrap_or(0.0).clamp(0.0, 100.0) as f32;
            row = row.child(
                card("devices.sessionLimit", format!("{}/{}", limit.current_sessions, limit.max_sessions), Theme::text_secondary()).child(
                    div().mt(px(8.0)).h(px(6.0)).rounded_full().bg(alpha(Theme::surface_inset(), 0.5)).overflow_hidden().child(
                        div().h_full().w(gpui::relative(usage / 100.0)).rounded_full().bg(Theme::accent_primary()),
                    ),
                ),
            );
        }
        div()
            .child(crate::ui::SectionHeader::new(t("devices.sessionStats")).icon("icons/lucide-activity.svg").description_opt(None::<&str>).mb(24.0).element())
            .child(row)
            .into_any_element()
    }

    fn device_list(
        &mut self,
        devices: Option<crate::home::Fetch<Vec<Device>>>,
        sessions: &[Session],
        renaming: Option<(String, Entity<TextInput>)>,
        busy: bool,
        current: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scroll = self.settings.as_ref().map(|state| state.content_scroll.clone()).unwrap_or_default();
        let list: Vec<Device> = match &devices {
            Some(crate::home::Fetch::Ready(list)) => list.clone(),
            _ => Vec::new(),
        };
        let loading = !matches!(devices, Some(crate::home::Fetch::Ready(_)) | Some(crate::home::Fetch::Failed(_)));
        let head = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(12.0))
            .border_b_1()
            .border_color(Theme::border_default())
            .child(
                div()
                    .size(px(32.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.0))
                    .bg(alpha(Theme::surface_overlay(), 0.7))
                    .child(icon("icons/lucide-monitor.svg", 16.0, Theme::text_secondary())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(15.0))
                            .line_height(px(22.5))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .child(t("devices.activeDevices")),
                    )
                    .child(
                        div()
                            .mt(px(2.0))
                            .text_size(px(13.0))
                            .line_height(px(19.5))
                            .text_color(Theme::text_tertiary())
                            .child(SharedString::from(crate::i18n::format("devices.devicesConnected", &[("count", &list.len().to_string())]))),
                    ),
            );
        let mut card = div().w_full().rounded(px(12.0)).border_1().border_color(Theme::border_default()).bg(alpha(Theme::surface_overlay(), 0.4)).child(head);
        if loading {
            // three pulsing placeholders
            for index in 0..3 {
                if index > 0 {
                    card = card.child(div().h(px(1.0)).bg(Theme::border_default()));
                }
                let bar = |width: f32, height: f32| div().w(px(width)).h(px(height)).rounded(px(4.0)).bg(alpha(Theme::surface_inset(), 0.5));
                card = card.child(
                    div()
                        .px(px(16.0))
                        .py(px(12.0))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(div().size(px(40.0)).rounded(px(8.0)).bg(alpha(Theme::surface_inset(), 0.5)))
                        .child(div().flex().flex_col().gap(px(8.0)).child(bar(128.0, 16.0)).child(bar(96.0, 12.0))),
                );
            }
        } else if list.is_empty() {
            card = card.child(
                div()
                    .py(px(32.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.0))
                    .child(icon("icons/lucide-monitor.svg", 32.0, alpha(Theme::text_tertiary(), 0.5)))
                    .child(div().text_size(px(14.0)).text_color(Theme::text_tertiary()).child(t("devices.noDevicesFound"))),
            );
        } else {
            for (index, device) in list.iter().enumerate() {
                if index > 0 {
                    card = card.child(div().h(px(1.0)).bg(Theme::border_default()));
                }
                let is_current = current.as_deref() == Some(device.id.as_str());
                let device_sessions: Vec<&Session> = sessions.iter().filter(|session| session.device_id == device.id).collect();
                let rename = renaming.as_ref().filter(|(id, _)| *id == device.id).map(|(_, input)| input.clone());
                let block = super::cull::probe(window, cx, &scroll, SharedString::from(format!("device-cull-{}", device.id)));
                let body = block.visible.then(|| self.device_row(device, &device_sessions, rename, busy, is_current, cx));
                card = card.child(block.wrap(body));
            }
        }
        let dark = Theme::is_dark();
        let end_all = (!sessions.is_empty()).then(|| {
            div().mt(px(12.0)).w_full().rounded(px(12.0)).overflow_hidden().border_1()
                .border_color(if dark { alpha(tw::red_800(), 0.5) } else { alpha(tw::red_500(), 0.2) })
                .bg(if dark { alpha(tw::red_900(), 0.2) } else { alpha(tw::red_500(), 0.1) })
                .child(
                    div()
                        .id("devices-end-all")
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .px(px(16.0))
                        .py(px(12.0))
                        .cursor_pointer()
                        .hover(|style| style.bg(alpha(tw::red_500(), 0.15)))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(state) = this.devices_mut() {
                                state.confirm = Some(DeviceConfirm::EndAll);
                            }
                            cx.notify();
                        }))
                        .child(
                            div()
                                .size(px(32.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(8.0))
                                .bg(alpha(tw::red_500(), if dark { 0.2 } else { 0.15 }))
                                .child(icon("icons/lucide-log-out.svg", 16.0, if dark { tw::red_400() } else { tw::red_500() })),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .line_height(px(22.5))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(if dark { tw::red_200() } else { tw::red_700() })
                                        .child(t("devices.endAllSessions")),
                                )
                                .child(
                                    div()
                                        .mt(px(2.0))
                                        .text_size(px(13.0))
                                        .line_height(px(19.5))
                                        .text_color(if dark { tw::red_400() } else { tw::red_500() })
                                        .child(t("devices.endAllSessionsWarning")),
                                ),
                        ),
                )
        });
        div()
            .child(crate::ui::SectionHeader::new(t("devices.sessionManagement")).icon("icons/lucide-screen-share.svg").description_opt(Some(t("devices.sessionManagementDesc"))).notice_opt(Some(t("devices.devNotice"))).mb(24.0).element())
            .child(card)
            .children(end_all)
            .child(
                div()
                    .mt(px(12.0))
                    .flex()
                    .text_size(px(11.0))
                    .text_color(Theme::text_muted())
                    .child("IP geolocation by ")
                    .child(
                        div()
                            .id("ip2location")
                            .cursor_pointer()
                            .underline()
                            .text_color(Theme::text_tertiary())
                            .hover(|style| style.text_color(Theme::text_secondary()))
                            .on_click(|_, _, cx| cx.open_url("https://lite.ip2location.com"))
                            .child("IP2Location LITE"),
                    ),
            )
            .into_any_element()
    }

    /// One session line of a device.
    fn device_session_row(&self, session: &Session, cx: &mut Context<Self>) -> AnyElement {
        div().h(px(30.0)).pb(px(4.0)).child(self.device_session_line(session, cx)).into_any_element()
    }

    fn device_session_line(&self, session: &Session, cx: &mut Context<Self>) -> AnyElement {
            let ended = session.clone();
            let kind = match session.session_type {
                SessionSessionType::Mobile => "icons/lucide-smartphone.svg",
                SessionSessionType::Desktop => "icons/lucide-monitor.svg",
                _ => "icons/lucide-globe.svg",
            };
        div()
            .h(px(26.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .px(px(8.0))
            .rounded(px(8.0))
            .bg(alpha(Theme::surface_overlay(), 0.3))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .min_w_0()
                    .child(icon(kind, 14.0, Theme::text_muted()))
                    .child(div().min_w_0().truncate().text_size(px(12.0)).text_color(Theme::text_tertiary()).child(SharedString::from(session.ip_address.clone())))
                    .child(div().text_size(px(11.0)).text_color(Theme::text_muted()).child(SharedString::from(date(&session.last_activity))))
                    .when(session.is_active, |row| row.child(div().size(px(6.0)).flex_none().rounded_full().bg(tw::green_400()))),
            )
            .child(
                div()
                    .id(SharedString::from(format!("end-session-{}", session.id)))
                    .flex_none()
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .text_size(px(11.0))
                    .text_color(tw::red_400())
                    .cursor_pointer()
                    .hover(|style| style.bg(alpha(tw::red_500(), 0.1)).text_color(tw::red_300()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(state) = this.devices_mut() {
                            state.confirm = Some(DeviceConfirm::EndSession(ended.clone()));
                        }
                        cx.notify();
                    }))
                    .child(t("devices.endSession")),
            )
            .into_any_element()
    }

    fn device_row(
        &mut self,
        device: &Device,
        sessions: &[&Session],
        rename: Option<Entity<TextInput>>,
        busy: bool,
        is_current: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (path, ink, tint) = match device.r#type {
            ItemDeviceType::Mobile => ("icons/lucide-smartphone.svg", tw::green_400(), alpha(tw::green_500(), 0.2)),
            ItemDeviceType::Tablet => ("icons/lucide-tablet.svg", tw::purple_400(), alpha(tw::purple_500(), 0.2)),
            ItemDeviceType::Desktop => ("icons/lucide-monitor.svg", tw::blue_400(), alpha(tw::blue_500(), 0.2)),
            _ => ("icons/lucide-monitor.svg", Theme::text_tertiary(), alpha(Theme::surface_inset(), 0.2)),
        };
        let badge = |label: &'static str, ink: gpui::Rgba| {
            div()
                .px(px(6.0))
                .py(px(2.0))
                .rounded(px(4.0))
                .text_size(px(11.0))
                .line_height(px(16.5))
                .text_color(ink)
                .bg(alpha(ink, 0.2))
                .child(t(label))
        };
        let location = match (&device.location_data.city, &device.location_data.country_name) {
            (Some(city), Some(country)) if !city.is_empty() && !country.is_empty() => format!("{city}, {country}"),
            _ => crate::i18n::tr("devices.locationUnknown").to_owned(),
        };
        let title: AnyElement = match &rename {
            Some(input) => {
                let id = device.id.clone();
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().flex_1().child(crate::ui::Field::new(SharedString::from(format!("rename-{id}")), input).box_height(32.0)))
                    .child(
                        div()
                            .id("device-rename-save")
                            .p(px(6.0))
                            .rounded(px(6.0))
                            .when(busy, |button| button.opacity(0.5))
                            .when(!busy, |button| {
                                button
                                    .cursor_pointer()
                                    .hover(|style| style.bg(alpha(tw::green_500(), 0.2)))
                                    .on_click(cx.listener(|this, _, _, cx| this.device_save_rename(cx)))
                            })
                            .child(icon("icons/lucide-check.svg", 16.0, tw::green_400())),
                    )
                    .child(
                        div()
                            .id("device-rename-cancel")
                            .p(px(6.0))
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.5)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(state) = this.devices_mut() {
                                    state.renaming = None;
                                }
                                cx.notify();
                            }))
                            .child(icon("icons/lucide-x.svg", 16.0, Theme::text_tertiary())),
                    )
                    .into_any_element()
            }
            None => div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(px(15.0))
                        .line_height(px(22.5))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_secondary())
                        .child(SharedString::from(device.name.clone())),
                )
                .when(is_current, |row| row.child(badge("devices.thisDevice", tw::green_400())))
                .when(device.is_trusted, |row| row.child(badge("devices.trusted", tw::blue_400())))
                .into_any_element(),
        };
        let mut info = div()
            .flex_1()
            .min_w_0()
            .child(title)
            .child(
                div()
                    .mt(px(2.0))
                    .text_size(px(13.0))
                    .line_height(px(19.5))
                    .text_color(Theme::text_tertiary())
                    .child(SharedString::from(format!("{} • {}", device.capabilities.browser, device.capabilities.os))),
            )
            .child(
                div()
                    .mt(px(2.0))
                    .text_size(px(13.0))
                    .line_height(px(19.5))
                    .text_color(Theme::text_muted())
                    .child(SharedString::from(format!("{location} • {}", date(&device.last_used)))),
            );
        const LINE: f32 = 30.0;
        const VISIBLE: usize = 8;
        if sessions.len() > VISIBLE {
            // Lists that overflow the eight visible lines keep their own virtual scroller.
            let handle = self
                .devices_mut()
                .map(|state| state.session_scrolls.entry(device.id.clone()).or_default().clone())
                .unwrap_or_default();
            let owned: Vec<Session> = sessions.iter().map(|session| (*session).clone()).collect();
            let count = owned.len();
            let list_id: SharedString = format!("device-sessions-{}", device.id).into();
            let lines = gpui::uniform_list(
                list_id.clone(),
                count,
                cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                    range.map(|index| this.device_session_row(&owned[index], cx)).collect::<Vec<_>>()
                }),
            )
            .track_scroll(handle.clone())
            .size_full();
            let scrollbar_id = scrollbar_id_for(&device.id);
            let list = div()
                .mt(px(8.0))
                .relative()
                .h(px(LINE * count.min(VISIBLE) as f32))
                .overflow_hidden()
                .child(lines)
                .child(crate::ui::scrollbar(scrollbar_id, crate::ui::ScrollMetrics::from_uniform(&handle), crate::ui::ScrollTarget::Uniform(handle)));
            info = info.child(list);
        } else if !sessions.is_empty() {
            // All rows fit; there is no scroll extent or virtual-list measurement to compute.
            info = info.child(
                div()
                    .mt(px(8.0))
                    .w_full()
                    .children(sessions.iter().map(|session| self.device_session_row(session, cx))),
            );
        }
        let menu = (rename.is_none()).then(|| {
            let target = device.clone();
            div()
                .id(SharedString::from(format!("device-menu-{}", device.id)))
                .flex_none()
                .p(px(6.0))
                .rounded(px(6.0))
                .cursor_pointer()
                .hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.5)))
                .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    let device = target.clone();
                    let mut entries = vec![
                        MenuEntry::item("rename", t("devices.rename")).icon("icons/lucide-pencil.svg"),
                        MenuEntry::item("trust", t(if device.is_trusted { "devices.untrustDevice" } else { "devices.trustDevice" }))
                            .icon(if device.is_trusted { "icons/lucide-shield-off.svg" } else { "icons/lucide-shield-check.svg" }),
                    ];
                    if !is_current {
                        entries.push(MenuEntry::separator());
                        entries.push(MenuEntry::item("remove", t("devices.removeDevice")).icon("icons/lucide-trash-2.svg").destructive());
                    }
                    if let Some(state) = this.devices_mut() {
                        state.menu_target = Some(device);
                    }
                    this.show_menu(crate::menus::Owner::DeviceMenu, entries, Vec::new(), event.position(), window, cx);
                }))
                .child(icon("icons/lucide-more-horizontal.svg", 16.0, Theme::text_tertiary()))
        });
        div()
            .px(px(16.0))
            .py(px(12.0))
            .when(is_current, |row| row.bg(alpha(tw::green_900(), 0.1)))
            .flex()
            .items_start()
            .gap(px(12.0))
            .child(div().size(px(40.0)).flex_none().flex().items_center().justify_center().rounded(px(8.0)).bg(tint).child(icon(path, 20.0, ink)))
            .child(info)
            .children(menu)
            .into_any_element()
    }

    /// The device menu's pick.
    pub(crate) fn device_menu_picked(&mut self, action: &str, cx: &mut Context<Self>) {
        let Some(device) = self.devices_mut().and_then(|state| state.menu_target.take()) else { return };
        match action {
            "rename" => self.device_start_rename(&device, cx),
            "trust" => self.device_toggle_trust(&device, cx),
            "remove" => {
                if let Some(state) = self.devices_mut() {
                    state.confirm = Some(DeviceConfirm::RemoveDevice(device));
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn device_confirm_dialog(&mut self, confirm: DeviceConfirm, busy: bool, cx: &mut Context<Self>) -> AnyElement {
        let (title, subtitle, description, warning) = match &confirm {
            DeviceConfirm::RemoveDevice(device) => (
                "devices.removeDevice",
                Some(device.name.clone()),
                "devices.removeDeviceConfirm",
                "devices.removeDeviceWarning",
            ),
            DeviceConfirm::EndSession(session) => (
                "devices.endSession",
                Some(session.ip_address.clone()),
                "devices.endSessionConfirm",
                "devices.endSessionWarning",
            ),
            DeviceConfirm::EndAll => ("devices.endAllSessions", None, "devices.endAllSessionsConfirm", "devices.endAllSessionsWarning"),
        };
        let mut dialog = ConfirmDialog::new("device-confirm", t(title))
            .confirm_label(t("devices.confirm"))
            .cancel_label(t("devices.cancel"))
            .icon(match confirm {
                DeviceConfirm::RemoveDevice(_) => "icons/lucide-trash-2.svg",
                _ => "icons/lucide-log-out.svg",
            })
            .description(t(description))
            .body(div().text_size(px(12.0)).line_height(px(16.0)).text_color(tw::red_400()).child(t(warning)))
            .danger()
            .loading(busy)
            .on_confirm(cx.listener(|this, _, _, cx| this.device_confirmed(cx)))
            .on_cancel(cx.listener(|this, _, _, cx| {
                if let Some(state) = this.devices_mut() {
                    state.confirm = None;
                }
                cx.notify();
            }))
            .on_dismiss({
                let view = cx.entity();
                move |_, cx| {
                    view.update(cx, |this, cx| {
                        if let Some(state) = this.devices_mut() {
                            state.confirm = None;
                        }
                        cx.notify();
                    })
                }
            });
        if let Some(subtitle) = subtitle {
            dialog = dialog.subtitle(subtitle);
        }
        dialog.into_any_element()
    }
}
