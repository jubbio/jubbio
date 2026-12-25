//! Global input hook (React `useVoiceShortcuts` + Electron `global-hook-*` IPC): push-to-talk,
//! mute and deafen shortcuts keep working while the window is not focused.
//!
//! One dedicated thread owns the Win32 low-level hooks and forwards only the configured combos over a
//! Tokio channel; the GPUI view consumes them on its own thread. The filters are the user's bindings in
//! the web's `KeyboardEvent.code` form, so `VoiceSettings.tsx` and this hook share one parser.
use crate::voice::prefs::{parse_combo, Combo};
use std::sync::{Arc, Mutex, OnceLock};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

/// `KeyboardEvent.code` of the typing block by Windows scan code. Like the web, the physical key counts:
/// virtual-key codes move with the layout (Turkish-Q `ş`, `ğ`, `i`…).
#[cfg(windows)]
pub(crate) fn typing_code(scan: u32) -> Option<&'static str> {
    const DIGITS: [&str; 12] = ["Digit1", "Digit2", "Digit3", "Digit4", "Digit5", "Digit6", "Digit7", "Digit8", "Digit9", "Digit0", "Minus", "Equal"];
    const TOP: [&str; 12] = ["KeyQ", "KeyW", "KeyE", "KeyR", "KeyT", "KeyY", "KeyU", "KeyI", "KeyO", "KeyP", "BracketLeft", "BracketRight"];
    const HOME: [&str; 12] = ["KeyA", "KeyS", "KeyD", "KeyF", "KeyG", "KeyH", "KeyJ", "KeyK", "KeyL", "Semicolon", "Quote", "Backquote"];
    const BOTTOM: [&str; 11] = ["Backslash", "KeyZ", "KeyX", "KeyC", "KeyV", "KeyB", "KeyN", "KeyM", "Comma", "Period", "Slash"];
    Some(match scan {
        0x02..=0x0D => DIGITS[scan as usize - 0x02],
        0x10..=0x1B => TOP[scan as usize - 0x10],
        0x1E..=0x29 => HOME[scan as usize - 0x1E],
        0x2B..=0x35 => BOTTOM[scan as usize - 0x2B],
        0x56 => "IntlBackslash",
        _ => return None,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Ptt(bool),
    Mute,
    Deafen,
    /// The overlay shortcut (`settings.overlay.shortcut`).
    Overlay,
    #[cfg(target_os = "linux")]
    PortalStatusChanged,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Filters {
    pub ptt: Option<String>,
    pub mute: Option<String>,
    pub deafen: Option<String>,
    pub overlay: Option<String>,
}

impl Filters {
    fn overlay_combo(&self) -> Option<Combo> {
        parse_combo(self.overlay.as_deref())
    }
    fn ptt_combo(&self) -> Option<Combo> {
        parse_combo(self.ptt.as_deref())
    }
    fn mute_combo(&self) -> Option<Combo> {
        parse_combo(self.mute.as_deref())
    }
    fn deafen_combo(&self) -> Option<Combo> {
        parse_combo(self.deafen.as_deref())
    }
    fn deafen_for_press(&self, inner: &Inner) -> Option<Combo> {
        let deafen = self.deafen_combo()?;
        // Key repeats can acquire modifiers after PTT starts. AltGr can
        // also arrive with an implicit Ctrl. Until release, the same
        // physical button must not toggle incoming audio.
        if inner.ptt_active.load(std::sync::atomic::Ordering::SeqCst)
            && self.ptt_combo().is_some_and(|p| p.key == deafen.key && p.mouse == deafen.mouse)
        {
            return None;
        }
        Some(deafen)
    }
    pub fn is_empty(&self) -> bool {
        self.ptt.is_none() && self.mute.is_none() && self.deafen.is_none() && self.overlay.is_none()
    }
}

struct Inner {
    filters: Mutex<Filters>,
    tx: Mutex<Option<UnboundedSender<Event>>>,
    ctrl: std::sync::atomic::AtomicBool,
    meta: std::sync::atomic::AtomicBool,
    shift: std::sync::atomic::AtomicBool,
    alt: std::sync::atomic::AtomicBool,
    ptt_active: std::sync::atomic::AtomicBool,
}

impl Inner {
    fn filters(&self) -> Filters {
        self.filters.lock().map(|f| f.clone()).unwrap_or_default()
    }
    fn send(&self, event: Event) {
        if let Ok(tx) = self.tx.lock() {
            if let Some(tx) = tx.as_ref() {
                let _ = tx.send(event);
            }
        }
    }
}

static STATE: OnceLock<Arc<Inner>> = OnceLock::new();

/// The current view owns the shortcut settings. A replaced view must not clear its successor's bindings.
pub struct Hook {
    inner: Arc<Inner>,
    #[cfg(windows)]
    owner: tokio::sync::mpsc::WeakUnboundedSender<Event>,
}

#[cfg(windows)]
impl Drop for Hook {
    fn drop(&mut self) {
        let Some(owner) = self.owner.upgrade() else { return };
        let Ok(mut tx) = self.inner.tx.lock() else { return };
        if tx.as_ref().is_some_and(|active| active.same_channel(&owner)) {
            *tx = None;
            *self.inner.filters.lock().unwrap_or_else(|e| e.into_inner()) = Filters::default();
            self.inner.ptt_active.store(false, std::sync::atomic::Ordering::SeqCst);
            platform::filters_changed(&self.inner);
        }
    }
}

impl Hook {
    pub fn set_filters(&self, mut filters: Filters) {
        // Synced shortcuts can use different spellings for the same chord.
        // Holding PTT must never also toggle all incoming audio.
        if filters.deafen.is_some() && filters.ptt.is_some() && filters.deafen_combo() == filters.ptt_combo() {
            filters.deafen = None;
        }
        // The view re-applies the filters on every voice engine update, including the one our own
        // unmute causes: only a different binding may release a held key.
        let mut rebound = false;
        if let Ok(mut current) = self.inner.filters.lock() {
            if *current == filters {
                return;
            }
            rebound = current.ptt != filters.ptt;
            *current = filters;
        }
        // A binding change while the key is held would otherwise leave the microphone open.
        if rebound && self.inner.ptt_active.swap(false, std::sync::atomic::Ordering::SeqCst) {
            self.inner.send(Event::Ptt(false));
        }
        #[cfg(windows)]
        platform::filters_changed(&self.inner);
    }
}

/// The held modifiers are the ones the binding asks for. A binding that is a modifier key itself
/// (push-to-talk on Ctrl alone) does not count its own modifier.
fn modifiers_held_match(combo: &Combo, inner: &Inner) -> bool {
    use std::sync::atomic::Ordering::SeqCst;
    let is = |family: &str| combo.key.starts_with(family);
    // AltGr arrives with a Ctrl of its own
    (is("Control") || combo.key == "AltRight" || combo.ctrl == inner.ctrl.load(SeqCst))
        && (is("Shift") || combo.shift == inner.shift.load(SeqCst))
        && (is("Alt") || combo.alt == inner.alt.load(SeqCst))
        && (is("Meta") || combo.meta == inner.meta.load(SeqCst))
}

/// Windows keeps one message loop and changes its subscriptions with the active bindings.
fn installed() -> &'static Arc<Inner> {
    STATE.get_or_init(|| {
        let inner = Arc::new(Inner {
            filters: Mutex::new(Filters::default()),
            tx: Mutex::new(None),
            ctrl: Default::default(),
            meta: Default::default(),
            shift: Default::default(),
            alt: Default::default(),
            ptt_active: Default::default(),
        });
        install(inner.clone());
        inner
    })
}

pub fn start() -> (Hook, UnboundedReceiver<Event>) {
    let inner = installed();
    let (tx, events) = tokio::sync::mpsc::unbounded_channel();
    let hook = Hook {
        inner: inner.clone(),
        #[cfg(windows)]
        owner: tx.downgrade(),
    };
    if let Ok(mut current) = inner.tx.lock() {
        *current = Some(tx);
    }
    (hook, events)
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, GetSystemMetrics, KillTimer, PeekMessageW,
        PostThreadMessageW, SetTimer, SetWindowsHookExW, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT,
        MSLLHOOKSTRUCT, MSG, PM_NOREMOVE, SM_SWAPBUTTON, WM_APP,
        WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP,
        WM_MBUTTONDOWN, WM_MBUTTONUP, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
        WM_XBUTTONDOWN, WM_XBUTTONUP,
    };

    const HC_ACTION: i32 = 0;
    /// How often a held push-to-talk key is checked against the keyboard.
    const WATCH_MS: u32 = 100;

    static PTT_KEY: AtomicU32 = AtomicU32::new(0);

    fn physically_down(vk: u32) -> bool {
        unsafe { GetAsyncKeyState(vk as i32) < 0 }
    }

    /// Correct missed releases and retain the opposite side when both modifiers are held.
    /// The current hook event precedes the asynchronous key state update.
    fn sync_modifiers(inner: &Inner, event: Option<(u32, bool)>, down: impl Fn(u32) -> bool) {
        let families = [
            (&inner.shift, 0x10, [0xA0, 0xA1]),
            (&inner.ctrl, 0x11, [0xA2, 0xA3]),
            (&inner.alt, 0x12, [0xA4, 0xA5]),
            (&inner.meta, 0, [0x5B, 0x5C]),
        ];
        for (held, generic, sides) in families {
            let active = match event {
                Some((vk, pressed)) if vk == generic => pressed,
                _ => sides.into_iter().any(|side| match event {
                    Some((vk, pressed)) if vk == side => pressed,
                    _ => down(side),
                }),
            };
            held.store(active, Ordering::SeqCst);
        }
    }

    fn press_ptt(inner: &Inner, vk: u32) {
        if !inner.ptt_active.swap(true, Ordering::SeqCst) {
            PTT_KEY.store(vk, Ordering::SeqCst);
            inner.send(Event::Ptt(true));
        }
    }

    fn release_ptt(inner: &Inner) {
        if inner.ptt_active.swap(false, Ordering::SeqCst) {
            inner.send(Event::Ptt(false));
        }
    }

    fn ptt_modifiers_held(inner: &Inner, combo: &Combo) -> bool {
        (!combo.ctrl || inner.ctrl.load(Ordering::SeqCst))
            && (!combo.shift || inner.shift.load(Ordering::SeqCst))
            && (!combo.alt || inner.alt.load(Ordering::SeqCst))
            && (!combo.meta || inner.meta.load(Ordering::SeqCst))
    }

    fn watch_keys(inner: &Inner, down: impl Fn(u32) -> bool) {
        if !inner.ptt_active.load(Ordering::SeqCst) {
            return;
        }
        sync_modifiers(inner, None, &down);
        if inner.ptt_active.load(Ordering::SeqCst)
            && (!down(PTT_KEY.load(Ordering::SeqCst))
                || !inner.filters().ptt_combo().is_some_and(|combo| ptt_modifiers_held(inner, &combo)))
        {
            release_ptt(inner);
        }
    }

    unsafe extern "system" fn watch(_: HWND, _: u32, _: usize, _: u32) {
        if let Some(inner) = STATE.get() {
            watch_keys(inner, physically_down);
        }
    }

    /// The virtual key of a mouse button; Windows reports the physical ones, so a swapped mouse swaps.
    fn mouse_vk(button: &str) -> u32 {
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        match button {
            "Mouse0" => if swapped { 0x02 } else { 0x01 },
            "Mouse1" => 0x04,
            "Mouse2" => if swapped { 0x01 } else { 0x02 },
            "Mouse3" => 0x05,
            _ => 0x06,
        }
    }

    fn down(message: u32) -> bool {
        matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN)
    }
    fn up(message: u32) -> bool {
        matches!(message, WM_KEYUP | WM_SYSKEYUP)
    }

    fn combo_matches(combo: &Combo, code: &str, inner: &Inner) -> bool {
        !combo.mouse
            && combo.key == code
            && modifiers_held_match(combo, inner)
    }

    unsafe extern "system" fn keyboard(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code < HC_ACTION {
            return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
        }
        let Some(inner) = STATE.get() else {
            return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
        };
        let event = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        let vk = event.vkCode;
        let message = wparam as u32;
        sync_modifiers(inner, Some((vk, down(message))), physically_down);
        let filters = inner.filters();
        // extended keys (numpad divide) share scan codes with the typing block
        let physical = (event.flags & 0x01 == 0).then(|| typing_code(event.scanCode)).flatten();
        if let Some(key) = physical.or_else(|| vk_code(vk)) {
            if down(message) {
                if let Some(combo) = filters.ptt_combo() {
                    if combo_matches(&combo, key, inner) {
                        press_ptt(inner, vk);
                    }
                }
                if let Some(combo) = filters.mute_combo() {
                    if combo_matches(&combo, key, inner) {
                        inner.send(Event::Mute);
                    }
                }
                if let Some(combo) = filters.deafen_for_press(inner) {
                    if combo_matches(&combo, key, inner) {
                        inner.send(Event::Deafen);
                    }
                }
                if let Some(combo) = filters.overlay_combo() {
                    if combo_matches(&combo, key, inner) {
                        inner.send(Event::Overlay);
                    }
                }
            } else if up(message) && inner.ptt_active.load(Ordering::SeqCst) {
                if vk == PTT_KEY.load(Ordering::SeqCst)
                    || !filters.ptt_combo().is_some_and(|combo| ptt_modifiers_held(inner, &combo))
                {
                    release_ptt(inner);
                }
            }
        }
        CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
    }

    unsafe extern "system" fn mouse(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code < HC_ACTION {
            return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
        }
        let Some(inner) = STATE.get() else {
            return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam);
        };
        let message = wparam as u32;
        let event = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
        let button = match message {
            WM_LBUTTONDOWN | WM_LBUTTONUP => "Mouse0",
            WM_MBUTTONDOWN | WM_MBUTTONUP => "Mouse1",
            WM_RBUTTONDOWN | WM_RBUTTONUP => "Mouse2",
            WM_XBUTTONDOWN | WM_XBUTTONUP => match (event.mouseData >> 16) & 0xFFFF {
                1 => "Mouse3",
                2 => "Mouse4",
                _ => return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam),
            },
            _ => return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam),
        };
        let pressed = matches!(message, WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_RBUTTONDOWN | WM_XBUTTONDOWN);
        sync_modifiers(inner, None, physically_down);
        let filters = inner.filters();
        let matches = |combo: &Combo| combo.mouse && combo.key == button && {
            let ctrl = inner.ctrl.load(Ordering::SeqCst);
            let shift = inner.shift.load(Ordering::SeqCst);
            let alt = inner.alt.load(Ordering::SeqCst);
            combo.ctrl == ctrl && combo.shift == shift && combo.alt == alt
                && combo.meta == inner.meta.load(Ordering::SeqCst)
        };
        if pressed {
            if let Some(combo) = filters.ptt_combo() {
                if matches(&combo) {
                    press_ptt(inner, mouse_vk(button));
                }
            }
            if filters.mute_combo().is_some_and(|combo| matches(&combo)) {
                inner.send(Event::Mute);
            }
            if filters.deafen_for_press(inner).is_some_and(|combo| matches(&combo)) {
                inner.send(Event::Deafen);
            }
            if filters.overlay_combo().is_some_and(|combo| matches(&combo)) {
                inner.send(Event::Overlay);
            }
        } else if inner.ptt_active.load(Ordering::SeqCst)
            && filters
                .ptt_combo()
                .is_some_and(|combo| combo.mouse && combo.key == button)
        {
            release_ptt(inner);
        }
        CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
    }

    /// `KeyboardEvent.code` names, as stored by the web settings page.
    fn vk_code(vk: u32) -> Option<&'static str> {
        Some(match vk {
            0x41..=0x5A => match vk {
                0x41 => "KeyA",
                0x42 => "KeyB",
                0x43 => "KeyC",
                0x44 => "KeyD",
                0x45 => "KeyE",
                0x46 => "KeyF",
                0x47 => "KeyG",
                0x48 => "KeyH",
                0x49 => "KeyI",
                0x4A => "KeyJ",
                0x4B => "KeyK",
                0x4C => "KeyL",
                0x4D => "KeyM",
                0x4E => "KeyN",
                0x4F => "KeyO",
                0x50 => "KeyP",
                0x51 => "KeyQ",
                0x52 => "KeyR",
                0x53 => "KeyS",
                0x54 => "KeyT",
                0x55 => "KeyU",
                0x56 => "KeyV",
                0x57 => "KeyW",
                0x58 => "KeyX",
                0x59 => "KeyY",
                _ => "KeyZ",
            },
            0x30..=0x39 => match vk {
                0x30 => "Digit0",
                0x31 => "Digit1",
                0x32 => "Digit2",
                0x33 => "Digit3",
                0x34 => "Digit4",
                0x35 => "Digit5",
                0x36 => "Digit6",
                0x37 => "Digit7",
                0x38 => "Digit8",
                _ => "Digit9",
            },
            0x60..=0x69 => match vk {
                0x60 => "Numpad0",
                0x61 => "Numpad1",
                0x62 => "Numpad2",
                0x63 => "Numpad3",
                0x64 => "Numpad4",
                0x65 => "Numpad5",
                0x66 => "Numpad6",
                0x67 => "Numpad7",
                0x68 => "Numpad8",
                _ => "Numpad9",
            },
            0x70..=0x7B => match vk {
                0x70 => "F1",
                0x71 => "F2",
                0x72 => "F3",
                0x73 => "F4",
                0x74 => "F5",
                0x75 => "F6",
                0x76 => "F7",
                0x77 => "F8",
                0x78 => "F9",
                0x79 => "F10",
                0x7A => "F11",
                _ => "F12",
            },
            0x20 => "Space",
            0x0D => "Enter",
            0x09 => "Tab",
            0x14 => "CapsLock",
            0x1B => "Escape",
            0x08 => "Backspace",
            0xC0 => "Backquote",
            0xBD => "Minus",
            0xBB => "Equal",
            0xDB => "BracketLeft",
            0xDD => "BracketRight",
            0xDC => "Backslash",
            0xBA => "Semicolon",
            0xDE => "Quote",
            0xBC => "Comma",
            0xBE => "Period",
            0xBF => "Slash",
            0x25 => "ArrowLeft",
            0x26 => "ArrowUp",
            0x27 => "ArrowRight",
            0x28 => "ArrowDown",
            0x2D => "Insert",
            0x2E => "Delete",
            0x24 => "Home",
            0x23 => "End",
            0x21 => "PageUp",
            0x22 => "PageDown",
            0xA0 => "ShiftLeft",
            0xA1 => "ShiftRight",
            0xA2 => "ControlLeft",
            0xA3 => "ControlRight",
            0xA4 => "AltLeft",
            0xA5 => "AltRight",
            0x6B => "NumpadAdd",
            0x6D => "NumpadSubtract",
            0x6A => "NumpadMultiply",
            0x6F => "NumpadDivide",
            0x6E => "NumpadDecimal",
            0x0C => "NumpadEnter",
            _ => return None,
        })
    }

    static THREAD_ID: AtomicU32 = AtomicU32::new(0);
    const REFRESH_BINDINGS: u32 = WM_APP + 1;

    pub(super) fn filters_changed(inner: &Arc<Inner>) {
        let id = THREAD_ID.load(Ordering::Acquire);
        if id != 0 && STATE.get().is_some_and(|active| Arc::ptr_eq(active, inner)) {
            // The worker reads the latest settings, never a pointer from a window message.
            unsafe { PostThreadMessageW(id, REFRESH_BINDINGS, 0, 0) };
        }
    }

    #[derive(Default, Debug, PartialEq, Eq)]
    struct Needed {
        keyboard: bool,
        mouse: bool,
        watch: bool,
    }

    fn needed(filters: &Filters) -> Needed {
        let ptt = filters.ptt_combo();
        let mut result = Needed {
            // A modifier release must immediately end a mouse PTT chord.
            keyboard: ptt.as_ref().is_some_and(|c| c.ctrl || c.alt || c.shift || c.meta),
            watch: ptt.is_some(),
            ..Needed::default()
        };
        for combo in [ptt, filters.mute_combo(), filters.deafen_combo(), filters.overlay_combo()].into_iter().flatten() {
            result.mouse |= combo.mouse;
            result.keyboard |= !combo.mouse;
        }
        result
    }

    #[derive(Default)]
    struct Subscriptions {
        keys: HHOOK,
        buttons: HHOOK,
        timer: usize,
    }

    impl Subscriptions {
        // All handles are installed and released on the message-loop thread.
        fn update(&mut self, need: Needed) {
            unsafe {
                if !need.keyboard && !self.keys.is_null() {
                    UnhookWindowsHookEx(std::mem::take(&mut self.keys));
                }
                if !need.mouse && !self.buttons.is_null() {
                    UnhookWindowsHookEx(std::mem::take(&mut self.buttons));
                }
                if !need.watch && self.timer != 0 {
                    KillTimer(std::ptr::null_mut(), std::mem::take(&mut self.timer));
                }
                if need.keyboard && self.keys.is_null() {
                    self.keys = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), std::ptr::null_mut(), 0);
                }
                if need.mouse && self.buttons.is_null() {
                    self.buttons = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), std::ptr::null_mut(), 0);
                }
                if need.watch && self.timer == 0 {
                    self.timer = SetTimer(std::ptr::null_mut(), 0, WATCH_MS, Some(watch));
                }
            }
        }
    }

    impl Drop for Subscriptions {
        fn drop(&mut self) {
            self.update(Needed::default());
        }
    }

    pub fn install(inner: Arc<Inner>) {
        std::thread::Builder::new()
            .name("jubbio-global-hook".into())
            .spawn(move || unsafe {
                let mut message: MSG = std::mem::zeroed();
                // Publish the thread only after its queue exists. The first read covers earlier edits.
                PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
                THREAD_ID.store(windows_sys::Win32::System::Threading::GetCurrentThreadId(), Ordering::Release);
                let mut subscriptions = Subscriptions::default();
                subscriptions.update(needed(&inner.filters()));
                while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                    if message.message == REFRESH_BINDINGS {
                        subscriptions.update(needed(&inner.filters()));
                    } else {
                        DispatchMessageW(&message);
                    }
                }
                THREAD_ID.store(0, Ordering::Release);
            })
            .ok();
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn windows_subscriptions_follow_active_shortcuts() {
            let mut filters = Filters::default();
            assert_eq!(needed(&filters), Needed::default());
            filters.overlay = Some("Ctrl+KeyO".into());
            assert_eq!(needed(&filters), Needed { keyboard: true, mouse: false, watch: false });
            filters.mute = Some("Mouse3".into());
            assert_eq!(needed(&filters), Needed { keyboard: true, mouse: true, watch: false });
            filters.overlay = None;
            assert_eq!(needed(&filters), Needed { keyboard: false, mouse: true, watch: false });
            filters.ptt = Some("Shift+Mouse4".into());
            assert_eq!(needed(&filters), Needed { keyboard: true, mouse: true, watch: true });
            filters.mute = None;
            filters.ptt = Some("KeyV".into());
            assert_eq!(needed(&filters), Needed { keyboard: true, mouse: false, watch: true });
            filters.ptt = Some(String::new());
            assert_eq!(needed(&filters), Needed::default());
        }

        fn inner() -> (Inner, tokio::sync::mpsc::UnboundedReceiver<Event>) {
            let (tx, events) = tokio::sync::mpsc::unbounded_channel();
            let inner = Inner {
                filters: Default::default(),
                tx: std::sync::Mutex::new(Some(tx)),
                ctrl: true.into(),
                meta: true.into(),
                shift: Default::default(),
                alt: Default::default(),
                ptt_active: Default::default(),
            };
            (inner, events)
        }

        #[test]
        fn a_missed_release_does_not_stick() {
            let (inner, mut events) = inner();
            // Win was released on the lock screen. Releasing left Ctrl leaves right Ctrl held.
            sync_modifiers(&inner, Some((0xA2, false)), |vk| matches!(vk, 0xA2 | 0xA3));
            assert!(!inner.meta.load(Ordering::SeqCst) && inner.ctrl.load(Ordering::SeqCst));

            inner.filters.lock().unwrap().ptt = Some("Ctrl+KeyV".into());
            press_ptt(&inner, 0x56);
            // The key is already up at the first poll, so no down poll can be required.
            watch_keys(&inner, |vk| vk == 0xA3);
            assert_eq!(events.try_recv().ok(), Some(Event::Ptt(true)));
            assert_eq!(events.try_recv().ok(), Some(Event::Ptt(false)));
            assert!(!inner.ptt_active.load(Ordering::SeqCst));

            press_ptt(&inner, 0x56);
            watch_keys(&inner, |vk| matches!(vk, 0xA3 | 0x56));
            assert!(inner.ptt_active.load(Ordering::SeqCst));
            // A missed modifier release also ends the chord while V is still down.
            watch_keys(&inner, |vk| vk == 0x56);
            assert!(!inner.ptt_active.load(Ordering::SeqCst));
        }
    }
}

#[cfg(target_os = "macos")]
#[path = "global_hook/macos.rs"]
mod platform;

#[cfg(target_os = "macos")]
pub(crate) use platform::{keyboard_ready, mac_key_code, request_keyboard_access};

#[cfg(target_os = "linux")]
mod portal;
#[cfg(target_os = "linux")]
pub(crate) use portal::shortcuts_unavailable;

#[cfg(all(not(windows), not(target_os = "macos")))]
mod platform {
    use super::*;
    pub fn install(inner: Arc<Inner>) {
        // Wayland (and so a Flatpak on most desktops) never lets an app read keys meant for other windows; the portal
        // is the sanctioned way. On an X11 session the plain listener keeps working inside the sandbox too.
        #[cfg(target_os = "linux")]
        if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|value| !value.is_empty()) {
            return super::portal::install(inner);
        }
        super::rdev_hook::install(inner);
    }
}

/// Shared key names and shortcut matching for macOS and Linux.
#[cfg(any(not(windows), test))]
#[allow(dead_code)]
mod rdev_hook {
    use super::*;
    use rdev::{Button, EventType, Key};
    use std::sync::atomic::Ordering;

    /// `KeyboardEvent.code` of a key, as the web settings page stores it.
    pub(super) fn dom_code(key: Key) -> Option<&'static str> {
        Some(match key {
            Key::Escape => "Escape",
            Key::F1 => "F1", Key::F2 => "F2", Key::F3 => "F3", Key::F4 => "F4", Key::F5 => "F5", Key::F6 => "F6",
            Key::F7 => "F7", Key::F8 => "F8", Key::F9 => "F9", Key::F10 => "F10", Key::F11 => "F11", Key::F12 => "F12",
            Key::BackQuote => "Backquote",
            Key::Num1 => "Digit1", Key::Num2 => "Digit2", Key::Num3 => "Digit3", Key::Num4 => "Digit4", Key::Num5 => "Digit5",
            Key::Num6 => "Digit6", Key::Num7 => "Digit7", Key::Num8 => "Digit8", Key::Num9 => "Digit9", Key::Num0 => "Digit0",
            Key::Minus => "Minus", Key::Equal => "Equal", Key::Backspace => "Backspace", Key::Tab => "Tab",
            Key::KeyQ => "KeyQ", Key::KeyW => "KeyW", Key::KeyE => "KeyE", Key::KeyR => "KeyR", Key::KeyT => "KeyT",
            Key::KeyY => "KeyY", Key::KeyU => "KeyU", Key::KeyI => "KeyI", Key::KeyO => "KeyO", Key::KeyP => "KeyP",
            Key::LeftBracket => "BracketLeft", Key::RightBracket => "BracketRight", Key::Return => "Enter",
            Key::CapsLock => "CapsLock",
            Key::KeyA => "KeyA", Key::KeyS => "KeyS", Key::KeyD => "KeyD", Key::KeyF => "KeyF", Key::KeyG => "KeyG",
            Key::KeyH => "KeyH", Key::KeyJ => "KeyJ", Key::KeyK => "KeyK", Key::KeyL => "KeyL",
            Key::SemiColon => "Semicolon", Key::Quote => "Quote", Key::BackSlash => "Backslash", Key::IntlBackslash => "IntlBackslash",
            Key::KeyZ => "KeyZ", Key::KeyX => "KeyX", Key::KeyC => "KeyC", Key::KeyV => "KeyV", Key::KeyB => "KeyB",
            Key::KeyN => "KeyN", Key::KeyM => "KeyM", Key::Comma => "Comma", Key::Dot => "Period", Key::Slash => "Slash",
            Key::Space => "Space",
            Key::ShiftLeft => "ShiftLeft", Key::ShiftRight => "ShiftRight",
            Key::ControlLeft => "ControlLeft", Key::ControlRight => "ControlRight",
            Key::Alt => "AltLeft", Key::AltGr => "AltRight",
            Key::MetaLeft => "MetaLeft", Key::MetaRight => "MetaRight",
            Key::UpArrow => "ArrowUp", Key::DownArrow => "ArrowDown", Key::LeftArrow => "ArrowLeft", Key::RightArrow => "ArrowRight",
            Key::Home => "Home", Key::End => "End", Key::PageUp => "PageUp", Key::PageDown => "PageDown",
            Key::Insert => "Insert", Key::Delete => "Delete",
            Key::PrintScreen => "PrintScreen", Key::ScrollLock => "ScrollLock", Key::Pause => "Pause", Key::NumLock => "NumLock",
            Key::KpReturn => "NumpadEnter", Key::KpMinus => "NumpadSubtract", Key::KpPlus => "NumpadAdd",
            Key::KpMultiply => "NumpadMultiply", Key::KpDivide => "NumpadDivide", Key::KpDelete => "NumpadDecimal",
            Key::Kp0 => "Numpad0", Key::Kp1 => "Numpad1", Key::Kp2 => "Numpad2", Key::Kp3 => "Numpad3", Key::Kp4 => "Numpad4",
            Key::Kp5 => "Numpad5", Key::Kp6 => "Numpad6", Key::Kp7 => "Numpad7", Key::Kp8 => "Numpad8", Key::Kp9 => "Numpad9",
            _ => return None,
        })
    }

    /// `Mouse0`…`Mouse4` as the web names them: left, middle, right, back, forward.
    pub(super) fn mouse_name(button: Button) -> Option<&'static str> {
        Some(match button {
            Button::Left => "Mouse0",
            Button::Middle => "Mouse1",
            Button::Right => "Mouse2",
            // the side buttons are numbered per platform: 4 / 5 (macOS, Windows), 8 / 9 (X11)
            Button::Unknown(4) | Button::Unknown(8) => "Mouse3",
            Button::Unknown(5) | Button::Unknown(9) => "Mouse4",
            Button::Unknown(_) => return None,
        })
    }

    fn modifier(key: Key, pressed: bool, inner: &Inner) {
        match key {
            Key::ShiftLeft | Key::ShiftRight => inner.shift.store(pressed, Ordering::SeqCst),
            Key::ControlLeft | Key::ControlRight => inner.ctrl.store(pressed, Ordering::SeqCst),
            Key::Alt | Key::AltGr => inner.alt.store(pressed, Ordering::SeqCst),
            Key::MetaLeft | Key::MetaRight => inner.meta.store(pressed, Ordering::SeqCst),
            _ => {}
        }
    }

    /// A key or mouse button went down (`code`, `mouse`) or up: the push-to-talk, mute and deafen bindings fire.
    pub(super) fn press(inner: &Inner, code: &str, mouse: bool, pressed: bool, key: Option<Key>) {
        let filters = inner.filters();
        let matches = |combo: &Combo| combo.mouse == mouse && combo.key == code && modifiers_held_match(combo, inner);
        if pressed {
            if let Some(combo) = filters.ptt_combo() {
                if matches(&combo) && !inner.ptt_active.swap(true, Ordering::SeqCst) {
                    inner.send(Event::Ptt(true));
                }
            }
            if filters.mute_combo().is_some_and(|combo| matches(&combo)) {
                inner.send(Event::Mute);
            }
            if filters.deafen_for_press(inner).is_some_and(|combo| matches(&combo)) {
                inner.send(Event::Deafen);
            }
            if filters.overlay_combo().is_some_and(|combo| matches(&combo)) {
                inner.send(Event::Overlay);
            }
        } else if inner.ptt_active.load(Ordering::SeqCst) {
            let released = filters.ptt_combo().is_some_and(|combo| {
                combo.key == code
                    || key.is_some_and(|key| {
                        (combo.ctrl && matches!(key, Key::ControlLeft | Key::ControlRight))
                            || (combo.meta && matches!(key, Key::MetaLeft | Key::MetaRight))
                            || (combo.shift && matches!(key, Key::ShiftLeft | Key::ShiftRight))
                            || (combo.alt && matches!(key, Key::Alt | Key::AltGr))
                    })
            });
            if released {
                inner.ptt_active.store(false, Ordering::SeqCst);
                inner.send(Event::Ptt(false));
            }
        }
    }

    pub(super) fn handle(inner: &Inner, event: EventType) {
        match event {
            EventType::KeyPress(key) | EventType::KeyRelease(key) => {
                let pressed = matches!(event, EventType::KeyPress(_));
                modifier(key, pressed, inner);
                if let Some(code) = dom_code(key) {
                    press(inner, code, false, pressed, Some(key));
                }
            }
            EventType::ButtonPress(button) | EventType::ButtonRelease(button) => {
                let pressed = matches!(event, EventType::ButtonPress(_));
                if let Some(name) = mouse_name(button) {
                    press(inner, name, true, pressed, None);
                }
            }
            _ => {}
        }
    }

    #[cfg(all(not(windows), not(target_os = "macos")))]
    pub fn install(inner: Arc<Inner>) {
        std::thread::Builder::new()
            .name("jubbio-global-hook".into())
            .spawn(move || {
                if let Err(error) = rdev::listen(move |event| handle(&inner, event.event_type)) {
                    eprintln!("voice: the global shortcut listener could not start: {error:?}");
                }
            })
            .ok();
    }
}

fn install(inner: Arc<Inner>) {
    platform::install(inner);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(any(not(windows), test))]
    fn the_non_windows_listener_maps_keys_to_web_codes_and_fires_the_bindings() {
        use rdev::{Button, EventType, Key};
        assert_eq!(rdev_hook::dom_code(Key::KeyV), Some("KeyV"));
        assert_eq!(rdev_hook::dom_code(Key::Num5), Some("Digit5"));
        assert_eq!(rdev_hook::dom_code(Key::Dot), Some("Period"));
        assert_eq!(rdev_hook::mouse_name(Button::Unknown(8)), Some("Mouse3"));
        let inner = Inner {
            filters: Mutex::new(Filters { ptt: Some("Ctrl+KeyV".into()), mute: Some("F10".into()), deafen: None, overlay: None }),
            tx: Mutex::new(None),
            ctrl: Default::default(),
            meta: Default::default(),
            shift: Default::default(),
            alt: Default::default(),
            ptt_active: Default::default(),
        };
        let (tx, mut events) = tokio::sync::mpsc::unbounded_channel();
        *inner.tx.lock().unwrap() = Some(tx);
        rdev_hook::handle(&inner, EventType::KeyPress(Key::ControlLeft));
        rdev_hook::handle(&inner, EventType::KeyPress(Key::KeyV));
        rdev_hook::handle(&inner, EventType::KeyRelease(Key::KeyV));
        rdev_hook::handle(&inner, EventType::KeyRelease(Key::ControlLeft));
        rdev_hook::handle(&inner, EventType::KeyPress(Key::F10));
        assert_eq!(events.try_recv().ok(), Some(Event::Ptt(true)));
        assert_eq!(events.try_recv().ok(), Some(Event::Ptt(false)));
        assert_eq!(events.try_recv().ok(), Some(Event::Mute));
    }

    #[test]
    fn a_repeated_talk_key_cannot_toggle_incoming_audio() {
        use rdev::{
            EventType::{KeyPress, KeyRelease},
            Key,
        };
        let (tx, mut events) = tokio::sync::mpsc::unbounded_channel();
        let inner = Inner {
            filters: Mutex::new(Filters {
                ptt: Some("KeyV".into()),
                deafen: Some("Ctrl+KeyV".into()),
                ..Default::default()
            }),
            tx: Mutex::new(Some(tx)),
            ctrl: Default::default(),
            meta: Default::default(),
            shift: Default::default(),
            alt: Default::default(),
            ptt_active: Default::default(),
        };
        for event in [
            KeyPress(Key::KeyV),
            KeyPress(Key::ControlLeft),
            KeyPress(Key::KeyV),
            KeyPress(Key::KeyV),
            KeyRelease(Key::KeyV),
        ] {
            rdev_hook::handle(&inner, event);
        }
        assert_eq!(events.try_recv(), Ok(Event::Ptt(true)));
        assert_eq!(events.try_recv(), Ok(Event::Ptt(false)));
        assert!(events.try_recv().is_err());
        // A fresh Ctrl+V is still a valid deafen shortcut.
        rdev_hook::handle(&inner, KeyPress(Key::KeyV));
        assert_eq!(events.try_recv(), Ok(Event::Deafen));
        rdev_hook::handle(&inner, KeyRelease(Key::KeyV));

        // Windows maps AltGr to AltRight with an extra Ctrl.
        *inner.filters.lock().unwrap() = Filters {
            ptt: Some("AltRight".into()), deafen: Some("Ctrl+AltRight".into()), ..Default::default()
        };
        rdev_hook::press(&inner, "AltRight", false, true, None);
        rdev_hook::press(&inner, "AltRight", false, false, None);
        assert_eq!(events.try_recv(), Ok(Event::Ptt(true)));
        assert_eq!(events.try_recv(), Ok(Event::Ptt(false)));
        assert!(events.try_recv().is_err());

        // A separate deafen key must stay usable during a mouse press.
        rdev_hook::handle(&inner, KeyRelease(Key::ControlLeft));
        *inner.filters.lock().unwrap() = Filters {
            ptt: Some("Mouse3".into()), deafen: Some("F10".into()), ..Default::default()
        };
        rdev_hook::press(&inner, "Mouse3", true, true, None);
        rdev_hook::handle(&inner, KeyPress(Key::F10));
        rdev_hook::press(&inner, "Mouse3", true, false, None);
        assert_eq!(events.try_recv(), Ok(Event::Ptt(true)));
        assert_eq!(events.try_recv(), Ok(Event::Deafen));
        assert_eq!(events.try_recv(), Ok(Event::Ptt(false)));
        assert!(events.try_recv().is_err());
    }

    #[test]
    fn only_a_changed_binding_releases_a_held_push_to_talk() {
        let bound = Filters { ptt: Some("KeyV".into()), ..Default::default() };
        let (tx, mut events) = tokio::sync::mpsc::unbounded_channel();
        let hook = Hook {
            #[cfg(windows)]
            owner: tx.downgrade(),
            inner: Arc::new(Inner {
                filters: Mutex::new(bound.clone()),
                tx: Mutex::new(Some(tx)),
                ctrl: Default::default(),
                meta: Default::default(),
                shift: Default::default(),
                alt: Default::default(),
                ptt_active: true.into(),
            }),
        };
        hook.set_filters(bound);
        assert_eq!(events.try_recv().ok(), None);
        hook.set_filters(Filters { ptt: Some("KeyV".into()), deafen: Some("KeyV".into()), ..Default::default() });
        assert!(hook.inner.filters().deafen.is_none());
        assert_eq!(events.try_recv().ok(), None);
        hook.set_filters(Filters::default());
        assert_eq!(events.try_recv().ok(), Some(Event::Ptt(false)));
        hook.set_filters(Filters { ptt: Some("Ctrl+Mouse3".into()), deafen: Some("Control+Mouse3".into()), ..Default::default() });
        assert!(hook.inner.filters().deafen.is_none());
        hook.set_filters(Filters { ptt: Some("Mouse3".into()), deafen: Some("Ctrl+Mouse3".into()), ..Default::default() });
        assert!(hook.inner.filters().deafen.is_some());
    }

    #[test]
    #[cfg(windows)]
    fn scan_codes_name_the_physical_key_like_the_web() {
        assert_eq!(typing_code(0x27), Some("Semicolon"));
        assert_eq!(typing_code(0x28), Some("Quote"));
        assert_eq!(typing_code(0x17), Some("KeyI"));
        assert_eq!(typing_code(0x2F), Some("KeyV"));
        assert_eq!(typing_code(0x39), None);
    }

    #[test]
    fn a_lone_modifier_binding_matches_while_it_is_held() {
        let inner = Inner {
            filters: Default::default(),
            tx: Mutex::new(None),
            ctrl: true.into(),
            meta: Default::default(),
            shift: Default::default(),
            alt: Default::default(),
            ptt_active: Default::default(),
        };
        assert!(modifiers_held_match(&parse_combo(Some("ControlLeft")).unwrap(), &inner));
        assert!(!modifiers_held_match(&parse_combo(Some("KeyV")).unwrap(), &inner));
        assert!(!modifiers_held_match(&parse_combo(Some("ShiftLeft")).unwrap(), &inner));
    }

    #[test]
    fn filters_are_parsed_from_the_web_combo_strings() {
        let filters = Filters {
            ptt: Some("Ctrl+Space".into()),
            mute: Some("Mouse3".into()),
            deafen: Some(String::new()),
            overlay: None,
        };
        assert!(filters.ptt_combo().is_some_and(|combo| combo.ctrl && combo.key == "Space"));
        assert!(filters.mute_combo().is_some_and(|combo| combo.mouse));
        assert!(filters.deafen_combo().is_none());
    }
}
