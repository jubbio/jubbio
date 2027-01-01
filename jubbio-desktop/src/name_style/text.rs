//! The text element of a styled name: one line in the person's font, sized `scale` em of the text around it, in the colour
//! of the text around it, cut into runs by the font file that has each character's glyph.
//!
//! Every run is shaped and painted as a line of its own. DirectWrite's text layout, as GPUI drives it, keeps the font of the
//! first run but falls back to the interface font for the font of every later run, so a name that needs two files (the `İ` of
//! latin-ext and the `lkay` of latin) came out half in the style and half in the interface font.
use super::{gradient::RoleGradient, StyleDef};
use gpui::{AnimationExt, ParentElement, Styled};
use unicode_segmentation::UnicodeSegmentation;
use gpui::{
    App, AvailableSpace, Bounds, Element, ElementId, FontStyle, FontWeight, GlobalElementId, InspectorElementId, IntoElement, LayoutId,
    Pixels, SharedString, ShapedLine, Size, Style, TextOverflow, TextRun, Window,
};
use std::cell::RefCell;
use std::rc::Rc;

pub struct NameText {
    text: SharedString,
    style: Option<&'static StyleDef>,
    gradient: Option<RoleGradient>,
}

/// Role settings render the role name with the surrounding UI font. They
/// share the user's gradient painter without loading a profile or guild tag.
pub(crate) fn role_label(text: SharedString, first: u32, second: u32, hovered: bool) -> gpui::AnyElement {
    if first == second {
        return gpui::div().min_w_0().truncate().text_color(gpui::rgb(first)).child(text).into_any_element();
    }
    NameText::gradient(text, None, first, second, hovered)
}

impl NameText {
    pub fn new(text: SharedString, style: &'static StyleDef) -> Self {
        Self { text, style: Some(style), gradient: None }
    }

    pub(crate) fn role(user: i64, text: SharedString, first: u32, second: Option<u32>, hovered: bool) -> gpui::AnyElement {
        let Some(second) = second.filter(|&color| color != first) else {
            let label = gpui::div().min_w_0().truncate().text_color(gpui::rgb(first))
                .child(super::name_without_tag(Some(user), text));
            return crate::server_tag::with_tag(user, label.into_any_element());
        };
        super::want(user);
        let label = Self::gradient(text, super::style_of(user), first, second, hovered);
        crate::server_tag::with_tag(user, label)
    }

    fn gradient(
        text: SharedString,
        style: Option<&'static StyleDef>,
        first: u32,
        second: u32,
        hovered: bool,
    ) -> gpui::AnyElement {
        // GPUI shapes each name as a single line, including pasted nicknames.
        let text = if text.contains(['\r', '\n']) { text.replace(['\r', '\n'], " ").into() } else { text };
        let label = Self {
            text,
            style,
            gradient: Some(RoleGradient { first, second, phase: 0.0 }),
        };
        if hovered && crate::navigation::animations_enabled() {
            let animation = gpui::Animation::new(std::time::Duration::from_millis(2400)).repeat();
            label.with_animation("role-name-flow", animation, |mut label, phase| {
                if let Some(gradient) = &mut label.gradient {
                    gradient.phase = phase;
                }
                label
            }).into_any_element()
        } else {
            label.into_any_element()
        }
    }

    /// The pieces of the text: consecutive characters that take the same file share one piece, with the run that draws it.
    fn pieces(&self, color: gpui::Hsla, inherited: &gpui::Font) -> Vec<(SharedString, TextRun)> {
        let Some(style) = self.style else {
            let run = TextRun { len: self.text.len(), font: inherited.clone(), color, background_color: None, underline: None, strikethrough: None };
            return vec![(self.text.clone(), run)];
        };
        let font = |family: Option<&'static str>| match family {
            Some(family) => gpui::Font {
                family: family.into(),
                features: Default::default(),
                fallbacks: None,
                weight: FontWeight(f32::from(style.weight)),
                style: if style.italic { FontStyle::Italic } else { FontStyle::Normal },
            },
            None => inherited.clone(),
        };
        let mut pieces: Vec<(String, Option<&'static str>)> = Vec::new();
        for c in self.text.chars() {
            let family = style.family_for(c);
            match pieces.last_mut() {
                Some((text, known)) if *known == family => text.push(c),
                _ => pieces.push((c.to_string(), family)),
            }
        }
        pieces
            .into_iter()
            .map(|(text, family)| {
                let run = TextRun { len: text.len(), font: font(family), color, background_color: None, underline: None, strikethrough: None };
                (SharedString::from(text), run)
            })
            .collect()
    }
}

impl IntoElement for NameText {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

/// What layout learned: the shaped line and the numbers paint needs.
/// One run shaped on its own.
struct Piece {
    text: SharedString,
    run: TextRun,
    line: ShapedLine,
}

pub struct Shaped {
    pieces: Vec<Piece>,
    width: Pixels,
    size: Pixels,
    line_height: Pixels,
    truncate: Option<SharedString>,
}

impl Element for NameText {
    type RequestLayoutState = Rc<RefCell<Shaped>>;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, Self::RequestLayoutState) {
        if let Some(style) = self.style { super::ensure_fonts(style, cx); }
        let inherited = window.text_style();
        let rem = window.rem_size();
        // Match GPUI's plain text layout, including fractional heights, before the style loads and after.
        // Only the glyphs use the name font's size adjustment.
        let base = inherited.font_size.to_pixels(rem);
        let text_scale = gpui::text_scale();
        let line_height = inherited.line_height.to_pixels(base.into(), rem) * text_scale;
        let size = base * self.style.map_or(1.0, |style| style.scale) * text_scale;
        let pieces: Vec<Piece> = self
            .pieces(inherited.color, &inherited.font())
            .into_iter()
            .map(|(text, mut run)| {
                if self.gradient.is_some() { run.underline = inherited.underline; }
                let line = window.text_system().shape_line(text.clone(), size, std::slice::from_ref(&run), None);
                Piece { text, run, line }
            })
            .collect();
        let width = pieces.iter().map(|piece| piece.line.width).fold(gpui::px(0.0), |total, next| total + next);
        let truncate = inherited.text_overflow.as_ref().map(|TextOverflow::Truncate(suffix)| suffix.clone());
        let shaped = Rc::new(RefCell::new(Shaped { pieces, width, size, line_height, truncate }));
        let measured = shaped.clone();
        let layout = window.request_measured_layout(Style::default(), move |_, available, _, _| {
            let shaped = measured.borrow();
            let mut width = shaped.width;
            if shaped.truncate.is_some() {
                if let AvailableSpace::Definite(max) = available.width {
                    width = width.min(max);
                }
            }
            Size { width, height: shaped.line_height }
        });
        (layout, shaped)
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut Self::RequestLayoutState, _: &mut Window, _: &mut App) {}

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, shaped: &mut Self::RequestLayoutState, _: &mut (), window: &mut Window, cx: &mut App) {
        let shaped = shaped.borrow();
        let fits = shaped.truncate.is_none() || shaped.width <= bounds.size.width + gpui::px(0.5);
        let paint = |line: &ShapedLine, run: &TextRun, x: Pixels, window: &mut Window, cx: &mut App| {
            let origin = gpui::point(x, bounds.origin.y);
            let Some(gradient) = self.gradient else {
                let _ = line.paint(origin, shaped.line_height, window, cx);
                return;
            };
            // Use actual glyph positions, not character counts. Keep combining marks
            // and emoji sequences together, including when the name is ellipsized.
            let width = shaped.width.min(bounds.size.width).max(gpui::px(1.0));
            let runs: Vec<_> = line.text.grapheme_indices(true).map(|(start, grapheme)| {
                let middle = (line.x_for_index(start) + line.x_for_index(start + grapheme.len())) * 0.5;
                let position = (x - bounds.origin.x + middle) / width;
                TextRun {
                    len: grapheme.len(),
                    color: gpui::rgb(gradient.sample(position.clamp(0.0, 1.0))).into(),
                    ..run.clone()
                }
            }).collect();
            let colored = window.text_system().shape_line(line.text.clone(), shaped.size, &runs, None);
            let _ = colored.paint(origin, shaped.line_height, window, cx);
        };
        let mut x = bounds.origin.x;
        for piece in &shaped.pieces {
            let right = bounds.origin.x + bounds.size.width;
            if fits || x + piece.line.width <= right {
                paint(&piece.line, &piece.run, x, window, cx);
                x += piece.line.width;
                continue;
            }
            // the name does not fit: the piece that crosses the edge is cut with the suffix, the rest is dropped
            if let Some(suffix) = shaped.truncate.as_ref() {
                let mut runs = vec![piece.run.clone()];
                let text = {
                    let mut wrapper = window.text_system().line_wrapper(piece.run.font.clone(), shaped.size);
                    wrapper.truncate_line(piece.text.clone(), right - x, suffix, &mut runs)
                };
                let line = window.text_system().shape_line(text, shaped.size, &runs, None);
                paint(&line, &piece.run, x, window, cx);
            }
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn all_name_styles_keep_the_plain_text_line_height(cx: &mut gpui::TestAppContext) {
        use gpui::{div, px, size, TextStyleRefinement};

        let space = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        cx.add_empty_window().draw(Default::default(), space, |window, cx| {
            for (font_size, height) in [(14., Some(20.)), (15., Some(22.)), (15., Some(22.5)), (12., None)] {
                let style = TextStyleRefinement {
                    font_size: Some(px(font_size).into()),
                    line_height: height.map(|h| px(h).into()),
                    ..Default::default()
                };
                window.with_text_style(Some(style), |window| {
                    let mut name = SharedString::from("İlkay");
                    let (id, plain) = name.request_layout(None, None, window, cx);
                    window.compute_layout(id, space, cx);
                    for style in super::super::styles::ALL {
                        let mut styled = NameText::new(name.clone(), style);
                        let (_, shaped) = styled.request_layout(None, None, window, cx);
                        assert_eq!(shaped.borrow().line_height, plain.line_height(), "{}", style.id);
                    }
                });
            }
            div()
        });
    }

    #[test]
    fn unsupported_name_style_glyphs_use_the_surrounding_font() {
        let serif = super::super::style_by_id("serif").unwrap();
        let inherited = crate::theme::inter(FontWeight::MEDIUM);
        let pieces = NameText::new("a漢".into(), serif).pieces(gpui::black(), &inherited);
        assert_eq!(pieces[0].1.font.family.as_ref(), "ns-serif-latin");
        assert_eq!(pieces[1].1.font, inherited);
    }
}
