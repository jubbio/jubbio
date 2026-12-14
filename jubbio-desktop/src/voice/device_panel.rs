//! User-panel voice device menu (React `VoiceDeviceMenu.tsx`): the two device submenus and the
//! shortcut to the full voice page. Uses the shared `Menu` like every other dropdown; the quick
//! volume sliders stay in the settings page (the menu has no slider rows).
use crate::home::{Fetch, HomeView};
use crate::i18n::{tr};
use crate::menus::Owner;
use crate::ui::MenuEntry;
use gpui::{Context, SharedString, Window};

impl HomeView {
    /// Opens the device menu above the microphone chevron (React `side="top" align="center"`).
    pub(crate) fn open_voice_device_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_voice_device_menu_at("voice-device-menu", window, cx);
    }

    pub(super) fn open_voice_device_menu_at(&mut self, key: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .open_menu
            .as_ref()
            .is_some_and(|open| matches!(open.owner, Owner::VoiceQuick))
        {
            self.open_menu = None;
            cx.notify();
            return;
        }
        let Some(anchor) = crate::ui::anchor::bounds(key) else { return };
        self.refresh_voice_devices(cx);
        let entries = self.voice_device_menu_entries();
        self.show_menu(Owner::VoiceQuick, entries, Vec::new(), anchor.origin, window, cx);
        if let Some(open) = &self.open_menu {
            open.menu.update(cx, |menu, _| {
                menu.set_toggle_trigger(anchor);
                menu.place_above(anchor, 8.0, window);
            });
        }
    }

    pub(crate) fn voice_device_menu_entries(&self) -> Vec<MenuEntry> {
        let (inputs, outputs) = match self.voice.devices.as_ref() {
            Some(Fetch::Ready(devices)) => (devices.inputs.clone(), devices.outputs.clone()),
            _ => (Vec::new(), Vec::new()),
        };
        let device_menu = |prefix: &str, devices: &[(String, String)], current: &str| {
            let mut items = vec![MenuEntry::item(
                SharedString::from(format!("{prefix}:default")),
                tr("common.default"),
            )
            .selected(current == crate::voice::prefs::DEFAULT)];
            for (id, name) in devices {
                items.push(
                    MenuEntry::item(
                        SharedString::from(format!("{prefix}:{id}")),
                        SharedString::from(name.clone()),
                    )
                    .selected(current == id),
                );
            }
            if devices.is_empty() {
                items.push(MenuEntry::item(format!("{prefix}:none"), tr("voice.noDevices")).disabled(true));
            }
            items
        };
        let current_input = self
            .voice
            .devices
            .as_ref()
            .and_then(|fetch| match fetch {
                Fetch::Ready(devices) => devices.name(true, &self.voice.prefs.input_device).map(str::to_owned),
                _ => None,
            })
            .unwrap_or_else(|| tr("server.microphone").to_owned());
        let current_output = self
            .voice
            .devices
            .as_ref()
            .and_then(|fetch| match fetch {
                Fetch::Ready(devices) => devices.name(false, &self.voice.prefs.output_device).map(str::to_owned),
                _ => None,
            })
            .unwrap_or_else(|| tr("server.speaker").to_owned());

        vec![
            MenuEntry::item("voice_input", tr("server.inputDevice"))
                .description(SharedString::from(current_input))
                .submenu(device_menu("voice_input", &inputs, &self.voice.prefs.input_device))
                .submenu_width(256.0),
            MenuEntry::item("voice_output", tr("server.outputDevice"))
                .description(SharedString::from(current_output))
                .submenu(device_menu("voice_output", &outputs, &self.voice.prefs.output_device))
                .submenu_width(256.0),
            MenuEntry::separator(),
            MenuEntry::item("voice_settings", tr("server.voiceSettings"))
                .icon("icons/solar-settings-bold-duotone.svg"),
        ]
    }

    pub(crate) fn voice_device_menu_picked(&mut self, action: &str, cx: &mut Context<Self>) {
        if action == "voice_settings" {
            self.open_settings(cx);
            self.settings_select_tab(crate::user_settings::Tab::Voice, cx);
        } else if let Some(id) = action.strip_prefix("voice_input:") {
            if id != "none" {
                self.set_voice_device(true, id.to_owned(), cx);
            }
        } else if let Some(id) = action.strip_prefix("voice_output:") {
            if id != "none" {
                self.set_voice_device(false, id.to_owned(), cx);
            }
        }
    }
}
