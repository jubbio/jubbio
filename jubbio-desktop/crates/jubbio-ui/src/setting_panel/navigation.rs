use super::*;

impl<T: 'static> SettingPanelLayout<T> {
    pub(super) fn tab_icon(icon_spec: &PanelIcon, color: Rgba) -> AnyElement {
        match icon_spec {
            PanelIcon::Svg(path, size) => icon(path, *size, color).into_any_element(),
            PanelIcon::Image(Some(image), size) => gpui::img(image.clone()).size(px(*size)).into_any_element(),
            PanelIcon::Image(None, size) => div().size(px(*size)).into_any_element(),
        }
    }

    /// Everything the navigation looks like, as one number (see [`Self::frozen_nav`]).
    pub(super) fn nav_key(&self, revision: u64) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        revision.hash(&mut hasher);
        self.rtl.hash(&mut hasher);
        self.active.hash(&mut hasher);
        self.active_sub.hash(&mut hasher);
        self.footer.hash(&mut hasher);
        self.danger.as_ref().map(|(heading, _)| heading).hash(&mut hasher);
        for tab in &self.tabs {
            (tab.id, &tab.label, &tab.group, &tab.sub_items, tab.premium, &tab.badge).hash(&mut hasher);
            match &tab.icon {
                PanelIcon::Svg(path, size) => (path, size.to_bits()).hash(&mut hasher),
                PanelIcon::Image(image, size) => (image.as_ref().map(|image| Arc::as_ptr(image) as usize), size.to_bits()).hash(&mut hasher),
            }
        }
        // the colours come from the theme
        for color in [Theme::surface_base(), Theme::text_primary(), Theme::text_tertiary(), Theme::accent_primary(), Theme::border_default()] {
            (color.r.to_bits(), color.g.to_bits(), color.b.to_bits(), color.a.to_bits()).hash(&mut hasher);
        }
        hasher.finish()
    }

    pub(super) fn nav(&mut self, cx: &mut Context<T>) -> AnyElement {
        let transparent = Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };
        let mut list = div().flex().flex_col().gap(px(2.0));
        let mut last_group: Option<String> = None;
        let mut first_group = true;
        for tab in &self.tabs {
            if !tab.group.is_empty() && last_group.as_deref() != Some(tab.group.as_str()) {
                let show_border = !first_group;
                first_group = false;
                last_group = Some(tab.group.clone());
                list = list.child(
                    // The `li` is one 24px line (the 13px span sits inside the 16px/24px strut); the
                    // later groups add 4px above, 2px below and a 1px top border.
                    div()
                        .when(show_border, |d| {
                            d.pt(px(4.0))
                                .pb(px(2.0))
                                .mt(px(8.0))
                                .border_t_1()
                                .border_color(Theme::border_default())
                        })
                        .child(
                            div()
                                .h(px(24.0))
                                .when(self.rtl, |d| d.justify_end().text_right())
                                .flex()
                                .items_center()
                                .text_size(px(13.0))
                                .line_height(px(18.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::text_muted())
                                .child(SharedString::from(tab.group.clone())),
                        ),
                );
            }
            let is_active = self.active == tab.id;
            let (id, premium) = (tab.id, tab.premium);
            let (border, bg, text) = if is_active {
                (
                    Theme::border_default(),
                    alpha(Theme::surface_overlay(), 0.5),
                    Theme::text_primary(),
                )
            } else if premium {
                (
                    alpha(tw::amber_500(), 0.2),
                    alpha(tw::amber_500(), 0.05),
                    Theme::text_tertiary(),
                )
            } else {
                (transparent, transparent, Theme::text_tertiary())
            };
            let icon_color = if is_active {
                Theme::accent_primary_text()
            } else if premium {
                tw::amber_400()
            } else {
                Theme::text_secondary()
            };
            let on_select = self.on_select.clone();
            list = list.child(
                div()
                    .id(ElementId::Name(SharedString::from(format!("setting-tab-{id}"))))
                    .flex()
                    .items_center()
                    .when(self.rtl, |d| d.flex_row_reverse().text_right())
                    .gap(px(10.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(border)
                    .bg(bg)
                    .p(px(6.0))
                    .text_color(text)
                    .cursor_pointer()
                    .when(!is_active && !premium, |d| {
                        d.hover(|s| {
                            s.border_color(Theme::border_default())
                                .bg(Theme::interactive_muted())
                                .text_color(Theme::text_secondary())
                        })
                    })
                    .when(!is_active && premium, |d| {
                        d.hover(|s| {
                            s.border_color(alpha(tw::amber_500(), 0.3))
                                .bg(alpha(tw::amber_500(), 0.1))
                        })
                    })
                    .child(
                        div()
                            .size(px(28.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(8.0))
                            .bg(if premium && !is_active {
                                alpha(tw::amber_500(), 0.1)
                            } else {
                                alpha(Theme::surface_overlay(), 0.7)
                            })
                            .child(Self::tab_icon(&tab.icon, icon_color)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(16.0))
                            .line_height(px(24.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .child(SharedString::from(tab.label.clone())),
                    )
                    .children(match &tab.badge {
                        PanelBadge::None => None,
                        PanelBadge::Unread(count) => Some(
                            div().mr(px(4.0)).flex_none().child(crate::UnreadBadge::mention(*count)).into_any_element(),
                        ),
                        PanelBadge::Lock => Some(
                            div().mr(px(4.0)).flex_none().child(icon("icons/solar-lock-bold-duotone.svg", 14.0, tw::amber_400())).into_any_element(),
                        ),
                        PanelBadge::Pill(text) => Some(
                            div()
                                .flex_none()
                                .flex()
                                .items_center()
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded_full()
                                .bg(alpha(tw::amber_500(), 0.15))
                                .border_1()
                                .border_color(alpha(tw::amber_500(), 0.2))
                                .text_size(px(9.0))
                                .line_height(px(12.0))
                                .font(crate::theme::inter(FontWeight::BOLD))
                                .text_color(tw::amber_400())
                                .child(SharedString::from(text.to_uppercase()))
                                .into_any_element(),
                        ),
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(select) = &on_select {
                            select(id, this, window, cx);
                        }
                    })),
            );
            if is_active && !tab.sub_items.is_empty() {
                list = list.child(self.sub_nav(tab, cx));
            }
        }

        if let Some((heading, row)) = self.danger.take() {
            let needs_heading = self.tabs.last().map(|tab| tab.group.as_str()) != Some(heading.as_str());
            if needs_heading {
                list = list.child(
                    div()
                        .pt(px(4.0))
                        .pb(px(2.0))
                        .mt(px(8.0))
                        .border_t_1()
                        .border_color(Theme::border_default())
                        .child(
                            div()
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::text_muted())
                                .child(SharedString::from(heading)),
                        ),
                );
            }
            list = list.child(row);
        }

        let footer = self.footer.take().map(|text| {
            div().pt(px(12.0)).pb(px(4.0)).flex().justify_center().child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_muted())
                    .child(SharedString::from(text)),
            )
        });
        let scroll = self.nav_scroll.clone();
        div()
            .w(px(super::NAV_WIDTH))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .bg(Theme::surface_base())
            .map(|d| if self.rtl { d.border_l_1() } else { d.border_r_1() })
            .border_color(Theme::border_default())
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("setting-panel-nav")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&scroll)
                            .p(px(16.0))
                            .flex()
                            .flex_col()
                            .child(list)
                            .children(footer),
                    )
                    .child(crate::scrollbar::div_scrollbar("setting-panel-nav-scrollbar", &scroll)),
            )
            .into_any_element()
    }

    /// `SubItemNav`: 32px rows beside a base line with the accent indicator on the active row.
    pub(super) fn sub_nav(&self, tab: &PanelTab, cx: &mut Context<T>) -> AnyElement {
        let active_index = self
            .active_sub
            .and_then(|sub| tab.sub_items.iter().position(|(id, _)| *id == sub));
        let mut rows = div()
            .map(|d| if self.rtl {
                d.mr(px(20.)).pr(px(12.)).text_right()
            } else {
                d.ml(px(20.)).pl(px(12.))
            })
            .mt(px(4.0))
            .mb(px(4.0))
            .relative()
            .flex()
            .flex_col()
            .child(
                div()
                    .absolute()
                    .map(|d| if self.rtl { d.right_0() } else { d.left_0() })
                    .top_0()
                    .bottom_0()
                    .w(px(2.0))
                    .rounded_full()
                    .bg(alpha(Theme::surface_inset(), 0.5)),
            );
        if let Some(index) = active_index {
            rows = rows.child(
                div()
                    .absolute()
                    .map(|d| if self.rtl { d.right_0() } else { d.left_0() })
                    .top(px(index as f32 * 32.0))
                    .w(px(2.0))
                    .h(px(32.0))
                    .rounded_full()
                    .bg(Theme::accent_primary())
                    .shadow(vec![gpui::BoxShadow {
                        color: gpui::hsla(0.24, 1.0, 0.52, 0.4),
                        offset: point(px(0.0), px(0.0)),
                        blur_radius: px(6.0),
                        spread_radius: px(0.0),
                    }]),
            );
        }
        for (id, label) in &tab.sub_items {
            let is_active = self.active_sub == Some(*id);
            let (id, scroll) = (*id, self.content_scroll.clone());
            rows = rows.child(
                div().h(px(32.0)).flex().items_center().child(
                    div()
                        .id(ElementId::Name(SharedString::from(format!("setting-sub-{id}"))))
                        .w_full()
                        .px(px(8.0))
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .text_size(px(13.0))
                        .line_height(px(20.0))
                        .when(is_active, |d| {
                            d.font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_primary())
                        })
                        .when(!is_active, |d| {
                            d.text_color(Theme::text_tertiary())
                                .hover(|s| s.text_color(Theme::text_secondary()))
                        })
                        .child(SharedString::from(label.clone()))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            super::sections::scroll_to_section(&scroll, id);
                            cx.notify();
                        })),
                ),
            );
        }
        rows.into_any_element()
    }
}
