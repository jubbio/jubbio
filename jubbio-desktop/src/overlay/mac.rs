//! macOS: always on top, on every Space (also over a fullscreen game) and, while it is only looked at, clicks pass through.
use block2::RcBlock;
use gpui::{AsyncWindowContext, Modifiers, WeakEntity};
use objc2::{rc::Retained, runtime::AnyObject};
use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSView, NSWindowCollectionBehavior};
use std::ptr::{self, NonNull};

use crate::home::HomeView;

/// The main view owns this monitor. AppKit only sends it events delivered to Jubbio.
pub(super) struct ShortcutMonitor(Retained<AnyObject>);

impl ShortcutMonitor {
    pub(super) fn install(window: AsyncWindowContext, home: WeakEntity<HomeView>) -> Option<Self> {
        let handler = RcBlock::new(move |event: NonNull<NSEvent>| {
            let input = unsafe { event.as_ref() };
            let flags = input.modifierFlags();
            let modifiers = Modifiers {
                control: flags.contains(NSEventModifierFlags::Control),
                alt: flags.contains(NSEventModifierFlags::Option),
                shift: flags.contains(NSEventModifierFlags::Shift),
                platform: flags.contains(NSEventModifierFlags::Command),
                function: flags.contains(NSEventModifierFlags::Function),
            };
            let mut app = window.clone();
            let handled = app.update(|_, app| {
                home.update(app, |home, cx| {
                    if input.r#type() == NSEventType::FlagsChanged {
                        home.overlay_capture_modifiers(modifiers, cx);
                        return false;
                    }
                    let code = crate::os::global_hook::mac_key_code(input.keyCode());
                    let repeated = input.isARepeat();
                    home.overlay_record_shortcut(code, modifiers, repeated, cx)
                        || home.overlay_local_shortcut(code, modifiers, repeated, cx)
                }).unwrap_or(false)
            }).unwrap_or(false);
            if handled { ptr::null_mut() } else { event.as_ptr() }
        });
        // AppKit copies the block and calls it on the main thread before dispatching the event.
        unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown | NSEventMask::FlagsChanged, &handler) }.map(Self)
    }
}

impl Drop for ShortcutMonitor {
    fn drop(&mut self) {
        // Only the token returned by addLocalMonitor is stored here.
        unsafe { NSEvent::removeMonitor(&self.0) };
    }
}

/// `ns_view` is the content view of the GPUI window. Runs on the main thread (inside a GPUI update).
pub fn style(ns_view: *mut std::ffi::c_void, passive: bool) {
    let Some(view) = (unsafe { (ns_view as *const NSView).as_ref() }) else { return };
    let Some(window) = view.window() else { return };
    // NSPopUpMenuWindowLevel: above the game's own window, like Electron's 'pop-up-menu' level
    window.setLevel(101);
    window.setIgnoresMouseEvents(passive);
    window.setAcceptsMouseMovedEvents(!passive);
    window.setHasShadow(false);
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary,
    );
    window.orderFrontRegardless();
}
