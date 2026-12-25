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

static PENDING: Mutex<Vec<DeepLink>> = Mutex::new(Vec::new());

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
    // Applications are issued 16 random bytes encoded as hex. Keep numeric links working too.
    let issued_id = client_id.len() == 32 && client_id.bytes().all(|byte| byte.is_ascii_hexdigit());
    let numeric_id = client_id.len() <= 32 && client_id.bytes().all(|byte| byte.is_ascii_digit());
    if !issued_id && !numeric_id {
        return None;
    }
    let redirect_uri = param("redirect_uri");
    if redirect_uri.as_deref().is_some_and(|uri| web_callback(uri).is_none()) {
        return None;
    }
    let scope = param("scope").unwrap_or_default();
    let permissions = match param("permissions") {
        Some(value) if value.starts_with('-') => {
            // Older portal URLs used JS signed bitwise OR for the slash-command bit.
            // Only recover combinations the generator could emit (admin always used "8").
            let signed = value.parse::<i32>().ok()?;
            let mask = u64::from(signed as u32);
            let allowed = crate::store_oauth::known_bot_permissions() & !0x8;
            if signed >= 0 || mask & !allowed != 0 || !scope.split_whitespace().any(|s| s == "bot") {
                return None;
            }
            Some(mask.to_string())
        }
        Some(value) => Some(value.parse::<u64>().ok()?.to_string()),
        None => None,
    };
    Some(OAuthLink {
        client_id,
        redirect_uri,
        scope,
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

pub fn push(url: impl AsRef<str>) {
    if let Some(link) = parse(url.as_ref()) {
        PENDING.lock().unwrap().push(link);
    }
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

fn drain_file() {
    let Some(path) = queue_file() else { return };
    if !path.exists() {
        return;
    }
    if let Ok(links) = take_queued_links(&path) {
        for url in links {
            push(url);
        }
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

fn apply(home: &mut HomeView, link: DeepLink, cx: &mut gpui::Context<HomeView>) {
    match link {
        DeepLink::Invite(code) => home.open_invite_modal(code, cx),
        DeepLink::StickerPack(token) => home.open_shared_pack(token, cx),
        DeepLink::Template(code) => {
            home.open_create_server(cx);
            if let Some(state) = home.create_server.as_mut() {
                state.step = crate::create_server::CreateServerStep::Template;
                state.code.update(cx, |input, cx| input.set_text(&code, cx));
            }
            home.create_server_code_changed(code, cx);
            cx.notify();
        }
        DeepLink::CheckoutSuccess => home.nexus_checkout_success(cx),
        DeepLink::Server(id) => {
            if let Some(position) = home.data().and_then(|data| data.guilds.iter().position(|guild| guild.id == id)) {
                home.select_by_user(Some(position), cx);
            }
        }
        DeepLink::App => home.open_home(cx),
        DeepLink::Focus => crate::os::tray::restore_main_window(),
        DeepLink::Notification { account, guild, channel, message } => {
            if home.data().is_some_and(|data| data.me.id == account) {
                home.open_message_destination(guild, channel, Some(message), cx);
            }
        }
        DeepLink::NotificationFriends(account) => {
            if home.data().is_some_and(|data| data.me.id == account) {
                home.select_by_user(None, cx);
                home.friends_tab("pending", cx);
            }
        }
        DeepLink::OAuth(link) => home.open_link_oauth(link, cx),
    }
}

pub fn drain_and_apply(home: &mut HomeView, cx: &mut gpui::Context<HomeView>) {
    drain_file();
    let links = std::mem::take(&mut *PENDING.lock().unwrap());
    if links.is_empty() {
        return;
    }
    let waiting = apply_pending(home, links, cx);
    if !waiting.is_empty() {
        PENDING.lock().unwrap().splice(..0, waiting);
    }
}

fn apply_pending(home: &mut HomeView, links: Vec<DeepLink>, cx: &mut gpui::Context<HomeView>) -> Vec<DeepLink> {
    // Load::Ready precedes gateway startup, which clears OAuth state. Wait until the
    // signed-in UI can actually render dialogs, including after an interactive login.
    let ready = home.data().is_some() && home.realtime.snapshot_ready && home.realtime.error.is_none();
    let mut waiting = Vec::new();
    for link in links {
        let defer = match &link {
            DeepLink::Focus => false,
            DeepLink::Notification { .. } | DeepLink::NotificationFriends(_) => {
                !home.realtime.snapshot_ready && matches!(home.load, crate::home::Load::Loading | crate::home::Load::Ready(_))
            }
            // The web gate tries automatically and can send the same link again on click.
            DeepLink::Invite(code) if home.invite_modal.as_ref().is_some_and(|state| state.code == *code) => continue,
            DeepLink::OAuth(request) if home.oauth_link_open(request) => continue,
            DeepLink::Template(code) if home.create_server.as_ref().is_some_and(|state| {
                state.step == crate::create_server::CreateServerStep::Template && state.code_text == *code
            }) => continue,
            DeepLink::Invite(_) | DeepLink::OAuth(_) | DeepLink::Template(_) => {
                !ready || home.invite_modal.is_some() || home.oauth_consent_open() || home.create_server.is_some()
            }
            DeepLink::App | DeepLink::CheckoutSuccess | DeepLink::StickerPack(_) | DeepLink::Server(_) => !ready,
        };
        if defer {
            waiting.push(link);
            continue;
        }
        apply(home, link, cx);
    }
    waiting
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

    use super::{apply_pending, parse, DeepLink, HomeView};
    use crate::home::Load;

    const BOT_URL: &str = "jubbio://oauth2/authorize?client_id=0123456789abcdef0123456789abcdef&response_type=code&scope=bot+applications.commands&permissions=2147485696";

    #[test]
    fn bot_link_accepts_issued_client_ids_and_preserves_the_request() {
        let Some(DeepLink::OAuth(link)) = parse(BOT_URL) else { panic!("missing bot consent") };
        assert_eq!(link.client_id, "0123456789abcdef0123456789abcdef");
        assert_eq!(link.scope, "bot applications.commands");
        assert_eq!(link.permissions.as_deref(), Some("2147485696"));
        assert_eq!(link.response_type.as_deref(), Some("code"));
        for invalid in ["", "abcd", "0123456789abcdef0123456789abcdeg", "0123456789abcdef0123456789abcdef0", "42%2F.."] {
            assert!(parse(&format!("jubbio://oauth2/authorize?client_id={invalid}&scope=bot")).is_none());
        }
    }

    #[test]
    fn only_recovers_legacy_signed_masks_for_known_bot_permissions() {
        let legacy = BOT_URL.replace("2147485696", "-2147481600");
        assert_eq!(parse(&legacy), parse(BOT_URL));
        assert!(parse(&legacy.replace("scope=bot", "scope=identify")).is_none());
        for invalid in ["-1", "-2147483640", "-2147483649", "-0", "invalid"] {
            assert!(parse(&BOT_URL.replace("2147485696", invalid)).is_none());
        }
    }

    #[gpui::test]
    fn browser_invite_after_login(cx: &mut gpui::TestAppContext) {
        check_browser_dialog(cx, "jubbio://invite/AbC-123");
    }

    #[gpui::test]
    fn browser_bot_consent_after_login(cx: &mut gpui::TestAppContext) {
        check_browser_dialog(cx, BOT_URL);
    }

    fn offline_account() -> Load {
        Load::Ready(crate::home::load_data(
            std::sync::Arc::new(crate::bench::OfflineSession),
            crate::app_api::CurrentUser { id: 1, ..Default::default() },
        ).unwrap())
    }

    fn check_browser_dialog(cx: &mut gpui::TestAppContext, url: &str) {
        use gpui::{px, size};
        cx.update(jubbio_ui::init);
        let (view, visual) = cx.add_window_view(|_, cx| HomeView::create(cx, false));
        view.update(visual, |home, cx| {
            let pending = apply_pending(home, vec![parse(url).unwrap()], cx);
            home.load = Load::SignedOut;
            let pending = apply_pending(home, pending, cx);
            home.load = offline_account();
            let pending = apply_pending(home, pending, cx);
            assert_eq!(pending, [parse(url).unwrap()]);
            assert!(home.invite_modal.is_none() && !home.oauth_consent_open());

            home.stop_gateway();
            home.realtime.snapshot_ready = true;
            assert!(apply_pending(home, pending, cx).is_empty());
            match parse(url).unwrap() {
                DeepLink::Invite(code) => assert_eq!(home.invite_modal.as_ref().unwrap().code, code),
                DeepLink::OAuth(link) => assert!(home.oauth_link_open(&link)),
                _ => unreachable!(),
            }
            // Clicking again must not queue a second copy behind the visible dialog.
            assert!(apply_pending(home, vec![parse(url).unwrap()], cx).is_empty());
        });
        visual.simulate_resize(size(px(1280.), px(800.)));
        assert!(visual.debug_bounds("dialog-card").is_some());
    }

    #[gpui::test]
    fn running_instance_opens_distinct_requests_in_order(cx: &mut gpui::TestAppContext) {
        use gpui::AppContext;
        cx.update(jubbio_ui::init);
        let view = cx.new(|cx| HomeView::create(cx, false));
        view.update(cx, |home, cx| {
            home.load = offline_account();
            home.realtime.snapshot_ready = true;
            let next = format!("{BOT_URL}&state=next");
            let links = [BOT_URL, &next, "jubbio://invite/abc", "jubbio://template/xyz"]
                .map(|url| parse(url).unwrap());
            let pending = apply_pending(home, links.into(), cx);
            assert_eq!(pending.len(), 3);
            let Some(DeepLink::OAuth(first)) = parse(BOT_URL) else { unreachable!() };
            assert!(home.oauth_link_open(&first));
            assert!(home.invite_modal.is_none() && home.create_server.is_none());

            home.dismiss_store_oauth(cx);
            let pending = apply_pending(home, pending, cx);
            let Some(DeepLink::OAuth(second)) = parse(&next) else { unreachable!() };
            assert!(home.oauth_link_open(&second));
            home.dismiss_store_oauth(cx);
            let pending = apply_pending(home, pending, cx);
            assert_eq!(home.invite_modal.as_ref().unwrap().code, "abc");
            home.close_invite_modal(cx);
            assert!(apply_pending(home, pending, cx).is_empty());
            assert_eq!(home.create_server.as_ref().unwrap().code_text, "xyz");
        });
    }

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
