use super::*;
use crate::{
    chat::text,
    theme::{alpha, inter},
    ui::{
        action_icons,
        dialog::{dialog_footer, dialog_header, dialog_title},
        icon,
        tooltip::SimpleTooltip,
        BtnKind, Field, MenuEntry,
    },
};
use gpui::{FontWeight, SharedString};

fn state(post: &ForumPost) -> &'static str {
    if post.is_archived || post.status == ItemPostStatus::Closed {
        "closed"
    } else if post.is_locked {
        "locked"
    } else {
        "open"
    }
}

fn status_icon(status: &str) -> &'static str {
    match status {
        "locked" => action_icons::LOCK,
        "closed" => "icons/lucide-x.svg",
        _ => "icons/solar-restart-bold-duotone.svg",
    }
}

impl HomeView {
    pub(crate) fn thread_action_picked(&mut self, child: &str, action: &str, cx: &mut Context<Self>) {
        let Some(panel) = self
            .message_ui
            .tools
            .discussion
            .as_mut()
            .filter(|panel| !panel.busy && !panel.editing && panel.channel() == Some(child))
        else {
            return;
        };
        let Some(post) = panel
            .thread
            .as_ref()
            .filter(|data| data.can_manage)
            .and_then(|data| data.post.as_ref())
        else {
            return;
        };
        if action == "edit" {
            panel.title.update(cx, |input, cx| input.set_text(&post.title, cx));
            panel.editing = true;
            cx.notify();
            return;
        }
        let Some(next) = ["open", "locked", "closed"]
            .into_iter()
            .find(|status| *status == action && *status != state(post))
        else {
            return;
        };
        self.update_message_thread(Action::Set(next), cx);
    }

    pub(crate) fn message_thread_header(&mut self, post: &ForumPost, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.active_message_thread(post) {
            return None;
        }
        let panel = self.message_ui.tools.discussion.as_ref()?;
        let data = panel.thread.as_ref()?;
        let status = state(post);
        let busy = panel.busy;
        let heading = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .truncate()
                    .text_size(px(15.))
                    .line_height(px(20.))
                    .font(inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .child(post.title.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .min_w_0()
                    .gap(px(8.))
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(Theme::text_tertiary())
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .child(format!("{} {}", post.reply_count, tr("forum.replies"))),
                    )
                    .when(status != "open", |row| {
                        row.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .min_w_0()
                                .text_color(Theme::status_warning())
                                .child(icon(status_icon(status), 12., Theme::status_warning()).flex_none())
                                .child(div().min_w_0().truncate().child(tr(if status == "closed" {
                                    "conversation.closed"
                                } else {
                                    "conversation.locked"
                                }))),
                        )
                    }),
            );
        let mut header = div()
            .id("thread-header")
            .debug_selector(|| "thread-header".into())
            .flex_none()
            .min_w_0()
            .flex()
            .items_center()
            .h(px(56.))
            .gap(px(8.))
            .px(px(8.))
            .mx(px(12.))
            .mt(px(12.))
            .rounded(px(12.))
            .bg(Theme::surface_raised())
            .child(
                div()
                    .id("thread-back")
                    .debug_selector(|| "thread-back".into())
                    .size(px(36.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(Theme::border_default())
                    .bg(alpha(Theme::surface_inset(), 0.5))
                    .hover(|s| s.bg(Theme::surface_inset()))
                    .child(icon(
                        if crate::i18n::rtl() {
                            "icons/lucide-arrow-right.svg"
                        } else {
                            "icons/lucide-arrow-left.svg"
                        },
                        20.,
                        Theme::text_secondary(),
                    ))
                    .simple_tooltip("thread-back", tr("common.back"))
                    .on_click(cx.listener(|view, _, _, cx| view.dismiss_thread_panel(cx))),
            )
            .child(heading);
        if data.can_join && post.status == ItemPostStatus::Open && !post.is_archived && !panel.editing {
            let joined = data.is_joined;
            let scope = panel.scope.clone();
            let child = post.thread_channel_id.clone();
            header = header.child(
                membership_button::membership_button(joined, busy, panel.hover.preview)
                    .on_hover(cx.listener(|view, over: &bool, _, cx| {
                        let Some(panel) = view.message_ui.tools.discussion.as_mut() else {
                            return;
                        };
                        let joined = panel.thread.as_ref().is_some_and(|data| data.is_joined);
                        if panel.hover.move_pointer(*over, joined) {
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        if !busy {
                            view.set_message_thread_membership(scope.clone(), child.clone(), !joined, cx);
                        }
                    })),
            );
        }
        if data.can_manage && !panel.editing {
            let child = post.thread_channel_id.clone();
            header = header.child(
                div()
                    .id("thread-actions")
                    .debug_selector(|| "thread-actions".into())
                    .size(px(32.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .when(busy, |el| el.opacity(0.6))
                    .when(!busy, |el| {
                        el.cursor_pointer().hover(|s| s.bg(Theme::interactive_hover()))
                    })
                    .child(icon("icons/solar-menu-dots-bold.svg", 20., Theme::text_tertiary()))
                    .child(crate::ui::anchor::probe("thread-actions"))
                    .simple_tooltip("thread-actions", tr("friends.moreOptions"))
                    .on_click(cx.listener(move |view, event: &gpui::ClickEvent, window, cx| {
                        if busy {
                            return;
                        }
                        let mut items = vec![MenuEntry::item("edit", tr("common.edit")).icon(action_icons::EDIT)];
                        for (name, key) in [
                            ("open", "conversation.set_open"),
                            ("locked", "conversation.set_locked"),
                            ("closed", "conversation.set_closed"),
                        ] {
                            if status != name {
                                items.push(MenuEntry::item(name, tr(key)).icon(status_icon(name)));
                            }
                        }
                        let at = crate::ui::anchor::bounds("thread-actions")
                            .map(|b| {
                                gpui::point(
                                    (b.right() - px(crate::ui::Menu::WIDTH)).max(px(8.)),
                                    b.bottom() + px(6.),
                                )
                            })
                            .unwrap_or_else(|| event.position());
                        view.show_menu(
                            crate::menus::Owner::MessageThread(child.clone()),
                            items,
                            vec![],
                            at,
                            window,
                            cx,
                        );
                    })),
            );
        }
        Some(header.into_any_element())
    }

    fn thread_source_card(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let panel = self.message_ui.tools.discussion.as_ref()?;
        // Nothing to show when the server did not answer at all.
        if panel.thread.is_none() && panel.failed {
            return None;
        }
        let waiting = !panel.confirmed && !panel.failed;
        // Never replace the server's masked excerpt with the original message.
        // Only author/role/channel labels are taken from loaded messages.
        let excerpt = panel.thread.as_ref().map(|thread| thread.excerpt.clone()).unwrap_or_default();
        let source = panel.scope.2.clone();
        let mentions = self
            .thread_parent_rows()
            .iter()
            .find(|r| r.id == source)
            .map(|row| text::mentions_of(&row.mentions))
            .unwrap_or_default();
        let mut copy = div().flex_1().min_w_0().overflow_hidden().flex().flex_col().gap(px(2.)).child(
            div()
                .truncate()
                .text_size(px(12.))
                .font(inter(FontWeight::SEMIBOLD))
                .text_color(Theme::text_secondary())
                .child(tr("conversation.scope")),
        );
        if waiting {
            copy = copy.child(
                div().debug_selector(|| "thread-source-skeleton".into()).h(px(18.)).flex().items_center().child(
                    div().w(px(180.)).max_w_full().h(px(12.)).rounded(px(6.)).bg(alpha(Theme::surface_inset(), 0.35)),
                ),
            );
        } else if !excerpt.trim().is_empty() {
            copy = copy.child(text::message_excerpt(
                self,
                cx,
                &format!("thread-source-{source}"),
                &excerpt,
                &mentions,
                Theme::text_tertiary(),
                2,
            ));
        }
        Some(
            div()
                .id("thread-source")
                .debug_selector(|| "thread-source".into())
                .flex()
                .w_full()
                .min_w_0()
                .overflow_hidden()
                .items_center()
                .gap(px(12.))
                .px(px(12.))
                .py(px(8.))
                .rounded(px(8.))
                .cursor_pointer()
                .hover(|s| s.bg(Theme::interactive_hover()))
                .child(icon("icons/solar-reply-bold-duotone.svg", 18., Theme::text_tertiary()).flex_none())
                .child(copy)
                .child(
                    div()
                        .debug_selector(|| "thread-source-jump".into())
                        .size(px(16.))
                        .flex_none()
                        .child(icon("icons/lucide-arrow-up-right.svg", 16., Theme::text_muted())),
                )
                .on_click(cx.listener(|view, _, _, cx| view.return_to_thread_source(true, cx)))
                .into_any_element(),
        )
    }

    fn thread_retry(&self, cx: &mut Context<Self>) -> AnyElement {
        Btn::new("thread-retry", tr("conversation.retry"))
            .kind(BtnKind::Secondary)
            .icon("icons/solar-refresh-bold-duotone.svg")
            .height(32.)
            .on_click(cx.listener(|this, _, _, cx| this.update_message_thread(Action::Refresh, cx)))
            .into_any_element()
    }

    pub(crate) fn thread_source_strip(&mut self, post: &ForumPost, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.active_message_thread(post) || !self.can_read_chat_history() {
            return None;
        }
        let failed = self.message_ui.tools.discussion.as_ref()?.failed;
        Some(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .w_full()
                .min_w_0()
                .p(px(6.))
                .border_b_1()
                .border_color(Theme::border_subtle())
                .child(self.thread_source_card(cx)?)
                .when(failed, |el| el.child(self.thread_retry(cx)))
                .into_any_element(),
        )
    }

    pub(crate) fn discussion_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.thread_source_visible() {
            self.message_ui.tools.discussion = None;
            return None;
        }
        let panel = self.message_ui.tools.discussion.as_ref()?;
        if panel.channel().is_some() && !panel.editing {
            return None;
        }
        let failed = panel.failed;
        let editing = panel.editing;
        let editable = panel
            .thread
            .as_ref()
            // A message without a known thread is about to get one. The title can be typed while the server is asked.
            .map_or(!failed, |thread| if editing { thread.can_manage } else { thread.can_create });
        let asking = !panel.confirmed;
        let busy = panel.busy;
        let title = panel.title.clone();
        let label = if editing {
            "common.edit"
        } else if editable {
            "conversation.start"
        } else {
            "conversation.discussion"
        };
        let header = div()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(icon(action_icons::DISCUSSION, 24., Theme::accent_primary_text()))
            .child(dialog_title(tr(label), 18.));
        let mut body = div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(16.))
            .px(px(20.))
            .pb(px(16.))
            .text_size(px(14.))
            .text_color(Theme::text_secondary())
            .children(self.thread_source_card(cx));
        if failed {
            body = body.child(tr("chat.interaction.error")).child(self.thread_retry(cx));
        }
        let dismiss = cx.entity();
        let mut dialog = Dialog::new("message-thread-title")
            .max_width(432.)
            .header(dialog_header().pr(px(48.)).child(header))
            .on_dismiss(move |_, cx| {
                dismiss.update(cx, |this, cx| {
                    this.close_discussion(cx);
                })
            });
        if editable {
            let value = title.read(cx).text();
            let disabled = busy || asking || layout::valid_title(value).is_none();
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font(inter(FontWeight::MEDIUM))
                                    .child(tr("conversation.title")),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(Theme::text_muted())
                                    .child(SharedString::from(format!("{}/100", value.chars().count()))),
                            ),
                    )
                    .child(
                        div()
                            .debug_selector(|| "thread-title".into())
                            .child(Field::new("thread-title", &title).box_height(40.)),
                    ),
            );
            dialog = dialog.footer(
                dialog_footer()
                    .child(
                        div().flex_1().min_w_0().child(
                            Btn::new("thread-cancel", tr("common.cancel"))
                                .height(36.)
                                .kind(BtnKind::Secondary)
                                .disabled(busy)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.close_discussion(cx);
                                })),
                        ),
                    )
                    .child(
                        div().flex_1().min_w_0().child(
                            Btn::new(
                                "thread-save",
                                tr(if editing { "common.save" } else { "conversation.start" }),
                            )
                            .icon(if editing {
                                action_icons::CHECK
                            } else {
                                action_icons::DISCUSSION
                            })
                            .height(36.)
                            .disabled(disabled)
                            .on_click(cx.listener(|this, _, _, cx| this.update_message_thread(Action::SaveTitle, cx))),
                        ),
                    ),
            );
        } else if !failed {
            body = body.child(tr("conversation.cannotStart"));
        }
        Some(dialog.child(body).into_any_element())
    }
}
