use super::*;

impl HomeView {
    pub(super) fn may_send_private(&self) -> bool {
        let state = &self.message_ui.conversation;
        state.confirmed
            && !self.private_preview_busy()
            && !self.composer_is_restricted()
            && !self.message_ui.read_only
            && self.editing.is_none()
            && self.current_pair().is_some_and(|s| self.still_current(s))
    }
    pub(super) fn openable_photo(&self, id: &str) -> bool {
        let Some(scope) = self.current_pair() else { return false };
        self.message_ui.conversation.confirmed
            && self.still_current(scope)
            && self.can_read_chat_history()
            && self.open_rows().is_some_and(|messages| {
                messages.iter().any(|m| {
                    m.id == id
                        && !m.view_once_opened
                        && m.deleted_at.is_none()
                        && matches!(m.guild_id.as_str(), "" | "0")
                        && scope.may_view(&m.channel_id, &message_author_id(m), &m.id, m.flags)
                })
            })
    }
    /// React `PrivatePhoto`: the card in the message row. `receipt` are the checks of a grouped row, inside the card.
    pub(crate) fn private_photo_card(
        &self,
        m: &Message,
        interactive: bool,
        receipt: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = m.id.clone();
        let scope = self.current_pair().cloned();
        let spent = scope
            .as_ref()
            .is_some_and(|s| self.message_ui.conversation.opens.spent(s, &id));
        let recipient = interactive
            && !self.message_ui.read_only
            && !self.message_own(m)
            && scope.as_ref().is_some_and(|s| s.channel == m.channel_id);
        let can_open = recipient && !spent && self.openable_photo(&id);
        let opened = m.view_once_opened
            || scope
                .as_ref()
                .is_some_and(|s| self.message_ui.conversation.opens.confirmed(s, &id));
        let status = if can_open {
            Some((
                crate::ui::action_icons::PREVIEW,
                "conversation.view",
                Theme::accent_primary_text(),
            ))
        } else if opened && recipient {
            Some((
                crate::ui::action_icons::CONFIRMED,
                "conversation.opened",
                Theme::text_secondary(),
            ))
        } else {
            None
        };
        let (background, ink, edge) = if can_open {
            (
                Theme::accent_primary(),
                Theme::on_accent_button(),
                crate::theme::alpha(Theme::accent_primary_text(), 0.5),
            )
        } else {
            (
                crate::theme::alpha(Theme::text_primary(), 0.1),
                Theme::text_secondary(),
                crate::theme::alpha(Theme::text_primary(), if opened { 0.25 } else { 0.2 }),
            )
        };
        let key = SharedString::from(format!("one-time-{id}"));
        let opened_key = format!("one-time-opened-{id}");
        div()
            .flex()
            .min_w_0()
            .child(
            div()
                .id(key.clone())
                .debug_selector(move || key.to_string())
                .flex()
                .items_center()
                .min_w_0()
                .gap(px(10.))
                .pl(px(10.))
                .pr(px(14.))
                .py(px(8.))
                .min_h(px(48.))
                .shadow_sm()
                .rounded(px(16.))
                .bg(Theme::surface_overlay())
                .border_1()
                .border_color(edge)
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(36.))
                        .rounded_full()
                        .bg(background)
                        .child(crate::ui::icon("icons/view-once.svg", 28., ink)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(14.))
                                .line_height(px(20.))
                                .text_color(Theme::text_primary())
                                .font(inter(FontWeight::SEMIBOLD))
                                .child(tr("conversation.photo")),
                        )
                        .when_some(status, |labels, (symbol, label, color)| {
                            labels.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .text_size(px(12.))
                                    .line_height(px(16.))
                                    .when(opened, |row| row.debug_selector(move || opened_key.clone()))
                                    .font(inter(FontWeight::MEDIUM))
                                    .text_color(color)
                                    .child(crate::ui::icon(symbol, 16., color))
                                    .child(tr(label)),
                            )
                        }),
                )
                .children(receipt)
                .when(can_open, |el| {
                    el.cursor_pointer()
                        .hover(|style| style.border_color(Theme::accent_primary_text()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.current_pair() == scope.as_ref() && this.openable_photo(&id) {
                                this.message_ui.conversation.panel = Some(Panel::Receive(id.clone()));
                                cx.notify();
                            }
                        }))
                }),
            )
            .into_any_element()
    }
    /// The photo, or the question before it, alone on the darkened window like a story.
    pub(super) fn private_photo_stage(&self, id: String, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        const TOP: f32 = 64.;
        const EDGE: f32 = 24.;
        let state = &self.message_ui.conversation;
        let white = tw::white();
        let header = div()
            .flex_none()
            .h(px(TOP))
            .pl(px(20.))
            .pr(px(64.))
            .flex()
            .items_center()
            .gap(px(10.))
            .child(crate::ui::icon("icons/view-once.svg", 28., white).flex_none())
            .child(title(tr("conversation.photo")).min_w_0().truncate().text_color(white));
        let stage = div().size_full().flex().flex_col().child(header);
        let middle = div()
            .flex_1()
            .min_h_0()
            .px(px(EDGE))
            .pb(px(EDGE))
            .flex()
            .flex_col()
            .items_center()
            .justify_center();
        if let Some(texture) = &state.texture {
            let (image, sample) = (texture.image.clone(), texture.sample);
            let size = window.viewport_size();
            // As large as the window allows. A small photo grows too, but not into a blur.
            let scale = ((f32::from(size.width) - 2. * EDGE).max(1.) / texture.width)
                .min((f32::from(size.height) - TOP - EDGE).max(1.) / texture.height)
                .min(3.);
            return stage.child(
                middle.child(
                    div()
                        .debug_selector(|| "private-photo-content".into())
                        .flex_none()
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            gpui::canvas(
                                |_, _, _| (),
                                move |bounds, _, window, _| {
                                    if sample || window.is_window_active() {
                                        let corners = gpui::Corners::all(px(12.));
                                        let _ = window.paint_image(bounds, corners, image.clone(), 0, false);
                                    }
                                },
                            )
                            .w(px(texture.width * scale))
                            .h(px(texture.height * scale)),
                        ),
                ),
            );
        }
        let enabled =
            self.current_pair().is_some_and(|scope| !state.opens.spent(scope, &id)) && self.openable_photo(&id);
        stage.child(
            middle
                .gap(px(20.))
                // optically centred in the window, not below the title
                .pb(px(TOP))
                .child(
                    div()
                        .flex_none()
                        .size(px(88.))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(crate::theme::alpha(white, 0.1))
                        .child(crate::ui::icon("icons/view-once.svg", 56., white)),
                )
                .child(
                    label(tr("conversation.warning"))
                        .max_w(px(320.))
                        .text_center()
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .text_color(crate::theme::alpha(white, 0.75)),
                )
                .child(
                    div()
                        .id("private-open")
                        .debug_selector(|| "private-open".into())
                        .min_h(px(44.))
                        .px(px(24.))
                        .py(px(10.))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(8.))
                        .bg(Theme::accent_primary())
                        .text_color(Theme::on_accent_button())
                        .font(inter(FontWeight::SEMIBOLD))
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .when(enabled, |button| {
                            button
                                .cursor_pointer()
                                .hover(|s| s.bg(Theme::accent_primary_hover()))
                                .on_click(cx.listener(move |view, _, _, cx| view.open_private(&id, cx)))
                        })
                        .when(!enabled, |button| {
                            button
                                .opacity(0.65)
                                .child(crate::ui::spinner("private-opening", 16., Theme::on_accent_button()))
                        })
                        .child(tr(if enabled { "conversation.view" } else { "auth.pleaseWait" })),
                ),
        )
    }
    fn open_private(&mut self, id: &str, cx: &mut Context<Self>) {
        if !matches!(&self.message_ui.conversation.panel,Some(Panel::Receive(target)) if target==id)
            || !self.openable_photo(id)
        {
            return;
        }
        let Some(scope) = self.current_pair().cloned() else {
            return;
        };
        let request = crate::navigation::next_request_epoch();
        if !self.message_ui.conversation.opens.begin(&scope, id, request) {
            return;
        }
        let channel = scope.channel.clone();
        let id = id.to_owned();
        let target = id.clone();
        cx.notify();
        self.run_in_background(
            move |api| {
                let response = api.private_photo_request(&channel, Some(&target), None)?;
                let status = response.status.as_u16();
                let mime = response
                    .headers
                    .get(reqwest::header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                let pixels = if status == 200 {
                    private_photo::decode(mime, &response.body)
                } else {
                    None
                };
                Ok((status, pixels))
            },
            move |this, result, cx| {
                let status = result.as_ref().ok().map(|(status, _)| *status);
                let current = this.message_ui.conversation.opens.finish(&scope, &id, request, status);
                if !current
                    || !this.still_current(&scope)
                    || !this.openable_photo(&id)
                    || !matches!(&this.message_ui.conversation.panel,Some(Panel::Receive(target)) if target==&id)
                {
                    if matches!(status, Some(200 | 410)) {
                        this.mark_private_opened(&scope, &id);
                        cx.notify();
                    }
                    return;
                }
                if let Ok((200, Some(pixels))) = result {
                    this.message_ui.conversation.texture = Some(Texture {
                        width: pixels.width() as f32,
                        height: pixels.height() as f32,
                        image: Arc::new(gpui::RenderImage::new([image::Frame::new(pixels)])),
                        sample: false,
                    });
                } else {
                    this.close_conversation_dialog(cx);
                    this.toast(
                        ToastKind::Error,
                        tr(if status == Some(410) {
                            "conversation.opened"
                        } else if !this.message_ui.conversation.opens.spent(&scope, &id) {
                            "conversation.retry"
                        } else {
                            "dm.operationFailed"
                        }),
                        "",
                        cx,
                    );
                }
                cx.notify();
            },
            cx,
        );
    }
}
