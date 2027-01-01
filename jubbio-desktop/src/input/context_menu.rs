use super::*;
use crate::ui::{Menu, MenuEntry, MenuEvent};
impl TextInput {
    pub(super) fn open_context_menu(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        window.focus(&self.focus_handle);
        let selected = !self.selected_range.is_empty() && !self.masked;
        let entries = vec![
            MenuEntry::item("cut", crate::i18n::tr("chat.editorContextMenu.cut"))
                .icon("icons/lucide-scissors.svg")
                .shortcut("Ctrl+X")
                .disabled(!selected),
            MenuEntry::item("copy", crate::i18n::tr("chat.editorContextMenu.copy"))
                .icon("icons/lucide-copy.svg")
                .shortcut("Ctrl+C")
                .disabled(!selected),
            MenuEntry::item("paste", crate::i18n::tr("chat.editorContextMenu.paste"))
                .icon("icons/lucide-clipboard.svg")
                .shortcut("Ctrl+V"),
            MenuEntry::separator(),
            MenuEntry::item("selectAll", crate::i18n::tr("chat.editorContextMenu.selectAll"))
                .icon("icons/lucide-text-select.svg")
                .shortcut("Ctrl+A")
                .disabled(self.content.is_empty()),
        ];
        let menu = Menu::open(event.position, entries, window, cx);
        menu.update(cx, |menu, _| {
            menu.set_rtl(crate::i18n::rtl());
            menu.set_width(210.0);
        });
        cx.subscribe_in(&menu, window, |this, menu, event: &MenuEvent, window, cx| {
            if !this
                .context_menu
                .as_ref()
                .is_some_and(|current| current.entity_id() == menu.entity_id())
            {
                return;
            }
            match event {
                MenuEvent::Picked(action) => {
                    // Execute after the menu releases its focus scope, retaining the original selection.
                    let action = action.clone();
                    cx.defer_in(window, move |this, window, cx| {
                        window.focus(&this.focus_handle);
                        match action.as_ref() {
                            "cut" => this.cut(&Cut, window, cx),
                            "copy" => this.copy(&Copy, window, cx),
                            "paste" => this.paste(&Paste, window, cx),
                            "selectAll" => this.select_all(&SelectAll, window, cx),
                            _ => {}
                        }
                    });
                }
                MenuEvent::Changed(..) => {}
                MenuEvent::Closed => {
                    this.context_menu = None;
                    window.focus(&this.focus_handle);
                    cx.notify();
                }
            }
        })
        .detach();
        self.context_menu = Some(menu);
        cx.notify();
    }
}
