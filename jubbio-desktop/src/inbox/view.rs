use super::*;
use crate::{
    theme::{alpha, tw, Theme},
    ui::{icon, MenuEntry, Side, SimpleTooltip},
};

/// Icon and colour of a notification kind: the badge on the avatar and the filter chip.
fn kind_style(kind: &str) -> (&'static str, gpui::Rgba) {
    match kind {
        "mention" => ("icons/lucide-at-sign.svg", tw::blue_400()),
        "friend" => ("icons/solar-user-plus-bold-duotone.svg", tw::emerald_400()),
        "invite" => ("icons/solar-letter-bold-duotone.svg", tw::violet_400()),
        "app" => ("icons/solar-bot-bold-duotone.svg", tw::amber_400()),
        "bookmark" => ("icons/solar-bookmark-bold-duotone.svg", tw::amber_400()),
        _ => ("icons/solar-chat-round-dots-bold.svg", Theme::accent_primary()),
    }
}

/// The popover's own strings that the shared catalogs do not have.
fn local(key: &str) -> &'static str {
    let turkish = crate::i18n::language() == "tr";
    match key {
        "emptyHint" if turkish => "Yeni bir bahsetme, istek ya da davet geldiğinde burada görünecek.",
        "emptyHint" => "New mentions, requests and invites will show up here.",
        "new" if turkish => "yeni",
        "new" => "new",
        _ => "",
    }
}
use gpui::{div, px, AnyElement, FontWeight, SharedString, Window};
impl HomeView {
    pub(crate) fn inbox_badge(&self) -> Option<AnyElement> {
        let count = self.inbox.rows.iter().filter(|row| !row.read).count();
        if count == 0 {
            return None;
        }
        Some(
            div().absolute().top(px(-2.0)).right(px(-2.0)).child(
                crate::ui::UnreadBadge::new(0, count as u64).cap(9).metrics(14.0, 14.0, 9.0, 2.0).bold().ring(Theme::surface_base(), 1.0),
            )
            .into_any_element(),
        )
    }
    pub(crate) fn inbox_menu_picked(&mut self, action: &str, cx: &mut Context<Self>) {
        if let Some((operation, id)) = action.split_once('|') {
            if matches!(operation, "view" | "dismiss") {
                self.inbox_operate(
                    if operation == "view" { "view" } else { "dismiss" },
                    vec![id.to_owned()],
                    cx,
                );
            }
            return;
        }
        if let Some(filter) = action.strip_prefix("filter:") {
            self.inbox.reset_list();
            self.inbox.filter = match filter {
                "mention" => "mention",
                "friend" => "friend",
                "invite" => "invite",
                "app" => "app",
                _ => "all",
            };
            cx.notify();
        } else if matches!(action, "view_all" | "dismiss_all") {
            self.inbox_operate(
                if action == "view_all" {
                    "view_all"
                } else {
                    "dismiss_all"
                },
                Vec::new(),
                cx,
            );
        }
    }
    pub(crate) fn inbox_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.inbox.open {
            return None;
        }
        let at = crate::ui::anchor::bounds("inbox-button")?;
        let width = 380.0_f32.min(f32::from(window.viewport_size().width) - 24.0);
        let bookmarks = self.inbox.bookmarks;
        let loading = if bookmarks {
            self.inbox.bookmarks_loading
        } else {
            self.inbox.loading
        };
        let header_button = |id: &'static str, path: &'static str| {
            div()
                .id(id)
                .relative()
                .size(px(28.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.0))
                .cursor_pointer()
                .hover(|s| s.bg(Theme::interactive_hover()))
                .child(icon(path, 20.0, Theme::text_muted()))
                .child(crate::ui::anchor::surface_probe(id))
        };
        let mut header = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(16.0))
            .pt(px(12.0))
            .pb(px(8.0));
        if bookmarks {
            header = header.child(
                header_button("inbox-back", "icons/lucide-arrow-left.svg").on_click(cx.listener(|this, _, _, cx| {
                    this.inbox.bookmarks = false;
                    this.inbox.reset_list();
                    cx.notify();
                })),
            );
        }
        let unread = self.inbox.rows.iter().filter(|row| !row.read).count();
        header = header
            .child(
                div()
                    .size(px(32.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(10.0))
                    .bg(alpha(Theme::accent_primary(), 0.14))
                    .child(icon(
                        if bookmarks { "icons/solar-bookmark-bold-duotone.svg" } else { "icons/solar-bell-bing-bold-duotone.svg" },
                        18.0,
                        Theme::accent_primary(),
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(Theme::text_primary())
                            .child(crate::i18n::tr(if bookmarks { "inbox.bookmarks" } else { "inbox.notifications" })),
                    )
                    .when(!bookmarks && unread > 0, |title| {
                        title.child(
                            div()
                                .px(px(7.0))
                                .py(px(1.0))
                                .rounded_full()
                                .bg(Theme::accent_primary())
                                .text_size(px(11.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(Theme::on_accent_button())
                                .child(SharedString::from(format!("{} {}", unread.min(99), local("new")))),
                        )
                    }),
            );
        if !bookmarks {
            header = header
                .child(
                    header_button("inbox-read-all", "icons/lucide-check-check.svg")
                        .simple_tooltip_at("inbox-read-all", [crate::i18n::tr("inbox.markAllRead")], Side::Bottom)
                        .when(unread > 0 && !self.inbox.updating, |button| {
                            button.on_click(cx.listener(|this, _, _, cx| this.inbox_menu_picked("view_all", cx)))
                        }),
                )
                .child(
                    header_button("inbox-bookmarks", "icons/solar-bookmark-bold-duotone.svg")
                        .simple_tooltip_at("inbox-bookmarks", [crate::i18n::tr("inbox.bookmarks")], Side::Bottom)
                        .on_click(cx.listener(|this, _, _, cx| this.inbox_bookmarks(false, cx))),
                )
                .child(
                    header_button("inbox-actions", "icons/lucide-ellipsis-vertical.svg").on_click(cx.listener(
                        |this, _, window, cx| {
                            let entries = vec![
                                MenuEntry::item("view_all", crate::i18n::tr("inbox.markAllRead"))
                                    .disabled(this.inbox.updating),
                                MenuEntry::separator(),
                                MenuEntry::item("dismiss_all", crate::i18n::tr("inbox.deleteAll"))
                                    .destructive()
                                    .disabled(this.inbox.updating),
                            ];
                            let at = menu_under("inbox-actions", window);
                            this.show_menu(crate::menus::Owner::Inbox, entries, Vec::new(), at, window, cx);
                        },
                    )),
                );
        }
        // filter chips: icon, label and how many unread notifications each kind has
        let filter = (!bookmarks).then(|| {
            let chips: Vec<AnyElement> = [
                ("all", "inbox.all"),
                ("mention", "inbox.mentions"),
                ("friend", "inbox.friendRequests"),
                ("invite", "inbox.communityInvites"),
                ("app", "inbox.appsBots"),
            ]
            .into_iter()
            .map(|(value, label)| {
                let selected = self.inbox.filter == value;
                let (path, color) = if value == "all" { ("icons/solar-inbox-bold-duotone.svg", Theme::accent_primary()) } else { kind_style(value) };
                let count = self.inbox.rows.iter().filter(|row| !row.read && (value == "all" || row.kind == value)).count();
                div()
                    .id(SharedString::from(format!("inbox-filter-{value}")))
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .h(px(28.0))
                    .px(px(10.0))
                    .rounded_full()
                    .border_1()
                    .cursor_pointer()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .map(|chip| {
                        if selected {
                            chip.bg(alpha(color, 0.16)).border_color(alpha(color, 0.45)).text_color(Theme::text_primary())
                        } else {
                            chip.bg(alpha(Theme::surface_overlay(), 0.5))
                                .border_color(Theme::border_default())
                                .text_color(Theme::text_secondary())
                                .hover(|style| style.bg(Theme::interactive_hover()))
                        }
                    })
                    .child(icon(path, 13.0, if selected { color } else { Theme::text_muted() }))
                    .child(crate::i18n::tr(label))
                    .when(count > 0, |chip| {
                        chip.child(
                            div()
                                .min_w(px(16.0))
                                .h(px(16.0))
                                .px(px(4.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(if selected { color } else { alpha(Theme::text_muted(), 0.25) })
                                .text_size(px(10.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(if selected { Theme::on_accent_button() } else { Theme::text_secondary() })
                                .child(SharedString::from(count.min(99).to_string())),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.inbox_menu_picked(&format!("filter:{value}"), cx)))
                    .into_any_element()
            })
            .collect();
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap(px(6.0))
                .px(px(16.0))
                .pt(px(4.0))
                .pb(px(12.0))
                .border_b_1()
                .border_color(Theme::border_default())
                .children(chips)
        });
        let source = if bookmarks {
            &self.inbox.bookmarks_rows
        } else {
            &self.inbox.rows
        };
        let mut indices = Vec::new();
        let mut keys = Vec::new();
        for (index, row) in source.iter().enumerate() {
            if bookmarks || self.inbox.filter == "all" || row.kind == self.inbox.filter {
                indices.push(index);
                keys.push(row.id.clone());
            }
        }
        self.inbox.sync_list(keys);
        let empty = indices.is_empty();
        let mut body = div().w_full().flex().flex_col().gap(px(8.0));
        if !empty {
            let max_height = (f32::from(window.viewport_size().height) * 0.65).min(400.0);
            let height = (indices.len() as f32 * 136.0 + 16.0)
                .clamp(160.0, 400.0)
                .min(max_height);
            let state = self.inbox.list.clone();
            let view = cx.entity();
            let list = gpui::list(state.clone(), move |index, _, cx| {
                view.update(cx, |this, cx| {
                    let source = if bookmarks {
                        &this.inbox.bookmarks_rows
                    } else {
                        &this.inbox.rows
                    };
                    let Some(row) = indices.get(index).and_then(|index| source.get(*index)).cloned() else {
                        return div().into_any_element();
                    };
                    div()
                        .id(SharedString::from(format!("inbox-list-item-{}", row.id)))
                        .w_full()
                        .pb(px(6.0))
                        .child(this.inbox_row(row, cx))
                        .into_any_element()
                })
            })
            .size_full()
            .pl(px(8.0))
            .pr(px(10.0))
            .pt(px(8.0));
            body = body.child(
                div()
                    .relative()
                    .w_full()
                    .h(px(height))
                    .child(list)
                    .child(crate::ui::scrollbar(
                        "inbox-scrollbar",
                        crate::ui::ScrollMetrics::from_list(&state),
                        crate::ui::ScrollTarget::List(state),
                    )),
            );
        }
        if empty && !loading {
            body = body.child(
                div()
                    .w_full()
                    .px(px(24.0))
                    .py(px(36.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .size(px(64.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(alpha(Theme::accent_primary(), 0.12))
                            .border_1()
                            .border_color(alpha(Theme::accent_primary(), 0.25))
                            .child(icon(
                                if bookmarks { "icons/solar-bookmark-bold-duotone.svg" } else { "icons/solar-check-circle-bold-duotone.svg" },
                                30.0,
                                Theme::accent_primary(),
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(Theme::text_primary())
                            .child(crate::i18n::tr(if bookmarks { "inbox.noBookmarks" } else { "inbox.allCaughtUp" })),
                    )
                    .when(!bookmarks, |state| {
                        state.child(
                            div()
                                .max_w(px(260.0))
                                .text_center()
                                .text_size(px(12.0))
                                .line_height(px(17.0))
                                .text_color(Theme::text_tertiary())
                                .child(local("emptyHint")),
                        )
                    }),
            );
        }
        if loading {
            body = body.child(crate::ui::spinner("inbox-loading", 20.0, Theme::accent_primary()));
        }
        if self.inbox.error {
            body = body.child(
                div()
                    .id("inbox-retry")
                    .p(px(10.0))
                    .cursor_pointer()
                    .text_size(px(12.0))
                    .text_color(Theme::text_link())
                    .child(crate::i18n::tr("common.retry"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.inbox.bookmarks {
                            this.inbox_bookmarks(false, cx)
                        } else {
                            this.refresh_inbox(true, cx)
                        }
                    })),
            );
        }
        if !loading
            && (if bookmarks {
                self.inbox.more
            } else {
                !self.inbox.cursors.is_empty()
            })
        {
            body = body.child(
                div()
                    .id("inbox-more")
                    .w_full()
                    .py(px(8.0))
                    .text_center()
                    .text_size(px(12.0))
                    .text_color(Theme::accent_primary_text())
                    .cursor_pointer()
                    .child(crate::i18n::tr("inbox.loadMore"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.inbox.bookmarks {
                            this.inbox_bookmarks(true, cx)
                        } else {
                            this.inbox_more(cx)
                        }
                    })),
            );
        }
        let view = cx.entity();
        Some(
            crate::ui::popover(gpui::point(at.right(), at.bottom() + px(6.0)))
                .anchor(gpui::Corner::TopRight)
                .width(px(width))
                .bare()
                .on_dismiss(move |window, cx| {
                    let on_trigger = crate::ui::anchor::bounds("inbox-button")
                        .is_some_and(|bounds| bounds.contains(&window.mouse_position()));
                    view.update(cx, |this, cx| {
                        if on_trigger || this.inbox_menu_open() {
                            return;
                        }
                        this.inbox.open = false;
                        cx.notify();
                    })
                })
                .child(
                    div()
                        .w_full()
                        .rounded(px(16.0))
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(Theme::surface_raised())
                        .shadow_2xl()
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(header)
                        .children(filter)
                        .child(body),
                )
                .into_any_element(),
        )
    }
    /// Fetches the full message of an inbox row once (replies, media and embeds are not in the summary). It is called for
    /// the first rows as soon as the inbox is loaded, so the popover opens with them already complete.
    pub(crate) fn inbox_request_preview(&mut self, item: &Item, cx: &mut Context<Self>) {
        let (Some(message_id), Some(channel)) = (item.message.clone(), item.channel.clone()) else { return };
        let key = format!("{channel}:{message_id}");
        if !self.inbox.previews_requested.insert(key.clone()) {
            return;
        }
        let (guild, request_channel, target) = (item.guild.clone(), channel.clone(), message_id.clone());
        self.run_in_background(
            move |api| {
                let query = crate::app_api::MessageQuery { around: Some(target.clone()), limit: Some(1), ..Default::default() };
                let page = match &guild {
                    Some(guild) => api.list_messages(guild, &request_channel, &query)?,
                    None => api.list_dm_messages(&request_channel, &query)?,
                };
                Ok(page.messages.into_iter().find(|message| message.id == target))
            },
            move |this, result: Result<Option<crate::app_api::Message>, crate::api::ApiError>, cx| {
                match result {
                    Ok(message) => {
                        let message = message.filter(|message| message.deleted_at.is_none());
                        if let Some(message) = &message {
                            // building the body asks for its pictures (embeds, attachments, avatars) now, not when the
                            // popover is opened
                            drop(this.message_body(message, cx));
                        }
                        this.inbox.previews.insert(key, message);
                    }
                    // never keep a preview after an authorization / deletion failure
                    Err(error) if matches!(error.status, Some(401 | 403 | 404)) => {
                        this.inbox.previews.insert(key, None);
                    }
                    // any other failure keeps the summary and is not retried while the row is drawn
                    Err(_) => {}
                }
                cx.notify();
            },
            cx,
        );
    }

    /// The message of an inbox row as the chat shows it. The summary's own fields draw it at once; the full message
    /// (replies, media and embeds are not in the summary) is fetched once and replaces it.
    fn inbox_message_preview(&mut self, item: &Item, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (Some(message_id), Some(channel)) = (item.message.clone(), item.channel.clone()) else {
            return None;
        };
        let key = format!("{channel}:{message_id}");
        self.inbox_request_preview(item, cx);
        let message = match self.inbox.previews.get(&key) {
            Some(Some(message)) => message.clone(),
            Some(None) => {
                return Some(div().px(px(12.0)).py(px(8.0)).text_size(px(12.0)).text_color(Theme::text_muted())
                    .font(crate::theme::inter(FontWeight::NORMAL))
                    .child(crate::i18n::tr("chat.messageDeleted"))
                    .into_any_element());
            }
            None => preview_fallback(item),
        };
        if crate::chat::message_policy::system_message(&message) {
            return Some(self.message_preview_body(&message, cx));
        }
        let attachment_only = message.content.is_empty() && message.attachments.is_empty() && item.raw["has_attachments"] == true;
        // A message with nothing to draw (no text, files, embeds, poll …) gets no empty grey box, but only once the full
        // message is known: the summary has no embeds, so before that an embed-only message would look empty and pop in.
        let loaded = self.inbox.previews.contains_key(&key);
        let nothing = message.content.trim().is_empty()
            && message.attachments.is_empty()
            && message.embeds.as_array().is_none_or(|embeds| embeds.is_empty())
            && message.components.as_ref().is_none_or(|components| components.is_empty())
            && message.poll.is_none()
            && message.forwarded_from.is_none()
            && !attachment_only;
        if nothing && loaded {
            return None;
        }
        Some(div().px(px(16.0)).child(self.message_preview_body(&message, cx))
            .when(attachment_only, |preview| preview.child(
                div().py(px(4.0)).text_size(px(12.0)).text_color(Theme::text_muted())
                    .child(crate::i18n::tr("chat.replyAttachment"))))
            .into_any_element())
    }
    fn inbox_row(&mut self, item: Item, cx: &mut Context<Self>) -> AnyElement {
        let bookmark = item.kind == "bookmark";
        let id = item.id.clone();
        let menu_id = id.clone();
        let jump = item.clone();
        let (kind_icon, kind_color) = kind_style(item.kind);
        let face = div()
            .relative()
            .flex_none()
            .child(self.avatar_shaped(item.avatar.as_deref(), &item.title, 38.0, 15.0, Some(10.0), cx))
            .child(
                div()
                    .absolute()
                    .bottom(px(-3.0))
                    .right(px(-3.0))
                    .size(px(18.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(kind_color)
                    .border_2()
                    .border_color(Theme::surface_raised())
                    .child(icon(kind_icon, 10.0, tw::white())),
            );
        let when = crate::inbox::model::relative_time(item.created);
        let guild = item.raw["guild_name"].as_str().map(str::to_owned).or_else(|| {
            self.data().and_then(|d| {
                d.guilds
                    .iter()
                    .find(|g| Some(&g.id) == item.guild.as_ref())
                    .map(|g| g.name.clone())
            })
        });
        let channel = item.raw["channel_name"].as_str().map(str::to_owned).or_else(|| {
            item.guild
                .as_deref()
                .and_then(|guild| self.known_channels(guild))
                .and_then(|groups| {
                    groups
                        .into_iter()
                        .flat_map(|g| g.channels)
                        .find(|c| Some(&c.id) == item.channel.as_ref())
                        .map(|c| c.name)
                })
        });
        let context = if item.kind == "friend" {
            String::new()
        } else if item.kind == "invite" {
            guild.unwrap_or_else(|| crate::i18n::tr("inbox.community").into())
        } else if item.guild.is_some() {
            [channel.map(|c| format!("#{c}")), guild]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" | ")
        } else {
            crate::i18n::tr("inbox.directMessage").into()
        };
        let action = match item.kind {
            "mention" => "inbox.mentionedYou",
            "friend" => "inbox.sentFriendRequest",
            "invite" => "inbox.invitedYou",
            "app" => "inbox.appAlert",
            _ => "inbox.sentMessage",
        };
        let mut copy = div()
            .id("inbox-open-notification")
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .text_size(px(13.0))
            .line_height(px(18.0))
            .cursor_pointer()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(3.0))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(Theme::text_primary())
                            .child(item.title.clone()),
                    )
                    .when(!bookmark, |d| {
                        d.child(div().text_color(Theme::text_secondary()).child(crate::i18n::tr(action)))
                    }),
            )
            .child(
                div()
                    .mt(px(2.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(px(11.0))
                    .text_color(Theme::text_muted())
                    .when(!context.is_empty(), |d| {
                        d.child(
                            div()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(Theme::text_secondary())
                                .child(context),
                        )
                        .child(div().size(px(3.0)).flex_none().rounded_full().bg(Theme::text_muted()))
                    })
                    .child(div().flex_none().child(when)),
            );
        copy = copy.on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            if jump.kind != "bookmark" {
                this.inbox_operate("view", vec![jump.id.clone()], cx);
            }
            this.inbox_jump(jump.clone(), cx);
        }));
        let read = item.read;
        let unread = !read && !bookmark;
        let mut row = div()
            .id(SharedString::from(format!("inbox-row-{id}")))
            .relative()
            .w_full()
            .p(px(12.0))
            .rounded(px(12.0))
            .border_1()
            .map(|row| {
                if unread {
                    row.bg(alpha(Theme::accent_primary(), 0.07)).border_color(alpha(Theme::accent_primary(), 0.22))
                } else {
                    row.border_color(gpui::rgba(0))
                }
            })
            .hover(|style| style.bg(Theme::interactive_hover()))
            .flex()
            .flex_col()
            .when(unread, |row| {
                row.child(
                    div()
                        .absolute()
                        .top(px(12.0))
                        .left(px(-1.0))
                        .w(px(3.0))
                        .h(px(22.0))
                        .rounded_r(px(3.0))
                        .bg(Theme::accent_primary()),
                )
            })
            .child(
                div().flex().items_start().gap(px(12.0)).child(face).child(copy).child(
                    div()
                        .id(SharedString::from(format!("inbox-item-actions-{id}")))
                        .relative()
                        .size(px(20.0))
                        .cursor_pointer()
                        .child(crate::ui::anchor::surface_probe(SharedString::from(format!("inbox-item-menu-{id}"))))
                        .child(icon(
                            if bookmark {
                                "icons/lucide-x.svg"
                            } else {
                                "icons/lucide-ellipsis-vertical.svg"
                            },
                            16.0,
                            Theme::text_muted(),
                        ))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            if bookmark {
                                let message = menu_id.trim_start_matches("bookmark:").to_owned();
                                let key = menu_id.clone();
                                let account = this.realtime.generation;
                                this.run_in_background(
                                    move |api| api.remove_bookmark(&message),
                                    move |this, result, cx| {
                                        if account != this.realtime.generation {
                                            return;
                                        }
                                        if result.is_ok() {
                                            this.inbox.bookmarks_rows.retain(|row| row.id != key);
                                        }
                                        cx.notify();
                                    },
                                    cx,
                                );
                            } else {
                                this.show_menu(
                                    crate::menus::Owner::Inbox,
                                    vec![
                                        MenuEntry::item(format!("view|{menu_id}"), crate::i18n::tr("inbox.markViewed"))
                                            .disabled(read || this.inbox.updating),
                                        MenuEntry::separator(),
                                        MenuEntry::item(
                                            format!("dismiss|{menu_id}"),
                                            crate::i18n::tr("inbox.deleteNotification"),
                                        )
                                        .destructive()
                                        .disabled(this.inbox.updating),
                                    ],
                                    Vec::new(),
                                    menu_under(&format!("inbox-item-menu-{menu_id}"), window),
                                    window,
                                    cx,
                                );
                            }
                        })),
                ),
            );
        let previewable = item.kind != "invite" && item.message.is_some() && item.channel.is_some()
            && matches!(item.kind, "message" | "mention" | "bookmark" | "app");
        if previewable {
            // React `InboxMessagePreview`: the chat's own message renderer in a `bg-surface-inset/70 rounded-xl py-2` box
            let preview = self.inbox_message_preview(&item, cx);
            if let Some(preview) = preview {
            row = row.child(
                div()
                    .id(SharedString::from(format!("inbox-body-{id}")))
                    .mt(px(10.0))
                    .py(px(8.0))
                    .rounded(px(12.0))
                    .bg(alpha(Theme::surface_inset(), 0.7))
                    .overflow_hidden()
                    // no inner scroller: a capped box that scrolled on its own hid the reactions below the media until the
                    // wheel moved it, and the wheel then alternated between this box and the list
                    .child(div().id(SharedString::from(format!("inbox-preview-{id}"))).child(preview)),
            );
            }
        } else if !item.body.is_empty() {
            row = row.child(
                div()
                    .id(SharedString::from(format!("inbox-body-{id}")))
                    .mt(px(10.0))
                    .rounded(px(12.0))
                    .bg(alpha(Theme::surface_inset(), 0.7))
                    .p(px(12.0))
                    .max_h(px(if bookmark { 42.0 } else { 192.0 }))
                    .overflow_y_scroll()
                    .child(crate::chat::text::pre_line(
                        self,
                        cx,
                        &format!("inbox-text-{id}"),
                        &item.body,
                        crate::chat::text::Style {
                            size: 13.0,
                            ..crate::chat::text::Style::body()
                        },
                        21.0,
                    )),
            );
        }
        if let Some(count) = item.raw["unread_count"].as_i64().filter(|n| *n > 1) {
            row = row.child(
                div()
                    .mt(px(8.0))
                    .text_size(px(11.0))
                    .text_color(Theme::text_muted())
                    .child(crate::i18n::format(
                        "inbox.messageCount",
                        &[("count", &count.to_string())],
                    )),
            );
        }
        if item.kind == "friend" {
            let mut actions = div().mt(px(12.0)).flex().gap(px(8.0));
            for accepted in [false, true] {
                let request = item.id.strip_prefix("friend:").unwrap_or_default().to_owned();
                let key = id.clone();
                actions = actions.child(
                    div()
                        .id(if accepted { "inbox-accept" } else { "inbox-decline" })
                        .flex_1()
                        .py(px(6.0))
                        .px(px(12.0))
                        .rounded(px(6.0))
                        .text_size(px(12.0))
                        .text_center()
                        .bg(if accepted {
                            Theme::accent_primary()
                        } else {
                            gpui::rgba(0)
                        })
                        .text_color(if accepted {
                            Theme::on_accent_button()
                        } else {
                            Theme::text_secondary()
                        })
                        .when(!self.inbox.updating, |d| {
                            d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                                this.inbox.updating = true;
                                let request = request.clone();
                                let key = key.clone();
                                let account = this.realtime.generation;
                                this.run_in_background(
                                    move |api| {
                                        crate::rest::friends::respond_to_friend_request(
                                            &api,
                                            &request,
                                            &if accepted {
                                                crate::rest::friends::RespondToFriendRequestStatus::Accepted
                                            } else {
                                                crate::rest::friends::RespondToFriendRequestStatus::Rejected
                                            },
                                        )
                                    },
                                    move |this, result, cx| {
                                        if account != this.realtime.generation {
                                            return;
                                        }
                                        this.inbox.updating = false;
                                        if result.is_ok() {
                                            this.stores
                                                .incoming_requests
                                                .retain(|_, row| normalize("friend", row.clone()).id != key);
                                            this.inbox.rows.retain(|row| row.id != key);
                                        } else {
                                            this.inbox.error = true;
                                        }
                                        cx.notify();
                                    },
                                    cx,
                                );
                            }))
                        })
                        .child(crate::i18n::tr(if accepted { "inbox.accept" } else { "inbox.decline" })),
                );
            }
            row = row.child(actions);
        }
        if item.kind == "invite" {
            let expired = item.raw["expired"] == true;
            row = row.child(
                div()
                    .id("inbox-view-invite")
                    .mt(px(12.0))
                    .px(px(12.0))
                    .py(px(6.0))
                    .rounded(px(6.0))
                    .text_size(px(12.0))
                    .bg(Theme::accent_subtle())
                    .text_color(Theme::accent_primary_text())
                    .child(crate::i18n::tr(if expired {
                        "inbox.inviteExpired"
                    } else {
                        "inbox.viewInvite"
                    }))
                    .when(!expired, |d| {
                        d.cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| this.inbox_jump(item.clone(), cx)))
                    }),
            );
        }
        row.into_any_element()
    }
}

/// `mapRawMessageToChat` of an inbox summary: the fields it carries, as a chat message.
fn preview_fallback(item: &Item) -> crate::app_api::Message {
    let raw = &item.raw;
    let text = |key: &str| raw[key].as_str().unwrap_or_default().to_owned();
    let content = raw["raw_content"].as_str().or_else(|| raw["content"].as_str()).unwrap_or_default().to_owned();
    let author = serde_json::from_value::<crate::app_api::UserMeta>(raw["author"].clone()).ok();
    crate::app_api::Message {
        id: item.message.clone().unwrap_or_default(),
        channel_id: item.channel.clone().unwrap_or_default(),
        guild_id: item.guild.clone().unwrap_or_default(),
        author_id: author.as_ref().map(|author| author.id.to_string()).unwrap_or_default(),
        author,
        content,
        message_type: text("type"),
        content_type: text("content_type"),
        mentions: raw["mentions"].clone(),
        created_at: chrono::DateTime::from_timestamp_millis(item.created).map(|time| time.to_rfc3339()).unwrap_or_default(),
        ..Default::default()
    }
}

/// Where a menu of the three-dot button `key` opens: right-aligned under the button (like the kit's dropdown menus), or at
/// the pointer until the button has been painted once.
fn menu_under(key: &str, window: &gpui::Window) -> gpui::Point<gpui::Pixels> {
    match crate::ui::anchor::bounds(key) {
        Some(button) => gpui::point(button.right() - px(crate::ui::Menu::WIDTH), button.bottom() + px(4.0)),
        None => window.mouse_position(),
    }
}
