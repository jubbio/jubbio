use super::*;
use crate::ui::GifHover;

impl HomeView {
    pub(super) fn sidebar_suggestions(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let suggestions = self.display_sidebar().map_or(&self.home_sidebar.suggestions, |s| &s.suggestions);
        if !self.show_sidebar_suggestions() || suggestions.is_empty() { return None; }
        let suggestions = suggestions.clone();
        let dragged = self.home_sidebar.dragged.clone();
        let mut cards = Vec::new();
        for friend in suggestions {
            let id = friend.user_id;
            let meta = &friend.user_metadata;
            let name = if meta.display_name.is_empty() { &meta.username } else { &meta.display_name };
            let blocked = self.display_stores().blocked_users.contains_key(&id.to_string())
                || self.display_friends().iter().any(|f| f.friend_id == id && f.is_blocked);
            let sent = self.display_stores().outgoing_requests.contains_key(&id.to_string());
            let busy = self.home_sidebar.pending.contains(&id);
            let gif_key = format!("suggested-friend-{id}");
            let avatar = self.avatar_in_row(&gif_key, meta.avatar_url.as_deref(), name, 34.0, 12.0, None, cx);
            let playing = crate::ui::gif::hovered(&gif_key);
            let banner = meta.banner_url.as_deref().and_then(|url| self.images.get_cover_playing(url, 120, 48, playing, cx));
            let action_friend = friend.clone();
            let profile_friend = friend.clone();
            let mutual = if friend.mutual_count >= 10000 { format!("{}K", friend.mutual_count / 1000) }
                else if friend.mutual_count >= 1000 { format!("{:.1}K", friend.mutual_count as f32 / 1000.0).replace(".0K", "K") }
                else { friend.mutual_count.to_string() };
            let label = if blocked { crate::i18n::tr("friends.blockedStatus").to_owned() }
                else if friend.mutual_count > 0 { format!("{mutual} {}", crate::i18n::tr("friends.mutual")) } else { " ".to_owned() };
            let card = div().id(("suggested-friend", id as u64)).w(px(120.0)).flex_none().rounded(px(16.0))
                .gif_hover(gif_key)
                .bg(alpha(Theme::surface_overlay(), 0.6)).hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.8)))
                .cursor_pointer().relative().flex().flex_col()
                .child(div().h(px(48.0)).w_full().flex_none().rounded_t(px(16.0)).bg(Theme::surface_inset())
                    .children(banner.map(|image| crate::media::picture(image, format!("suggestion-banner-{id}")).size_full().rounded_t(px(16.0)).object_fit(gpui::ObjectFit::Cover))))
                .child(div().absolute().top(px(28.0)).left(px(40.0)).size(px(40.0)).rounded_full().border_3().border_color(Theme::border_default())
                    .flex().items_center().justify_center().bg(Theme::surface_inset()).child(avatar))
                .child(div().pt(px(24.0)).px(px(8.0)).pb(px(10.0)).flex().flex_col().items_center().gap(px(4.0))
                    .child(div().w_full().truncate().text_center().text_size(px(12.0)).line_height(px(16.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::text_primary()).child(SharedString::from(name.clone())))
                    .child(div().w_full().h(px(14.0)).truncate().text_center().text_size(px(10.0)).text_color(if blocked { Theme::destructive() } else { Theme::text_muted() }).child(SharedString::from(label)))
                    .child(div().id(("suggestion-action", id as u64)).h(px(24.0)).px(px(8.0)).mt(px(2.0)).rounded_full().flex().items_center().justify_center().gap(px(4.0))
                        .bg(if blocked { alpha(Theme::destructive(), 0.1) } else if sent { alpha(Theme::surface_inset(),0.5) } else { Theme::accent_subtle() })
                        .when(busy, |d| d.opacity(0.6)).text_size(px(9.0)).font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(if blocked { Theme::destructive() } else if sent { Theme::text_tertiary() } else { Theme::accent_primary_text() })
                        .child(if busy { crate::ui::spinner(format!("suggestion-pending-{id}"), 12.0, Theme::text_tertiary()).into_any_element() }
                            else { icon(if blocked { "icons/solar-forbidden-bold-duotone.svg" } else if sent { "icons/lucide-check.svg" } else { "icons/lucide-user-plus.svg" }, 12.0, if blocked { Theme::destructive() } else if sent { Theme::text_tertiary() } else { Theme::accent_primary_text() }).into_any_element() })
                        .child(crate::i18n::tr(if blocked { "friends.blockedStatus" } else if sent { "friends.cancelShort" } else { "friends.add" }))
                        .on_click(cx.listener(move |this, _, _, cx| { cx.stop_propagation(); if !blocked && !busy && !this.home_sidebar.dragged.get() { this.suggestion_action(action_friend.clone(), cx); } }))))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.home_sidebar.dragged.get() { return; }
                    let meta = &profile_friend.user_metadata;
                    let mut data = serde_json::json!({ "id": id, "user_id": id, "username": meta.username, "display_name": meta.display_name, "avatar_url": meta.avatar_url, "banner_url": meta.banner_url, "profile_theme": meta.profile_theme, "bio": meta.bio, "pronouns": meta.pronouns });
                    if let Some(fields) = data.as_object_mut() { fields.retain(|_, value| !value.is_null()); }
                    let user = this.stores.users.entry(id.to_string()).or_insert_with(|| serde_json::json!({}));
                    crate::wire::merge(user, &data);
                    this.open_profile_modal_for(id, false, false, cx);
                }));
            cards.push(card);
        }
        // Embla `dragFree`, no arrows: the kit's Carousel
        let carousel = crate::ui::Carousel::new("sidebar-suggestions").auto_width().drag_free().show_buttons(false)
            .gap(8.0).content_padding(4.0).drag_guard(dragged).children(cards);
        Some(div().mt(px(12.0)).flex().flex_col().gap(px(8.0))
            .child(div().px(px(4.0)).flex().items_center().justify_between()
                .child(div().text_size(px(12.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::text_secondary()).child(crate::i18n::tr("sidebar.suggestedFriends")))
                .child(div().id("suggestions-settings").size(px(24.0)).flex().items_center().justify_center().cursor_pointer()
                    .child(icon("icons/solar-settings-bold.svg",14.0,Theme::text_muted())).simple_tooltip("suggestions-settings-tip",crate::i18n::tr("settings.advanced"))
                    .on_click(cx.listener(|this, _, _, cx| { this.open_settings(cx); this.settings_select_tab(crate::user_settings::Tab::Developer,cx); }))))
            .child(carousel).into_any_element())
    }
}
