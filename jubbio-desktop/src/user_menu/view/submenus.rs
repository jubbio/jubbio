use super::*;

fn account_item(id: impl Into<SharedString>, focused: bool, busy: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id.into())
        .w_full()
        .flex_none()
        .flex()
        .when(crate::i18n::rtl(), |d| d.flex_row_reverse())
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(10.0))
        .rounded(px(4.0))
        .text_size(px(14.0))
        .line_height(px(20.0))
        .font(crate::theme::inter(FontWeight::MEDIUM))
        .text_color(Theme::text_secondary())
        .when(focused, |d| d.bg(Theme::interactive_muted()))
        .when(busy, |d| d.opacity(0.5).cursor_not_allowed())
        .when(!busy, |d| d.cursor_pointer().hover(|s| s.bg(Theme::interactive_muted())))
}

fn account_chevron() -> impl IntoElement {
    let path = if crate::i18n::rtl() {
        "icons/lucide-chevron-left.svg"
    } else {
        "icons/lucide-chevron-right.svg"
    };
    icon(path, 16.0, Theme::text_tertiary())
}

impl HomeView {
    pub(super) fn user_menu_submenu(
        &mut self,
        parent_x: f32,
        parent_w: f32,
        vw: f32,
        vh: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let sub = self.user_menu_state.sub?;
        // React portals submenus outside the themed surface, so they keep the app popover tokens.
        let sub_style = RowStyle {
            ink: Theme::text_secondary(),
            desc: Theme::text_tertiary(),
            hover: Theme::interactive_hover(),
        };
        let anchor_key = match sub {
            Submenu::Status => "self-status-trigger",
            Submenu::Accounts => "self-accounts-trigger",
            Submenu::Emoji => "self-menu-emoji",
        };
        let trigger = anchor::bounds(anchor_key)?;
        let me = self.data().map(|d| d.me.id).unwrap_or_default();
        let mut list = div()
            .id("self-submenu-list")
            .relative()
            .w_full()
            .max_h(px((vh - 32.0).min(360.0).max(32.0)))
            .overflow_y_scroll()
            .track_scroll(&self.user_menu_state.submenu_scroll)
            .p(px(6.0))
            .flex()
            .flex_col()
            .when(sub != Submenu::Accounts, |d| d.gap(px(2.0)));
        let height;
        match sub {
            Submenu::Status => {
                height = 4.0 * 62.0 + 12.0;
                for (index, (value, _, label, hint, _)) in STATUSES.into_iter().enumerate() {
                    list = list.child(
                        row(
                            format!("self-presence-{value}"),
                            tr(label),
                            Some(tr(hint)),
                            sub_style,
                        )
                        .when(crate::i18n::rtl(), |d| d.pr(px(52.0)).pl(px(32.0)))
                        .when(!crate::i18n::rtl(), |d| d.pl(px(52.0)).pr(px(32.0)))
                        .min_h(px(60.0))
                        .bg(
                            if self.status == value
                                || (self.user_menu_state.keyboard && self.user_menu_state.sub_focus == index)
                            {
                                Theme::interactive_hover()
                            } else {
                                Theme::surface_raised()
                            },
                        )
                        .child(
                            div()
                                .absolute()
                                .when(crate::i18n::rtl(), |d| d.right(px(12.0)))
                                .when(!crate::i18n::rtl(), |d| d.left(px(12.0)))
                                .top(px(16.0))
                                .child(status_image(value, 28.0)),
                        )
                        .when(self.status == value, |r| {
                            r.child(icon("icons/lucide-check.svg", 16.0, Theme::accent_primary()))
                        })
                        .on_click(cx.listener(move |this, _, _, cx| this.set_status(value, cx))),
                    );
                }
            }
            Submenu::Accounts => {
                let accounts: Vec<_> = self
                    .user_menu_state
                    .accounts
                    .iter()
                    .filter(|a| a.user_id != me)
                    .cloned()
                    .collect();
                let count = accounts.len();
                let busy = self.user_menu_state.account_busy;
                let focus = self.user_menu_state.keyboard.then_some(self.user_menu_state.sub_focus);
                height = if count == 0 { 176.0 } else { (count as f32 * 56.0 + 77.0).min(360.0) };
                if accounts.is_empty() {
                    list = list.child(
                        div()
                            .px(px(16.0))
                            .py(px(24.0))
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(8.0))
                            .text_center()
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .whitespace_normal()
                            .text_color(Theme::text_tertiary())
                            .child(
                                div()
                                    .size(px(40.0))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .bg(alpha(Theme::surface_inset(), 0.4))
                                    .child(icon("icons/solar-user-plus-bold-duotone.svg", 16.0, Theme::text_muted())),
                            )
                            .child(tr("userProfileMenu.noOtherAccounts")),
                    );
                }
                for (index, account) in accounts.into_iter().enumerate() {
                    let id = account.user_id;
                    let group: SharedString = format!("self-account-group-{id}").into();
                    let focused = focus == Some(index);
                    let face = self.account_avatar(&account, false, cx);
                    let title = account.title();
                    let mut item = account_item(format!("self-account-{id}"), focused, busy)
                        .group(group.clone())
                        .debug_selector(move || format!("self-account-{id}"))
                        .child(face)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .when(crate::i18n::rtl(), |d| d.mr(px(4.0)).text_right())
                                .when(!crate::i18n::rtl(), |d| d.ml(px(4.0)))
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .truncate()
                                        .when(crate::i18n::content_rtl(&title), |d| d.text_right())
                                        .child(crate::name_style::name(id, title)),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .line_height(px(16.0))
                                        .text_color(Theme::text_tertiary())
                                        .truncate()
                                        .child(format!("@{}", account.username)),
                                ),
                        );
                    if busy {
                        item = item.child(jubbio_ui::spinning(
                            format!("account-switching-{id}"),
                            "icons/solar-refresh-bold-duotone.svg",
                            16.0,
                            Theme::text_tertiary(),
                        ));
                    } else if self.user_menu_state.removing == Some(id) {
                        item = item
                            .child(
                                icon_button(
                                    format!("account-remove-yes-{id}"),
                                    "icons/solar-check-bold-duotone.svg",
                                    12.0,
                                    tw::red_400(),
                                )
                                .size(px(24.0))
                                .bg(alpha(tw::red_500(), 0.2))
                                .hover(|s| s.bg(alpha(tw::red_500(), 0.3)))
                                .simple_tooltip(format!("account-remove-yes-tip-{id}"), tr("userProfileMenu.yesRemove"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.remove_menu_account(id, cx);
                                })),
                            )
                            .child(
                                icon_button(
                                    format!("account-remove-no-{id}"),
                                    "icons/lucide-x.svg",
                                    12.0,
                                    Theme::text_tertiary(),
                                )
                                .size(px(24.0))
                                .when(crate::i18n::rtl(), |d| d.mr(px(-4.0)))
                                .when(!crate::i18n::rtl(), |d| d.ml(px(-4.0)))
                                .bg(alpha(Theme::surface_inset(), 0.5))
                                .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.8)))
                                .simple_tooltip(format!("account-remove-no-tip-{id}"), tr("userProfileMenu.cancel"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.user_menu_state.removing = None;
                                    cx.notify();
                                })),
                            );
                    } else {
                        item = item
                            .on_click(cx.listener(move |this, _, _, cx| this.switch_menu_account(id, cx)))
                            .child(
                                icon_button(
                                    format!("account-remove-{id}"),
                                    "icons/solar-trash-bin-trash-bold-duotone.svg",
                                    18.0,
                                    Theme::text_secondary(),
                                )
                                .opacity(if focused { 1.0 } else { 0.0 })
                                .hover(|s| s.bg(alpha(tw::red_500(), 0.15)))
                                .group_hover(group, |s| s.opacity(1.0))
                                .simple_tooltip(format!("account-remove-tip-{id}"), tr("userProfileMenu.removeAccount"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.user_menu_state.removing = Some(id);
                                    cx.notify();
                                })),
                            )
                            .when_some(self.menu_account_count(id), |row, (count, label)| {
                                row.child(account_badge(format!("account-unread-{id}"), count, label))
                            })
                            .child(account_chevron());
                    }
                    list = list.child(item);
                }
                if count != 0 {
                    list = list.child(separator(Theme::border_subtle()).my(px(6.0)).mx(px(-6.0)));
                }
                list = list.child(
                    account_item("self-add-account", focus == Some(count), busy)
                        .debug_selector(|| "self-add-account".into())
                        .gap(px(12.0))
                        .child(
                            div()
                                .size(px(32.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(8.0))
                                .bg(alpha(Theme::accent_primary(), 0.2))
                                .child(icon("icons/solar-user-plus-bold-duotone.svg", 16.0, Theme::accent_primary_text())),
                        )
                        .child(div().flex_1().min_w_0().truncate()
                            .when(crate::i18n::rtl(), |d| d.text_right()).child(tr("userProfileMenu.addAccount")))
                        .child(account_chevron())
                        .on_click(cx.listener(|this, _, _, cx| this.open_add_account_login(cx))),
                );
            }
            Submenu::Emoji => {
                height = 320.0;
                list = list.child(self.user_menu_emoji(window, cx));
            }
        }
        let measured = self
            .user_menu_state
            .submenu_measure
            .filter(|(kind, _)| *kind == sub)
            .map(|(_, height)| height);
        let weak = cx.entity().downgrade();
        list = list.child(
            canvas(
                move |bounds, window, cx| {
                    let height = f32::from(bounds.size.height) + if sub == Submenu::Accounts { 0.0 } else { 2.0 };
                    let changed = weak.update(cx, |this, cx| {
                        if this.user_menu_state.sub == Some(sub)
                            && this
                                .user_menu_state
                                .submenu_measure
                                .is_none_or(|(kind, old)| kind != sub || (old - height).abs() > 0.5)
                        {
                            this.user_menu_state.submenu_measure = Some((sub, height));
                            cx.notify();
                            return true;
                        }
                        false
                    });
                    if changed.unwrap_or(false) {
                        window.on_next_frame(|window, _| window.refresh());
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        );
        let geometry::Rect { x, y, width, .. } = geometry::submenu(
            geometry::Rect {
                x: parent_x,
                y: 0.0,
                width: parent_w,
                height: 0.0,
            },
            f32::from(trigger.top()),
            measured.unwrap_or(height),
            (vw, vh),
            crate::i18n::rtl(),
        );
        Some(
            deferred(
                anchored().position(point(px(x), px(y))).anchor(Corner::TopLeft).child(
                    div()
                        .id("self-submenu-panel")
                        .w(px(width))
                        .opacity(if measured.is_some() { 1.0 } else { 0.0 })
                        .when(sub == Submenu::Accounts, |d| d.rounded(px(6.0)).bg(crate::theme::popup_surface()))
                        .when(sub != Submenu::Accounts, |d| {
                            d.rounded(px(8.0)).border_1().border_color(Theme::border_default())
                                .bg(Theme::surface_raised()).shadow_lg()
                        })
                        .occlude()
                        .on_hover(cx.listener(|this, over, _, cx| this.submenu_hover(None, *over, cx)))
                        .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                            if event.pressed_button.is_none()
                                && (!this.user_menu_state.submenu_hovered || this.user_menu_state.keyboard)
                            {
                                this.submenu_hover(None, true, cx);
                                cx.notify();
                            }
                        }))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                        .child(list),
                ),
            )
            .with_priority(181)
            .into_any_element(),
        )
    }

    fn user_menu_emoji(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let search = self
            .user_menu_state
            .emoji_search
            .as_ref()
            .map(|i| i.read(cx).text().to_lowercase())
            .unwrap_or_default();
        let mut choices: Vec<(String, String)> = include_str!("../../chat/emoji_data.tsv")
            .lines()
            .filter_map(|line| {
                let mut parts = line.split('\t');
                let kind = parts.next()?;
                let name = parts.next()?;
                if kind != "P" || !name.contains(&search) {
                    return None;
                }
                Some((name.to_owned(), crate::chat::emoji::native(name)?.to_owned()))
            })
            .collect();
        for emojis in self.stores.guild_emojis.values() {
            for (id, emoji) in emojis {
                let name = emoji["name"].as_str().unwrap_or_default();
                if name.to_lowercase().contains(&search) {
                    choices.push((
                        name.to_owned(),
                        format!("<{}:{name}:{id}>", if emoji["animated"] == true { "a" } else { "" }),
                    ));
                }
            }
        }
        let count = choices.len().div_ceil(8);
        let choices = std::rc::Rc::new(choices);
        let grid = gpui::uniform_list(
            "self-status-emojis",
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|r| {
                        let mut row = div().h(px(32.0)).flex().items_center();
                        for (index, (name, value)) in choices.iter().enumerate().skip(r * 8).take(8) {
                            let value = value.clone();
                            let picture_url = if value.starts_with('<') {
                                let id = value.trim_end_matches('>').rsplit(':').next().unwrap_or_default();
                                crate::chat::emoji::guild_emoji_url(id, value.starts_with("<a:"))
                            } else {
                                crate::chat::emoji::twemoji_url(&value)
                            };
                            let picture = this.images.get_fit(&picture_url, 22, cx);
                            row = row.child(
                                div()
                                    .id(("self-emoji-choice", index))
                                    .size(px(32.0))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(6.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(Theme::interactive_hover()))
                                    .simple_tooltip(format!("self-emoji-tip-{index}"), name.clone())
                                    .children(picture.map(|i| img(i).size(px(22.0)).object_fit(ObjectFit::Contain)))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.user_menu_state.emoji = value.clone();
                                        this.user_menu_state.sub = None;
                                        cx.notify();
                                    })),
                            );
                        }
                        row
                    })
                    .collect()
            }),
        )
        .h(px(264.0))
        .w_full();
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .children(
                self.user_menu_state
                    .emoji_search
                    .as_ref()
                    .map(|i| crate::ui::Field::new("self-emoji-search", i).box_height(32.0)),
            )
            .child(grid)
            .into_any_element()
    }
}

#[cfg(test)]
#[gpui::test]
fn account_switcher_keeps_badges_in_rows_and_hides_them_during_switch(cx: &mut gpui::TestAppContext) {
    use crate::navigation::{suggestion_fixture, suggestion_response, SuggestionServer};
    let server = SuggestionServer::with_response(|path| match path {
        "/api/v1/auth/accounts/unread/desktop" => ("200 OK", serde_json::json!({"counts":{"42":19,"43":104}})),
        _ => suggestion_response(path),
    });
    let (view, cx) = suggestion_fixture(cx, &server);
    let paint = |cx: &mut gpui::VisualTestContext| {
        for _ in 0..2 {
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear();
            });
        }
    };
    view.update(cx, |home, cx| {
        home.bench_account_switcher(cx);
        home.user_menu_state.accounts[1].display_name = Some("Merve ".repeat(16));
        home.user_menu_state.removing = Some(42);
        cx.notify();
    });
    paint(cx);
    assert!(cx.debug_bounds("account-unread-total").is_some());
    assert!(cx.debug_bounds("account-unread-42").is_none());
    let row = cx.debug_bounds("self-account-43").unwrap();
    let badge = cx.debug_bounds("account-unread-43").unwrap();
    assert!(badge.left() >= row.left() && badge.right() <= row.right());
    assert!(badge.top() >= row.top() && badge.bottom() <= row.bottom());
    assert!(cx.debug_bounds("self-add-account").unwrap().top() >= row.bottom());
    view.update(cx, |home, cx| {
        home.user_menu_state.removing = None;
        home.user_menu_state.account_busy = true;
        cx.notify();
    });
    paint(cx);
    assert!(cx.debug_bounds("self-account-43").is_some());
    for key in ["account-unread-total", "account-unread-42", "account-unread-43"] {
        assert!(cx.debug_bounds(key).is_none());
    }
    view.update(cx, |home, cx| {
        home.user_menu_state.account_busy = false;
        cx.notify();
    });
    paint(cx);
    assert!(cx.debug_bounds("account-unread-42").is_some());
    assert!(cx.debug_bounds("account-unread-43").is_some());
}
