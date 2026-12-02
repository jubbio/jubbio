//! Nexus hero typography, matching the standalone React `NexusContent` heading.
use gpui::{canvas, point, prelude::*, px, AnyElement, FontWeight, Hsla, SharedString, TextRun};

/// Keep Inter's shaped glyphs (including kerning) and apply Tailwind's -0.025em tracking.
/// The canvas uses GPUI's normal glyph atlas; no bitmap exports, timers or animation loop.
pub(crate) fn heading(text: SharedString, font_size: f32, accent: Option<Hsla>) -> AnyElement {
    canvas(
        move |bounds, window, _cx| {
            let run = TextRun {
                len: text.len(),
                // `font-black`: the weight 900 face of the Inter family itself (the "Inter Black" family name is not found on every
                // machine and the line then fell back to the regular face)
                font: gpui::Font { family: "Inter".into(), features: crate::theme::tabular_features(), fallbacks: None, weight: FontWeight::BLACK, style: gpui::FontStyle::Normal },
                color: gpui::white(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = window.text_system().shape_line(text, px(font_size), &[run], None);
            let mut clusters: Vec<usize> = line
                .runs
                .iter()
                .flat_map(|run| run.glyphs.iter().map(|glyph| glyph.index))
                .collect();
            clusters.sort_unstable();
            clusters.dedup();
            let tracking = px(font_size * -0.025);
            // CSS letter-spacing contributes once per character, including the final advance.
            let width = line.width + tracking * clusters.len() as f32;
            let origin = bounds.origin + point((bounds.size.width - width) / 2.0, px(0.0));
            (line, clusters, tracking, width, origin)
        },
        move |_, (line, clusters, tracking, width, origin), window, _cx| {
            let baseline = (px(font_size) - line.ascent - line.descent) / 2.0 + line.ascent;
            for run in &line.runs {
                for glyph in &run.glyphs {
                    let cluster = clusters.binary_search(&glyph.index).unwrap_or(0);
                    let x = glyph.position.x + tracking * cluster as f32;
                    let color = accent
                        .map(|accent| {
                            // Sample the accent → white → accent gradient at each glyph's centre.
                            let t = ((f32::from(x) + font_size * 0.25) / f32::from(width).max(1.0)).clamp(0.0, 1.0);
                            let white = 1.0 - (2.0 * t - 1.0).abs();
                            accent.blend(gpui::white().opacity(white))
                        })
                        .unwrap_or_else(gpui::white);
                    let _ = window.paint_glyph(
                        origin + point(x, glyph.position.y + baseline),
                        run.font_id,
                        glyph.id,
                        px(font_size),
                        color,
                    );
                }
            }
        },
    )
    .w_full()
    .h(px(font_size))
    .flex_shrink_0()
    .into_any_element()
}
