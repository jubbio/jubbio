//! React `MemberMessageHistory`: the member's messages as cards with a channel / time header,
//! a read-only row and a "jump to message" button.
use super::*;
use crate::theme::alpha;

fn card_time(created_at: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(created_at)
        .map(|date| crate::dates::date_time(&date.with_timezone(&chrono::Local), crate::dates::DateStyle::Short))
        .unwrap_or_default()
}

impl HomeView {
    /// The gallery is a separate overlay and can outlive its source card.
    pub(crate) fn moderation_gallery_scope(&self) -> Option<(u64, Vec<String>)> {
        let state = self.message_ui.moderation.as_ref()?;
        let ids = state.history.iter()
            .filter(|m| self.moderation_row_allowed(&state.guild, m))
            .map(|m| m.id.clone()).collect();
        Some((state.instance, ids))
    }

    pub(super) fn mod_history_section(
        &mut self,
        guild: &str,
        scroll: &gpui::ScrollHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use crate::i18n::tr;
        let Some(state) = self.message_ui.moderation.as_ref() else {
            return div().into_any_element();
        };
        let (messages, busy, error, cursor) = (
            state.history.iter().filter(|m| self.moderation_row_allowed(guild, m)).cloned().collect::<Vec<_>>(),
            state.history_busy,
            state.history_error,
            state.history_cursor.is_some(),
        );
        let names: std::collections::HashMap<String, String> = self
            .known_channels(guild)
            .into_iter()
            .flatten()
            .flat_map(|category| category.channels)
            .map(|channel| (channel.id, channel.name))
            .collect();
        let mut list = div().flex().flex_col().gap(px(12.0));
        let previous_read_only = self.message_ui.read_only;
        self.message_ui.read_only = true;
        // only the cards near the viewport are built; the rest are spacers of their last height
        let cards = crate::scroll_cull::cull::rows(
            window,
            cx,
            self,
            scroll,
            "mod-history",
            &messages,
            |message| message.id.clone(),
            None,
            |this, message, cx| {
            let channel_id = message.channel_id.clone();
            let message_id = message.id.clone();
            let name = names
                .get(&channel_id)
                .cloned()
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| tr("moderation.messageHistory.channel").to_owned());
            let row = this.message_row(message, false, cx);
            div()
                    .rounded(px(10.0))
                    .overflow_hidden()
                    .border_1()
                    .border_color(Theme::border_default())
                    .bg(alpha(Theme::surface_overlay(), 0.3))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .px(px(12.0))
                            .py(px(8.0))
                            .border_b_1()
                            .border_color(Theme::border_default())
                            .text_size(px(12.0))
                            .text_color(Theme::text_tertiary())
                            .child(div().min_w_0().truncate().child(SharedString::from(format!("# {name}"))))
                            .child(div().flex_none().child(SharedString::from(card_time(&message.created_at)))),
                    )
                    .child(
                        div().py(px(8.0)).min_w_0().child(row).child(
                            div().mx(px(12.0)).child(
                                div()
                                    .id(SharedString::from(format!("mod-jump-{message_id}")))
                                    .debug_selector(|| format!("mod-history-jump-{message_id}"))
                                    .h(px(32.0))
                                    .px(px(12.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .rounded(px(8.0))
                                    .cursor_pointer()
                                    .text_size(px(14.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_secondary())
                                    .hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.5)))
                                    .child(tr("search.jumpToMessage"))
                                    .child(icon("icons/lucide-arrow-up-right.svg", 16.0, Theme::text_secondary()))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.mod_jump_to(channel_id.clone(), message_id.clone(), cx)
                                    })),
                            ),
                        ),
                    )
                    .into_any_element()
            },
        );
        list = list.children(cards);
        self.message_ui.read_only = previous_read_only;
        if !busy && !error && messages.is_empty() && !cursor {
            list = list.child(
                div()
                    .py(px(32.0))
                    .text_size(px(14.0))
                    .text_color(Theme::text_tertiary())
                    .flex()
                    .justify_center()
                    .child(tr("moderation.messageHistory.empty")),
            );
        }
        if error {
            list = list.child(
                div()
                    .py(px(12.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(Theme::text_tertiary())
                            .child(tr("moderation.messageHistory.error")),
                    )
                    .child(self.mod_history_button("mod-history-retry", "moderation.messageHistory.retry", false, cx)),
            );
        }
        if busy {
            list = list.child(
                div()
                    .py(px(24.0))
                    .flex()
                    .justify_center()
                    .child(crate::ui::spinner("moderation-history-loading", 20.0, Theme::text_tertiary())),
            );
        }
        if cursor && !busy && !error {
            list = list.child(self.mod_history_button("mod-history-more", "moderation.messageHistory.loadMore", true, cx));
        }
        div()
            .pt(px(16.0))
            .border_t_1()
            .border_color(Theme::border_default())
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .child(
                        div()
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(tr("moderation.messageHistory.title")),
                    )
                    .child(
                        div()
                            .mt(px(4.0))
                            .text_size(px(12.0))
                            .text_color(Theme::text_tertiary())
                            .child(tr("moderation.messageHistory.description")),
                    ),
            )
            .child(list)
            .into_any_element()
    }

    /// `Button variant="outline"` (small, or full width for "load more").
    fn mod_history_button(&self, id: &'static str, key: &'static str, full: bool, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id(id)
            .when(full, |d| d.w_full())
            .h(px(if full { 36.0 } else { 32.0 }))
            .px(px(16.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_overlay(), 0.3))
            .cursor_pointer()
            .hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.6)))
            .text_size(px(14.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(Theme::text_secondary())
            .child(crate::i18n::tr(key))
            .on_click(cx.listener(|this, _, _, cx| this.load_message_moderation_history(cx)))
            .into_any_element()
    }
}
