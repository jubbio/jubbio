//! macOS: always on top, on every Space (also over a fullscreen game) and, while it is only looked at, clicks pass through.
use objc2_app_kit::{NSView, NSWindowCollectionBehavior};

/// `ns_view` is the content view of the GPUI window. Runs on the main thread (inside a GPUI update).
pub fn style(ns_view: *mut std::ffi::c_void, passive: bool) {
    let Some(view) = (unsafe { (ns_view as *const NSView).as_ref() }) else { return };
    let Some(window) = view.window() else { return };
    // NSPopUpMenuWindowLevel: above the game's own window, like Electron's 'pop-up-menu' level
    window.setLevel(101);
    window.setIgnoresMouseEvents(passive);
    window.setHasShadow(false);
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary,
    );
}
