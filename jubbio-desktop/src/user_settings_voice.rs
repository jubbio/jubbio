//! User settings → Voice (React `user/settings/VoiceSettings.tsx`, `VoiceLevels.tsx`,
//! `MicrophoneSettingsSection`). Devices come from `voice::devices` (the ADM the call uses), the mic
//! test from `voice::mic_test`, and shortcut capture is fed by the window's root key/mouse handlers.
use crate::home::{Fetch, HomeView};
use crate::i18n::{format, tr};
use crate::theme::{alpha, Theme};
use crate::ui::{icon, DialogButton, Select, Slider, Switch};
use crate::user_settings::{card, Tab};
use crate::voice::prefs::{combo_string, input_name, Combo, Prefs, DEFAULT};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, KeyDownEvent, MouseButton, SharedString};

#[derive(Clone, Default)]
pub struct VoiceDraft {
    pub prefs: Prefs,
    pub original: Prefs,
}

impl VoiceDraft {
    pub(crate) fn new(prefs: Prefs) -> Self {
        Self { original: prefs.clone(), prefs }
    }
    pub fn is_dirty(&self) -> bool {
        self.prefs != self.original
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutKind {
    Ptt,
    Mute,
    Deafen,
}

#[derive(Default)]
pub struct ShortcutState {
    pub capture: Option<ShortcutKind>,
    /// A modifier pressed on its own while waiting; releasing it binds it (push-to-talk only).
    /// `Some(None)` after a second key: that press is part of a combo.
    lone: Option<Option<&'static str>>,
    pub conflict: Option<ShortcutKind>,
    /// Keeps the 1.5 s conflict-flash timer alive.
    #[allow(dead_code)]
    flash: Option<gpui::Task<()>>,
}

pub(crate) fn trs(key: &'static str) -> SharedString {
    SharedString::from(tr(key))
}

/// The code of the one modifier now held; Windows can tell the left key from the right one.
fn lone_modifier(modifiers: gpui::Modifiers) -> Option<&'static str> {
    let (left, right, _vk) = if modifiers.control {
        ("ControlLeft", "ControlRight", 0xA3)
    } else if modifiers.shift {
        ("ShiftLeft", "ShiftRight", 0xA1)
    } else if modifiers.alt {
        ("AltLeft", "AltRight", 0xA5)
    } else {
        return None;
    };
    #[cfg(windows)]
    if unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(_vk) } < 0 {
        return Some(right);
    }
    let _ = right;
    Some(left)
}

/// The physical key that types `c` on the active layout.
#[cfg(windows)]
fn layout_code(c: char) -> Option<&'static str> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, VkKeyScanW, MAPVK_VK_TO_VSC};
    let found = unsafe { VkKeyScanW(u16::try_from(u32::from(c)).ok()?) };
    if found == -1 {
        return None;
    }
    let scan = unsafe { MapVirtualKeyW(u32::from(found as u16 & 0xFF), MAPVK_VK_TO_VSC) };
    crate::os::global_hook::typing_code(scan)
}

/// KeyboardEvent.code for a GPUI key name (letters, digits and the named keys React stores).
pub(crate) fn dom_code(key: &str) -> Option<String> {
    let mut chars = key.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        #[cfg(windows)]
        if let Some(code) = layout_code(c) {
            return Some(code.to_owned());
        }
        // Turkish-Q layouts report the produced letter, not the physical code the hook sees.
        let physical = match c {
            'i' | 'ı' | 'î' => Some('I'),
            'ş' => Some('S'),
            'ğ' => Some('G'),
            'ü' | 'û' => Some('U'),
            'ö' => Some('O'),
            'ç' => Some('C'),
            'â' => Some('A'),
            _ => None,
        };
        if let Some(letter) = physical {
            return Some(format!("Key{letter}"));
        }
        if c.is_ascii_alphabetic() {
            return Some(format!("Key{}", c.to_ascii_uppercase()));
        }
        if c.is_ascii_digit() {
            return Some(format!("Digit{c}"));
        }
    }
    let code = match key {
        "space" => "Space",
        "backspace" => "Backspace",
        "enter" => "Enter",
        "tab" => "Tab",
        "escape" => "Escape",
        "delete" => "Delete",
        "insert" => "Insert",
        "home" => "Home",
        "end" => "End",
        "pageup" => "PageUp",
        "pagedown" => "PageDown",
        "up" => "ArrowUp",
        "down" => "ArrowDown",
        "left" => "ArrowLeft",
        "right" => "ArrowRight",
        "menu" => "ContextMenu",
        "f1" => "F1",
        "f2" => "F2",
        "f3" => "F3",
        "f4" => "F4",
        "f5" => "F5",
        "f6" => "F6",
        "f7" => "F7",
        "f8" => "F8",
        "f9" => "F9",
        "f10" => "F10",
        "f11" => "F11",
        "f12" => "F12",
        "-" => "Minus",
        "=" => "Equal",
        "[" => "BracketLeft",
        "]" => "BracketRight",
        "\\" => "Backslash",
        ";" => "Semicolon",
        "'" => "Quote",
        "," => "Comma",
        "." => "Period",
        "/" => "Slash",
        "`" => "Backquote",
        _ => return None,
    };
    Some(code.to_owned())
}

fn mic_gain(prefs: &Prefs) -> f32 {
    // `Test` divides by 100 once; input × output gives 1.0 at the 100 % defaults.
    prefs.input_volume * prefs.output_volume / 100.0
}

fn mouse_code(button: MouseButton) -> Option<&'static str> {
    match button {
        MouseButton::Left => Some("Mouse0"),
        MouseButton::Middle => Some("Mouse1"),
        MouseButton::Right => Some("Mouse2"),
        MouseButton::Navigate(gpui::NavigationDirection::Back) => Some("Mouse3"),
        MouseButton::Navigate(gpui::NavigationDirection::Forward) => Some("Mouse4"),
    }
}

/// Icon disc used by every row (React `size-9 rounded-xl bg-surface-overlay/70`).
pub(crate) fn disc(icon_path: &'static str) -> AnyElement {
    div()
        .size(px(36.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(10.0))
        .bg(alpha(Theme::surface_overlay(), 0.7))
        .child(icon(icon_path, 16.0, Theme::text_secondary()))
        .into_any_element()
}

fn label_value(caption: SharedString, value: SharedString) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .child(div().text_size(px(12.0)).text_color(Theme::text_tertiary()).child(caption))
        .child(
            div()
                .text_size(px(12.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_secondary())
                .child(value),
        )
        .into_any_element()
}

fn warning(text: SharedString) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .px(px(12.0))
        .py(px(10.0))
        .rounded(px(8.0))
        .bg(alpha(Theme::status_warning(), 0.1))
        .child(icon("icons/solar-danger-triangle-bold.svg", 14.0, Theme::status_warning()))
        .child(div().text_size(px(11.0)).text_color(Theme::status_warning()).child(text))
        .into_any_element()
}

pub(crate) fn key_cap(text: String, highlight: bool) -> AnyElement {
    div()
        .h(px(28.0))
        .min_w(px(28.0))
        .px(px(8.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.0))
        .border_1()
        .border_color(if highlight { Theme::accent_border() } else { Theme::border_strong() })
        .bg(if highlight { Theme::accent_subtle() } else { Theme::surface_overlay() })
        .text_size(px(12.0))
        .font(crate::theme::inter(FontWeight::SEMIBOLD))
        .text_color(if highlight { Theme::accent_primary_text() } else { Theme::text_secondary() })
        .child(SharedString::from(text))
        .into_any_element()
}

impl HomeView {
    // -----------------------------------------------------------------------
    // Page load / save
    // -----------------------------------------------------------------------

    pub(crate) fn settings_fetch_voice_devices(&mut self, epoch: u64, cx: &mut Context<Self>) {
        if let Some(state) = self.settings.as_mut() {
            state.voice_devices = Some(Fetch::Loading);
        }
        let work = cx.background_spawn(async move { crate::voice::devices::enumerate() });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.settings.as_mut() {
                    if state.fetch_epoch != epoch {
                        return;
                    }
                    state.voice_devices = Some(match result {
                        Ok(devices) => Fetch::Ready(devices),
                        Err(()) => Fetch::Failed(String::new()),
                    });
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn settings_save_voice(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.settings.as_ref() else { return };
        if !state.voice.is_dirty() {
            return;
        }
        let draft = state.voice.clone();
        let patch = draft.prefs.patch(&draft.original);
        if let Some(state) = self.settings.as_mut() {
            state.saving = true;
        }
        cx.notify();
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            if let Some(state) = self.settings.as_mut() {
                state.saving = false;
            }
            cx.notify();
            return;
        };
        cx.spawn(async move |this, cx| {
            let work = cx.background_spawn(async move {
                let api = crate::app_api::AppApi::for_session(session, 0)?;
                crate::rest::settings::update_voice_settings(&api, patch)
            });
            let ok = work.await.is_ok();
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.settings.as_mut() {
                    state.saving = false;
                    if ok {
                        state.voice.original = draft.prefs.clone();
                        state.dirty = state.voice.is_dirty();
                    }
                }
                if ok {
                    this.voice.prefs = draft.prefs.clone();
                    if let Some(data) = this.data_mut() {
                        draft.prefs.write_settings(&mut data.me.settings);
                    }
                    crate::voice::prefs::save_devices(
                        &draft.prefs.input_device,
                        &draft.prefs.output_device,
                    );
                    this.voice.ptt_active = false;
                    this.apply_voice_prefs(cx);
                } else {
                    this.toast(
                        crate::auth::ToastKind::Error,
                        &crate::i18n::tr("voice.saveFailed"),
                        "",
                        cx,
                    );
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn settings_revert_voice(&mut self) {
        if let Some(state) = self.settings.as_mut() {
            state.voice.prefs = state.voice.original.clone();
            state.voice_mic = None;
            state.voice_mic_task = None;
            state.voice_shortcut.capture = None;
            state.voice_shortcut.conflict = None;
        }
    }

    pub(crate) fn settings_stop_voice_mic_test(&mut self) {
        if let Some(state) = self.settings.as_mut() {
            state.voice_mic = None;
            state.voice_mic_task = None;
        }
    }

    // -----------------------------------------------------------------------
    // Interaction
    // -----------------------------------------------------------------------

    fn voice_toggle_mic_test(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.settings.as_ref() else { return };
        if state.voice_mic.is_some() {
            self.settings_stop_voice_mic_test();
            cx.notify();
            return;
        }
        let (input_name, output_name) = {
            let devices = match state.voice_devices.as_ref() {
                Some(Fetch::Ready(devices)) => Some(devices),
                _ => None,
            };
            (
                devices
                    .and_then(|d| d.name(true, &state.voice.prefs.input_device))
                    .map(str::to_owned),
                devices
                    .and_then(|d| d.name(false, &state.voice.prefs.output_device))
                    .map(str::to_owned),
            )
        };
        let gain = mic_gain(&state.voice.prefs);
        match crate::voice::mic_test::Test::start(input_name.as_deref(), output_name.as_deref(), gain) {
            Ok(test) => {
                if let Some(state) = self.settings.as_mut() {
                    state.voice_mic = Some(test);
                    state.voice_mic_task = Some(cx.spawn(async move |this, cx| loop {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(50))
                            .await;
                        let keep = this
                            .update(cx, |this, cx| {
                                let running = this
                                    .settings
                                    .as_ref()
                                    .is_some_and(|state| state.voice_mic.is_some());
                                if running {
                                    cx.notify();
                                }
                                running
                            })
                            .unwrap_or(false);
                        if !keep {
                            break;
                        }
                    }));
                }
            }
            Err(_) => self.toast(
                crate::auth::ToastKind::Error,
                &crate::i18n::tr("voice.micTestFailed"),
                "",
                cx,
            ),
        }
        cx.notify();
    }

    fn voice_select_device(&mut self, input: bool, id: String, cx: &mut Context<Self>) {
        let mut changed = false;
        let mut devices_differ = false;
        if let Some(state) = self.settings.as_mut() {
            if input {
                changed = state.voice.prefs.input_device != id;
                state.voice.prefs.input_device = id;
            } else {
                changed = state.voice.prefs.output_device != id;
                state.voice.prefs.output_device = id;
            }
            devices_differ = changed;
        }
        // The test holds its own streams; restarting on a device change mirrors the React page.
        if devices_differ {
            self.settings_stop_voice_mic_test();
        }
        if changed {
            self.settings_recompute_dirty();
            cx.notify();
        }
    }

    fn voice_reset_to_defaults(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.settings.as_mut() {
            state.voice.prefs = Prefs::default();
            state.voice_mic = None;
            state.voice_mic_task = None;
        }
        self.settings_recompute_dirty();
        cx.notify();
    }

    // -----------------------------------------------------------------------
    // Shortcut capture
    // -----------------------------------------------------------------------

    fn voice_begin_capture(&mut self, kind: ShortcutKind, window: &mut gpui::Window, cx: &mut Context<Self>) {
        // key presses reach `voice_capture_key` only while the window root holds the focus
        window.focus(&self.focus_handle);
        if let Some(state) = self.settings.as_mut() {
            state.voice_shortcut.capture = Some(kind);
            state.voice_shortcut.lone = None;
        }
        cx.notify();
    }

    pub(crate) fn voice_cancel_capture(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(state) = self.settings.as_mut() else { return false };
        if state.voice_shortcut.capture.take().is_some() {
            cx.notify();
            return true;
        }
        false
    }

    /// While a binding is awaited: takes the mouse buttons above the settings panel, which blocks every
    /// click from reaching the window root behind it.
    pub(crate) fn voice_capture_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        capture_active(self.settings.as_ref()).then(|| {
            div()
                .id("voice-capture-layer")
                .absolute()
                .inset_0()
                .occlude()
                .on_any_mouse_down(cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.voice_capture_mouse(event.button, event.modifiers, cx);
                }))
                .into_any_element()
        })
    }

    /// Ctrl, Shift or Alt alone as the push-to-talk key (some mouse buttons send just that). The web
    /// editor has no such binding.
    pub(crate) fn voice_capture_modifiers(&mut self, modifiers: gpui::Modifiers, cx: &mut Context<Self>) {
        let Some(state) = self.settings.as_mut() else { return };
        if state.voice_shortcut.capture != Some(ShortcutKind::Ptt) {
            return;
        }
        let held = [modifiers.control, modifiers.shift, modifiers.alt, modifiers.platform];
        match held.iter().filter(|down| **down).count() {
            0 => {
                if let Some(Some(key)) = state.voice_shortcut.lone.take() {
                    let combo = Combo { mouse: false, key: key.to_owned(), ctrl: false, meta: false, shift: false, alt: false };
                    self.voice_assign_combo(ShortcutKind::Ptt, combo, cx);
                }
            }
            1 => {
                state.voice_shortcut.lone.get_or_insert_with(|| lone_modifier(modifiers));
            }
            _ => state.voice_shortcut.lone = Some(None),
        }
    }

    /// Feeds a window key press into the shortcut editor. Returns true when it consumed the event.
    pub(crate) fn voice_capture_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(kind) = self
            .settings
            .as_ref()
            .and_then(|state| state.voice_shortcut.capture)
        else {
            return false;
        };
        if event.keystroke.key == "escape" {
            self.voice_cancel_capture(cx);
            return true;
        }
        if event.is_held {
            return true;
        }
        if matches!(event.keystroke.key.as_str(), "shift" | "control" | "alt" | "platform" | "function") {
            return true; // wait for a non-modifier key, like the React pending state
        }
        let Some(key) = dom_code(&event.keystroke.key) else { return true };
        let modifiers = event.keystroke.modifiers;
        self.voice_forget_lone_modifier();
        self.voice_assign_combo(
            kind,
            Combo {
                mouse: false,
                key,
                ctrl: modifiers.control || modifiers.platform,
                meta: false,
                shift: modifiers.shift,
                alt: modifiers.alt,
            },
            cx,
        );
        true
    }

    pub(crate) fn voice_capture_mouse(&mut self, button: MouseButton, modifiers: gpui::Modifiers, cx: &mut Context<Self>) -> bool {
        let Some(kind) = self
            .settings
            .as_ref()
            .and_then(|state| state.voice_shortcut.capture)
        else {
            return false;
        };
        let Some(key) = mouse_code(button) else { return true };
        self.voice_forget_lone_modifier();
        self.voice_assign_combo(
            kind,
            Combo {
                mouse: true,
                key: key.to_owned(),
                ctrl: modifiers.control || modifiers.platform,
                meta: false,
                shift: modifiers.shift,
                alt: modifiers.alt,
            },
            cx,
        );
        true
    }

    fn voice_forget_lone_modifier(&mut self) {
        if let Some(state) = self.settings.as_mut() {
            state.voice_shortcut.lone = None;
        }
    }

    fn voice_assign_combo(&mut self, kind: ShortcutKind, combo: Combo, cx: &mut Context<Self>) {
        // React blocks the primary buttons: they would make the app unusable.
        if combo.key == "Mouse0" || combo.key == "Mouse2" {
            self.toast(
                crate::auth::ToastKind::Warning,
                &crate::i18n::tr(if combo.key == "Mouse0" {
                    "voice.leftClickBlocked"
                } else {
                    "voice.rightClickBlocked"
                }),
                "",
                cx,
            );
            // Keep waiting: cancelling here would let the same click close the settings panel.
            return;
        }
        let value = combo_string(&combo);
        let mut cleared = Vec::new();
        if let Some(state) = self.settings.as_mut() {
            for (other, field) in [
                (ShortcutKind::Ptt, &mut state.voice.prefs.ptt_key),
                (ShortcutKind::Mute, &mut state.voice.prefs.mute_key),
                (ShortcutKind::Deafen, &mut state.voice.prefs.deafen_key),
            ] {
                if other != kind && field.as_deref() == Some(value.as_str()) {
                    *field = None;
                    cleared.push(other);
                }
            }
            match kind {
                ShortcutKind::Ptt => state.voice.prefs.ptt_key = Some(value),
                ShortcutKind::Mute => state.voice.prefs.mute_key = Some(value),
                ShortcutKind::Deafen => state.voice.prefs.deafen_key = Some(value),
            }
            state.voice_shortcut.capture = None;
            if let Some(first) = cleared.first().copied() {
                state.voice_shortcut.conflict = Some(first);
                state.voice_shortcut.flash = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(1500))
                        .await;
                    let _ = this.update(cx, |this, cx| {
                        if let Some(state) = this.settings.as_mut() {
                            state.voice_shortcut.conflict = None;
                        }
                        cx.notify();
                    });
                }));
            }
        }
        if !cleared.is_empty() {
            let labels: Vec<&str> = cleared
                .iter()
                .map(|kind| match kind {
                    ShortcutKind::Ptt => tr("voice.pttLabel"),
                    ShortcutKind::Mute => tr("voice.muteLabel"),
                    ShortcutKind::Deafen => tr("voice.deafenLabel"),
                })
                .collect();
            let title = format("voice.shortcutConflict", &[("labels", &labels.join(", "))]);
            self.toast(crate::auth::ToastKind::Warning, &title, &tr("voice.shortcutConflictDesc"), cx);
        }
        self.settings_recompute_dirty();
        cx.notify();
    }

    fn voice_clear_shortcut(&mut self, kind: ShortcutKind, cx: &mut Context<Self>) {
        if let Some(state) = self.settings.as_mut() {
            match kind {
                ShortcutKind::Ptt => state.voice.prefs.ptt_key = None,
                ShortcutKind::Mute => state.voice.prefs.mute_key = None,
                ShortcutKind::Deafen => state.voice.prefs.deafen_key = None,
            }
        }
        self.settings_recompute_dirty();
        cx.notify();
    }

    fn voice_shortcut_row(
        &mut self,
        kind: ShortcutKind,
        icon_path: &'static str,
        label_key: &'static str,
        desc_key: &'static str,
        disabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(state) = self.settings.as_ref() else {
            return div().into_any_element();
        };
        let value = match kind {
            ShortcutKind::Ptt => state.voice.prefs.ptt_key.clone(),
            ShortcutKind::Mute => state.voice.prefs.mute_key.clone(),
            ShortcutKind::Deafen => state.voice.prefs.deafen_key.clone(),
        };
        let editing = state.voice_shortcut.capture == Some(kind);
        let flashing = state.voice_shortcut.conflict == Some(kind);
        let parsed = crate::voice::prefs::parse_combo(value.as_deref());
        let mut right = div().flex().items_center().gap(px(8.0));
        if editing {
            right = right.child(
                div()
                    .h(px(28.0))
                    .px(px(12.0))
                    .rounded(px(6.0))
                    .border_2()
                    .border_color(Theme::accent_border())
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(alpha(Theme::accent_primary_text(), 0.6))
                            .child("..."),
                    ),
            );
        } else if let Some(combo) = parsed {
            let begin = cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, window: &mut gpui::Window, cx: &mut Context<Self>| {
                if !disabled {
                    this.voice_begin_capture(kind, window, cx);
                }
            });
            let mut caps = div()
                .id(SharedString::from(format!("voice-caps-{kind:?}")))
                .flex()
                .items_center()
                .gap(px(4.0))
                .cursor_pointer()
                .on_click(begin);
            if combo.ctrl {
                caps = caps.child(key_cap("Ctrl".into(), false));
            }
            if combo.shift {
                caps = caps.child(key_cap("Shift".into(), false));
            }
            if combo.alt {
                caps = caps.child(key_cap("Alt".into(), false));
            }
            caps = caps.child(key_cap(input_name(&combo.key), true));
            right = right.child(caps);
            if !disabled {
                right = right.child(
                    div()
                        .id(SharedString::from(format!("voice-clear-{kind:?}")))
                        .size(px(28.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(alpha(Theme::danger(), 0.1)))
                        .child(icon("icons/window-close.svg", 12.0, Theme::text_muted()))
                        .on_click(cx.listener(move |this, _, _, cx| this.voice_clear_shortcut(kind, cx))),
                );
            }
        } else {
            right = right.child(
                div()
                    .id(SharedString::from(format!("voice-assign-{kind:?}")))
                    .h(px(32.0))
                    .px(px(12.0))
                    .flex()
                    .items_center()
                    .rounded(px(8.0))
                    .border_1()
                    .border_dashed()
                    .border_color(Theme::border_strong())
                    .text_size(px(11.0))
                    .text_color(Theme::text_muted())
                    .cursor_pointer()
                    .child(trs("voice.assignKey"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if !disabled {
                            this.voice_begin_capture(kind, window, cx);
                        }
                    })),
            );
        }
        let note = if flashing {
            Some(trs("voice.conflictRemoved"))
        } else if editing {
            Some(trs("voice.pressKeyOrMouse"))
        } else {
            None
        };
        let has_note = note.is_some();
        div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(14.0))
            .map(|d| if disabled { d.opacity(0.4) } else { d })
            .when(editing, |d| d.bg(Theme::accent_subtle()))
            .when(flashing, |d| d.bg(alpha(Theme::danger(), 0.1)))
            .child(disc(icon_path))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .child(trs(label_key)),
                    )
                    .when_some(note, |d, note| {
                        d.child(
                            div()
                                .text_size(px(11.0))
                                .text_color(if flashing {
                                    Theme::danger()
                                } else {
                                    Theme::accent_primary_text()
                                })
                                .child(note),
                        )
                    })
                    .when(!has_note, |d| {
                        d.child(
                            div()
                                .text_size(px(11.0))
                                .text_color(Theme::text_muted())
                                .child(trs(desc_key)),
                        )
                    }),
            )
            .child(right)
            .into_any_element()
    }

    // -----------------------------------------------------------------------
    // Render
    // -----------------------------------------------------------------------

    pub(crate) fn settings_voice_page(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(state) = self.settings.as_ref() else {
            return div().into_any_element();
        };
        let prefs = state.voice.prefs.clone();
        let (inputs, outputs, devices_failed, devices_loading) = match state.voice_devices.as_ref() {
            Some(Fetch::Ready(devices)) => (devices.inputs.clone(), devices.outputs.clone(), false, false),
            Some(Fetch::Failed(_)) => (Vec::new(), Vec::new(), true, false),
            None | Some(Fetch::Loading) => (Vec::new(), Vec::new(), false, true),
        };
        let mic_level = state
            .voice_mic
            .as_ref()
            .map(|test| (test.level_db(), test.sample_rate(), test.clipping()));

        // --- Devices ------------------------------------------------------
        let input_card = {
            let block = crate::user_settings::page::cull(window, cx, "voice-input_card");
            let body = block.visible.then(|| {
            let input_card = {
                let mut body = div().p(px(16.0)).flex().flex_col().gap(px(16.0));
                if devices_failed {
                    body = body.child(warning(trs("voice.devicePermissionRequired")));
                } else if devices_loading {
                    body = body.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_size(px(12.0))
                            .text_color(Theme::text_tertiary())
                            .child(crate::ui::spinner("voice-devices-loading", 14.0, Theme::text_muted()))
                            .child(trs("voice.noInputDevice")),
                    );
                } else if inputs.is_empty() {
                    body = body.child(
                        div()
                            .px(px(12.0))
                            .py(px(10.0))
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(Theme::border_default())
                            .bg(alpha(Theme::surface_overlay(), 0.5))
                            .text_size(px(12.0))
                            .text_color(Theme::text_tertiary())
                            .child(trs("voice.noInputDevice")),
                    );
                } else {
                    let mut select = Select::new(
                        "voice-settings-input",
                        Some(SharedString::from(prefs.input_device.clone())),
                    )
                    .full_width()
                    .option(DEFAULT, trs("common.default"));
                    for (id, name) in &inputs {
                        select = select.option(SharedString::from(id.clone()), SharedString::from(name.clone()));
                    }
                    body = body.child(select.on_change(cx.listener(|this, value: &SharedString, _, cx| {
                        this.voice_select_device(true, value.to_string(), cx);
                    })));
                }
                body = body
                    .child(label_value(
                        trs("voice.inputLevel"),
                        SharedString::from(format!("{:.0}%", prefs.input_volume)),
                    ))
                    .child(
                        Slider::new("voice-input-volume", prefs.input_volume)
                            .range(0.0, 200.0)
                            .step(1.0)
                            .on_change(cx.listener(|this, value: &f32, _, cx| {
                                if let Some(state) = this.settings.as_mut() {
                                    state.voice.prefs.input_volume = value.clamp(0.0, 200.0);
                                }
                                if let Some(state) = this.settings.as_ref() {
                                    if let Some(test) = state.voice_mic.as_ref() {
                                        test.set_gain(mic_gain(&state.voice.prefs));
                                    }
                                }
                                this.settings_recompute_dirty();
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_size(px(10.0))
                            .text_color(Theme::text_muted())
                            .child("0%")
                            .child("200%"),
                    );
                if prefs.input_volume > 100.0 {
                    body = body.child(warning(trs("voice.volumeWarning")));
                }
                card(vec![
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .px(px(16.0))
                        .py(px(12.0))
                        .child(disc("icons/solar-microphone-bold-duotone.svg"))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(Theme::text_secondary())
                                        .child(trs("voice.inputDevice")),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(Theme::text_tertiary())
                                        .child(trs("voice.microphone")),
                                ),
                        )
                        .into_any_element(),
                    body.into_any_element(),
                ])
                .into_any_element()
            };
                gpui::IntoElement::into_any_element(input_card)
            });
            block.wrap(body)
        };

        let output_card = {
            let block = crate::user_settings::page::cull(window, cx, "voice-output_card");
            let body = block.visible.then(|| {
            let output_card = {
                let mut body = div().p(px(16.0)).flex().flex_col().gap(px(16.0));
                if outputs.is_empty() {
                    body = body.child(
                        div()
                            .px(px(12.0))
                            .py(px(10.0))
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(Theme::border_default())
                            .bg(alpha(Theme::surface_overlay(), 0.5))
                            .text_size(px(12.0))
                            .text_color(Theme::text_tertiary())
                            .child(trs(if devices_failed {
                                "voice.devicePermissionRequired"
                            } else {
                                "voice.noOutputDevice"
                            })),
                    );
                } else {
                    let mut select = Select::new(
                        "voice-settings-output",
                        Some(SharedString::from(prefs.output_device.clone())),
                    )
                    .full_width()
                    .option(DEFAULT, trs("common.default"));
                    for (id, name) in &outputs {
                        select = select.option(SharedString::from(id.clone()), SharedString::from(name.clone()));
                    }
                    body = body.child(select.on_change(cx.listener(|this, value: &SharedString, _, cx| {
                        this.voice_select_device(false, value.to_string(), cx);
                    })));
                }
                body = body
                    .child(label_value(
                        trs("voice.outputLevel"),
                        SharedString::from(format!("{:.0}%", prefs.output_volume)),
                    ))
                    .child(
                        Slider::new("voice-output-volume", prefs.output_volume)
                            .range(0.0, 200.0)
                            .step(1.0)
                            .on_change(cx.listener(|this, value: &f32, _, cx| {
                                if let Some(state) = this.settings.as_mut() {
                                    state.voice.prefs.output_volume = value.clamp(0.0, 200.0);
                                }
                                if let Some(state) = this.settings.as_ref() {
                                    if let Some(test) = state.voice_mic.as_ref() {
                                        test.set_gain(mic_gain(&state.voice.prefs));
                                    }
                                }
                                this.settings_recompute_dirty();
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_size(px(10.0))
                            .text_color(Theme::text_muted())
                            .child("0%")
                            .child("200%"),
                    );
                if prefs.output_volume > 100.0 {
                    body = body.child(warning(trs("voice.volumeWarning")));
                }
                card(vec![
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .px(px(16.0))
                        .py(px(12.0))
                        .child(disc("icons/solar-volume-loud-bold-duotone.svg"))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(Theme::text_secondary())
                                        .child(trs("voice.outputDeviceLabel")),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(Theme::text_tertiary())
                                        .child(trs("voice.speakerHeadphone")),
                                ),
                        )
                        .into_any_element(),
                    body.into_any_element(),
                ])
                .into_any_element()
            };

            // --- Mic test -----------------------------------------------------
                gpui::IntoElement::into_any_element(output_card)
            });
            block.wrap(body)
        };
        let testing = mic_level.is_some();
        let mic_card = {
            let block = crate::user_settings::page::cull(window, cx, "voice-mic_card");
            let body = block.visible.then(|| {
            let mic_card = div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .px(px(16.0))
                .py(px(14.0))
                .child(disc("icons/solar-microphone-bold-duotone.svg"))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_secondary())
                                .child(trs("voice.micTest")),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(Theme::text_muted())
                                .child(trs(if testing { "voice.micTestActive" } else { "voice.micTestDesc" })),
                        ),
                )
                .child(
                    DialogButton::new(
                        "voice-mic-test",
                        trs(if testing { "voice.micTestStop" } else { "voice.micTestStart" }),
                    )
                    .compact(32.0, 12.0)
                    .on_click(cx.listener(|this, _, _, cx| this.voice_toggle_mic_test(cx))),
                );
            let mic_card = if let Some((db, rate, clipping)) = mic_level {
                let width = ((db + 60.0) / 60.0 * 100.0).clamp(0.0, 100.0);
                let color = if db > -6.0 { Theme::danger() } else { Theme::accent_primary() };
                card(vec![
                    mic_card.into_any_element(),
                    div()
                        .px(px(16.0))
                        .pb(px(14.0))
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .h(px(8.0))
                                .w_full()
                                .rounded_full()
                                .bg(alpha(Theme::surface_overlay(), 0.5))
                                .overflow_hidden()
                                .child(div().h_full().w(gpui::relative(width / 100.0)).rounded_full().bg(color)),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .text_size(px(10.0))
                                .text_color(Theme::text_muted())
                                .child(trs("voice.quiet"))
                                .child(trs("voice.loud")),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL)))
                                .text_color(Theme::text_muted())
                                .child(SharedString::from(format!("{:.1} dBFS · {} kHz", db, rate / 1000))),
                        )
                        .when(clipping, |d| d.child(warning(trs("voice.signalClipping"))))
                        .into_any_element(),
                ])
                .into_any_element()
            } else {
                card(vec![mic_card.into_any_element()]).into_any_element()
            };

            // --- Input mode ---------------------------------------------------
                gpui::IntoElement::into_any_element(mic_card)
            });
            block.wrap(body)
        };
        let mode_card = {
            let block = crate::user_settings::page::cull(window, cx, "voice-mode_card");
            let body = block.visible.then(|| {
            let mode_row = |push_to_talk: bool, cx: &mut Context<Self>| {
                let selected = prefs.push_to_talk == push_to_talk;
                let (icon_path, label, desc) = if push_to_talk {
                    ("icons/solar-radio-bold-duotone.svg", "voice.pushToTalk", "voice.pushToTalkDesc")
                } else {
                    ("icons/solar-soundwave-bold-duotone.svg", "voice.voiceActivity", "voice.voiceActivityDesc")
                };
                div()
                    .id(if push_to_talk { "voice-mode-ptt" } else { "voice-mode-vad" })
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(16.0))
                    .py(px(12.0))
                    .cursor_pointer()
                    .map(|d| {
                        if selected {
                            d.bg(Theme::accent_subtle())
                        } else {
                            d.hover(|s| s.bg(Theme::interactive_hover()))
                        }
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(state) = this.settings.as_mut() {
                            state.voice.prefs.push_to_talk = push_to_talk;
                            state.voice_mic = None;
                            state.voice_mic_task = None;
                        }
                        this.settings_recompute_dirty();
                        cx.notify();
                    }))
                    .child(if selected {
                        div()
                            .size(px(32.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(8.0))
                            .bg(Theme::accent_subtle())
                            .child(icon(icon_path, 16.0, Theme::accent_primary_text()))
                            .into_any_element()
                    } else {
                        disc(icon_path)
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(if selected { Theme::accent_primary_text() } else { Theme::text_secondary() })
                                    .child(trs(label)),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(Theme::text_tertiary())
                                    .child(trs(desc)),
                            ),
                    )
                    .child(
                        div()
                            .size(px(20.0))
                            .flex_none()
                            .rounded_full()
                            .border_2()
                            .flex()
                            .items_center()
                            .justify_center()
                            .map(|d| {
                                if selected {
                                    d.border_color(Theme::accent_primary()).bg(Theme::accent_primary())
                                } else {
                                    d.border_color(Theme::border_strong())
                                }
                            })
                            .when(selected, |d| {
                                d.child(div().size(px(8.0)).rounded_full().bg(Theme::surface_raised()))
                            })
                            .into_any_element(),
                    )
            };
            let mut mode_card = div()
                .flex()
                .flex_col()
                .child(mode_row(false, cx));
            mode_card = mode_card.child(div().h(px(1.0)).bg(Theme::border_default())).child(mode_row(true, cx));
            let mode_card = card(vec![mode_card.into_any_element()]);
                gpui::IntoElement::into_any_element(mode_card)
            });
            block.wrap(body)
        };
        let ptt_warning = prefs.push_to_talk && prefs.ptt_key.is_none();

        // --- Sensitivity (voice activity only) ----------------------------
        let sensitivity = (!prefs.push_to_talk).then(|| {
            let block = crate::user_settings::page::cull(window, cx, "voice-sensitivity");
            let body = block.visible.then(|| gpui::IntoElement::into_any_element({
                let mut body = div()
                    .p(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(label_value(
                        trs("voice.sensitivityLevel"),
                        SharedString::from(format!("{:.0} dB", prefs.input_sensitivity)),
                    ))
                    .child(
                        Slider::new("voice-sensitivity", prefs.input_sensitivity)
                            .range(-100.0, 0.0)
                            .step(1.0)
                            .on_change(cx.listener(|this, value: &f32, _, cx| {
                                if let Some(state) = this.settings.as_mut() {
                                    state.voice.prefs.input_sensitivity = value.clamp(-100.0, 0.0);
                                }
                                this.settings_recompute_dirty();
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_size(px(10.0))
                            .text_color(Theme::text_muted())
                            .child(trs("voice.sensitive"))
                            .child(trs("voice.insensitive")),
                    );
                let mut presets = div().flex().gap(px(6.0)).flex_wrap();
                for preset in [-60.0f32, -45.0, -30.0, -20.0] {
                    let selected = (prefs.input_sensitivity - preset).abs() < 0.5;
                    presets = presets.child(
                        div()
                            .id(SharedString::from(format!("voice-sensitivity-{preset}")))
                            .h(px(24.0))
                            .px(px(8.0))
                            .flex()
                            .items_center()
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(if selected { Theme::accent_border() } else { Theme::border_default() })
                            .bg(if selected { Theme::accent_subtle() } else { alpha(Theme::surface_overlay(), 0.7) })
                            .text_size(px(10.0))
                            .text_color(if selected { Theme::accent_primary_text() } else { Theme::text_tertiary() })
                            .cursor_pointer()
                            .child(SharedString::from(format!("{preset:.0} dB")))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(state) = this.settings.as_mut() {
                                    state.voice.prefs.input_sensitivity = preset;
                                }
                                this.settings_recompute_dirty();
                                cx.notify();
                            })),
                    );
                }
                body = body.child(presets);
                card(vec![body.into_any_element()])
            }));
            block.wrap(body)
        });

        let shortcuts_card = {
            let block = crate::user_settings::page::cull(window, cx, "voice-shortcuts_card");
            let body = block.visible.then(|| {
            let shortcuts_card = card(vec![
                self.voice_shortcut_row(
                    ShortcutKind::Ptt,
                    "icons/solar-microphone-bold-duotone.svg",
                    "voice.pttLabel",
                    "voice.pttDescription",
                    !prefs.push_to_talk,
                    cx,
                ),
                self.voice_shortcut_row(
                    ShortcutKind::Mute,
                    "icons/solar-muted-bold-duotone.svg",
                    "voice.muteLabel",
                    "voice.muteDescription",
                    false,
                    cx,
                ),
                self.voice_shortcut_row(
                    ShortcutKind::Deafen,
                    "icons/solar-headphones-round-bold-duotone.svg",
                    "voice.deafenLabel",
                    "voice.deafenDescription",
                    false,
                    cx,
                ),
            ]);

            // --- Signal levels (React `VoiceLevels`) --------------------------
                gpui::IntoElement::into_any_element(shortcuts_card)
            });
            block.wrap(body)
        };
        let signal_card = {
            let block = crate::user_settings::page::cull(window, cx, "voice-signal_card");
            let body = block.visible.then(|| {
            let signal_card = card(vec![div()
                .p(px(16.0))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_secondary())
                        .child(trs("voice.signalLevels")),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(Theme::text_muted())
                        .child(trs(if testing { "voice.signalLevelsDesc" } else { "voice.signalInactive" })),
                )
                .into_any_element()]);

            // --- AGC + noise suppression --------------------------------------
                gpui::IntoElement::into_any_element(signal_card)
            });
            block.wrap(body)
        };
        let noise = {
            let block = crate::user_settings::page::cull(window, cx, "voice-noise");
            let body = block.visible.then(|| {
            let noise = self.settings_toggle_row(
                "voice-noise",
                "icons/solar-soundwave-bold-duotone.svg",
                trs("voice.noiseSuppression"),
                trs("voice.noiseSuppressionDesc"),
                prefs.noise_suppression,
                false,
                |this, cx| {
                    if let Some(state) = this.settings.as_mut() {
                        state.voice.prefs.noise_suppression = !state.voice.prefs.noise_suppression;
                    }
                    this.settings_recompute_dirty();
                    cx.notify();
                },
                cx,
            );

            // --- Push-to-talk settings ----------------------------------------
                let agc = self.settings_toggle_row(
                    "voice-auto-gain",
                    "icons/solar-soundwave-bold-duotone.svg",
                    trs("voice.autoGainControl"),
                    trs("voice.autoGainControlDesc"),
                    prefs.auto_gain,
                    false,
                    |this, cx| {
                        if let Some(state) = this.settings.as_mut() { state.voice.prefs.auto_gain = !state.voice.prefs.auto_gain; }
                        this.settings_recompute_dirty();
                        cx.notify();
                    },
                    cx,
                );
                gpui::IntoElement::into_any_element(div().flex().flex_col().gap(px(8.0)).child(agc).child(noise))
            });
            block.wrap(body)
        };
        let ptt_settings = prefs.push_to_talk.then(|| {
            let block = crate::user_settings::page::cull(window, cx, "voice-ptt_settings");
            let body = block.visible.then(|| gpui::IntoElement::into_any_element({
                let mut delay = div()
                    .p(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(disc("icons/solar-clock-circle-bold-duotone.svg"))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .font(crate::theme::inter(FontWeight::MEDIUM))
                                            .text_color(Theme::text_secondary())
                                            .child(trs("voice.releaseDelay")),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(Theme::text_muted())
                                            .child(trs("voice.releaseDelayDesc")),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::accent_primary_text())
                                    .child(SharedString::from(format!("{}ms", prefs.ptt_release_delay))),
                            ),
                    )
                    .child(
                        Slider::new("voice-ptt-delay", f32::from(prefs.ptt_release_delay))
                            .range(0.0, 500.0)
                            .step(10.0)
                            .on_change(cx.listener(|this, value: &f32, _, cx| {
                                // React snaps within 15 ms of a preset.
                                let value = *value;
                                let snapped = [0.0f32, 50.0, 100.0, 200.0, 300.0, 500.0]
                                    .into_iter()
                                    .find(|preset| (value - preset).abs() <= 15.0)
                                    .unwrap_or(value);
                                if let Some(state) = this.settings.as_mut() {
                                    state.voice.prefs.ptt_release_delay = snapped.clamp(0.0, 500.0) as u16;
                                }
                                this.settings_recompute_dirty();
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_size(px(10.0))
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(format!("0ms ({})", tr("voice.instant"))))
                            .child("500ms"),
                    );
                let mut presets = div().flex().gap(px(6.0)).flex_wrap();
                for preset in [0u16, 50, 100, 200, 300] {
                    let selected = prefs.ptt_release_delay == preset;
                    presets = presets.child(
                        div()
                            .id(SharedString::from(format!("voice-ptt-delay-{preset}")))
                            .h(px(24.0))
                            .px(px(8.0))
                            .flex()
                            .items_center()
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(if selected { Theme::accent_border() } else { Theme::border_default() })
                            .bg(if selected { Theme::accent_subtle() } else { alpha(Theme::surface_overlay(), 0.7) })
                            .text_size(px(10.0))
                            .text_color(if selected { Theme::accent_primary_text() } else { Theme::text_tertiary() })
                            .cursor_pointer()
                            .child(if preset == 0 {
                                trs("voice.instant")
                            } else {
                                SharedString::from(format!("{preset}ms"))
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(state) = this.settings.as_mut() {
                                    state.voice.prefs.ptt_release_delay = preset;
                                }
                                this.settings_recompute_dirty();
                                cx.notify();
                            })),
                    );
                }
                delay = delay.child(presets);

                let sound_row = div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(16.0))
                    .py(px(14.0))
                    .child(disc("icons/solar-volume-loud-bold-duotone.svg"))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_secondary())
                                    .child(trs("voice.soundEffect")),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(Theme::text_muted())
                                    .child(trs("voice.soundEffectDesc")),
                            ),
                    )
                    .child(
                        Switch::new("voice-ptt-sound", prefs.ptt_sound).on_toggle(cx.listener(|this, _, _, cx| {
                            if let Some(state) = this.settings.as_mut() {
                                state.voice.prefs.ptt_sound = !state.voice.prefs.ptt_sound;
                            }
                            this.settings_recompute_dirty();
                            cx.notify();
                        })),
                    );

                let mut rows = vec![delay.into_any_element(), sound_row.into_any_element()];
                if prefs.ptt_sound {
                    rows.push(
                        div()
                            .p(px(16.0))
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(12.0))
                                    .child(disc("icons/solar-volume-loud-bold-duotone.svg"))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .text_size(px(13.0))
                                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                                    .text_color(Theme::text_secondary())
                                                    .child(trs("voice.soundEffectLevel")),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.0))
                                                    .text_color(Theme::text_muted())
                                                    .child(trs("voice.soundEffectLevelDesc")),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .font(crate::theme::inter(FontWeight::MEDIUM))
                                            .text_color(Theme::accent_primary_text())
                                            .child(SharedString::from(format!(
                                                "{:.0}%",
                                                prefs.ptt_sound_volume
                                            ))),
                                    ),
                            )
                            .child(
                                Slider::new("voice-ptt-sound-volume", prefs.ptt_sound_volume)
                                    .range(0.0, 100.0)
                                    .step(5.0)
                                    .on_change(cx.listener(|this, value: &f32, _, cx| {
                                        if let Some(state) = this.settings.as_mut() {
                                            state.voice.prefs.ptt_sound_volume = value.clamp(0.0, 100.0);
                                        }
                                        this.settings_recompute_dirty();
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .flex()
                                    .justify_between()
                                    .text_size(px(10.0))
                                    .text_color(Theme::text_muted())
                                    .child(SharedString::from(format!("0% ({})", tr("voice.silent"))))
                                    .child("100%"),
                            )
                            .into_any_element(),
                    );
                }
                card(rows)
            }));
            block.wrap(body)
        });

        // --- Sections ------------------------------------------------------
        let mut sections = crate::user_settings::page::page();
        sections = sections.child(
            div()
                .flex()
                .flex_col()
                .child(crate::ui::SectionHeader::new(trs("voice.audioDevices")).icon("icons/solar-microphone-bold-duotone.svg").description(trs("voice.audioDevicesDesc")).mb(16.0).element())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(input_card)
                        .child(output_card),
                ),
        );
        sections = sections.child(mic_card);
        sections = sections.child(
            div()
                .flex()
                .flex_col()
                .child(crate::ui::SectionHeader::new(trs("voice.inputMode")).icon("icons/solar-radio-bold-duotone.svg").description(trs("voice.inputModeDesc")).mb(16.0).element())
                .child(mode_card)
                .when(ptt_warning, |d| d.child(div().mt(px(12.0)).child(warning(trs("voice.pttKeyNotAssigned"))))),
        );
        if let Some(sensitivity) = sensitivity {
            sections = sections.child(
                div()
                    .flex()
                    .flex_col()
                    .child(crate::ui::SectionHeader::new(trs("voice.inputSensitivity")).icon("icons/solar-graph-up-bold-duotone.svg").description(trs("voice.inputSensitivityDesc")).mb(16.0).element())
                    .child(sensitivity),
            );
        }
        sections = sections.child(
            div()
                .flex()
                .flex_col()
                .child(crate::ui::SectionHeader::new(trs("voice.shortcuts")).icon("icons/solar-keyboard-bold-duotone.svg").description(trs("voice.shortcutsDesc")).mb(16.0).element())
                .child(shortcuts_card),
        );
        sections = sections.child(signal_card);
        sections = sections.child(
            div()
                .flex()
                .flex_col()
                .child(crate::ui::SectionHeader::new(trs("voice.audioProcessing")).icon("icons/solar-settings-bold-duotone.svg").description(trs("voice.audioProcessingDesc")).mb(16.0).element())
                .child(card(vec![noise])),
        );
        if let Some(ptt_settings) = ptt_settings {
            sections = sections.child(
                div()
                    .flex()
                    .flex_col()
                    .child(crate::ui::SectionHeader::new(trs("voice.pttSettings")).icon("icons/solar-settings-bold-duotone.svg").description(trs("voice.pttSettingsDesc")).mb(16.0).element())
                    .child(ptt_settings),
            );
        }
        sections = sections.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .id("voice-reset")
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(8.0))
                        .px(px(16.0))
                        .py(px(12.0))
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(alpha(Theme::surface_overlay(), 0.6))
                        .cursor_pointer()
                        .hover(|d| d.bg(alpha(Theme::danger(), 0.1)).border_color(alpha(Theme::danger(), 0.2)))
                        .on_click(cx.listener(|this, _, _, cx| this.voice_reset_to_defaults(cx)))
                        .child(icon("icons/lucide-refresh-cw.svg", 16.0, Theme::text_muted()))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_muted())
                                .child(trs("voice.resetSettings")),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(Theme::text_muted())
                        .child(trs("voice.resetSettingsDesc")),
                ),
        );
        sections.into_any_element()
    }
}

/// The shortcut editor's window-level entry point. Returns true when the event was consumed.
pub(crate) fn capture_active(settings: Option<&crate::user_settings::SettingsState>) -> bool {
    settings.is_some_and(|state| {
        state.active == Tab::Voice && state.voice_shortcut.capture.is_some()
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn codes_match_the_stored_web_format_on_turkish_layouts() {
        assert_eq!(super::dom_code("v").as_deref(), Some("KeyV"));
        assert_eq!(super::dom_code("7").as_deref(), Some("Digit7"));
        assert_eq!(super::dom_code("space").as_deref(), Some("Space"));
        assert_eq!(super::dom_code("pagedown").as_deref(), Some("PageDown"));
        assert_eq!(super::dom_code("unknown-key"), None);
        assert_eq!(
            super::mouse_code(gpui::MouseButton::Navigate(gpui::NavigationDirection::Back)),
            Some("Mouse3")
        );
    }
}
