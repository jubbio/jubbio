//! Reaction detail dialog (React `ReactionsDialog.tsx`): a two-pane modal listing every emoji a
//! message was reacted with (left) and, for the selected emoji, the users who reacted (right). In a
//! guild channel a user with MANAGE_MESSAGES gets per-user and per-emoji remove buttons (React
//! `adminRemoveReaction` / `adminRemoveAllReactionsForEmoji`).
//!
//! Opened from the reaction hover popup (clicking the popup card), as on the web — left-click on
//! the chip stays the toggle. The right pane's user list is virtualized (`uniform_list`) since a
//! reaction can have very many reactors.
//!
//! Users are paged by cursor: the next page loads when the list scrolls within 10 rows of its end.
use crate::app_api::AppApi;
use crate::home::{Fetch, HomeView};
use crate::rest::reactions::{ReactionEmoji, ReactionUser};
use crate::theme::{alpha, tw, Theme};
use crate::ui::dialog::Dialog;
use crate::ui::{icon, SimpleTooltip};
use crate::ui::tooltip::Side;
use gpui::{div, img, prelude::*, px, uniform_list, AnyElement, Context, ElementId, FontWeight, ObjectFit, SharedString};

/// Open/close + loaded state of the reactions dialog.
pub struct ReactionsDialogState {
    pub message_id: String,
    /// Guild + channel context, used for admin removals (`None` guild in a DM = no admin controls).
    pub guild_id: Option<String>,
    pub channel_id: String,
    /// Whether the current user can manage messages here (guild channel + MANAGE_MESSAGES/owner).
    pub can_manage: bool,
    /// All emojis on the message with their counts (left pane).
    pub emojis: Fetch<Vec<ReactionEmoji>>,
    /// The emoji whose users are shown in the right pane.
    pub selected: String,
    /// Users who reacted with `selected` (right pane).
    pub users: Fetch<Vec<ReactionUser>>,
    /// Scroll handle for the virtualized user list (a reaction can have very many reactors).
    pub users_scroll: gpui::UniformListScrollHandle,
    /// Cursor of the next page of users for `selected` (`None` = no more), and a page request flag.
    pub next_cursor: Option<String>,
    pub loading_more: bool,
}

impl HomeView {
    /// Open the reactions dialog for `message_id`, focused on `emoji`, and load its details.
    pub(crate) fn open_reactions_dialog(&mut self, message_id: String, emoji: String, cx: &mut Context<Self>) {
        let Some((guild, channel)) = self.open_scope() else {
            return;
        };
        let can_manage = guild.is_some() && self.can_manage_messages();
        self.reactions_dialog = Some(ReactionsDialogState {
            message_id: message_id.clone(),
            guild_id: guild,
            channel_id: channel,
            can_manage,
            emojis: Fetch::Loading,
            selected: emoji.clone(),
            users: Fetch::Loading,
            users_scroll: gpui::UniformListScrollHandle::new(),
            next_cursor: None,
            loading_more: false,
        });
        self.load_reaction_details(message_id, Some(emoji), true, cx);
        cx.notify();
    }

    pub(crate) fn close_reactions_dialog(&mut self, cx: &mut Context<Self>) {
        if self.reactions_dialog.take().is_some() {
            cx.notify();
        }
    }

    /// One reactor row for the virtualized user list: avatar + name + @username, and (for a manager
    /// in a guild channel) a per-user remove button. Fixed 48px tall so `uniform_list` can size it.
    fn reaction_user_row(&mut self, user: &ReactionUser, index: usize, can_manage: bool, cx: &mut Context<Self>) -> AnyElement {
        let name = user.display_name.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| user.username.clone());
        let face = self.avatar(user.avatar_url.as_deref(), &name, 36.0, 14.0, cx);
        let face = crate::profile_effects::avatar(user.user_id, 36., face, false);
        let mut row = div()
            .w_full()
            .h(px(48.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(14.0))
            .child(div().size(px(36.0)).flex_none().child(face))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(13.0))
                            .line_height(px(18.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .truncate()
                            .child(crate::name_style::name(user.user_id, name)),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(Theme::text_muted())
                            .truncate()
                            .child(SharedString::from(format!("@{}", user.username))),
                    ),
            );
        if can_manage {
            let rm_user = user.user_id;
            row = row.child(
                div()
                    .id(ElementId::Name(format!("rx-user-rm-{index}").into()))
                    .size(px(28.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(alpha(tw::red_500(), 0.15)))
                    .child(icon("icons/lucide-x.svg", 13.0, Theme::text_muted()))
                    .on_click(cx.listener(move |view, _, _, cx| view.admin_remove_reaction(rm_user, cx)))
                    .simple_tooltip_at(
                        format!("rx-user-rm-tip-{index}"),
                        [SharedString::from(crate::i18n::tr("chat.removeReaction"))],
                        Side::Top,
                    ),
            );
        }
        row.into_any_element()
    }

    /// Select another emoji in the left pane and (re)load its users.
    fn select_reaction_emoji(&mut self, emoji: String, cx: &mut Context<Self>) {
        let Some(state) = self.reactions_dialog.as_mut() else { return };
        if state.selected == emoji {
            return;
        }
        state.selected = emoji.clone();
        state.users = Fetch::Loading;
        state.next_cursor = None;
        state.loading_more = false;
        let message_id = state.message_id.clone();
        cx.notify();
        self.load_reaction_details(message_id, Some(emoji), false, cx);
    }

    /// Fetch reaction details from the server. `emojis_too` also refreshes the left-pane emoji list
    /// (done on open; an emoji switch only reloads the users for the newly selected emoji).
    fn load_reaction_details(
        &mut self,
        message_id: String,
        emoji: Option<String>,
        emojis_too: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let emoji_q = emoji.clone();
        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            crate::rest::reactions::get_reaction_details(&api, &message_id, emoji_q.as_deref(), None)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.reactions_dialog.as_mut() else { return };
                // Ignore a stale response if the user switched emoji meanwhile.
                if emoji.as_deref().is_some_and(|e| e != state.selected) {
                    return;
                }
                match result {
                    Ok(details) => {
                        if emojis_too {
                            // If the dialog opened without a specific emoji, default to the first.
                            if state.selected.is_empty() {
                                if let Some(first) = details.emojis.first() {
                                    state.selected = first.emoji.clone();
                                }
                            }
                            state.emojis = Fetch::Ready(details.emojis);
                        }
                        state.users = Fetch::Ready(details.users);
                        state.next_cursor = details.page_info.has_next.then_some(details.page_info.next_cursor).flatten();
                        state.loading_more = false;
                    }
                    Err(error) => {
                        if emojis_too {
                            state.emojis = Fetch::Failed(error.message.clone());
                        }
                        state.users = Fetch::Failed(error.message);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// React `loadMoreUsers`: the next page of reactors for the selected emoji, appended without
    /// duplicates.
    fn load_more_reaction_users(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.reactions_dialog.as_mut() else { return };
        let Some(cursor) = state.next_cursor.clone() else { return };
        if state.loading_more {
            return;
        }
        state.loading_more = true;
        let (message_id, emoji) = (state.message_id.clone(), state.selected.clone());
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let (id, selected) = (message_id.clone(), emoji.clone());
        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            crate::rest::reactions::get_reaction_details(&api, &id, Some(selected.as_str()), Some(cursor.as_str()))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.reactions_dialog.as_mut().filter(|s| s.message_id == message_id && s.selected == emoji) else {
                    return;
                };
                state.loading_more = false;
                match result {
                    Ok(details) => {
                        if let Fetch::Ready(users) = &mut state.users {
                            let known: std::collections::HashSet<i64> = users.iter().map(|u| u.user_id).collect();
                            users.extend(details.users.into_iter().filter(|u| !known.contains(&u.user_id)));
                        }
                        state.next_cursor = details.page_info.has_next.then_some(details.page_info.next_cursor).flatten();
                    }
                    Err(_) => state.next_cursor = None,
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Admin: remove one user's reaction for the selected emoji (React `adminRemoveReaction`).
    fn admin_remove_reaction(&mut self, user_id: i64, cx: &mut Context<Self>) {
        let Some(state) = self.reactions_dialog.as_ref() else { return };
        let (Some(guild), channel, message_id, emoji) = (
            state.guild_id.clone(),
            state.channel_id.clone(),
            state.message_id.clone(),
            state.selected.clone(),
        ) else {
            return;
        };
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        // Optimistic local removal.
        if let Some(state) = self.reactions_dialog.as_mut() {
            if let Fetch::Ready(users) = &mut state.users {
                users.retain(|u| u.user_id != user_id);
            }
            if let Fetch::Ready(emojis) = &mut state.emojis {
                for e in emojis.iter_mut() {
                    if e.emoji == emoji {
                        e.count = (e.count - 1).max(0);
                    }
                }
                emojis.retain(|e| e.count > 0);
            }
        }
        let target = user_id.to_string();
        cx.background_spawn(async move {
            if let Ok(api) = AppApi::for_session(session, 0) {
                let _ = crate::rest::reactions::admin_remove_reaction(
                    &api, &guild, &channel, &message_id, &emoji, &target,
                );
            }
        })
        .detach();
        cx.notify();
    }

    /// Admin: remove all reactions for one emoji (React `adminRemoveAllReactionsForEmoji`).
    fn admin_remove_all_for_emoji(&mut self, emoji: String, cx: &mut Context<Self>) {
        let Some(state) = self.reactions_dialog.as_ref() else { return };
        let (Some(guild), channel, message_id) =
            (state.guild_id.clone(), state.channel_id.clone(), state.message_id.clone())
        else {
            return;
        };
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let removed = emoji.clone();
        // Optimistic local removal; if the selected emoji vanished, select the first remaining.
        if let Some(state) = self.reactions_dialog.as_mut() {
            if let Fetch::Ready(emojis) = &mut state.emojis {
                emojis.retain(|e| e.emoji != removed);
                if state.selected == removed {
                    state.selected = emojis.first().map(|e| e.emoji.clone()).unwrap_or_default();
                }
            }
            state.users = Fetch::Ready(Vec::new());
        }
        // Load the users of the newly selected emoji (if any).
        let next = self.reactions_dialog.as_ref().map(|s| s.selected.clone()).filter(|s| !s.is_empty());
        let reload_id = message_id.clone();
        let api_emoji = emoji.clone();
        cx.background_spawn(async move {
            if let Ok(api) = AppApi::for_session(session, 0) {
                let _ = crate::rest::reactions::admin_remove_all_reactions_for_emoji(
                    &api, &guild, &channel, &message_id, &api_emoji,
                );
            }
        })
        .detach();
        if let Some(next) = next {
            self.load_reaction_details(reload_id, Some(next), false, cx);
        }
        cx.notify();
    }

    /// The reaction-detail dialog overlay. `None` when the dialog is closed.
    pub(crate) fn reactions_dialog_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.reactions_dialog.as_ref()?;
        let this = cx.entity();
        let can_manage = state.can_manage;
        let selected = state.selected.clone();

        // ---- Left pane: emoji list ----
        let emoji_items: Vec<ReactionEmoji> = match &state.emojis {
            Fetch::Ready(list) => list.clone(),
            _ => Vec::new(),
        };
        let mut emoji_col = div().w(px(96.0)).flex_none().flex().flex_col().border_r_1().border_color(Theme::border_subtle());
        emoji_col = emoji_col.child(
            div()
                .h(px(40.0))
                .flex()
                .items_center()
                .justify_center()
                .border_b_1()
                .border_color(Theme::border_subtle())
                .text_size(px(12.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_muted())
                .child(SharedString::from(crate::i18n::tr("chat.reactionsLabel"))),
        );
        for (index, emoji) in emoji_items.iter().enumerate() {
            let is_active = emoji.emoji == selected;
            let url = crate::chat::messages::reaction_url(&emoji.emoji);
            let picture = url.as_deref().and_then(|u| self.images.get(u, 24, cx));
            let glyph: AnyElement = match picture {
                Some(picture) => img(picture).size(px(24.0)).object_fit(ObjectFit::Contain).into_any_element(),
                None => div()
                    .size(px(24.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(18.0))
                    .child(SharedString::from(if url.is_some() { String::new() } else { crate::chat::emoji::parse_shortcodes(&emoji.emoji) }))
                    .into_any_element(),
            };
            let pick_emoji = emoji.emoji.clone();
            let pick_this = this.clone();
            let mut row = div()
                .id(ElementId::Name(format!("rx-emoji-{index}").into()))
                .w_full()
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(12.0))
                .py(px(10.0))
                .border_l_2()
                .cursor_pointer()
                .border_color(if is_active { Theme::accent_primary() } else { gpui::transparent_black().into() })
                .when(is_active, |d| d.bg(Theme::accent_subtle()))
                .when(!is_active, |d| d.hover(|s| s.bg(Theme::interactive_muted())))
                .on_click(move |_, _, cx| {
                    pick_this.update(cx, |view, cx| view.select_reaction_emoji(pick_emoji.clone(), cx));
                })
                .child(glyph)
                .child(
                    div()
                        .flex_1()
                        .text_size(px(14.0))
                        .font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM)))
                        .text_color(if is_active { Theme::text_secondary() } else { Theme::text_tertiary() })
                        .child(SharedString::from(emoji.count.to_string())),
                );
            if can_manage {
                let rm_emoji = emoji.emoji.clone();
                let rm_this = this.clone();
                row = row.child(
                    div()
                        .id(ElementId::Name(format!("rx-emoji-rm-{index}").into()))
                        .size(px(20.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(alpha(tw::red_500(), 0.2)))
                        .child(icon("icons/lucide-x.svg", 11.0, Theme::text_muted()))
                        .on_click(move |_, _, cx| {
                            rm_this.update(cx, |view, cx| view.admin_remove_all_for_emoji(rm_emoji.clone(), cx));
                        }),
                );
            }
            emoji_col = emoji_col.child(row);
        }

        // ---- Right pane: user list ----
        let selected_count = emoji_items.iter().find(|e| e.emoji == selected).map(|e| e.count).unwrap_or(0);
        let header_url = crate::chat::messages::reaction_url(&selected);
        let header_glyph: AnyElement = match header_url.as_deref().and_then(|u| self.images.get(u, 16, cx)) {
            Some(picture) => img(picture).size(px(16.0)).object_fit(ObjectFit::Contain).into_any_element(),
            None => div()
                .size(px(16.0))
                .text_size(px(14.0))
                .child(SharedString::from(if header_url.is_some() { String::new() } else { crate::chat::emoji::parse_shortcodes(&selected) }))
                .into_any_element(),
        };
        let close_header = this.clone();
        let right_header = div()
            .w_full()
            .h(px(40.0))
            .flex_none()
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .border_b_1()
            .border_color(Theme::border_subtle())
            .child(header_glyph)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.0))
                    .text_color(Theme::text_muted())
                    .child(SharedString::from(format!(
                        "{} {} {}",
                        crate::i18n::tr("chat.reactedWithCount"),
                        selected_count,
                        crate::i18n::tr("chat.reactedCount")
                    ))),
            )
            .child(div().id("reactions-close").size(px(28.0)).flex_none().flex().items_center().justify_center()
                .rounded_full().cursor_pointer().bg(alpha(Theme::surface_inset(),0.5))
                .hover(|s|s.bg(alpha(Theme::surface_inset(),0.8)))
                .child(icon("icons/lucide-x.svg",18.0,Theme::text_tertiary()))
                .on_click(move|_,_,cx|{cx.stop_propagation();close_header.update(cx,|view,cx|view.close_reactions_dialog(cx));}));

        // `relative` so the thin overlay scrollbar can sit over the virtualized list; the list
        // itself owns the scrolling (uniform_list), so this container does not scroll.
        let mut user_list = div().id("rx-users").relative().flex_1().flex().flex_col().overflow_hidden();
        match &state.users {
            Fetch::Ready(users) if users.is_empty() => {
                user_list = user_list.child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(13.0))
                        .text_color(Theme::text_muted())
                        .child(SharedString::from(crate::i18n::tr("chat.userNotFound"))),
                );
            }
            Fetch::Ready(users) if !users.is_empty() => {
                // Virtualized: a reaction can have very many reactors, so only the viewport's rows
                // are mounted (same pattern as create_group.rs's member list). Each row is a fixed
                // 48px so uniform_list measures row 0 and lays the rest out from it.
                let rows: Vec<ReactionUser> = users.clone();
                let scroll = state.users_scroll.clone();
                let list = uniform_list(
                    "rx-users-list",
                    rows.len(),
                    cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                        // React `handleScroll`: fetch the next page when within 10 rows of the end.
                        if range.end + 10 > rows.len() {
                            this.load_more_reaction_users(cx);
                        }
                        range
                            .map(|i| this.reaction_user_row(&rows[i], i, can_manage, cx))
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(scroll.clone())
                .py(px(4.0))
                .size_full();
                user_list = user_list.child(list).child(crate::ui::scrollbar(
                    "rx-users-scrollbar",
                    crate::ui::ScrollMetrics::from_uniform(&scroll),
                    crate::ui::ScrollTarget::Uniform(scroll.clone()),
                ));
            }
            Fetch::Ready(_) => {}
            Fetch::Failed(_) => {
                user_list = user_list.child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(13.0))
                        .text_color(tw::red_400())
                        .child(SharedString::from(crate::i18n::tr("common.error"))),
                );
            }
            Fetch::Loading => {
                user_list = user_list.child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(13.0))
                        .text_color(Theme::text_muted())
                        .child(SharedString::from(crate::i18n::tr("common.loading"))),
                );
            }
        }

        let right_col = div().h_full().flex_1().flex().flex_col().min_w(px(0.0)).child(right_header).child(user_list);

        let dismiss = this.clone();
        Some(
            Dialog::new("reactions")
                .plain()
                .show_close(false)
                .max_width(512.0)
                .dismiss_on_click()
                .on_dismiss(move |_, cx| {
                    dismiss.update(cx, |view, cx| view.close_reactions_dialog(cx));
                })
                .child(
                    div()
                        .h(px(384.0))
                        .flex()
                        .overflow_hidden()
                        .child(emoji_col)
                        .child(right_col),
                )
                .into_any_element(),
        )
    }
}
