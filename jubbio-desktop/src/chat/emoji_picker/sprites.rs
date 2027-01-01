//! Twemoji sprite data of the picker (web `src/data/emojiSpriteData.ts`): the categories, search
//! and skin tones come from `emoji_picker_data.tsv`, generated from the same `emoji-datasource-
//! twitter` package with the web's filtering and ordering. Pictures are cut out of the same sprite
//! sheet the web uses (32px, or 64px on sharp screens) and cached as ready-to-draw images.
use gpui::RenderImage;
use image::Frame;
use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
};

const DATA: &str = include_str!("../emoji_picker_data.tsv");
/// The sheet is a 62x62 grid; every cell is `size + 2` pixels (1px padding around the emoji).
const GRID: u32 = 62;

pub const SKIN_TONE_MODIFIERS: [&str; 5] = ["1F3FB", "1F3FC", "1F3FD", "1F3FE", "1F3FF"];

pub struct SpriteEmoji {
    pub name: String,
    pub native: String,
    pub x: u32,
    pub y: u32,
    /// `(tone modifier, unified, x, y)`
    pub skins: Vec<(String, String, u32, u32)>,
    pub keywords: Vec<String>,
}

pub struct SpriteCategory {
    pub key: &'static str,
    /// The emoji shown on the category button.
    pub label: &'static str,
    /// Catalog key of the category title.
    pub name: &'static str,
    pub emojis: Vec<SpriteEmoji>,
}

const CONFIG: [(&str, &str, &str); 9] = [
    ("smileys", "😊", "chat.emojiCategories.smileys"),
    ("gestures", "👋", "chat.emojiCategories.gestures"),
    ("animals", "🐶", "chat.emojiCategories.animals"),
    ("food", "🍕", "chat.emojiCategories.food"),
    ("activities", "⚽", "chat.emojiCategories.activities"),
    ("travel", "✈️", "chat.emojiCategories.travel"),
    ("objects", "💡", "chat.emojiCategories.objects"),
    ("symbols", "❤️", "chat.emojiCategories.symbols"),
    ("flags", "🏁", "chat.emojiCategories.flags"),
];

fn native_of(unified: &str) -> String {
    unified
        .split('-')
        .filter_map(|point| char::from_u32(u32::from_str_radix(point, 16).ok()?))
        .collect()
}

pub fn categories() -> &'static [SpriteCategory] {
    static CATEGORIES: OnceLock<Vec<SpriteCategory>> = OnceLock::new();
    CATEGORIES.get_or_init(|| {
        let mut categories: Vec<SpriteCategory> = CONFIG
            .iter()
            .map(|(key, label, name)| SpriteCategory { key, label, name, emojis: Vec::new() })
            .collect();
        for line in DATA.lines() {
            let fields: Vec<&str> = line.split('\t').collect();
            if fields.len() < 7 {
                continue;
            }
            let Some(category) = categories.iter_mut().find(|category| category.key == fields[0]) else { continue };
            let skins = fields[5]
                .split(';')
                .filter(|skin| !skin.is_empty())
                .filter_map(|skin| {
                    let mut parts = skin.split(':');
                    Some((parts.next()?.to_owned(), parts.next()?.to_owned(), parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
                })
                .collect();
            category.emojis.push(SpriteEmoji {
                native: native_of(fields[2]),
                name: fields[1].to_owned(),
                x: fields[3].parse().unwrap_or(0),
                y: fields[4].parse().unwrap_or(0),
                skins,
                keywords: fields[6].split(',').map(str::to_owned).collect(),
            });
        }
        categories.insert(0, SpriteCategory {
            key: "jubbio", label: ":jubik_wink:", name: "Jubbio",
            emojis: crate::chat::character_emoji::PACK.iter().map(|item| SpriteEmoji {
                name: item.name.to_owned(), native: item.token.to_owned(), x: 0, y: 0,
                skins: Vec::new(), keywords: item.keywords(),
            }).collect(),
        });
        categories
    })
}

/// Web `searchSpriteEmojis`: short name or any keyword contains the query, at most 48 results.
pub fn search(query: &str) -> Vec<&'static SpriteEmoji> {
    let query = query.to_lowercase();
    categories()
        .iter()
        .flat_map(|category| category.emojis.iter())
        .filter(|emoji| emoji.name.contains(&query) || emoji.keywords.iter().any(|keyword| keyword.contains(&query)))
        .take(48)
        .collect()
}

pub fn find_native(native: &str) -> Option<&'static SpriteEmoji> {
    static INDEX: OnceLock<HashMap<String, &'static SpriteEmoji>> = OnceLock::new();
    INDEX
        .get_or_init(|| {
            let mut index = HashMap::new();
            for emoji in categories().iter().flat_map(|category| category.emojis.iter()) {
                index.insert(emoji.native.clone(), emoji);
                for (_, unified, _, _) in &emoji.skins {
                    index.insert(native_of(unified), emoji);
                }
            }
            index
        })
        .get(native)
        .copied()
}

/// Render the same small emoji atlas as web reactionSprite, including skin variants.
pub(crate) fn reaction_image(native: &str, cx: &mut gpui::App) -> Option<Arc<RenderImage>> {
    sprite_image(native, false, cx)
}

/// Use the larger sheet for scalable canvas items while sharing reaction glyph selection.
pub(crate) fn sprite_image(native: &str, hidpi: bool, cx: &mut gpui::App) -> Option<Arc<RenderImage>> {
    if let Some(item) = crate::chat::character_emoji::by_token(native) {
        return crate::chat::character_emoji::Drawings::for_app(cx).get(item.name);
    }
    let emoji = find_native(native)?;
    let (x, y) = if native == emoji.native {
        (emoji.x, emoji.y)
    } else {
        let (_, _, x, y) = emoji.skins.iter().find(|(_, unified, _, _)| native_of(unified) == native)?;
        (*x, *y)
    };
    Sheet::for_display(hidpi, cx).cell(x, y)
}

impl SpriteEmoji {
    /// Sheet position, with the skin tone applied when the emoji has one (web `getSpritePosition`).
    pub fn position(&self, tone: &str) -> (u32, u32) {
        if !tone.is_empty() {
            if let Some((_, _, x, y)) = self.skins.iter().find(|(modifier, _, _, _)| modifier == tone) {
                return (*x, *y);
            }
        }
        (self.x, self.y)
    }

    /// Web `getNativeWithSkinTone`.
    pub fn native_with_tone(&self, tone: &str) -> String {
        if !tone.is_empty() {
            if let Some((_, unified, _, _)) = self.skins.iter().find(|(modifier, _, _, _)| modifier == tone) {
                return native_of(unified);
            }
        }
        self.native.clone()
    }
}

// ---------------------------------------------------------------------------
// Sprite sheet
// ---------------------------------------------------------------------------

type CellKey = (bool, u32, u32);
#[derive(Clone, Default)]
struct Cells(std::rc::Rc<std::cell::RefCell<HashMap<CellKey, (u64, Arc<RenderImage>)>>>, u64);
impl gpui::Global for Cells {}

pub(super) struct Sheet {
    hidpi: bool,
    data: &'static [u8],
    cells: Cells,
}

impl Sheet {
    pub(super) fn for_display(hidpi: bool, cx: &mut gpui::App) -> Self {
        let cache = cx.default_global::<Cells>();
        cache.1 = cache.1.wrapping_add(1);
        let cells = cache.clone();
        // Keep the visible grid, its overscan and a small scroll-back margin.
        // Retire old atlas entries only after this frame has built its elements.
        if cells.0.borrow().len() > 192 {
            let cache = cells.clone();
            cx.defer(move |cx| {
                let mut entries = cache.0.borrow_mut();
                let mut oldest: Vec<_> = entries.iter()
                    .filter(|(_, (frame, _))| *frame < cache.1)
                    .map(|(key, (frame, _))| (*frame, *key))
                    .collect();
                oldest.sort_unstable();
                for (_, key) in oldest.into_iter().take(entries.len().saturating_sub(192)) {
                    if let Some((_, image)) = entries.remove(&key) {
                        cx.drop_image(image, None);
                    }
                }
            });
        }
        let name = if hidpi { "twemoji-sheet-64.cells" } else { "twemoji-sheet-32.cells" };
        Self { hidpi, data: crate::embedded_asset(name).expect("packed emoji sheet"), cells }
    }

    fn decode(data: &[u8], x: u32, y: u32) -> Option<image::RgbaImage> {
        if x >= GRID || y >= GRID { return None; }
        let index = ((y * GRID + x) * 4) as usize;
        let offsets = data.get(index..index + 8)?;
        let start = u32::from_le_bytes(offsets[..4].try_into().ok()?) as usize;
        let end = u32::from_le_bytes(offsets[4..].try_into().ok()?) as usize;
        let image = image::load_from_memory_with_format(data.get(start..end)?, image::ImageFormat::Png).ok()?;
        Some(image.into_rgba8())
    }

    pub(super) fn cell(&self, x: u32, y: u32) -> Option<Arc<RenderImage>> {
        let mut entries = self.cells.0.borrow_mut();
        let key = (self.hidpi, x, y);
        if let Some((frame, image)) = entries.get_mut(&key) {
            *frame = self.cells.1;
            return Some(image.clone());
        }
        let mut pixels = Self::decode(self.data, x, y)?;
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        let image = Arc::new(RenderImage::new([Frame::new(pixels)]));
        entries.insert(key, (self.cells.1, image.clone()));
        Some(image)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn packed_cells_match_original_pixels_at_both_scales() {
        for size in [32, 64] {
            let path = format!("{}/assets/twemoji-sheet-{size}.png", env!("CARGO_MANIFEST_DIR"));
            let original = image::open(path).unwrap().into_rgba8();
            let data = crate::embedded_asset(&format!("twemoji-sheet-{size}.cells")).unwrap();
            let stride = size + 2;
            for (x, y) in [(0, 0), (1, 21), (33, 7), (61, 61)] {
                let source = image::imageops::crop_imm(&original, x * stride, y * stride, stride, stride).to_image();
                assert_eq!(super::Sheet::decode(data, x, y).unwrap(), source);
            }
            assert!(super::Sheet::decode(data, 62, 0).is_none());
        }
    }

    #[test]
    fn categories_follow_the_web_order() {
        let categories = super::categories();
        assert_eq!(categories.len(), 10);
        assert_eq!(categories[0].key, "jubbio");
        assert_eq!(categories[0].emojis.len(), 9);
        assert_eq!(super::search("jubik").len(), 3);
        assert_eq!(categories[1].key, "smileys");
        assert_eq!(categories[1].emojis[0].name, "grinning");
        assert!(super::search("wave").iter().any(|emoji| emoji.native == "👋"));
        assert!(super::find_native("👋").is_some());
    }
}
