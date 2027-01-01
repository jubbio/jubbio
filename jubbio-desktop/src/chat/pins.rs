use crate::{
    app_api::{AppApi, Message},
    home::{Fetch, HomeView},
};
use gpui::{AppContext, Context, ScrollHandle};
pub(crate) struct PinsState {
    pub open: bool,
    pub scope: Option<(Option<String>, String)>,
    pub rows: Fetch<Vec<Message>>,
    pub scroll: ScrollHandle,
    pub generation: u64,
    /// The trigger click that follows an outside-close must not reopen the popover.
    pub suppress_toggle: Option<std::time::Instant>,
}
impl Default for PinsState {
    fn default() -> Self {
        Self {
            open: false,
            scope: None,
            rows: Fetch::Loading,
            scroll: ScrollHandle::new(),
            generation: 0,
            suppress_toggle: None,
        }
    }
}
impl HomeView {
    pub(crate) fn jump_from_pins(&mut self, message_id: String, cx: &mut Context<Self>) {
        self.message_pins.open = false;
        if let Some((guild, channel)) = self.message_pins.scope.clone() {
            self.open_message_destination(guild, channel, Some(message_id), cx);
        }
        cx.notify();
    }

    pub(crate) fn toggle_pins(&mut self, cx: &mut Context<Self>) {
        if self.message_pins.suppress_toggle.is_some_and(|until| std::time::Instant::now() < until) {
            self.message_pins.suppress_toggle = None;
            return;
        }
        let Some(scope) = self.open_scope() else { return };
        if self.message_pins.scope.as_ref() != Some(&scope) {
            self.message_pins = PinsState {
                scope: Some(scope),
                ..Default::default()
            };
        }
        self.message_pins.open = !self.message_pins.open;
        if self.message_pins.open {
            self.load_pins(cx);
        }
        cx.notify();
    }
    pub(crate) fn load_pins(&mut self, cx: &mut Context<Self>) {
        if !self.can_read_chat_history() { self.message_pins = Default::default(); return; }
        let Some(scope) = self.open_scope() else { return };
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        self.message_pins.generation = crate::navigation::next_request_epoch();
        let request = self.message_pins.generation;
        self.message_pins.scope = Some(scope.clone());
        let generation = self.realtime.generation;
        let work_scope = scope.clone();
        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            match work_scope.0 {
                Some(guild) => api.list_pinned_messages(&guild, &work_scope.1),
                None => api.list_dm_pinned_messages(&work_scope.1),
            }
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| this.in_pane(Some(&scope.1), |this| {
                if this.realtime.generation != generation
                    || this.open_scope().as_ref() != Some(&scope)
                    || this.message_pins.generation != request
                {
                    return;
                }
                if !this.can_read_chat_history() {
                    this.message_pins = Default::default();
                    return;
                }
                this.reset_pin_tick();
                this.message_pins.rows = match result {
                    Ok(mut rows) => {
                        rows.retain(|row| row.channel_id == scope.1 && super::suggestions::active_pin(row));
                        Fetch::Ready(rows)
                    },
                    Err(error) => Fetch::Failed(error.message),
                };
                cx.notify();
            }));
        })
        .detach();
    }
    pub(crate) fn unpin_message(&mut self, message_id: String, cx: &mut Context<Self>) {
        if !self.message_can_pin() {
            return;
        }
        let Some((guild, channel)) = self.open_scope() else {
            return;
        };
        self.set_message_pin(
            &Message {
                id: message_id,
                channel_id: channel,
                guild_id: guild.unwrap_or_default(),
                ..Default::default()
            },
            false,
            cx,
        );
    }
}
