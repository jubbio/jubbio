//! Nexus name styles (`components/shared/userName/UserName.tsx`, `nameStyles.ts`, `stores/nameStyleStore.ts`): a person with
//! Nexus can pick a font for their name, and every place that shows the name shows it in that font.
//!
//! The server only keeps the style id. The fonts are the same OFL families the web loads (`@fontsource`), converted from
//! WOFF to TTF with a family name of their own per subset (`assets/fonts/name-styles`, `coverage.rs`, `styles.rs`): GPUI
//! cannot read WOFF and cannot combine the latin / latin-ext / cyrillic parts of one family the way a browser does with
//! `unicode-range`, so a name is cut into runs and every character takes the first file that has a glyph for it.
//!
//! Use [`name`] where React renders `<UserName userId={…}>…</UserName>`; it asks for the style of that person (batched,
//! like `requestNameStyle`) and draws plain text until it arrives or when the person has none.
mod coverage;
mod gradient;
mod pump;
mod styles;
mod text;

use gpui::{AnyElement, App, IntoElement, SharedString};
use std::collections::{BTreeSet, HashMap};
#[cfg(not(test))]
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub use text::NameText;
pub(crate) use text::role_label;

/// One converted font file: the family it is registered under, its bytes and the code points it has glyphs for.
pub struct FontFile {
    pub family: &'static str,
    pub bytes: &'static [u8],
    pub covers: &'static [(u32, u32)],
}

/// `NAME_STYLES[id]`: the size factor (`scale`, an em multiplier), the weight and slant of the single face, and the files in
/// the order a character looks for its glyph.
pub struct StyleDef {
    pub id: &'static str,
    pub scale: f32,
    pub weight: u16,
    pub italic: bool,
    pub files: &'static [FontFile],
}

impl StyleDef {
    /// The family whose file has a glyph for `c`; `None` leaves the character to the interface font (emoji, CJK…).
    pub fn family_for(&self, c: char) -> Option<&'static str> {
        let code = c as u32;
        self.files
            .iter()
            .find(|file| file.covers.binary_search_by(|&(start, end)| if code < start { std::cmp::Ordering::Greater } else if code > end { std::cmp::Ordering::Less } else { std::cmp::Ordering::Equal }).is_ok())
            .map(|file| file.family)
    }
}

/// `isNameStyleId` + the lookup of the definition.
pub fn style_by_id(id: &str) -> Option<&'static StyleDef> {
    styles::ALL.iter().copied().find(|style| style.id == id)
}

/// `NAME_STYLE_IDS`: the order the settings page lists the styles in.
pub const ORDER: [&str; 19] = [
    "serif", "pixel-bit", "hand-caveat", "gothic", "comic", "redacted-bold", "typewriter", "block", "signature", "techno", "stencil", "horror", "sketch",
    "pixel-tiny", "script", "redacted-italic", "tektur", "serif-bold", "medieval",
];

pub fn ids() -> impl Iterator<Item = &'static str> {
    ORDER.into_iter()
}

#[derive(Default)]
struct RegisteredFonts(BTreeSet<&'static str>);
impl gpui::Global for RegisteredFonts {}

// Register before the first shape, so a missing family never gets cached as
// a fallback. A single registration includes every script used by this style.
fn ensure_fonts(style: &'static StyleDef, cx: &mut App) {
    if cx.try_global::<RegisteredFonts>().is_some_and(|fonts| fonts.0.contains(style.id)) {
        return;
    }
    let fonts = style.files.iter().map(|file| std::borrow::Cow::Borrowed(file.bytes)).collect();
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("name styles: {} could not be registered: {error}", style.id);
    }
    cx.default_global::<RegisteredFonts>().0.insert(style.id);
}

#[cfg(test)]
pub fn register_fonts(cx: &mut App) {
    for style in styles::ALL {
        ensure_fonts(style, cx);
    }
}

// -----------------------------------------------------------------------------------------------------------------------
// The styles of the people on screen
// -----------------------------------------------------------------------------------------------------------------------

const TTL: Duration = Duration::from_secs(5 * 60);
const RETRY_AFTER_FAILURE: Duration = Duration::from_secs(30);
pub const MAX_BATCH: usize = 100;

#[derive(Default)]
struct Book {
    /// user id → style id; `None` = asked, no style.
    styles: HashMap<i64, Option<&'static StyleDef>>,
    effects: HashMap<i64, crate::profile_effects::Choices>,
    edited_inflight: HashMap<i64, [bool; 3]>,
    fetched_at: HashMap<i64, Instant>,
    pending: BTreeSet<i64>,
    inflight: BTreeSet<i64>,
}

#[cfg(not(test))]
fn with_book<R>(f: impl FnOnce(&mut Book) -> R) -> R {
    static BOOK: Mutex<Option<Book>> = Mutex::new(None);
    let mut guard = BOOK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    f(guard.get_or_insert_with(Book::default))
}

// Rendering names in a parallel test must not add people to another test's
// batch, or lose pending requests when that test takes a batch or signs out.
#[cfg(test)]
fn with_book<R>(f: impl FnOnce(&mut Book) -> R) -> R {
    thread_local! {
        static BOOK: std::cell::RefCell<Book> = std::cell::RefCell::default();
    }
    BOOK.with_borrow_mut(f)
}

pub fn effects(user: i64) -> crate::profile_effects::Choices {
    with_book(|b| b.effects.get(&user).copied().unwrap_or_default())
}

pub fn equip(user: i64, choices: crate::profile_effects::Choices) {
    with_book(|b| {
        if b.inflight.contains(&user) || b.pending.contains(&user) { b.edited_inflight.insert(user, [true;3]); }
        b.effects.insert(user, choices);
    });
}

/// Socket patches only win for the slots they actually changed, even if the
/// initial batch has not returned the other two slots yet.
pub fn update_effects(user: i64, patch: &serde_json::Value) -> Option<crate::profile_effects::Choices> {
    let mask = crate::profile_effects::FIELDS.map(|field| patch.get(field).is_some());
    if user <= 0 || !mask.contains(&true) { return None; }
    let parsed = crate::profile_effects::Choices::parse(patch);
    Some(with_book(|book| {
        if book.inflight.contains(&user) || book.pending.contains(&user) {
            let pending = book.edited_inflight.entry(user).or_default();
            for i in 0..3 { pending[i] |= mask[i]; }
        }
        let current = book.effects.entry(user).or_default();
        for i in 0..3 {
            if mask[i] { current.0[i] = parsed.0[i]; }
        }
        *current
    }))
}

pub fn receive_effects(users: &[i64], values: &HashMap<String, serde_json::Value>) {
    with_book(|b| {
        for user in users {
            let mut value = values.get(&user.to_string()).map(crate::profile_effects::Choices::parse).unwrap_or_default();
            if let Some(mask) = b.edited_inflight.get(user) {
                let latest = b.effects.get(user).copied().unwrap_or_default();
                for i in 0..3 {
                    if mask[i] { value.0[i] = latest.0[i]; }
                }
            }
            b.effects.insert(*user, value);
        }
    });
}

/// The style of a person, if they have one and it is known.
pub fn style_of(user: i64) -> Option<&'static StyleDef> {
    with_book(|book| book.styles.get(&user).copied().flatten())
}

/// Stores a style (an unknown id counts as none); also what the settings page does after the person picks one.
pub fn set(user: i64, style: Option<&str>) {
    with_book(|book| {
        book.styles.insert(user, style.and_then(style_by_id));
        book.fetched_at.insert(user, Instant::now());
        book.pending.remove(&user);
    });
}

/// `requestNameStyle`: queues a person whose style is not known (or stale) for the next batch.
pub fn want(user: i64) {
    if user <= 0 {
        return;
    }
    with_book(|book| {
        let fresh = book.fetched_at.get(&user).is_some_and(|at| at.elapsed() < TTL);
        if !fresh && !book.pending.contains(&user) && !book.inflight.contains(&user) {
            book.pending.insert(user);
        }
    });
}

/// The people waiting for a request, at most [`MAX_BATCH`] at a time; they count as in flight until [`finish`].
pub fn take_batch() -> Vec<i64> {
    with_book(|book| {
        let batch: Vec<i64> = book.pending.iter().take(MAX_BATCH).copied().collect();
        for id in &batch {
            book.pending.remove(id);
            book.inflight.insert(*id);
        }
        batch
    })
}

pub fn has_pending() -> bool {
    with_book(|book| !book.pending.is_empty())
}

/// The answer of a batch: the styles by user id; a failure keeps what was known and tries again in 30 seconds.
pub fn finish(batch: &[i64], result: Option<&HashMap<String, String>>) {
    with_book(|book| {
        let now = Instant::now();
        for id in batch {
            book.inflight.remove(id);
            book.edited_inflight.remove(id);
            match result {
                Some(styles) => {
                    book.styles.insert(*id, styles.get(&id.to_string()).and_then(|style| style_by_id(style)));
                    book.fetched_at.insert(*id, now);
                }
                None => {
                    book.fetched_at.insert(*id, now.checked_sub(TTL - RETRY_AFTER_FAILURE).unwrap_or(now));
                }
            }
        }
    });
}

/// Sign-out / account switch: forgets everybody.
pub fn reset() {
    with_book(|book| *book = Book::default());
}

// -----------------------------------------------------------------------------------------------------------------------
// The element
// -----------------------------------------------------------------------------------------------------------------------

/// The user's styled name followed by their server tag, if selected.
pub fn name(user: impl Into<Option<i64>>, text: impl Into<SharedString>) -> AnyElement {
    let user = user.into();
    let label = name_without_tag(user, text);
    match user {
        Some(id) => crate::server_tag::with_tag(id, label),
        None => label,
    }
}

/// Keep the user's name style without looking up or rendering a server tag.
pub fn name_without_tag(user: Option<i64>, text: impl Into<SharedString>) -> AnyElement {
    let text: SharedString = text.into();
    let Some(user) = user else { return text.into_any_element() };
    want(user);
    match style_of(user) {
        Some(style) => NameText::new(text, style).into_any_element(),
        None => text.into_any_element(),
    }
}

/// The name in a given style (the settings page's samples).
pub fn styled(style: &str, text: impl Into<SharedString>) -> AnyElement {
    let text: SharedString = text.into();
    match style_by_id(style) {
        Some(style) => NameText::new(text, style).into_any_element(),
        None => text.into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_style_of_the_web_exists_with_its_files() {
        let expected = [
            "serif", "pixel-bit", "hand-caveat", "gothic", "comic", "redacted-bold", "typewriter", "block", "signature", "techno", "stencil", "horror",
            "sketch", "pixel-tiny", "script", "redacted-italic", "tektur", "serif-bold", "medieval",
        ];
        for id in expected {
            let style = style_by_id(id).unwrap_or_else(|| panic!("{id} is missing"));
            assert!(!style.files.is_empty());
            assert!(style.files.iter().all(|file| !file.bytes.is_empty() && !file.covers.is_empty()));
        }
        assert_eq!(ids().count(), expected.len());
        assert!(ids().all(|id| style_by_id(id).is_some()));
        assert!(style_by_id("nope").is_none());
    }

    #[test]
    fn every_turkish_letter_has_a_glyph_in_every_style() {
        for style in styles::ALL {
            for c in "ÇçĞğİıÖöŞşÜü".chars() {
                assert!(style.family_for(c).is_some(), "{} has no glyph for {c}", style.id);
            }
        }
    }

    #[test]
    fn a_character_takes_the_first_file_that_has_it() {
        let serif = style_by_id("serif").unwrap();
        assert_eq!(serif.family_for('a'), Some("ns-serif-latin"));
        assert_eq!(serif.family_for('Ğ'), Some("ns-serif-latin-ext"));
        assert_eq!(serif.family_for('Ж'), Some("ns-serif-cyrillic"));
        // the horror font misses Ğ; its fallback font has it
        let horror = style_by_id("horror").unwrap();
        assert_eq!(horror.family_for('a'), Some("ns-horror-latin"));
        assert_eq!(horror.family_for('Ğ'), Some("ns-horror-fb-latin-ext"));
        // an emoji is left to the interface font
        assert_eq!(serif.family_for('😀'), None);
    }

    #[test]
    fn the_batch_asks_for_a_person_once_and_remembers_the_answer() {
        reset();
        want(41);
        want(41);
        want(-1);
        assert!(has_pending());
        let batch = take_batch();
        assert_eq!(batch, vec![41]);
        want(41); // in flight
        assert!(!has_pending());
        let mut answer = HashMap::new();
        answer.insert("41".to_owned(), "gothic".to_owned());
        finish(&batch, Some(&answer));
        assert_eq!(style_of(41).map(|style| style.id), Some("gothic"));
        want(41); // fresh
        assert!(!has_pending());
        set(41, None);
        assert!(style_of(41).is_none());
        reset();
    }
}

/// A window with every style's chip, for looking at the fonts: `cargo test --bin Jubbio name_style::sheet -- --ignored --nocapture`
/// opens it (titled "NAMESTYLE-SHEET") for 40 seconds so it can be photographed (`NAMESTYLE_SAMPLE`, `NAMESTYLE_SIZE`); it first
/// checks which fonts the native text system resolves (`NAMESTYLE_ONLY_CHECK=1` stops before opening the window).
#[cfg(test)]
mod sheet {
    use gpui::{div, prelude::*, px, rgb, rgba, Application, Context, IntoElement, Render, Window, WindowOptions};

    struct Sheet;

    impl Render for Sheet {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let chip = |inner: gpui::AnyElement| {
                div()
                    .h(px(40.0))
                    .px(px(16.0))
                    .flex()
                    .items_center()
                    .rounded_full()
                    .border_1()
                    .border_color(rgba(0xffffff22))
                    .bg(rgba(0xffffff0d))
                    .child(div().text_size(px(std::env::var("NAMESTYLE_SIZE").ok().and_then(|v| v.parse().ok()).unwrap_or(15.0))).text_color(rgb(0xffffff)).truncate().child(inner))
            };
            let name = std::env::var("NAMESTYLE_SAMPLE").unwrap_or_else(|_| "İlkay".to_owned());
            let mut sheet = div().size_full().bg(rgb(0x0e0e10)).p(px(16.0)).flex().flex_wrap().content_start().gap(px(8.0));
            sheet = sheet.child(chip(div().child(name.clone()).into_any_element()));
            for id in super::ids() {
                sheet = sheet.child(chip(super::styled(id, name.clone())));
            }
            sheet
        }
    }

    #[test]
    #[ignore]
    fn render_all_styles() {
        Application::new().with_assets(jubbio_ui::assets::Assets).run(|cx| {
            jubbio_ui::init(cx);
            super::register_fonts(cx);
            let known = cx.text_system().all_font_names();
            let mut missing = Vec::new();
            for style in super::styles::ALL {
                for file in style.files {
                    if !known.iter().any(|name| name == file.family) {
                        missing.push(file.family);
                    }
                }
            }
            println!("registered {} names, missing from the font collection: {:?}", known.len(), missing);
            let fonts = cx.text_system();
            for style in super::styles::ALL {
                for letter in "ÇçĞğİıÖöŞşÜü".chars() {
                    let family = style.family_for(letter).expect("Turkish character coverage");
                    let mut font = gpui::font(family);
                    font.weight = gpui::FontWeight(f32::from(style.weight));
                    if style.italic { font = font.italic(); }
                    let id = fonts.resolve_font(&font);
                    assert_eq!(fonts.get_font_for_id(id).as_ref().map(|font| font.family.as_ref()), Some(family),
                        "{} resolved {letter} through a fallback", style.id);
                    assert!(fonts.typographic_bounds(id, px(16.0), letter).is_ok(),
                        "{} has no native glyph for {letter}", style.id);
                }
            }
            if std::env::var_os("NAMESTYLE_ONLY_CHECK").is_some() {
                cx.quit();
                return;
            }
            cx.open_window(
                WindowOptions {
                    titlebar: Some(gpui::TitlebarOptions { title: Some("NAMESTYLE-SHEET".into()), ..Default::default() }),
                    ..Default::default()
                },
                |_, cx| cx.new(|_| Sheet),
            )
            .expect("window");
            cx.spawn(async move |cx| {
                cx.background_executor().timer(std::time::Duration::from_secs(40)).await;
                let _ = cx.update(|cx| cx.quit());
            })
            .detach();
            cx.activate(true);
        });
    }
}

#[cfg(test)]
mod profile_effects_tests {
    use super::*;
    use crate::profile_effects::Choices;
    use serde_json::json;

    #[test]
    fn socket_clears_override_only_their_own_fields_in_a_late_batch() {
        reset();
        want(17);
        update_effects(17, &json!({"avatar_effect": "blossom"}));
        let asked = take_batch();
        update_effects(17, &json!({"profile_effect": null}));
        receive_effects(&asked, &HashMap::from([("17".into(),json!({
            "mini_background":"grove", "avatar_effect":"koi", "profile_effect":"petals"
        }))]));
        finish(&asked, Some(&HashMap::new()));
        assert_eq!(effects(17).names(), [Some("grove"),Some("blossom"),None]);
        assert!(update_effects(17,&json!({"username":"new"})).is_none());
        reset();
        assert_eq!(effects(17), Choices::default());
    }

    #[test]
    fn locally_saved_choices_win_over_an_older_batch() {
        reset();
        want(19);
        let asked = take_batch();
        let saved = Choices([Some(0),Some(2),None]);
        equip(19,saved);
        receive_effects(&asked, &HashMap::new());
        finish(&asked, Some(&HashMap::new()));
        assert_eq!(effects(19), saved);
        reset();
    }
}
