use super::{Channel, Guest, HomeView, Message};
use crate::{
    app_api::{Message as ChatMessage, UserMeta},
    chat::messages::{within_message_group, GuestRowLayout},
    i18n::tr,
    theme::Theme,
    ui::{icon, Button, ButtonSize, ButtonVariant, ScrollMetrics, ScrollTarget},
};
use gpui::{div, list, prelude::*, px, AnyElement, Context};

fn notice(label: &'static str, retry: bool, cx: &mut Context<HomeView>) -> gpui::Div {
    div()
        .flex_1()
        .px(px(18.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(10.))
        .child(match label {
            "roleView.noHistory" => icon("icons/solar-lock-bold-duotone.svg", 80., Theme::text_tertiary()),
            "roleView.locked" => icon(crate::ui::action_icons::LOCK, 36., Theme::text_muted()),
            _ if label.starts_with("roleView.") => icon("icons/solar-eye-closed-bold-duotone.svg", 36., Theme::text_muted()),
            _ => icon("icons/lucide-hash.svg", 32., Theme::text_muted()),
        })
        .when(label == "roleView.noHistory", |d| d.child(
            div().text_size(px(16.)).line_height(px(24.)).text_center().text_color(Theme::text_secondary())
                .font(crate::theme::inter(gpui::FontWeight::MEDIUM)).child(tr("chat.noPermissionReadHistory")),
        ))
        .child(
            div()
                .text_size(px(if label == "roleView.noHistory" { 12. } else { 14. }))
                .text_center()
                .text_color(Theme::text_secondary())
                .child(tr(label)),
        )
        .when(retry, |d| {
            d.child(
                div().debug_selector(|| "guest-retry".into()).child(
                    Button::new("visitor-retry", tr("discoverGuest.retry"))
                        .variant(ButtonVariant::Secondary)
                        .icon("icons/solar-refresh-bold-duotone.svg")
                        .size(ButtonSize::Sm)
                        .on_click(cx.listener(|this, _, _, cx| this.refresh_discovery_guest(None, true, cx))),
                ),
            )
        })
}

fn age_notice(label: &'static str, remember: bool, cx: &mut Context<HomeView>) -> gpui::Div {
    let minor = label == "guildTools.ageMinor";
    let back = minor || label == "guildTools.ageMissing";
    let retry = label == "guildTools.ageUnavailable";
    div().flex_1().min_h(px(0.)).flex().items_center().justify_center().p(px(20.))
        .child(div().max_w(px(416.)).flex().flex_col().items_center().gap(px(12.))
            .bg(Theme::surface_raised()).rounded(px(16.)).border_1().border_color(Theme::border_default())
            .p(px(22.)).text_center()
            .child(icon(crate::ui::action_icons::SECURITY_WARNING, 38., Theme::status_warning()))
            .child(div().text_size(px(20.)).font_weight(gpui::FontWeight::SEMIBOLD)
                .child(tr(if minor { "guildTools.ageDenied" } else { "guildTools.restricted" })))
            .child(div().text_size(px(14.)).line_height(px(22.)).text_color(Theme::text_secondary()).child(tr(label)))
            .when(label == "guildTools.ageWarning", |body| body.child(
                crate::guild_community::remember_age_checkbox(remember, |this| {
                    if let Some(view) = this.guild_suggestions.role.as_mut() {
                        view.timeline.remember_age = !view.timeline.remember_age;
                    }
                }, cx)
            ))
            .child(div().w_full().flex().flex_wrap().justify_center().gap(px(10.))
                .child(Button::new("role-age-cancel", tr(if back { "common.back" } else { "common.cancel" }))
                    .variant(ButtonVariant::Outline)
                    .on_click(cx.listener(|this, _, _, cx| this.preview_age_action(true, cx))))
                .when(retry || label == "guildTools.ageWarning", |row| row.child(
                    Button::new("role-age-confirm", tr(if retry { "common.retry" } else { "guildTools.confirmAge" }))
                        .on_click(cx.listener(|this, _, _, cx| this.preview_age_action(false, cx)))
                ))))
}

/// The read-only channel starts with the same introduction as the member
/// timeline. Use only the vetted directory row, never the member's live scope.
fn welcome(channel: &Channel) -> gpui::Div {
    let kind = channel.role.as_ref().map_or(channel.access.kind.as_str(), |r| r.row.channel_type.as_str());
    let tint = if kind == "announcement" { gpui::rgb(0xfb923c) } else { gpui::rgb(0x4ade80) };
    let name = channel.name.as_str();
    div().debug_selector(|| "guest-channel-welcome".into())
        .min_w_0().w_full().pt(px(24.)).pb(px(8.)).px(px(16.))
        .flex().flex_col().items_start().gap(px(8.))
        .child(div().size(px(68.)).rounded_full()
            .bg(crate::theme::alpha(Theme::surface_inset(), 0.6))
            .flex().items_center().justify_center()
            .child(icon(crate::server::channel_type_icon(kind), 36., tint)))
        .child(div().max_w_full().truncate().text_size(px(28.)).line_height(px(34.))
            .font_weight(gpui::FontWeight::BOLD).text_color(Theme::text_primary())
            .child(crate::i18n::format("chat.welcomeChannel", &[("name", name)])))
        .child(div().max_w_full().text_size(px(15.)).line_height(px(24.))
            .text_color(Theme::text_tertiary())
            .child(crate::i18n::format("chat.welcomeChannelDesc", &[("name", name)])))
        .when_some(channel.topic.as_ref().filter(|s| !s.is_empty()), |column, topic| {
            column.child(div().max_w_full().truncate().text_size(px(14.)).line_height(px(22.))
                .text_color(Theme::text_tertiary()).child(topic.clone()))
        })
}

fn current_channel(guest: &Guest) -> Option<&Channel> {
    guest.channels.iter().find(|ch| Some(&ch.id) == guest.sidebar.selected.as_ref())
}

fn timeline(guest: &Guest, mut area: gpui::Div, cx: &mut Context<HomeView>) -> gpui::Div {
    let history = &guest.timeline;
    if history.next_before.is_some() {
        area = area.child(
            div().flex_none().py(px(4.)).flex().justify_center().child(
                div().debug_selector(|| "guest-older".into()).child(
                    Button::new("visitor-older", tr("discoverGuest.older"))
                        .size(ButtonSize::Sm)
                        .icon("icons/solar-history-bold-duotone.svg")
                        .variant(ButtonVariant::Ghost)
                        .disabled(history.request.is_some())
                        .on_click(cx.listener(|this, _, _, cx| this.load_discovery_messages(true, cx))),
                ),
            ),
        );
    }
    if history.rows.is_empty() {
        if !history.failed && history.request.is_none() && history.next_before.is_none() {
            if let Some(channel) = current_channel(guest) {
                return area.child(div().id("guest-empty-timeline").flex_1().min_h(px(0.)).overflow_y_scroll()
                    .flex().flex_col().justify_end().child(welcome(channel)));
            }
        }
        let label = if history.failed {
            "discoverGuest.messagesError"
        } else if history.request.is_some() {
            "discoverGuest.loading"
        } else {
            "discoverGuest.noMessages"
        };
        return area.child(notice(label, history.failed, cx));
    }
    let this = cx.entity();
    let state = history.list.clone();
    let messages = list(state.clone(), move |index, _, cx| {
        this.update(cx, |home, cx| home.discovery_guest_row(index, cx))
    })
    .flex_1();
    area.child(
        div()
            .relative()
            .flex_1()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .child(messages)
            .child(crate::ui::scrollbar(
                "guest-message-scroll",
                ScrollMetrics::from_list(&state),
                ScrollTarget::List(state),
            )),
    )
}

impl HomeView {
    /// Retain the catalog underneath the first check. Once the visitor has
    /// navigated away from it, a denial gets only a status and safe actions.
    pub(in crate::discover) fn discovery_access_page(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let page = self.discover.as_ref()?;
        let guest = page.guest.as_ref()?;
        if page.checking_guest || guest.join_type.is_some() || self.data()?.me.id != guest.viewer {
            return None;
        }
        let unavailable = guest.unavailable && guest.channel_request.is_none();
        let label = if unavailable { "discoverGuest.unavailable" } else { "discoverGuest.loading" };
        let back = Button::new("guest-access-back", tr("discoverGuest.back"))
            .variant(ButtonVariant::Ghost)
            .on_click(cx.listener(|home, _, _, cx| home.close_discovery_guest(cx)))
            .into_div().debug_selector(|| "guest-back".into());
        let actions = div().flex().flex_wrap().justify_center().gap(px(8.)).child(back)
            .when(unavailable, |row| row.child(
                Button::new("guest-access-retry", tr("discoverGuest.retry"))
                    .variant(ButtonVariant::Secondary)
                    .on_click(cx.listener(|home, _, _, cx| home.refresh_discovery_guest(None, true, cx)))
                    .into_div().debug_selector(|| "guest-retry".into())
            ));
        Some(div().debug_selector(|| "guest-access-state".into())
            .size_full().min_w_0().min_h(px(0.)).p(px(16.)).bg(Theme::surface_base())
            .flex().flex_col().items_center().justify_center().gap(px(16.))
            .child(div().text_center().text_size(px(14.)).line_height(px(20.))
                .text_color(Theme::text_secondary()).child(tr(label)))
            .child(actions).into_any_element())
    }

    pub(crate) fn discovery_join_action(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let guest = self.server_preview()?;
        match guest.join_type {
            Some(1) => Some(
                div()
                    .text_size(px(13.))
                    .text_color(Theme::text_muted())
                    .child(tr("serverTag.inviteOnly"))
                    .into_any_element(),
            ),
            Some(0 | 2) => {
                let joining = self
                    .guild_preview
                    .as_ref()
                    .is_some_and(|g| g.direct_join && g.loading && g.guild.id == guest.guild.id);
                let label = if joining {
                    "discoverGuest.loading"
                } else {
                    "discoverGuest.join"
                };
                Some(
                    crate::banners::banner_action(label)
                        .id("visitor-join")
                        .debug_selector(|| "guest-join".into())
                        .when(joining, |d| d.opacity(0.65).cursor_not_allowed())
                        .when(!joining, |d| {
                            d.cursor_pointer()
                                .hover(|s| s.opacity(0.9))
                                .on_click(cx.listener(|this, _, _, cx| this.join_discovery_guest(cx)))
                        })
                        .into_any_element(),
                )
            }
            _ => None,
        }
    }

    // Rendered by server_page in the normal server shell. Only the public
    // timeline's data loading and pagination are isolated from member state.
    pub(crate) fn discovery_chat(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(guest) = self.server_preview() else {
            return div().into_any_element();
        };
        let channel = guest
            .channels
            .iter()
            .position(|ch| guest.sidebar.selected.as_ref() == Some(&ch.id));
        let (title, topic) = match channel {
            Some(i) => (guest.channels[i].name.clone(), guest.channels[i].topic.clone()),
            None if guest.role.is_none() && guest.join_type.is_none() => (tr("discoverGuest.preview").to_owned(), None),
            None => (guest.guild.name.clone(), None),
        };
        let topic = topic.filter(|_| !self.is_role_preview()
            || !matches!(self.role_history_notice(), Some("guildTools.restricted" | "roleView.locked" | "roleView.inactive" | "roleView.error")));
        let header = self.channel_chat_header("#", title, topic, cx);
        let frame = Self::chat_panel_frame(header).debug_selector(|| "guest-browser".into());
        frame.child(self.discovery_pane(channel, cx)).into_any_element()
    }

    fn discovery_pane(&self, channel: Option<usize>, cx: &mut Context<Self>) -> AnyElement {
        let Some(guest) = self.server_preview() else {
            return div().into_any_element();
        };
        let plain = || div().flex_1().min_h(px(0.)).min_w_0().flex().flex_col();
        // The rounded chat surface of a member's channel (React `CHAT_SURFACE_CLASS`).
        let area = plain().m(px(12.)).overflow_hidden().rounded(px(8.)).bg(Theme::surface_raised());
        if let Some(index) = channel {
            if let Some(role) = &guest.channels[index].role {
                let reason = self.role_history_notice();
                if reason == Some("guildTools.restricted") {
                    let label = guest.timeline.age.unwrap_or("common.loading");
                    if label == "common.loading" && self.remembers_age_prompt(&guest.guild.id, &role.row.id) {
                        return plain().into_any_element();
                    }
                    return plain().child(age_notice(label, guest.timeline.remember_age, cx)).into_any_element();
                }
                let shown = reason.is_none() || reason == Some("roleView.noHistory");
                let area = area.children(role.voice_status().filter(|_| shown));
                let area = match reason {
                    Some(key @ ("roleView.locked" | "roleView.inactive" | "roleView.error")) => plain().child(notice(key, key == "roleView.error", cx)
                        .debug_selector(move || format!("role-notice-{key}"))),
                    Some(key) => area.child(notice(key, key == "roleView.error", cx)
                        .debug_selector(move || format!("role-notice-{key}"))),
                    None if role.forum() => return area.child(self.preview_forum_posts(guest, cx)).into_any_element(),
                    None => timeline(guest, area, cx),
                };
                return area.when(shown, |a| a.child(role.composer())).into_any_element();
            }
            return timeline(guest, area, cx)
                .when_some(self.composer_restricted_banner(cx), |column, banner| {
                    column.child(div().debug_selector(|| "guest-composer-restricted".into())
                        .w_full().min_w_0().flex_none().flex().flex_col()
                        .p(px(12.)).child(banner))
                })
                .into_any_element();
        }
        let label = if guest.unavailable && self.is_role_preview() {
            "roleView.error"
        } else if guest.unavailable {
            "discoverGuest.unavailable"
        } else if guest.channel_request.is_some() {
            "discoverGuest.loading"
        } else if self.is_role_preview() {
            "roleView.empty"
        } else {
            "discoverGuest.emptyChannels"
        };
        plain().child(notice(label, guest.unavailable, cx)).into_any_element()
    }

    fn discovery_guest_row(&mut self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        if self.is_role_preview() && self.role_history_notice().is_some() {
            return div().into_any_element();
        }
        let Some(guest) = self.server_preview() else {
            return div().into_any_element();
        };
        let timeline = &guest.timeline;
        let Some(row) = timeline.rows.get(index) else {
            return div().into_any_element();
        };
        if self.stores.blocked_users.contains_key(&row.author_id.to_string()) {
            return div().into_any_element();
        }
        let previous = index.checked_sub(1).and_then(|i| timeline.rows.get(i));
        let next = timeline.rows.get(index + 1);
        let at = row.local_time();
        let before = previous.and_then(Message::local_time);
        let after = next.and_then(Message::local_time);
        let layout = GuestRowLayout {
            grouped: previous.is_some_and(|p| p.groups_with(row, before, at)),
            joins_next: next.is_some_and(|n| row.groups_with(n, at, after)),
            show_date: at.is_some_and(|time| match before {
                Some(prev) => time.date_naive() != prev.date_naive(),
                None => timeline.next_before.is_none(),
            }),
            has_attachments: row.has_attachments,
        };
        // Only pass the vetted fields to the native chat layout. Omit the
        // member ID, channel scope, attachment URLs and all interactive data.
        let message = ChatMessage {
            id: row.id.clone(),
            author: Some(UserMeta {
                username: if row.username.trim().is_empty() {
                    tr("server.unknownUser").into()
                } else {
                    row.username.clone()
                },
                display_name: row.display_name.clone().filter(|s| !s.trim().is_empty()),
                avatar_url: row.avatar_url.clone(),
                ..Default::default()
            }),
            message_type: if row.is_bot { "bot" } else { "default" }.into(),
            content: row.content.clone(),
            created_at: row.created_at.clone(),
            edited_at: row.edited_at.clone(),
            ..Default::default()
        };
        let start = (index == 0 && timeline.next_before.is_none())
            .then(|| current_channel(guest).map(welcome)).flatten();
        let row = self.guest_message_row(&message, layout, cx);
        match start {
            Some(header) => div().w_full().flex().flex_col().child(header).child(row).into_any_element(),
            None => row,
        }
    }
}

impl Message {
    fn local_time(&self) -> Option<chrono::DateTime<chrono::Local>> {
        chrono::DateTime::parse_from_rfc3339(&self.created_at)
            .ok()
            .map(|t| t.with_timezone(&chrono::Local))
    }

    fn groups_with(
        &self,
        other: &Self,
        at: Option<chrono::DateTime<chrono::Local>>,
        next: Option<chrono::DateTime<chrono::Local>>,
    ) -> bool {
        self.author_id > 0
            && self.author_id == other.author_id
            && self.is_bot == other.is_bot
            && at.zip(next).is_some_and(|(a, b)| {
                a.date_naive() == b.date_naive() && within_message_group(a.timestamp(), b.timestamp())
            })
    }
}
