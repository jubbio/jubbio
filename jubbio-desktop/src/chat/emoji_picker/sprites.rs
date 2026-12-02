//! Twemoji sprite data of the picker (web `src/data/emojiSpriteData.ts`): the categories, search
//! and skin tones come from `emoji_picker_data.tsv`, generated from the same `emoji-datasource-
//! twitter` package with the web's filtering and ordering. Pictures are cut out of the same sprite
//! sheet the web uses (32px, or 64px on sharp screens) and cached as ready-to-draw images.
use gpui::RenderImage;
use image::{Frame, RgbaImage};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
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

struct Sheet {
    pixels: RgbaImage,
    stride: u32,
}

static SHEET: OnceLock<Sheet> = OnceLock::new();
static LOADING: OnceLock<()> = OnceLock::new();
static CELLS: Mutex<Option<HashMap<(u32, u32), Arc<RenderImage>>>> = Mutex::new(None);

/// Decodes the sheet on a background thread once (the 64px one is a 4092x4092 bitmap). The web
/// picks the 64px sheet when the pixel ratio is above 1.25.
pub fn start_loading(hidpi: bool) {
    if LOADING.set(()).is_err() {
        return;
    }
    std::thread::spawn(move || {
        let name = if hidpi { "twemoji-sheet-64.png" } else { "twemoji-sheet-32.png" };
        let Some(bytes) = crate::embedded_asset(name) else { return };
        let Ok(decoded) = image::load_from_memory(bytes) else { return };
        let pixels = decoded.to_rgba8();
        let stride = pixels.width() / GRID;
        let _ = SHEET.set(Sheet { pixels, stride });
    });
}

pub fn ready() -> bool {
    SHEET.get().is_some()
}

/// The picture of the sheet cell `(x, y)`, or `None` while the sheet is still loading.
pub fn cell(x: u32, y: u32) -> Option<Arc<RenderImage>> {
    let sheet = SHEET.get()?;
    let mut guard = CELLS.lock().ok()?;
    let cells = guard.get_or_insert_with(HashMap::new);
    if let Some(found) = cells.get(&(x, y)) {
        return Some(found.clone());
    }
    let stride = sheet.stride;
    let mut cut = image::imageops::crop_imm(&sheet.pixels, x * stride, y * stride, stride, stride).to_image();
    // GPUI uploads BGRA.
    for pixel in cut.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    let image = Arc::new(RenderImage::new(vec![Frame::new(cut)]));
    cells.insert((x, y), image.clone());
    Some(image)
}

#[cfg(test)]
mod tests {
    #[test]
    fn categories_follow_the_web_order() {
        let categories = super::categories();
        assert_eq!(categories.len(), 9);
        assert_eq!(categories[0].key, "smileys");
        assert_eq!(categories[0].emojis[0].name, "grinning");
        assert!(super::search("wave").iter().any(|emoji| emoji.native == "👋"));
        assert!(super::find_native("👋").is_some());
    }
}
