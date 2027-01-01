//! Message text (web `renderTextWithMarkdownAndMentions`; Slint client `chat/layout.rs` `rich_text` /
//! `tokens`). The markdown tokens, mentions, guild emoji and Twemoji are laid out as children of one
//! wrapping row: every word is its own element, emoji are small pictures.
use crate::chat::emoji::{self, Segment};
use crate::chat::markdown::{self, Token};
use crate::app_api::Message;
use crate::home::HomeView;
use std::rc::Rc;
use crate::theme::Theme;
use gpui::{div, prelude::*, px, AnyElement, Context, ElementId, FontWeight, ObjectFit, Rgba, SharedString};
use serde_json::Value;

const BLUE_300: u32 = 0x93c5fd;
const BLUE_400: u32 = 0x60a5fa;
const BLUE_500: u32 = 0x3b82f6;
const CODE_PINK: u32 = 0xe06c75;
const CODE_TEXT: u32 = 0xd4d4d4;
const ACCENT: u32 = 0x9ae600;
const MAX_CODE_LINES: usize = 12;
pub(super) const MAX_MARKDOWN_DEPTH: usize = 8;

enum Fragment<'a> {
    Markdown(&'a str),
    Blocks(&'a str),
    Plain(&'a str),
}

#[derive(Clone, Copy)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub mono: bool,
    pub size: f32,
    pub weight: u16,
    pub color: Rgba,
    /// Background of a chip, and whether the words around it are hidden (an unrevealed spoiler).
    pub chip: Option<Rgba>,
    pub link: bool,
    /// Per-surface link tones (profile themes); the chat defaults to blue-400/blue-300.
    pub link_color: Option<Rgba>,
    pub link_hover: Option<Rgba>,
    /// `#` headings stay bold but keep the base size (bios, notifications).
    pub flat_headers: bool,
    pub allow_guild_emojis: bool,
}

impl Style {
    pub fn body() -> Self {
        Self {
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            mono: false,
            size: 14.0,
            weight: 400,
            color: Theme::text_secondary(),
            chip: None,
            link: false,
            link_color: None,
            link_hover: None,
            flat_headers: false,
            allow_guild_emojis: true,
        }
    }

    pub fn bio() -> Self {
        Self { flat_headers: true, allow_guild_emojis: false, ..Self::body() }
    }
}

#[derive(Default, Clone)]
pub struct Mentions {
    pub users: Vec<(String, String)>,
    pub labels: Vec<(String,String,String)>,
    pub roles: Vec<(String, String, u32)>,
    pub channels: Vec<(String, String)>,
    pub here: bool,
}

fn mentioned_username(view: &HomeView, mentions: &Mentions, id: &str) -> Option<String> {
    if let Some((_, username)) = mentions.users.iter().find(|(user, name)| user == id && !name.is_empty()) {
        return Some(username.clone());
    }
    let user_id = id.parse::<i64>().ok()?;
    let current = view.data().filter(|data| data.me.id == user_id).map(|data| data.me.username.as_str());
    let cached = view.stores.users.get(id).and_then(|user| user["username"].as_str());
    [current, cached]
        .into_iter()
        .flatten()
        .find(|name| !name.is_empty())
        .map(str::to_owned)
        .or_else(|| view.mention_user_name(user_id, true).filter(|name| !name.is_empty()))
        // Older source-message previews may carry a display name but no username.
        // Render the resolved label and omit the handle tooltip in that case.
        .or_else(|| (!view.selected_mention_label(id, "", &mentions.labels).is_empty()).then(String::new))
}

fn id_of(value: &Value) -> Option<String> {
    match value {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// The `mentions` of a message: an array of users, or an object with users, roles and channels.
pub fn mentions_of(raw: &Value) -> Mentions {
    let users = |rows: &Value| -> Vec<(String, String)> {
        rows.as_array().map_or_else(Vec::new, |rows| {
            rows.iter()
                .filter_map(|user| Some((id_of(&user["id"])?, user["username"].as_str().unwrap_or("").to_owned())))
                .collect()
        })
    };
    if raw.is_array() {
        return Mentions {
            users: users(raw),
            labels: super::message_tools::mention_labels(raw),
            ..Default::default()
        };
    }
    Mentions {
        users: users(&raw["users"]),
        labels: super::message_tools::mention_labels(&raw["users"]),
        roles: raw["roles"].as_array().map_or_else(Vec::new, |rows| {
            rows.iter()
                .filter_map(|role| {
                    Some((
                        id_of(&role["id"])?,
                        role["name"].as_str().unwrap_or("").to_owned(),
                        role["color"].as_u64().unwrap_or(0) as u32,
                    ))
                })
                .collect()
        }),
        channels: raw["channels"].as_array().map_or_else(Vec::new, |rows| {
            rows.iter()
                .filter_map(|channel| {
                    Some((
                        id_of(&channel["id"])?,
                        channel["name"].as_str().unwrap_or("").to_owned(),
                    ))
                })
                .collect()
        }),
        here: raw["mention_here"].as_bool().unwrap_or(false),
    }
}

fn digits_end(text: &str) -> usize {
    text.bytes().take_while(u8::is_ascii_digit).count()
}

/// Only emoji (and spaces): shown large.
fn only_emoji(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.chars().take(41).count() > 40 {
        return false;
    }
    let mut rest = trimmed;
    let mut count = 0;
    while !rest.is_empty() {
        rest = rest.trim_start();
        if rest.is_empty() {
            break;
        }
        if let Some(end) = emoji::guild_emoji_end(rest) {
            rest = &rest[end..];
            count += 1;
            continue;
        }
        let Some(end) = emoji::emoji_len(rest) else { return false };
        rest = &rest[end..];
        count += 1;
    }
    (1..=27).contains(&count)
}

pub struct Flow<'a, 'c> {
    view: &'a mut HomeView,
    cx: &'a mut Context<'c, HomeView>,
    out: Vec<AnyElement>,
    last_line_break: Option<usize>,
    mentions: &'a Mentions,
    key: String,
    counter: usize,
    markdown_depth: usize,
    emoji: f32,
    search_preview: bool,
    selection_text: String,
    menu_message: Option<Rc<Message>>,
}

/// The elements of a message's text, to be children of a wrapping row.
pub fn render<'a, 'c>(
    view: &'a mut HomeView,
    cx: &'a mut Context<'c, HomeView>,
    key: &str,
    content: &str,
    mentions: &'a Mentions,
) -> Vec<AnyElement> {
    render_flow(view, cx, key, content, mentions, Style::body(), None, !key.contains(":component:"), false, None)
}

pub(super) fn render_message(
    view: &mut HomeView,
    cx: &mut Context<HomeView>,
    message: &Message,
    mentions: &Mentions,
    wrap_plain: bool,
    menu_message: Option<Rc<Message>>,
) -> Vec<AnyElement> {
    render_flow(view, cx, &message.id, &message.content, mentions, Style::body(), None, wrap_plain, false, menu_message)
}

/// [`render`] with its own base style (size and colour): bios and other small surfaces.
pub fn render_with<'a, 'c>(
    view: &'a mut HomeView,
    cx: &'a mut Context<'c, HomeView>,
    key: &str,
    content: &str,
    mentions: &'a Mentions,
    base: Style,
) -> Vec<AnyElement> {
    render_sized(view, cx, key, content, mentions, base, None)
}

/// [`render_with`] with a fixed emoji size (the reply preview's `w-4 h-4` pictures) instead of the
/// message body's 20px / 48px for an emoji-only text.
pub fn render_sized<'a, 'c>(
    view: &'a mut HomeView,
    cx: &'a mut Context<'c, HomeView>,
    key: &str,
    content: &str,
    mentions: &'a Mentions,
    base: Style,
    emoji_px: Option<f32>,
) -> Vec<AnyElement> {
    render_flow(view, cx, key, content, mentions, base, emoji_px, false, false, None)
}

pub fn search_preview(
    view: &mut HomeView,
    cx: &mut Context<HomeView>,
    key: &str,
    content: &str,
    mentions: &Mentions,
    ink: Rgba,
    lines: usize,
) -> AnyElement {
    excerpt(view, cx, key, content, mentions, ink, lines, 12., 17., 14.)
}

/// A noninteractive preview for the pin and Thread source. The parent button
/// owns the jump even when its text contains links, emoji or mention chips.
pub(super) fn message_excerpt(
    view: &mut HomeView,
    cx: &mut Context<HomeView>,
    key: &str,
    content: &str,
    mentions: &Mentions,
    ink: Rgba,
    lines: usize,
) -> AnyElement {
    excerpt(view, cx, key, content, mentions, ink, lines, 13., 18., 16.)
}

fn excerpt(
    view: &mut HomeView, cx: &mut Context<HomeView>, key: &str, content: &str,
    mentions: &Mentions, ink: Rgba, lines: usize, size: f32, height: f32, emoji: f32,
) -> AnyElement {
    let content = content.split_whitespace().collect::<Vec<_>>().join(" ");
    let base = Style { size, color: ink, ..Style::body() };
    let row = div().min_w_0().w_full().mt(px(1.0)).text_size(px(size)).line_height(px(height)).text_color(ink);
    if !content.contains(['@', '<', ':']) && plain_body(&content)
        && matches!(markdown::tokenize(&content).as_slice(), [Token::Text(_)])
    {
        row.when(lines == 1, |row| row.truncate())
            .when(lines > 1, |row| row.line_clamp(lines).text_ellipsis())
            .child(content)
            .into_any_element()
    } else {
        // Every word is its own flex item, so only the row may wrap. Flex can reuse a cached
        // size after measuring a word at zero width, which would paint it letter by letter.
        row.max_h(px(height * lines as f32)).overflow_hidden().flex().flex_wrap().whitespace_nowrap()
            .children(render_flow(view, cx, key, &content, mentions, base, Some(emoji), false, true, None))
            .into_any_element()
    }
}

fn render_flow<'a, 'c>(
    view: &'a mut HomeView,
    cx: &'a mut Context<'c, HomeView>,
    key: &str,
    content: &str,
    mentions: &'a Mentions,
    base: Style,
    emoji_px: Option<f32>,
    wrap_plain: bool,
    search_preview: bool,
    menu_message: Option<Rc<Message>>,
) -> Vec<AnyElement> {
    let normalized;
    let text = if content.contains('\r') {
        normalized = content.replace("\r\n", "\n").replace('\r', "");
        normalized.as_str()
    } else {
        content
    };
    let expanded;
    let text = if text.contains(':') {
        expanded = emoji::parse_shortcodes(text);
        expanded.as_str()
    } else {
        text
    };
    let emoji = emoji_px.unwrap_or_else(|| if only_emoji(text) { 48.0 } else { 20.0 });
    let mut flow = Flow {
        view,
        cx,
        out: Vec::new(),
        last_line_break: None,
        mentions,
        key: key.to_owned(),
        counter: 0,
        markdown_depth: 0,
        emoji,
        search_preview,
        selection_text: String::new(),
        menu_message,
    };
    let tokens = markdown::tokenize(text.trim());
    match tokens.as_slice() {
        [Token::Text(plain)] if (wrap_plain || key.contains(":component:"))
            && !(mentions.here && plain.contains("@here"))
            && plain_body(plain) => {
            let element = flow.selectable_text(plain, base, true);
            flow.out.push(element);
        }
        _ => flow.tokens(&tokens, base),
    }
    if flow.view.message_ui.selection.key == key {
        flow.view.message_ui.selection.text = flow.selection_text.clone();
    }
    // a selection over several messages is copied from what each of them showed
    if !search_preview && !flow.view.message_ui.selection.key.is_empty() {
        let shown = flow.selection_text.clone();
        flow.view.message_ui.selection.texts.insert(key.to_owned(), shown);
    }
    flow.out
}

fn plain_body(text: &str) -> bool {
    !text.contains('<')
        && !text.contains("  ")
        && !text.contains(|character: char| character.is_whitespace() && character != ' ')
        && matches!(emoji::segments(text).as_slice(), [Segment::Text(_)])
}

/// Bio-style text: each line is its own wrapping row, like CSS `white-space: pre-line`. The flow's
/// full-width newline spacer resolves to `auto` inside content-sized panels (the bio card), where it
/// has no width and therefore never wraps; splitting the lines here does not depend on that width.
pub fn pre_line<'a, 'c>(
    view: &'a mut HomeView,
    cx: &'a mut Context<'c, HomeView>,
    key: &str,
    content: &str,
    base: Style,
    line_height: f32,
) -> gpui::Div {
    let mut column = div()
        .w_full()
        .flex_none()
        .flex()
        .flex_col()
        .text_size(px(base.size))
        .line_height(px(line_height))
        .text_color(base.color);
    for (index, line) in content.split('\n').enumerate() {
        let rows = render_with(&mut *view, &mut *cx, &format!("{key}:{index}"), line, &Mentions::default(), base);
        column = column.child(
            div()
                .w_full()
                .flex_none()
                .flex()
                .flex_wrap()
                .items_center()
                .min_h(px(line_height))
                .children(rows),
        );
    }
    column
}

impl Flow<'_, '_> {
    fn styled(&self, text: &str, style: Style) -> gpui::Div {
        let mut element = div()
            .text_size(px(style.size))
            .text_color(style.color)
            // Selectable spans supply their own StyledText child. Even an empty TextElement
            // reserves a line, so do not prepend one to those spans.
            .when(!text.is_empty(), |element| element.child(SharedString::from(text.to_owned())));
        if style.bold || style.weight >= 600 {
            element = element.font_weight(FontWeight::BOLD);
        } else if style.weight >= 500 {
            // Mention chips inherit the message font, including in previews.
            element = element.font_weight(FontWeight::MEDIUM);
        }
        if style.italic {
            element = element.italic();
        }
        if style.underline || style.link {
            element = element.underline();
        }
        if style.strike {
            element = element.line_through();
        }
        if style.mono {
            element = element.font_family("Consolas").text_left();
        }
        if let Some(background) = style.chip {
            element = element.bg(background).rounded(px(4.0)).px(px(2.0));
        }
        element.when(style.link, |element| {
            let hover = style.link_hover.unwrap_or_else(|| gpui::rgb(BLUE_300));
            element.hover(move |style| style.text_color(hover))
        })
    }

    fn newline(&mut self) {
        self.selection_text.push('\n');
        let blank = self.last_line_break == Some(self.out.len());
        // A break after a populated row only wraps. A consecutive break also
        // needs a line box at the text container's line height.
        self.out.push(
            div().w_full().flex_none()
                .when(blank, |line| line.child("\u{200b}"))
                .when(!blank, |line| line.h(px(0.0)))
                .into_any_element(),
        );
        self.last_line_break = Some(self.out.len());
    }

    fn words(&mut self, text: &str, style: Style) {
        for (index, line) in text.split('\n').enumerate() {
            if index > 0 {
                self.newline();
            }
            for word in line.split_inclusive(' ') {
                let element = self.selectable(word, style);
                self.out.push(element);
            }
        }
    }

    /// Reuse the shaped glyph layout for character-accurate selection; no polling or extra entity
    /// per word. Each callback uses the layout painted for this very element.
    fn selectable(&mut self, text: &str, style: Style) -> AnyElement {
        self.selectable_text(text, style, false)
    }

    fn selectable_text(&mut self, text: &str, style: Style, wrapped: bool) -> AnyElement {
        let left = crate::i18n::rtl() && (style.link || style.mono || !crate::i18n::content_rtl(text));
        let message_key = self.key.split(":component:").next().unwrap_or_default();
        if message_key.is_empty() || !(message_key.bytes().all(|byte| byte.is_ascii_digit()) || message_key.starts_with("ephemeral-")) {
            // A preview wraps between words only. Letting an ordinary word shrink or wrap inside
            // itself is what painted it letter by letter; just the long ones (links) may break.
            let whole = self.search_preview && !wrapped && text.chars().count() <= 24;
            return self.styled(text, style)
                .when(left, |span| span.text_left())
                .max_w_full()
                .when(whole, |span| span.flex_none().whitespace_nowrap())
                .when(!whole, |span| span.min_w_0().whitespace_normal())
                .when(wrapped, |span| span.w_full().min_w_0())
                .into_any_element();
        }
        let start = self.selection_text.len();
        self.selection_text.push_str(text);
        let end = self.selection_text.len();
        let selected = &self.view.message_ui.selection;
        let range = selected.span_for(&self.key).unwrap_or(0..0);
        let mut shaped = gpui::StyledText::new(text.to_owned());
        // A word the selection covers entirely is painted as its whole box (trailing space and full line
        // height included), so adjacent words form one solid band like the web; only the first and last
        // word of a selection are highlighted glyph by glyph.
        let covered = !wrapped && style.chip.is_none() && range.start <= start && range.end >= end && start < end;
        if !covered && range.start < end && range.end > start {
            let span = range.start.max(start) - start..range.end.min(end) - start;
            if text.is_char_boundary(span.start) && text.is_char_boundary(span.end) {
                shaped = shaped.with_highlights([(span, gpui::HighlightStyle { background_color: Some(Theme::selection().into()), ..Default::default() })]);
            }
        }
        let down_layout = shaped.layout().clone();
        let move_layout = shaped.layout().clone();
        let key = self.key.clone();
        let move_key = key.clone();
        let select_key = key.clone();
        let link = style.link;
        self.styled("", style).id(SharedString::from(format!("select-{key}-{start}")))
            .when(left, |span| span.text_left())
            .max_w_full().min_w_0().whitespace_normal()
            .when(covered, |span| span.bg(Theme::selection()))
            .when(wrapped, |span| span.w_full().min_w_0())
            .debug_selector(|| if style.chip.is_some() && text == "@here" {
                format!("message-here-{key}-{start}")
            } else {
                format!("message-text-{key}-{start}")
            })
            .cursor(if link {gpui::CursorStyle::PointingHand} else {gpui::CursorStyle::IBeam}).child(shaped)
            .on_mouse_down(gpui::MouseButton::Left, self.cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                let index = start + down_layout.index_for_position(event.position).unwrap_or_else(|index| index);
                let selection = &mut this.message_ui.selection;
                if event.modifiers.shift && !selection.key.is_empty() {
                    // shift+click extends the selection, into another message too
                    selection.head_key = if selection.key == select_key { String::new() } else { select_key.clone() };
                    selection.head = index;
                } else {
                    selection.key = select_key.clone();
                    selection.anchor = index;
                    selection.head_key = String::new();
                    selection.head = index;
                    selection.texts.clear();
                }
                selection.dragging = true;
                window.focus(&this.focus_handle); if !link {cx.stop_propagation();} cx.notify();
            }))
            .on_mouse_move(self.cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                let selection = &mut this.message_ui.selection;
                if selection.dragging && !selection.key.is_empty() && event.pressed_button == Some(gpui::MouseButton::Left) {
                    // the pointer may be over another message than the one the selection started in
                    let index = start + move_layout.index_for_position(event.position).unwrap_or_else(|index| index);
                    let head_key = if selection.key == move_key { String::new() } else { move_key.clone() };
                    if index != selection.head || head_key != selection.head_key { selection.head = index; selection.head_key = head_key; cx.notify(); }
                }
            }))
            .into_any_element()
    }

    fn picture(&mut self, url: &str, animated:bool) {
        let size = self.emoji;
        let image = self.view.images.get_fit_playing(url, size as u32, animated, self.cx);
        let key=format!("inline-emoji-{}-{}",self.key,self.counter);
        self.counter+=1;
        let element = match image {
            Some(image) => crate::media::picture(image,key)
                .size(px(size))
                .flex_none()
                .object_fit(ObjectFit::Contain)
                .mx(px(1.0))
                .into_any_element(),
            None => div().size(px(size)).flex_none().mx(px(1.0)).into_any_element(),
        };
        self.out.push(element);
    }

    /// A guild emoji with React's `GuildEmojiRenderer` tooltip: the emoji at 48px, `:name:` and the guild it
    /// belongs to (when the viewer has it).
    fn guild_picture(&mut self, id: &str, name: &str, animated: bool) {
        use crate::ui::tooltip::{RichLabel, Side, SimpleTooltip};
        let source = self.view.stores.guild_emojis.iter()
            .find(|(_, emojis)| emojis.get(id).is_some_and(|row| row["available"].as_bool().unwrap_or(true)));
        let url = source.and_then(|(_, emojis)| emojis.get(id)?["image_url"].as_str())
            .filter(|url| !url.is_empty()).map(str::to_owned)
            .unwrap_or_else(|| emoji::guild_emoji_url(id, animated));
        let guild_name = source
            .and_then(|(guild, _)| self.view.data()?.guilds.iter().find(|item| &item.id == guild).map(|item| item.name.clone()));
        self.picture(&url, animated);
        let Some(inline) = self.out.pop() else { return };
        // the line under `:name:` (as "… reacted with :x:" in the reaction card): whose emoji it is
        let origin = SharedString::from(match &guild_name {
            Some(guild) => crate::i18n::format("chat.serverEmojiFrom", &[("guild", guild)]),
            None => crate::i18n::tr("chat.serverEmoji").to_owned(),
        });
        let big = self.view.images.get_fit_playing(&url, 32, animated, self.cx);
        let label_name = SharedString::from(format!(":{name}:"));
        let key = SharedString::from(format!("guild-emoji-tip-{}-{}", self.key, self.counter));
        let label: RichLabel = std::rc::Rc::new(move |window: &gpui::Window| {
            use crate::ui::tooltip::text_width;
            // the same card as the reaction hover card (`reaction_hover.rs`): `py-2.5 px-4`, rounded-xl, strong
            // border, overlay surface and the big soft shadow; a 32px picture, `gap-3`, 12/18 text
            let name_width = text_width(window, &label_name, 12.0, FontWeight::MEDIUM);
            let guild_width = text_width(window, &origin, 12.0, FontWeight::NORMAL);
            let width = (16.0 + 32.0 + 12.0 + name_width.max(guild_width).min(180.0) + 16.0 + 2.0).max(128.0);
            let height = 10.0 * 2.0 + 36.0 + 2.0;
            let picture = match big.clone() {
                Some(image) => gpui::img(image).size(px(32.0)).object_fit(ObjectFit::Contain).into_any_element(),
                None => div().into_any_element(),
            };
            let card = div()
                .w(px(width))
                .h(px(height))
                .py(px(10.0))
                .px(px(16.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(Theme::border_strong())
                .bg(Theme::surface_overlay())
                .shadow(vec![gpui::BoxShadow {
                    color: crate::theme::alpha(crate::theme::tw::black(), 0.35).into(),
                    offset: gpui::point(px(0.0), px(10.0)),
                    blur_radius: px(25.0),
                    spread_radius: px(0.0),
                }])
                .flex().items_center().gap(px(12.0))
                .child(div().size(px(32.0)).flex_none().flex().items_center().justify_center().child(picture))
                .child(
                    div().flex_1().min_w_0().text_size(px(12.0)).line_height(px(18.0)).text_color(Theme::text_secondary())
                        .child(div().whitespace_nowrap().font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::text_primary())
                            .child(label_name.clone()))
                        .child(div().truncate().text_color(Theme::text_muted()).child(origin.clone())),
                )
                .into_any_element();
            (card, width, height)
        });
        let title = SharedString::from(format!(":{name}:"));
        let picture = div().id(key.clone()).flex_none()
            .debug_selector(|| format!("guild-emoji-{id}"))
            .when_some(self.menu_message.clone(), |picture, message| {
                let emoji_id = id.to_owned();
                picture.on_mouse_down(gpui::MouseButton::Right, self.cx.listener(
                    move |this, event: &gpui::MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.show_targeted_message_menu((*message).clone(), None, Some(&emoji_id), event.position, window, cx);
                    },
                ))
            })
            .rich_tooltip(key, title, Side::Top, label)
            .child(inline);
        self.out.push(picture.into_any_element());
        self.counter += 1;
    }

    fn unicode_text(&mut self, text: &str, style: Style) {
        for segment in emoji::segments(text) {
            match segment {
                Segment::Text(text) => self.words(text, style),
                Segment::Emoji(native) => { self.selection_text.push_str(native); self.picture(&emoji::twemoji_url(native),false); },
            }
        }
    }

    /// Plain text with guild emoji, then Twemoji.
    fn emoji_text(&mut self, text: &str, style: Style) {
        if !style.allow_guild_emojis {
            self.unicode_text(text, style);
            return;
        }
        let mut rest = text;
        while let Some(open) = rest.find('<') {
            let candidate = &rest[open..];
            let animated = candidate.starts_with("<a:");
            let body = if animated {
                candidate.get(3..)
            } else {
                candidate.strip_prefix("<:")
            };
            let parsed = body.and_then(|body| {
                let colon = body.find(':')?;
                let digits = digits_end(&body[colon + 1..]);
                let valid = colon > 0 && digits > 0 && body[colon + 1 + digits..].starts_with('>');
                valid.then(|| {
                    (
                        &body[colon + 1..colon + 1 + digits],
                        candidate.len() - body.len() + colon + 2 + digits,
                        &body[..colon],
                    )
                })
            });
            match parsed {
                Some((id, len, name)) => {
                    self.unicode_text(&rest[..open], style);
                    self.selection_text.push_str(&candidate[..len]);
                    self.guild_picture(id, name, animated);
                    rest = &rest[open + len..];
                }
                None => {
                    self.unicode_text(&rest[..=open], style);
                    rest = &rest[open + 1..];
                }
            }
        }
        self.unicode_text(rest, style);
    }

    fn chip(&mut self, label: &str, color: Rgba, background: Rgba, style: Style) {
        let element = self
            .selectable(
                label,
                Style {
                    color,
                    chip: Some(background),
                    weight: 500,
                    underline: false,
                    strike: false,
                    ..style
                },
            );
        self.out.push(element);
    }

    fn channel_mention(&mut self, id: &str, style: Style, dim_bg: Rgba) {
        let find = |categories: &[crate::app_api::ChannelCategory]| {
            categories.iter().flat_map(|category| &category.channels)
                .find(|row| row.id == id && super::message_policy::channel_has_permission(
                    row.effective_permissions, super::message_policy::VIEW_CHANNEL,
                ))
                .map(|row| (row.name.clone(), row.channel_type.clone()))
        };
        let target = match self.view.server.as_ref().map(|state| &state.channels) {
            Some(crate::home::Fetch::Ready(categories)) => find(categories),
            _ => self.view.open_scope().and_then(|(guild, _)| find(&self.view.known_channels(guild.as_deref()?)?)),
        };
        let name = self.mentions.channels.iter()
            .find(|(channel, name)| channel == id && !name.is_empty())
            .map(|(_, name)| name.as_str())
            .or_else(|| target.as_ref().map(|(name, _)| name.as_str()));
        let Some(name) = name else {
            self.chip(&format!("#{}", crate::i18n::tr("mention.unknownChannel")), Theme::text_muted(), dim_bg, style);
            return;
        };
        let label = format!("#{name}");
        let ink = gpui::rgb(BLUE_300);
        let bg = Rgba { a: 0.25, ..gpui::rgb(BLUE_500) };
        if let Some((_, kind)) = target.as_ref().filter(|(_, kind)| !self.search_preview && matches!(kind.as_str(), "rules" | "text" | "announcement" | "stage" | "forum" | "thread" | "url")) {
            let channel = id.to_owned();
            let key = format!("channel-mention-{}-{}", self.key, self.counter);
            self.counter += 1;
            // Copy still yields #name, including when the visible prefix is an icon.
            self.selection_text.push_str(&label);
            let chip = Style { color: ink, chip: Some(bg), weight: 500, ..style };
            let label = if let Some(path) = super::message_policy::channel_mention_icon(kind) {
                self.styled("", chip)
                    .max_w_full().min_w_0().flex().items_center().gap(px(4.))
                    .child(div().debug_selector(|| format!("mention-icon-{kind}")).flex_none()
                        .child(crate::ui::icon(path, style.size, ink)))
                    .child(div().min_w_0().child(name.to_owned()))
            } else {
                self.styled(&label, chip)
            };
            let kind = kind.clone();
            let element = label
                .id(SharedString::from(key))
                .debug_selector(|| format!("channel-mention-{id}"))
                .cursor_pointer().hover(|style| style.underline())
                .on_click(self.cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    match kind.as_str() {
                        "url" => this.request_channel_url(channel.clone(), cx),
                        "forum" => this.open_forum_channel_by_user(channel.clone(), cx),
                        _ => this.open_channel_by_user(channel.clone(), cx),
                    }
                }));
            self.out.push(element.into_any_element());
        } else {
            self.chip(&label, ink, bg, style);
        }
    }

    /// Mentions, channels and timestamps of a text token.
    fn rich_text(&mut self, text: &str, style: Style) {
        use crate::ui::tooltip::SimpleTooltip;
        let accent = Rgba {
            a: 1.0,
            ..gpui::rgb(ACCENT)
        };
        let accent_bg = Rgba {
            a: 0.15,
            ..gpui::rgb(ACCENT)
        };
        let dim_bg = Rgba {
            a: 0.5,
            ..Theme::surface_inset()
        };
        let mut rest = text;
        loop {
            let Some(open) = rest
                .char_indices()
                .find(|(_, ch)| matches!(ch, '<' | '@'))
                .map(|(at, _)| at)
            else {
                break;
            };
            let tail = &rest[open..];
            if let Some((id, _)) = tail.strip_prefix("<#").and_then(|body| body.split_once('>')) {
                if let Some((guild, key)) = self.view.guild_destination(id) {
                    self.emoji_text(&rest[..open],style);
                    let label = format!("#{}",crate::i18n::tr(key));
                    if self.search_preview || self.view.message_ui.read_only {
                        self.chip(&label, accent, accent_bg, style);
                    } else {
                        let target=id.to_owned();
                        let key=SharedString::from(format!("guild-destination-{}-{}",self.key,self.counter));
                        self.counter+=1;
                        self.selection_text.push_str(&label);
                        self.out.push(self.styled(&label,Style {color:accent,chip:Some(accent_bg),weight:500,..style})
                            .id(key).debug_selector(|| format!("guild-destination-{id}"))
                            .cursor_pointer().hover(|s|s.underline())
                            .on_click(self.cx.listener(move |view,_,_,cx|{
                                cx.stop_propagation();
                                view.go_to_destination(&guild,&target,cx);
                            })).into_any_element());
                    }
                    rest=&tail[3+id.len()..];
                    continue;
                }
            }
            if let Some((path, id, len)) = markdown::command_mention(tail) {
                if rest[..open].ends_with('\\') {
                    self.emoji_text(&rest[..open - 1], style);
                    self.words(&tail[..len], style);
                } else {
                    self.emoji_text(&rest[..open], style);
                    let label = format!("/{path}");
                    if self.search_preview {
                        self.chip(&label, accent, accent_bg, style);
                    } else {
                        let key = format!("command-mention-{}-{}", self.key, self.counter);
                        self.counter += 1;
                        self.selection_text.push_str(&label);
                        let (id, path) = (id.to_owned(), path.to_owned());
                        let element = self.styled(&label, Style { color: accent, chip: Some(accent_bg), weight: 500, ..style })
                            .debug_selector(move || format!("message-command-mention-{label}"))
                            .id(SharedString::from(key)).cursor_pointer().hover(|style| style.underline())
                            .on_click(self.cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.open_command_mention(id.clone(), path.clone(), window, cx);
                            }));
                        self.out.push(element.into_any_element());
                    }
                }
                rest = &tail[len..];
                continue;
            }
            // A verified broadcast must not turn mail addresses or longer names into mentions.
            if let Some(after) = tail.strip_prefix("@here") {
                let before = &text[..text.len() - tail.len()];
                if self.mentions.here
                    && before.chars().next_back().is_none_or(char::is_whitespace)
                    && after.chars().next().is_none_or(|c| c.is_whitespace() || ".,!?:;…،؟)]}".contains(c))
                {
                    self.emoji_text(&rest[..open], style);
                    self.chip("@here", accent, accent_bg, style);
                    rest = after;
                    continue;
                }
            }
            let (kind, body) = if let Some(body) = tail.strip_prefix("<@&") {
                ('r', body)
            } else if let Some(body) = tail.strip_prefix("<@!").or_else(|| tail.strip_prefix("<@")) {
                ('u', body)
            } else if let Some(body) = tail.strip_prefix("<#") {
                ('c', body)
            } else if let Some(body) = tail.strip_prefix("<t:") {
                ('t', body)
            } else {
                // A guild emoji has to reach `emoji_text` whole.
                let whole = (tail.starts_with("<:") || tail.starts_with("<a:"))
                    .then(|| tail.find('>'))
                    .flatten();
                let end = whole.map_or(open + 1, |close| open + close + 1);
                self.emoji_text(&rest[..end], style);
                rest = &rest[end..];
                continue;
            };
            let negative = kind == 't' && body.starts_with('-');
            let number_start = usize::from(negative);
            let digits = digits_end(&body[number_start..]) + number_start;
            let close = body[digits..].find('>').map(|at| at + digits);
            let format_ok = kind == 't'
                && close.is_some_and(|close| {
                    let suffix = &body[digits..close];
                    suffix.is_empty()
                        || (suffix.len() == 2 && suffix.starts_with(':') && "tTdDfFR".contains(&suffix[1..]))
                });
            let valid = digits > number_start && close.is_some() && (format_ok || close == Some(digits));
            if !valid {
                self.emoji_text(&rest[..=open], style);
                rest = &rest[open + 1..];
                continue;
            }
            let close = close.unwrap_or(digits);
            self.emoji_text(&rest[..open], style);
            let id = &body[..digits];
            match kind {
                'u' => match mentioned_username(self.view, self.mentions, id) {
                    Some(name) => {
                        let label = format!("@{}",self.view.selected_mention_label(id,&name,&self.mentions.labels));
                        if let Some(user) = id.parse::<i64>().ok().filter(|id| *id > 0 && !self.search_preview && !self.view.message_ui.read_only) {
                            let own = self.view.data().is_some_and(|data| data.me.id == user);
                            let key = format!("user-mention-{}-{}", self.key, self.counter);
                            self.counter += 1;
                            self.selection_text.push_str(&label);
                            self.out.push(self.styled(&label, Style { color: accent, chip: Some(accent_bg), weight: 500, ..style })
                                .debug_selector(move || format!("message-user-mention-{label}"))
                                .id(SharedString::from(key)).cursor_pointer().hover(|style| style.underline())
                                .on_click(self.cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                                    cx.stop_propagation();
                                    this.open_user_popover(user, own, gpui::Bounds { origin: event.position(), size: gpui::size(px(0.0), px(0.0)) }, cx);
                                }))
                                .when(!name.trim().is_empty(), |el| el.simple_tooltip(
                                    format!("mention-username-{user}-{}", self.counter), format!("@{name}")))
                                .into_any_element());
                        } else {
                            self.chip(&label, accent, accent_bg, style);
                        }
                    }
                    None => self.chip(
                        &format!("@{}", crate::i18n::tr("mention.unknownUser")),
                        Theme::text_muted(),
                        dim_bg,
                        style,
                    ),
                },
                'r' => match self.mentions.roles.iter().find(|role| role.0 == id && !role.1.trim().is_empty()).cloned()
                    .or_else(|| {
                        let guild = self.view.open_scope()?.0?;
                        let name = self.view.composer_role_name(&guild, id)?.trim();
                        (!name.is_empty()).then(|| (id.to_owned(), name.to_owned(), 0))
                    }) {
                    Some((role, name, color)) => {
                        let label = format!("@{name}");
                        let (ink, background) = if color == 0 { (accent, accent_bg) } else {
                            (gpui::rgb(color), Rgba { a: 0.2, ..gpui::rgb(color) })
                        };
                        if !self.search_preview && self.view.open_scope().is_some_and(|(guild, _)| guild.is_some()) && !self.view.message_ui.read_only {
                            let key = format!("role-mention-{}-{}", self.key, self.counter);
                            self.counter += 1;
                            self.selection_text.push_str(&label);
                            self.out.push(self.styled(&label, Style { color: ink, chip: Some(background), weight: 500, ..style })
                                .id(SharedString::from(key)).cursor_pointer().hover(|style| style.underline())
                                .on_click(self.cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.open_chat_role_members(role.clone(), name.clone(), color, cx);
                                })).into_any_element());
                        } else {
                            self.chip(&label, ink, background, style);
                        }
                    }
                    None => self.chip(&format!("@{}", crate::i18n::tr("mention.unknownRole")), Theme::text_muted(), dim_bg, style),
                },
                'c' => self.channel_mention(id, style, dim_bg),
                _ => {
                    let format = body[digits..close].strip_prefix(':').unwrap_or("f");
                    let label = id.parse::<i64>().ok()
                        .and_then(|value| chrono::DateTime::from_timestamp(value, 0))
                        .map(|time| crate::dates::chat_timestamp(&time.with_timezone(&chrono::Local), format))
                        .unwrap_or_else(|| tail[..close + 4].to_owned());
                    self.chip(&label, Theme::text_secondary(), Theme::surface_raised(), style);
                }
            }
            rest = &body[close + 1..];
        }
        self.emoji_text(rest, style);
    }

    // Bound both recursive parsing and the element tree GPUI will lay out and paint.
    // All child formats share the same limit, even when block and inline styles alternate.
    fn child(&mut self, fragment: Fragment<'_>, style: Style) {
        let tokens = match fragment {
            Fragment::Plain(text) => return self.rich_text(text, style),
            Fragment::Markdown(text) | Fragment::Blocks(text) if self.markdown_depth >= MAX_MARKDOWN_DEPTH => {
                return self.words(text, style);
            }
            Fragment::Markdown(text) => markdown::tokenize(text),
            Fragment::Blocks(text) => markdown::tokenize_blocks(text),
        };
        self.tokens(&tokens, style);
    }

    fn nested(&mut self, fragment: Fragment<'_>, style: Style) -> Vec<AnyElement> {
        let outer = std::mem::take(&mut self.out);
        let outer_line_break = self.last_line_break.take();
        self.child(fragment, style);
        self.last_line_break = outer_line_break;
        std::mem::replace(&mut self.out, outer)
    }

    fn row(&self, children: Vec<AnyElement>) -> gpui::Div {
        div().w_full().flex().flex_wrap().items_center().children(children)
    }

    fn block(&mut self, content: &str, style: Style, top: f32, bottom: f32) {
        let children = self.nested(Fragment::Blocks(content), style);
        let element = self.row(children).mt(px(top)).mb(px(bottom)).into_any_element();
        self.out.push(element);
    }

    fn quote(&mut self, content: &str, style: Style, bar: f32, tinted: bool) {
        let children = self.nested(Fragment::Blocks(content), style);
        let mut element = div()
            .w_full()
            .flex()
            .when(crate::i18n::content_rtl(content), |row| row.flex_row_reverse())
            .my(px(4.0))
            .child(div().w(px(bar)).flex_none().h_full().bg(Theme::border_default()))
            .child(self.row(children)
                .when(crate::i18n::content_rtl(content), |row| row.pr(px(12.0)))
                .when(!crate::i18n::content_rtl(content), |row| row.pl(px(12.0)))
                .py(px(bar)));
        if tinted {
            element = element
                .bg(Rgba {
                    a: 0.3,
                    ..Theme::surface_overlay()
                })
                .rounded(px(4.0));
        }
        self.out.push(element.into_any_element());
    }

    fn code_block(&mut self, content: &str, lang: Option<&str>) {
        use crate::ui::tooltip::SimpleTooltip;

        let key = format!("{}:code:{}", self.key, self.counter);
        self.counter += 1;
        let lines: Vec<&str> = content.trim_end_matches('\n').split('\n').collect();
        let expanded = self.view.revealed.contains(&key);
        let long = lines.len() > MAX_CODE_LINES;
        let shown: Vec<&str> = if long && !expanded {
            lines[..MAX_CODE_LINES].to_vec()
        } else {
            lines.clone()
        };
        let body: Vec<AnyElement> = shown
            .iter()
            .map(|line| {
                div()
                    .h(px(21.0))
                    .text_left()
                    .whitespace_nowrap()
                    .child(SharedString::from(if line.is_empty() {
                        " ".to_owned()
                    } else {
                        (*line).to_owned()
                    }))
                    .into_any_element()
            })
            .collect();
        let copy = content.to_owned();
        let copy_key = key.clone();
        let copied = self.view.message_ui.code_copy_feedback.contains_key(&copy_key);
        let (icon, color, label) = if copied {
            ("icons/code-copied.svg", crate::theme::tw::green_400(), "common.copied")
        } else {
            ("icons/code-copy.svg", Theme::text_tertiary(), "common.copy")
        };
        let mut block = div()
            .w_full()
            .my(px(8.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_raised())
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(30.0))
                    .px(px(12.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(Rgba {
                        a: 0.5,
                        ..Theme::surface_inset()
                    })
                    .border_b_1()
                    .border_color(Theme::border_default())
                    .font_family("Consolas")
                    .text_size(px(12.0))
                    .text_color(Theme::text_tertiary())
                    .child(SharedString::from(lang.unwrap_or("text").to_owned()))
                    .child(
                        div()
                            .id(ElementId::Name(SharedString::from(format!("copy-{key}"))))
                            .debug_selector(|| "code-copy-button".into())
                            .size(px(24.0))
                            .rounded(px(4.0))
                            .flex().items_center().justify_center()
                            .cursor_pointer()
                            .hover(|style| style.bg(Theme::interactive_active()))
                            .child(crate::ui::icon(icon, 16.0, color))
                            .simple_tooltip(format!("code-copy-tip-{key}"), crate::i18n::tr(label))
                            .on_click(self.cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy.clone()));
                                let key = copy_key.clone();
                                let reset = cx.spawn(async move |view, cx| {
                                    cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
                                    let _ = view.update(cx, |this, cx| {
                                        this.message_ui.code_copy_feedback.remove(&key);
                                        cx.notify();
                                    });
                                });
                                this.message_ui.code_copy_feedback.insert(copy_key.clone(), reset);
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .p(px(12.0))
                    .font_family("Consolas")
                    .text_size(px(14.0))
                    .text_color(gpui::rgb(CODE_TEXT))
                    .flex()
                    .flex_col()
                    .children(body),
            );
        if long {
            let label = if expanded {
                crate::i18n::tr("messageComponents.showLess").to_owned()
            } else {
                format!(
                    "{} ({})",
                    crate::i18n::tr("messageComponents.showMore"),
                    lines.len() - MAX_CODE_LINES
                )
            };
            let toggle = key.clone();
            block = block.child(
                div()
                    .id(ElementId::Name(SharedString::from(format!("more-{key}"))))
                    .m(px(12.0))
                    .mt(px(0.0))
                    .h(px(28.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.0))
                    .bg(Theme::surface_inset())
                    .text_size(px(12.0))
                    .text_color(Theme::text_secondary())
                    .cursor_pointer()
                    .child(SharedString::from(label))
                    .on_click(self.cx.listener(move |this, _, _, cx| {
                        if !this.revealed.remove(&toggle) {
                            this.revealed.insert(toggle.clone());
                        }
                        cx.notify();
                    })),
            );
        }
        self.out.push(block.into_any_element());
    }

    fn tokens(&mut self, tokens: &[Token], style: Style) {
        self.markdown_depth += 1;
        for token in tokens {
            match token {
                Token::Text(text) => self.rich_text(text, style),
                Token::Bold(content) => self.child(Fragment::Markdown(content), Style { bold: true, ..style }),
                Token::Italic(content) => self.child(Fragment::Markdown(content), Style { italic: true, ..style }),
                Token::Underline(content) => self.child(
                    Fragment::Markdown(content),
                    Style {
                        underline: true,
                        ..style
                    },
                ),
                Token::Strikethrough(content) => self.child(
                    Fragment::Markdown(content),
                    Style {
                        strike: true,
                        color: Theme::text_tertiary(),
                        ..style
                    },
                ),
                Token::Spoiler(content) => {
                    let key = format!("{}:{}", self.key, self.counter);
                    self.counter += 1;
                    let shown = self.view.revealed.contains(&key);
                    let chip = Style {
                        chip: Some(Rgba { a: 0.5, ..Theme::surface_inset() }),
                        ..style
                    };
                    let children = self.nested(Fragment::Markdown(content), chip);
                    // Keep the text's layout, but let only the cover receive
                    // pointer events until reveal, including over nested links.
                    let element = div()
                        .id(ElementId::Name(SharedString::from(format!("spoiler-{key}"))))
                        .debug_selector({ let key = key.clone(); move || format!("spoiler-{key}") })
                        .cursor_pointer()
                        .max_w_full()
                        .min_w_0()
                        .when(!shown, |cover| cover.rounded(px(4.0)).bg(Theme::interactive_active()))
                        .child(div()
                            .flex().flex_wrap().items_center().min_w_0()
                            .when(!shown, |body| body.invisible())
                            .children(children))
                        .on_click(self.cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if !this.revealed.remove(&key) {
                                this.revealed.insert(key.clone());
                            }
                            cx.notify();
                        }));
                    self.out.push(element.into_any_element());
                }
                Token::Code(content) => {
                    let code = Style {
                        size: style.size * 0.85,
                        mono: true,
                        color: gpui::rgb(CODE_PINK),
                        chip: Some(Theme::surface_overlay()),
                        weight: 400,
                        ..style
                    };
                    let element = div().px(px(4.0)).child(self.selectable(content, code)).into_any_element();
                    self.out.push(element);
                }
                Token::CodeBlock { content, lang } => self.code_block(content, lang.as_deref()),
                Token::Header { content, level } => {
                    let (size, weight, top, bottom) = match level {
                        1 => (20.0, 700, 8.0, 4.0),
                        2 => (18.0, 700, 8.0, 4.0),
                        _ => (16.0, 600, 6.0, 2.0),
                    };
                    if style.flat_headers {
                        self.block(content, Style { weight: 700, ..style }, 0.0, 0.0);
                    } else {
                        self.block(content, Style { size, weight, ..style }, top, bottom);
                    }
                }
                Token::Subtext(content) => self.block(
                    content,
                    Style {
                        size: 12.0,
                        color: Theme::text_muted(),
                        ..style
                    },
                    0.0,
                    0.0,
                ),
                Token::Quote(content) => self.quote(
                    content,
                    Style {
                        color: Theme::text_secondary(),
                        ..style
                    },
                    2.0,
                    false,
                ),
                Token::BlockQuote(content) => self.quote(
                    content,
                    Style {
                        color: Theme::text_secondary(),
                        ..style
                    },
                    4.0,
                    true,
                ),
                Token::MdLink { text, url } => self.link(Fragment::Markdown(text), url, style),
                Token::Url(url) => self.link(Fragment::Plain(url), url, style),
            }
        }
        self.markdown_depth -= 1;
    }

    fn link(&mut self, label: Fragment<'_>, url: &str, style: Style) {
        let safe = reqwest::Url::parse(url).ok().is_some_and(|url| {
            matches!(url.scheme(), "http" | "https") && url.host_str().is_some()
        });
        if !safe {
            self.child(label, style);
            return;
        }
        let ink = style.link_color.unwrap_or_else(|| gpui::rgb(BLUE_400));
        let children = self.nested(
            label,
            Style {
                color: ink,
                link: true,
                ..style
            },
        );
        if self.search_preview {
            self.out.extend(children);
            return;
        }
        for child in children {
            let target = url.to_owned();
            let selection_key = self.key.clone();
            let key = format!("link-{}:{}", self.key, self.counter);
            self.counter += 1;
            self.out.push(
                div()
                    .id(ElementId::Name(SharedString::from(key)))
                    .flex_none()
                    .min_w_0()
                    .max_w_full()
                    .cursor_pointer()
                    .child(child)
                    // Keep the link's click handler, but don't let the page clear the
                    // text selection that just started inside the link.
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(self.cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if this.message_ui.selection.key == selection_key
                            && !this.message_ui.selection.range().is_empty()
                        {
                            return;
                        }
                        this.confirm_external_url(target.clone(), cx);
                    }))
                    .into_any_element(),
            );
        }
    }
}
