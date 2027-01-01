//! User settings → Voice (React `user/settings/VoiceSettings.tsx`, `VoiceLevels.tsx`,
//! `MicrophoneSettingsSection`). Devices come from `voice::devices` (the ADM the call uses), the mic
//! test from `voice::mic_test`, and shortcut capture is fed by the window's root key/mouse handlers.
use crate::home::{Fetch, HomeView};
use crate::i18n::{format, tr};
use crate::theme::{alpha, Theme};
use crate::ui::{icon, Select};
use crate::user_settings::Tab;
use crate::voice::prefs::{combo_string, input_name, Combo, Prefs, DEFAULT};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, KeyDownEvent, MouseButton, SharedString};

mod audio;
mod controls;
mod levels;
mod sections;
mod view;
pub(crate) use controls::{accent_slider, SliderLook};
use view::Section;

#[derive(Clone, Default)]
pub struct VoiceDraft {
    pub prefs: Prefs,
    pub original: Prefs,
    section: Section,
    layout: view::Changes,
}

impl VoiceDraft {
    pub(crate) fn new(prefs: Prefs) -> Self {
        Self { original: prefs.clone(), prefs, ..Default::default() }
    }
    pub fn is_dirty(&self) -> bool {
        self.prefs != self.original || self.layout.pending()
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

#[cfg(target_os = "linux")]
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
        if state.saving || !state.voice.is_dirty() {
            return;
        }
        let draft = state.voice.clone();
        let epoch = state.fetch_epoch;
        if draft.prefs == draft.original {
            self.commit_voice_layout(draft.layout, epoch);
            self.settings_recompute_dirty();
            cx.notify();
            return;
        }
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
        let saving_session = session.clone();
        cx.spawn(async move |this, cx| {
            let work = cx.background_spawn(async move {
                let api = crate::app_api::AppApi::for_session(session, 0)?;
                crate::rest::settings::update_voice_settings(&api, patch)
            });
            let ok = work.await.is_ok();
            let _ = this.update(cx, |this, cx| {
                if !this.data().is_some_and(|data| std::sync::Arc::ptr_eq(&data.session, &saving_session)) { return; }
                if ok {
                    this.commit_voice_layout(draft.layout, epoch);
                }
                if let Some(state) = this.settings.as_mut().filter(|state| state.fetch_epoch == epoch && state.active == Tab::Voice) {
                    state.saving = false;
                    if ok {
                        state.voice.original = draft.prefs.clone();
                        state.dirty = state.voice.is_dirty();
                    }
                }
                if ok {
                    this.voice.prefs = draft.prefs.clone();
                    this.invalidate_home_panes(cx);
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
            state.voice.layout = Default::default();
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
        let mut right = div().ml_auto().flex_none().flex().items_center().gap(px(8.0));
        if disabled {
            right = right.child(
                crate::ui::Button::new("voice-select-input-mode", trs("voice.inputMode"))
                    .variant(jubbio_ui::ButtonVariant::Ghost)
                    .size(jubbio_ui::ButtonSize::Sm)
                    .icon_right("icons/lucide-chevron-right.svg")
                    .on_click(cx.listener(|this, _, _, cx| this.select_voice_section(Section::Audio, cx))),
            );
        } else if editing {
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
                        .size(px(32.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(10.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(alpha(Theme::danger(), 0.1)))
                        .child(icon("icons/lucide-x.svg", 14.0, Theme::text_muted()))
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
                    .rounded(px(10.0))
                    .border_1()
                    .border_dashed()
                    .border_color(Theme::border_strong())
                    .bg(alpha(Theme::surface_inset(), 0.4))
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .hover(|s| s.border_color(Theme::accent_border()).text_color(Theme::accent_primary_text()))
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
            .flex_wrap()
            .items_center()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(14.0))
            .when(editing, |d| d.bg(Theme::accent_subtle()))
            .when(flashing, |d| d.bg(alpha(Theme::danger(), 0.1)))
            .child(
                div()
                    .size(px(32.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(10.0))
                    .bg(alpha(Theme::surface_inset(), 0.7))
                    .child(icon(icon_path, 16.0, Theme::text_secondary())),
            )
            .child(
                div()
                    .flex_1()
                    .flex_basis(px(144.0))
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .line_height(px(19.5))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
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
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .text_color(Theme::text_tertiary())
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
        let section = state.voice.section;
        // A ScrollHandle reports the previous frame during resize. Match the panel
        // rendered now so tab and device columns switch together, even while idle.
        let width = crate::ui::setting_panel::body_width(f32::from(window.viewport_size().width));
        let mut sections = crate::user_settings::page::page()
            .gap(20.)
            .child(self.voice_section_tabs(section, width, cx));
        match section {
            Section::Video => return sections.child(self.voice_video_sections(width, cx)).into_any_element(),
            Section::Sounds => {
                self.ensure_board_prefs(false, cx);
                return sections.child(self.board_preferences(true, cx)).into_any_element();
            }
            Section::Shortcuts => {
                sections = sections.child(self.voice_shortcuts(cx));
                #[cfg(target_os = "linux")]
                if crate::os::global_hook::shortcuts_unavailable() {
                    sections = sections.child(warning(trs("voice.waylandShortcutsUnavailable")));
                }
                return sections.into_any_element();
            }
            Section::Audio => {}
        }
        for part in self.voice_audio_sections(width, window, cx) {
            sections = sections.child(part);
        }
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
