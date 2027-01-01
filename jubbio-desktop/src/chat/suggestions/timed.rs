use super::{
    policy::{self, Duration},
    Scope,
};
use crate::{
    app_api::Message,
    home::{Fetch, HomeView},
    i18n::tr,
    theme::{inter, Theme},
    ui::{icon, tooltip::SimpleTooltip},
};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};

mod picker;
#[cfg(debug_assertions)]
mod preview;

#[derive(Default)]
pub(crate) struct Pins {
    custom: Option<picker::CustomPin>,
    choosing: Option<(Scope, String)>,
    clock: Option<gpui::Task<()>>,
    session: Option<u64>,
}

pub(crate) fn active_pin(message: &Message) -> bool {
    let now = policy::now();
    message.is_pinned
        && message.deleted_at.is_none()
        && policy::live(message.expires_at.as_deref(), now)
        && policy::live(message.pin_expires_at.as_deref(), now)
}

impl HomeView {
    pub(crate) fn cancel_pin_duration(&mut self, cx: &mut Context<Self>) -> bool {
        self.message_ui.timed.custom = None;
        if self.message_ui.timed.choosing.take().is_none() {
            return false;
        }
        cx.notify();
        true
    }

    pub(crate) fn set_message_pin(&mut self, message: &Message, pinned: bool, cx: &mut Context<Self>) {
        let Some(scope) = self.open_scope() else { return };
        if scope.1 != message.channel_id || !self.message_can_pin() || !self.can_read_chat_history() {
            return;
        }
        if pinned {
            if message.flags & (1 << 24) != 0 || Self::message_ephemeral(message)
                || message.deleted_at.is_some() || crate::chat::expiry::message_expired(message) {
                return;
            }
            self.message_ui.timed.custom = None;
            self.message_ui.timed.choosing = Some((scope, message.id.clone()));
            cx.notify();
        } else {
            self.change_pin(scope, message.id.clone(), None, cx);
        }
    }

    fn change_pin(&mut self, scope: Scope, id: String, duration: Option<Duration>, cx: &mut Context<Self>) {
        if self.open_scope().as_ref() != Some(&scope)
            || !self.message_can_pin()
            || !self.can_read_chat_history()
            || !self.guard_message_moderation(scope.0.as_deref(), cx)
        {
            return;
        }
        let base = policy::channel_path(scope.0.as_deref(), &scope.1);
        let path = format!("{base}/messages/{id}/pin");
        self.run_in_background(
            move |api| match duration {
                Some(duration) => api.request_json::<serde_json::Value>(
                    reqwest::Method::POST,
                    &path,
                    &serde_json::json!({"duration_seconds":duration.seconds()}),
                ),
                None => api.request_json(reqwest::Method::DELETE, &path, &serde_json::Value::Null),
            },
            move |view, result, cx| {
                if view.open_scope().as_ref() != Some(&scope) || !view.can_read_chat_history() {
                    return;
                }
                if let Ok(response) = result {
                    if let Some(row) = view
                        .open_rows_mut()
                        .and_then(|rows| rows.iter_mut().find(|r| r.id == id))
                    {
                        row.is_pinned = duration.is_some();
                        row.pinned_at = crate::app_api::de_opt_timestamp(&response["pinned_at"]).ok().flatten();
                        row.pin_expires_at = crate::app_api::de_opt_timestamp(&response["pin_expires_at"])
                            .ok()
                            .flatten();
                        row.pinned_by = crate::wire::id(&response["pinned_by"]);
                    }
                    view.refresh_pin_list(&scope.1, Some(&id), cx);
                }
            },
            cx,
        );
    }

    pub(crate) fn refresh_pin_list(&mut self, channel: &str, changed: Option<&str>, cx: &mut Context<Self>) {
        if self.open_scope().is_none_or(|(_, current)| current != channel) || !self.can_read_chat_history() {
            return;
        }
        if let (Some(id), Fetch::Ready(rows)) = (changed, &mut self.message_pins.rows) {
            rows.retain(|row| row.id != id);
        }
        self.load_pins(cx);
        cx.notify();
    }

    pub(crate) fn chat_reference_changed(&mut self, channel: &str, id: &str, cx: &mut Context<Self>) {
        if self.start_chat.as_ref().is_some_and(|d| d.messages.active)
            && self
                .data()
                .is_some_and(|data| data.dms.iter().any(|d| d.channel_id == channel))
        {
            self.restart_dm_search(cx);
        }
        if self
            .message_ui
            .timed
            .choosing
            .as_ref()
            .is_some_and(|(s, target)| s.1 == channel && target == id)
        {
            self.cancel_pin_duration(cx);
        }
        if self.message_pins.scope.as_ref().is_some_and(|s| s.1 == channel)
            && match &self.message_pins.rows {
                Fetch::Loading => true,
                Fetch::Ready(rows) => rows.iter().any(|row| row.id == id),
                _ => false,
            }
        {
            self.refresh_pin_list(channel, Some(id), cx);
        }
    }

    pub(in crate::chat) fn reset_pin_tick(&mut self) {
        // A newly added pin may expire before a previous multi-day timer wakes.
        self.message_ui.timed.clock = None;
    }

    fn pin_next_tick(&self) -> u64 {
        let Fetch::Ready(rows) = &self.message_pins.rows else { return 1_000 };
        let now = policy::now();
        rows.iter().flat_map(|row| [row.pin_expires_at.as_deref(), row.expires_at.as_deref()])
            .flatten().filter_map(|expiry| policy::pin_tick_delay(expiry, now)).min().unwrap_or(1_000)
    }

    fn timed_pin_running(&self) -> bool {
        matches!(&self.message_pins.rows,Fetch::Ready(rows) if rows.iter().any(|row|
            (row.pin_expires_at.is_some() || row.expires_at.is_some()) && active_pin(row)))
    }

    pub(in crate::chat) const PIN_BANNER_HEIGHT: f32 = 40.;
    pub(in crate::chat) const PIN_BANNER_GAP: f32 = 10.;

    pub(crate) fn pin_banner(&mut self, ready: bool, top: gpui::Pixels, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !ready || self.message_ui.read_only {
            if !self.can_read_chat_history() {
                self.message_pins = Default::default();
                self.message_ui.timed = Default::default();
            }
            return None;
        }
        let scope = self.open_scope()?;
        let generation = self.realtime.generation;
        if self.message_pins.scope.as_ref() != Some(&scope) || self.message_ui.timed.session != Some(generation) {
            self.message_ui.timed = Pins {
                session: Some(generation),
                ..Default::default()
            };
            self.message_pins = Default::default();
            self.load_pins(cx);
            return None;
        }
        if self.message_ui.timed.clock.is_none() && self.timed_pin_running() {
            let active = scope.clone();
            self.message_ui.timed.clock = Some(cx.spawn(async move |view, cx| loop {
                let delay = view.update(cx, |view, _| view.pin_next_tick()).unwrap_or(1_000);
                cx.background_executor().timer(std::time::Duration::from_millis(delay)).await;
                let keep = view
                    .update(cx, |view, cx| {
                        if view.realtime.generation != generation || view.open_scope().as_ref() != Some(&active) {
                            return false;
                        }
                        let mut expired = Vec::new();
                        if let Fetch::Ready(rows) = &mut view.message_pins.rows {
                            rows.retain(|row| {
                                if active_pin(row) {
                                    return true;
                                }
                                expired.push((row.id.clone(), row.pin_expires_at.clone()));
                                false
                            });
                        }
                        if !expired.is_empty() {
                            if let Some(rows) = view.open_rows_mut() {
                                for row in rows {
                                    if expired
                                        .iter()
                                        .any(|(id, at)| &row.id == id && &row.pin_expires_at == at)
                                    {
                                        row.is_pinned = false;
                                        row.pinned_at = None;
                                        row.pin_expires_at = None;
                                        row.pinned_by = None;
                                    }
                                }
                            }
                            view.load_pins(cx);
                        }
                        let keep = view.timed_pin_running();
                        if !keep {
                            view.message_ui.timed.clock = None;
                        }
                        cx.notify();
                        keep
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }));
        }
        let Fetch::Ready(rows) = &self.message_pins.rows else {
            return None;
        };
        let mut active = rows.iter().filter(|p| active_pin(p) && p.channel_id == scope.1);
        let pin = active.next()?;
        let count = 1 + active.count();
        let hidden = self.stores.blocked_users.contains_key(&pin.author_id)
            || pin.author.as_ref().is_some_and(|user| self.stores.blocked_users.contains_key(&user.id.to_string()));
        let text = if hidden {
            tr("timedPins.hidden")
        } else if pin.flags & (1 << 24) != 0 {
            tr("conversation.photo")
        } else if !pin.content.trim().is_empty() {
            &pin.content
        } else {
            pin.poll
                .as_ref()
                .and_then(|p| p["question"].as_str())
                .or_else(|| pin.attachments.first().map(|a| a.filename.as_str()))
                .or_else(|| pin.embeds[0]["title"].as_str())
                .or_else(|| pin.sticker_items.first().map(|item| item.name.as_str()))
                .unwrap_or_else(|| tr("chat.message.pinned"))
        };
        let clock = pin
            .pin_expires_at
            .as_deref()
            .and_then(|v| policy::countdown(v, policy::now()));
        let ends_at = pin.pin_expires_at.as_ref()
            .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
            .map(|at| crate::dates::date_time(&at.with_timezone(&chrono::Local), crate::dates::DateStyle::Medium));
        let id = pin.id.clone();
        let excerpt = policy::preview(text);
        let mentions = crate::chat::text::mentions_of(&pin.mentions);
        let preview = crate::chat::text::message_excerpt(self, cx, &format!("latest-pin-{id}"), &excerpt, &mentions, Theme::text_secondary(), 1);
        let bar = div().id("latest-pin").h(px(Self::PIN_BANNER_HEIGHT)).min_w_0().max_w(px(896.)).flex().items_center().gap(px(10.)).pl(px(6.)).pr(px(12.))
            .block_mouse_except_scroll()
            .debug_selector(|| "latest-pin".into())
            .bg(Theme::surface_overlay()).rounded(px(14.)).border_1().border_color(Theme::border_default()).shadow_lg()
            .cursor_pointer().hover(|s|s.border_color(Theme::border_strong())).text_size(px(13.)).text_color(Theme::text_secondary())
            .child(div().flex_none().flex().items_center().gap(px(4.)).h(px(26.)).px(px(8.)).rounded(px(9.))
                .bg(Theme::accent_subtle()).font(crate::theme::tabular(inter(FontWeight::SEMIBOLD))).text_size(px(12.)).text_color(Theme::accent_primary_text())
                .child(icon(crate::ui::action_icons::PIN,16.,Theme::accent_primary_text()))
                .child(count.to_string()))
            .child(div().min_w_0().overflow_hidden().child(preview))
            .children(clock.map(|clock| {
                div().id("latest-pin-countdown").debug_selector(|| "latest-pin-countdown".into()).flex_none().flex().items_center().gap(px(4.)).whitespace_nowrap()
                    .when_some(ends_at, |el, at| el.simple_tooltip("latest-pin-countdown",
                        crate::i18n::format("timedPins.until", &[("time", &at)])))
                    .text_size(px(12.)).font(crate::theme::tabular(inter(FontWeight::MEDIUM)))
                    .child(icon(crate::ui::action_icons::DURATION, 14., Theme::text_secondary()))
                    .child(SharedString::from(clock))
            }))
            .child(icon("icons/lucide-arrow-up-right.svg",16.,Theme::text_muted()).flex_none())
            .simple_tooltip("latest-pin", tr("server.jumpToMessage"))
            .on_click(cx.listener(move |view,_,_,cx| {
                if view.open_scope().as_ref()==Some(&scope) && view.can_read_chat_history()
                    && matches!(&view.message_pins.rows,Fetch::Ready(rows) if rows.iter().any(|r|r.id==id && active_pin(r))) {
                    view.jump_from_pins(id.clone(),cx);
                }
            }));
        Some(div().absolute().left_0().right_0().top(top + px(Self::PIN_BANNER_GAP))
            .flex().justify_center().px(px(12.)).child(bar).into_any_element())
    }
}
