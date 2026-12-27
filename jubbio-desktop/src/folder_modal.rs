//! `FolderModal.tsx`: create / edit / delete a server folder of the rail (name, colour, live preview).
use crate::{
    home::HomeView,
    input::{Edited, TextInput},
    theme::{alpha, tw, Theme},
    ui::{icon, Dialog, MenuEntry, Side},
};
use crate::ui::tooltip::SimpleTooltip;
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, Rgba, SharedString, Window};
use serde_json::{json, Value};

/// (name key, hex, value)
const PRESETS: [(&str, &str, i64); 8] = [
    ("server.colorRed", "#FF0000", 16711680),
    ("server.colorOrange", "#FF8C00", 16747520),
    ("server.colorYellow", "#FFD700", 16766720),
    ("server.colorGreen", "#00FF00", 65280),
    ("server.colorCyan", "#00CED1", 52945),
    ("server.colorBlue", "#0080FF", 33023),
    ("server.colorPurple", "#8B00FF", 9109759),
    ("server.colorPink", "#FF69B4", 16738740),
];

pub(crate) struct FolderModal {
    /// `None`: a new folder.
    folder: Option<String>,
    name: Entity<TextInput>,
    hex: Entity<TextInput>,
    color: Option<i64>,
    busy: bool,
    error: Option<String>,
}

fn int_hex(value: i64) -> String {
    format!("#{:06X}", value & 0xFFFFFF)
}

fn color_of(value: Option<i64>) -> Rgba {
    gpui::rgb(value.map_or(0x6366f1, |v| (v & 0xFFFFFF) as u32))
}

fn folder_menu_entries(folder: &Value) -> Vec<MenuEntry> {
    let name = folder["name"].as_str().unwrap_or_default().to_owned();
    vec![
        MenuEntry::color_heading(name, color_of(folder["color"].as_i64())),
        MenuEntry::item("edit", crate::i18n::tr("server.editFolder"))
            .icon("icons/solar-pen-bold-duotone.svg"),
        MenuEntry::separator(),
        MenuEntry::item("delete", crate::i18n::tr("server.deleteFolder"))
            .icon("icons/solar-trash-bin-trash-bold-duotone.svg").destructive(),
    ]
}

#[cfg(test)]
#[test]
fn folder_menu_preserves_name_color_and_action_order() {
    for (color, expected) in [(Some(0x8b5cf6), 0x8b5cf6), (Some(0), 0), (None, 0x6366f1)] {
        let row = json!({"name": "İstanbul & Müzik 🎵", "color": color});
        let entries = folder_menu_entries(&row);
        let [title, edit, line, delete] = entries.as_slice() else { panic!("unexpected folder menu") };
        assert!(title.heading && title.disabled && title.action.is_empty());
        assert_eq!(title.label.as_ref(), "İstanbul & Müzik 🎵");
        assert_eq!(title.icon_color, Some(gpui::rgb(expected)));
        assert_eq!(edit.action.as_ref(), "edit");
        assert!(line.separator);
        assert_eq!(delete.action.as_ref(), "delete");
        assert!(delete.destructive);
    }
}

impl HomeView {
    pub(crate) fn open_folder_menu(
        &mut self,
        folder: String,
        center: gpui::Point<gpui::Pixels>,
        horizontal: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(row) = self.display_stores().guild_folders.get(&folder) else { return };
        let entries = folder_menu_entries(row);
        self.show_menu(crate::menus::Owner::Folder(folder), entries, Vec::new(), center, window, cx);
        // GuildFolder's 1px sr-only trigger sits on the leading edge of the 44px button.
        let (origin, side) = if horizontal {
            (gpui::point(center.x - px(23.0), center.y - px(0.5)), Side::Top)
        } else {
            (gpui::point(center.x - px(0.5), center.y - px(23.0)), Side::Right)
        };
        let trigger = gpui::Bounds::new(origin, gpui::size(px(1.0), px(1.0)));
        if let Some(open) = &self.open_menu {
            open.menu.update(cx, |menu, _| menu.place_centered_dropdown(trigger, side, 28.0, 200.0, window));
        }
    }

    pub(crate) fn folder_menu_picked(&mut self, folder: String, action: &str, cx: &mut Context<Self>) {
        match action {
            "edit" => self.open_folder_modal(Some(folder), None, cx),
            "delete" => self.delete_folder(folder, false, cx),
            _ => {}
        }
    }

    pub(crate) fn open_folder_modal(&mut self, folder: Option<String>, window: Option<&mut Window>, cx: &mut Context<Self>) {
        let existing = folder.as_ref().and_then(|id| self.stores.guild_folders.get(id)).cloned();
        let name = cx.new(|cx| {
            let mut input = TextInput::new(crate::i18n::tr("server.folderNamePlaceholder"), false, cx)
                .with_max_len(100)
                .with_max_bytes(400)
                .with_text_size(14.0)
                .with_placeholder_alpha(1.0);
            if let Some(row) = &existing {
                input.set_text(row["name"].as_str().unwrap_or_default(), cx);
            }
            input
        });
        let hex = cx.new(|cx| {
            TextInput::new("#FF0000", false, cx)
                .with_max_len(7)
                .with_char_filter(|c| c == '#' || c.is_ascii_hexdigit())
                .with_text_size(12.0)
                .with_placeholder_alpha(1.0)
        });
        let color = match &existing {
            Some(row) => row["color"].as_i64(),
            None => Some(PRESETS[0].2),
        };
        if let Some(value) = existing.as_ref().and_then(|row| row["color"].as_i64()) {
            hex.update(cx, |input, cx| input.set_text(&int_hex(value), cx));
        }
        cx.subscribe(&name, |_, _, _: &Edited, cx| cx.notify()).detach();
        cx.subscribe(&hex, |this, input, _: &Edited, cx| {
            let text = input.read(cx).text().to_uppercase();
            let text = if text.starts_with('#') { text } else { format!("#{text}") };
            if text.len() == 7 {
                if let Ok(value) = i64::from_str_radix(&text[1..], 16) {
                    if let Some(modal) = this.folder_modal.as_mut() {
                        modal.color = Some(value);
                    }
                }
            }
            cx.notify();
        })
        .detach();
        if let Some(window) = window {
            name.read(cx).focus(window);
        }
        self.folder_modal = Some(FolderModal { folder, name, hex, color, busy: false, error: None });
        cx.notify();
    }

    pub(crate) fn close_folder_modal(&mut self, cx: &mut Context<Self>) -> bool {
        match self.folder_modal.as_ref() {
            Some(modal) if modal.busy => true,
            Some(_) => {
                self.folder_modal = None;
                cx.notify();
                true
            }
            None => false,
        }
    }

    fn folder_modal_save(&mut self, cx: &mut Context<Self>) {
        let Some(modal) = self.folder_modal.as_mut().filter(|m| !m.busy) else { return };
        let name = modal.name.read(cx).text().trim().to_owned();
        if name.is_empty() {
            modal.error = Some(crate::i18n::tr("server.folderNameEmpty").to_owned());
            cx.notify();
            return;
        }
        if name.chars().count() > 100 {
            modal.error = Some(crate::i18n::tr("server.folderNameTooLong").to_owned());
            cx.notify();
            return;
        }
        modal.busy = true;
        modal.error = None;
        let (folder, color) = (modal.folder.clone(), modal.color);
        self.run_in_background(
            move |api| match &folder {
                Some(id) => crate::rest::guilds::update_guild_folder(
                    &api,
                    id,
                    &crate::rest::guilds::UpdateFolderRequest { name: Some(name), color, ..Default::default() },
                ),
                None => crate::rest::guilds::create_guild_folder(
                    &api,
                    &crate::rest::guilds::CreateFolderRequest { name, color, ..Default::default() },
                ),
            },
            move |this, result, cx| {
                match result {
                    Ok(item) => {
                        let entry = this.stores.guild_folders.entry(item.id.clone()).or_insert_with(|| json!({}));
                        entry["id"] = json!(item.id);
                        entry["name"] = json!(item.name);
                        entry["color"] = json!(item.color);
                        if entry.get("position").is_none() || !item.position.is_empty() {
                            entry["position"] = json!(item.position);
                        }
                        this.folder_modal = None;
                        this.refresh_rail(cx);
                    }
                    Err(error) => {
                        if let Some(modal) = this.folder_modal.as_mut() {
                            modal.busy = false;
                            modal.error = Some(if error.message.is_empty() {
                                crate::i18n::tr("server.errorOccurred").to_owned()
                            } else {
                                error.message
                            });
                        }
                    }
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn delete_folder(&mut self, folder: String, from_modal: bool, cx: &mut Context<Self>) {
        if let Some(modal) = self.folder_modal.as_mut() {
            modal.busy = true;
            modal.error = None;
        }
        let target = folder.clone();
        self.run_in_background(
            move |api| crate::rest::guilds::delete_guild_folder(&api, &target),
            move |this, result, cx| {
                match result {
                    Ok(()) => {
                        this.stores.guild_folders.remove(&folder);
                        this.expanded.remove(&folder);
                        // the folder's servers return to the ungrouped list
                        for row in this.stores.guild_positions.values_mut() {
                            if row["folder_id"].as_str() == Some(folder.as_str()) {
                                row["folder_id"] = Value::Null;
                            }
                        }
                        this.folder_modal = None;
                        this.refresh_rail(cx);
                    }
                    Err(error) => {
                        if from_modal {
                            if let Some(modal) = this.folder_modal.as_mut() {
                                modal.busy = false;
                                modal.error = Some(if error.message.is_empty() {
                                    crate::i18n::tr("server.deleteFailed").to_owned()
                                } else {
                                    error.message
                                });
                            }
                        } else {
                            this.toast(crate::auth::ToastKind::Error, &error.message, "", cx);
                        }
                    }
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn folder_modal_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let modal = self.folder_modal.as_ref()?;
        let tr = crate::i18n::tr;
        let edit = modal.folder.is_some();
        let (busy, error, color) = (modal.busy, modal.error.clone(), modal.color);
        let name_text = modal.name.read(cx).text().to_owned();
        let name_input = modal.name.clone();
        let hex_input = modal.hex.clone();
        let folder_id = modal.folder.clone();
        let shown = color_of(color);

        let preview = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .p(px(16.0))
            .rounded(px(14.0))
            .border_1()
            .border_color(Theme::border_subtle())
            .bg(alpha(shown, 0.08))
            .child(
                div()
                    .size(px(40.0))
                    .flex_none()
                    .rounded(px(14.0))
                    .bg(shown)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(18.0))
                    .font(crate::theme::inter(FontWeight::BOLD))
                    .text_color(Theme::text_primary())
                    .child(SharedString::from(
                        name_text.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "K".into()),
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(shown)
                            .child(SharedString::from(if name_text.is_empty() {
                                tr("server.folderName").to_owned()
                            } else {
                                name_text.clone()
                            })),
                    )
                    .child(div().text_size(px(12.0)).text_color(Theme::text_muted()).child(tr("server.preview"))),
            );

        let tile = |path: &'static str| {
            div()
                .size(px(36.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(10.0))
                .bg(alpha(Theme::surface_inset(), 0.4))
                .child(icon(path, 16.0, Theme::text_tertiary()))
        };
        let name_card = div()
            .rounded(px(14.0))
            .bg(alpha(Theme::surface_inset(), 0.4))
            .border_1()
            .border_color(Theme::border_subtle())
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(16.0))
                    .py(px(12.0))
                    .child(tile("icons/lucide-type.svg"))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().mb(px(4.0)).text_size(px(12.0)).text_color(Theme::text_muted()).child(tr("server.folderName")))
                            .child(name_input),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(12.0))
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(format!("{}/100", name_text.chars().count()))),
                    ),
            );

        let mut swatches = div().flex().flex_wrap().gap(px(8.0));
        for (key, hex, value) in PRESETS {
            let selected = color == Some(value);
            swatches = swatches.child(
                div()
                    .id(SharedString::from(format!("folder-color-{value}")))
                    .simple_tooltip(format!("folder-color-tip-{value}"), crate::i18n::tr(key))
                    .size(px(32.0))
                    .rounded(px(10.0))
                    .bg(gpui::rgb(u32::from_str_radix(&hex[1..], 16).unwrap_or(0)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .when(selected, |d| d.border_2().border_color(tw::white()))
                    .hover(|s| s.border_2().border_color(Theme::border_default()))
                    .when(selected, |d| d.child(icon("icons/lucide-check.svg", 14.0, Theme::text_primary())))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let input = this.folder_modal.as_mut().map(|modal| {
                            modal.color = Some(value);
                            modal.hex.clone()
                        });
                        if let Some(input) = input {
                            input.update(cx, |input, cx| input.set_text(hex, cx));
                        }
                        cx.notify();
                    })),
            );
        }
        let color_card = div()
            .rounded(px(14.0))
            .bg(alpha(Theme::surface_inset(), 0.4))
            .border_1()
            .border_color(Theme::border_subtle())
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(16.0))
                    .py(px(12.0))
                    .border_b_1()
                    .border_color(Theme::border_subtle())
                    .child(tile("icons/solar-palette-bold-duotone.svg"))
                    .child(
                        div()
                            .flex_1()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_primary())
                                    .child(tr("server.colorSelection")),
                            )
                            .child(div().text_size(px(12.0)).text_color(Theme::text_muted()).child(tr("server.colorSelectionDesc"))),
                    )
                    .child(
                        div()
                            .size(px(32.0))
                            .rounded(px(10.0))
                            .border_2()
                            .border_color(Theme::border_default())
                            .bg(shown),
                    ),
            )
            .child(
                div().p(px(12.0)).child(swatches).child(
                    div()
                        .mt(px(12.0))
                        .pt(px(12.0))
                        .border_t_1()
                        .border_color(Theme::border_subtle())
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().size(px(32.0)).rounded(px(10.0)).border_2().border_color(Theme::border_default()).bg(shown))
                        .child(
                            div()
                                .w(px(96.0))
                                .h(px(32.0))
                                .px(px(12.0))
                                .flex()
                                .items_center()
                                .rounded(px(10.0))
                                .bg(alpha(Theme::surface_overlay(), 0.5))
                                .border_1()
                                .border_color(Theme::border_subtle())
                                .text_color(Theme::text_primary())
                                .child(div().flex_1().min_w_0().child(hex_input)),
                        )
                        .child(div().text_size(px(12.0)).text_color(Theme::text_muted()).child(tr("server.custom"))),
                ),
            );

        let mut body = div().px(px(20.0)).py(px(16.0)).flex().flex_col().gap(px(20.0)).child(preview).child(name_card).child(color_card);
        if let Some(message) = error {
            body = body.child(
                div()
                    .px(px(16.0))
                    .py(px(12.0))
                    .rounded(px(14.0))
                    .bg(alpha(tw::red_500(), 0.1))
                    .border_1()
                    .border_color(alpha(tw::red_500(), 0.2))
                    .text_size(px(14.0))
                    .text_color(tw::red_400())
                    .child(SharedString::from(message)),
            );
        }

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
                base.bg(Theme::accent_primary()).text_color(Theme::on_accent_button()).font(crate::theme::inter(FontWeight::SEMIBOLD))
            } else {
                base.bg(alpha(Theme::surface_inset(), 0.4)).text_color(Theme::text_secondary()).font(crate::theme::inter(FontWeight::MEDIUM))
            };
            if disabled {
                base.opacity(0.5).cursor_not_allowed()
            } else {
                base.cursor_pointer().hover(move |s| if primary { s.bg(alpha(Theme::accent_primary(), 0.9)) } else { s.bg(Theme::interactive_muted()) })
            }
        };
        let footer = div()
            .px(px(20.0))
            .py(px(16.0))
            .border_t_1()
            .border_color(Theme::border_subtle())
            .flex()
            .items_center()
            .gap(px(8.0))
            .when_some(folder_id.clone().filter(|_| edit), |row, id| {
                let delete = div()
                    .id("folder-modal-delete")
                    .h(px(40.0))
                    .px(px(16.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .rounded(px(14.0))
                    .bg(alpha(tw::red_500(), 0.1))
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(tw::red_400())
                    .child(icon("icons/solar-trash-bin-trash-bold-duotone.svg", 16.0, tw::red_400()))
                    .child(tr("server.deleteFolder"));
                row.child(if busy {
                    delete.opacity(0.5).cursor_not_allowed().into_any_element()
                } else {
                    delete
                        .cursor_pointer()
                        .hover(|s| s.bg(alpha(tw::red_500(), 0.2)))
                        .on_click(cx.listener(move |this, _, _, cx| this.delete_folder(id.clone(), true, cx)))
                        .into_any_element()
                })
            })
            .child(div().flex_1())
            .child(button("folder-modal-cancel", tr("server.giveUp").into(), false, busy).on_click(cx.listener(|this, _, _, cx| {
                this.close_folder_modal(cx);
            })))
            .child(
                button(
                    "folder-modal-save",
                    tr(if busy { "server.saving" } else if edit { "server.save" } else { "server.create" }).into(),
                    true,
                    busy || name_text.trim().is_empty(),
                )
                .on_click(cx.listener(|this, _, _, cx| this.folder_modal_save(cx))),
            );
        let close = cx.entity();
        Some(
            Dialog::new("folder-modal")
                .priority(240)
                .max_width(480.0)
                .on_dismiss(move |_, cx| {
                    close.update(cx, |this, cx| {
                        this.close_folder_modal(cx);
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
                        .child(tr(if edit { "server.editFolder" } else { "server.newFolder" })),
                )
                .child(body)
                .child(footer)
                .into_any_element(),
        )
    }
}
