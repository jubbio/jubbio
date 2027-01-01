//! System emoji data: `emoji_data.tsv` is generated from `emoji-datasource-twitter`, the same
//! source as the web's `src/data/emojiSpriteData.ts` (short names, aliases, skin tones).
//! Stored messages use `:shortcode:`, the UI shows Twemoji.
use std::collections::HashMap;
use std::sync::OnceLock;

const DATA: &str = include_str!("emoji_data.tsv");
const TWEMOJI_BASE: &str = "https://cdn.jsdelivr.net/gh/twitter/twemoji@14.0.2/assets/72x72/";
const VARIATION_SELECTOR: char = '\u{fe0f}';
const ZERO_WIDTH_JOINER: char = '\u{200d}';

struct Table {
    natives: HashMap<&'static str, String>,
    shortcodes: HashMap<String, &'static str>,
    longest: usize,
}

fn native_of(unified: &str) -> String {
    unified
        .split('-')
        .filter_map(|point| char::from_u32(u32::from_str_radix(point, 16).ok()?))
        .collect()
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut natives = HashMap::new();
        let mut shortcodes = HashMap::new();
        let mut longest = 1;
        for line in DATA.lines() {
            let mut fields = line.split('\t');
            let (Some(kind), Some(name), Some(unified)) = (fields.next(), fields.next(), fields.next()) else {
                continue;
            };
            let native = native_of(unified);
            longest = longest.max(native.chars().count());
            if kind != "A" {
                let bare: String = native.chars().filter(|c| *c != VARIATION_SELECTOR).collect();
                shortcodes.entry(bare).or_insert(name);
                shortcodes.entry(native.clone()).or_insert(name);
            }
            natives.insert(name, native);
        }
        for item in super::character_emoji::PACK {
            natives.insert(item.name, item.token.to_owned());
        }
        Table {
            natives,
            shortcodes,
            longest,
        }
    })
}

pub fn native(shortcode: &str) -> Option<&'static str> {
    table().natives.get(shortcode).map(String::as_str)
}

pub(super) fn complete_names(query: &str) -> Vec<(&'static str, &'static str)> {
    let mut results = table().natives.iter()
        .filter(|(name, _)| name.contains(query))
        .map(|(name, native)| (*name, native.as_str()))
        .collect::<Vec<_>>();
    results.sort_unstable_by_key(|(name, _)| (!name.starts_with(query), *name));
    results.truncate(12);
    results
}

/// Guild emoji token at the start of `text`: `(id, animated, total token length)`.
pub fn guild_emoji(text: &str) -> Option<(&str, bool, usize)> {
    let animated = text.starts_with("<a:");
    let rest = text.strip_prefix("<a:").or_else(|| text.strip_prefix("<:"))?;
    let skipped = text.len() - rest.len();
    let colon = rest.find(':')?;
    let name = &rest[..colon];
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return None;
    }
    let id = &rest[colon + 1..];
    let close = id.find('>')?;
    (close > 0 && id[..close].bytes().all(|b| b.is_ascii_digit()))
        .then_some((&id[..close], animated, skipped + colon + 1 + close + 1))
}

pub fn guild_emoji_end(text: &str) -> Option<usize> {
    guild_emoji(text).map(|(_, _, end)| end)
}

/// `:smile:` to native emoji. Guild emoji patterns and URLs stay untouched.
pub fn parse_shortcodes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while let Some(ch) = text[index..].chars().next() {
        let rest = &text[index..];
        if rest.starts_with("http://") || rest.starts_with("https://") {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            out.push_str(&rest[..end]);
            index += end;
            continue;
        }
        if ch == '<' {
            if let Some(end) = guild_emoji_end(rest) {
                out.push_str(&rest[..end]);
                index += end;
                continue;
            }
        }
        if ch == ':' {
            let name_len = rest[1..]
                .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '-')))
                .unwrap_or(rest.len() - 1);
            if name_len > 0 && rest[1 + name_len..].starts_with(':') {
                if let Some(emoji) = native(&rest[1..1 + name_len]) {
                    out.push_str(emoji);
                    index += name_len + 2;
                    continue;
                }
            }
        }
        out.push(ch);
        index += ch.len_utf8();
    }
    out
}

/// Byte length of the emoji at the start of `text`: the longest table match, then every `<ZWJ> emoji` joined to it.
/// The table lists single emoji, but a ZWJ sequence (👩‍🎤 woman singer = 👩 + ZWJ + 🎤, 👩‍🔧, 🧑‍🎓…) is one picture:
/// without this the parts were drawn side by side (👩 🎤) and the joiner was lost.
pub(super) fn emoji_len(text: &str) -> Option<usize> {
    if let Some(item) = super::character_emoji::matching(text) {
        return Some(item.token.len());
    }
    let mut len = table_match_len(text)?;
    loop {
        let mut joiner = len;
        if text[joiner..].starts_with(VARIATION_SELECTOR) {
            joiner += VARIATION_SELECTOR.len_utf8();
        }
        if !text[joiner..].starts_with(ZERO_WIDTH_JOINER) {
            break;
        }
        let next = joiner + ZERO_WIDTH_JOINER.len_utf8();
        match table_match_len(&text[next..]) {
            Some(part) => len = next + part,
            None => break,
        }
    }
    // a trailing variation selector belongs to the picture
    if text[len..].starts_with(VARIATION_SELECTOR) {
        len += VARIATION_SELECTOR.len_utf8();
    }
    Some(len)
}

/// Byte length of the longest table match at the start of `text`.
fn table_match_len(text: &str) -> Option<usize> {
    let mut chars = text.char_indices();
    let (_, first) = chars.next()?;
    if first.is_ascii() {
        let second = text[first.len_utf8()..].chars().next();
        if !matches!(second, Some(VARIATION_SELECTOR | '\u{20e3}')) {
            return None;
        }
    }
    let table = table();
    let limit = text.char_indices().nth(table.longest).map_or(text.len(), |(at, _)| at);
    let mut ends = std::iter::once(limit).chain(
        text[..limit].char_indices().rev().map(|(at, _)| at).take_while(|&at| at > 0),
    );
    ends.find(|end| {
        let candidate = &text[..*end];
        table.shortcodes.contains_key(candidate)
            || (candidate.contains(VARIATION_SELECTOR)
                && table.shortcodes.contains_key(candidate.replace(VARIATION_SELECTOR, "").as_str()))
    })
}

#[derive(Debug, Clone, PartialEq)]
pub enum Segment<'a> {
    Text(&'a str),
    Emoji(&'a str),
}

pub fn segments(text: &str) -> Vec<Segment<'_>> {
    let mut out = Vec::new();
    let (mut start, mut index) = (0, 0);
    let characters = text.contains(":jubik_") || text.contains(":fasul_") || text.contains(":topalak_");
    while index < text.len() {
        if characters {
            if let Some(len) = super::character_emoji::protected_len(&text[index..]) {
                index += len;
                continue;
            }
        }
        if let Some(len) = emoji_len(&text[index..]) {
            if start < index {
                out.push(Segment::Text(&text[start..index]));
            }
            out.push(Segment::Emoji(&text[index..index + len]));
            index += len;
            start = index;
        } else {
            index += text[index..].chars().next().map_or(1, char::len_utf8);
        }
    }
    if start < text.len() {
        out.push(Segment::Text(&text[start..]));
    }
    out
}

/// Native emoji to `:shortcode:` before sending, as the backend stores (web: `unicodeToShortcode`).
pub fn to_shortcodes(text: &str) -> String {
    segments(text)
        .into_iter()
        .map(|segment| match segment {
            Segment::Text(text) => text.to_owned(),
            Segment::Emoji(emoji) => {
                let table = table();
                table
                    .shortcodes
                    .get(emoji)
                    .or_else(|| table.shortcodes.get(&emoji.replace(VARIATION_SELECTOR, "")))
                    .map_or_else(|| emoji.to_owned(), |name| format!(":{name}:"))
            }
        })
        .collect()
}

/// Reaction payloads: system emoji as `:shortcode:`, guild emoji as `<:name:id>`.
pub fn reaction_for_send(emoji: &str) -> String {
    let emoji = emoji.trim();
    if guild_emoji_end(emoji).is_some() || emoji.starts_with(':') {
        emoji.to_owned()
    } else {
        to_shortcodes(emoji)
    }
}

pub fn twemoji_url(emoji: &str) -> String {
    if let Some(item) = super::character_emoji::by_token(emoji) {
        return format!("{}{}", super::character_emoji::PREFIX, item.name);
    }
    let keep_selector = emoji.contains(ZERO_WIDTH_JOINER);
    let code: Vec<String> = emoji
        .chars()
        .filter(|c| keep_selector || *c != VARIATION_SELECTOR)
        .map(|c| format!("{:x}", c as u32))
        .collect();
    format!("{TWEMOJI_BASE}{}.png", code.join("-"))
}

pub fn guild_emoji_url(id: &str, animated: bool) -> String {
    let ext = if animated { "gif" } else { "png" };
    format!("https://cdn.jubbio.com/emojis/{id}.{ext}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zwj_sequences_are_one_emoji() {
        for sequence in ["👩‍🎤", "👩‍🔧", "🧑‍🎓", "👩‍🎓"] {
            assert_eq!(segments(sequence), vec![Segment::Emoji(sequence)], "{sequence:?}");
        }
        assert_eq!(twemoji_url("👩‍🎤"), format!("{TWEMOJI_BASE}1f469-200d-1f3a4.png"));
        assert_eq!(segments("a👩 b"), vec![Segment::Text("a"), Segment::Emoji("👩"), Segment::Text(" b")]);
    }

    #[test]
    fn shortcodes_convert_both_ways_and_protect_urls_and_guild_emoji() {
        assert_eq!(parse_shortcodes("selam :thumbsup: :nope:"), "selam 👍 :nope:");
        assert_eq!(parse_shortcodes("https://a.b/:smile:"), "https://a.b/:smile:");
        assert_eq!(parse_shortcodes("<:smile:12>"), "<:smile:12>");
        assert_eq!(parse_shortcodes(":wave-3:"), "👋🏼");
        assert_eq!(to_shortcodes("selam 👍"), "selam :+1:");
        assert_eq!(to_shortcodes("👋🏼"), ":wave-3:");
    }

    #[test]
    fn segments_keep_zwj_sequences_and_keycaps_whole() {
        assert_eq!(
            segments("a👨‍👩‍👧b"),
            vec![Segment::Text("a"), Segment::Emoji("👨‍👩‍👧"), Segment::Text("b")]
        );
        assert_eq!(segments("1️⃣"), vec![Segment::Emoji("1️⃣")]);
        assert_eq!(segments("plain #1"), vec![Segment::Text("plain #1")]);
        assert_eq!(
            segments("çığ Şükrü ❤️👋🏼 köprü"),
            vec![
                Segment::Text("çığ Şükrü "),
                Segment::Emoji("❤️"),
                Segment::Emoji("👋🏼"),
                Segment::Text(" köprü"),
            ]
        );
    }

    #[test]
    fn twemoji_file_names_follow_the_library() {
        assert!(twemoji_url("❤️").ends_with("/2764.png"));
        assert!(twemoji_url("👍").ends_with("/1f44d.png"));
    }

    #[test]
    fn reactions_are_never_sent_as_unicode() {
        assert_eq!(reaction_for_send("👍"), ":+1:");
        assert_eq!(reaction_for_send("<a:party:12>"), "<a:party:12>");
    }
}
