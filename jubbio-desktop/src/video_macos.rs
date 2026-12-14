//! macOS host: wry adds a child WebView as an NSView subview of the GPUI window, so no separate
//! window or thread is needed. The player's fullscreen button switches the GPUI window to native
//! fullscreen and then resizes the view to the new drawable area.
use super::{bounds, page, player_url, Frame};
use objc2::{define_class, msg_send, rc::Retained, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSResponder, NSView};
use objc2_core_graphics::CGMutablePath;
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::{CAShapeLayer, CATransaction};
use std::cell::RefCell;
use std::ptr::NonNull;
use wry::raw_window_handle::{
    AppKitWindowHandle, HandleError, HasWindowHandle, RawWindowHandle, WindowHandle,
};
use wry::{WebView, WebViewBuilder, WebViewExtMacOS};

pub(super) struct Parent(isize);

impl HasWindowHandle for Parent {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let view = NonNull::new(self.0 as *mut std::ffi::c_void).ok_or(HandleError::Unavailable)?;
        // the GPUI window outlives every view built for it
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::AppKit(AppKitWindowHandle::new(view))) })
    }
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = RefCell<Vec<NSRect>>]
    struct MediaClipView;

    impl MediaClipView {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            let parent = unsafe { self.superview() };
            let local = self.convertPoint_fromView(point, parent.as_deref());
            let inside = self.ivars().borrow().iter().any(|rect| {
                local.x >= rect.origin.x && local.x < rect.origin.x + rect.size.width
                    && local.y >= rect.origin.y && local.y < rect.origin.y + rect.size.height
            });
            if inside {
                unsafe { msg_send![super(self), hitTest: point] }
            } else {
                None
            }
        }
    }
);

pub(super) struct Surface(Retained<MediaClipView>);

impl Surface {
    pub(super) fn new(parent: isize) -> Self {
        let mtm = MainThreadMarker::new().expect("media host requires the AppKit main thread");
        let parent = unsafe { &*(parent as *const NSView) };
        let allocated = MediaClipView::alloc(mtm).set_ivars(RefCell::new(Vec::new()));
        let view: Retained<MediaClipView> = unsafe {
            msg_send![super(allocated), initWithFrame: NSRect::default()]
        };
        view.setWantsLayer(true);
        parent.addSubview(&view);
        Self(view)
    }

    pub(super) fn parent(&self) -> Parent {
        Parent(Retained::as_ptr(&self.0) as isize)
    }

    pub(super) fn layout(&self, rect: Frame, clip: Option<Frame>, cuts: &[Frame]) {
        let (x, y, width, height) = rect;
        let Some(parent) = (unsafe { self.0.superview() }) else { return };
        let y = if parent.isFlipped() { y } else { parent.bounds().size.height as f32 - y - height };
        self.0.setFrame(ns_rect(x, y, width, height));

        let visible = super::visible_media_rects((width, height), clip, cuts);
        let rects: Vec<_> = visible.into_iter()
            .map(|(x, y, w, h)| ns_rect(x, height - y - h, w, h))
            .collect();
        let layer = self.0.layer();
        if let Some(layer) = layer.as_ref() {
            CATransaction::begin();
            CATransaction::setDisableActions(true);
            if rects.as_slice() == [ns_rect(0.0, 0.0, width, height)] {
                unsafe { layer.setMask(None) };
            } else {
                let path = CGMutablePath::new();
                for rect in &rects {
                    unsafe { CGMutablePath::add_rect(Some(&path), std::ptr::null(), *rect) };
                }
                let mask = CAShapeLayer::new();
                mask.setFrame(ns_rect(0.0, 0.0, width, height));
                mask.setPath(Some(&path));
                unsafe { layer.setMask(Some(&mask)) };
            }
            CATransaction::commit();
        }
        let hidden = rects.is_empty();
        *self.0.ivars().borrow_mut() = rects;
        self.set_hidden(hidden);
    }

    pub(super) fn set_hidden(&self, hidden: bool) {
        if self.0.isHidden() == hidden {
            return;
        }
        if hidden {
            self.release_input(|| self.0.setHidden(true));
        } else {
            self.0.setHidden(false);
        }
    }

    fn release_input(&self, detach: impl FnOnce()) {
        let parent = unsafe { self.0.superview() };
        let window = self.0.window();
        detach();
        let (Some(parent), Some(window)) = (parent, window) else { return };

        // WKWebView can leave AppKit focused on a detached view, or on the window itself.
        // Keep a responder that still belongs to another visible surface.
        if window.firstResponder().as_deref().is_none_or(|responder| {
            std::ptr::eq::<NSResponder>(responder, &**window)
                || responder.downcast_ref::<NSView>().is_some_and(|view| {
                    view.isDescendantOf(&self.0) || view.window().is_none()
                })
        }) {
            let _ = window.makeFirstResponder(Some(&parent));
        }
        if !window.acceptsMouseMovedEvents() {
            window.setAcceptsMouseMovedEvents(true);
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        self.release_input(|| self.0.removeFromSuperview());
    }
}

fn ns_rect(x: f32, y: f32, width: f32, height: f32) -> NSRect {
    NSRect::new(NSPoint::new(x.into(), y.into()), NSSize::new(width.into(), height.into()))
}

pub(super) fn child_bounds(rect: Frame) -> wry::Rect {
    bounds((0.0, 0.0, rect.2, rect.3))
}

struct Chat {
    surface: Surface,
    view: WebView,
    url: String,
    rect: Frame,
}

struct Player {
    surface: Surface,
    view: WebView,
    parent: isize,
    source: String,
    rect: Frame,
    clip: Option<Frame>,
    cuts: Vec<Frame>,
    chat_cuts: Vec<Frame>,
    viewport: (f32, f32),
    fullscreen: bool,
    chat: Option<Chat>,
    last_chat: Option<(Frame, Frame)>,
}

impl Drop for Player {
    fn drop(&mut self) {
        // End WebKit's own fullscreen/PiP session before detaching the player from GPUI.
        let webview = self.view.webview();
        unsafe {
            webview.pauseAllMediaPlaybackWithCompletionHandler(None);
            webview.closeAllMediaPresentationsWithCompletionHandler(None);
        }
    }
}

thread_local! {
    static PLAYER: RefCell<Option<Player>> = const { RefCell::new(None) };
    static WATCH_PLAYER: RefCell<Option<Player>> = const { RefCell::new(None) };
    static FULLSCREEN_REQUEST: std::cell::Cell<i8> = const { std::cell::Cell::new(0) };
}

/// The player's fullscreen button asks GPUI to switch the whole window to native fullscreen.
pub(super) fn fullscreen_request() -> Option<bool> {
    FULLSCREEN_REQUEST.with(|request| match request.replace(0) {
        1 => Some(true),
        -1 => Some(false),
        _ => None,
    })
}

pub(super) fn place(
    parent: isize,
    source: &str,
    rect: Frame,
    clip: Option<Frame>,
    chat: Option<(Frame, Frame)>,
    viewport: (f32, f32),
    cuts: Vec<Frame>,
    chat_cuts: Vec<Frame>,
) {
    place_in(&PLAYER, parent, source, rect, clip, chat, viewport, cuts, chat_cuts);
}

pub(super) fn place_watch(parent: isize, source: &str, rect: Frame, clip: Option<Frame>, viewport: (f32, f32), cuts: Vec<Frame>) {
    place_in(&WATCH_PLAYER, parent, source, rect, clip, None, viewport, cuts, Vec::new());
}

fn place_in(
    player_slot: &'static std::thread::LocalKey<RefCell<Option<Player>>>,
    parent: isize,
    source: &str,
    rect: Frame,
    clip: Option<Frame>,
    chat: Option<(Frame, Frame)>,
    viewport: (f32, f32),
    cuts: Vec<Frame>,
    chat_cuts: Vec<Frame>,
) {
    if std::env::var_os("JUBBIO_TRACE_VIDEO").is_some() {
        eprintln!("video(mac): place rect={rect:?} viewport={viewport:?} source={source}");
    }
    player_slot.with(|slot| {
        let mut slot = slot.borrow_mut();
        if let Some(player) = slot.as_mut() {
            if player.source != source {
                if player.fullscreen {
                    player.fullscreen = false;
                }
                let _ = player.view.load_url(&player_url(source));
                player.source = source.to_owned();
            }
            player.viewport = viewport;
            player.last_chat = chat;
            player.rect = rect;
            player.clip = clip;
            player.cuts = cuts;
            player.chat_cuts = chat_cuts;
            layout_player(player);
            sync_chat(player, chat);
            return;
        }
        let surface = Surface::new(parent);
        surface.layout(rect, clip, &cuts);
        let built = WebViewBuilder::new()
            .with_focused(false)
            .with_permission_handler(crate::os::permissions::webview)
            .with_bounds(child_bounds(rect))
            .with_initialization_script_for_main_only(include_str!("../tools/stream-wheel.js"), false)
            .with_custom_protocol("embed".into(), |_id, request| page(&request))
            .with_ipc_handler(move |request: wry::http::Request<String>| {
                let message = request.into_body();
                player_slot.with(|slot| {
                    let mut slot = slot.borrow_mut();
                    let Some(player) = slot.as_mut() else { return };
                    if message == "dl" && !crate::stream_embed::StreamEmbed::is_source(&player.source) {
                        crate::download::start(&player.source, None);
                    } else if message == "fs:on" {
                        player.fullscreen = true;
                        FULLSCREEN_REQUEST.with(|request| request.set(1));
                        layout_player(player);
                        hide_chat(player);
                    } else if message == "fs:off" {
                        player.fullscreen = false;
                        FULLSCREEN_REQUEST.with(|request| request.set(-1));
                        layout_player(player);
                        let chat = player.last_chat;
                        sync_chat(player, chat);
                    } else if let Ok(event) = serde_json::from_str::<serde_json::Value>(&message) {
                        if event["type"] == "jubbio-feed-wheel"
                            && !player.fullscreen
                            && crate::stream_embed::StreamEmbed::is_source(&player.source)
                        {
                            if let Some(delta) = event["dy"].as_f64() {
                                super::stream_scroll::push(delta as f32);
                            }
                        }
                    }
                });
            })
            .with_url(&player_url(source))
            .build_as_child(&surface.parent());
        match built {
            Ok(view) => {
                *slot = Some(Player {
                    view,
                    surface,
                    parent,
                    source: source.to_owned(),
                    rect,
                    clip,
                    cuts,
                    chat_cuts,
                    viewport,
                    fullscreen: false,
                    chat: None,
                    last_chat: chat,
                });
                if let Some(player) = slot.as_mut() {
                    sync_chat(player, chat);
                }
            }
            Err(error) => eprintln!("video player (macOS): {error}"),
        }
    });
}

fn layout_player(player: &Player) {
    let (rect, clip, cuts) = if player.fullscreen {
        ((0.0, 0.0, player.viewport.0, player.viewport.1), None, &[][..])
    } else {
        (player.rect, player.clip, player.cuts.as_slice())
    };
    player.surface.layout(rect, clip, cuts);
    let _ = player.view.set_bounds(child_bounds(rect));
}

fn hide_chat(player: &mut Player) {
    if let Some(chat) = &player.chat {
        chat.surface.set_hidden(true);
    }
}

fn sync_chat(player: &mut Player, placement: Option<(Frame, Frame)>) {
    if player.fullscreen {
        hide_chat(player);
        return;
    }
    let url = crate::stream_embed::StreamEmbed::parse(&player.source).and_then(|stream| stream.chat_url());
    let Some((url, (rect, clip))) = url.zip(placement) else {
        player.chat = None;
        return;
    };
    if let Some(chat) = player.chat.as_mut() {
        if chat.url != url {
            let _ = chat.view.load_url(&url);
            chat.url = url;
        }
        chat.surface.layout(rect, Some(clip), &player.chat_cuts);
        if chat.rect != rect {
            let _ = chat.view.set_bounds(child_bounds(rect));
            chat.rect = rect;
        }
        return;
    }
    let surface = Surface::new(player.parent);
    surface.layout(rect, Some(clip), &player.chat_cuts);
    match WebViewBuilder::new()
        .with_focused(false)
        .with_permission_handler(crate::os::permissions::webview)
        .with_bounds(child_bounds(rect))
        .with_url(&url)
        .build_as_child(&surface.parent())
    {
        Ok(view) => {
            player.chat = Some(Chat {
                view,
                surface,
                url,
                rect,
            })
        }
        Err(error) => eprintln!("stream chat (macOS): {error}"),
    }
}

pub(super) fn hide() {
    // dropping the views ends playback; the next open builds new ones
    drop(PLAYER.with(|slot| slot.borrow_mut().take()));
}

pub(super) fn hide_watch() {
    drop(WATCH_PLAYER.with(|slot| slot.borrow_mut().take()));
}
