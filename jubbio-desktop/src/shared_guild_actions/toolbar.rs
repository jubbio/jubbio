use super::board::Action;
use super::*;
use gpui::{point, SharedString};

pub(super) const PALETTE_ICON: &str = "icons/solar-palette-bold-duotone.svg";
pub(super) const EDIT_ICON: &str = "icons/solar-pen-bold-duotone.svg";
pub(super) const REMOVE_ICON: &str = "icons/solar-trash-bin-trash-bold-duotone.svg";
pub(super) const COPY_ICON: &str = "icons/solar-copy-bold-duotone.svg";
pub(super) const CLOSE_ICON: &str = "icons/lucide-x.svg";
pub(super) const CHECK_ICON: &str = "icons/lucide-check.svg";
pub(super) const PLUS_ICON: &str = "icons/lucide-plus.svg";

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

// Small vector icons missing from the bundled Lucide subset. The same shape
// geometry is used for both the picker preview and the actual drawing.
fn symbol(key: &'static str, ink: gpui::Rgba, side: f32) -> AnyElement {
    use art::Segment::{Close as Z, Cubic as C, Line as L, Start as M};
    let path = match key {
        "tuval.select" => vec![M((4., 3.)), L((21., 10.)), L((13., 13.)), L((10., 21.)), Z],
        "tuval.hand" => vec![
            M((7., 12.)),
            L((7., 5.)),
            C((7., 3.), (10., 3.), (10., 5.)),
            L((10., 11.)),
            L((10., 3.)),
            C((10., 1.), (13., 1.), (13., 3.)),
            L((13., 11.)),
            L((13., 4.)),
            C((13., 2.), (16., 2.), (16., 4.)),
            L((16., 12.)),
            L((16., 7.)),
            C((16., 5.), (19., 5.), (19., 7.)),
            L((19., 15.)),
            C((19., 23.), (10., 24.), (7., 19.)),
            L((3., 13.)),
            C((2., 11.), (4., 10.), (5., 11.)),
            L((7., 13.)),
        ],
        "tuval.eraser" => vec![
            M((3., 13.)),
            L((13., 3.)),
            L((21., 11.)),
            L((11., 21.)),
            L((8., 21.)),
            L((3., 16.)),
            Z,
            M((7., 10.)),
            L((15., 18.)),
            M((10., 21.)),
            L((22., 21.)),
        ],
        "tuval.marker" => vec![
            M((8., 12.)),
            L((17., 3.)),
            L((22., 8.)),
            L((13., 17.)),
            Z,
            M((9., 13.)),
            L((5., 17.)),
            L((9., 20.)),
            L((12., 16.)),
            M((2., 22.)),
            L((11., 22.)),
        ],
        "tuval.shapes" => vec![
            M((12., 2.)),
            L((18., 11.)),
            L((6., 11.)),
            Z,
            M((3., 14.)),
            L((10., 14.)),
            L((10., 21.)),
            L((3., 21.)),
            Z,
            M((18., 14.)),
            C((12., 14.), (12., 22.), (18., 22.)),
            C((23., 22.), (23., 14.), (18., 14.)),
        ],
        "tuval.undo" | "tuval.redo" => vec![
            M((9., 4.)),
            L((3., 10.)),
            L((9., 16.)),
            M((3., 10.)),
            L((14., 10.)),
            C((18., 10.), (21., 12.), (21., 16.)),
            L((21., 20.)),
        ],
        other => {
            let Some(kind) = Kind::SHAPES.into_iter().find(|kind| kind.label() == other) else {
                return icon(key, side, ink).into_any_element();
            };
            let item = Item {
                kind,
                x: 3,
                y: 3,
                w: 18,
                h: 18,
                size: 2,
                points: vec![Point::at(0, 1000), Point::at(1000, 0)],
                ..Default::default()
            };
            art::shape(&item)
        }
    };
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let scale = side / 24.;
            let project = |(x, y)| {
                point(
                    bounds.origin.x + px(if key == "tuval.redo" { 24. - x } else { x } * scale),
                    bounds.origin.y + px(y * scale),
                )
            };
            art::paint_path(window, &path, &project, Some((side / 10.5).max(1.4)), ink);
        },
    )
    .size(px(side))
    .into_any_element()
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
        .id(id)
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
        .when(!glyph.is_empty(), |d| d.child(symbol(glyph, ink, size)))
        .simple_tooltip(format!("tuval-tip-{label}"), tr(label))
}

fn divider() -> gpui::Div {
    div()
        .flex_none()
        .w(px(1.))
        .h(px(22.))
        .mx(px(3.))
        .bg(Theme::border_default())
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
        .child(icon("icons/lucide-chevron-down.svg", 16., Theme::text_secondary()))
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
                "tuval.undo",
                Action::Undo,
                false,
                p.busy() || p.history.undo.is_empty(),
                31.,
                cx,
            ))
            .child(key(
                "tuval.redo",
                "tuval.redo",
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
    let side = if narrow { 31. } else { 36. };
    let tool = |tool: Tool, glyph, cx: &mut Context<HomeView>| {
        key(tool.label(), glyph, Action::Tool(tool), p.tool == tool, false, side, cx)
    };
    let mut row = strip()
        .shadow_md()
        .id("tuval-tools")
        .debug_selector(|| "tuval-tools".into())
        .max_w_full()
        .overflow_x_scroll()
        .gap(px(if narrow { 1. } else { 3. }))
        .child(tool(Tool::Select, "tuval.select", cx))
        .child(tool(Tool::Hand, "tuval.hand", cx));
    if b.access.write {
        let shape = match p.tool {
            Tool::Draw(k) if k.shape() => Some(k),
            _ => None,
        };
        let color = if p.tool == Tool::Draw(Kind::Note) {
            p.options.paper
        } else {
            p.options.color
        };
        row = row
            .child(divider())
            .child(tool(Tool::Draw(Kind::Pen), "icons/lucide-pencil.svg", cx))
            .child(tool(Tool::Draw(Kind::Marker), "tuval.marker", cx))
            .child(tool(Tool::Eraser, "tuval.eraser", cx))
            .child(key(
                "tuval.shapes",
                shape.map_or("tuval.shapes", Kind::label),
                Action::Menu(Menu::Shapes),
                shape.is_some() || p.menu == Some(Menu::Shapes),
                false,
                side,
                cx,
            ))
            .child(tool(Tool::Draw(Kind::Text), "icons/solar-text-bold-duotone.svg", cx))
            .child(tool(Tool::Draw(Kind::Note), "icons/solar-notes-bold-duotone.svg", cx))
            .child(divider())
            .child(
                key(
                    "tuval.ink",
                    "",
                    Action::Menu(Menu::Ink),
                    p.menu == Some(Menu::Ink),
                    false,
                    side,
                    cx,
                )
                .child(
                    div()
                        .size(px(19.))
                        .rounded_full()
                        .border_1()
                        .border_color(alpha(rgb(0x83838d), 0.55))
                        .bg(rgb(color)),
                ),
            );
        if b.access.attach {
            row = row
                .child(key(
                    "tuval.image",
                    "icons/solar-gallery-bold-duotone.svg",
                    Action::Upload,
                    false,
                    false,
                    side,
                    cx,
                ))
                .child(
                    key(
                        "tuval.media",
                        "icons/icon-gif.svg",
                        Action::Media,
                        media_open,
                        false,
                        side,
                        cx,
                    )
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
            "icons/solar-full-screen-bold-duotone.svg",
            Action::Fit,
            false,
            false,
            31.,
            cx,
        ))
        .child(key(
            "tuval.keys",
            "icons/solar-keyboard-bold-duotone.svg",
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
