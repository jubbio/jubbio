//! A URL channel is an explicit action. Only its editor and an active prompt
//! may hold the destination; guild channel lists and history never carry it.
use crate::{
    app_api::{ApiError, AppApi, ChannelCategory},
    auth::ToastKind,
    home::{Fetch, HomeView},
    i18n::tr,
    input::{Edited, TextInput},
    theme::{inter, tw},
    ui::{ConfirmDialog, Field},
};
use gpui::{div, prelude::*, px, AnyElement, App, Context, Entity, FontWeight};
use reqwest::Url;
use std::sync::OnceLock;

pub(crate) const ICON: &str = "icons/solar-square-arrow-right-up-bold-duotone.svg";

/// Same restrictions and canonical destination as src/utils/channelUrl.ts.
pub(crate) fn parse(input: &str) -> Option<Url> {
    static FORBIDDEN: OnceLock<regex::Regex> = OnceLock::new();
    let value = input.trim_matches(|c: char| c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}'));
    let (scheme, rest) = value.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty()
        || authority.contains('@')
        || authority.ends_with(':')
        || FORBIDDEN
            .get_or_init(|| regex::Regex::new(r"[\s\\\p{Cc}\p{Cf}]").unwrap())
            .is_match(value)
    {
        return None;
    }
    let path = value.split('?').next()?.as_bytes();
    for (i, &b) in path.iter().enumerate() {
        if b == b'%'
            && !path
                .get(i + 1..i + 3)
                .is_some_and(|pair| pair.iter().all(u8::is_ascii_hexdigit))
        {
            return None;
        }
    }
    let url = Url::parse(value).ok()?;
    (url.has_host() && url.username().is_empty() && url.password().is_none() && url.as_str().len() <= 2048)
        .then_some(url)
}

pub(crate) fn input(cx: &mut Context<HomeView>) -> Entity<TextInput> {
    let input = cx.new(|cx| TextInput::new("https://example.com", false, cx).with_text_size(14.0));
    cx.subscribe(&input, |_, _, _: &Edited, cx| cx.notify()).detach();
    input
}

pub(crate) fn field(input: &Entity<TextInput>, cx: &App) -> AnyElement {
    let value = input.read(cx).text();
    let invalid = !value.is_empty() && parse(value).is_none();
    div()
        .w_full()
        .min_w_0()
        .debug_selector(|| "channel-url-field".into())
        .child(
            Field::new("channel-url", input)
                .label("URL (HTTP / HTTPS)")
                .label_size(14.)
                .icon(ICON)
                .error(if invalid {
                    tr("developer.oauth2Tab.invalidUrl")
                } else {
                    ""
                })
                .info(tr("linkDialog.newTabHint")),
        )
        .into_any_element()
}

pub(crate) fn fetch(api: &AppApi, guild: &str, channel: &str) -> Result<Url, ApiError> {
    let value = crate::rest::channels::get_channel_url(api, guild, channel)?;
    parse(&value).ok_or_else(|| ApiError::local(tr("serverSettings.channelSettings.loadError")))
}

pub(crate) struct Prompt {
    pub(crate) channel: String,
    request: u64,
    destination: Option<Url>,
}

pub(crate) fn links_only(categories: &[ChannelCategory]) -> bool {
    let mut channels = categories.iter().flat_map(|c| &c.channels).peekable();
    channels.peek().is_some() && channels.all(|row| row.channel_type == "url")
}

pub(crate) fn contains(channels: &Fetch<Vec<ChannelCategory>>, id: &str) -> bool {
    matches!(channels, Fetch::Ready(categories) if categories.iter()
        .flat_map(|category| &category.channels)
        .any(|row| row.id == id && row.channel_type == "url"))
}

impl HomeView {
    pub(crate) fn is_url_channel(&self, id: &str) -> bool {
        self.server
            .as_ref()
            .is_some_and(|server| contains(&server.channels, id))
    }

    pub(crate) fn request_channel_url(&mut self, channel: String, cx: &mut Context<Self>) {
        let Some(guild) = self.channel_sidebar_guild() else {
            return;
        };
        let Some(server) = self.server.as_mut().filter(|s| contains(&s.channels, &channel)) else {
            return;
        };
        let request = crate::navigation::next_request_epoch();
        server.url_channel = Some(Prompt {
            channel: channel.clone(),
            request,
            destination: None,
        });
        self.run_in_background(
            move |api| fetch(&api, &guild, &channel),
            move |this, result, cx| {
                let Some(server) = this.server.as_mut() else { return };
                let Some(prompt) = server.url_channel.as_mut().filter(|p| p.request == request) else {
                    return;
                };
                match result {
                    Ok(url) => prompt.destination = Some(url),
                    Err(_) => {
                        server.url_channel = None;
                        this.toast(ToastKind::Error, tr("serverSettings.channelSettings.loadError"), "", cx);
                    }
                }
                cx.notify();
            },
            cx,
        );
    }

    fn finish_url_channel(&mut self, request: u64, open: bool, cx: &mut Context<Self>) {
        let Some(server) = self.server.as_mut() else { return };
        let Some(prompt) = server.url_channel.take_if(|p| p.request == request) else {
            return;
        };
        // Open exactly what was displayed, even for Jubbio invites and sticker packs.
        if open && contains(&server.channels, &prompt.channel) {
            if let Some(url) = prompt.destination {
                cx.open_url(url.as_str());
            }
        }
        cx.notify();
    }

    pub(crate) fn url_channel_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let prompt = self.server.as_ref()?.url_channel.as_ref()?;
        let url = prompt.destination.as_ref()?;
        let request = prompt.request;
        let mut host = url.host_str()?.to_owned();
        if let Some(port) = url.port() {
            host.push_str(&format!(":{port}"));
        }
        let dismiss = cx.entity().downgrade();
        Some(
            ConfirmDialog::new("channel-url-warning", tr("linkDialog.leavingSite"))
                .icon(ICON)
                .subtitle(tr("linkDialog.newTabHint"))
                .description(tr("linkDialog.confirmOpen"))
                .body(
                    div()
                        .id("channel-url-address")
                        .max_h(px(128.))
                        .overflow_y_scroll()
                        .debug_selector(|| "channel-url-address".into())
                        .child(div().font(inter(FontWeight::BOLD)).text_size(px(14.)).child(host))
                        .child(
                            div()
                                .mt(px(4.))
                                .font_family("Consolas")
                                .text_size(px(13.))
                                .text_color(tw::blue_400())
                                .child(url.to_string()),
                        ),
                )
                .confirm_label(tr("linkDialog.open"))
                .cancel_label(tr("linkDialog.cancel"))
                .on_dismiss(move |_, cx| {
                    let _ = dismiss.update(cx, |view, cx| view.finish_url_channel(request, false, cx));
                })
                .on_cancel(cx.listener(move |this, _, _, cx| this.finish_url_channel(request, false, cx)))
                .on_confirm(cx.listener(move |this, _, _, cx| this.finish_url_channel(request, true, cx)))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests;
