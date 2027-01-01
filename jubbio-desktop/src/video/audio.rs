//! Sound of the chat's voice messages. GPUI draws the player (`chat/message_tools/media.rs`); this module only
//! plays: a WebView that is never shown decodes whatever the web client can and reports its position.
use super::{page, player_url};
use crate::audio_player::BARS;
use async_channel::{Receiver, Sender};
use gpui::Window;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use wry::{WebView, WebViewBuilder};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    Ready,
    Playing,
    Waiting,
    Paused,
    Ended,
    Failed,
    /// Only the position, the length or the waveform changed.
    Time,
    /// The chat left the screen: the sound stopped.
    Closed,
}

#[derive(Clone, Debug)]
pub(crate) struct Report {
    pub event: Event,
    pub at: f32,
    /// Seconds; 0 while unknown.
    pub length: f32,
    pub bars: Option<[f32; BARS]>,
}

type Listener = Option<(u64, Sender<Report>)>;
#[cfg(not(test))]
static LISTENER: Mutex<Listener> = Mutex::new(None);
// every test has a window of its own on its own thread
#[cfg(test)]
thread_local! { static LISTENER: &'static Mutex<Listener> = Box::leak(Box::new(Mutex::new(None))); }
static NEXT: AtomicU64 = AtomicU64::new(1);
thread_local! {
    /// A chat holding the player was drawn in this frame.
    static KEPT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn listener() -> std::sync::MutexGuard<'static, Listener> {
    #[cfg(test)]
    let lock = LISTENER.with(|lock| *lock);
    #[cfg(not(test))]
    let lock = &LISTENER;
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn parse(body: &str) -> Option<(u64, Report)> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let seconds = |key: &str| value[key].as_f64().filter(|v| v.is_finite() && *v >= 0.).unwrap_or(0.) as f32;
    let event = match value["event"].as_str()? {
        "ready" => Event::Ready,
        "playing" => Event::Playing,
        "waiting" => Event::Waiting,
        "paused" => Event::Paused,
        "ended" => Event::Ended,
        "failed" => Event::Failed,
        "time" => Event::Time,
        _ => return None,
    };
    let bars = value["bars"].as_array().filter(|bars| bars.len() == BARS).map(|bars| {
        std::array::from_fn(|at| bars[at].as_f64().unwrap_or(0.2).clamp(0., 1.) as f32)
    });
    Some((value["audio"].as_u64()?, Report { event, at: seconds("at"), length: seconds("length"), bars }))
}

#[cfg(test)]
static PROBE: Mutex<Option<Sender<(u64, Report)>>> = Mutex::new(None);

fn receive(body: &str) {
    let Some((id, report)) = parse(body) else { return };
    #[cfg(test)]
    if let Some(probe) = PROBE.lock().unwrap().as_ref() {
        let _ = probe.try_send((id, report.clone()));
    }
    // a report of the previous file can still arrive after the next one was opened
    if let Some((current, sender)) = listener().as_ref() {
        if *current == id {
            let _ = sender.try_send(report);
        }
    }
}

/// The page that plays `source` (`<id>:<https url>`).
pub(super) fn html(source: &str) -> Option<String> {
    let (id, url) = source.split_once(':')?;
    let id = id.parse::<u64>().ok()?;
    if !url.starts_with("https://") {
        return None;
    }
    let url = serde_json::to_string(url).ok()?.replace('<', "\\u003c");
    Some(include_str!("../../tools/audio-engine.html").replace("__ID__", &id.to_string()).replace("__SRC__", &url))
}

/// Starts `url` and ends what played before. Without a real window nothing plays.
pub(crate) fn open(window: Option<&Window>, url: &str) -> (u64, Receiver<Report>) {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let (sender, receiver) = async_channel::unbounded();
    let Some(owner) = window.and_then(owner) else {
        close();
        *listener() = Some((id, sender));
        return (id, receiver);
    };
    *listener() = Some((id, sender));
    run(Command::Open(owner, format!("audio-engine:{id}:{url}")));
    (id, receiver)
}

pub(crate) fn play(id: u64) {
    eval(id, "play()".into());
}
pub(crate) fn pause(id: u64) {
    eval(id, "pause()".into());
}
/// `part` is 0 to 1 of the length.
pub(crate) fn seek(id: u64, part: f32) {
    eval(id, format!("seek({:.5})", part.clamp(0., 1.)));
}
fn eval(id: u64, call: String) {
    if listener().as_ref().is_some_and(|(current, _)| *current == id) {
        run(Command::Eval(format!("window.__audio&&window.__audio.{call}")));
    }
}

pub(crate) fn close() {
    if let Some((_, sender)) = listener().take() {
        let _ = sender.try_send(Report { event: Event::Closed, at: 0., length: 0., bars: None });
        run(Command::Close);
    }
}

/// Called while the chat with the player is drawn.
pub(crate) fn keep() {
    KEPT.with(|kept| kept.set(true));
}

/// End of a frame: a chat that is not on screen any more does not go on talking.
pub(super) fn finish_frame() {
    if !KEPT.with(|kept| kept.replace(false)) {
        close();
    }
}

pub(super) enum Command {
    /// Native owner of the view and the page source.
    Open(isize, String),
    Eval(String),
    Close,
}

fn owner(window: &Window) -> Option<isize> {
    use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        RawWindowHandle::AppKit(handle) => Some(handle.ns_view.as_ptr() as isize),
        // the GTK host needs no parent
        RawWindowHandle::Xcb(_) | RawWindowHandle::Xlib(_) | RawWindowHandle::Wayland(_) => Some(0),
        _ => None,
    }
}

fn run(command: Command) {
    #[cfg(windows)]
    {
        // closing must not start the host thread
        if !matches!(command, Command::Close) || super::COMMANDS.get().is_some() {
            let _ = super::host().send(super::Cmd::Audio(command));
        }
    }
    #[cfg(target_os = "macos")]
    apply(command);
    #[cfg(all(unix, not(target_os = "macos")))]
    super::linux::send_audio(command);
}

/// The view and the native object it lives in, in drop order.
struct Engine {
    view: WebView,
    _host: Host,
}

#[cfg(windows)]
struct Host(isize);
#[cfg(windows)]
impl Drop for Host {
    fn drop(&mut self) {
        super::destroy_popup(self.0);
    }
}
#[cfg(target_os = "macos")]
type Host = super::macos::Surface;
#[cfg(all(unix, not(target_os = "macos")))]
struct Host(gtk::Window);
#[cfg(all(unix, not(target_os = "macos")))]
impl Drop for Host {
    fn drop(&mut self) {
        gtk::prelude::GtkWindowExt::close(&self.0);
    }
}

thread_local! {
    static ENGINE: std::cell::RefCell<Option<Engine>> = const { std::cell::RefCell::new(None) };
}

/// Runs on the thread the views live on.
pub(super) fn apply(command: Command) {
    ENGINE.with(|slot| {
        let mut slot = slot.borrow_mut();
        match command {
            Command::Open(owner, source) => {
                let url = player_url(&source);
                if let Some(engine) = slot.as_ref() {
                    if engine.view.load_url(&url).is_ok() {
                        return;
                    }
                }
                *slot = None;
                *slot = build(owner, &url);
                if slot.is_none() {
                    fail();
                }
            }
            Command::Eval(script) => {
                if let Some(engine) = slot.as_ref() {
                    let _ = engine.view.evaluate_script(&script);
                }
            }
            Command::Close => *slot = None,
        }
    });
}

fn fail() {
    if let Some((_, sender)) = listener().as_ref() {
        let _ = sender.try_send(Report { event: Event::Failed, at: 0., length: 0., bars: None });
    }
}

fn build(owner: isize, url: &str) -> Option<Engine> {
    let builder = WebViewBuilder::new()
        // the window around it is hidden, not the page: Chromium starts no media in a page that was never visible
        .with_visible(true)
        .with_focused(false)
        .with_autoplay(true)
        .with_permission_handler(crate::os::permissions::webview)
        .with_bounds(super::bounds((0., 0., 1., 1.)))
        .with_custom_protocol("embed".into(), |_id, request| page(&request))
        .with_ipc_handler(|request: wry::http::Request<String>| receive(request.body()))
        .with_url(url);
    #[cfg(windows)]
    let built = {
        use wry::WebViewBuilderExtWindows;
        let popup = super::create_popup(owner, (0., 0., 1., 1.), None, super::Corners::Square, false)?;
        let host = Host(popup);
        builder.with_https_scheme(true).build_as_child(&super::Hwnd(popup)).map(|view| Engine { view, _host: host })
    };
    #[cfg(target_os = "macos")]
    let built = {
        let host = super::macos::Surface::new(owner);
        host.set_hidden(true);
        builder.build_as_child(&host.parent()).map(|view| Engine { view, _host: host })
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let built = {
        use wry::WebViewBuilderExtUnix;
        let _ = owner;
        let (window, container) = super::linux::host_window(false);
        let host = Host(window);
        builder.build_gtk(&container).map(|view| Engine { view, _host: host })
    };
    built.inspect_err(|error| eprintln!("voice message: {error}")).ok()
}

#[cfg(test)]
pub(crate) fn report_for_test(event: Event, at: f32, length: f32) {
    if let Some((_, sender)) = listener().as_ref() {
        let _ = sender.try_send(Report { event, at, length, bars: None });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_carry_the_position_and_reject_odd_values() {
        let (id, report) = parse(r#"{"audio":7,"event":"playing","at":1.5,"length":4}"#).unwrap();
        assert_eq!((id, report.event, report.at, report.length), (7, Event::Playing, 1.5, 4.));
        assert!(report.bars.is_none());
        assert_eq!(parse(r#"{"audio":7,"event":"time","at":-3,"length":null}"#).unwrap().1.at, 0.);
        assert!(parse(r#"{"audio":7,"event":"other"}"#).is_none());
        assert!(parse("dl").is_none());
        let bars = serde_json::json!({"audio":1,"event":"time","bars":vec![3.0; BARS]}).to_string();
        assert_eq!(parse(&bars).unwrap().1.bars, Some([1.; BARS]));
        assert!(parse(r#"{"audio":1,"event":"time","bars":[1]}"#).unwrap().1.bars.is_none());
    }

    /// Plays three seconds of silence in the real, hidden view: `cargo test ... -- --ignored`.
    #[cfg(windows)]
    #[test]
    #[ignore = "needs WebView2"]
    fn the_hidden_engine_plays_pauses_seeks_and_opens_another_file() {
        let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data".to_vec();
        let data = 8000 * 2 * 3u32;
        wav.extend(data.to_le_bytes());
        wav.resize(wav.len() + data as usize, 0);
        wav[4..8].copy_from_slice(&(data + 36).to_le_bytes());
        let path = std::env::temp_dir().join(format!("jubbio-voice-engine-{}.wav", std::process::id()));
        std::fs::write(&path, wav).unwrap();
        let local = crate::video::local_video_source(&path);
        let url = format!("https://{}/{}", crate::video::HOST, local.strip_prefix("local-video:").unwrap());
        // the listener of a test belongs to its thread, the view to another: read the reports from the page's side
        let (sender, reports) = async_channel::unbounded();
        *PROBE.lock().unwrap() = Some(sender);
        let wait = |id: u64, event: Event| {
            let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
            while std::time::Instant::now() < end {
                match reports.try_recv() {
                    Ok((from, report)) => {
                        eprintln!("{from}: {:?} {:.2}/{:.2}", report.event, report.at, report.length);
                        if from == id && report.event == event {
                            return report;
                        }
                    }
                    Err(_) => std::thread::sleep(std::time::Duration::from_millis(5)),
                }
            }
            panic!("no {event:?} from {id}");
        };
        let call = |call: &str| run(Command::Eval(format!("window.__audio&&window.__audio.{call}")));
        let started = std::time::Instant::now();
        run(Command::Open(0, format!("audio-engine:1:{url}")));
        let playing = wait(1, Event::Playing);
        eprintln!("first sound after {:?}", started.elapsed());
        assert!((playing.length - 3.).abs() < 0.1, "{playing:?}");
        let moved = (0..40).map(|_| wait(1, Event::Time)).any(|report| report.at > 0.3);
        assert!(moved, "the position moves on while hidden");
        call("pause()");
        wait(1, Event::Paused);
        call("seek(0.9)");
        assert!((wait(1, Event::Time).at - 2.7).abs() < 0.1);
        call("play()");
        wait(1, Event::Playing);
        wait(1, Event::Ended);
        let again = std::time::Instant::now();
        run(Command::Open(0, format!("audio-engine:2:{url}")));
        wait(2, Event::Playing);
        eprintln!("next file after {:?}", again.elapsed());
        run(Command::Close);
        std::thread::sleep(std::time::Duration::from_millis(300));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn the_engine_page_only_takes_https_files() {
        let page = html("12:https://cdn.example/</script>.ogg").unwrap();
        assert!(page.contains("ID = 12") && page.contains(r"\u003c/script>"));
        assert!(!page.contains("__SRC__"));
        assert!(html("12:file:///c:/a.ogg").is_none());
        assert!(html("x:https://cdn.example/a.ogg").is_none());
    }
}
