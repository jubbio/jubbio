use super::board::Action;
use super::*;
use gpui::SharedString;

pub(super) const PALETTE_ICON: &str = "icons/solar-palette-bold-duotone.svg";
pub(super) const EDIT_ICON: &str = "icons/solar-pen-bold.svg";
pub(super) const REMOVE_ICON: &str = "icons/solar-trash-bin-trash-bold.svg";
pub(super) const COPY_ICON: &str = "icons/solar-copy-bold.svg";
pub(super) const CLOSE_ICON: &str = "icons/lucide-x.svg";
pub(super) const CHECK_ICON: &str = "icons/lucide-check.svg";
pub(super) const PLUS_ICON: &str = "icons/lucide-plus-2px.svg";

pub(super) fn strip() -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(3.))
        .p(px(5.))
        .rounded(px(16.))
        .occlude()
        .border_1()
        .border_color(Theme::border_subtle())
        .bg(Theme::surface_raised())
}
pub(super) fn centered() -> gpui::Div {
    div().absolute().left_0().right_0().flex().justify_center().px(px(8.))
}

// The toolbar and shape menu use the same glyphs as the web board.
impl Tool {
    pub(super) fn icon(self) -> &'static str {
        match self {
            Self::Select => "icons/lucide-mouse-pointer-2.svg",
            Self::Hand => "icons/lucide-hand.svg",
            Self::Eraser => "icons/solar-eraser-bold-duotone.svg",
            Self::Draw(kind) => match kind {
                Kind::Pen => "icons/lucide-pen-line.svg",
                Kind::Marker => "icons/lucide-highlighter.svg",
                Kind::Text => "icons/solar-text-bold-duotone.svg",
                Kind::Note => "icons/solar-notes-bold-duotone.svg",
                Kind::Image => "icons/solar-gallery-bold-duotone.svg",
                Kind::Rect => "icons/lucide-square.svg",
                Kind::Ellipse => "icons/lucide-circle.svg",
                Kind::Triangle => "icons/lucide-triangle.svg",
                Kind::Diamond => "icons/lucide-diamond.svg",
                Kind::Star => "icons/lucide-star-2px.svg",
                Kind::Heart => "icons/lucide-heart-2px.svg",
                Kind::Line => "icons/lucide-minus.svg",
                Kind::Arrow => "icons/lucide-arrow-up-right.svg",
            },
        }
    }
}

pub(super) fn key(
    label: &'static str,
    glyph: &'static str,
    action: Action,
    active: bool,
    disabled: bool,
    side: f32,
    cx: &mut Context<HomeView>,
) -> gpui::Stateful<gpui::Div> {
    let size = if side >= 34. { 19. } else { 17. };
    let ink = if active { rgb(0x192006) } else { Theme::text_secondary() };
    let id = SharedString::from(format!("tuval-key-{label}"));
    div()
        .id(id.clone())
        .group(id.clone())
        .debug_selector(move || format!("tuval-key-{label}"))
        .flex_none()
        .size(px(side))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(if side >= 34. { 10. } else { 16. }))
        .when(active, |d| d.bg(Theme::accent_primary()))
        .when(disabled, |d| d.opacity(0.36))
        .when(!disabled, |d| {
            d.cursor_pointer()
                .when(!active, |d| d.hover(|s| s.bg(Theme::surface_overlay())))
                .on_click(cx.listener(move |this, _, window, cx| this.tuval_action(action, window, cx)))
        })
        .when(!glyph.is_empty(), |d| {
            d.child(icon(glyph, size, ink).when(!active && !disabled, |svg| {
                svg.group_hover(id, |s| s.text_color(Theme::text_primary()))
            }))
        })
        .simple_tooltip(format!("tuval-tip-{label}"), tr(label))
}

fn divider(narrow: bool) -> gpui::Div {
    div()
        .flex_none()
        .w(px(1.))
        .h(px(22.))
        .mx(px(if narrow { 2. } else { 4. }))
        .bg(Theme::border_strong())
}

pub(super) fn page_label(page: &Page) -> String {
    if page.name.is_empty() {
        tr("tuval.main").into()
    } else {
        page.name.clone()
    }
}
fn top_bar(p: &Panel, b: &Board, cx: &mut Context<HomeView>) -> AnyElement {
    let view = p.view.get();
    let title = div()
        .id("tuval-boards")
        .debug_selector(|| "tuval-boards".into())
        .h(px(32.))
        .min_w_0()
        .flex()
        .items_center()
        .px(px(8.))
        .gap(px(8.))
        .rounded_full()
        .cursor_pointer()
        .hover(|s| s.bg(Theme::surface_overlay()))
        .child(icon(PALETTE_ICON, 18., Theme::accent_primary()))
        .child(
            div()
                .max_w(px(200.))
                .min_w_0()
                .truncate()
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .child(page_label(&b.page)),
        )
        .child(icon("icons/lucide-chevron-down-2px.svg", 16., Theme::text_primary()))
        .simple_tooltip("tuval-title-tip", tr("tuval.boards"))
        .on_click(cx.listener(|this, _, window, cx| this.tuval_action(Action::Menu(Menu::Boards), window, cx)));
    strip()
        .rounded(px(22.))
        .h(px(40.))
        .flex_none()
        .max_w_full()
        .when(view.workspace_width > 0. && !view.narrow(), |bar| {
            // The participant pill shares this row. Reserve the same inset on both
            // sides so even a 60-character title stays centered and clear of it.
            let side = if view.workspace_width < 820. { 181. } else { 284. };
            bar.max_w(px(view.workspace_width - 2. * side))
        })
        .py(px(3.))
        .px(px(6.))
        .child(title)
        .when(b.access.write, |bar| {
            bar.child(key(
                "tuval.undo",
                "icons/lucide-undo-2.svg",
                Action::Undo,
                false,
                p.busy() || p.history.undo.is_empty(),
                31.,
                cx,
            ))
            .child(key(
                "tuval.redo",
                "icons/lucide-redo-2.svg",
                Action::Redo,
                false,
                p.busy() || p.history.redo.is_empty(),
                31.,
                cx,
            ))
        })
        .child(key(
            "tuval.share",
            "icons/solar-share-bold-duotone.svg",
            Action::Menu(Menu::Share),
            p.menu == Some(Menu::Share),
            p.busy() || p.gesture.is_some() || p.images.preparing() || p.visible().is_empty(),
            31.,
            cx,
        ))
        .into_any_element()
}
fn tools(p: &Panel, b: &Board, narrow: bool, media_open: bool, cx: &mut Context<HomeView>) -> AnyElement {
    // In narrow windows only the button width changes. The glyph stays 19px.
    let button = |label, glyph, action, active, cx: &mut Context<HomeView>| {
        key(label, glyph, action, active, false, 36., cx).when(narrow, |d| d.w(px(31.)))
    };
    let tool = |tool: Tool, cx: &mut Context<HomeView>| {
        button(tool.label(), tool.icon(), Action::Tool(tool), p.tool == tool, cx)
    };
    let mut row = strip()
        .shadow_md()
        .id("tuval-tools")
        .debug_selector(|| "tuval-tools".into())
        .max_w_full()
        .overflow_x_scroll()
        .p(px(6.))
        .gap(px(if narrow { 1. } else { 3. }))
        .child(tool(Tool::Select, cx))
        .child(tool(Tool::Hand, cx));
    if b.access.write {
        let shape = matches!(p.tool, Tool::Draw(k) if k.shape());
        let color = if p.tool == Tool::Draw(Kind::Note) {
            p.options.paper
        } else {
            p.options.color
        };
        row = row
            .child(divider(narrow))
            .child(tool(Tool::Draw(Kind::Pen), cx))
            .child(tool(Tool::Draw(Kind::Marker), cx))
            .child(tool(Tool::Eraser, cx))
            .child(button(
                "tuval.shapes",
                if shape { p.tool.icon() } else { "icons/lucide-shapes.svg" },
                Action::Menu(Menu::Shapes),
                shape || p.menu == Some(Menu::Shapes),
                cx,
            ))
            .child(tool(Tool::Draw(Kind::Text), cx))
            .child(tool(Tool::Draw(Kind::Note), cx))
            .child(divider(narrow))
            .child(
                button("tuval.ink", "", Action::Menu(Menu::Ink), p.menu == Some(Menu::Ink), cx).child(
                    div()
                        .size(px(26.))
                        .rounded_full()
                        .border_2()
                        .border_color(Theme::text_secondary())
                        .bg(Theme::surface_raised())
                        .p(px(2.))
                        .child(div().size_full().rounded_full().bg(rgb(color))),
                ),
            );
        if b.access.attach {
            row = row
                .child(button("tuval.image", Tool::Draw(Kind::Image).icon(), Action::Upload, false, cx))
                .child(
                    button("tuval.media", "icons/icon-gif.svg", Action::Media, media_open, cx)
                        .child(crate::ui::anchor::probe("tuval-media")),
                );
        }
    } else {
        row = row.child(
            div()
                .px(px(9.))
                .text_color(Theme::text_secondary())
                .child(tr("roomActivities.readOnly")),
        );
    }
    centered()
        .bottom(px(if narrow { 10. } else { 16. }))
        .child(row)
        .into_any_element()
}
fn zoom(p: &Panel, compact: bool, cx: &mut Context<HomeView>) -> AnyElement {
    strip()
        .absolute()
        .right(px(if compact { 12. } else { 16. }))
        .p(px(4.))
        .rounded_full()
        .shadow_md()
        .when(compact, |d| d.top(px(12.)))
        .when(!compact, |d| d.bottom(px(16.)))
        .child(key(
            "tuval.minus",
            "icons/lucide-minus.svg",
            Action::Zoom(0.8),
            false,
            false,
            31.,
            cx,
        ))
        .child(
            key("tuval.zoom", "", Action::Zoom(0.), false, false, 31., cx)
                .w(px(46.))
                .text_size(px(12.))
                .child(format!("{:.0}%", p.camera.zoom * 100.)),
        )
        .child(key("tuval.plus", PLUS_ICON, Action::Zoom(1.25), false, false, 31., cx))
        .child(key(
            "tuval.fit",
            "icons/lucide-maximize.svg",
            Action::Fit,
            false,
            false,
            31.,
            cx,
        ))
        .child(key(
            "tuval.keys",
            "icons/lucide-keyboard.svg",
            Action::Menu(Menu::Keys),
            p.menu == Some(Menu::Keys),
            false,
            31.,
            cx,
        ))
        .into_any_element()
}

impl HomeView {
    pub(super) fn tuval_author(&mut self, p: &Panel, by: &str, cx: &mut Context<Self>) -> AnyElement {
        let author = self
            .voice_participants(&p.scope.guild, &p.scope.room)
            .into_iter()
            .find(|member| member.user_id == by);
        let mine = p.data.as_ref().is_some_and(|b| b.access.user == by);
        let name = if mine {
            tr("tuval.you").to_string()
        } else {
            author
                .as_ref()
                .map(|member| member.name.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("#{by}"))
        };
        let face = match author.as_ref().and_then(|a| a.avatar_url.as_deref()) {
            Some(url) => self.avatar(Some(url), &name, 24., 11., cx),
            None => icon("icons/solar-user-rounded-bold-duotone.svg", 20., Theme::text_tertiary()).into_any_element(),
        };
        div()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(7.))
            .pr(px(6.))
            .child(face)
            .child(
                div()
                    .min_w_0()
                    .max_w(px(if p.view.get().narrow() { 65. } else { 120. }))
                    .truncate()
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .child(name),
            )
            .into_any_element()
    }
    fn tuval_selection(&mut self, p: &Panel, b: &Board, compact: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        if p.typing.is_some() || p.menu.is_some() || p.gesture.is_some() {
            return None;
        }
        let items = p.picked();
        if items.is_empty() {
            return None;
        }
        let one = (items.len() == 1).then(|| &items[0]);
        let mut row = strip()
            .id("tuval-selection")
            .debug_selector(|| "tuval-selection".into())
            .overflow_x_scroll()
            .shadow_md()
            .rounded_full()
            .max_w_full()
            .gap(px(if compact { 1. } else { 3. }))
            .px(px(8.))
            .py(px(4.));
        if let Some(item) = one.filter(|o| !o.by.is_empty()) {
            row = row.child(self.tuval_author(p, &item.by, cx));
        } else {
            row = row.child(div().px(px(5.)).child(items.len().to_string()));
        }
        if b.access.write {
            if let Some(o) = one {
                if o.kind != Kind::Image && (!o.kind.text() || o.editable(&b.access)) {
                    row = row.child(key("tuval.ink", PALETTE_ICON, Action::Style, false, p.busy(), 31., cx));
                }
                if o.editable(&b.access) {
                    row = row.child(key("tuval.edit", EDIT_ICON, Action::Edit, false, p.busy(), 31., cx));
                }
            }
            row = row
                .child(key(
                    "tuval.duplicate",
                    COPY_ICON,
                    Action::Duplicate,
                    false,
                    p.busy() || (!b.access.attach && items.iter().any(|o| o.kind == Kind::Image)),
                    31.,
                    cx,
                ))
                .child(key(
                    "tuval.remove",
                    REMOVE_ICON,
                    Action::Remove,
                    false,
                    p.busy(),
                    31.,
                    cx,
                ));
        }
        if items.iter().any(|o| !o.by.is_empty() && o.by != b.access.user) {
            row = row.child(key(
                "tuval.report",
                "icons/solar-flag-bold-duotone.svg",
                Action::Menu(Menu::Report),
                false,
                false,
                31.,
                cx,
            ));
        }
        row = row.child(key(
            "tuval.hide",
            "icons/solar-eye-closed-bold-duotone.svg",
            Action::Hide,
            false,
            false,
            31.,
            cx,
        ));
        Some(
            centered()
                .top(px(if compact { 62. } else { 14. }))
                .child(row)
                .into_any_element(),
        )
    }
    pub(super) fn tuval_body(&mut self, p: &Panel, cx: &mut Context<Self>) -> AnyElement {
        let view = p.view.get();
        let compact = view.workspace_width > 0. && view.workspace_width <= 980.;
        let narrow = view.narrow();
        let media_open = self
            .message_ui
            .emoji_picker
            .as_ref()
            .is_some_and(|picker| matches!(picker.source, Source::Tuval(token) if token == p.token));
        let mut root = div()
            .id("tuval-workspace")
            .debug_selector(|| "tuval-workspace".into())
            .relative()
            .size_full()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .items_center()
            .text_color(Theme::text_primary())
            .text_size(px(13.))
            .font(crate::theme::inter(FontWeight::NORMAL))
            .gap(px(if narrow { 8. } else { 12. }))
            .p(px(view.padding()))
            .pt(px(if narrow { 8. } else { 12. }))
            .track_focus(&p.focus)
            .capture_key_down(cx.listener(Self::tuval_key))
            .on_key_up(cx.listener(|this, e: &gpui::KeyUpEvent, _, _| {
                if e.keystroke.key == "space" {
                    if let Some(p) = this.guild_shared.as_mut() {
                        p.space = false;
                    }
                }
            }));
        let Some(b) = p.data.as_ref().filter(|_| !p.revalidating) else {
            root = root.justify_center().gap(px(14.)).text_color(Theme::text_secondary());
            if let Some(error) = p.error {
                root = root
                    .child(icon(PALETTE_ICON, 40., Theme::text_muted()))
                    .child(tr(error))
                    .child(crate::guild_admin_tools::button(
                        "tuval-retry",
                        tr("common.retry"),
                        p.fetching,
                        |this, cx| this.fetch_shared(None, None, cx),
                        cx,
                    ));
            } else {
                root = root.child(tr("common.loading"));
            }
            return root.into_any_element();
        };
        let mut sheet = div()
            .relative()
            .w_full()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .rounded(px(16.))
            .bg(rgb(0xf9f9fb))
            .child(self.tuval_canvas(p, cx))
            .children(self.tuval_sticker_previews(p, cx))
            .child(zoom(p, compact, cx))
            .child(tools(p, b, narrow, media_open, cx))
            .children(self.tuval_selection(p, b, compact, cx))
            .children(self.tuval_typing(p, cx))
            .children(self.tuval_panel(p, b, cx));
        let pending = p.images.preparing() || p.switching || p.exporting;
        if let Some(message) = p
            .error
            .or_else(|| (!p.images.failed.is_empty()).then_some("tuval.imageFailed"))
            .or_else(|| pending.then_some("common.loading"))
        {
            let retry = message == "tuval.imageFailed";
            let notice = strip()
                .shadow_md()
                .px(px(12.))
                .py(px(6.))
                .rounded(px(18.))
                .gap(px(8.))
                .max_w_full()
                .child(div().min_w_0().max_w(px(380.)).child(tr(message)))
                .when(retry, |d| {
                    d.child(key(
                        "common.retry",
                        "icons/lucide-refresh-cw.svg",
                        Action::Retry,
                        false,
                        false,
                        28.,
                        cx,
                    ))
                })
                .when(!retry && !pending, |d| {
                    d.child(key("common.close", CLOSE_ICON, Action::Dismiss, false, false, 28., cx))
                });
            sheet = sheet.child(centered().top(px(if compact { 62. } else { 14. })).child(notice));
        }
        root.child(top_bar(p, b, cx)).child(sheet).into_any_element()
    }
}
