use super::*;

impl<T: 'static> SettingPanelLayout<T> {
    pub(super) fn content_column(&mut self, cx: &mut Context<T>) -> AnyElement {
        let active_tab = self.tabs.iter().find(|tab| tab.id == self.active).cloned();
        let title_row = active_tab.filter(|tab| !tab.hide_title).map(|tab| {
            let progress = self.title_progress;
            div()
                .mb(px(48.0))
                .when(self.rtl, |d| d.flex_row_reverse().text_right())
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(
                    div()
                        .size(px(36.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(10.0))
                        .bg(alpha(Theme::surface_overlay(), 0.7))
                        .child(Self::title_tile_icon(&tab.icon)),
                )
                .child(
                    div()
                        .relative()
                        .child(
                            div()
                                .text_size(px(20.0))
                                .line_height(px(28.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::text_primary())
                                .child(SharedString::from(tab.label.clone())),
                        )
                        .child(wavy_underline(progress)),
                )
        });
        let content = self.content.take().unwrap_or_else(|| div().into_any_element());
        if self.own_scroll {
            // no scroller, scroll-spy or sticky aside: the title row stays put and the content (a virtualized list)
            // fills the rest of the column and scrolls itself
            let bar = self.dirty.then(|| self.unsaved_bar(cx));
            return div()
                .relative()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .flex()
                .flex_col()
                .bg(alpha(Theme::surface_raised(), 0.5))
                .child(
                    div().flex_1().min_h_0().w_full().flex().justify_center().child(
                        div()
                            .p(px(24.0))
                            .w_full()
                            .max_w(px(896.0))
                            .min_w_0()
                            .min_h_0()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .children(title_row)
                            .child(div().flex_1().min_h_0().w_full().flex().flex_col().child(content)),
                    ),
                )
                .children(bar)
                .into_any_element();
        }
        let scroll = self.content_scroll.clone();
        let scrolled = (-f32::from(self.content_scroll.offset().y)).max(0.0);
        let natural = ASIDE_NATURAL.with(|cell| cell.get());
        let has_sticky = self.sticky.is_some();
        let sticky_width = self.sticky_width;
        let sticky = self.sticky.take().map(|(fixed, element)| {
            // `sticky top-6`: rests at its in-flow position, then holds at `fixed` from the top.
            let top = (natural - scrolled).max(fixed);
            if let Some(width) = sticky_width {
                return div().absolute().inset_0().flex().justify_center().child(
                    div().w_full().max_w(px(896.)).px(px(24.)).flex().justify_end().child(
                        div().flex_none().w(px(width)).mt(px(top)).child(element),
                    ),
                );
            }
            // Same 2+1 column split as the page's own grid (content spans two, the aside one), so
            // the card sits exactly where the in-flow spacer column is at every panel width.
            div().absolute().inset_0().px(px(24.0)).grid().grid_cols(3).gap(px(32.0))
                .child(div().col_span(2))
                .child(
                    div()
                        .col_span(1)
                        .mt(px(top))
                        .child(div().w_full().child(element)),
                )
        });

        // every page laid out in this panel stacks its sections through `scroll_cull::page` against this scroll area
        crate::scroll_cull::page::begin(&scroll, self.active);
        let bottom_padding = if self.dirty { 80.0 } else { 24.0 };
        let direct_wheel = self.direct_wheel;
        let bar = self.dirty.then(|| self.unsaved_bar(cx));
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(alpha(Theme::surface_raised(), 0.5))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("setting-panel-content")
                            .size_full()
                            .overflow_y_scroll()
                            .when(direct_wheel, |content| content.direct_wheel_scroll())
                            .track_scroll(&scroll)
                            .child(
                                div()
                                    .w_full()
                                    .flex_none()
                                    .relative()
                                    .flex()
                                    .items_start()
                                    .justify_center()
                                    .child(
                                        div()
                                            .p(px(24.0))
                                            .pb(px(bottom_padding))
                                            .w_full()
                                            .when(!has_sticky || sticky_width.is_some(), |column| column.max_w(px(896.0)))
                                            .min_w_0()
                                            .flex_none()
                                            .relative()
                                            .block()
                                            .children(title_row)
                                            .child(
                                                div()
                                                    .relative()
                                                    .w_full()
                                                    .min_h(px(256.0))
                                                    .flex_none()
                                                    .block()
                                                    .child(content),
                                            ),
                                    ),
                            ),
                    )
                    .children(sticky)
                    .child(crate::scrollbar::div_scrollbar(
                        "setting-panel-content-scrollbar",
                        &scroll,
                    )),
            )
            .children(bar)
            .into_any_element()
    }

    /// The tile icon beside the content title: always 24px (`size-6`), accent coloured.
    pub(super) fn title_tile_icon(icon_spec: &PanelIcon) -> AnyElement {
        match icon_spec {
            PanelIcon::Svg(path, _) => icon(path, 24.0, Theme::accent_primary_text()).into_any_element(),
            PanelIcon::Image(Some(image), _) => gpui::img(image.clone()).size(px(24.0)).into_any_element(),
            PanelIcon::Image(None, _) => div().size(px(24.0)).into_any_element(),
        }
    }
}
