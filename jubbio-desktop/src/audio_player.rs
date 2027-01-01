//! The chat's audio attachment: one pill design, drawn natively before the player starts
//! (`messages.rs::audio_attachment`) and by the WebView player afterwards (`tools/audio-player.html`),
//! React's `AudioPlayer.tsx`: round accent play button, 32 waveform bars, remaining time.

use crate::theme::Theme;

pub const BARS: usize = 32;

/// Placeholder bar heights (0.2 - 0.8) seeded from the file URL: FNV-1a hash, then a linear congruential
/// generator. `tools/audio-player.html` runs the same arithmetic, so both pills show the same bars
/// until the page has decoded the real waveform.
pub fn placeholder_bars(url: &str) -> [f32; BARS] {
    let mut hash: u32 = 0x811c9dc5;
    for byte in url.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x01000193);
    }
    let mut state = hash;
    let mut bars = [0.0; BARS];
    for bar in &mut bars {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        *bar = 0.2 + 0.6 * (state as f32 / 4294967296.0);
    }
    bars
}

fn css(color: gpui::Rgba) -> String {
    format!(
        "rgba({},{},{},{:.3})",
        (color.r * 255.0).round(),
        (color.g * 255.0).round(),
        (color.b * 255.0).round(),
        color.a
    )
}

/// The player page for `url` with the current theme's colours.
pub fn html(url: &str) -> String {
    const TEMPLATE: &str = include_str!("../tools/audio-player.html");
    let source = serde_json::to_string(url).unwrap_or_else(|_| "\"\"".to_owned()).replace('<', "\\u003c");
    let labels = serde_json::json!([
        crate::i18n::tr("watchTogether.play"),
        crate::i18n::tr("watchSources.pause"),
        crate::i18n::tr("conversation.retry"),
        crate::i18n::tr("chat.interaction.error"),
    ]).to_string().replace('<', "\\u003c");
    let border = Theme::border_strong();
    TEMPLATE
        .replace("__ACCENT__", &css(Theme::accent_primary()))
        .replace("__ON_ACCENT__", &css(Theme::on_accent_button()))
        .replace("__RAISED__", &css(Theme::surface_raised()))
        .replace("__BORDER__", &css(gpui::Rgba { a: border.a * 0.45, ..border }))
        .replace("__TERTIARY__", &css(Theme::text_tertiary()))
        .replace("__LABELS__", &labels)
        .replace("__SRC__", &source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_bars_are_stable_and_in_range() {
        let a = placeholder_bars("https://cdn.example/a.mp3");
        assert_eq!(a, placeholder_bars("https://cdn.example/a.mp3"));
        assert_ne!(a, placeholder_bars("https://cdn.example/b.mp3"));
        assert!(a.iter().all(|bar| (0.2..=0.8).contains(bar)));
    }

    #[test]
    fn page_carries_the_source_and_theme() {
        let page = html("https://cdn.example/a.mp3");
        assert!(page.contains("\"https://cdn.example/a.mp3\""));
        assert!(!page.contains("__SRC__") && !page.contains("__ACCENT__"));
        assert!(!page.contains("__LABELS__"));
        assert!(html("https://cdn.example/</script>").contains(r"\u003c/script>"));
    }
}
