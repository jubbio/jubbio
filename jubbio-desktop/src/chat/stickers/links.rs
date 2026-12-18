use reqwest::Url;
use std::sync::OnceLock;

const WEB: &str = "https://jubbio.com";
const PATH: &str = "/sticker-pack/";

fn loopback(url: &Url) -> bool {
    matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

fn app_origin() -> &'static str {
    static ORIGIN: OnceLock<String> = OnceLock::new();
    ORIGIN.get_or_init(|| {
        let default = if Url::parse(&crate::api::base_url()).is_ok_and(|api| loopback(&api)) {
            "http://localhost:5173"
        } else {
            WEB
        };
        Url::parse(&crate::platform::env_endpoint("JUBBIO_APP_URL", default))
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
            .map(|url| url.origin().ascii_serialization())
            .unwrap_or_else(|| default.to_owned())
    })
}

pub(super) fn pack_url(token: &str) -> String {
    format!("{}{PATH}{token}", app_origin())
}
fn valid_token(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
pub(crate) fn pack_link_token(input: &str) -> Option<String> {
    let text = input.trim();
    if !text.contains(PATH) {
        return None;
    }
    let url = Url::parse(text).ok()?;
    if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let origin = url.origin().ascii_serialization();
    if origin != WEB
        && origin != "https://www.jubbio.com"
        && origin != app_origin()
        && !(loopback(&url) && Url::parse(app_origin()).is_ok_and(|base| loopback(&base)))
    {
        return None;
    }
    let raw = url.path().strip_prefix(PATH)?;
    let key = raw.strip_suffix('/').unwrap_or(raw);
    valid_token(key).then(|| key.to_owned())
}

pub(crate) fn pack_token(input: &str) -> Option<String> {
    let text = input.trim();
    if valid_token(text) {
        Some(text.into())
    } else {
        pack_link_token(text)
    }
}

pub(super) fn looks_like_link(text: &str) -> bool {
    let text = text.trim();
    text.contains("://") || text.contains(PATH) || text.starts_with("sticker-pack/") || text.starts_with("www.")
}

#[test]
fn pack_links_validate_the_origin_and_entire_token() {
    let key = "a".repeat(32);
    assert_eq!(pack_token(&pack_url(&key)), Some(key.clone()));
    assert_eq!(
        pack_link_token(&format!("{WEB}{PATH}{key}/?from=test")),
        Some(key.clone())
    );
    assert_eq!(pack_link_token(&key), None);
    assert!(pack_link_token(&format!("https://jubbio.com.test{PATH}{key}")).is_none());
    assert!(pack_link_token(&format!("{WEB}{PATH}{key}/other")).is_none());
}
