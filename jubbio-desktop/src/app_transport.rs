//! `services/apps/transport.ts`, `AppTransport` of kind `'channel'`: the event socket of an app channel. It subscribes
//! with the launch ticket, keeps the connection alive (heartbeat, ticket renewal, reconnect with backoff) and reports
//! `document_changed`, `rooms_changed`, `status` and `clock` to the channel view, which forwards them to the app.
//! The room transport (commands, snapshots, deltas) is the app's own: it runs inside the iframe.
use crate::video::app_host::{emit, Event};
use serde_json::{json, Value};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tungstenite::client::IntoClientRequest;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Error, Message, WebSocket};

/// The ticket and endpoint of the next connection, or the error code of the failed launch.
pub(crate) type Credentials = Result<(String, String), String>;

/// What the view keeps of a running transport.
pub(crate) struct Handle {
    stop: Arc<AtomicBool>,
    credentials: Sender<Credentials>,
}

impl Handle {
    /// Answers a `NeedCredentials` event.
    pub(crate) fn credentials(&self, credentials: Credentials) {
        let _ = self.credentials.send(credentials);
    }

    pub(crate) fn dispose(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.dispose();
    }
}

/// `start()`: connects on a thread of its own.
pub(crate) fn start(session: u64) -> Handle {
    let stop = Arc::new(AtomicBool::new(false));
    let (credentials, answers) = std::sync::mpsc::channel();
    let flag = stop.clone();
    let _ = std::thread::Builder::new().name("app-transport".into()).spawn(move || run(session, flag, answers));
    Handle { stop, credentials }
}

const FATAL: [&str; 5] = ["PERMISSION_DENIED", "UNAUTHENTICATED", "NOT_FOUND", "ROOM_EXPIRED", "VERSION_CONFLICT"];

fn status(session: u64, value: &str) {
    emit(Event::Channel { session, name: "status".into(), data: json!(value) });
}

fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64() * 1000.0)
}

/// Waits for the view to deliver the credentials of a fresh launch.
fn credentials(session: u64, stop: &AtomicBool, answers: &Receiver<Credentials>) -> Option<Credentials> {
    while answers.try_recv().is_ok() {} // an answer of an earlier request is stale
    emit(Event::NeedCredentials(session));
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline && !stop.load(Ordering::Relaxed) {
        match answers.recv_timeout(Duration::from_millis(100)) {
            Ok(answer) => return Some(answer),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
    None
}

fn connect(endpoint: &str, timeout: Duration) -> Result<WebSocket<MaybeTlsStream<TcpStream>>, String> {
    let url = reqwest::Url::parse(endpoint).map_err(|error| error.to_string())?;
    if !url.username().is_empty() || url.password().is_some() || url.query().is_some() || url.fragment().is_some() || !matches!(url.scheme(), "ws" | "wss") {
        return Err("Invalid app transport".into());
    }
    let request = endpoint.into_client_request().map_err(|error| error.to_string())?;
    let deadline = Instant::now() + timeout;
    let host = url.host_str().ok_or("Missing app transport host")?.trim_matches(['[', ']']);
    let port = url.port_or_known_default().ok_or("Missing app transport port")?;
    let addrs: Vec<_> = (host, port).to_socket_addrs().map_err(|error| error.to_string())?.collect();
    let stream = crate::gateway::connect_first(&addrs, deadline).ok_or("App transport TCP connection failed")?;
    let handshake_timeout = deadline.saturating_duration_since(Instant::now());
    if handshake_timeout.is_zero() {
        return Err("App transport connection timed out".into());
    }
    stream.set_nodelay(true).map_err(|error| error.to_string())?;
    stream.set_read_timeout(Some(handshake_timeout)).map_err(|error| error.to_string())?;
    stream.set_write_timeout(Some(handshake_timeout)).map_err(|error| error.to_string())?;
    let (mut socket, _) = tungstenite::client_tls_with_config(request, stream, None, None)
        .map_err(|error| error.to_string())?;
    let stream = match socket.get_mut() {
        MaybeTlsStream::Plain(stream) => stream,
        MaybeTlsStream::Rustls(stream) => &mut stream.sock,
        _ => return Err("Unsupported app transport".into()),
    };
    stream.set_read_timeout(Some(Duration::from_millis(100))).map_err(|error| error.to_string())?;
    Ok(socket)
}

fn send(socket: &mut WebSocket<MaybeTlsStream<TcpStream>>, value: Value) -> bool {
    socket.send(Message::text(value.to_string())).is_ok()
}

enum Ended {
    Reconnect,
    Dispose,
}

fn run(session: u64, stop: Arc<AtomicBool>, answers: Receiver<Credentials>) {
    let mut attempt: u32 = 0;
    while !stop.load(Ordering::Relaxed) {
        status(session, "connecting");
        let (endpoint, ticket) = match credentials(session, &stop, &answers) {
            Some(Ok(credentials)) => credentials,
            Some(Err(code)) if FATAL.contains(&code.as_str()) => {
                status(session, "disconnected");
                return;
            }
            _ => {
                status(session, "disconnected");
                backoff(&stop, &mut attempt, false);
                continue;
            }
        };
        match connection(session, &stop, &answers, &endpoint, &ticket, &mut attempt) {
            Ended::Dispose => {
                status(session, "disconnected");
                return;
            }
            Ended::Reconnect => {
                status(session, "disconnected");
                backoff(&stop, &mut attempt, true);
            }
        }
    }
}

/// `Math.min(15000, 500 * 2 ** Math.min(attempt++, 5))` (+ up to 250 ms of jitter after a closed socket).
fn backoff(stop: &AtomicBool, attempt: &mut u32, jitter: bool) {
    let base = 15_000u64.min(500 * 2u64.pow((*attempt).min(5)));
    *attempt += 1;
    let extra = if jitter { rand::random::<u64>() % 250 } else { 0 };
    let until = Instant::now() + Duration::from_millis(base + extra);
    while Instant::now() < until && !stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn connection(
    session: u64,
    stop: &AtomicBool,
    answers: &Receiver<Credentials>,
    endpoint: &str,
    ticket: &str,
    attempt: &mut u32,
) -> Ended {
    let Ok(mut socket) = connect(endpoint, Duration::from_secs(5)) else { return Ended::Reconnect };
    let joined = Instant::now();
    let mut ready = false;
    let mut last_message = Instant::now();
    let mut last_heartbeat = Instant::now();
    let mut renew_at: Option<Instant> = None;
    let mut samples: Vec<(f64, f64)> = Vec::new(); // (round trip, offset)
    if !send(&mut socket, json!({ "v": 1, "type": "subscribe", "ticket": ticket, "encoding": "msgpack" })) {
        return Ended::Reconnect;
    }
    loop {
        if stop.load(Ordering::Relaxed) {
            let _ = socket.close(None);
            return Ended::Dispose;
        }
        if !ready && joined.elapsed() > Duration::from_secs(10) {
            let _ = socket.close(None); // 'App join timed out'
            return Ended::Reconnect;
        }
        if ready {
            if last_heartbeat.elapsed() >= Duration::from_secs(10) {
                if last_message.elapsed() > Duration::from_secs(30) {
                    let _ = socket.close(None);
                    return Ended::Reconnect;
                }
                last_heartbeat = Instant::now();
                if !send(&mut socket, json!({ "v": 1, "type": "heartbeat", "clientSentAt": now_ms().round() })) {
                    return Ended::Reconnect;
                }
            }
            if renew_at.is_some_and(|at| Instant::now() >= at) {
                match credentials(session, stop, answers) {
                    Some(Ok((_, ticket))) => {
                        if !send(&mut socket, json!({ "v": 1, "type": "renew", "ticket": ticket })) {
                            return Ended::Reconnect;
                        }
                        renew_at = Some(Instant::now() + Duration::from_secs(30));
                    }
                    _ => return Ended::Reconnect,
                }
            }
        }
        let message = match socket.read() {
            Ok(message) => message,
            Err(Error::Io(error)) if matches!(error.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
            Err(_) => return Ended::Reconnect,
        };
        let data: Value = match &message {
            Message::Text(text) if text.len() <= 65_536 => {
                crate::gateway::ws_log("app", text.as_ref());
                match serde_json::from_str(text) {
                    Ok(value) => value,
                    Err(_) => return Ended::Reconnect,
                }
            }
            Message::Binary(bytes) if bytes.len() <= 65_536 => match rmp_serde::from_slice::<Value>(bytes) {
                Ok(value) => {
                    crate::gateway::ws_log("app", &value.to_string());
                    value
                }
                Err(_) => {
                    crate::gateway::ws_log("app", &format!("(binary frame of {} bytes that is not MessagePack)", bytes.len()));
                    return Ended::Reconnect;
                }
            },
            Message::Text(_) | Message::Binary(_) => {
                crate::gateway::ws_log("app", "(message over 64 KiB, the connection is renewed)");
                return Ended::Reconnect; // 1009
            }
            Message::Ping(_) => {
                crate::gateway::ws_log("app", "(ping)");
                let _ = socket.flush();
                continue;
            }
            Message::Close(_) => {
                crate::gateway::ws_log("app", "(close)");
                return Ended::Reconnect;
            }
            other => {
                crate::gateway::ws_log("app", &format!("(other message: {other:?})"));
                continue;
            }
        };
        let Some(kind) = data["type"].as_str().filter(|_| data["v"] == 1 && data.is_object()) else {
            return Ended::Dispose; // 'Invalid app protocol'
        };
        let has_request = data["requestId"].as_str().is_some_and(|id| !id.is_empty());
        if kind == "error" && !has_request && FATAL.iter().chain(["ROOM_FULL"].iter()).any(|code| data["code"] == *code) {
            return Ended::Dispose;
        }
        last_message = Instant::now();
        if kind == "snapshot" || kind == "subscribed" {
            if !ready {
                ready = true;
                last_heartbeat = Instant::now();
                let _ = send(&mut socket, json!({ "v": 1, "type": "heartbeat", "clientSentAt": now_ms().round() }));
            }
            *attempt = 0;
            status(session, "connected");
            renew_at.get_or_insert_with(|| Instant::now() + Duration::from_secs(30));
        }
        if kind == "heartbeat_ack" {
            let clock = &data["data"];
            if let (Some(sent), Some(server)) = (clock["clientSentAt"].as_f64(), clock["serverTime"].as_f64()) {
                let rtt = now_ms() - sent;
                if (0.0..=30_000.0).contains(&rtt) {
                    samples.push((rtt, server - (now_ms() + sent) / 2.0));
                    let keep = samples.len().saturating_sub(10);
                    samples.drain(..keep);
                    if let Some(best) = samples.iter().copied().reduce(|a, b| if a.0 <= b.0 { a } else { b }) {
                        emit(Event::Channel { session, name: "clock".into(), data: json!({ "offsetMs": best.1, "roundTripMs": best.0 }) });
                    }
                }
            }
        }
        if !matches!(kind, "heartbeat_ack" | "command_result") {
            emit(Event::Channel { session, name: kind.to_owned(), data: data["data"].clone() });
        }
    }
}


#[cfg(test)]
mod connect_tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn app_event_socket_does_not_wait_forever_for_handshake() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("ws://{}/events", listener.local_addr().unwrap());
        let (release, receive) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let (_stream, _) = listener.accept().unwrap();
            let _ = receive.recv_timeout(Duration::from_secs(3));
        });
        let start = Instant::now();
        let result = connect(&endpoint, Duration::from_millis(200));
        let elapsed = start.elapsed();
        let _ = release.send(());
        server.join().unwrap();
        assert!(result.is_err());
        assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
    }
}
