//! WKWebView has no public pointer-lock delegate. Capture only relative motion
//! delivered to this foreground room, for the lifetime of its current lock.
use super::{AppView, APP};
use block2::RcBlock;
use objc2::{rc::Retained, runtime::AnyObject};
use objc2_app_kit::{NSCursor, NSEvent, NSEventMask, NSEventType, NSWindow, NSWindowDidResignKeyNotification};
use objc2_core_graphics::{CGAssociateMouseAndMouseCursorPosition, CGError};
use objc2_foundation::{NSNotification, NSNotificationCenter};
use std::ptr::{self, NonNull};
use wry::WebViewExtMacOS;

pub(super) struct Capture {
    token: u32,
    monitor: Retained<AnyObject>,
    observer: Retained<AnyObject>,
    pending: (f64, f64),
    sending: bool,
}

impl Capture {
    fn start(window: &NSWindow, session: u64, token: u32) -> Option<Self> {
        if !window.isKeyWindow() {
            return None;
        }
        let number = window.windowNumber();
        let handler = RcBlock::new(move |event: NonNull<NSEvent>| {
            // AppKit keeps the event alive for this local monitor callback.
            let input = unsafe { event.as_ref() };
            if input.windowNumber() != number {
                return event.as_ptr();
            }
            match input.r#type() {
                NSEventType::KeyDown if input.keyCode() != 53 => return event.as_ptr(),
                // Escape and secondary click always restore the cursor, even if JS stalls.
                NSEventType::KeyDown | NSEventType::RightMouseDown => set_room_pointer(session, 0),
                _ => motion(session, token, Some((input.deltaX(), input.deltaY()))),
            }
            ptr::null_mut()
        });
        let mask = NSEventMask::MouseMoved
            | NSEventMask::LeftMouseDragged
            | NSEventMask::OtherMouseDragged
            | NSEventMask::KeyDown
            | NSEventMask::RightMouseDown;
        // Both handlers are installed on AppKit's main thread and owned by this capture.
        let monitor = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &handler) }?;
        if CGAssociateMouseAndMouseCursorPosition(false) != CGError::Success {
            unsafe { NSEvent::removeMonitor(&monitor) };
            return None;
        }
        let lost = RcBlock::new(move |_: NonNull<NSNotification>| set_room_pointer(session, 0));
        let observer = unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                Some(NSWindowDidResignKeyNotification),
                Some(window),
                None,
                &lost,
            )
        };
        window.setAcceptsMouseMovedEvents(true);
        NSCursor::hide();
        Some(Self {
            token,
            monitor,
            observer: observer.into(),
            pending: (0., 0.),
            sending: false,
        })
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = CGAssociateMouseAndMouseCursorPosition(true);
        NSCursor::unhide();
        // Remove exactly the tokens installed by start, including on view destruction.
        unsafe {
            NSEvent::removeMonitor(&self.monitor);
            NSNotificationCenter::defaultCenter().removeObserver(&self.observer);
        }
    }
}

impl AppView {
    pub(super) fn release_pointer(&mut self) {
        if let Some(capture) = self.pointer.take() {
            let token = capture.token;
            drop(capture);
            let _ = self
                .view
                .evaluate_script(&format!("window.roomPointerState?.({token},false)"));
        }
    }
}

// Only called for the local social origin after the host has checked the session.
pub(crate) fn set_room_pointer(session: u64, token: u32) {
    APP.with(|slot| {
        let Ok(mut slot) = slot.try_borrow_mut() else { return };
        let Some(app) = slot.as_mut().filter(|app| app.session == session) else {
            return;
        };
        app.release_pointer();
        if token == 0 {
            return;
        }
        if app.visible {
            let view = app.view.webview();
            if let Some(window) = view.window().filter(|_| !view.isHiddenOrHasHiddenAncestor()) {
                app.pointer = Capture::start(&window, session, token);
            }
        }
        let locked = app.pointer.is_some();
        let _ = app
            .view
            .evaluate_script(&format!("window.roomPointerState?.({token},{locked})"));
    });
}

// One evaluation at a time. Accumulate deltas while WebKit is busy, never queue
// individual events or forward them through the voice/network message loop.
fn motion(session: u64, token: u32, delta: Option<(f64, f64)>) {
    APP.with(|slot| {
        let Ok(mut slot) = slot.try_borrow_mut() else { return };
        let Some(app) = slot.as_mut().filter(|app| app.session == session) else {
            return;
        };
        let Some(capture) = app.pointer.as_mut().filter(|p| p.token == token) else {
            return;
        };
        if let Some((x, y)) = delta {
            if !x.is_finite() || !y.is_finite() {
                return;
            }
            capture.pending.0 += x;
            capture.pending.1 += y;
            if capture.sending {
                return;
            }
        }
        let (x, y) = std::mem::take(&mut capture.pending);
        capture.sending = x != 0. || y != 0.;
        if !capture.sending {
            return;
        }
        let script = format!("window.roomPointerMove?.({token},{x},{y})");
        if app
            .view
            .evaluate_script_with_callback(&script, move |_| motion(session, token, None))
            .is_err()
        {
            app.release_pointer();
        }
    });
}
