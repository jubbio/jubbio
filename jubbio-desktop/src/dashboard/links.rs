//! The links widget (`LinksWidget.tsx`, `linkBrand.ts`, the `.link*` rules of `dashboard.module.css`): cards with the brand colour of
//! the site and its logo, the empty state with the three stacked badges, and the add dialog with its live preview.
use super::extras::valid_link;
use super::*;
use crate::rest::settings_model::DashboardLink;
use crate::ui::icon;
use crate::ui::tooltip::SimpleTooltip;
use gpui::{Hsla, MouseButton};

/// `[host pattern, colour, text colour]` of `linkBrand.ts` for the sites with a brand of their own.
const BRANDS: &[(&str, u32, u32, &str)] = &[
    ("github.com", 0xf6f8fa, 0x24292f, "icons/simple-github.svg"),
    ("youtube.com", 0xff0033, 0xffffff, "icons/simple-youtube.svg"),
    ("youtu.be", 0xff0033, 0xffffff, "icons/simple-youtube.svg"),
    ("mail.google.com", 0xea4335, 0xffffff, "icons/simple-gmail.svg"),
    ("drive.google.com", 0x1fa463, 0xffffff, "icons/simple-googledrive.svg"),
    ("notion.so", 0xffffff, 0x000000, "icons/simple-notion.svg"),
    ("notion.site", 0xffffff, 0x000000, "icons/simple-notion.svg"),
    ("figma.com", 0xa259ff, 0xffffff, "icons/simple-figma.svg"),
    ("linkedin.com", 0x0a66c2, 0xffffff, "icons/simple-linkedin.svg"),
    ("x.com", 0xffffff, 0x000000, "icons/simple-x.svg"),
    ("twitter.com", 0xffffff, 0x000000, "icons/simple-x.svg"),
    ("discord.com", 0x5865f2, 0xffffff, "icons/simple-discord.svg"),
    ("discord.gg", 0x5865f2, 0xffffff, "icons/simple-discord.svg"),
    ("twitch.tv", 0x9146ff, 0xffffff, "icons/simple-twitch.svg"),
    ("spotify.com", 0x1db954, 0xffffff, "icons/simple-spotify.svg"),
    ("reddit.com", 0xff4500, 0xffffff, "icons/simple-reddit.svg"),
    (
        "stackoverflow.com",
        0xf48024,
        0xffffff,
        "icons/simple-stackoverflow.svg",
    ),
    ("medium.com", 0xffffff, 0x000000, "icons/simple-medium.svg"),
    ("netflix.com", 0xe50914, 0xffffff, "icons/simple-netflix.svg"),
    ("instagram.com", 0xe4405f, 0xffffff, "icons/simple-instagram.svg"),
    ("facebook.com", 0x1877f2, 0xffffff, "icons/simple-facebook.svg"),
    ("whatsapp.com", 0x25d366, 0xffffff, "icons/simple-whatsapp.svg"),
    ("telegram.org", 0x26a5e4, 0xffffff, "icons/simple-telegram.svg"),
    ("t.me", 0x26a5e4, 0xffffff, "icons/simple-telegram.svg"),
    ("trello.com", 0x0052cc, 0xffffff, "icons/simple-trello.svg"),
    ("slack.com", 0xffffff, 0x4a154b, "icons/simple-slack.svg"),
    ("dropbox.com", 0x0061ff, 0xffffff, "icons/simple-dropbox.svg"),
    ("wikipedia.org", 0xffffff, 0x000000, "icons/simple-wikipedia.svg"),
    ("apple.com", 0xffffff, 0x000000, "icons/simple-apple.svg"),
    ("openai.com", 0x10a37f, 0xffffff, "icons/simple-openai.svg"),
    ("chatgpt.com", 0x10a37f, 0xffffff, "icons/simple-openai.svg"),
];

/// `hostOf`: the host without `www.`.
pub(super) fn host_of(url: &str) -> String {
    reqwest::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(|host| host.trim_start_matches("www.").to_owned()))
        .unwrap_or_default()
}

fn hsl(hue: f32, saturation: f32, lightness: f32) -> Rgba {
    let c = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let x = c * (1.0 - ((hue / 60.0) % 2.0 - 1.0).abs());
    let m = lightness - c / 2.0;
    let (r, g, b) = match (hue / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Rgba {
        r: r + m,
        g: g + m,
        b: b + m,
        a: 1.0,
    }
}

/// `brandOf`: the colour of the badge, the colour of what is on it and the logo (none for the sites without a brand of their own,
/// which get a stable colour from their host name).
pub(super) fn brand_of(url: &str) -> (Rgba, Rgba, Option<&'static str>) {
    let host = host_of(url);
    let matches = |pattern: &str| host == pattern || host.ends_with(&format!(".{pattern}"));
    if let Some((_, color, text, icon)) = BRANDS.iter().find(|(pattern, _, _, _)| matches(pattern)) {
        return (gpui::rgb(*color), gpui::rgb(*text), Some(icon));
    }
    if host.starts_with("google.") || host.contains(".google.") {
        return (
            gpui::rgb(0x4285f4),
            gpui::rgb(0xffffff),
            Some("icons/simple-google.svg"),
        );
    }
    if host.starts_with("amazon.") || host.contains(".amazon.") {
        return (
            gpui::rgb(0xff9900),
            gpui::rgb(0xffffff),
            Some("icons/simple-amazon.svg"),
        );
    }
    // `hash * 31 + code`, unsigned 32 bit
    let hash = host
        .chars()
        .fold(0u32, |hash, c| hash.wrapping_mul(31).wrapping_add(c as u32));
    (hsl((hash % 360) as f32, 0.62, 0.48), gpui::rgb(0xffffff), None)
}

fn initial(title: &str, url: &str) -> String {
    let text = if title.trim().is_empty() {
        host_of(url)
    } else {
        title.trim().to_owned()
    };
    text.chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default()
}

/// `.linkBadge`: a rounded tile in the brand colour with the first letter (the logo or favicon of the web is not drawn).
fn badge(title: &str, url: &str, large: bool, favicon: Option<AnyElement>) -> AnyElement {
    let (tint, text, logo) = brand_of(url);
    let size = if large { 58.0 } else { 44.0 };
    let mut tile = div()
        .relative()
        .flex_none()
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(if large { 18.0 } else { 14.0 }))
        .bg(gpui::linear_gradient(
            145.0,
            gpui::linear_color_stop(lighten(tint, 0.18), 0.0),
            gpui::linear_color_stop(tint, 1.0),
        ))
        .text_color(text)
        .text_size(px(if large { 24.0 } else { 18.0 }))
        .font(crate::theme::inter(FontWeight::BOLD))
        .overflow_hidden();
    let glyph = if large { 32.0 } else { 24.0 };
    // the logo of a known site, else its favicon, else the first letter
    tile = match (logo, favicon) {
        (Some(path), _) => tile.child(icon(path, glyph, text)),
        (None, Some(image)) => tile.child(div().size(px(glyph)).child(image)),
        (None, None) => tile.child(SharedString::from(initial(title, url))),
    };
    tile.into_any_element()
}

fn lighten(color: Rgba, amount: f32) -> Rgba {
    Rgba {
        r: color.r + (1.0 - color.r) * amount,
        g: color.g + (1.0 - color.g) * amount,
        b: color.b + (1.0 - color.b) * amount,
        a: color.a,
    }
}

fn link_columns(inner: f32, count: usize) -> u16 {
    let step = if inner <= 360. { 102. } else { 230. };
    let columns = ((inner + 10.) / step).floor().max(1.) as usize;
    columns.min(count.max(1)) as u16
}

impl HomeView {
    /// The body of the card: the grid of links, or the empty state.
    pub(super) fn dashboard_links_body(
        &mut self,
        links: &[DashboardLink],
        ink: Rgba,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let disabled = self.home_dash.as_ref().is_some_and(|s| s.draft.is_some() || s.saving);
        let state = self.home_dash.as_ref().unwrap();
        let widget = state.rendering_widget.as_ref();
        let tones = workspace::tones(widget);
        let inner = state.rendering_width - 34.;
        let compact = inner <= 360.;
        let full = links.len() >= 12;
        let add = |label_key: &'static str, cx: &mut Context<Self>| {
            div()
                .id("add-dashboard-link")
                .debug_selector(|| "add-dashboard-link".into())
                .flex()
                .items_center()
                .gap(px(6.0))
                .h(px(32.0))
                .px(px(12.0))
                .rounded(px(9.0))
                .border_1()
                .border_color(tones.border)
                .bg(tones.overlay)
                .text_size(px(12.0))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .cursor_pointer()
                .hover(|style| style.bg(ink_alpha(ink, 0.18)))
                .when(disabled || full, |d| d.opacity(0.5))
                .child(icon("icons/lucide-plus.svg", 16.0, ink))
                .child(tr(label_key))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if disabled || full {
                        return;
                    }
                    if let Some(s) = this.home_dash.as_mut() {
                        s.link_dialog = true;
                    }
                    cx.notify();
                }))
        };
        if links.is_empty() {
            let surface = self.dashboard_colors(SERVERS).fill;
            let sample = |url: &str, left: f32, degrees: f32| {
                let (tint, text, logo) = brand_of(url);
                let rotated = |path: &'static str, size: f32, color: Rgba| {
                    gpui::svg()
                        .path(path)
                        .size(px(size))
                        .text_color(color)
                        .with_transformation(gpui::Transformation::rotate(gpui::radians(degrees.to_radians())))
                };
                div()
                    .absolute()
                    .left(px(left))
                    .size(px(58.))
                    .rounded(px(18.))
                    .shadow_lg()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().absolute().left(px(-3.)).top(px(-3.)).child(rotated(
                        "dashboard/link-tile.svg",
                        64.,
                        surface,
                    )))
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .child(rotated("dashboard/link-tile.svg", 58., tint)),
                    )
                    .child(rotated(logo.unwrap(), 32., text))
            };
            return div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(16.0))
                .pb(px(8.))
                .child(
                    div()
                        .relative()
                        .w(px(146.))
                        .h(px(58.))
                        .flex_none()
                        .child(sample("https://github.com", 0., -8.))
                        .child(sample("https://www.figma.com", 88., 8.))
                        .child(sample("https://www.youtube.com", 44., 0.)),
                )
                .child(
                    div()
                        .max_w(px(240.0))
                        .text_center()
                        .text_size(px(14.0))
                        .line_height(px(22.75))
                        .text_color(tones.secondary)
                        .child(tr("dashboard.links.empty")),
                )
                .child(add("dashboard.links.add", cx))
                .into_any_element();
        }
        let mut grid = div()
            .id("dashboard-links-grid")
            .size_full()
            .overflow_y_scroll()
            .grid()
            .grid_cols(link_columns(inner, links.len()))
            .content_start()
            .gap(px(10.0));
        for (index, link) in links.iter().enumerate() {
            let (tint, _, logo) = brand_of(&link.url);
            let favicon = reqwest::Url::parse(&link.url)
                .ok()
                .filter(|_| logo.is_none() && crate::bench::requested().is_none())
                .and_then(|url| url.host_str().map(str::to_owned))
                .and_then(|host| {
                    let source = format!("https://www.google.com/s2/favicons?domain={host}&sz=64");
                    self.images.get_playing(&source, 24, false, cx).map(|picture| {
                        crate::media::picture(picture, format!("link-favicon-{}", link.id))
                            .size(px(24.0))
                            .object_fit(gpui::ObjectFit::Contain)
                            .into_any_element()
                    })
                });
            let open = link.url.clone();
            let remove = link.id.clone();
            let group = SharedString::from(format!("link-group-{}", link.id));
            grid = grid.child(
                div()
                    .group(group.clone())
                    .relative()
                    .min_w(px(0.0))
                    .child(
                        div()
                            .id(SharedString::from(format!("dashboard-link-{}", link.id)))
                            .min_h(px(66.0))
                            .h_full()
                            .flex()
                            .items_center()
                            .gap(px(11.0))
                            .pl(px(10.0))
                            .pr(px(12.0))
                            .py(px(10.0))
                            .when(compact, |d| {
                                d.flex_col()
                                    .justify_center()
                                    .gap(px(9.))
                                    .px(px(8.))
                                    .pt(px(14.))
                                    .pb(px(12.))
                                    .text_center()
                            })
                            .rounded(px(18.0))
                            .border_1()
                            .border_color(alpha_white(0.16))
                            .bg(gpui::linear_gradient(
                                145.0,
                                gpui::linear_color_stop(alpha_white(0.19), 0.0),
                                gpui::linear_color_stop(alpha_white(0.07), 1.0),
                            ))
                            .cursor_pointer()
                            .hover(move |style| {
                                style
                                    .border_color(Rgba { a: 0.55, ..tint })
                                    .bg(Rgba { a: 0.22, ..tint })
                            })
                            .on_click(move |_, _, cx| cx.open_url(&open))
                            .child(badge(&link.title, &link.url, false, favicon))
                            .child(
                                div()
                                    .flex_1()
                                    .when(compact, |d| d.flex_none().w_full())
                                    .min_w_0()
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(13.0))
                                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                            .text_color(ink)
                                            .child(SharedString::from(link.title.clone())),
                                    )
                                    .child(
                                        div()
                                            .mt(px(2.0))
                                            .truncate()
                                            .text_size(px(11.0))
                                            .text_color(ink_alpha(ink, 0.6))
                                            .child(SharedString::from(host_of(&link.url))),
                                    ),
                            )
                            .when(!compact, |d| {
                                d.child(
                                    div()
                                        .flex_none()
                                        .opacity(0.0)
                                        .group_hover(group.clone(), |style| style.opacity(0.75))
                                        .child(icon("icons/lucide-arrow-up-right.svg", 16.0, ink)),
                                )
                            }),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("dashboard-link-remove-{}", link.id)))
                            .simple_tooltip(
                                format!("dashboard-link-remove-tip-{}", link.id),
                                crate::i18n::format("dashboard.links.remove", &[("name", &link.title)]),
                            )
                            .absolute()
                            .top(px(6.0))
                            .right(px(6.0))
                            .size(px(22.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(ink_alpha(ink, 0.18))
                            .border_1()
                            .border_color(ink_alpha(ink, 0.2))
                            .opacity(0.0)
                            .group_hover(group, |style| style.opacity(1.0))
                            .when(disabled, |d| d.invisible())
                            .cursor_pointer()
                            .child(icon("icons/lucide-x.svg", 16.0, ink))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.dashboard_remove_link(&remove, cx)
                            })),
                    )
                    .map(|row| card_entry(row, format!("link-in-{}", link.id), index as u64 * 45)),
            );
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().flex_1().min_h_0().child(grid))
            .into_any_element()
    }

    /// The header button of the links card (`LinksWidget` in Dashboard.tsx: shown once there is a link; off while a save or the
    /// layout editor runs or at twelve links).
    pub(super) fn dashboard_links_header(&self, ink: Rgba, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.home_dash.as_ref()?;
        let links = match &state.settings {
            Fetch::Ready(data) => data.links.len(),
            _ => 0,
        };
        if links == 0 {
            return None;
        }
        let off = state.draft.is_some() || state.saving || links >= 12;
        let tones = super::workspace::tones(state.rendering_widget.as_ref());
        Some(
            div()
                .id("add-dashboard-link-header")
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.0))
                .h(px(32.0))
                .px(px(12.0))
                .rounded(px(9.0))
                .border_1()
                .border_color(tones.border)
                .bg(tones.overlay)
                .text_size(px(12.0))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(ink)
                .when(off, |d| d.opacity(0.4))
                .when(!off, |d| d.cursor_pointer())
                .child(icon("icons/lucide-plus.svg", 16.0, ink))
                .child(tr("dashboard.links.add"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if off {
                        return;
                    }
                    if let Some(s) = this.home_dash.as_mut() {
                        s.link_dialog = true;
                    }
                    cx.notify();
                }))
                .into_any_element(),
        )
    }

    /// The add dialog: a preview of the card, the address and the title (`LinkPreview`, `submit`).
    pub(super) fn dashboard_link_dialog(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = self.home_dash.as_ref().unwrap();
        let view = cx.entity();
        let address = state.link_url.read(cx).text().trim().to_owned();
        let title = state.link_title.read(cx).text().trim().to_owned();
        let url = valid_link(&address).map(|url| url.to_string());
        let full = matches!(&state.settings, Fetch::Ready(data) if data.links.len() >= 12);
        let busy = state.saving;
        let can_add = url.is_some() && !full && !busy && state.draft.is_none();
        let tint = url
            .as_deref()
            .map(|url| brand_of(url).0)
            .unwrap_or_else(|| Theme::text_muted().into());
        let preview_title = if !title.is_empty() {
            title.clone()
        } else {
            url.as_deref()
                .map(host_of)
                .unwrap_or_else(|| crate::i18n::tr("dashboard.links.previewTitle").to_owned())
        };
        let preview_host = url.as_deref().map(host_of).unwrap_or_else(|| "example.com".to_owned());
        let preview = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .p(px(12.0))
            .rounded(px(16.0))
            .border_1()
            .border_color(Rgba { a: 0.4, ..tint })
            .bg(Rgba { a: 0.12, ..tint })
            .child(match url.as_deref() {
                Some(url) => badge(&title, url, true, None),
                None => div()
                    .size(px(58.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(18.0))
                    .bg(Rgba {
                        a: 0.25,
                        ..Theme::text_muted()
                    })
                    .child(icon(
                        "icons/solar-link-round-bold-duotone.svg",
                        28.0,
                        Theme::text_muted(),
                    ))
                    .into_any_element(),
            })
            .child(
                div()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(SharedString::from(preview_title)),
                    )
                    .child(
                        div()
                            .mt(px(2.0))
                            .truncate()
                            .text_size(px(12.0))
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(preview_host)),
                    ),
            );
        let label = |key: &'static str| {
            div()
                .text_size(px(12.0))
                .text_color(Theme::text_secondary())
                .child(tr(key))
        };
        crate::ui::Dialog::new("dashboard-link-dialog")
            .plain()
            .on_dismiss(move |_, cx| {
                view.update(cx, |this, cx| {
                    if let Some(s) = this.home_dash.as_mut() {
                        s.link_dialog = false;
                    }
                    cx.notify();
                })
            })
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .px(px(20.0))
                            .pt(px(20.0))
                            .pb(px(16.0))
                            .text_size(px(18.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(tr("dashboard.links.new")),
                    )
                    .child(
                        div()
                            .px(px(20.0))
                            .pb(px(20.0))
                            .flex()
                            .flex_col()
                            .gap(px(16.0))
                            .child(preview)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.0))
                                    .child(label("dashboard.links.urlLabel"))
                                    .child(state.link_url.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.0))
                                    .child(label("dashboard.links.titleLabel"))
                                    .child(state.link_title.clone()),
                            ),
                    )
                    .child(
                        div()
                            .px(px(20.0))
                            .py(px(16.0))
                            .border_t_1()
                            .border_color(Theme::border_subtle())
                            .flex()
                            .justify_end()
                            .child(
                                div()
                                    .id("save-link")
                                    .debug_selector(|| "save-link".into())
                                    .h(px(40.0))
                                    .px(px(20.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(8.0))
                                    .bg(Theme::accent_primary())
                                    .text_color(Theme::on_accent_button())
                                    .text_size(px(14.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .when(!can_add, |d| d.opacity(0.5))
                                    .when(can_add, |d| d.cursor_pointer())
                                    .child(tr("dashboard.links.add"))
                                    .on_click(cx.listener(move |this, _, _, cx| this.dashboard_link_submit(cx))),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// `submit`: the typed address (https:// added when missing) with its title, the host as the title when none is typed.
    fn dashboard_link_submit(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.home_dash.as_ref() else { return };
        let title: String = state.link_title.read(cx).text().trim().chars().take(60).collect();
        let Some(url) = valid_link(state.link_url.read(cx).text().trim()) else {
            return;
        };
        let title = if title.is_empty() {
            url.host_str().unwrap_or("").trim_start_matches("www.").to_owned()
        } else {
            title
        };
        let Fetch::Ready(data) = &state.settings else { return };
        if data.links.len() >= 12 || state.saving || state.draft.is_some() {
            return;
        }
        let mut links = data.links.clone();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        links.push(DashboardLink {
            id: format!("link-{stamp}"),
            title,
            url: url.to_string(),
        });
        self.dashboard_persist_links(links, cx);
    }
}

fn alpha_white(a: f32) -> Rgba {
    Rgba {
        a,
        ..gpui::white().into()
    }
}

#[allow(dead_code)]
fn _unused(_: Hsla) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashboard_links_follow_container_breakpoint_and_auto_fit() {
        assert_eq!(link_columns(360., 5), 3);
        assert_eq!(link_columns(361., 5), 1);
        assert_eq!(link_columns(450., 5), 2);
        assert_eq!(link_columns(920., 2), 2);
        assert_eq!(link_columns(90., 4), 1);
    }

    #[test]
    fn known_sites_have_their_brand_and_others_a_stable_colour() {
        assert_eq!(brand_of("https://www.youtube.com/watch?v=1").0, gpui::rgb(0xff0033));
        assert_eq!(brand_of("https://mail.google.com/").0, gpui::rgb(0xea4335));
        assert_eq!(brand_of("https://github.com/x").2, Some("icons/simple-github.svg"));
        assert_eq!(brand_of("https://example.org").2, None);
        assert_eq!(brand_of("https://docs.google.com/").0, gpui::rgb(0x4285f4));
        assert_eq!(
            brand_of("https://example.org").0,
            brand_of("https://www.example.org/x").0
        );
        assert_ne!(brand_of("https://example.org").0, brand_of("https://another.net").0);
        assert_eq!(host_of("https://www.example.org/a"), "example.org");
        assert_eq!(initial("", "https://example.org"), "E");
    }
}
