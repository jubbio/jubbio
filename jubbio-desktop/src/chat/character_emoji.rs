//! Built-in Jubbio emoji. Only these stable tokens resolve to bundled SVGs.
use gpui::{App, Global, RenderImage};
use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

pub(crate) const PREFIX: &str = "jubbio-character://";

pub(super) struct Character {
    pub name: &'static str,
    pub token: &'static str,
    svg: &'static [u8],
}

impl Character {
    /// Keep the local picker aliases in sync with emojiSpriteData.ts.
    pub(super) fn keywords(&self) -> Vec<String> {
        let (name, reaction) = self.name.split_once('_').expect("built-in character and reaction");
        let character = if name == "fasul" { "fasül" } else { name };
        let meaning = match reaction {
            "love" => "kalp",
            "wink" => "göz kırp",
            _ => "şaşkın",
        };
        ["jubbio", character, reaction, meaning].map(str::to_owned).into()
    }
}

macro_rules! character {
    ($name:literal) => {
        Character {
            name: $name,
            token: concat!(":", $name, ":"),
            svg: include_bytes!(concat!(env!("JUBBIO_SHARED_SRC"), "/assets/characters/", $name, ".svg")),
        }
    };
}

pub(super) const PACK: &[Character] = &[
    character!("jubik_wink"),
    character!("jubik_love"),
    character!("jubik_wow"),
    character!("fasul_wink"),
    character!("fasul_love"),
    character!("fasul_wow"),
    character!("topalak_wink"),
    character!("topalak_love"),
    character!("topalak_wow"),
];

pub(super) fn matching(text: &str) -> Option<&'static Character> {
    if !text.starts_with(':') {
        return None;
    }
    PACK.iter().find(|item| text.starts_with(item.token))
}

pub(super) fn by_token(text: &str) -> Option<&'static Character> {
    matching(text).filter(|item| item.token.len() == text.len())
}

/// Ignore URLs, code spans and the interior of guild emoji, as in the web composer.
pub(super) fn protected_len(rest: &str) -> Option<usize> {
    if rest.starts_with("https://") || rest.starts_with("http://") {
        return Some(
            rest.find(|c: char| c.is_whitespace() || matches!(c, '<' | '>'))
                .unwrap_or(rest.len()),
        );
    }
    let end = if rest.starts_with('<') {
        rest.find('>')? + 1
    } else if rest.starts_with('`') {
        rest[1..].find('`')? + 2
    } else if let Some(escaped) = rest.strip_prefix("&lt;:").or_else(|| rest.strip_prefix("&lt;a:")) {
        let (name, tail) = escaped.split_once(':')?;
        let (id, _) = tail.split_once("&gt;")?;
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        rest.len() - tail.len() + id.len() + 4
    } else {
        return None;
    };
    (!rest[..end].contains('\n')).then_some(end)
}

// Nine fixed entries per app. Never feed a path or URL derived from a message to the file system.
#[derive(Clone, Default)]
pub(crate) struct Drawings(Rc<RefCell<HashMap<&'static str, Arc<RenderImage>>>>);

impl Global for Drawings {}

impl Drawings {
    pub(crate) fn for_app(cx: &mut App) -> Self {
        cx.default_global::<Self>().clone()
    }

    pub(crate) fn get(&self, name: &str) -> Option<Arc<RenderImage>> {
        if let Some(image) = self.0.borrow().get(name) {
            return Some(image.clone());
        }
        let item = PACK.iter().find(|item| item.name == name)?;
        let mut image = crate::media::rasterize_svg(item.svg, 96)?;
        for pixel in image.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        let ready = Arc::new(RenderImage::new([image::Frame::new(image)]));
        self.0.borrow_mut().insert(item.name, ready.clone());
        Some(ready)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::emoji::{self, Segment};

    #[test]
    fn all_nine_are_local_searchable_and_round_trip_without_an_id() {
        let cache = Drawings::default();
        assert_eq!(PACK.len(), 9);
        for item in PACK {
            assert!(cache.get(item.name).is_some());
            assert_eq!(emoji::native(item.name), Some(item.token));
            assert_eq!(emoji::parse_shortcodes(item.token), item.token);
            assert_eq!(emoji::to_shortcodes(item.token), item.token);
            assert_eq!(emoji::reaction_for_send(item.token), item.token);
            assert_eq!(emoji::twemoji_url(item.token), format!("{PREFIX}{}", item.name));
            assert_eq!(emoji::segments(item.token), vec![Segment::Emoji(item.token)]);
            assert!(crate::chat::emoji_picker::sprites::find_native(item.token).is_some());
        }
        assert_eq!(cache.0.borrow().len(), 9);
        assert!(cache.get("../anything").is_none());
    }

    #[test]
    fn picker_finds_each_character_by_the_web_aliases() {
        for (term, suffix) in [("kalp", "_love"), ("göz kırp", "_wink"), ("şaşkın", "_wow"), ("fasül", "fasul_")] {
            let matches = crate::chat::emoji_picker::sprites::search(term);
            let pack: Vec<_> = matches.into_iter().filter(|item| by_token(&item.native).is_some()).collect();
            assert_eq!(pack.len(), 3, "{term}");
            assert!(pack.into_iter().all(|item| item.name.contains(suffix)));
        }
    }

    #[test]
    fn literal_markup_and_unknown_names_are_not_resolved() {
        let value =
            "https://example.test/:jubik_love: <:jubik_love:23> `:fasul_wink:` :jubik_unknown: &lt;a:topalak_wow:3&gt;";
        assert_eq!(emoji::segments(value), vec![Segment::Text(value)]);
        assert_eq!(protected_len("&lt;:bad: :jubik_love: &gt;"), None);
        assert_eq!(protected_len("&lt;a:jubik_wow:31&gt;rest"), Some("&lt;a:jubik_wow:31&gt;".len()));
        assert_eq!(
            emoji::segments("x:jubik_love::fasul_wink:y"),
            vec![
                Segment::Text("x"),
                Segment::Emoji(":jubik_love:"),
                Segment::Emoji(":fasul_wink:"),
                Segment::Text("y"),
            ]
        );
    }
}
