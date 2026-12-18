//! The text element of a styled name: one line in the person's font, sized `scale` em of the text around it, in the colour
//! of the text around it, cut into runs by the font file that has each character's glyph.
//!
//! Every run is shaped and painted as a line of its own. DirectWrite's text layout, as GPUI drives it, keeps the font of the
//! first run but falls back to the interface font for the font of every later run, so a name that needs two files (the `İ` of
//! latin-ext and the `lkay` of latin) came out half in the style and half in the interface font.
use super::StyleDef;
use gpui::{
    App, AvailableSpace, Bounds, Element, ElementId, FontStyle, FontWeight, GlobalElementId, InspectorElementId, IntoElement, LayoutId,
    Pixels, SharedString, ShapedLine, Size, Style, TextOverflow, TextRun, Window,
};
use std::cell::RefCell;
use std::rc::Rc;

pub struct NameText {
    text: SharedString,
    style: &'static StyleDef,
}

impl NameText {
    pub fn new(text: SharedString, style: &'static StyleDef) -> Self {
        Self { text, style }
    }

    /// The pieces of the text: consecutive characters that take the same file share one piece, with the run that draws it.
    fn pieces(&self, color: gpui::Hsla, inherited: &gpui::Font) -> Vec<(SharedString, TextRun)> {
        let font = |family: Option<&'static str>| match family {
            Some(family) => gpui::Font {
                family: family.into(),
                features: Default::default(),
                fallbacks: None,
                weight: FontWeight(f32::from(self.style.weight)),
                style: if self.style.italic { FontStyle::Italic } else { FontStyle::Normal },
            },
            None => inherited.clone(),
        };
        let mut pieces: Vec<(String, Option<&'static str>)> = Vec::new();
        for c in self.text.chars() {
            let family = self.style.family_for(c);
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
        super::ensure_fonts(self.style, cx);
        let inherited = window.text_style();
        let rem = window.rem_size();
        // Match GPUI's plain text layout, including fractional heights, before the style loads and after.
        // Only the glyphs use the name font's size adjustment.
        let base = inherited.font_size.to_pixels(rem);
        let text_scale = gpui::text_scale();
        let line_height = inherited.line_height.to_pixels(base.into(), rem) * text_scale;
        let size = base * self.style.scale * text_scale;
        let pieces: Vec<Piece> = self
            .pieces(inherited.color, &inherited.font())
            .into_iter()
            .map(|(text, run)| {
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
        let mut x = bounds.origin.x;
        for piece in &shaped.pieces {
            let right = bounds.origin.x + bounds.size.width;
            if fits || x + piece.line.width <= right {
                let _ = piece.line.paint(gpui::point(x, bounds.origin.y), shaped.line_height, window, cx);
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
                let _ = line.paint(gpui::point(x, bounds.origin.y), shaped.line_height, window, cx);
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
