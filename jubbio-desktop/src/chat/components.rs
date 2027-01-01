//! MessageComponents.tsx / ComponentV2Renderer.tsx. Wire nodes stay recursive and retain fields
//! unknown to this client. Interaction targets never depend on the currently selected channel.
mod interaction;
mod progress;
mod select;
use crate::{
    app_api::Message,
    home::HomeView,
    theme::{alpha, tw, Theme},
    ui::icon,
};
use gpui::{div, img, prelude::*, px, AnyElement, Context, FontWeight, SharedString};
use serde_json::Value;
use std::{collections::{HashMap, HashSet}, rc::Rc};

#[derive(Default)]
pub(crate) struct State {
    pub pending: HashSet<String>,
    last_seek: HashMap<String, std::time::Instant>,
    choices: HashMap<String, Choices>,
    pub popup: Option<select::Popup>,
    serial: u64,
    locals: HashMap<String, Vec<Message>>,
    modal: Option<interaction::Modal>,
    long_layouts: HashSet<String>,
    cache_usage: u64,
}
#[derive(Default)]
struct Choices {
    snapshot: Value,
    selected: Vec<String>,
    labels: HashMap<String, String>,
    used: u64,
}
impl State {
    pub(crate) fn cancel_requests(&mut self) {
        self.pending.clear();
        self.popup = None;
        self.modal = None;
    }
}

pub(crate) fn media_url(raw: &Value, message: &Message) -> Option<String> {
    let url = raw["url"].as_str()?;
    let url = if let Some(name) = url.strip_prefix("attachment://") {
        message
            .attachments
            .iter()
            .find(|attachment| attachment.filename == name)?
            .url
            .as_str()
    } else {
        url
    };
    let parsed = reqwest::Url::parse(url).ok()?;
    (matches!(parsed.scheme(), "http" | "https") && parsed.username().is_empty() && parsed.password().is_none())
        .then(|| parsed.to_string())
}

fn node_key(message: &Message, path: &str) -> String {
    format!("{}:component:{path}", message.id)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MediaLayout {
    Thumbnail,
    Single { width: Option<i64>, height: Option<i64> },
    Grid,
}

fn single_layout(media: &Value, attachment: Option<&crate::app_api::Attachment>) -> MediaLayout {
    let positive = |v: &Value| v.as_i64().filter(|&n| n > 0);
    let width = positive(&media["width"]);
    let height = positive(&media["height"]);
    let attached = attachment.and_then(|a| a.width.zip(a.height)).filter(|&(w, h)| w > 0 && h > 0);
    if let Some((w, h)) = width.zip(height).or(attached) {
        return MediaLayout::Single { width: Some(w), height: Some(h) };
    }
    MediaLayout::Single {
        width: None,
        height: height.or_else(|| attachment.and_then(|a| a.height).filter(|&h| h > 0)),
    }
}

fn single_image_ratio(declared: Option<(i64, i64)>, decoded: Option<(i32, i32)>) -> f32 {
    declared.filter(|&(w, h)| w > 0 && h > 0)
        .or_else(|| decoded.filter(|&(w, h)| w > 0 && h > 0).map(|(w, h)| (i64::from(w), i64::from(h))))
        .map(|(w, h)| (w as f32 / h as f32).clamp(0.05, 20.0))
        .unwrap_or(4.0 / 3.0)
}

#[test]
fn single_gallery_preserves_banner_ratio_before_and_after_load() {
    assert_eq!(single_image_ratio(Some((1200, 440)), None), 1200.0 / 440.0);
    assert_eq!(single_image_ratio(None, Some((600, 220))), 1200.0 / 440.0);
    assert_eq!(single_image_ratio(Some((1200, 440)), Some((410, 150))), 1200.0 / 440.0);
    assert_eq!(single_image_ratio(Some((0, 0)), None), 4.0 / 3.0);
}

fn is_attachment_reference(media: &Value) -> bool {
    media["url"].as_str().is_some_and(|url| url.starts_with("attachment://"))
}

fn component_media_attachment(message: &Message, media: &Value) -> Option<crate::app_api::Attachment> {
    let url = media_url(media, message)?;
    let attached = message.attachments.iter().find(|attachment| {
        attachment.url == url || media["url"].as_str().and_then(|url| url.strip_prefix("attachment://"))
            == Some(attachment.filename.as_str())
    });
    let content_type = media["content_type"].as_str()
        .or_else(|| attached.map(|attachment| attachment.content_type.as_str())).unwrap_or_default();
    let mut attachment = crate::gallery::embed_media_attachment(&url, content_type)?;
    if let Some(attached) = attached {
        attachment.filename = attached.filename.clone();
        attachment.size = attached.size;
        attachment.width = attached.width;
        attachment.height = attached.height;
    }
    Some(attachment)
}
fn component_target(
    message: &Message,
    node: &Value,
) -> crate::rest::components::app::message::message_components::ComponentTarget {
    crate::rest::components::app::message::message_components::ComponentTarget {
        application_id: message.application_id.clone().filter(|id| id != "0" && !id.is_empty()),
        custom_id: node["custom_id"].as_str().unwrap_or_default().to_owned(),
        guild_id: (!message.guild_id.is_empty()).then(|| message.guild_id.clone()),
        channel_id: message.channel_id.clone(),
        message_id: message.id.clone(),
    }
}

impl HomeView {
    pub(crate) fn message_components(&mut self, message: &Message, cx: &mut Context<Self>) -> Option<AnyElement> {
        let nodes = message.components.as_ref().filter(|nodes| !nodes.is_empty())?;
        let layout = nodes
            .iter()
            .any(|node| matches!(crate::wire::uint(&node["type"]), Some(9..=14 | 17 | 100)));
        let mut message = message.clone();
        if let Some((guild, channel)) = self.open_scope() {
            if message.channel_id.is_empty() {
                message.channel_id = channel;
            }
            if message.guild_id.is_empty() {
                message.guild_id = guild.unwrap_or_default();
            }
        }
        let mut content =
            div()
                .min_w_0()
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .children(nodes.iter().enumerate().filter_map(|(index, node)| {
                    self.message_component_node(&message, node, &index.to_string(), 0, layout, None, cx)
                }));
        if layout {
            let key = format!("component-layout-{}", message.id);
            let expanded = self.revealed.contains(&key);
            let long = self.message_ui.components.long_layouts.contains(&key);
            let probe_key = key.clone();
            let view = cx.entity().downgrade();
            content = content.relative().flex_none().child(
                gpui::canvas(
                    move |bounds, _, cx| {
                        let long = bounds.size.height > px(640.0);
                        let view = view.clone();
                        let key = probe_key.clone();
                        cx.defer(move |cx| {
                            let _ = view.update(cx, |this, cx| {
                                let changed = if long {
                                    this.message_ui.components.long_layouts.insert(key)
                                } else {
                                    this.message_ui.components.long_layouts.remove(&key)
                                };
                                if changed {
                                    cx.notify();
                                }
                            });
                        });
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            );
            let preview = div()
                .flex().flex_col()
                .min_w_0()
                .when(long && !expanded, |preview| preview.max_h(px(240.0)).overflow_hidden())
                .child(content);
            return Some(
                div()
                    .mt(px(6.0))
                    .flex_none()
                    .flex().flex_col()
                    .max_w(px(448.0))
                    .min_w_0()
                    .child(preview)
                    .when(long, |row| {
                        row.child(
                            div()
                                .id(SharedString::from(key.clone()))
                                .mt(px(8.0))
                                .px(px(4.0))
                                .py(px(4.0))
                                .text_size(px(12.0))
                                .text_color(Theme::accent_primary_text())
                                .cursor_pointer()
                                .hover(|style| style.underline())
                                .child(SharedString::from(crate::i18n::tr(if expanded {
                                    "messageComponents.showLess"
                                } else {
                                    "messageComponents.showMore"
                                })))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    if !this.revealed.remove(&key) {
                                        this.revealed.insert(key.clone());
                                    }
                                    cx.notify();
                                })),
                        )
                    })
                    .into_any_element(),
            );
        }
        Some(
            div()
                .mt(px(if layout { 6.0 } else { 8.0 }))
                .flex_none()
                .flex().flex_col()
                .max_w(px(if layout { 448.0 } else { 640.0 }))
                .min_w_0()
                .child(content)
                .into_any_element(),
        )
    }

    fn component_spoiler(&self, key: String, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        div().id(SharedString::from(key.clone()))
            .debug_selector({ let key = key.clone(); move || format!("component-spoiler-{key}") })
            .w_full().min_h(px(48.0)).px(px(12.0)).py(px(8.0))
            .flex().items_center().justify_center().gap(px(8.0)).rounded(px(6.0))
            .bg(alpha(Theme::surface_inset(), 0.7)).text_size(px(12.0)).text_color(Theme::text_tertiary())
            .cursor_pointer().hover(|style| style.bg(Theme::surface_inset()))
            .child(icon("icons/lucide-eye-off.svg", 14.0, Theme::text_tertiary()).flex_none())
            .child(crate::i18n::tr("messageComponents.revealSpoiler"))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.revealed.insert(key.clone());
                cx.notify();
            }))
    }

    fn message_component_node(
        &mut self,
        message: &Message,
        node: &Value,
        path: &str,
        depth: usize,
        compact: bool,
        accent_color: Option<u32>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if depth > 4 {
            return None;
        }
        let key = node_key(message, path);
        let kind = crate::wire::uint(&node["type"])?;
        let hidden = node["spoiler"] == true && !self.revealed.contains(&key);
        if hidden && kind != 11 {
            return Some(self.component_spoiler(key, cx).into_any_element());
        }
        match kind {
            100 => self.message_progress_bar(message, node, key, accent_color, cx),
            1 | 9 | 17 => {
                let accent_color = crate::wire::uint(&node["accent_color"])
                    .filter(|color| *color <= 0xffffff).map(|color| color as u32).or(accent_color);
                let children = node["components"]
                    .as_array()
                    .map(|children| {
                        children
                            .iter()
                            .enumerate()
                            .filter_map(|(index, child)| {
                                self.message_component_node(
                                    message,
                                    child,
                                    &format!("{path}/{index}"),
                                    depth + 1,
                                    compact,
                                    accent_color,
                                    cx,
                                )
                            })
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                if kind == 9 {
                    let accessory = self.message_component_node(
                        message,
                        &node["accessory"],
                        &format!("{path}/accessory"),
                        depth + 1,
                        compact,
                        accent_color,
                        cx,
                    );
                    return Some(
                        div()
                            .min_w_0()
                            .flex_none()
                            .flex()
                            .items_start()
                            .gap(px(16.0))
                            .child(
                                div()
                                    .min_w_0()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .children(children),
                            )
                            .children(
                                accessory
                                    .map(|accessory| div().max_w(gpui::relative(0.45)).flex_none().child(accessory)),
                            )
                            .into_any_element(),
                    );
                }
                let column = kind != 1
                    || node["components"]
                        .as_array()
                        .is_some_and(|rows| rows.iter().any(|row| crate::wire::uint(&row["type"]) != Some(2)));
                let content = div()
                    .min_w_0()
                    .flex_none()
                    .flex()
                    .gap(px(8.0))
                    .when(column, |row| row.flex_col())
                    .when(!column, |row| row.flex_wrap())
                    .children(children);
                if kind == 17 {
                    let accent = accent_color.map(gpui::rgb).unwrap_or(tw::indigo_500());
                    Some(
                        div()
                            .debug_selector({ let key = key.clone(); move || format!("component-container-{key}") })
                            .min_w_0()
                            .flex_none()
                            .flex().flex_col()
                            .relative()
                            .child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top_0()
                                    .bottom_0()
                                    .w(px(4.0))
                                    .rounded_full()
                                    .bg(accent),
                            )
                            .child(
                                content
                                    .debug_selector({ let key = key.clone(); move || format!("component-content-{key}") })
                                    .p(px(12.0))
                                    .rounded(px(8.0))
                                    .border_1()
                                    .border_color(Theme::border_default())
                                    .bg(Theme::surface_raised()),
                            ).pl(px(12.0))
                            .into_any_element(),
                    )
                } else {
                    Some(content.into_any_element())
                }
            }
            2 => Some(self.message_component_button(message, node, key, compact, cx)),
            3 | 5..=8 => Some(self.message_component_select(message, node, key, cx)),
            10 => {
                let text = node["content"].as_str().unwrap_or_default();
                let mentions = super::text::mentions_of(&message.mentions);
                let words = super::text::render(self, cx, &key, text, &mentions);
                Some(
                    div()
                        .debug_selector(move || format!("message-component-{key}"))
                        .min_w_0()
                        .flex_none()
                        .text_size(px(14.0))
                        .line_height(px(20.0))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .children(words)
                        .into_any_element(),
                )
            }
            11 => {
                let attachment = component_media_attachment(message, &node["media"]);
                if attachment.is_none() && !is_attachment_reference(&node["media"]) {
                    return None;
                }
                let gallery = attachment.filter(|_| !hidden).map(|attachment| (Rc::new(vec![attachment]), 0));
                Some(self.message_component_media(gallery, key, MediaLayout::Thumbnail, hidden, cx))
            }
            12 => {
                let items = node["items"].as_array()?;
                let columns = if items.len() == 1 { 1 } else { 2 };
                let mut attachments = Vec::new();
                let tiles: Vec<_> = items.iter().enumerate().map(|(index, item)| {
                    let key = format!("{key}/media/{}/{}", index / columns, index % columns);
                    let hidden = item["spoiler"] == true && !self.revealed.contains(&key);
                    let attachment = component_media_attachment(message, &item["media"]);
                    let layout = if columns == 1 {
                        single_layout(&item["media"], attachment.as_ref())
                    } else {
                        MediaLayout::Grid
                    };
                    let valid = attachment.is_some() || is_attachment_reference(&item["media"]);
                    let index = attachment.filter(|_| !hidden).map(|attachment| {
                        let index = attachments.len();
                        attachments.push(attachment);
                        index
                    });
                    (key, valid, index, layout, hidden)
                }).collect();
                let attachments = std::rc::Rc::new(attachments);
                let mut gallery = div().w_full().min_w_0().flex_none().flex().flex_col().gap(px(6.0));
                for row in tiles.chunks(columns) {
                    let mut line = div().w_full().flex_none().flex().gap(px(6.0));
                    for (key, valid, index, layout, hidden) in row {
                        line = line.child(div().flex_1().min_w_0().children(valid.then(|| {
                            self.message_component_media(index.map(|index| (attachments.clone(), index)), key.clone(), *layout, *hidden, cx)
                        })));
                    }
                    if row.len() < columns {
                        line = line.child(div().flex_1().min_w_0());
                    }
                    gallery = gallery.child(line);
                }
                Some(gallery.into_any_element())
            }
            13 => {
                let url = media_url(&node["file"], message)?;
                let attachment = message.attachments.iter().find(|attachment| attachment.url == url);
                let name = node["name"]
                    .as_str()
                    .or_else(|| attachment.map(|attachment| attachment.filename.as_str()))
                    .unwrap_or_else(|| {
                        url.split(['?', '#'])
                            .next()
                            .unwrap_or(&url)
                            .rsplit('/')
                            .next()
                            .unwrap_or("file")
                    });
                let name = crate::download::display_name(name);
                let size = crate::wire::uint(&node["size"])
                    .or_else(|| attachment.and_then(|attachment| u64::try_from(attachment.size).ok()));
                Some(
                    div()
                        .id(SharedString::from(key))
                        .w_full()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .px(px(10.0))
                        .py(px(8.0))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(alpha(Theme::surface_inset(), 0.3))
                        .cursor_pointer()
                        .hover(|style| style.bg(alpha(Theme::surface_inset(), 0.6)))
                        .child(icon("icons/lucide-file-text.svg", 16.0, Theme::text_tertiary()))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(13.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .child(SharedString::from(name.clone())),
                        )
                        .children(size.map(|size| {
                            div()
                                .text_size(px(11.0))
                                .text_color(Theme::text_tertiary())
                                .child(SharedString::from(format!("{} KB", size.div_ceil(1024))))
                        }))
                        .child(icon("icons/lucide-download.svg", 14.0, Theme::text_tertiary()))
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            crate::download::start(&url, Some(&name));
                        })
                        .into_any_element(),
                )
            }
            14 => Some(
                div()
                    .w_full()
                    .flex_none()
                    .py(px(if crate::wire::uint(&node["spacing"]) == Some(2) { 6.0 } else { 2.0 }))
                    .when(node["divider"] != false, |row| {
                        row.child(div().w_full().h(px(1.0)).bg(Theme::border_default()))
                    })
                    .into_any_element(),
            ),
            _ => None,
        }
    }

    fn message_component_media(
        &mut self,
        gallery: Option<(Rc<Vec<crate::app_api::Attachment>>, usize)>,
        key: String,
        layout: MediaLayout,
        hidden: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut media = div()
            .id(SharedString::from(format!("media-{key}")))
            .debug_selector({ let key = key.clone(); move || format!("component-media-{key}") })
            .relative()
            .rounded(px(6.0))
            .overflow_hidden()
            .bg(alpha(Theme::surface_inset(), 0.4));
        let thumbnail = layout == MediaLayout::Thumbnail;
        if thumbnail {
            media = media.size(px(64.0)).flex_none();
        } else {
            media = media.w_full().max_h(px(240.0)).flex_none();
            // The declared box also applies to the spoiler and pending attachment.
            match layout {
                MediaLayout::Single { width: None, height: Some(h) } => media = media.h(px(h.min(240) as f32)),
                MediaLayout::Single { width, height } => media.style().aspect_ratio = Some(single_image_ratio(width.zip(height), None)),
                _ => media.style().aspect_ratio = Some(4.0 / 3.0),
            }
        }
        let Some((items, index)) = gallery else {
            return media.when(hidden, |media| media.child(self.component_spoiler(key, cx).absolute().inset_0().min_h_0())).into_any_element();
        };
        let attachment = &items[index];
        let video = attachment.content_type.starts_with("video/");
        let picture = (!video)
            .then(|| self.images.get_fit_playing(&attachment.url, if thumbnail { 128 } else { 768 }, true, cx))
            .flatten();
        let single = matches!(layout, MediaLayout::Single { .. }) && !video;
        if !video && matches!(layout, MediaLayout::Single { height: None, .. }) {
            let decoded = picture.as_ref().map(|image| {
                let size = image.size(0);
                (size.width.0, size.height.0)
            });
            media.style().aspect_ratio = Some(single_image_ratio(None, decoded));
        }
        if let Some(picture) = picture {
            media = media.child(
                img(picture)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(6.0))
                    .object_fit(if single { gpui::ObjectFit::Contain } else { gpui::ObjectFit::Cover }),
            );
        }
        if video {
            media = media.flex().items_center().justify_center().child(icon(
                "icons/solar-play-bold.svg",
                32.0,
                Theme::text_primary(),
            ));
        }
        media.cursor_pointer().on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            this.open_gallery(items.clone(), index, window, cx);
        })).into_any_element()
    }

    fn message_component_button(
        &mut self,
        message: &Message,
        node: &Value,
        key: String,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let style = crate::wire::uint(&node["style"]).unwrap_or(2);
        let disabled =
            self.message_ui.read_only || node["disabled"] == true || self.message_ui.components.pending.contains(&key);
        let color = match style {
            1 => gpui::rgb(0x4f46e5),
            3 => tw::emerald_600(),
            4 => tw::red_600(),
            _ => Theme::surface_inset(),
        };
        let hover = match style {
            1 => tw::indigo_500(),
            3 => tw::emerald_500(),
            4 => tw::red_500(),
            _ => Theme::interactive_active(),
        };
        let target = component_target(message, node);
        let link = (style == 5)
            .then(|| media_url(&serde_json::json!({"url":node["url"]}), message))
            .flatten();
        let emoji = &node["emoji"];
        let native = emoji["name"].as_str().unwrap_or("");
        let image = crate::wire::id(&emoji["id"])
            .map(|id| super::emoji::guild_emoji_url(&id, emoji["animated"] == true))
            .or_else(|| {
                (!native.is_empty()).then(|| super::emoji::twemoji_url(&super::emoji::parse_shortcodes(native)))
            })
            .and_then(|url| self.images.get(&url, 20, cx));
        div()
            .id(SharedString::from(key.clone()))
            .debug_selector({ let key = key.clone(); move || format!("message-component-button-{key}") })
            .min_w_0()
            .max_w_full()
            .min_h(px(if compact { 28.0 } else { 32.0 }))
            .px(px(if compact { 10.0 } else { 16.0 }))
            .py(px(if compact { 4.0 } else { 6.0 }))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(if compact { 6.0 } else { 8.0 }))
            .rounded(px(if compact { 6.0 } else { 8.0 }))
            .text_size(px(if compact { 13.0 } else { 14.0 }))
            .line_height(px(20.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(if matches!(style, 1 | 3 | 4) {
                Theme::text_primary()
            } else {
                Theme::text_secondary()
            })
            .bg(color)
            .when(disabled, |button| button.opacity(0.5))
            .when(!disabled, |button| {
                button.cursor_pointer().hover(move |style| style.bg(hover))
            })
            .children(image.map(|image| img(image).size(px(20.0))))
            .child(SharedString::from(node["label"].as_str().unwrap_or("").to_owned()))
            .when(style == 5, |button| {
                button.child(icon(
                    "icons/lucide-square-arrow-out-up-right.svg",
                    16.0,
                    Theme::text_secondary(),
                ))
            })
            .when(!disabled, |button| {
                button.on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if let Some(url) = &link {
                        cx.open_url(url);
                        return;
                    }
                    if target.custom_id.is_empty() || !this.message_ui.components.pending.insert(key.clone()) {
                        return;
                    }
                    let pending = key.clone();
                    let target = target.clone();
                    this.run_in_background(
                        move |api| {
                            crate::rest::components::app::message::message_components::press_button(&api, &target)
                        },
                        move |this, result, cx| {
                            this.message_ui.components.pending.remove(&pending);
                            if let Err(error) = result {
                                this.interaction_failure(&error, cx);
                            }
                            cx.notify();
                        },
                        cx,
                    );
                    cx.notify();
                }))
            })
            .into_any_element()
    }
}
