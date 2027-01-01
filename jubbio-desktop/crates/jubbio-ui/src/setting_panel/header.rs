use super::*;

impl<T: 'static> SettingPanelLayout<T> {
    pub(super) fn header(&mut self, cx: &mut Context<T>) -> AnyElement {
        let on_close = self.on_close.clone();
        let on_copy = self.on_copy.clone();
        let title_icon = self.title_icon.take();
        let title = SharedString::from(self.title.clone());
        let id = SharedString::from(self.entity_id.clone());
        let copied = self.copied;
        div()
            .p(px(12.0))
            .pb_0()
            .mb(px(12.0))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .flex()
                    .items_center()
                    .when(self.rtl, |d| d.flex_row_reverse())
                    .justify_between()
                    .px(px(12.0))
                    .py(px(6.0))
                    .rounded(px(14.0))
                    .border_1()
                    .border_color(Theme::border_default())
                    .bg(alpha(Theme::surface_raised(), 0.7))
                    .child(
                        div()
                            .flex()
                            .min_w_0()
                            .items_center()
                            .when(self.rtl, |d| d.flex_row_reverse())
                            .gap(px(14.0))
                            .child(
                                div()
                                    .flex()
                                    .min_w_0()
                                    .items_center()
                                    .when(self.rtl, |d| d.flex_row_reverse())
                                    .gap(px(10.0))
                                    .children(title_icon.map(|icon_el| {
                                        div()
                                            .size(px(28.0))
                                            .flex_none()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded(px(8.0))
                                            .overflow_hidden()
                                            .border_1()
                                            .border_color(Theme::border_default())
                                            .bg(Theme::surface_overlay())
                                            .child(icon_el)
                                    }))
                                    .child(
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(px(16.0))
                                            .line_height(px(24.0))
                                            .font(crate::theme::inter(FontWeight::MEDIUM))
                                            .text_color(Theme::text_primary())
                                            .child(title),
                                    ),
                            )
                            .child(
                                div()
                                    .id("setting-panel-copy-id")
                                    .flex()
                                    .min_w_0()
                                    .items_center()
                                    .gap(px(6.0))
                                    .px(px(10.0))
                                    .py(px(6.0))
                                    .rounded(px(10.0))
                                    .bg(alpha(Theme::surface_overlay(), 0.6))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(Theme::surface_overlay()))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .line_height(px(16.0))
                                            .font(crate::theme::inter(FontWeight::MEDIUM))
                                            .text_color(Theme::text_secondary())
                                            .child("ID:"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .line_height(px(16.0))
                                            .text_color(Theme::text_muted())
                                            .child(id),
                                    )
                                    .child(if copied {
                                        icon("icons/lucide-check.svg", 14.0, Theme::accent_primary_text())
                                    } else {
                                        icon("icons/solar-copy-bold-duotone.svg", 14.0, Theme::text_tertiary())
                                    })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        if let Some(copy) = &on_copy {
                                            copy(this, window, cx);
                                        }
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .when(self.rtl, |d| d.flex_row_reverse())
                            .gap(px(12.0))
                            .child(crate::Kbd::new("ESC"))
                            .child(
                                div()
                                    .id("setting-panel-close")
                                    .size(px(36.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .border_1()
                                    .border_color(Theme::border_default())
                                    .bg(alpha(Theme::surface_raised(), 0.7))
                                    .cursor_pointer()
                                    .hover(|s| {
                                        s.border_color(Theme::border_strong())
                                            .bg(alpha(Theme::surface_overlay(), 0.7))
                                    })
                                    .child(icon("icons/lucide-x.svg", 16.0, Theme::text_secondary()))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        if let Some(close) = &on_close {
                                            close(this, window, cx);
                                        }
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }
}
