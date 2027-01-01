//! Discovery never grants membership or provisional access to a banned account.
use super::*;
use crate::{
    guild_admin_tools::guild_action,
    theme::{alpha, inter},
    ui::{icon, ButtonVariant},
};
use gpui::FontWeight;

const COMPASS: &str = "icons/solar-compass-bold-duotone.svg";

impl HomeView {
    #[cfg(debug_assertions)]
    pub(crate) fn bench_discovery_appeal(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self
            .data()
            .filter(|d| {
                d.me.id == 1 && d.session.base() == "http://127.0.0.1:9" && d.guilds.iter().any(|g| g.id == "qa-guild")
            })
            .map(|d| d.me.id)
        else {
            return;
        };
        // Only the inert benchmark session simulates an available directory.
        self.realtime.status = crate::gateway::ConnectionStatus::Connected;
        self.realtime.snapshot_ready = true;
        self.sync_room_scope(cx);
        self.open_discovery_appeal("78012014", &json!({
            "id":"932", "guild_id":"78012014", "guild_name":"Jubbio Türkiye", "user_id":account,
            "active":true, "decision":"pending", "reply":"", "reason":"Yasağımın tekrar incelenmesini rica ediyorum."
        }), cx);
    }

    pub(crate) fn discovery_appeal_page(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self
            .guild_community
            .appeals
            .as_ref()
            .filter(|a| a.discovery && self.appeal_available(a))?;
        let (item, input) = state.items.first()?;
        let editable = item.active && item.decision.is_empty();
        let red = Theme::status_error();
        let heading = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .mb(px(8.))
            .child(
                div()
                    .size(px(44.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(12.))
                    .bg(alpha(red, 0.1))
                    .child(icon("icons/solar-shield-cross-bold-duotone.svg", 28., red)),
            )
            .child(
                column()
                    .gap(px(2.))
                    .flex_1()
                    .min_w_0()
                    .child(note(item.guild_name.clone()).text_size(px(14.)).truncate())
                    .child(
                        note(tr("guildTools.bannedTitle"))
                            .text_size(px(18.))
                            .line_height(px(24.))
                            .text_color(Theme::text_primary())
                            .font(inter(FontWeight::BOLD)),
                    ),
            );
        let mut card = column()
            .max_w(px(448.))
            .min_w_0()
            .flex_none()
            .my_auto()
            .rounded(px(16.))
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_raised())
            .shadow_lg()
            .p(px(if self.viewport_w < 640. { 20. } else { 24. }))
            .debug_selector(|| "discovery-appeal".into())
            .child(heading);
        if editable {
            card = card.child(
                note(tr("guildTools.bannedDescription"))
                    .text_size(px(14.))
                    .line_height(px(22.))
                    .mb(px(8.)),
            );
        } else {
            let (symbol, key) = match item.decision.as_str() {
                "pending" => ("icons/solar-clock-circle-bold-duotone.svg", "guildTools.pending"),
                "rejected" => ("icons/solar-forbidden-bold-duotone.svg", "guildTools.rejected"),
                _ => return None,
            };
            card = card.child(
                row()
                    .gap(px(8.))
                    .debug_selector(|| format!("discovery-appeal-{}", item.decision))
                    .child(icon(symbol, 20., Theme::text_tertiary()))
                    .child(
                        note(tr(key))
                            .text_size(px(14.))
                            .text_color(Theme::text_primary())
                            .font(inter(FontWeight::SEMIBOLD)),
                    ),
            );
        }
        if !item.reason.is_empty() {
            card = card.child(note(item.reason.clone()).text_size(px(14.)).line_height(px(22.)));
        }
        if !item.reply.is_empty() {
            card = card.child(
                column()
                    .p(px(12.))
                    .gap(px(4.))
                    .rounded(px(8.))
                    .bg(alpha(Theme::surface_inset(), 0.4))
                    .child(
                        note(tr("guildTools.appealReply"))
                            .text_size(px(12.))
                            .font(inter(FontWeight::SEMIBOLD)),
                    )
                    .child(note(item.reply.clone()).text_size(px(14.))),
            );
        }
        if editable {
            let text = input.read(cx).text();
            let count = text.encode_utf16().count();
            let disabled = state.busy || text.trim().is_empty() || count > 1000;
            let token = state.token;
            let back = button(
                "appeal-close",
                tr("discoverGuest.back"),
                false,
                HomeView::close_discovery_guest,
                cx,
            )
            .variant(ButtonVariant::Secondary)
            .flat()
            .icon(COMPASS)
            .into_div()
            .debug_selector(|| "discovery-appeal-back".into())
            .min_h(px(36.))
            .flex_grow();
            let send = guild_action(
                "appeal-discovery-submit",
                tr(if state.busy {
                    "common.loading"
                } else {
                    "guildTools.submit"
                }),
                "icons/solar-plain-bold-duotone.svg",
                false,
                disabled,
                move |this, _, _, cx| this.submit_appeal(token, 0, "", cx),
                cx,
            )
            .flex_grow();
            card = card
                .child(
                    column()
                        .gap(px(8.))
                        .child(
                            row()
                                .justify_between()
                                .child(
                                    note(tr("guildTools.reason"))
                                        .text_size(px(14.))
                                        .font(inter(FontWeight::MEDIUM)),
                                )
                                .child(
                                    note(format!("{count}/1000"))
                                        .text_size(px(12.))
                                        .text_color(Theme::text_muted()),
                                ),
                        )
                        .child(
                            field(input)
                                .debug_selector(|| "discovery-appeal-input".into())
                                .border_1()
                                .border_color(Theme::border_default()),
                        ),
                )
                .when(state.error, |list| {
                    list.child(note(tr("server.operationFailed")).text_color(red))
                })
                .child(row().mt(px(4.)).child(back).child(send));
        } else {
            card = card.child(
                guild_action(
                    "discovery-appeal-back",
                    tr("discoverGuest.back"),
                    COMPASS,
                    false,
                    false,
                    |this, _, _, cx| this.close_discovery_guest(cx),
                    cx,
                )
                .w_full()
                .min_h(px(40.))
                .mt(px(8.)),
            );
        }
        Some(
            div()
                .id("discovery-appeal-page")
                .size_full()
                .min_h_0()
                .min_w_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .items_center()
                .bg(Theme::surface_base())
                .p(px(16.))
                .child(card)
                .into_any_element(),
        )
    }
}
