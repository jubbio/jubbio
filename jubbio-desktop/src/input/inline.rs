//! Inline presentation keeps wire text intact. Each emoji image and each mention (`<@id>`, `<@&id>`, `<#id>`)
//! is one editing unit; offsets are translated for the caret, selections, clipboard and IME.
use super::*;

#[derive(Clone)]
pub(super) struct Emoji {
    pub source: Range<usize>,
    pub shown: Range<usize>,
    pub url: String,
    pub animated: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Tone {
    /// Selected slash commands use a taller pill than mentions.
    Command,
    /// Users, roles, `@everyone` / `@here`: `bg-accent-subtle text-accent-primary-text`.
    Mention,
    /// Channels: `bg-blue-500/25 text-blue-400`.
    Channel,
}

/// A styled range in the displayed text.
#[derive(Clone, Debug)]
pub(super) struct Styled {
    pub shown: Range<usize>,
    pub tone: Tone,
    pub icon: Option<&'static str>,
}

/// Paint the local SVG in the space reserved before the name, without changing the wire token.
pub(super) fn channel_icon(
    path: &'static str, origin: Point<Pixels>, height: Pixels, window: &mut Window, cx: &mut App,
) -> gpui::AnyElement {
    let edge = px(14.);
    let mut icon = crate::ui::icon(path, 14., super::inline_ink(Tone::Channel)).into_any_element();
    icon.prepaint_as_root(
        point(origin.x + px(1.), origin.y + (height - edge) / 2.),
        size(gpui::AvailableSpace::Definite(edge), gpui::AvailableSpace::Definite(edge)),
        window, cx,
    );
    icon
}

#[derive(Default)]
pub(super) struct Display {
    pub source: SharedString,
    pub text: SharedString,
    pub emojis: Vec<Emoji>,
    pub styled: Vec<Styled>,
    /// Every atomic unit as (source range, shown range), in order.
    pub spans: Vec<(Range<usize>, Range<usize>)>,
}

/// The length of a `<@id>`, `<@&id>` or `<#id>` token at the start of `rest`.
fn mention_len(rest: &str) -> Option<usize> {
    let bytes = rest.as_bytes();
    if bytes.len() < 4 || bytes[0] != b'<' { return None; }
    let skip = match (bytes[1], bytes[2]) {
        (b'@', b'&') => 3,
        (b'@', _) | (b'#', _) => 2,
        _ => return None,
    };
    let digits = rest[skip..].bytes().take_while(u8::is_ascii_digit).count();
    (digits > 0 && bytes.get(skip + digits) == Some(&b'>')).then_some(skip + digits + 1)
}

/// `@everyone` / `@here` words in `text` (typed as plain text, so they only get the pill style).
fn special_words(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    for word in ["@here"] {
        for (at, _) in text.match_indices(word) {
            let end = at + word.len();
            let before = text[..at].chars().next_back().is_none_or(|c| !c.is_alphanumeric() && c != '_');
            let after = text[end..].chars().next().is_none_or(|c| !c.is_alphanumeric() && c != '_');
            if before && after { found.push(at..end); }
        }
    }
    found
}

impl Display {
    #[cfg(test)]
    pub fn new(source: SharedString) -> Self {
        Self::with_urls(source, &Default::default())
    }

    #[cfg(test)]
    fn with_urls(source: SharedString, urls: &std::collections::HashMap<String, (String, bool)>) -> Self {
        Self::build(source, urls, &Default::default(), true)
    }

    /// `labels` maps a mention token to the text shown for it (`<@42>` to `@Atlas`); a token without a label stays
    /// raw and editable. `emojis` off keeps emoji tokens as text (the wrapped editor draws no images).
    pub fn build(
        source: SharedString,
        urls: &std::collections::HashMap<String, (String, bool)>,
        labels: &MentionLabels,
        emojis_on: bool,
    ) -> Self {
        use crate::chat::emoji::{self, Segment};
        // Reserve half an em on either side without adding spaces to the submitted command.
        if source.starts_with('/') && labels.text.contains_key(&source[..]) {
            let text: SharedString = format!("\u{2002}{source}\u{2002}").into();
            let shown = 0..text.len();
            return Self {
                spans: vec![(0..source.len(), shown.clone())],
                styled: vec![Styled { shown, tone: Tone::Command, icon: None }],
                text,
                source,
                ..Default::default()
            };
        }
        let mut text = String::new();
        let mut emojis = Vec::new();
        let mut styled = Vec::new();
        let mut spans = Vec::new();
        let mut at = 0;
        while at < source.len() {
            if let Some(len) = mention_len(&source[at..]) {
                let token = &source[at..at + len];
                match labels.text.get(token) {
                    Some(label) => {
                        let start = text.len();
                        // a hair space on each side reserves the pill's horizontal padding (React `px-0.5`)
                        text.push('\u{200A}');
                        let icon = labels.icons.get(token).copied();
                        if icon.is_some() {
                            text.push_str("\u{2003}\u{2060}");
                            text.push_str(label.strip_prefix('#').unwrap_or(label));
                        } else {
                            text.push_str(label);
                        }
                        text.push('\u{200A}');
                        spans.push((at..at + len, start..text.len()));
                        let tone = if token.starts_with("<#") { Tone::Channel } else { Tone::Mention };
                        styled.push(Styled { shown: start..text.len(), tone, icon });
                    }
                    None => text.push_str(token),
                }
                at += len;
                continue;
            }
            if emojis_on {
                if let Some((id, _, len)) = emoji::guild_emoji(&source[at..]) {
                    if let Some((url, animated)) = urls.get(id) {
                        Self::push(&mut text, &mut emojis, &mut spans, at..at + len, url.clone(), *animated);
                    } else {
                        // React leaves unavailable/unknown guild tokens editable as text.
                        text.push_str(&source[at..at + len]);
                    }
                    at += len;
                    continue;
                }
            }
            // Skip an unrecognized '<' before looking for the next token.
            let end = if source.as_bytes()[at] == b'<' {
                source[at + 1..].find('<').map_or(source.len(), |n| at + 1 + n)
            } else {
                source[at..].find('<').map_or(source.len(), |n| at + n)
            };
            // a mention token may start inside this stretch (`<` right after the first byte)
            let end = end.max(at + 1).min(source.len());
            if emojis_on {
                for segment in emoji::segments(&source[at..end]) {
                    match segment {
                        Segment::Text(s) => { text.push_str(s); at += s.len(); }
                        Segment::Emoji(s) => {
                            Self::push(&mut text, &mut emojis, &mut spans, at..at + s.len(), emoji::twemoji_url(s), false);
                            at += s.len();
                        }
                    }
                }
            } else {
                text.push_str(&source[at..end]);
                at = end;
            }
        }
        for range in special_words(&text) {
            if !styled.iter().any(|s: &Styled| s.shown.start < range.end && range.start < s.shown.end) {
                styled.push(Styled { shown: range, tone: Tone::Mention, icon: None });
            }
        }
        styled.sort_by_key(|s| s.shown.start);
        Self { source, text: text.into(), emojis, styled, spans }
    }

    fn push(text: &mut String, emojis: &mut Vec<Emoji>, spans: &mut Vec<(Range<usize>, Range<usize>)>, source: Range<usize>, url: String, animated: bool) {
        let start = text.len();
        // 1.5 em reserves the same 20px inline image space as the React composer at 14px.
        text.push_str("\u{2003}\u{2002}");
        spans.push((source.clone(), start..text.len()));
        emojis.push(Emoji { source, shown: start..text.len(), url, animated });
    }

    pub fn to_shown(&self, offset: usize) -> usize {
        let mut delta = 0isize;
        for (source, shown) in &self.spans {
            if offset < source.start { break; }
            if offset < source.end { return shown.start; }
            delta += shown.len() as isize - source.len() as isize;
        }
        (offset as isize + delta).max(0) as usize
    }

    pub fn to_source(&self, offset: usize) -> usize {
        let mut delta = 0isize;
        for (source, shown) in &self.spans {
            if offset < shown.start { break; }
            if offset < shown.end {
                return if offset - shown.start < shown.len() / 2 { source.start } else { source.end };
            }
            delta += source.len() as isize - shown.len() as isize;
        }
        boundary::clamp(&self.source, (offset as isize + delta).max(0) as usize)
    }

    #[cfg(test)]
    fn unit_around(&self, offset: usize) -> Option<&Range<usize>> {
        self.spans.iter().map(|(source, _)| source).find(|source| source.start < offset && offset < source.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_unicode_and_consecutive_guild_emojis_preserve_source_offsets() {
        let source: SharedString = "ş👋🏽<a:dance:123><:ok:456>z".into();
        let urls = [
            ("123".to_owned(), ("https://cdn.example/123.gif".to_owned(), true)),
            ("456".to_owned(), ("https://cdn.example/456.png".to_owned(), false)),
        ].into();
        let display = Display::with_urls(source.clone(), &urls);
        assert_eq!(display.emojis.len(), 3);
        for emoji in &display.emojis {
            assert_eq!(display.to_source(display.to_shown(emoji.source.start)), emoji.source.start);
            assert_eq!(display.to_source(display.to_shown(emoji.source.end)), emoji.source.end);
        }
        assert_eq!(display.to_source(display.text.len()), source.len());
        assert!(display.emojis[1].animated);
    }

    #[test]
    fn malformed_tokens_and_multibyte_text_do_not_disappear() {
        let display = Display::new("şüğ <nope> <:bad:id> <a:broken <:unknown:999>".into());
        assert!(display.emojis.is_empty());
        assert_eq!(display.text, display.source);
    }

    #[test]
    fn mentions_show_their_label_and_map_offsets_both_ways() {
        let source: SharedString = "hi <@145> and <@&548015323215831040> <#7> @here!".into();
        let labels = [
            ("<@145>".to_owned(), "@Atlas Belli".to_owned()),
            ("<@&548015323215831040>".to_owned(), "@Geliştirici Ekibi".to_owned()),
            ("<#7>".to_owned(), "#genel".to_owned()),
        ].into();
        let labels = MentionLabels { text: labels, ..Default::default() };
        let display = Display::build(source.clone(), &Default::default(), &labels, false);
        assert_eq!(display.text, "hi \u{200A}@Atlas Belli\u{200A} and \u{200A}@Geliştirici Ekibi\u{200A} \u{200A}#genel\u{200A} @here!");
        assert_eq!(display.styled.len(), 4);
        assert_eq!(display.styled[1].tone, Tone::Mention);
        let role = &display.spans[1].0;
        assert_eq!(&source[role.clone()], "<@&548015323215831040>");
        assert_eq!(display.unit_around(role.start + 3), Some(role));
        assert_eq!(display.to_source(display.to_shown(role.end)), role.end);
        let token = display.spans[0].0.clone();
        assert_eq!(&source[token.clone()], "<@145>");
        assert_eq!(display.to_source(display.to_shown(token.end)), token.end);
        assert_eq!(display.to_source(display.text.len()), source.len());
        assert_eq!(display.unit_around(token.start + 2), Some(&token));
    }

    #[gpui::test]
    fn channel_icon_preserves_one_editing_unit_and_wire_offsets(cx: &mut gpui::TestAppContext) {
        cx.update(jubbio_ui::init);
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut input = TextInput::new("", false, cx).with_inline_emojis().with_composer_mode();
            input.set_text("a <#7>", cx);
            input.set_mention_labels(MentionLabels {
                text: [("<#7>".to_owned(), "#belgeler".to_owned())].into(),
                icons: [("<#7>".to_owned(), crate::url_channel::ICON)].into(),
            });
            input
        });
        cx.update(|window, cx| {
            window.draw(cx).clear();
            view.update(cx, |input, cx| {
                let display = input.display();
                assert_eq!(display.styled[0].icon, Some(crate::url_channel::ICON));
                assert!(display.text.contains("belgeler") && !display.text.contains('#'));
                assert_eq!(display.unit_around(4), Some(&(2..6)));
                assert_eq!(display.to_source(display.text.len()), 6);
                drop(display);
                assert_eq!(input.text(), "a <#7>");
                assert_eq!(input.previous_boundary(6), 2);
                assert_eq!(input.next_boundary(2), 6);
                input.move_to(6, cx);
                input.backspace(&Backspace, window, cx);
                assert_eq!(input.text(), "a ");
            });
        });
    }

    #[test]
    fn selected_slash_command_padding_preserves_editing_offsets() {
        let labels = [("/help".to_owned(), "/help".to_owned())].into();
        let labels = MentionLabels { text: labels, ..Default::default() };
        let display = Display::build("/help".into(), &Default::default(), &labels, true);
        assert_eq!(display.text, "\u{2002}/help\u{2002}");
        assert_eq!(display.to_source(display.text.len()), 5);
        assert_eq!(display.to_shown(5), display.text.len());
        assert_eq!(display.unit_around(2), Some(&(0..5)));
        assert_eq!(display.styled[0].tone, Tone::Command);
        assert!(Display::new("/help".into()).styled.is_empty());
    }

    #[test]
    fn unlabelled_mentions_stay_raw() {
        let display = Display::build("<@9> <@&3>".into(), &Default::default(), &Default::default(), false);
        assert_eq!(display.text, "<@9> <@&3>");
        assert!(display.spans.is_empty());
    }

    #[test]
    fn server_asset_url_overrides_the_legacy_cdn_path() {
        let urls = [("123".to_owned(), ("https://cdn.example/custom.gif".to_owned(), true))].into();
        let display = Display::with_urls("<:custom:123>".into(), &urls);
        assert_eq!(display.emojis[0].url, "https://cdn.example/custom.gif");
        assert!(display.emojis[0].animated);
    }
}
