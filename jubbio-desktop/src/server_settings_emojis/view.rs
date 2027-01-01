//! Emoji management uses the same grid and upload controls as stickers.
use super::*;
use crate::theme::tw;
use gpui::{linear_color_stop, linear_gradient, FontWeight, ObjectFit};

use expression::{COLS, ROW_HEIGHT};

impl HomeView {
    /// A custom emoji picture, whole, animated while shown (React renders it with a plain `<img>`).
    fn ss_emoji_picture(&mut self, url: &str, size: f32, dim: bool, key: String, cx: &mut Context<Self>) -> AnyElement {
        match self.images.get_fit_playing(url, (size * 2.0) as u32, true, cx) {
            Some(picture) => {
                let picture = crate::media::picture(picture, key)
                    .size(px(size))
                    .flex_none()
                    .object_fit(ObjectFit::Contain);
                if dim { picture.opacity(0.5).into_any_element() } else { picture.into_any_element() }
            }
            None => div().size(px(size)).flex_none().into_any_element(),
        }
    }

    pub(crate) fn ss_emojis(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.ss_emojis_ensure_loaded(cx);
        let es = self.server_settings.as_ref().unwrap().emojis.as_ref().unwrap();
        let tr = crate::i18n::tr;
        let header = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                crate::ui::SectionHeader::new(tr("serverSettings.emojis.title"))
                    .icon("icons/solar-emoji-funny-circle-bold-duotone.svg")
                    .description(tr("serverSettings.emojis.description"))
                    .element(),
            )
            .child(div().w_full().h(px(1.0)).bg(alpha(Theme::surface_overlay(), 0.7)));
        let page = div().w_full().flex().flex_col().gap(px(32.0)).child(header);
        if let Some(error) = &es.error {
            return page
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(px(12.0))
                        .text_color(Theme::danger())
                        .child(error.clone())
                        .child(
                            Button::new("ss-emoji-retry", tr("common.retry"))
                                .variant(ButtonVariant::Outline)
                                .on_click(cx.listener(|this, _, _, cx| this.ss_load_emojis(cx))),
                        ),
                )
                .into_any_element();
        }
        let Some(rows) = es.emojis.clone() else {
            return page
                .child(
                    div().py(px(80.0)).flex().justify_center().child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(12.0))
                            .child(crate::ui::spinner("ss-emoji-loading", 40.0, Theme::accent_primary_text()))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .text_color(Theme::text_tertiary())
                                    .child(tr("common.loading")),
                            ),
                    ),
                )
                .into_any_element();
        };
        let scrolls = es.scrolls.clone();
        let slots = self.ss_emoji_slots();
        let mut sections = div()
            .w_full()
            .grid()
            .grid_cols(if self.viewport_w >= 1024.0 { 2 } else { 1 })
            .items_start()
            .gap(px(24.0));
        for (index, animated) in [false, true].into_iter().enumerate() {
            let emojis = rows.iter().filter(|e| e.animated == animated).cloned().collect::<Vec<_>>();
            let mut items = emojis.iter().cloned().map(Some).collect::<Vec<_>>();
            items.resize(items.len().max(slots), None);
            let chunks = items.chunks(COLS).enumerate().map(|(i, rows)| (i, rows.to_vec())).collect::<Vec<_>>();
            let last_row = chunks.len().saturating_sub(1);
            let scroll = scrolls[index].clone();
            let build = move |this: &mut HomeView,
                              row_index: &usize,
                              row: &Vec<Option<GuildEmoji>>,
                              cx: &mut Context<HomeView>|
                  -> AnyElement {
                    let mut grid = div().w_full().h(px(ROW_HEIGHT)).flex().flex_none();
                    if *row_index != last_row {
                        grid = grid.border_b_1().border_color(Theme::border_default());
                    }
                    for col in 0..COLS {
                        let mut cell = expression::cell(col);
                        let Some(slot) = row.get(col) else {
                            grid = grid.child(cell);
                            continue;
                        };
                        match slot {
                            Some(e) => {
                                let group = SharedString::from(format!("ss-emoji-group-{index}-{}", e.id));
                                let picture = this.ss_emoji_picture(
                                    &e.image_url,
                                    36.0,
                                    !e.available,
                                    format!("ss-emoji-{}", e.id),
                                    cx,
                                );
                                let (edit_id, edit_name, remove) = (e.id.clone(), e.name.clone(), e.id.clone());
                                let overlay_group = group.clone();
                                let actions_group = group.clone();
                                cell = cell.child(
                                    div()
                                        .id(group.clone())
                                        .group(group)
                                        .absolute()
                                        .inset_0()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(picture)
                                        .child(
                                            div()
                                                .absolute()
                                                .left_0()
                                                .right_0()
                                                .bottom_0()
                                                .pt(px(16.0))
                                                .pb(px(4.0))
                                                .px(px(4.0))
                                                .opacity(0.0)
                                                .group_hover(overlay_group, |style| style.opacity(1.0))
                                                .bg(linear_gradient(
                                                    0.0,
                                                    linear_color_stop(alpha(tw::black(), 0.8), 0.0),
                                                    linear_color_stop(alpha(tw::black(), 0.0), 1.0),
                                                ))
                                                .child(
                                                    div()
                                                        .truncate()
                                                        .text_center()
                                                        .text_size(px(14.0))
                                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                                        .text_color(Theme::text_primary())
                                                        .child(SharedString::from(format!(":{}:", e.name))),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .absolute()
                                                .top(px(4.0))
                                                .right(px(4.0))
                                                .flex()
                                                .gap(px(4.0))
                                                .opacity(0.0)
                                                .group_hover(actions_group, |style| style.opacity(1.0))
                                                .child(
                                                    expression::action(format!("ss-emoji-edit-{}", e.id), false)
                                                        .on_click(cx.listener(move |this, _, window, cx| {
                                                            cx.stop_propagation();
                                                            this.ss_emoji_open_edit(
                                                                edit_id.clone(),
                                                                edit_name.clone(),
                                                                window,
                                                                cx,
                                                            )
                                                        })),
                                                )
                                                .child(
                                                    expression::action(format!("ss-emoji-del-{}", e.id), true)
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            cx.stop_propagation();
                                                            if let Some(es) = this
                                                                .server_settings
                                                                .as_mut()
                                                                .and_then(|s| s.emojis.as_mut())
                                                                .filter(|e| !e.busy)
                                                            {
                                                                es.confirm_delete = Some(remove.clone());
                                                                cx.notify();
                                                            }
                                                        })),
                                                ),
                                        ),
                                );
                            }
                            None => {
                                let group = SharedString::from(format!("ss-emoji-slot-{index}-{row_index}-{col}"));
                                cell = cell.child(
                                    expression::add_slot(group)
                                        .on_click(cx.listener(move |this, _, _, cx| this.ss_emoji_pick(animated, cx))),
                                );
                            }
                        }
                        grid = grid.child(cell);
                    }
                    grid.into_any_element()
            };
            let row_count = chunks.len();
            let list = gpui::uniform_list(
                if animated { "ss-emoji-animated-list" } else { "ss-emoji-static-list" },
                row_count,
                cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                    range.map(|i| build(this, &chunks[i].0, &chunks[i].1, cx)).collect::<Vec<_>>()
                }),
            )
            .track_scroll(scroll.clone())
            .size_full();
            // a definite box (max 360px) the fixed-height rows virtualize inside
            let box_height = (row_count as f32 * ROW_HEIGHT).min(360.0) + 2.0;
            sections = sections.child(
                div()
                    .min_w_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(expression::header(
                        crate::i18n::tr(if animated { "serverSettings.emojis.animatedEmojis" } else { "serverSettings.emojis.staticEmojis" }),
                        if animated { "GIF • 512KB max" } else { "PNG • 512KB max" },
                        animated.then_some("icons/solar-stars-bold-duotone.svg"), emojis.len(), slots,
                    ))
                    .child(
                        expression::grid(box_height)
                            .child(list)
                            .child(crate::ui::scrollbar(
                                if animated { "ss-emoji-animated-scrollbar" } else { "ss-emoji-static-scrollbar" },
                                crate::ui::ScrollMetrics::from_uniform(&scroll),
                                crate::ui::ScrollTarget::Uniform(scroll.clone()),
                            )),
                    ),
            );
        }
        page.child(sections)
            .when_some(self.owner_settings_section(cx), |page, sharing| {
                page.child(crate::server_settings::separator()).child(sharing)
            })
            .into_any_element()
    }

    /// The card that shows an emoji with its name and kind (edit header, delete body).
    fn ss_emoji_badge(&mut self, e: &GuildEmoji, size: f32, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let picture = self.ss_emoji_picture(&e.image_url, size, false, format!("ss-emoji-badge-{}", e.id), cx);
        div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(picture)
            .child(
                div()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_primary())
                            .child(SharedString::from(format!(":{}:", e.name))),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(Theme::text_muted())
                            .child(tr(if e.animated {
                                "serverSettings.emojis.animated"
                            } else {
                                "serverSettings.emojis.static"
                            })),
                    ),
            )
            .into_any_element()
    }

    pub(crate) fn ss_emoji_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let es = self.server_settings.as_ref()?.emojis.as_ref()?;
        let tr = crate::i18n::tr;
        let close = cx.entity();
        let busy = es.busy;
        if let Some(id) = &es.confirm_delete {
            let emoji = es.emojis.as_ref()?.iter().find(|e| &e.id == id)?.clone();
            let body = div()
                .p(px(12.0))
                .rounded(px(14.0))
                .border_1()
                .border_color(Theme::border_subtle())
                .bg(alpha(Theme::surface_inset(), 0.4))
                .child(self.ss_emoji_badge(&emoji, 40.0, cx));
            return Some(
                ConfirmDialog::new("ss-emoji-delete", tr("serverSettings.emojis.deleteTitle"))
                    .icon("icons/solar-trash-bin-trash-bold-duotone.svg")
                    .subtitle(tr("serverSettings.emojis.deleteWarning"))
                    .body(body)
                    .confirm_label(tr("serverSettings.emojis.delete"))
                    .danger()
                    .loading(busy)
                    .cancel_disabled(busy)
                    .on_dismiss(move |_, cx| {
                        close.update(cx, |this, cx| {
                            this.ss_emoji_close(cx);
                        })
                    })
                    .on_cancel(cx.listener(|this, _, _, cx| {
                        this.ss_emoji_close(cx);
                    }))
                    .on_confirm(cx.listener(|this, _, _, cx| this.ss_emoji_delete(cx)))
                    .into_any_element(),
            );
        }
        if es.upload.is_some() {
            return Some(self.ss_emoji_upload_dialog(cx));
        }
        let (id, input) = es.rename.clone()?;
        let emoji = es.emojis.as_ref()?.iter().find(|e| e.id == id)?.clone();
        let shown = {
            let text = input.read(cx).text().to_owned();
            if text.is_empty() { emoji.name.clone() } else { text }
        };
        let count = input.read(cx).text().chars().count();
        let picture = self.ss_emoji_picture(&emoji.image_url, 40.0, false, format!("ss-emoji-edit-{}", emoji.id), cx);
        let button = |id: &'static str, label: SharedString, primary: bool, disabled: bool| {
            let base = div()
                .id(id)
                .h(px(40.0))
                .px(px(20.0))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .rounded(px(14.0))
                .text_size(px(14.0))
                .child(label);
            let base = if primary {
                base.bg(Theme::accent_primary())
                    .text_color(tw::black())
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .hover(|style| style.bg(alpha(Theme::accent_primary(), 0.9)))
            } else {
                base.bg(alpha(Theme::surface_inset(), 0.4))
                    .text_color(Theme::text_secondary())
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .hover(|style| style.bg(Theme::interactive_muted()))
            };
            if disabled { base.opacity(0.5).cursor_not_allowed() } else { base.cursor_pointer() }
        };
        Some(
            Dialog::new("ss-emoji-editor")
                .max_width(400.0)
                .on_dismiss(move |_, cx| {
                    close.update(cx, |this, cx| {
                        this.ss_emoji_close(cx);
                    })
                })
                .child(
                    div()
                        .px(px(20.0))
                        .py(px(16.0))
                        .border_b_1()
                        .border_color(Theme::border_subtle())
                        .text_size(px(18.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(Theme::text_primary())
                        .child(tr("serverSettings.emojis.editTitle")),
                )
                .child(
                    div().px(px(20.0)).py(px(16.0)).child(
                        div()
                            .rounded(px(14.0))
                            .border_1()
                            .border_color(Theme::border_subtle())
                            .bg(alpha(Theme::surface_inset(), 0.4))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(16.0))
                                    .p(px(16.0))
                                    .child(
                                        div()
                                            .size(px(56.0))
                                            .flex_none()
                                            .rounded(px(14.0))
                                            .bg(alpha(Theme::surface_overlay(), 0.5))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(picture),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .truncate()
                                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                                    .text_color(Theme::text_primary())
                                                    .child(SharedString::from(format!(":{shown}:"))),
                                            )
                                            .child(
                                                div().text_size(px(12.0)).text_color(Theme::text_muted()).child(tr(
                                                    if emoji.animated {
                                                        "serverSettings.emojis.animated"
                                                    } else {
                                                        "serverSettings.emojis.static"
                                                    },
                                                )),
                                            ),
                                    ),
                            )
                            .child(div().mx(px(16.0)).h(px(1.0)).bg(alpha(Theme::surface_inset(), 0.6)))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(12.0))
                                    .px(px(16.0))
                                    .py(px(12.0))
                                    .child(
                                        div()
                                            .size(px(36.0))
                                            .flex_none()
                                            .rounded(px(10.0))
                                            .bg(alpha(Theme::surface_inset(), 0.4))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(icon("icons/solar-pen-bold-duotone.svg", 16.0, Theme::text_tertiary())),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .mb(px(4.0))
                                                    .text_size(px(12.0))
                                                    .text_color(Theme::text_muted())
                                                    .child(tr("serverSettings.emojis.nameLabel")),
                                            )
                                            .child(input.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex_none()
                                            .text_size(px(12.0))
                                            .text_color(Theme::text_muted())
                                            .child(format!("{count}/32")),
                                    ),
                            ),
                    ),
                )
                .child(
                    div()
                        .px(px(20.0))
                        .py(px(16.0))
                        .border_t_1()
                        .border_color(Theme::border_subtle())
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            button("ss-emoji-cancel", tr("common.cancel").into(), false, busy).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.ss_emoji_close(cx);
                                }),
                            ),
                        )
                        .child(div().flex_1())
                        .child(
                            button(
                                "ss-emoji-save",
                                tr(if busy { "common.loading" } else { "common.save" }).into(),
                                true,
                                busy || count == 0,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.ss_emoji_commit(cx))),
                        ),
                )
                .into_any_element(),
        )
    }

    fn ss_emoji_upload_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let es = self.server_settings.as_ref().unwrap().emojis.as_ref().unwrap();
        let busy = es.busy;
        let (_, preview, input) = es.upload.clone().unwrap();
        expression::UploadDialog {
            id: "ss-emoji-editor",
            title: tr("serverSettings.emojis.uploadTitle"),
            action: tr("serverSettings.emojis.upload"),
            busy,
            valid: !input.read(cx).text().is_empty(),
            close: |this, cx| { this.ss_emoji_close(cx); },
            save: Self::ss_emoji_commit,
        }.render(
            gpui::img(preview).size(px(64.0)).object_fit(ObjectFit::Contain).into_any_element(),
            expression::input_field(tr("serverSettings.emojis.nameLabel"), &input, true),
            cx,
        )
    }
}
