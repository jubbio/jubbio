//! `jubbio://` links and the queue that carries them from the shell to the UI thread.
//!
//! The queue is a file because a second Windows process cannot call into the first one: it
//! appends a line, the running instance polls and removes it. macOS delivers URLs through
//! `Application::on_open_urls`; those are pushed into the same queue.

use crate::home::HomeView;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::Mutex;

static PENDING: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[derive(Debug, PartialEq, Eq)]
pub enum DeepLink {
    Invite(String),
    StickerPack(String),
    Template(String),
    /// `jubbio://checkout/success`: the web checkout finished.
    CheckoutSuccess,
    /// `jubbio://server/<id>`
    Server(String),
    Notification { account: i64, guild: Option<String>, channel: String, message: String },
    NotificationFriends(i64),
    /// `jubbio://app`: the home page.
    App,
    /// `jubbio://focus`: only bring the window forward; the open page stays.
    Focus,
    OAuth(OAuthLink),
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct OAuthLink {
    pub client_id: String,
    pub redirect_uri: Option<String>,
    pub scope: String,
    pub permissions: Option<String>,
    pub state: Option<String>,
    pub response_type: Option<String>,
    pub code_challenge: Option<String>,
    pub code_challenge_method: Option<String>,
}

fn parse_oauth(rest: &str) -> Option<OAuthLink> {
    let (path, query) = rest.split_once('?')?;
    if path.trim_end_matches('/') != "oauth2/authorize" || query.len() > 8_192 {
        return None;
    }
    let parameters = reqwest::Url::parse(&format!("https://jubbio.com/{rest}")).ok()?;
    let param = |key: &str| {
        parameters.query_pairs().find(|(name, _)| name == key)
            .map(|(_, value)| value.into_owned()).filter(|value| !value.is_empty())
    };
    let client_id = param("client_id")?;
    if !client_id.bytes().all(|byte| byte.is_ascii_digit()) || client_id.len() > 32 {
        return None;
    }
    let redirect_uri = param("redirect_uri");
    if redirect_uri.as_deref().is_some_and(|uri| web_callback(uri).is_none()) {
        return None;
    }
    let permissions = param("permissions");
    if permissions.as_ref().is_some_and(|value| value.parse::<u64>().is_err()) {
        return None;
    }
    Some(OAuthLink {
        client_id,
        redirect_uri,
        scope: param("scope").unwrap_or_default(),
        permissions,
        state: param("state"),
        response_type: param("response_type"),
        code_challenge: param("code_challenge"),
        code_challenge_method: param("code_challenge_method"),
    })
}

pub(crate) fn web_callback(value: &str) -> Option<reqwest::Url> {
    let url = reqwest::Url::parse(value).ok()?;
    (matches!(url.scheme(), "http" | "https") && url.host_str().is_some()
        && url.username().is_empty() && url.password().is_none()).then_some(url)
}

pub fn push(url: impl Into<String>) {
    PENDING.lock().unwrap().push(url.into());
}

pub fn drain() -> Vec<String> {
    std::mem::take(&mut *PENDING.lock().unwrap())
}

fn queue_file() -> Option<std::path::PathBuf> {
    Some(crate::platform::prefs_dir()?.join("pending-urls"))
}

// Lock a separate file so replacing or removing the queue never drops the shared lock.
fn queue_lock(path: &Path) -> io::Result<File> {
    OpenOptions::new().create(true).truncate(false).read(true).write(true)
        .open(path.with_extension("lock"))
}

fn append_link(path: &Path, url: &str) -> io::Result<()> {
    let lock = queue_lock(path)?;
    lock.lock()?;
    let mut queue = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(queue, "{url}")
}

fn take_queued_links(path: &Path) -> io::Result<Vec<String>> {
    let lock = queue_lock(path)?;
    if !matches!(lock.try_lock(), Ok(())) {
        // The UI will poll again. Never block it on a second process.
        return Ok(Vec::new());
    }
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    fs::remove_file(path)?;
    Ok(text.lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_owned).collect())
}

/// A second process appends its argument; the running one drains the file.
pub fn queue_for_running_instance(url: &str) {
    let Some(path) = queue_file() else { return };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if append_link(&path, url).is_err() {
        crate::diagnostics::record("Could not queue a link for the running instance");
    }
}

pub fn drain_file() {
    let Some(path) = queue_file() else { return };
    if !path.exists() {
        return;
    }
    if let Ok(links) = take_queued_links(&path) {
        PENDING.lock().unwrap().extend(links);
    }
}

/// Accepts `jubbio://invite/x`, `jubbio:///invite/x`, and `https://jubbio.com/invite/x`.
pub fn parse(url: &str) -> Option<DeepLink> {
    let url = url.trim();
    let native = url.starts_with("jubbio:");
    if !native && url.contains("/sticker-pack/") {
        return crate::chat::stickers::links::pack_link_token(url).map(DeepLink::StickerPack);
    }
    let rest = if let Some(rest) = url.strip_prefix("jubbio:") {
        rest.trim_start_matches('/')
    } else {
        let (scheme, after_host) = url.split_once("://")?;
        if !matches!(scheme, "https" | "http") {
            return None;
        }
        let (host, path) = after_host.split_once('/').unwrap_or((after_host, ""));
        if !host.eq_ignore_ascii_case("jubbio.com") && !host.eq_ignore_ascii_case("www.jubbio.com") {
            return None;
        }
        path
    };
    let path = rest.split(['?', '#']).next().unwrap_or(rest);
    let mut parts = path.split('/').filter(|part| !part.is_empty());
    let kind = parts.next()?;
    if native && matches!(kind, "notification" | "notification-friends") {
        use super::notifications::valid_id;
        let account = parts.next().filter(|id| valid_id(id))?.parse::<i64>().ok().filter(|id| *id > 0)?;
        if kind == "notification-friends" {
            return parts.next().is_none().then_some(DeepLink::NotificationFriends(account));
        }
        let guild = parts.next().filter(|id| valid_id(id))?;
        let channel = parts.next().filter(|id| valid_id(id) && *id != "0")?.to_owned();
        let message = parts.next().filter(|id| valid_id(id) && *id != "0")?.to_owned();
        return parts.next().is_none().then(|| DeepLink::Notification {
            account, guild: (guild != "0").then(|| guild.to_owned()), channel, message,
        });
    }
    if kind == "oauth2" {
        return parse_oauth(rest).map(DeepLink::OAuth);
    }
    if matches!(kind.to_ascii_lowercase().as_str(), "app" | "focus") && parts.next().is_none() {
        return Some(if kind.eq_ignore_ascii_case("focus") { DeepLink::Focus } else { DeepLink::App });
    }
    let code = parts
        .next()
        .map(str::to_owned)
        .or_else(|| query_code(rest))?;
    if code.is_empty() {
        return None;
    }
    match kind.to_ascii_lowercase().as_str() {
        "sticker-pack" if native && parts.next().is_none() =>
            crate::chat::stickers::links::pack_token(&code).map(DeepLink::StickerPack),
        "invite" => is_code(&code).then(|| DeepLink::Invite(code)),
        "template" => is_code(&code).then(|| DeepLink::Template(code)),
        "checkout" if code == "success" => Some(DeepLink::CheckoutSuccess),
        "server" => Some(DeepLink::Server(code)),
        _ => None,
    }
}

/// The same shape chat links are held to: `code` or `instance:code`, each 1-64 letters, digits, `_` or `-`.
/// The code is put into an API path, so nothing else (`/`, `.`, `?`, `%`) may get through.
fn is_code(code: &str) -> bool {
    let valid = |part: &str| {
        !part.is_empty() && part.len() <= 64 && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    };
    let mut parts = code.split(':');
    let first = parts.next().unwrap_or("");
    let second = parts.next();
    parts.next().is_none() && valid(first) && second.map_or(true, valid)
}

fn query_code(url: &str) -> Option<String> {
    let query = url.split_once('?')?.1.split('#').next()?;
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("code="))
        .map(|code| code.to_owned())
}

/// Runs the link against the loaded home view. Unknown routes are ignored on purpose.
pub fn apply(home: &mut HomeView, url: &str, cx: &mut gpui::Context<HomeView>) {
    match parse(url) {
        Some(DeepLink::Invite(code)) => home.open_invite_modal(code, cx),
        Some(DeepLink::StickerPack(token)) => home.open_shared_pack(token, cx),
        Some(DeepLink::Template(code)) => {
            home.open_create_server(cx);
            if let Some(state) = home.create_server.as_mut() {
                state.step = crate::create_server::CreateServerStep::Template;
                state.code.update(cx, |input, cx| input.set_text(&code, cx));
            }
            home.create_server_code_changed(code, cx);
            cx.notify();
        }
        Some(DeepLink::CheckoutSuccess) => home.nexus_checkout_success(cx),
        Some(DeepLink::Server(id)) => {
            if let Some(position) = home.data().and_then(|data| data.guilds.iter().position(|guild| guild.id == id)) {
                home.select_by_user(Some(position), cx);
            }
        }
        Some(DeepLink::App) => home.open_home(cx),
        Some(DeepLink::Focus) => crate::os::tray::restore_main_window(),
        Some(DeepLink::Notification { account, guild, channel, message }) => {
            if home.data().is_some_and(|data| data.me.id == account) {
                home.open_message_destination(guild, channel, Some(message), cx);
            }
        }
        Some(DeepLink::NotificationFriends(account)) => {
            if home.data().is_some_and(|data| data.me.id == account) {
                home.select_by_user(None, cx);
                home.friends_tab("pending", cx);
            }
        }
        Some(DeepLink::OAuth(link)) => home.open_link_oauth(link, cx),
        None => {}
    }
}

pub fn drain_and_apply(home: &mut HomeView, cx: &mut gpui::Context<HomeView>) -> bool {
    drain_file();
    let urls = drain();
    let mut changed = false;
    for url in &urls {
        let link = parse(url);
        if matches!(link, Some(DeepLink::Notification { .. } | DeepLink::NotificationFriends(_)))
            && !home.realtime.snapshot_ready && matches!(&home.load, crate::home::Load::Loading | crate::home::Load::Ready(_))
        {
            push(url.clone());
            continue;
        }
        if (matches!(link, Some(DeepLink::OAuth(_) | DeepLink::CheckoutSuccess | DeepLink::StickerPack(_))) && home.data().is_none())
            || (matches!(link, Some(DeepLink::OAuth(_))) && home.oauth_consent_open())
        {
            push(url.clone());
            continue;
        }
        let before = home.invite_modal.is_some() || home.create_server.is_some();
        apply(home, url, cx);
        changed |= !before || home.invite_modal.is_some() || home.create_server.is_some() || link.is_some();
    }
    changed
}

#[cfg(test)]
mod tests {
    #[test]
    fn queue_preserves_links_when_a_writer_overlaps_the_reader() {
        let dir = std::env::temp_dir().join(format!("jubbio-links-{:032x}", rand::random::<u128>()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pending-urls");
        let lock = super::queue_lock(&path).unwrap();
        lock.lock().unwrap();
        std::fs::write(&path, "jubbio://invite/first\n").unwrap();
        assert!(super::take_queued_links(&path).unwrap().is_empty());
        drop(lock);
        let writing = std::thread::spawn({
            let path = path.clone();
            move || {
                for i in 0..100 {
                    super::append_link(&path, &format!("jubbio://invite/{i}")).unwrap();
                }
            }
        });
        let mut links = Vec::new();
        while !writing.is_finished() {
            links.extend(super::take_queued_links(&path).unwrap());
            std::thread::yield_now();
        }
        writing.join().unwrap();
        links.extend(super::take_queued_links(&path).unwrap());
        let expected = std::iter::once("jubbio://invite/first".to_owned())
            .chain((0..100).map(|i| format!("jubbio://invite/{i}"))).collect::<Vec<_>>();
        assert_eq!(links, expected);
        std::fs::remove_dir_all(dir).unwrap();
    }

    use super::{parse, DeepLink};

    #[test]
    fn notification_links_carry_the_account_and_validate_the_message_target() {
        assert_eq!(parse("jubbio://notification/42/0/66/123"), Some(DeepLink::Notification {
            account: 42, guild: None, channel: "66".into(), message: "123".into(),
        }));
        assert_eq!(parse("jubbio://notification-friends/42"), Some(DeepLink::NotificationFriends(42)));
        assert!(parse("jubbio://notification/42/0/66/123/extra").is_none());
        assert!(parse("jubbio://notification/42/0/66/%22").is_none());
        assert!(parse("https://jubbio.com/notification/42/0/66/123").is_none());
    }

    #[test]
    fn invite_and_template_codes_must_be_plain() {
        assert_eq!(parse("jubbio://invite?code=../../users/me"), None);
        assert_eq!(parse("jubbio://invite?code=a/b"), None);
        assert_eq!(parse("jubbio://invite?code=abc%2F.."), None);
        assert_eq!(parse("jubbio://template?code=x?y=1"), None);
        assert_eq!(parse("jubbio://invite?code=1:abc_D-9"), Some(DeepLink::Invite("1:abc_D-9".into())));
        assert_eq!(parse("jubbio://invite?code=a:b:c"), None);
    }

    #[test]
    fn accepts_jubbio_and_web_links() {
        assert_eq!(parse("jubbio://invite/abc"), Some(DeepLink::Invite("abc".into())));
        assert_eq!(parse("jubbio:///template/xyz"), Some(DeepLink::Template("xyz".into())));
        assert_eq!(
            parse("https://jubbio.com/invite/abc?code=abc"),
            Some(DeepLink::Invite("abc".into()))
        );
        assert_eq!(parse("jubbio://settings/voice"), None);
        assert_eq!(parse("jubbio://checkout/success"), Some(DeepLink::CheckoutSuccess));
        assert_eq!(parse("jubbio://checkout/other"), None);
        assert_eq!(parse("jubbio://server/55"), Some(DeepLink::Server("55".into())));
        assert_eq!(parse("jubbio://app"), Some(DeepLink::App));
        assert_eq!(parse("jubbio://focus"), Some(DeepLink::Focus));
        assert_eq!(parse("https://example.com/invite/abc"), None);
    }

    #[test]
    fn query_code_is_the_fallback() {
        assert_eq!(parse("jubbio://invite?code=q1"), Some(DeepLink::Invite("q1".into())));
    }

    #[test]
    fn oauth_preserves_encoded_state_and_pkce_but_rejects_unsafe_callbacks() {
        let Some(DeepLink::OAuth(link)) = parse("jubbio://oauth2/authorize?client_id=42&scope=identify%20guilds&state=a%2Bb&redirect_uri=https%3A%2F%2Fexample.com%2Fcb&code_challenge=abc&code_challenge_method=S256") else {
            panic!("expected an OAuth deep link");
        };
        assert_eq!(link.scope, "identify guilds");
        assert_eq!(link.state.as_deref(), Some("a+b"));
        assert_eq!(link.redirect_uri.as_deref(), Some("https://example.com/cb"));
        assert_eq!(link.code_challenge_method.as_deref(), Some("S256"));
        assert!(parse("jubbio://oauth2/authorize?client_id=42&redirect_uri=javascript%3Aalert(1)").is_none());
        assert!(parse("https://evil.example/oauth2/authorize?client_id=42").is_none());
    }
}
