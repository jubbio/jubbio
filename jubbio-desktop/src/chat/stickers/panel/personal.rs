use super::*;
pub(super) fn source_id(item: &Sticker) -> &str {
    if item.source_id.is_empty() {
        &item.id
    } else {
        &item.source_id
    }
}
pub(super) fn can_collect(item: &Sticker) -> bool {
    item.available != Some(false)
        && (item.guild_id.is_none() || item.allow_pack_copy)
        && (!item.id.starts_with("u:") || !item.source_id.is_empty())
}
pub(super) struct Library {
    pub(super) focus: Option<UserPack>,
    pub(super) collect: bool,
    pub(super) editing: bool,
    pub(super) name: Entity<TextInput>,
    preview: Option<String>,
    confirm: Option<&'static str>,
    removing: String,
    rename: bool,
    pub(super) notice: Option<&'static str>,
    epoch: u64,
    pub(super) busy: bool,
}
impl Library {
    pub(super) fn new(cx: &mut Context<HomeView>) -> Self {
        Self {
            focus: None,
            collect: false,
            editing: false,
            name: field("stickers.packName", "", cx),
            preview: None,
            confirm: None,
            removing: String::new(),
            rename: false,
            notice: None,
            epoch: 0,
            busy: false,
        }
    }
    pub(super) fn can_reorder(&self) -> bool {
        !self.busy && !self.rename && self.confirm.is_none() && self.notice.is_none()
    }
    pub(super) fn cap(&self, limit: usize) -> usize {
        if self.collect {
            limit.saturating_sub(self.focus.as_ref().map_or(0, |p| p.count))
        } else {
            3
        }
    }
}

impl Panel {
    pub(super) fn creation_quota(&self, limit: usize) -> PackQuota {
        PackQuota { used: self.packs.iter().filter(|p| p.owned).count(), limit }
    }

    pub(super) fn creation_block_reason(&self, quota: PackQuota) -> Option<&'static str> {
        if quota.full() || self.library.notice == Some("stickers.packCreationBlocked") {
            Some("stickers.packCreationBlocked")
        } else if self.oversized_owned_pack(quota.limit).is_some() || self.library.notice == Some("stickers.oversizedPack") {
            Some("stickers.oversizedPack")
        } else {
            None
        }
    }

    fn install_quota(&self, pack: &UserPack, limit: usize) -> PackQuota {
        PackQuota {
            used: pack.installed_count.unwrap_or_else(|| self.packs.iter().filter(|p| p.installed && !p.owned).count()),
            limit: pack.install_limit.unwrap_or(limit),
        }
    }

    pub(super) fn oversized_owned_pack(&self, limit: usize) -> Option<&UserPack> {
        if limit != 30 {
            return None;
        }
        self.packs.iter().find(|pack| pack.owned && pack.count > limit)
    }

    pub(crate) fn previewing_pack(&self) -> bool {
        self.library.preview.is_some()
    }
}

impl HomeView {
    pub(super) fn pack_search_changed(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.message_ui.sticker_panel.as_mut() else {
            return;
        };
        if p.library.collect || p.selected.is_some() || (p.library.busy && !p.previewing_pack()) {
            return;
        }
        let token = pack_token(p.search.read(cx).text());
        if token != p.library.preview || p.library.focus.is_some() {
            p.library = Library::new(cx);
            p.file_error = None;
            if let Some(key) = token {
                self.preview_user_pack(key, cx);
            }
        }
    }
    pub(crate) fn preview_user_pack(&mut self, key: String, cx: &mut Context<Self>) {
        let Some(key) = pack_token(&key) else { return };
        let Some(p) = self.message_ui.sticker_panel.as_mut() else {
            return;
        };
        p.library = Library::new(cx);
        p.library.preview = Some(key);
        p.selected = None;
        p.scroll.set_offset(gpui::point(px(0.), px(0.)));
        self.pack_request("preview", None, cx);
    }
    fn close_pack_controls(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.message_ui.sticker_panel.as_mut() else {
            return;
        };
        if p.direct {
            self.dismiss_shared_pack(cx);
            return;
        }
        let preview = p.previewing_pack();
        if p.library.busy && !preview {
            return;
        }
        p.library = Library::new(cx);
        p.file_error = None;
        if let Some((name, items)) = p.draft.take() {
            p.library.name = name;
            p.library.collect = true;
            p.selected = Some(items);
        } else if preview {
            p.search.update(cx, |input, cx| input.clear(cx));
            self.request_klipy(true, cx);
        }
        cx.notify();
    }
    fn open_pack_menu(&mut self, id: &str, window: &mut gpui::Window, cx: &mut Context<Self>) {
        use crate::{menus::Owner, ui::MenuEntry};
        if self
            .open_menu
            .as_ref()
            .is_some_and(|menu| matches!(&menu.owner, Owner::StickerPack(key) if key == id))
        {
            self.open_menu = None;
            cx.notify();
            return;
        }
        let Some(p) = self.message_ui.sticker_panel.as_ref() else {
            return;
        };
        if p.library.busy || p.busy || p.selected.is_some() || p.previewing_pack() {
            return;
        }
        let Some(pack) = p.packs.iter().find(|pack| pack.id == id) else {
            return;
        };
        let mut entries = Vec::new();
        if pack.owned {
            let full = pack.count >= self.sticker_pack_limit();
            entries.push(
                MenuEntry::item("select", tr("stickers.selectPack"))
                    .icon("icons/lucide-plus.svg")
                    .disabled(full),
            );
            entries.push(
                MenuEntry::item("upload", tr("stickers.upload"))
                    .icon("icons/solar-upload-bold-duotone.svg")
                    .disabled(full),
            );
            if pack.count > 0 {
                entries.push(MenuEntry::item("edit", tr("stickers.editItems")).icon("icons/lucide-list-checks.svg"));
            }
            entries.push(MenuEntry::item("rename", tr("chat.upload.rename")).icon("icons/lucide-pencil.svg"));
            entries.push(MenuEntry::separator());
        }
        if pack.owned || !pack.share_key.is_empty() {
            entries.push(MenuEntry::item("share", tr("stickers.sharePack")).icon("icons/solar-link-bold-duotone.svg"));
            if pack.owned && !pack.share_key.is_empty() {
                entries.push(
                    MenuEntry::item("private", tr("stickers.revokePack"))
                        .icon("icons/solar-link-broken-bold-duotone.svg"),
                );
            }
            entries.push(MenuEntry::separator());
        }
        entries.push(if pack.owned {
            MenuEntry::item("delete", tr("stickers.deletePack"))
                .icon("icons/lucide-trash-2.svg")
                .destructive()
        } else {
            MenuEntry::item("uninstall", tr("stickers.uninstall"))
                .icon("icons/lucide-trash-2.svg")
                .destructive()
        });
        let anchor = crate::ui::anchor::bounds(&format!("pack-actions-{id}"));
        self.show_menu(
            Owner::StickerPack(id.into()),
            entries,
            Vec::new(),
            window.mouse_position(),
            window,
            cx,
        );
        if let (Some(open), Some(anchor)) = (&self.open_menu, anchor) {
            open.menu.update(cx, |menu, _| {
                menu.set_toggle_trigger(anchor);
                menu.place_dropdown_end(anchor, 4., window);
            });
        }
    }

    pub(crate) fn pack_menu_picked(
        &mut self,
        id: &str,
        action: &str,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .message_ui
            .emoji_picker
            .as_ref()
            .is_none_or(|p| p.mode != crate::chat::emoji_picker::Mode::Stickers)
        {
            return;
        }
        let limit = self.sticker_pack_limit();
        let Some(p) = self.message_ui.sticker_panel.as_mut() else {
            return;
        };
        if p.library.busy || p.busy || p.settings.is_some() || p.selected.is_some() || p.previewing_pack() {
            return;
        }
        let Some(pack) = p.packs.iter().find(|f| f.id == id) else {
            return;
        };
        if !pack.owned && !matches!(action, "share" | "uninstall") {
            return;
        }
        if action == "share" && !pack.owned && pack.share_key.is_empty() {
            return;
        }
        if matches!(action, "select" | "upload") && pack.count >= limit {
            return;
        }
        p.library = Library::new(cx);
        p.file_error = None;
        p.library.focus = Some(pack.clone());
        match action {
            "edit" => p.library.editing = true,
            "select" => self.begin_collection(false, window, cx),
            "upload" => self.sticker_pick_file(cx),
            "rename" => self.rename_pack(window, cx),
            "share" => self.pack_request("share", None, cx),
            "private" => self.pack_request("private", None, cx),
            "delete" => self.pack_request("delete", None, cx),
            "uninstall" => self.pack_request("uninstall", None, cx),
            _ => return,
        }
        cx.notify();
    }
    fn rename_pack(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let Some(lib) = self.message_ui.sticker_panel.as_mut().map(|p| &mut p.library) else {
            return;
        };
        let Some(pack) = &lib.focus else { return };
        lib.rename = true;
        lib.name = field("stickers.packName", &pack.name, cx);
        lib.name.update(cx, |input, _| input.set_max_len(Some(40)));
        lib.name.read(cx).focus(window);
        cx.subscribe(&lib.name, |this, _, _: &crate::input::Submit, cx| {
            this.pack_request("rename", None, cx);
        })
        .detach();
        cx.notify();
    }
    pub(super) fn begin_collection(&mut self, new: bool, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let limit = self.sticker_pack_limit();
        if let Some(p) = self.message_ui.sticker_panel.as_mut() {
            if p.library.busy || p.previewing_pack() {
                return;
            }
            p.file_error = None;
            if new {
                p.library = Library::new(cx);
                let placeholder = if p.creation_block_reason(p.creation_quota(limit)).is_some() {
                    "stickers.packLinkOnly"
                } else {
                    "stickers.packNameOrLink"
                };
                p.library.name = field(placeholder, "", cx);
                p.library.name.read(cx).focus(window);
                cx.subscribe(&p.library.name, |_, _, _: &Edited, cx| cx.notify())
                    .detach();
                cx.subscribe(&p.library.name, |this, _, _: &crate::input::Submit, cx| {
                    this.finish_collection(cx);
                })
                .detach();
            }
            p.library.name.update(cx, |input, _| input.set_max_len(Some(2048)));
            p.library.notice = None;
            p.library.collect = true;
            let mut seen = std::collections::HashSet::new();
            p.selected
                .get_or_insert_with(Vec::new)
                .retain(|item| seen.insert(source_id(item).to_owned()));
            cx.notify();
        }
    }
    pub(super) fn finish_collection(&mut self, cx: &mut Context<Self>) {
        let limit = self.sticker_pack_limit();
        let Some(p) = self.message_ui.sticker_panel.as_mut() else {
            return;
        };
        if !p.library.collect || p.library.busy {
            return;
        }
        if p.library.focus.is_some() && p.selected.as_ref().is_none_or(Vec::is_empty) {
            return;
        }
        if p.library.focus.is_none() {
            let text = p.library.name.read(cx).text().trim();
            if let Some(token) = pack_token(text) {
                p.draft = Some((p.library.name.clone(), p.selected.take().unwrap_or_default()));
                self.preview_user_pack(token, cx);
                return;
            }
            if p.busy || p.error.is_some() || p.creation_block_reason(p.creation_quota(limit)).is_some()
                || looks_like_link(text)
                || !(1..=40).contains(&text.chars().count())
            {
                return;
            }
        }
        let action = if p.library.focus.is_none() { "create" } else { "add" };
        self.pack_request(action, None, cx);
    }
    fn pack_request(&mut self, action: &'static str, order: Option<Vec<String>>, cx: &mut Context<Self>) {
        let Some(owner) = self.data().map(|d| d.me.id) else {
            return;
        };
        let limit = self.sticker_pack_limit();
        let Some(p) = self.message_ui.sticker_panel.as_mut() else {
            return;
        };
        if action == "install" && p.library.focus.as_ref().is_none_or(|pack| {
            pack.owned || pack.installed || p.install_quota(pack, limit).full()
        }) {
            return;
        }
        let lib = &mut p.library;
        let preview = action == "preview";
        if lib.busy || (p.busy && !preview) {
            return;
        }
        if matches!(action, "private" | "delete" | "remove" | "uninstall") && lib.confirm != Some(action) {
            lib.confirm = Some(action);
            cx.notify();
            return;
        }
        let name = lib.name.read(cx).text().trim().to_string();
        if matches!(action, "create" | "rename") && !(1..=40).contains(&name.chars().count()) {
            lib.notice = Some("stickers.packName");
            cx.notify();
            return;
        }
        let active = lib.focus.as_ref();
        let token = lib
            .preview
            .clone()
            .unwrap_or_else(|| active.map(|a| a.share_key.clone()).unwrap_or_default());
        if action == "share" && !token.is_empty() {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(pack_url(&token)));
            lib.notice = Some("stickers.copiedPack");
            cx.notify();
            return;
        }
        let id = if matches!(action, "order" | "create" | "install") {
            String::new()
        } else {
            active.map(|a| a.id.clone()).unwrap_or_default()
        };
        let ids = order.unwrap_or_else(|| p.selected.iter().flatten().map(|s| source_id(s).to_owned()).collect());
        let body = serde_json::json!({"action":action,"name":name,"ids":ids,"item":lib.removing,
            "version":active.map_or(0,|a|a.version),"token":token});
        let epoch = crate::navigation::next_request_epoch();
        lib.epoch = epoch;
        lib.busy = true;
        lib.notice = None;
        lib.confirm = None;
        if !preview {
            self.message_ui.sticker_catalog = None;
        }
        cx.notify();
        self.run_in_background(
            move |api| {
                if preview {
                    api.preview_pack(&token)
                } else {
                    api.change_pack(&id, body)
                }
            },
            move |this, result, cx| {
                if this.data().map(|d| d.me.id) != Some(owner) {
                    return;
                }
                let Some(p) = this
                    .message_ui
                    .sticker_panel
                    .as_mut()
                    .filter(|p| p.library.epoch == epoch)
                else {
                    return;
                };
                let lib = &mut p.library;
                lib.busy = false;
                match result {
                    Ok(pack) if preview => lib.focus = Some(pack),
                    Ok(_) if action == "install" && p.direct => {
                        if let Some(pack) = &mut lib.focus {
                            pack.installed = true;
                        }
                    }
                    Ok(pack) => {
                        p.draft = None;
                        *lib = Library::new(cx);
                        p.selected = None;
                        if action == "share" {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(pack_url(&pack.share_key)));
                            lib.notice = Some("stickers.copiedPack");
                        }
                        if matches!(action, "create" | "add" | "install") {
                            p.jump = Some(pack.id);
                            p.search.update(cx, |input, cx| input.set_text("", cx));
                            this.request_klipy(true, cx);
                        }
                        this.fetch_stickers(None, cx);
                    }
                    Err(err) => {
                        let code = err.code.as_deref().unwrap_or(&err.message);
                        if action == "install" && matches!(code, "INSTALLED_PACK_LIMIT" | "PACK_FULL") {
                            // The last slot was used after this preview opened.
                            this.pack_request("preview", None, cx);
                            return;
                        }
                        lib.notice = Some(match code {
                            "CREATED_PACK_LIMIT" => "stickers.packCreationBlocked",
                            "OWNED_PACK_OVER_LIMIT" => "stickers.oversizedPack",
                            "PACK_FULL" => "stickers.packFull",
                            _ => "stickers.packFailed",
                        });
                        if action == "create" && matches!(code, "CREATED_PACK_LIMIT" | "OWNED_PACK_OVER_LIMIT") {
                            this.fetch_stickers(None, cx);
                        } else if !preview && !lib.collect && lib.preview.is_none() {
                            lib.focus = None;
                            this.fetch_stickers(None, cx);
                        }
                    }
                }
                cx.notify();
            },
            cx,
        );
    }
    pub(super) fn pack_prompt(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let p = self.message_ui.sticker_panel.as_ref()?;
        let lib = &p.library;
        if lib.collect || (!lib.rename && lib.confirm.is_none() && lib.preview.is_none() && lib.notice.is_none()) {
            return None;
        }
        let mut bar = div()
            .flex_wrap()
            .mx(px(12.))
            .mt(px(8.))
            .p(px(5.))
            .pl(px(10.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.))
            .rounded(px(10.))
            .bg(Theme::surface_inset())
            .text_size(px(12.));
        let command = |action: &'static str, label: &'static str| {
            button(action, label).on_click(cx.listener(move |this, _, _, cx| this.pack_request(action, None, cx)))
        };
        let close = tool("pack-close", "stickers.cancel", "icons/lucide-x.svg")
            .on_click(cx.listener(|this, _, _, cx| this.close_pack_controls(cx)));
        if lib.busy || p.busy {
            return Some(
                bar.child(crate::ui::spinner("pack-progress", 18., Theme::text_secondary()))
                    .into_any_element(),
            );
        }
        if let Some(notice) = lib.notice {
            bar = bar.child(div().flex_1().min_w_0().child(tr(notice)));
            if lib.preview.is_some() {
                bar = bar.child(command("preview", "stickers.retry"))
            }
            return Some(bar.child(close).into_any_element());
        }
        let pack = lib.focus.as_ref()?;
        if let Some(action) = lib.confirm {
            let (question, label) = match action {
                "remove" => (tr("stickers.confirm").to_owned(), "stickers.remove"),
                "uninstall" => (pack.name.clone(), "stickers.uninstall"),
                "private" => (tr("stickers.confirmPack").to_owned(), "stickers.revokePack"),
                _ => (tr("stickers.confirmPack").to_owned(), "stickers.deletePack"),
            };
            return Some(
                bar.child(div().flex_1().min_w_0().child(question))
                    .child(command(action, label).text_color(gpui::rgb(0xf87171)))
                    .child(close)
                    .into_any_element(),
            );
        }
        if lib.rename {
            return Some(
                bar.child(div().flex_1().min_w_0().child(lib.name.clone()))
                    .child(command("rename", "stickers.save"))
                    .child(close)
                    .into_any_element(),
            );
        }
        if lib.preview.is_some() {
            let count = crate::i18n::format("stickers.packCount", &[("count", &pack.count.to_string())]);
            let mut header = div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(10.))
                .p(px(12.))
                .border_b_1()
                .border_color(Theme::border_default())
                .text_size(px(12.))
                .child(
                    tool("pack-back", "stickers.back", "icons/lucide-arrow-left.svg")
                        .size(px(32.))
                        .bg(Theme::surface_inset())
                        .hover(|s| s.bg(Theme::interactive_active()))
                        .on_click(cx.listener(|this, _, _, cx| this.close_pack_controls(cx))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .text_size(px(14.))
                                .line_height(px(20.))
                                .text_color(Theme::text_primary())
                                .font(crate::theme::inter(gpui::FontWeight::SEMIBOLD))
                                .child(pack.name.clone()),
                        )
                        .child(div().line_height(px(16.)).text_color(Theme::text_muted()).child(count)),
                );
            if pack.owned {
                header = header.child(
                    div()
                        .flex_none()
                        .rounded_full()
                        .px(px(10.))
                        .py(px(4.))
                        .bg(Theme::accent_subtle())
                        .text_color(Theme::accent_primary_text())
                        .font(crate::theme::inter(gpui::FontWeight::SEMIBOLD))
                        .child(tr("stickers.yourPack")),
                );
            } else if !pack.installed {
                let quota = p.install_quota(pack, self.sticker_pack_limit());
                header = header.child(
                    div()
                        .id("install-sticker-pack")
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .h(px(32.))
                        .px(px(12.))
                        .rounded(px(8.))
                        .bg(Theme::accent_primary())
                        .text_color(Theme::text_on_accent())
                        .font(crate::theme::inter(gpui::FontWeight::SEMIBOLD))
                        .child(icon("icons/lucide-plus.svg", 16., Theme::text_on_accent()))
                        .child(tr("stickers.install"))
                        .when(quota.full(), |d| d.opacity(0.5))
                        .when(!quota.full(), |d| {
                            d.cursor_pointer()
                                .hover(|s| s.bg(Theme::accent_primary_hover()))
                                .on_click(cx.listener(|this, _, _, cx| this.pack_request("install", None, cx)))
                        }),
                );
                if quota.full() {
                    header = div().flex_none().flex().flex_col().child(header)
                        .child(self.pack_limit_notice(quota, true, None, cx).mx(px(12.)));
                }
            }
            return Some(header.into_any_element());
        }
        None
    }
    pub(super) fn pack_heading(
        &self,
        pack: &UserPack,
        multi: bool,
        editing: bool,
        reorder: bool,
        closed: bool,
        count: Option<String>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let id = pack.id.clone();
        let drag = PackDrag(id.clone(), pack.name.clone());
        let mut row = div()
            .id(SharedString::from(format!("pack-heading-{id}")))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded(px(8.));
        if reorder {
            row = row.child(
                div()
                    .id(SharedString::from(format!("pack-grip-{id}")))
                    .p(px(4.))
                    .cursor_grab()
                    .child(icon("icons/lucide-grip-vertical.svg", 16., Theme::text_muted()))
                    .on_drag(drag, |d, _, _, cx| cx.new(|_| DragLabel(d.1.clone()))),
            );
        }
        let key = format!("u:{id}");
        row = row.child(self.group_title(&key, pack.name.clone(), count, closed, cx));
        if pack.owned && !pack.share_key.is_empty() {
            row = row.child(icon("icons/solar-link-bold-duotone.svg", 14., Theme::text_muted()))
        }
        row = row.child(self.pack_star(&key, cx));
        if !multi {
            if !closed && pack.count == 0 && pack.owned {
                let first = id.clone();
                let second = id.clone();
                row = row
                    .child(button(format!("pack-pick-{id}"), "stickers.selectPack").on_click(
                        cx.listener(move |this, _, window, cx| this.pack_menu_picked(&first, "select", window, cx)),
                    ))
                    .child(button(format!("pack-file-{id}"), "stickers.upload").on_click(
                        cx.listener(move |this, _, window, cx| this.pack_menu_picked(&second, "upload", window, cx)),
                    ));
            }
            if editing {
                row = row.child(
                    button(format!("pack-done-{id}"), "server.done")
                        .bg(Theme::accent_subtle())
                        .text_color(Theme::accent_primary_text())
                        .on_click(cx.listener(|this, _, _, cx| this.close_pack_controls(cx))),
                );
            } else {
                let key = SharedString::from(format!("pack-actions-{id}"));
                let active = self
                    .open_menu
                    .as_ref()
                    .is_some_and(|menu| matches!(&menu.owner,crate::menus::Owner::StickerPack(key) if key == &id));
                row = row.child(
                    div()
                        .id(key.clone())
                        .relative()
                        .cursor_pointer()
                        .rounded(px(8.))
                        .py(px(5.))
                        .px(px(8.))
                        .child(crate::ui::anchor::surface_probe(key))
                        .hover(|s| s.bg(Theme::surface_inset()))
                        .when(active, |s| s.bg(Theme::surface_inset()))
                        .simple_tooltip(format!("pack-tip-{id}"), tr("stickers.manage"))
                        .child(icon("icons/solar-menu-dots-bold.svg", 17., Theme::text_secondary()))
                        .on_click(cx.listener(move |this, _, window, cx| this.open_pack_menu(&id, window, cx))),
                );
            }
        }
        row
    }
}
struct PackDrag(String, String);
struct ItemDrag {
    pack: String,
    item: String,
    name: String,
}
struct DragLabel(String);
impl gpui::Render for DragLabel {
    fn render(&mut self, _: &mut gpui::Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(12.))
            .py(px(8.))
            .rounded(px(8.))
            .shadow_md()
            .bg(Theme::surface_overlay())
            .text_color(Theme::text_primary())
            .child(self.0.clone())
    }
}

fn reorder(mut ids: Vec<String>, source: &str, target: &str) -> Option<Vec<String>> {
    if source == target {
        return None;
    }
    let from = ids.iter().position(|id| id == source)?;
    let to = ids.iter().position(|id| id == target)?;
    let item = ids.remove(from);
    ids.insert(to, item);
    Some(ids)
}
#[test]
fn pack_drag_moves_to_the_drop_slot_only_within_the_original_list() {
    let ids = || vec!["1".to_string(), "2".to_string(), "3".to_string()];
    assert_eq!(reorder(ids(), "1", "3").unwrap(), ["2", "3", "1"]);
    assert_eq!(reorder(ids(), "3", "1").unwrap(), ["3", "1", "2"]);
    assert!(reorder(ids(), "1", "1").is_none());
    assert!(reorder(ids(), "2", "4").is_none());
}
impl HomeView {
    pub(super) fn pack_drop_target(&self, el: Stateful<Div>, id: String, cx: &Context<Self>) -> Stateful<Div> {
        let over = id.clone();
        el.drag_over::<PackDrag>(move |s, d, _, _| if d.0 != over { s.bg(Theme::accent_subtle()) } else { s })
            .on_drop(cx.listener(move |this, drag: &PackDrag, _, cx| {
                let Some(p) = this.message_ui.sticker_panel.as_ref() else {
                    return;
                };
                if p.stars.contains(&format!("u:{}", drag.0)) != p.stars.contains(&format!("u:{id}")) {
                    return;
                }
                let mut ids: Vec<_> = p.packs.iter().map(|pack| pack.id.clone()).collect();
                ids.sort_by_key(|id| !p.stars.contains(&format!("u:{id}")));
                if let Some(ids) = reorder(ids, &drag.0, &id) {
                    this.pack_request("order", Some(ids), cx);
                }
            }))
    }
    pub(super) fn pack_tile(
        &self,
        mut el: Stateful<Div>,
        pack: &UserPack,
        sticker: &Sticker,
        editing: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        if !pack.owned {
            return el;
        }
        if editing {
            let item = sticker.id.clone();
            el = el.child(
                div()
                    .id(SharedString::from(format!("pack-remove-{item}")))
                    .absolute()
                    .top(px(3.))
                    .left(px(3.))
                    .size(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .bg(Theme::surface_raised())
                    .simple_tooltip(format!("pack-remove-tip-{item}"), tr("stickers.remove"))
                    .child(icon("icons/lucide-x.svg", 16., Theme::text_secondary()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        let Some(p) = this.message_ui.sticker_panel.as_mut() else {
                            return;
                        };
                        if p.library.confirm.is_some() || p.library.busy || p.library.rename {
                            return;
                        }
                        p.library.removing = item.clone();
                        this.pack_request("remove", None, cx);
                    })),
            );
        }
        if pack.items.len() < 2 {
            return el;
        }
        let target = sticker.id.clone();
        let id = pack.id.clone();
        let over = (id.clone(), target.clone());
        let drag = ItemDrag {
            pack: id.clone(),
            item: target.clone(),
            name: sticker.name.clone(),
        };
        el.on_drag(drag, |d, _, _, cx| cx.new(|_| DragLabel(d.name.clone())))
            .drag_over::<ItemDrag>(move |s, d, _, _| {
                if d.pack == over.0 && d.item != over.1 {
                    s.bg(Theme::accent_subtle())
                        .border_2()
                        .border_color(Theme::accent_primary())
                } else {
                    s
                }
            })
            .on_drop(cx.listener(move |this, d: &ItemDrag, _, cx| {
                if d.pack != id {
                    return;
                }
                let Some(p) = this.message_ui.sticker_panel.as_mut() else {
                    return;
                };
                if p.library.busy || p.busy || p.selected.is_some() || p.previewing_pack() {
                    return;
                }
                let Some(pack) = p.packs.iter().find(|pack| pack.owned && pack.id == id) else {
                    return;
                };
                let ids = pack.items.iter().map(|s| s.id.clone()).collect();
                if let Some(ids) = reorder(ids, &d.item, &target) {
                    p.library.focus = Some(pack.clone());
                    this.pack_request("reorder", Some(ids), cx);
                }
            }))
    }

    pub(super) fn pack_drag_scroll(&self, el: Stateful<Div>, cx: &Context<Self>) -> Stateful<Div> {
        el.on_drag_move::<PackDrag>(
            cx.listener(|this, e: &gpui::DragMoveEvent<PackDrag>, _, cx| this.scroll_packs(e, cx)),
        )
        .on_drag_move::<ItemDrag>(
            cx.listener(|this, e: &gpui::DragMoveEvent<ItemDrag>, _, cx| this.scroll_packs(e, cx)),
        )
    }
    fn scroll_packs<T>(&self, e: &gpui::DragMoveEvent<T>, cx: &mut Context<Self>) {
        let Some(p) = self.message_ui.sticker_panel.as_ref() else {
            return;
        };
        if !e.bounds.contains(&e.event.position) {
            return;
        }
        let y = e.event.position.y;
        let dy = if y < e.bounds.top() + px(36.) {
            12.
        } else if y > e.bounds.bottom() - px(TAB_CLEARANCE + 24.) {
            -12.
        } else {
            return;
        };
        let mut offset = p.scroll.offset();
        offset.y = (offset.y + px(dy)).clamp(-p.scroll.max_offset().height, px(0.));
        p.scroll.set_offset(offset);
        cx.notify();
    }
}
