//! Community actions. The entry gate protects channel navigation as well as
//! direct links. A queued continuation runs only after fresh authorization.
use crate::{
    app_api::{ApiError, AppApi, Channel, ChannelCategory},
    guild_admin_tools::{button, column, field, input, note, row, Room},
    home::{Fetch, HomeView},
    i18n::{format as translate, tr},
    input::{Edited, TextInput},
    navigation::next_request_epoch,
    theme::Theme,
    ui::{
        dialog::{dialog_title, Dialog},
        Switch,
    },
};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, SharedString};
use reqwest::Method;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
mod model;
use model::*;
mod age_preference;
mod appeals;
mod entry;
mod rewards;

#[derive(Default)]
pub(crate) struct State {
    account: i64,
    rewards: Option<rewards::Rewards>,
    appeals: Option<appeals::Appeals>,
    approved: HashSet<(String, String)>,
    // Local UI preference only. Never used by room visibility or permission checks.
    remembered: age_preference::Remembered,
    // Only denials survive leaving the currently selected tools panel.
    // None means a tools change is awaiting an authoritative room list.
    preview_locks: HashMap<String, Option<HashSet<String>>>,
    door: Option<entry::Door>,
    permit: Option<(String, String)>,
    suspended: Option<(String, String)>,
    leases: HashMap<(String, String), (u64, Lease)>,
    lock: Option<entry::Lock>,
}

pub(crate) fn remember_age_checkbox(
    checked: bool, toggle: impl Fn(&mut HomeView) + 'static, cx: &mut Context<HomeView>,
) -> AnyElement {
    div().id("remember-channel-age").flex().items_center().justify_center().gap(px(8.))
        .cursor_pointer().text_size(px(14.)).line_height(px(20.)).text_color(Theme::text_secondary())
        .hover(|s| s.text_color(Theme::text_primary()))
        .child(crate::ui::Checkbox::new("remember-channel-age-check", checked).accent())
        .child(tr("guildTools.rememberAge"))
        .on_click(cx.listener(move |this, _, _, cx| {
            toggle(this);
            cx.notify();
        }))
        .into_any_element()
}

impl HomeView {
    pub(crate) fn guild_community_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.sync_room_scope(cx);
        self.sync_appeals_scope();
        self.room_layer(cx)
            .or_else(|| self.rewards_layer(cx))
    }
}
