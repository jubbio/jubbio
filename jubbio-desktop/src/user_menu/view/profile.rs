use super::*;

impl HomeView {
    fn self_status_emoji(&mut self, value: &str, size: f32, cx: &mut Context<Self>) -> AnyElement {
        div()
            .size(px(size))
            .flex_none()
            .children(self.profile_status_emoji(value, cx))
            .into_any_element()
    }
    pub(super) fn user_menu_profile(&mut self, width: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(me) = self.data().map(|d| d.me.clone()) else {
            return div().into_any_element();
        };
        let palette = Palette::new(me.profile_theme.as_deref());
        let name = me
            .display_name
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| me.username.clone());
        let banner_height = width * 6.0 / 16.0;
        let banner_picture = me
            .banner_url
            .as_deref()
            .filter(|u| u.starts_with("http"))
            .and_then(|u| {
                self.images
                    .get_cover_playing(u, width.ceil() as u32, banner_height.ceil() as u32, true, cx)
            });
        let mut banner = div()
            .relative()
            .w_full()
            .h(px(banner_height))
            .flex_none()
            .overflow_hidden()
            .rounded_tl(px(12.0))
            .rounded_tr(px(12.0))
            .bg(gpui::linear_gradient(
                135.0,
                gpui::linear_color_stop(alpha(Theme::accent_primary(), 0.4), 0.0),
                gpui::linear_color_stop(alpha(Theme::accent_primary(), 0.1), 1.0),
            ));
        if let Some(picture) = banner_picture {
            // As in discovery cards, the texture is already cover-cropped. Fill keeps the
            // image's paint bounds equal to the visible box, where the corner radii belong.
            banner = banner.child(
                crate::media::picture(picture, format!("self-menu-banner-{}", me.id))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Fill)
                    .rounded_tl(px(12.0))
                    .rounded_tr(px(12.0)),
            );
        } else if let Some((top, bottom)) = me.banner_url.as_deref().and_then(crate::profile_modal::banner_colors) {
            banner = banner.bg(gpui::linear_gradient(
                180.0,
                gpui::linear_color_stop(top, 0.0),
                gpui::linear_color_stop(bottom, 1.0),
            ));
        }
        let presence = match self.status {
            1 => 1,
            3 => 2,
            2 => 3,
            _ => 0,
        };
        let ring = match self.status {
            1 => tw::green_500(),
            3 => tw::yellow_500(),
            2 => tw::red_500(),
            _ => palette.raised,
        };
        let effects = crate::profile_effects::visible(me.id);
        let decorated = effects.0[1].is_some();
        let face = self.avatar_animated(me.avatar_url.as_deref(), &name, if decorated { 68. } else { 60. }, 18.0, cx);
        let avatar = div()
            .id("self-menu-avatar")
            .relative()
            .size(px(76.0))
            .flex_none()
            .p(px(4.0))
            .rounded_full()
            .when(!decorated, |d| d.bg(ring))
            .cursor_pointer()
            .child(
                div()
                    .size(px(68.0))
                    .relative()
                    .when(!decorated, |d| d.p(px(4.0)))
                    .rounded_full()
                    .bg(palette.raised)
                    .child(face)
                    .children(crate::profile_effects::frame(effects, 68., true)),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(-2.0))
                    .right(px(0.0))
                    .child(crate::ui::presence::presence_badge(
                        presence,
                        false,
                        22.0,
                        3.0,
                        palette.raised,
                    )),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.close_user_menu(window, cx);
                this.open_profile_modal_for(me.id, false, true, cx);
            }));
        let custom = self.user_menu_custom(&palette, window, cx);
        let mut info = div()
            .px(px(20.0))
            .pb(px(16.0))
            .flex()
            .flex_col()
            .flex_none()
            .child(
                div()
                    .mt(px(-40.0))
                    .relative()
                    .flex()
                    .items_start()
                    .child(avatar)
                    .child(div().mt(px(28.0)).ml(px(12.0)).flex_1().min_w_0().child(custom)),
            )
            .child(
                div()
                    .id("self-menu-name")
                    .mt(px(12.0))
                    .cursor_pointer()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(16.0))
                            .line_height(px(24.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(palette.ink)
                            .child(crate::name_style::name(me.id, name)),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .text_color(palette.soft)
                            .child(SharedString::from(format!("@{}", me.username))),
                    )
                    .children(crate::profile_theme::pronouns(me.pronouns.as_deref(), palette.ink))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.close_user_menu(window, cx);
                        this.open_profile_modal_for(me.id, false, true, cx);
                    })),
            );
        if self.user_menu_state.badges_loading || !self.user_menu_state.badges.is_empty() {
            info = info.child(
                div().mt(px(8.0)).child(
                    crate::ui::UserBadges::new(
                        "user-profile-menu",
                        me.id,
                        self.user_menu_state.badges.clone(),
                        self.user_menu_state.badges_loading,
                    )
                    .skeleton_color(alpha(palette.inset, 0.5)),
                ),
            );
        }
        if let Some(activity) = self.activity_of(me.id) {
            let card = self.activity_card("user-menu", &activity, cx);
            info = info.child(div().mt(px(12.0)).child(card));
        }
        if let Some(bio) = me.bio.filter(|b| !b.trim().is_empty()) {
            let body = crate::chat::text::pre_line(
                self,
                cx,
                "self-menu-bio",
                &crate::server_settings::decode_entities(&bio),
                crate::chat::text::Style {
                    size: 14.0,
                    color: palette.soft_body(),
                    link_color: Some(palette.link),
                    link_hover: Some(palette.link_hover),
                    ..crate::chat::text::Style::bio()
                },
                20.0,
            );
            info = info.child(
                div()
                    .mt(px(16.0))
                    .max_h(px(40.0))
                    .overflow_hidden()
                    .child(body),
            );
        }
        div()
            .flex()
            .flex_col()
            .flex_none()
            .child(banner)
            .child(info)
            .into_any_element()
    }

    fn user_menu_custom(&mut self, palette: &Palette, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let custom = self.self_custom_status().unwrap_or_default();
        if self.user_menu_state.editing {
            let Some(input) = self.user_menu_state.status_input.clone() else {
                return div().into_any_element();
            };
            let emoji = self.user_menu_state.emoji.clone();
            let clear = !crate::profile_suggestions::has_status(input.read(cx).text(), &emoji);
            let valid = !clear || crate::profile_store::has_status_text(Some(&custom));
            let emoji_picture = if emoji.is_empty() {
                icon("icons/solar-emoji-funny-circle-bold.svg", 18.0, palette.soft).into_any_element()
            } else {
                self.self_status_emoji(&emoji, 16.0, cx)
            };
            return div()
                .rounded(px(16.0))
                .bg(palette.overlay)
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(
                    div()
                        .px(px(6.0))
                        .py(px(6.0))
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            div()
                                .id("self-menu-emoji")
                                .relative()
                                .size(px(28.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .child(anchor::probe("self-menu-emoji"))
                                .child(emoji_picture)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if this.user_menu_state.sub == Some(Submenu::Emoji) {
                                        this.user_menu_state.sub = None;
                                    } else {
                                        let search =
                                            cx.new(|cx| TextInput::new(crate::i18n::tr("common.search"), false, cx));
                                        cx.subscribe(&search, |_, _, _: &crate::input::Edited, cx| cx.notify())
                                            .detach();
                                        search.read(cx).focus(window);
                                        this.user_menu_state.emoji_search = Some(search);
                                        this.user_menu_state.sub = Some(Submenu::Emoji);
                                        this.load_guild_emojis_for_picker(None, cx);
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(crate::ui::Field::new("self-custom-input", &input).box_height(28.0)),
                        )
                        .when(!emoji.is_empty(), |d| d.child(div().id("self-emoji-reset").cursor_pointer()
                    .child(icon("icons/lucide-x.svg", 12.0, palette.soft))
                    .on_click(cx.listener(|this,_,_,cx| {
                        this.user_menu_state.emoji.clear();
                        this.user_menu_state.sub = None;
                        cx.notify();
                    })))),
                )
                .child(
                    div()
                        .flex()
                        .border_t_1()
                        .border_color(palette.line_soft)
                        .child(
                            div()
                                .id("self-custom-cancel")
                                .flex_1()
                                .h(px(24.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .text_size(px(10.0))
                                .text_color(palette.ink)
                                .child(tr("userProfileMenu.cancel"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.user_menu_state.editing = false;
                                    this.user_menu_state.sub = None;
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .id("self-custom-save")
                                .flex_1()
                                .h(px(24.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(10.0))
                                .bg(palette.accent())
                                .text_color(Theme::text_on_accent())
                                .opacity(if valid { 1.0 } else { 0.4 })
                                .when(valid, |d| {
                                    d.cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| this.save_self_status(clear, cx)))
                                })
                                .child(tr(if clear { "profileExtras.clearStatus" } else { "userProfileMenu.save" })),
                        ),
                )
                .into_any_element();
        }
        let text = custom["text"].as_str().filter(|s| !s.is_empty());
        let mut bubble = div()
            .id("self-custom-bubble")
            .min_h(px(40.0))
            .rounded(px(16.0))
            .px(px(12.0))
            .py(px(8.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .bg(palette.overlay)
            .cursor_pointer()
            .text_color(palette.soft)
            .text_size(px(13.0));
        if crate::profile_store::has_status_text(Some(&custom)) {
            let text = text.unwrap_or_default();
            let emoji = custom["emoji"].as_str().unwrap_or_default();
            if !emoji.is_empty() {
                bubble = bubble.child(self.self_status_emoji(emoji, 16.0, cx));
            }
            bubble = bubble
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .whitespace_normal()
                        .line_clamp(3)
                        .line_height(px(18.0))
                        .child(SharedString::from(text.to_owned())),
                )
                .child(
                    div()
                        .id("self-custom-clear")
                        .size(px(20.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("icons/lucide-x.svg", 12.0, palette.soft))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.save_self_status(true, cx);
                        })),
                );
        } else {
            bubble = bubble
                .child(icon("icons/solar-emoji-funny-circle-bold.svg", 16.0, palette.soft))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(12.0))
                        .whitespace_normal()
                        .child(tr("userProfileMenu.customStatusPlaceholder")),
                );
        }
        bubble
            .on_click(cx.listener(|this, _, window, cx| this.edit_self_status(window, cx)))
            .into_any_element()
    }
}
