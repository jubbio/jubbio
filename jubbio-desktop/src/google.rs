//! Google sign-in over the system browser, same as the Electron build
//! (`google-oauth-start` in electron/main.cjs):
//! loopback HTTP server on 127.0.0.1 (random port) + PKCE (S256) + state check.

use base64::Engine;
use rand::distributions::Alphanumeric;
use rand::Rng;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use std::time::{Duration, Instant};

/// Same OAuth client id the Electron build uses (GoogleSignInButton.tsx).
pub const GOOGLE_CLIENT_ID: &str = "610591518773-8uft5h7qflg1748llood568pusluihqd.apps.googleusercontent.com";
const WAIT: Duration = Duration::from_secs(5 * 60);

pub struct Flow {
    pub redirect_uri: String,
    pub verifier: String,
    pub result: Receiver<Result<String, String>>,
}

fn random_token(len: usize) -> String {
    rand::thread_rng().sample_iter(&Alphanumeric).take(len).map(char::from).collect()
}

/// Starts the loopback server, opens the Google consent page in the default browser
/// and returns a receiver that yields the authorization code (or an error string).
pub fn start() -> Result<Flow, String> {
    start_cancellable(Arc::default())
}

pub fn start_cancellable(cancelled: Arc<AtomicBool>) -> Result<Flow, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}");

    let verifier = random_token(64);
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state = random_token(32);

    let auth_url = format!(
        "https://accounts.google.com/o/oauth2/v2/auth?client_id={}&redirect_uri={}&response_type=code&scope={}&access_type=offline&prompt=select_account&state={}&code_challenge={}&code_challenge_method=S256",
        enc(GOOGLE_CLIENT_ID),
        enc(&redirect_uri),
        enc("openid email profile"),
        enc(&state),
        enc(&challenge),
    );

    let (tx, rx) = mpsc::channel();
    if cancelled.load(Ordering::Relaxed) {
        return Err("cancelled".into());
    }
    open_in_browser(&auth_url)?;
    std::thread::spawn(move || {
        let result = wait_for_code(listener, &state, &cancelled);
        let _ = tx.send(result);
    });

    Ok(Flow { redirect_uri, verifier, result: rx })
}

fn wait_for_code(listener: TcpListener, state: &str, cancelled: &AtomicBool) -> Result<String, String> {
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let deadline = Instant::now() + WAIT;
    loop {
        if cancelled.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        if Instant::now() >= deadline {
            return Err("timeout".into());
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
                let request_deadline = deadline.min(Instant::now() + Duration::from_secs(1));
                let mut buf = [0u8; 4096];
                let mut used = 0;
                let line = loop {
                    let remaining = request_deadline.saturating_duration_since(Instant::now());
                    if cancelled.load(Ordering::Relaxed) || remaining.is_zero() || used == buf.len() ||
                        stream.set_read_timeout(Some(remaining)).is_err() {
                        break None;
                    }
                    match stream.read(&mut buf[used..]) {
                        Ok(0) | Err(_) => break None,
                        Ok(count) => used += count,
                    }
                    if let Some(end) = buf[..used].iter().position(|&byte| byte == b'\n') {
                        break std::str::from_utf8(&buf[..end]).ok();
                    }
                };
                if cancelled.load(Ordering::Relaxed) {
                    return Err("cancelled".into());
                }
                let mut words = line.unwrap_or_default().split_whitespace();
                let (Some("GET"), Some(target), Some("HTTP/1.0" | "HTTP/1.1")) =
                    (words.next(), words.next(), words.next()) else {
                    respond(&mut stream, 400, "Bad Request", None);
                    continue;
                };
                let (path, query) = target.split_once('?').unwrap_or((target, ""));
                if path != "/" && path != "/callback" {
                    respond(&mut stream, 404, "Not Found", None);
                    continue;
                }
                let params: Vec<(String, String)> = query
                    .split('&')
                    .filter_map(|kv| kv.split_once('='))
                    .map(|(k, v)| (k.to_string(), dec(v)))
                    .collect();
                let get = |k: &str| params.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
                if get("state").as_deref() != Some(state) {
                    respond(&mut stream, 400, "State mismatch", None);
                    continue;
                }
                let error = get("error").filter(|value| !value.is_empty());
                let code = get("code").filter(|value| !value.is_empty());
                if error.is_none() && code.is_none() {
                    respond(&mut stream, 400, "Missing code", None);
                    continue;
                }
                let status = if error.is_some() { "error" } else { "success" };
                respond(&mut stream, 302, "Found", Some(&format!("https://jubbio.com/auth/success?status={status}")));
                return match (error, code) {
                    (Some(e), _) => Err(e),
                    (None, Some(code)) => Ok(code),
                    _ => Err("missing code".into()),
                };
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

fn respond(stream: &mut std::net::TcpStream, code: u16, reason: &str, location: Option<&str>) {
    let mut head = format!("HTTP/1.1 {code} {reason}\r\nContent-Length: 0\r\nConnection: close\r\n");
    if let Some(loc) = location {
        head.push_str(&format!("Location: {loc}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
}

/// `rundll32 url.dll,FileProtocolHandler <url>` opens the URL without cmd's `&` parsing problems.
pub(crate) fn open_in_browser(url: &str) -> Result<(), String> {
    if !crate::platform::is_web_url(url) {
        return Err("not a web address".to_owned());
    }
    #[cfg(windows)]
    {
        std::process::Command::new(crate::platform::system_program("rundll32.exe"))
            .args(["url.dll,FileProtocolHandler", url])
            .spawn()
            .map(|_| ())
            .map_err(|e| crate::i18n::format("referrals.openFailed", &[("e", &(e).to_string())]))
    }
    #[cfg(not(windows))]
    {
        // `open` (macOS) / `xdg-open` (Linux); the address was checked above.
        crate::platform::open_url(url);
        Ok(())
    }
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{:02X}", b),
        })
        .collect()
}

fn dec(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}


#[cfg(test)]
mod callback_tests {
    use super::*;
    use std::net::{Shutdown, TcpStream};

    #[test]
    fn incomplete_callbacks_do_not_end_sign_in() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker = std::thread::spawn({
            let cancelled = cancelled.clone();
            move || wait_for_code(listener, "expected", &cancelled)
        });
        let send = |request: &str| {
            let mut stream = TcpStream::connect(addr).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            stream.write_all(request.as_bytes()).unwrap();
            stream.shutdown(Shutdown::Write).unwrap();
            let mut response = String::new();
            stream.read_to_string(&mut response).unwrap();
            response
        };
        assert!(send("").starts_with("HTTP/1.1 400"));
        assert!(send("GET /?code=ignored HTTP/1.1\r\n\r\n").starts_with("HTTP/1.1 400"));
        assert!(send("GET /?state=expected&code=accepted HTTP/1.1\r\n\r\n").starts_with("HTTP/1.1 302"));
        cancelled.store(true, Ordering::Relaxed);
        assert_eq!(worker.join().unwrap(), Ok("accepted".into()));
    }
}
