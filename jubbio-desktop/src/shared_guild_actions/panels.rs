use super::board::Action;
use super::share::Export;
use super::toolbar::{
    centered, key as button_key, page_label, strip, CHECK_ICON, CLOSE_ICON, COPY_ICON, EDIT_ICON, PLUS_ICON,
    REMOVE_ICON,
};
use super::*;
use crate::{
    guild_admin_tools::field,
    input::Edited,
    ui::{Btn, Button, ButtonSize, ButtonVariant},
    user_settings_voice::{accent_slider, SliderLook},
};
use gpui::{ClickEvent, SharedString};

fn hidden_file(scope: &Scope, board: &Board) -> Option<std::path::PathBuf> {
    scope.path()?;
    if !key(&board.page.id) {
        return None;
    }
    Some(crate::platform::prefs_dir()?.join("tuval").join(format!(
        "{}-{}-{}-{}.json",
        scope.user, scope.guild, scope.room, board.page.id
    )))
}
pub(super) fn load_hidden(scope: &Scope, board: &Board) -> HashSet<String> {
    let Some(path) = hidden_file(scope, board) else {
        return HashSet::new();
    };
    if !path.metadata().is_ok_and(|m| m.len() < 128 * 1024) {
        return HashSet::new();
    }
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<HashSet<String>>(&bytes).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|id| key(id))
        .take(1024)
        .collect()
}
pub(super) fn save_hidden(p: &mut Panel) {
    let Some(board) = p.data.as_ref() else { return };
    if p.hidden.len() > 1024 {
        p.hidden.retain(|id| board.objects.iter().any(|o| &o.id == id));
    }
    if hidden_file(&p.scope, board).is_none_or(|path| crate::store::write_local_json(&path, &p.hidden).is_err()) {
        p.error = Some("roomActivities.failed");
    }
}

fn row() -> gpui::Div {
    div().flex().items_center().gap(px(6.)).w_full().min_w_0()
}
fn list() -> gpui::Div {
    div().flex().flex_col().gap(px(5.)).w_full().min_w_0()
}
fn caption(label: impl Into<SharedString>) -> gpui::Div {
    div()
        .text_size(px(12.))
        .line_height(px(17.))
        .text_color(Theme::text_secondary())
        .px(px(6.))
        .py(px(4.))
        .child(label.into())
}
fn menu_title(label: &'static str) -> gpui::Div {
    row().justify_between().child(
        div()
            .px(px(8.))
            .py(px(5.))
            .text_size(px(14.))
            .font(crate::theme::inter(FontWeight::SEMIBOLD))
            .child(tr(label)),
    )
}
fn entry(id: impl Into<SharedString>, active: bool, disabled: bool) -> gpui::Stateful<gpui::Div> {
    row()
        .id(id.into())
        .min_h(px(36.))
        .gap(px(10.))
        .rounded(px(9.))
        .px(px(9.))
        .py(px(6.))
        .when(active, |d| {
            d.bg(alpha(Theme::accent_primary(), 0.10))
                .text_color(Theme::accent_primary_text())
        })
        .when(disabled, |d| d.opacity(0.4))
        .when(!disabled, |d| {
            d.cursor_pointer().hover(|s| s.bg(Theme::surface_overlay()))
        })
}
fn command(
    label: &'static str,
    glyph: &'static str,
    action: Action,
    disabled: bool,
    cx: &mut Context<HomeView>,
) -> gpui::Stateful<gpui::Div> {
    entry(format!("tuval-entry-{label}"), false, disabled)
        .child(icon(glyph, 18., Theme::text_secondary()))
        .child(div().min_w_0().child(tr(label)))
        .when(!disabled, |d| {
            d.on_click(cx.listener(move |this, _, window, cx| this.tuval_action(action, window, cx)))
        })
}
fn submit(
    label: &'static str,
    action: Action,
    destructive: bool,
    disabled: bool,
    cx: &mut Context<HomeView>,
) -> gpui::Div {
    row()
        .justify_end()
        .mt(px(4.))
        .child(
            Button::new("tuval-cancel", tr("common.cancel"))
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Secondary)
                .on_click(cx.listener(|this, _, window, cx| this.tuval_action(Action::Cancel, window, cx))),
        )
        .child(
            Button::new("tuval-submit", tr(label))
                .size(ButtonSize::Sm)
                .variant(if destructive {
                    ButtonVariant::Destructive
                } else {
                    ButtonVariant::Default
                })
                .disabled(disabled)
                .on_click(cx.listener(move |this, _, window, cx| this.tuval_action(action, window, cx))),
        )
}

fn selected_kind(p: &Panel) -> Kind {
    p.styling.as_ref().map(|(o, _)| o.kind).unwrap_or_else(|| match p.tool {
        Tool::Draw(k) => k,
        _ => Kind::Pen,
    })
}
fn update_options(p: &mut Panel) -> &mut Options {
    match &mut p.styling {
        Some((_, options)) => options,
        None => &mut p.options,
    }
}

impl HomeView {
    pub(super) fn tuval_toggle(&mut self, menu: Menu, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.guild_shared.as_mut() else { return };
        if p.menu == Some(menu) {
            p.close_menu();
            cx.notify();
            return;
        }
        if p.menu == Some(Menu::Share) {
            p.close_menu();
        }
        let Some(b) = p.data.as_ref() else { return };
        if !b.access.write && matches!(menu, Menu::Ink | Menu::Shapes | Menu::Page(..)) {
            return;
        }
        if menu == Menu::Share && (p.busy() || p.gesture.is_some() || p.images.preparing() || p.visible().is_empty()) {
            return;
        }
        p.menu = Some(menu);
        p.gesture = None;
        p.field = None;
        if menu != Menu::Ink {
            p.styling = None;
        }
        match menu {
            Menu::Page(mode, _) if mode.naming() => {
                let initial = if mode == Operation::Rename {
                    b.page.name.clone()
                } else {
                    String::new()
                };
                let input = crate::guild_admin_tools::input(&initial, tr("tuval.name"), 60, cx);
                input.read(cx).focus(window);
                p.field = Some(input);
            }
            Menu::Ink if selected_kind(p) != Kind::Note => {
                let ink = update_options(p).color;
                let input = crate::guild_admin_tools::input(&format!("#{ink:06x}"), tr("tuval.custom"), 7, cx);
                cx.subscribe(&input, |this, input, _: &Edited, cx| {
                    let Some(p) = this
                        .guild_shared
                        .as_mut()
                        .filter(|p| p.field.as_ref() == Some(&input) && p.menu == Some(Menu::Ink))
                    else {
                        return;
                    };
                    let raw = input.read(cx).text().trim();
                    let value = raw.strip_prefix('#').unwrap_or(raw);
                    if let Some(c) = color(&format!("#{value}")) {
                        update_options(p).color = c;
                        cx.notify();
                    }
                })
                .detach();
                p.field = Some(input);
            }
            Menu::Report => {
                let mut authors: Vec<_> = p
                    .picked()
                    .into_iter()
                    .filter(|o| !o.by.is_empty() && o.by != b.access.user)
                    .map(|o| o.by)
                    .collect();
                authors.sort();
                authors.dedup();
                if authors.is_empty() {
                    p.close_menu();
                    return;
                }
                p.report_by = if authors.len() == 1 {
                    authors.remove(0)
                } else {
                    String::new()
                };
                p.report_hide = true;
                let input = cx.new(|cx| {
                    TextInput::new(tr("tuval.reason"), false, cx)
                        .with_multiline()
                        .with_box_height(80.)
                        .with_max_len(300)
                });
                input.read(cx).focus(window);
                p.field = Some(input);
            }
            _ => {}
        }
        if let Some(input) = &p.field {
            cx.subscribe(input, |this, input, _: &Edited, cx| {
                if this
                    .guild_shared
                    .as_ref()
                    .is_some_and(|p| p.field.as_ref() == Some(&input))
                {
                    cx.notify();
                }
            })
            .detach();
        }
        cx.notify();
    }

    pub(super) fn tuval_report(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self
            .guild_shared
            .as_mut()
            .filter(|p| p.menu == Some(Menu::Report) && !p.reporting)
        else {
            return;
        };
        let Some(b) = &p.data else { return };
        let by = p.report_by.clone();
        if by.is_empty() || by == b.access.user {
            return;
        }
        let selected: Vec<_> = p.picked().into_iter().filter(|o| o.by == by).collect();
        if selected.is_empty() {
            return;
        }
        let detail = p
            .field
            .as_ref()
            .map(|input| input.read(cx).text().trim().to_string())
            .unwrap_or_default();
        if detail.is_empty() {
            return;
        }
        let refs = selected
            .iter()
            .map(|o| format!("{}@{}", o.id, o.v))
            .collect::<Vec<_>>()
            .join(", ");
        let description = format!(
            "Tuval · {} · {} · {} · {} · {}",
            p.scope.room,
            b.page.id,
            detail,
            selected.len(),
            refs
        )
        .chars()
        .take(1000)
        .collect();
        let payload = crate::rest::report::ReportUserPayload {
            reason: crate::rest::report::ItemReportReason::Other2,
            description: Some(description),
            guild_id: Some(p.scope.guild.clone()),
        };
        let token = p.token;
        let hide = p.report_hide;
        p.reporting = true;
        cx.notify();
        self.run_in_background(
            move |api| crate::rest::report::report_user(&api, &by, &payload),
            move |this, result, cx| {
                let Some(p) = this.guild_shared.as_mut().filter(|p| p.token == token) else {
                    return;
                };
                p.reporting = false;
                if result.is_ok() {
                    p.error = Some("tuval.reported");
                    if hide {
                        p.hidden.extend(selected.into_iter().map(|o| o.id));
                        p.selected.clear();
                        save_hidden(p);
                    }
                    if p.menu == Some(Menu::Report) {
                        p.close_menu();
                    }
                } else {
                    p.error = Some("roomActivities.failed");
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(super) fn tuval_typing(&self, p: &Panel, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (o, input) = (p.typing.as_ref()?, p.field.as_ref()?);
        let view = p.view.get();
        let scale = view.scale(p.camera);
        let width = (o.w as f32 * scale).clamp(186., 580.).min((view.width - 16.).max(80.));
        let left = (view.width / 2. + (o.x as f32 - p.camera.x) * scale).clamp(6., (view.width - width - 6.).max(6.));
        let height = (o.h as f32 * scale).clamp(68., 280.).min((view.height - 70.).max(40.));
        let top =
            (view.height / 2. + (o.y as f32 - p.camera.y) * scale).clamp(6., (view.height - height - 58.).max(6.));
        let paper = if o.kind == Kind::Note {
            color(&o.color).unwrap_or(PAPERS[0])
        } else {
            0xffffff
        };
        Some(
            div()
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(width))
                .flex()
                .flex_col()
                .gap(px(6.))
                .occlude()
                .child(
                    div()
                        .h(px(height))
                        .min_w_0()
                        .overflow_hidden()
                        .p(px(8.))
                        .rounded(px(6.))
                        .border_2()
                        .border_color(rgb(0x4969ed))
                        .bg(rgb(paper))
                        .child(input.clone()),
                )
                .child(
                    div().flex().justify_end().child(
                        strip()
                            .p(px(3.))
                            .rounded_full()
                            .shadow_md()
                            .child(button_key(
                                "common.cancel",
                                CLOSE_ICON,
                                Action::Cancel,
                                false,
                                false,
                                29.,
                                cx,
                            ))
                            .child(button_key(
                                "common.save",
                                CHECK_ICON,
                                Action::Save,
                                true,
                                false,
                                29.,
                                cx,
                            )),
                    ),
                )
                .into_any_element(),
        )
    }

    pub(super) fn tuval_panel(&mut self, p: &Panel, b: &Board, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = p.menu?;
        let view = p.view.get();
        let bottom = matches!(menu, Menu::Keys | Menu::Shapes | Menu::Ink);
        let offset = if bottom && view.height > 340. { 78. } else { 8. };
        let height = (view.height - offset - 12.).max(96.);
        let width = if menu == Menu::Shapes { 270. } else { 322. };
        let inner = match menu {
            Menu::Boards => {
                let page = |mode| Action::Menu(Menu::Page(mode, b.revision));
                let mut out = list().child(menu_title("tuval.boards").when(b.own_page(), |title| {
                    title.child(
                        div()
                            .flex()
                            .flex_none()
                            .child(button_key("tuval.rename", EDIT_ICON, page(Operation::Rename), false, p.busy(), 31., cx))
                            .child(button_key("tuval.drop", REMOVE_ICON, page(Operation::Drop), false, p.busy(), 31., cx)),
                    )
                }));
                let mut pages = div().id("tuval-page-list").max_h(px(220.)).w_full().overflow_y_scroll();
                for page in &b.pages {
                    let id = page.id.clone();
                    let active = id == b.page.id;
                    pages = pages.child(
                        entry(format!("tuval-page-{id}"), active, p.busy())
                            .child(icon(
                                "icons/solar-document-bold-duotone.svg",
                                18.,
                                Theme::text_secondary(),
                            ))
                            .child(div().flex_1().min_w_0().truncate().child(page_label(page)))
                            .when(active, |row| {
                                row.child(icon(CHECK_ICON, 16., Theme::accent_primary_text()))
                            })
                            .when(!p.busy(), |row| {
                                row.on_click(cx.listener(move |this, _, _, cx| {
                                    let Some(p) = this.guild_shared.as_mut().filter(|p| !p.busy()) else {
                                        return;
                                    };
                                    p.close_menu();
                                    if !active {
                                        this.fetch_shared(None, Some(id.clone()), cx);
                                    }
                                    cx.notify();
                                }))
                            }),
                    );
                }
                out = out.child(pages);
                if b.access.write {
                    out = out.child(command(
                        "tuval.create",
                        PLUS_ICON,
                        page(Operation::Create),
                        p.busy() || b.pages.len() >= MAX_PAGES,
                        cx,
                    ));
                }
                if b.access.manage && b.access.write {
                    out = out.child(command(
                        "roomActivities.clear",
                        "icons/solar-trash-bin-minimalistic-bold-duotone.svg",
                        page(Operation::Clear),
                        p.busy() || b.objects.is_empty(),
                        cx,
                    ));
                }
                if !p.hidden.is_empty() {
                    out = out.child(command(
                        "tuval.reveal",
                        "icons/solar-eye-bold.svg",
                        Action::Reveal,
                        false,
                        cx,
                    ));
                }
                out.child(caption(format!(
                    "{} · {} / {}",
                    tr("tuval.auto"),
                    b.objects.len(),
                    MAX_OBJECTS
                )))
            }
            Menu::Page(mode, _) => {
                let mut out = list().gap(px(10.)).child(menu_title(mode.label()));
                let disabled =
                    p.busy() || (mode.naming() && p.field.as_ref().is_none_or(|i| i.read(cx).text().trim().is_empty()));
                if let Some(input) = &p.field {
                    out = out.child(field(input));
                } else {
                    out = out.child(caption(tr(if mode == Operation::Drop {
                        "tuval.dropHint"
                    } else {
                        "roomActivities.clearHint"
                    })));
                }
                out.child(submit(
                    if mode.naming() {
                        "common.save"
                    } else {
                        "guildTools.confirm"
                    },
                    Action::Submit,
                    !mode.naming(),
                    disabled,
                    cx,
                ))
            }
            Menu::Ink => self.tuval_ink(p, cx),
            Menu::Shapes => {
                let mut out = list();
                for shapes in Kind::SHAPES.chunks(4) {
                    let mut cells = row();
                    for &kind in shapes {
                        cells = cells.child(
                            button_key(
                                kind.label(),
                                kind.label(),
                                Action::Tool(Tool::Draw(kind)),
                                p.tool == Tool::Draw(kind),
                                false,
                                38.,
                                cx,
                            )
                            .flex_1(),
                        );
                    }
                    out = out.child(cells);
                }
                out
            }
            Menu::Keys => {
                let mut out = list().child(menu_title("tuval.keys"));
                for (text, keys) in [
                    ("tuval.select", "V / S / Esc"),
                    ("tuval.pen", "P / B"),
                    ("tuval.text", "T"),
                    ("tuval.note", "N"),
                    ("tuval.eraser", "E"),
                    ("tuval.media", "G"),
                    ("tuval.hand", "Space / H"),
                    ("tuval.plus", "Ctrl +"),
                    ("tuval.minus", "Ctrl −"),
                    ("tuval.zoom", "Ctrl 0"),
                    ("tuval.all", "Ctrl A"),
                    ("tuval.duplicate", "Ctrl D"),
                    ("tuval.undo", "Ctrl Z"),
                    ("tuval.redo", "Ctrl Shift Z"),
                    ("tuval.remove", "Del"),
                    ("tuval.keys", "Ctrl /"),
                ] {
                    out = out.child(
                        row().justify_between().px(px(5.)).py(px(3.)).child(tr(text)).child(
                            div()
                                .rounded(px(6.))
                                .border_1()
                                .border_color(Theme::border_subtle())
                                .px(px(6.))
                                .py(px(2.))
                                .text_size(px(12.))
                                .text_color(Theme::text_secondary())
                                .child(keys),
                        ),
                    );
                }
                out
            }
            Menu::Share => {
                let mut out = list()
                    .child(menu_title("tuval.share"))
                    .child(command(
                        "tuval.download",
                        "icons/solar-download-bold-duotone.svg",
                        Action::Export(Export::Save),
                        p.exporting,
                        cx,
                    ))
                    .child(command(
                        "tuval.copy",
                        COPY_ICON,
                        Action::Export(Export::Copy),
                        p.exporting,
                        cx,
                    ))
                    .child(command(
                        "tuval.send",
                        "icons/lucide-send.svg",
                        Action::Export(Export::Send),
                        p.exporting,
                        cx,
                    ));
                if b.access.attach {
                    out = out.child(div().w_full().h(px(1.)).bg(Theme::border_subtle()));
                    if let Some(link) = &p.link {
                        out = out
                            .child(
                                div()
                                    .p(px(8.))
                                    .rounded(px(8.))
                                    .bg(Theme::surface_inset())
                                    .truncate()
                                    .child(link.clone()),
                            )
                            .child(command(
                                "common.copy",
                                COPY_ICON,
                                Action::Export(Export::Link),
                                false,
                                cx,
                            ));
                    } else {
                        out = out.child(command(
                            "tuval.link",
                            "icons/solar-link-round-bold-duotone.svg",
                            Action::Export(Export::Link),
                            p.exporting,
                            cx,
                        ));
                    }
                    out = out.child(caption(tr("tuval.public")));
                }
                out
            }
            Menu::Report => {
                let mut out = list().child(menu_title("tuval.report"));
                let mut authors = std::collections::BTreeMap::new();
                for o in p
                    .picked()
                    .into_iter()
                    .filter(|o| !o.by.is_empty() && o.by != b.access.user)
                {
                    *authors.entry(o.by).or_insert(0usize) += 1;
                }
                let ready = authors.contains_key(&p.report_by)
                    && p.field.as_ref().is_some_and(|i| !i.read(cx).text().trim().is_empty());
                // A single author needs no choice.
                let choose = authors.len() > 1;
                for (id, count) in authors {
                    if !choose {
                        out = out.child(row().px(px(8.)).py(px(4.)).child(self.tuval_author(p, &id, cx)));
                        continue;
                    }
                    out = out.child(
                        entry(format!("tuval-author-{id}"), id == p.report_by, p.reporting)
                            .child(self.tuval_author(p, &id, cx))
                            .child(count.to_string())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(p) = this.guild_shared.as_mut().filter(|p| !p.reporting) {
                                    p.report_by = id.clone();
                                    cx.notify();
                                }
                            })),
                    );
                }
                if let Some(input) = &p.field {
                    out = out.child(field(input));
                }
                out.child(
                    entry("tuval-report-hide", false, p.reporting)
                        .child(
                            div()
                                .size(px(17.))
                                .rounded(px(5.))
                                .border_1()
                                .border_color(Theme::border_default())
                                .flex()
                                .justify_center()
                                .items_center()
                                .when(p.report_hide, |d| {
                                    d.bg(Theme::accent_primary())
                                        .child(icon(CHECK_ICON, 13., rgb(0x192006)))
                                }),
                        )
                        .child(tr("tuval.hide"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(p) = this.guild_shared.as_mut().filter(|p| !p.reporting) {
                                p.report_hide = !p.report_hide;
                                cx.notify();
                            }
                        })),
                )
                .child(
                    Btn::new("tuval-submit", tr("tuval.report"))
                        .disabled(p.reporting || !ready)
                        .on_click(cx.listener(|this, _, window, cx| this.tuval_action(Action::Report, window, cx))),
                )
            }
        };
        let card = div()
            .id("tuval-panel")
            .debug_selector(|| "tuval-panel".into())
            .w(px(width))
            .max_w_full()
            .max_h(px(height))
            .overflow_y_scroll()
            .occlude()
            .shadow_lg()
            .rounded(px(16.))
            .border_1()
            .border_color(Theme::border_subtle())
            .bg(Theme::surface_raised())
            .p(px(10.))
            .child(inner);
        Some(
            centered()
                .when(bottom, |d| d.bottom(px(offset)))
                .when(!bottom, |d| d.top(px(offset)))
                .child(card)
                .into_any_element(),
        )
    }

    fn tuval_ink(&self, p: &Panel, cx: &mut Context<Self>) -> gpui::Div {
        let kind = selected_kind(p);
        let props = p.styling.as_ref().map(|(_, options)| options).unwrap_or(&p.options);
        let paper = kind == Kind::Note;
        let text = kind.text();
        let selected = if paper { props.paper } else { props.color };
        let palette = if paper { PAPERS } else { PALETTE };
        let mut colors = row().gap(px(5.)).justify_between().flex_wrap().p(px(5.));
        for (i, shade) in palette.into_iter().enumerate() {
            colors = colors.child(
                div()
                    .id(("tuval-swatch", i))
                    .size(px(30.))
                    .rounded_full()
                    .border_2()
                    .border_color(if shade == selected {
                        Theme::text_primary()
                    } else {
                        Theme::surface_raised()
                    })
                    .p(px(2.))
                    .cursor_pointer()
                    .hover(|s| s.border_color(Theme::text_secondary()))
                    .child(
                        div()
                            .size_full()
                            .rounded_full()
                            .bg(rgb(shade))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(shade == selected, |d| {
                                d.child(icon(
                                    CHECK_ICON,
                                    14.,
                                    rgb(if paper || shade == 0xffffff { 0x222222 } else { 0xffffff }),
                                ))
                            }),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let Some(p) = this.guild_shared.as_mut() else { return };
                        let options = update_options(p);
                        if paper {
                            options.paper = shade;
                        } else {
                            options.color = shade;
                            if let Some(field) = &p.field {
                                field.update(cx, |field, cx| field.set_text(&format!("#{shade:06x}"), cx));
                            }
                        }
                        cx.notify();
                    })),
            );
        }
        let mut out = list().gap(px(10.)).child(colors);
        if let Some(input) = &p.field {
            out = out.child(
                row()
                    .child(div().flex_1().child(caption(tr("tuval.custom"))))
                    .child(div().size(px(18.)).rounded_full().bg(rgb(selected)))
                    .child(div().w(px(104.)).child(field(input))),
            );
        }
        if text {
            let mut fonts = row();
            for name in ["sans", "serif", "mono", "hand"] {
                fonts = fonts.child(
                    entry(format!("tuval-font-{name}"), props.font == name, false)
                        .flex_1()
                        .justify_center()
                        .font(gpui::font(art::family(name)))
                        .text_size(px(18.))
                        .child("Aa")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(p) = this.guild_shared.as_mut() {
                                update_options(p).font = name.into();
                                cx.notify();
                            }
                        })),
                );
            }
            out = out.child(fonts);
        }
        let width = if text { props.text_size } else { props.size };
        let look = SliderLook {
            height: 24.,
            track: 6.,
            track_color: Theme::surface_inset(),
            thumb: 14.,
            thumb_color: Theme::accent_primary(),
        };
        let range = if text { (6., 120.) } else { (1., 24.) };
        let slider = accent_slider("tuval-size", width as f32, range, 1., look, cx.listener(move |this, value: &f32, _, cx| {
                let Some(p) = this.guild_shared.as_mut() else { return };
                let options = update_options(p);
                if text {
                    options.text_size = value.round() as i32;
                } else {
                    options.size = value.round() as i32;
                }
                cx.notify();
            }));
        out = out.child(
            row()
                .child(caption(tr(if text { "tuval.fontSize" } else { "tuval.width" })))
                .child(div().flex_1().min_w_0().child(slider))
                .child(div().w(px(28.)).text_size(px(12.)).child(width.to_string())),
        );
        if kind.shape() && !kind.path() {
            let mut fills = row();
            for (filled, label) in [(false, "tuval.outline"), (true, "tuval.fill")] {
                fills = fills.child(
                    entry(format!("tuval-fill-{label}"), props.filled == filled, false)
                        .flex_1()
                        .justify_center()
                        .child(tr(label))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            if let Some(p) = this.guild_shared.as_mut() {
                                update_options(p).filled = filled;
                                cx.notify();
                            }
                        })),
                );
            }
            out = out.child(fills);
        }
        if p.styling.is_some() {
            out = out.child(submit("common.save", Action::Save, false, p.busy(), cx));
        }
        out
    }
}
