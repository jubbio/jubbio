//! Linux host: GPUI's X11 handle is XCB (wry accepts only Xlib) and Wayland has no foreign child
//! surface, so the player lives in an undecorated GTK window on its own thread, laid over the video
//! area. Wayland ignores toplevel positioning, so there the source opens in the browser instead.
use super::{bounds, page, player_url, Frame};
use gtk::prelude::*;
use std::cell::RefCell;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::OnceLock;
use std::time::Duration;
use wry::{WebView, WebViewBuilder, WebViewBuilderExtUnix};

struct Chat {
    view: WebView,
    window: gtk::Window,
    url: String,
    rect: Frame,
    clip: Frame,
}

struct Player {
    view: WebView,
    window: gtk::Window,
    source: String,
    rect: Frame,
    fullscreen: bool,
    chat: Option<Chat>,
    clip: Option<Frame>,
    origin: (f32, f32),
    cuts: Vec<Frame>,
    chat_cuts: Vec<Frame>,
    last_chat: Option<(Frame, Frame)>,
}

thread_local! {
    static PLAYER: RefCell<Option<Player>> = const { RefCell::new(None) };
    static WATCH_PLAYER: RefCell<Option<Player>> = const { RefCell::new(None) };
    /// Source already handed to the browser on Wayland, so a repaint does not open it again.
    static OPENED: RefCell<Option<String>> = const { RefCell::new(None) };
}

enum Cmd {
    Show {
        watch: bool,
        source: String,
        rect: Frame,
        origin: (f32, f32),
        clip: Option<Frame>,
        chat: Option<(Frame, Frame)>,
        cuts: Vec<Frame>,
        chat_cuts: Vec<Frame>,
    },
    Hide,
    HideWatch,
    App(super::app_host::AppCmd),
    Audio(super::audio::Command),
}

static COMMANDS: OnceLock<Sender<Cmd>> = OnceLock::new();

fn host() -> &'static Sender<Cmd> {
    COMMANDS.get_or_init(|| {
        let (sender, receiver) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("video-view".into())
            .spawn(move || run_host(receiver));
        if let Err(error) = spawned {
            eprintln!("video player: could not start the GTK thread: {error}");
        }
        sender
    })
}

pub(super) fn place(
    source: &str,
    rect: Frame,
    origin: (f32, f32),
    clip: Option<Frame>,
    chat: Option<(Frame, Frame)>,
    wayland: bool,
    cuts: Vec<Frame>,
    chat_cuts: Vec<Frame>,
) {
    if wayland {
        let first = OPENED.with(|opened| {
            let mut opened = opened.borrow_mut();
            if opened.as_deref() == Some(source) {
                false
            } else {
                *opened = Some(source.to_owned());
                true
            }
        });
        if first {
            let target = crate::stream_embed::StreamEmbed::parse(source)
                .and_then(|stream| stream.watch_url())
                .unwrap_or_else(|| source.to_owned());
            crate::platform::open_url(&target);
        }
        return;
    }
    let _ = host().send(Cmd::Show {
        watch: false,
        source: source.to_owned(),
        rect,
        origin,
        clip,
        chat,
        cuts,
        chat_cuts,
    });
}

pub(super) fn place_watch(source: &str, rect: Frame, origin: (f32, f32), clip: Option<Frame>, cuts: Vec<Frame>) {
    let _ = host().send(Cmd::Show {
        watch: true, source: source.to_owned(), rect, origin, clip, chat: None, cuts, chat_cuts: Vec::new(),
    });
}

pub(super) fn hide_watch() {
    if let Some(sender) = COMMANDS.get() {
        let _ = sender.send(Cmd::HideWatch);
    }
}

/// A command of the app channel view, run on the GTK thread of this host.
pub(super) fn send_app(command: super::app_host::AppCmd) {
    let _ = host().send(Cmd::App(command));
}

/// The sound of voice messages. Closing must not start the GTK thread.
pub(super) fn send_audio(command: super::audio::Command) {
    if !matches!(command, super::audio::Command::Close) || COMMANDS.get().is_some() {
        let _ = host().send(Cmd::Audio(command));
    }
}

pub(super) fn close_app() {
    if let Some(sender) = COMMANDS.get() {
        let _ = sender.send(Cmd::App(super::app_host::AppCmd::Close));
    }
}

pub(super) fn hide() {
    OPENED.with(|opened| *opened.borrow_mut() = None);
    if let Some(sender) = COMMANDS.get() {
        let _ = sender.send(Cmd::Hide);
    }
}

fn run_host(commands: Receiver<Cmd>) {
    if gtk::init().is_err() {
        eprintln!("video player: GTK could not be initialised");
        return;
    }
    loop {
        while gtk::events_pending() {
            gtk::main_iteration_do(false);
        }
        match commands.recv_timeout(Duration::from_millis(4)) {
            Ok(Cmd::Show { watch, source, rect, origin, clip, chat, cuts, chat_cuts }) => {
                apply(if watch { &WATCH_PLAYER } else { &PLAYER }, &source, rect, origin, clip, chat, cuts, chat_cuts);
            }
            Ok(Cmd::Hide) => hide_now(&PLAYER),
            Ok(Cmd::HideWatch) => hide_now(&WATCH_PLAYER),
            Ok(Cmd::App(command)) => super::app_host::linux::run(command),
            Ok(Cmd::Audio(command)) => super::audio::apply(command),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

pub(super) fn host_window(accepts_focus: bool) -> (gtk::Window, gtk::Box) {
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_decorated(false);
    window.set_resizable(false);
    window.set_skip_taskbar_hint(true);
    window.set_keep_above(true);
    window.set_accept_focus(accepts_focus);
    // A Box lets wry pack the view expandable, so it follows every window resize (Fixed only
    // keeps a requested size and would undo a direct allocation on the next resize).
    let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
    window.add(&container);
    (window, container)
}

/// Visible part of `rect` and the offset of that part inside `rect`.
fn visible(rect: Frame, clip: Option<Frame>) -> (f32, f32, f32, f32) {
    match clip {
        Some((x, y, width, height)) if width > 0.0 && height > 0.0 => (rect.0 + x, rect.1 + y, width, height),
        _ => rect,
    }
}

pub(super) fn position(window: &gtk::Window, origin: (f32, f32), rect: Frame) {
    window.move_(
        (origin.0 + rect.0).round() as i32,
        (origin.1 + rect.1).round() as i32,
    );
    window.resize(rect.2.round().max(1.0) as i32, rect.3.round().max(1.0) as i32);
}

fn layout(player: &mut Player, origin: (f32, f32)) {
    if player.clip.is_some_and(|(_, _, width, height)| width <= 0.0 || height <= 0.0) {
        player.window.hide();
        return;
    }
    let area = visible(player.rect, player.clip);
    player.window.show_all();
    position(&player.window, origin, area);
    shape(&player.window, player.rect, area, &player.cuts);
}

fn layout_chat(chat: &mut Chat, origin: (f32, f32), cuts: &[Frame]) {
    let area = visible(chat.rect, Some(chat.clip));
    chat.window.show_all();
    position(&chat.window, origin, area);
    shape(&chat.window, chat.rect, area, cuts);
}

pub(super) fn shape(window: &gtk::Window, rect: Frame, area: Frame, cuts: &[Frame]) {
    let region = (!cuts.is_empty()).then(|| {
        let region = gtk::cairo::Region::create_rectangle(&gtk::cairo::RectangleInt::new(
            0, 0, area.2.round().max(1.0) as i32, area.3.round().max(1.0) as i32,
        ));
        for &(x, y, width, height) in cuts {
            let x = x + (rect.0 - area.0);
            let y = y + (rect.1 - area.1);
            let left = x.floor() as i32;
            let top = y.floor() as i32;
            let _ = region.subtract_rectangle(&gtk::cairo::RectangleInt::new(
                left, top, (x + width).ceil() as i32 - left, (y + height).ceil() as i32 - top,
            ));
        }
        region
    });
    window.shape_combine_region(region.as_ref());
    window.input_shape_combine_region(region.as_ref());
}

fn apply(
    player_slot: &'static std::thread::LocalKey<RefCell<Option<Player>>>,
    source: &str,
    rect: Frame,
    origin: (f32, f32),
    clip: Option<Frame>,
    chat: Option<(Frame, Frame)>,
    cuts: Vec<Frame>,
    chat_cuts: Vec<Frame>,
) {
    if std::env::var_os("JUBBIO_TRACE_VIDEO").is_some() {
        eprintln!("video(linux): place rect={rect:?} origin={origin:?} clip={clip:?} source={source}");
    }
    player_slot.with(|slot| {
        let mut slot = slot.borrow_mut();
        if let Some(player) = slot.as_mut() {
            if player.source != source {
                let _ = player.view.load_url(&player_url(source));
                player.source = source.to_owned();
                player.fullscreen = false;
            }
            player.origin = origin;
            player.last_chat = chat;
            player.rect = rect;
            player.clip = clip;
            player.cuts = cuts;
            player.chat_cuts = chat_cuts;
            if !player.fullscreen {
                layout(player, origin);
                sync_chat(player, origin, chat);
            }
            return;
        }
        let (window, container) = host_window(false);
        let built = WebViewBuilder::new()
            .with_permission_handler(crate::os::permissions::webview)
            .with_bounds(bounds((0.0, 0.0, rect.2, rect.3)))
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
                        shape(&player.window, player.rect, player.rect, &[]);
                        let monitor = monitor_geometry(&player.window);
                        player.window.resize(monitor.width(), monitor.height());
                        player.window.move_(monitor.x(), monitor.y());
                        if let Some(chat) = &player.chat {
                            chat.window.hide();
                        }
                    } else if message == "fs:off" {
                        player.fullscreen = false;
                        let origin = player.origin;
                        layout(player, origin);
                        let chat = player.last_chat;
                        sync_chat(player, origin, chat);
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
            .build_gtk(&container);
        match built {
            Ok(view) => {
                let mut player = Player {
                    view,
                    window,
                    source: source.to_owned(),
                    rect,
                    fullscreen: false,
                    chat: None,
                    clip,
                    origin,
                    cuts,
                    chat_cuts,
                    last_chat: chat,
                };
                layout(&mut player, origin);
                sync_chat(&mut player, origin, chat);
                *slot = Some(player);
            }
            Err(error) => {
                window.close();
                eprintln!("video player (Linux): {error}");
            }
        }
    });
}

fn monitor_geometry(window: &gtk::Window) -> gtk::gdk::Rectangle {
    let display = window.display();
    window
        .window()
        .and_then(|surface| display.monitor_at_window(&surface))
        .or_else(|| display.primary_monitor())
        .map(|monitor| monitor.geometry())
        .unwrap_or_else(|| gtk::gdk::Rectangle::new(0, 0, 1280, 720))
}

fn sync_chat(player: &mut Player, origin: (f32, f32), placement: Option<(Frame, Frame)>) {
    if player.fullscreen {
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
        chat.rect = rect;
        chat.clip = clip;
        layout_chat(chat, origin, &player.chat_cuts);
        return;
    }
    let (window, container) = host_window(true);
    match WebViewBuilder::new()
        .with_permission_handler(crate::os::permissions::webview)
        .with_bounds(bounds((0.0, 0.0, rect.2, rect.3)))
        .with_url(&url)
        .build_gtk(&container)
    {
        Ok(view) => {
            let mut chat = Chat {
                view,
                window,
                url,
                rect,
                clip,
            };
            layout_chat(&mut chat, origin, &player.chat_cuts);
            player.chat = Some(chat);
        }
        Err(error) => {
            window.close();
            eprintln!("stream chat (Linux): {error}");
        }
    }
}

fn hide_now(player_slot: &'static std::thread::LocalKey<RefCell<Option<Player>>>) {
    player_slot.with(|slot| {
        if let Some(player) = slot.borrow_mut().take() {
            if let Some(chat) = &player.chat {
                chat.window.close();
            }
            player.window.close();
        }
    });
}
