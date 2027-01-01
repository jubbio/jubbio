use super::*;
use crate::theme::{alpha, inter};
use crate::ui::{icon, ButtonVariant};
use gpui::FontWeight;

const SHIELD: &str = "icons/solar-shield-cross-bold-duotone.svg";

fn heading(label: impl Into<SharedString>) -> gpui::Div {
    note(label)
        .font(inter(FontWeight::SEMIBOLD))
        .text_size(px(14.))
        .text_color(Theme::text_primary())
}

fn identity(item: &Appeal) -> gpui::Div {
    let (label, symbol, color) = match item.decision.as_str() {
        "accepted" => ("guildTools.accepted", "icons/solar-shield-check-bold-duotone.svg", Theme::status_success()),
        "rejected" => ("guildTools.rejected", "icons/solar-forbidden-bold-duotone.svg", Theme::text_danger()),
        "pending" => ("guildTools.pending", "icons/solar-clock-circle-bold-duotone.svg", Theme::status_warning()),
        _ => ("guildTools.bannedTitle", SHIELD, Theme::text_danger()),
    };
    let initials = item.guild_name.trim().chars().take(2).collect::<String>().to_uppercase();
    row()
        .w_full()
        .child(
            heading(initials)
                .size(px(40.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(12.))
                .bg(Theme::surface_overlay()),
        )
        .child(heading(item.guild_name.clone()).flex_1().min_w_0().truncate())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(8.))
                .py(px(4.))
                .rounded(px(8.))
                .bg(alpha(color, 0.1))
                .child(icon(symbol, 16., color))
                .child(note(tr(label)).text_size(px(12.)).text_color(color)),
        )
}

impl HomeView {
    pub(crate) fn my_appeals_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut panel = column()
            .debug_selector(|| "my-guild-appeals".into())
            .gap(px(0.))
            .rounded(px(12.))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_raised(), 0.4))
            .child(
                row()
                    .px(px(16.))
                    .py(px(12.))
                    .gap(px(12.))
                    .child(
                        div()
                            .size(px(32.))
                            .rounded(px(8.))
                            .bg(Theme::surface_overlay())
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(SHIELD, 20., Theme::text_secondary())),
                    )
                    .child(heading(tr("guildTools.myBans")).min_w_0().flex_1()),
            );
        let section = || column().border_t_1().border_color(Theme::border_default()).p(px(16.));
        if !self.appeal_scope() {
            return panel.child(section().child(note(tr("common.offline")))).into_any_element();
        }
        // Settings render before the global dialog layer, which normally syncs the account.
        if self.data().map(|data| data.me.id) != Some(self.guild_community.account) {
            self.sync_room_scope(cx);
        }
        if self.guild_community.appeals.as_ref().is_none_or(|a| a.discovery || (a.refresh_pending && !a.busy)) {
            self.open_appeals(cx);
        }
        let Some(list) = self
            .guild_community
            .appeals
            .as_ref()
            .filter(|a| !a.discovery)
        else {
            return panel.into_any_element();
        };
        if list.error {
            let key = if list.items.is_empty() {
                "guildTools.myBansError"
            } else {
                "server.operationFailed"
            };
            let message = row().child(note(tr(key)).flex_1().min_w_0()).child(button(
                "my-appeals-retry",
                tr("common.retry"),
                list.busy,
                |this, cx| this.open_appeals(cx),
                cx,
            ));
            panel = panel.child(section().child(message));
        } else if list.items.is_empty() {
            let body = if list.busy {
                row()
                    .child(crate::ui::spinner("my-appeals-loading", 16., Theme::text_tertiary()))
                    .child(note(tr("common.loading")))
            } else {
                column()
                    .debug_selector(|| "my-guild-appeals-empty".into())
                    .items_center()
                    .gap(px(6.))
                    .text_align(gpui::TextAlign::Center)
                    .child(icon("icons/solar-shield-check-linear.svg", 40., Theme::text_muted()))
                    .child(heading(tr("guildTools.myBansEmpty")).text_size(px(16.)).line_height(px(24.)))
                    .child(note(tr("guildTools.myBansHint")).text_color(Theme::text_tertiary()))
            };
            panel = panel.child(section().py(px(28.)).items_center().child(body));
        }
        let token = list.token;
        // The settings page scrolls; the list grows with its content.
        let mut cards = div().w_full().min_w_0();
        for (index, (item, control)) in list.items.iter().enumerate() {
            let mut card = section().debug_selector(|| format!("my-appeal-status-{}-{}", item.guild_id, item.decision))
                .child(identity(item));
            if !item.reason.is_empty() {
                card = card.child(
                    column()
                        .gap(px(4.))
                        .child(
                            heading(tr("serverSettings.bans.appealMessage"))
                                .text_size(px(12.))
                                .text_color(Theme::text_tertiary()),
                        )
                        .child(note(item.reason.clone())),
                );
            }
            if !item.reply.is_empty() {
                card = card.child(
                    column()
                        .gap(px(4.))
                        .p(px(12.))
                        .rounded(px(8.))
                        .bg(alpha(Theme::surface_inset(), 0.4))
                        .child(heading(tr("guildTools.appealReply")).text_size(px(12.)))
                        .child(note(item.reply.clone())),
                );
            }
            if item.active && item.decision.is_empty() {
                let text = control.read(cx).text();
                let length = text.encode_utf16().count();
                let disabled = list.busy || text.trim().is_empty() || length > 1000;
                let submit = button(
                    format!("my-appeal-{index}"),
                    tr("guildTools.submit"),
                    disabled,
                    move |this, cx| this.submit_appeal(token, index, "", cx),
                    cx,
                )
                .variant(ButtonVariant::Default)
                .icon("icons/solar-plain-bold-duotone.svg").into_div()
                .debug_selector(|| format!("my-appeal-submit-{}", item.guild_id));
                card = card
                    .child(
                        row()
                            .justify_between()
                            .child(heading(tr("guildTools.reason")))
                            .child(note(format!("{length}/1000")).text_color(Theme::text_muted())),
                    )
                    .child(field(control).debug_selector(|| format!("my-appeal-input-{}", item.guild_id))
                        .border_1().border_color(Theme::border_default()))
                    .child(row().justify_end().child(submit));
            }
            cards = cards.child(card);
        }
        panel.child(cards).into_any_element()
    }
}
