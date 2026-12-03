use super::{rdev_hook, Event, Inner};
use objc2_core_foundation::{kCFRunLoopDefaultMode, CFMachPort, CFRetained, CFRunLoop, CFRunLoopRunResult};
use objc2_core_graphics::{
    CGPreflightListenEventAccess, CGRequestListenEventAccess,
    CGEvent, CGEventField, CGEventFlags, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy,
    CGEventType,
};
use rdev::Key;
use std::{
    cell::OnceCell,
    ffi::c_void,
    ptr::NonNull,
    sync::{atomic::{AtomicBool, Ordering}, Arc},
    time::Duration,
};

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C-unwind" {
    // Disabled-tap notifications can have a null event. The generated callback uses NonNull.
    fn CGEventTapCreate(
        location: CGEventTapLocation,
        placement: CGEventTapPlacement,
        options: CGEventTapOptions,
        mask: u64,
        callback: unsafe extern "C-unwind" fn(CGEventTapProxy, CGEventType, *mut CGEvent, *mut c_void) -> *mut CGEvent,
        context: *mut c_void,
    ) -> Option<NonNull<CFMachPort>>;
}

struct TapState {
    inner: Arc<Inner>,
    port: OnceCell<CFRetained<CFMachPort>>,
    keyboard_access: bool,
}

static KEYBOARD_READY: AtomicBool = AtomicBool::new(false);

pub(crate) fn keyboard_ready() -> bool {
    KEYBOARD_READY.load(Ordering::Acquire)
}

pub(crate) fn request_keyboard_access() {
    CGRequestListenEventAccess();
}

unsafe extern "C-unwind" fn on_event(
    _proxy: CGEventTapProxy,
    kind: CGEventType,
    event: *mut CGEvent,
    context: *mut c_void,
) -> *mut CGEvent {
    // The source and its context are owned by the listener thread for the entire run loop.
    let state = unsafe { &*context.cast::<TapState>() };
    let inner = &state.inner;
    if matches!(
        kind,
        CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput
    ) {
        if inner.ptt_active.swap(false, Ordering::SeqCst) {
            inner.send(Event::Ptt(false));
        }
        if kind == CGEventType::TapDisabledByTimeout {
            if let Some(port) = state.port.get() {
                CGEvent::tap_enable(port, true);
            }
        }
        if kind == CGEventType::TapDisabledByUserInput {
            KEYBOARD_READY.store(false, Ordering::Release);
        }
        return event;
    }
    let Some(input) = (unsafe { event.as_ref() }) else {
        return event;
    };

    let flags = CGEvent::flags(Some(input));
    inner
        .ctrl
        .store(flags.contains(CGEventFlags::MaskControl), Ordering::SeqCst);
    inner
        .shift
        .store(flags.contains(CGEventFlags::MaskShift), Ordering::SeqCst);
    inner
        .alt
        .store(flags.contains(CGEventFlags::MaskAlternate), Ordering::SeqCst);
    inner.meta.store(flags.contains(CGEventFlags::MaskCommand), Ordering::SeqCst);

    if kind == CGEventType::KeyDown
        && CGEvent::integer_value_field(Some(input), CGEventField::KeyboardEventAutorepeat) != 0
    {
        return event;
    }

    match kind {
        CGEventType::KeyDown | CGEventType::KeyUp | CGEventType::FlagsChanged if state.keyboard_access => {
            let code = CGEvent::integer_value_field(Some(input), CGEventField::KeyboardEventKeycode);
            if let Some(key) = virtual_key(code) {
                if let Some(name) = rdev_hook::dom_code(key) {
                    let pressed = if kind == CGEventType::FlagsChanged {
                        modifier_pressed(key, flags)
                    } else {
                        kind == CGEventType::KeyDown
                    };
                    rdev_hook::press(inner, name, false, pressed, Some(key));
                }
            }
        }
        CGEventType::LeftMouseDown
        | CGEventType::LeftMouseUp
        | CGEventType::RightMouseDown
        | CGEventType::RightMouseUp
        | CGEventType::OtherMouseDown
        | CGEventType::OtherMouseUp => {
            let button = CGEvent::integer_value_field(Some(input), CGEventField::MouseEventButtonNumber);
            let name = match button {
                0 => "Mouse0",
                1 => "Mouse2",
                2 => "Mouse1",
                3 => "Mouse3",
                4 => "Mouse4",
                _ => return event,
            };
            let pressed = matches!(
                kind,
                CGEventType::LeftMouseDown | CGEventType::RightMouseDown | CGEventType::OtherMouseDown
            );
            rdev_hook::press(inner, name, true, pressed, None);
        }
        _ => {}
    }
    event
}

fn modifier_pressed(key: Key, flags: CGEventFlags) -> bool {
    // Device flags distinguish left and right while both keys share the aggregate flag.
    let mask = match key {
        Key::ControlLeft => 0x0001,
        Key::ShiftLeft => 0x0002,
        Key::ShiftRight => 0x0004,
        Key::MetaLeft => 0x0008,
        Key::MetaRight => 0x0010,
        Key::Alt => 0x0020,
        Key::AltGr => 0x0040,
        Key::ControlRight => 0x2000,
        Key::CapsLock => CGEventFlags::MaskAlphaShift.bits(),
        _ => 0,
    };
    flags.bits() & mask != 0
}

pub(crate) fn mac_key_code(code: u16) -> Option<&'static str> {
    virtual_key(i64::from(code)).and_then(rdev_hook::dom_code)
}

fn virtual_key(code: i64) -> Option<Key> {
    use Key::*;
    // macOS virtual key codes identify physical keys independently of the input source.
    Some(match code {
        0 => KeyA,
        1 => KeyS,
        2 => KeyD,
        3 => KeyF,
        4 => KeyH,
        5 => KeyG,
        6 => KeyZ,
        7 => KeyX,
        8 => KeyC,
        9 => KeyV,
        10 => IntlBackslash,
        11 => KeyB,
        12 => KeyQ,
        13 => KeyW,
        14 => KeyE,
        15 => KeyR,
        16 => KeyY,
        17 => KeyT,
        18 => Num1,
        19 => Num2,
        20 => Num3,
        21 => Num4,
        22 => Num6,
        23 => Num5,
        24 => Equal,
        25 => Num9,
        26 => Num7,
        27 => Minus,
        28 => Num8,
        29 => Num0,
        30 => RightBracket,
        31 => KeyO,
        32 => KeyU,
        33 => LeftBracket,
        34 => KeyI,
        35 => KeyP,
        36 => Return,
        37 => KeyL,
        38 => KeyJ,
        39 => Quote,
        40 => KeyK,
        41 => SemiColon,
        42 => BackSlash,
        43 => Comma,
        44 => Slash,
        45 => KeyN,
        46 => KeyM,
        47 => Dot,
        48 => Tab,
        49 => Space,
        50 => BackQuote,
        51 => Backspace,
        53 => Escape,
        54 => MetaRight,
        55 => MetaLeft,
        56 => ShiftLeft,
        57 => CapsLock,
        58 => Alt,
        59 => ControlLeft,
        60 => ShiftRight,
        61 => AltGr,
        62 => ControlRight,
        65 => KpDelete,
        67 => KpMultiply,
        69 => KpPlus,
        71 => NumLock,
        75 => KpDivide,
        76 => KpReturn,
        78 => KpMinus,
        82 => Kp0,
        83 => Kp1,
        84 => Kp2,
        85 => Kp3,
        86 => Kp4,
        87 => Kp5,
        88 => Kp6,
        89 => Kp7,
        91 => Kp8,
        92 => Kp9,
        96 => F5,
        97 => F6,
        98 => F7,
        99 => F3,
        100 => F8,
        101 => F9,
        103 => F11,
        109 => F10,
        111 => F12,
        114 => Insert,
        115 => Home,
        116 => PageUp,
        117 => Delete,
        118 => F4,
        119 => End,
        120 => F2,
        121 => PageDown,
        122 => F1,
        123 => LeftArrow,
        124 => RightArrow,
        125 => DownArrow,
        126 => UpArrow,
        _ => return None,
    })
}

pub(super) fn install(inner: Arc<Inner>) {
    let result = std::thread::Builder::new()
        .name("jubbio-global-hook".into())
        .spawn(move || {
            let mut reported_failure = false;
            loop {
                match listen(inner.clone()) {
                    Ok(()) => reported_failure = false,
                    Err(error) if !reported_failure => {
                        reported_failure = true;
                        crate::diagnostics::record(&format!("macOS global shortcut listener: {error}"));
                    }
                    Err(_) => {}
                }
                std::thread::sleep(Duration::from_secs(2));
            }
        });
    if let Err(error) = result {
        eprintln!("voice: could not spawn the macOS global shortcut listener: {error}");
    }
}

fn listen(inner: Arc<Inner>) -> Result<(), &'static str> {
    let run_loop = CFRunLoop::current().ok_or("no Core Foundation run loop")?;
    let keyboard_access = CGPreflightListenEventAccess();
    let state = TapState {
        inner,
        port: OnceCell::new(),
        keyboard_access,
    };
    let mask = [
        CGEventType::KeyDown,
        CGEventType::KeyUp,
        CGEventType::FlagsChanged,
        CGEventType::LeftMouseDown,
        CGEventType::LeftMouseUp,
        CGEventType::RightMouseDown,
        CGEventType::RightMouseUp,
        CGEventType::OtherMouseDown,
        CGEventType::OtherMouseUp,
    ]
    .into_iter()
    .fold(0, |mask, kind| mask | (1_u64 << kind.0));
    // The bindings use physical keys. Reading keycodes here avoids rdev's text
    // translation, which calls the main-queue-only Text Input Sources API.
    let port = unsafe {
        CGEventTapCreate(
            CGEventTapLocation::SessionEventTap,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::ListenOnly,
            mask,
            on_event,
            std::ptr::from_ref(&state).cast_mut().cast(),
        )
        .map(|port| CFRetained::from_raw(port))
    }
    .ok_or("could not create a listen-only event tap")?;
    let port = state.port.get_or_init(|| port);
    let Some(source) = CFMachPort::new_run_loop_source(None, Some(port), 0) else {
        port.invalidate();
        return Err("could not create an event tap run-loop source");
    };
    let mode = unsafe { kCFRunLoopDefaultMode };
    run_loop.add_source(Some(&source), mode);
    KEYBOARD_READY.store(keyboard_access, Ordering::Release);
    while keyboard_access == CGPreflightListenEventAccess() {
        let result = CFRunLoop::run_in_mode(mode, 2.0, false);
        if matches!(result, CFRunLoopRunResult::Finished | CFRunLoopRunResult::Stopped) {
            break;
        }
    }
    KEYBOARD_READY.store(false, Ordering::Release);
    if state.inner.ptt_active.swap(false, Ordering::SeqCst) {
        state.inner.send(Event::Ptt(false));
    }
    run_loop.remove_source(Some(&source), mode);
    port.invalidate();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::Filters;
    use super::*;
    use std::{ptr, sync::Mutex};

    #[test]
    fn raw_events_drive_shortcuts_off_the_main_queue() {
        let (tx, mut events) = tokio::sync::mpsc::unbounded_channel();
        let state = TapState {
            inner: Arc::new(Inner {
                filters: Mutex::new(Filters {
                    ptt: Some("Ctrl+KeyV".into()),
                    mute: Some("Mouse3".into()),
                    overlay: Some("Cmd+Shift+KeyO".into()),
                    ..Filters::default()
                }),
                tx: Mutex::new(Some(tx)),
                ctrl: Default::default(),
                meta: Default::default(),
                shift: Default::default(),
                alt: Default::default(),
                ptt_active: Default::default(),
            }),
            port: OnceCell::new(),
            keyboard_access: true,
        };
        let context = ptr::from_ref(&state).cast_mut().cast();
        let event = CGEvent::new(None).unwrap();
        let raw_event = ptr::from_ref(&*event).cast_mut();
        CGEvent::set_integer_value_field(Some(&event), CGEventField::KeyboardEventKeycode, 9);
        CGEvent::set_flags(Some(&event), CGEventFlags::MaskControl);
        unsafe { on_event(ptr::null_mut(), CGEventType::KeyDown, raw_event, context) };
        assert_eq!(events.try_recv().unwrap(), Event::Ptt(true));
        unsafe { on_event(ptr::null_mut(), CGEventType::KeyUp, raw_event, context) };
        assert_eq!(events.try_recv().unwrap(), Event::Ptt(false));

        CGEvent::set_integer_value_field(Some(&event), CGEventField::KeyboardEventKeycode, 31);
        CGEvent::set_flags(Some(&event), CGEventFlags::MaskCommand | CGEventFlags::MaskShift);
        unsafe { on_event(ptr::null_mut(), CGEventType::KeyDown, raw_event, context) };
        assert_eq!(events.try_recv().unwrap(), Event::Overlay);
        CGEvent::set_integer_value_field(Some(&event), CGEventField::KeyboardEventAutorepeat, 1);
        unsafe { on_event(ptr::null_mut(), CGEventType::KeyDown, raw_event, context) };
        assert!(events.try_recv().is_err());

        CGEvent::set_flags(Some(&event), CGEventFlags::empty());
        CGEvent::set_integer_value_field(Some(&event), CGEventField::MouseEventButtonNumber, 3);
        unsafe { on_event(ptr::null_mut(), CGEventType::OtherMouseDown, raw_event, context) };
        assert_eq!(events.try_recv().unwrap(), Event::Mute);

        state.inner.ptt_active.store(true, Ordering::SeqCst);
        unsafe {
            on_event(
                ptr::null_mut(),
                CGEventType::TapDisabledByTimeout,
                ptr::null_mut(),
                context,
            )
        };
        assert_eq!(events.try_recv().unwrap(), Event::Ptt(false));
    }
}
