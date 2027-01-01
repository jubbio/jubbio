//! One terminal line per HTTP request: method, address, status and time. Query values, headers and bodies are never
//! printed, they can carry sessions, one-time grants and private messages.

use reqwest::blocking::{Client, Request, RequestBuilder, Response};
use std::time::Instant;

/// `JUBBIO_LOG_HTTP=1` (on) / `0` (off); unset, it is on in debug builds.
fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| match std::env::var("JUBBIO_LOG_HTTP") {
        Ok(value) => !matches!(value.trim().to_ascii_lowercase().as_str(), "0" | "false" | "off" | "no" | ""),
        Err(_) => cfg!(debug_assertions),
    })
}

/// The address without credentials or query values. Long path parts (tokens, grants) are cut.
fn address(url: &reqwest::Url) -> String {
    let mut text = format!("{}://{}", url.scheme(), url.host_str().unwrap_or(""));
    if let Some(port) = url.port() {
        text.push_str(&format!(":{port}"));
    }
    for part in url.path().split('/').skip(1) {
        text.push('/');
        if part.chars().count() > 40 {
            text.extend(part.chars().take(8));
            text.push('…');
        } else {
            text.push_str(part);
        }
    }
    let keys: Vec<_> = url.query_pairs().map(|(key, _)| format!("{key}=…")).collect();
    if !keys.is_empty() {
        text.push('?');
        text.push_str(&keys.join("&"));
    }
    text
}

pub fn execute(client: &Client, request: Request) -> reqwest::Result<Response> {
    if !enabled() {
        return client.execute(request);
    }
    let line = format!("{} {}", request.method(), address(request.url()));
    let started = Instant::now();
    let result = client.execute(request);
    let outcome = match &result {
        Ok(response) => response.status().as_u16().to_string(),
        Err(error) if error.is_timeout() => "timeout".into(),
        Err(error) if error.is_connect() => "no connection".into(),
        Err(_) => "failed".into(),
    };
    eprintln!("HTTP: {} {outcome} {line} {} ms", chrono::Local::now().format("%H:%M:%S%.3f"), started.elapsed().as_millis());
    result
}

pub trait LoggedSend {
    fn send_logged(self) -> reqwest::Result<Response>;
}

impl LoggedSend for RequestBuilder {
    fn send_logged(self) -> reqwest::Result<Response> {
        let (client, request) = self.build_split();
        execute(&client, request?)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn addresses_hide_secrets() {
        let secret = "a".repeat(64);
        let url = reqwest::Url::parse(&format!("http://me:pw@localhost:5000/api/v1/x/{secret}?token={secret}&page=2")).unwrap();
        assert_eq!(super::address(&url), "http://localhost:5000/api/v1/x/aaaaaaaa…?token=…&page=…");
    }
}
