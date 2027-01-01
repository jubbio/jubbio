//! Avoid showing an overlay over a locked or disconnected desktop.
//! Do not assume an unlocked session when the operating system cannot answer.

#[cfg(windows)]
pub(super) fn unlocked() -> bool {
    use std::ffi::c_void;
    type Desktop = *mut c_void;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenInputDesktop(flags: u32, inherit: i32, access: u32) -> Desktop;
        fn GetUserObjectInformationW(
            object: Desktop,
            index: i32,
            info: *mut c_void,
            size: u32,
            needed: *mut u32,
        ) -> i32;
        fn CloseDesktop(desktop: Desktop) -> i32;
        fn GetForegroundWindow() -> *mut c_void;
    }
    let mut name = [0u16; 64];
    let mut needed = 0;
    // DESKTOP_READOBJECTS, UOI_NAME. A secure desktop (Winlogon/UAC) either
    // denies the read or does not have the normal interactive desktop name.
    unsafe {
        let desktop = OpenInputDesktop(0, 0, 1);
        if desktop.is_null() {
            return false;
        }
        let ok = GetUserObjectInformationW(
            desktop,
            2,
            name.as_mut_ptr().cast(),
            std::mem::size_of_val(&name) as u32,
            &mut needed,
        );
        CloseDesktop(desktop);
        ok != 0
            && !GetForegroundWindow().is_null()
            && name
                .iter()
                .copied()
                .take_while(|c| *c != 0)
                .eq("Default".encode_utf16())
    }
}

#[cfg(target_os = "linux")]
pub(super) fn unlocked() -> bool {
    use gtk::{
        gio,
        glib::{variant::ToVariant, Variant},
    };
    use std::collections::HashMap;
    let Ok(bus) = gio::bus_get_sync(gio::BusType::System, None::<&gio::Cancellable>) else {
        return false;
    };
    let Ok(props) = bus.call_sync(
        Some("org.freedesktop.login1"),
        "/org/freedesktop/login1/session/self",
        "org.freedesktop.DBus.Properties",
        "GetAll",
        Some(&("org.freedesktop.login1.Session",).to_variant()),
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        30,
        None::<&gio::Cancellable>,
    ) else {
        return false;
    };
    let Some((props,)) = props.get::<(HashMap<String, Variant>,)>() else {
        return false;
    };
    props.get("Active").and_then(Variant::get::<bool>) == Some(true)
        && props.get("LockedHint").and_then(Variant::get::<bool>) == Some(false)
}

#[cfg(target_os = "macos")]
pub(super) fn unlocked() -> bool {
    use std::ffi::{c_char, c_void};
    type CF = *const c_void;
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGSessionCopyCurrentDictionary() -> CF;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(object: CF);
        fn CFStringCreateWithCString(alloc: CF, text: *const c_char, encoding: u32) -> CF;
        fn CFDictionaryGetValue(dict: CF, key: CF) -> CF;
        static kCFBooleanTrue: CF;
    }
    unsafe {
        let session = CGSessionCopyCurrentDictionary();
        if session.is_null() {
            return false;
        }
        let read = |name: &std::ffi::CStr| -> Option<bool> {
            let key = CFStringCreateWithCString(std::ptr::null(), name.as_ptr(), 0x08000100);
            if key.is_null() {
                return None;
            }
            let value = CFDictionaryGetValue(session, key);
            CFRelease(key);
            (!value.is_null()).then_some(value == kCFBooleanTrue)
        };
        // The lock entry is absent on an unlocked console.
        let visible = read(c"kCGSSessionOnConsoleKey") == Some(true) && read(c"CGSSessionScreenIsLocked") != Some(true);
        CFRelease(session);
        visible
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub(super) fn unlocked() -> bool {
    false
}
