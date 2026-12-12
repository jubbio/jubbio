use super::FrameTransport;
use serde_json::Value;
use socket2::{SockRef, TcpKeepalive};
use std::io::ErrorKind;
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;
use tungstenite::client::IntoClientRequest;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{client_tls_with_config, Error, Message, WebSocket};

/// OS link availability, not an internet probe. Failure to query is unknown/online;
/// an up link can still lack a route, which the regular reconnect policy handles.
pub(super) fn network_online(url: &str) -> bool {
    if reqwest::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .is_some_and(|host| matches!(host.as_str(), "localhost" | "127.0.0.1" | "[::1]" | "::1"))
    {
        return true;
    }
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::NetworkManagement::{
            IpHelper::{FreeMibTable, GetIfTable2, IF_TYPE_SOFTWARE_LOOPBACK},
            Ndis::IfOperStatusUp,
        };
        let mut table = std::ptr::null_mut();
        if GetIfTable2(&mut table) != 0 || table.is_null() {
            return true;
        }
        let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
        let online = rows
            .iter()
            .any(|row| row.Type != IF_TYPE_SOFTWARE_LOOPBACK && row.OperStatus == IfOperStatusUp);
        FreeMibTable(table.cast());
        online
    }
    #[cfg(not(windows))]
    {
        use std::net::UdpSocket;
        // A UDP connect sends nothing; it only asks the OS for the route the gateway would use.
        // Resolution failures are unknown (keep trying); a resolved address with no route is offline.
        let Some(url) = reqwest::Url::parse(url).ok() else {
            return true;
        };
        let (Some(host), Some(port)) = (url.host_str(), url.port_or_known_default()) else {
            return true;
        };
        let Ok(addrs) = (host, port).to_socket_addrs() else {
            return true;
        };
        addrs.into_iter().any(|addr| {
            let bind = if addr.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
            UdpSocket::bind(bind)
                .and_then(|socket| socket.connect(addr))
                .is_ok()
        })
    }
}

pub(super) struct Transport {
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
    close_code: Option<u16>,
}

/// Connects to every resolved address in parallel and returns the first socket that opens.
pub(crate) fn connect_first(addrs: &[std::net::SocketAddr], deadline: std::time::Instant) -> Option<TcpStream> {
    let (sender, receiver) = std::sync::mpsc::channel();
    for addr in addrs {
        let sender = sender.clone();
        let addr = *addr;
        // Each attempt is bounded by its own timeout; the caller's deadline picks the winner.
        std::thread::spawn(move || {
            let _ = sender.send(TcpStream::connect_timeout(&addr, Duration::from_secs(10)));
        });
    }
    drop(sender);
    loop {
        let left = deadline.checked_duration_since(std::time::Instant::now())?;
        match receiver.recv_timeout(left) {
            Ok(Ok(stream)) => return Some(stream),
            Ok(Err(_)) => continue,
            Err(_) => return None,
        }
    }
}

impl Transport {
    pub(super) fn connect(url: &str) -> Result<Box<dyn FrameTransport>, String> {
        let request = url.into_client_request().map_err(|e| e.to_string())?;
        let host = request.uri().host().ok_or("Missing gateway host")?;
        let port = request.uri().port_u16().unwrap_or_else(|| {
            if request.uri().scheme_str() == Some("wss") {
                443
            } else {
                80
            }
        });
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let addrs: Vec<std::net::SocketAddr> = (host.trim_matches(['[', ']']), port)
            .to_socket_addrs()
            .map_err(|e| e.to_string())?
            .collect();
        if addrs.is_empty() {
            return Err("Gateway host did not resolve".into());
        }
        // Happy-eyeballs: a machine with a broken IPv6 route stalls on the AAAA answers Cloudflare
        // lists first, and the serial `connect_timeout` loop burned the budget there (the web socket
        // is a browser, which races the addresses). Race them and take the first that opens.
        let stream = connect_first(&addrs, deadline).ok_or("Gateway TCP connection failed")?;
        stream.set_nodelay(true).map_err(|e| e.to_string())?;
        let keepalive = TcpKeepalive::new()
            .with_time(Duration::from_secs(60))
            .with_interval(Duration::from_secs(15));
        let _ = SockRef::from(&stream).set_tcp_keepalive(&keepalive);
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .map_err(|e| e.to_string())?;
        stream
            .set_write_timeout(Some(Duration::from_secs(5)))
            .map_err(|e| e.to_string())?;
        let config = tungstenite::protocol::WebSocketConfig::default()
            .max_message_size(Some(32 * 1024 * 1024))
            .max_frame_size(Some(32 * 1024 * 1024));
        let (mut socket, _) = client_tls_with_config(request, stream, Some(config), None)
            .map_err(|_| "Gateway WebSocket handshake failed")?;
        let stream = match socket.get_mut() {
            MaybeTlsStream::Plain(stream) => stream,
            MaybeTlsStream::Rustls(stream) => &mut stream.sock,
            _ => return Err("Unsupported gateway transport".into()),
        };
        stream
            .set_read_timeout(Some(Duration::from_millis(100)))
            .map_err(|e| e.to_string())?;
        Ok(Box::new(Self {
            socket,
            close_code: None,
        }))
    }
}

impl FrameTransport for Transport {
    fn send_text(&mut self, text: &str) -> Result<(), String> {
        let value: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let bytes = rmp_serde::to_vec(&value).map_err(|e| e.to_string())?;
        self.socket
            .send(Message::Binary(bytes.into()))
            .map_err(|e| e.to_string())
    }

    fn recv_text(&mut self) -> Result<Option<String>, String> {
        match self.socket.read() {
            Ok(Message::Binary(bytes)) => match rmp_serde::from_slice::<Value>(&bytes) {
                Ok(value) => {
                    let text = value.to_string();
                    super::ws_log("gateway", &text);
                    Ok(Some(text))
                }
                Err(e) => {
                    super::ws_log("gateway", &format!("(binary frame of {} bytes that is not MessagePack: {e})", bytes.len()));
                    Err(format!("Invalid gateway MessagePack frame: {e}"))
                }
            },
            Ok(Message::Text(text)) => {
                super::ws_log("gateway", text.as_ref());
                Ok(Some(text.to_string()))
            }
            Ok(Message::Close(frame)) => {
                self.close_code = frame.map(|frame| frame.code.into());
                super::ws_log("gateway", &format!("(close, code {:?})", self.close_code));
                let _ = self.socket.flush();
                Err("Gateway closed the socket".into())
            }
            Ok(Message::Ping(_)) => {
                super::ws_log("gateway", "(ping)");
                self.socket.flush().map(|_| None).map_err(|e| e.to_string())
            }
            Ok(other) => {
                super::ws_log("gateway", &format!("(other message: {other:?})"));
                Ok(None)
            }
            Err(Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn close_code(&self) -> Option<u16> {
        self.close_code
    }

    fn close(&mut self) {
        let _ = self.socket.close(None);
    }
}
