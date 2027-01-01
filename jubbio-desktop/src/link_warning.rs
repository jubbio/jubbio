//! The "you're about to leave this site" warning dialog shown before any link click opens an
//! external URL (`components/app/LinkDialog.tsx` via `components/shared/ConfirmDialog.tsx`,
//! `jubbio-native/ui/profile_modal.slint` `ProfileLinkDialog`).
//!
//! Pack and invite links open an in-app preview. Other external links set
//! `HomeView::pending_external_url` instead of calling `cx.open_url`, and "Open" opens it while
//! "Cancel" / the backdrop / the X close dismiss it.
//!
//! Visual target is Slint/React's default ConfirmDialog: a plain 440px card, an accent icon tile,
//! title + "opens in a new tab" subtitle, the confirm question with the URL in blue mono, and the
//! Cancel / Open footer. All strings reuse the shared React `linkDialog.*` catalog keys.
use crate::home::HomeView;
use crate::ui::ConfirmDialog;
use gpui::{prelude::*, AnyElement, Context};

impl HomeView {
    /// Queue an external URL for confirmation: opens the leave-site warning dialog. Called by link
    /// click handlers in place of `cx.open_url`.
    pub fn confirm_external_url(&mut self, url: String, cx: &mut Context<Self>) {
        if let Some(key) = crate::chat::stickers::links::pack_link_token(&url) {
            self.open_shared_pack(key, cx);
            return;
        }
        if let Some(code) = extract_invite_code(&url) {
            self.open_invite_modal(code, cx);
            return;
        }
        let Some(url) = crate::url_channel::external_url(&url) else {
            return;
        };
        self.pending_external_url = Some(url);
        cx.notify();
    }

    fn close_external_url(&mut self, cx: &mut Context<Self>) {
        if self.pending_external_url.is_some() {
            self.pending_external_url = None;
            cx.notify();
        }
    }

    /// The leave-site warning overlay: `None` when no URL is pending.
    pub(crate) fn link_warning_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.pending_external_url.is_none() {
            return self.url_channel_layer(cx);
        }
        let url = self.pending_external_url.clone()?;
        let dismiss = cx.entity();
        Some(
            ConfirmDialog::new("link-warning", crate::i18n::tr("linkDialog.leavingApp"))
                .icon("icons/solar-link-bold-duotone.svg")
                .subtitle(crate::i18n::tr("linkDialog.newTabHint"))
                .description(crate::i18n::tr("linkDialog.confirmOpen"))
                .body(crate::url_channel::address("link-warning-address", &url))
                .confirm_label(crate::i18n::tr("linkDialog.open"))
                .cancel_label(crate::i18n::tr("linkDialog.cancel"))
                .on_dismiss(move |_, cx| {
                    dismiss.update(cx, |view, cx| view.close_external_url(cx));
                })
                .on_cancel(cx.listener(|this, _, _, cx| this.close_external_url(cx)))
                .on_confirm(cx.listener(move |this, _, _, cx| {
                    cx.open_url(url.as_str());
                    this.close_external_url(cx);
                }))
                .into_any_element(),
        )
    }
}

/// React `inviteLinks.ts` `extractInviteCode`: canonical Jubbio hosts only, an optional
/// `invite/` path segment, and a `code` / `instance:code` of word characters (1-64 each).
pub(crate) fn extract_invite_code(input: &str) -> Option<String> {
    let trimmed = input.trim();
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.to_ascii_lowercase();
    if host.contains('@') || host.contains(':') {
        return None;
    }
    let path = path.split(['?', '#']).next().unwrap_or("");
    let code = match host.as_str() {
        "jubbio.com" | "www.jubbio.com" => path.strip_prefix("invite/")?,
        "jubbio.net" | "www.jubbio.net" => path.strip_prefix("invite/").unwrap_or(path),
        _ => return None,
    };
    let code = code.trim_end_matches('/');
    let mut parts = code.split(':');
    let first = parts.next()?;
    let second = parts.next();
    if parts.next().is_some() {
        return None;
    }
    let valid = |part: &str| {
        !part.is_empty()
            && part.len() <= 64
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    };
    (valid(first) && second.map_or(true, valid)).then(|| code.to_owned())
}

#[gpui::test]
fn external_warning_uses_the_canonical_destination(cx: &mut gpui::TestAppContext) {
    use gpui::AppContext;
    cx.update(jubbio_ui::init);
    let view = cx.new(|cx| HomeView::create(cx, false));
    view.update(cx, |home, cx| {
        for invalid in ["https://user@example.org/", "https://example.org/a\u{202e}b", "file:///test"] {
            home.confirm_external_url(invalid.into(), cx);
            assert!(home.pending_external_url.is_none());
        }
        home.confirm_external_url("https://BÜCHER.example:8443/başlık?x=1#ö".into(), cx);
        let url = home.pending_external_url.as_ref().unwrap();
        assert_eq!(url.authority(), "xn--bcher-kva.example:8443");
        assert_eq!(url.as_str(), "https://xn--bcher-kva.example:8443/ba%C5%9Fl%C4%B1k?x=1#%C3%B6");
    });
    assert!(cx.opened_url().is_none());
}
