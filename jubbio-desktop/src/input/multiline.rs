//! Wrapped textarea rendering for the common TextInput; selection, clipboard and IME keep using
//! the same input model as login fields. No per-character entities or background redraw timer.
use super::*;

pub(super) struct MultilineElement {
    input: Entity<TextInput>,
    text: gpui::StyledText,
    layout: gpui::TextLayout,
    /// Mention pills (shown ranges) painted behind the text.
    pills: Vec<inline::Styled>,
    /// The text as drawn (mention labels, emoji placeholders), for measuring pill segments.
    shown_text: SharedString,
    emojis: Vec<inline::Emoji>,
    entity_id: gpui::EntityId,
}
impl MultilineElement {
    pub fn new(input: Entity<TextInput>, model: &TextInput) -> Self {
        let empty = model.content.is_empty();
        let (content_shown, styled, emojis) = if model.inline_emojis && !empty {
            let display = model.display();
            (display.text.clone(), display.styled.clone(), display.emojis.clone())
        } else {
            (model.content.clone(), Vec::new(), Vec::new())
        };
        let shown_text = content_shown.clone();
        let shown = if empty {
            model.placeholder.clone()
        } else {
            content_shown
        };
        // A trailing newline needs a final caret line even when it has no glyphs.
        let shown: SharedString = if shown.is_empty() || !empty && shown.ends_with('\n') {
            format!("{shown}\u{200b}").into()
        } else {
            shown
        };
        let mut text = gpui::StyledText::new(shown.clone());
        if empty {
            text = text.with_highlights([(
                0..shown.len(),
                gpui::HighlightStyle {
                    color: Some(model.muted.unwrap_or_else(Theme::text_muted).into()),
                    ..Default::default()
                },
            )]);
        } else if !model.selected_range.is_empty() || !styled.is_empty() {
            // mention text takes the accent colour, the selection a background; both split into
            // sorted, non-overlapping ranges
            let selection = (!model.selected_range.is_empty()).then(|| {
                model.content_to_shown(model.selected_range.start)..model.content_to_shown(model.selected_range.end)
            });
            let mut points: Vec<usize> = styled.iter().flat_map(|item| [item.shown.start, item.shown.end]).collect();
            if let Some(selection) = &selection { points.extend([selection.start, selection.end]); }
            points.sort_unstable();
            points.dedup();
            let mut highlights = Vec::new();
            for pair in points.windows(2) {
                let (start, end) = (pair[0], pair[1]);
                let tone = styled.iter().find(|item| item.shown.start <= start && end <= item.shown.end).map(|item| item.tone);
                let selected = selection.as_ref().is_some_and(|range| range.start <= start && end <= range.end);
                if tone.is_none() && !selected { continue; }
                highlights.push((start..end, gpui::HighlightStyle {
                    color: tone.map(|tone| super::inline_ink(tone).into()),
                    font_weight: (tone == Some(inline::Tone::Command)).then_some(gpui::FontWeight::SEMIBOLD),
                    background_color: selected.then(|| Theme::selection().into()),
                    ..Default::default()
                }));
            }
            text = text.with_highlights(highlights);
        }
        let layout = text.layout().clone();
        let entity_id = input.entity_id();
        Self { input, text, layout, pills: styled, shown_text, emojis, entity_id }
    }
}
impl MultilineElement {
    /// One (left, right, top) box per line a pill covers. A pill that wraps is cut at the line end: the end of a
    /// wrapped line is the last glyph's origin plus its measured width.
    fn pill_segments(&self, pill: &inline::Styled, window: &mut Window) -> Vec<(Pixels, Pixels, Pixels)> {
        let Some(label) = self.shown_text.get(pill.shown.clone()) else { return Vec::new() };
        let mut segments: Vec<(Pixels, Pixels, Pixels)> = Vec::new();
        let mut last: Option<(Pixels, char)> = None;
        let mut current: Option<(Pixels, Pixels)> = None; // (left, top)
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size()) * gpui::text_scale();
        let advance = |character: char, window: &mut Window| {
            let text: SharedString = character.to_string().into();
            let run = gpui::TextRun { len: text.len(), font: style.font(), color: style.color, background_color: None, underline: None, strikethrough: None };
            let width = window.text_system().shape_line(text.clone(), font_size, &[run], None).x_for_index(text.len());
            width
        };
        for (at, character) in label.char_indices() {
            let Some(position) = self.layout.position_for_index(pill.shown.start + at) else { return Vec::new() };
            match current {
                Some((left, top)) if (position.y - top).abs() <= px(1.0) => { let _ = left; last = Some((position.x, character)); }
                Some((left, top)) => {
                    // the previous line ended: close its box after the last glyph
                    let (x, ch) = last.unwrap_or((left, ' '));
                    segments.push((left, x + advance(ch, window), top));
                    current = Some((position.x, position.y));
                    last = Some((position.x, character));
                }
                None => { current = Some((position.x, position.y)); last = Some((position.x, character)); }
            }
        }
        if let Some((left, top)) = current {
            let end = self.layout.position_for_index(pill.shown.end);
            let right = match (end, last) {
                (Some(end), _) if (end.y - top).abs() <= px(1.0) => end.x,
                (_, Some((x, ch))) => x + advance(ch, window),
                _ => left,
            };
            segments.push((left, right, top));
        }
        segments
    }
}

impl IntoElement for MultilineElement {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}
impl Element for MultilineElement {
    type RequestLayoutState = ();
    /// Emoji pictures, prepared at their placeholders' positions.
    type PrepaintState = Vec<gpui::AnyElement>;
    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        self.text.request_layout(id, inspector, window, cx)
    }
    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<gpui::AnyElement> {
        // The scroll viewport is the real field width. A flex min-content pass may have
        // left StyledText shaped at a single glyph even though the field is now wider.
        let viewport = self.input.read(cx).multiline_scroll.bounds();
        let (left, width) = if viewport.size.width > px(0.0) {
            (viewport.left(), viewport.size.width)
        } else {
            (bounds.left(), bounds.size.width)
        };
        let measured = self.text.reflow(width, window, cx);
        let bounds = Bounds::new(point(left, bounds.top()), size(width, measured.height));
        self.text.prepaint(id, inspector, bounds, state, window, cx);
        // React draws emoji as inline images: here each placeholder (1.5 em of space) gets its picture.
        let mut pictures = Vec::new();
        let mut images = crate::media::Images;
        let line_height = self.layout.line_height();
        for emoji in &self.emojis {
            let (Some(start), Some(end)) = (self.layout.position_for_index(emoji.shown.start), self.layout.position_for_index(emoji.shown.end)) else { continue };
            // a placeholder that wrapped across lines has no single box
            let wrapped = (start.y - end.y).abs() > px(1.0);
            let left = if wrapped { start.x } else { start.x.min(end.x) };
            let width = if wrapped { px(20.0) } else { (end.x - start.x).abs().max(px(20.0)) };
            let Some(image) = images.get_fit_playing(&emoji.url, 20, emoji.animated, cx) else { continue };
            let mut element = crate::media::picture(image, format!("input-{}-{}", self.entity_id, emoji.source.start))
                .size(px(20.0)).object_fit(gpui::ObjectFit::Contain).into_any_element();
            element.prepaint_as_root(
                point(left + (width - px(20.0)) / 2.0, start.y + (line_height - px(20.0)) / 2.0),
                size(gpui::AvailableSpace::Definite(px(20.0)), gpui::AvailableSpace::Definite(px(20.0))), window, cx,
            );
            pictures.push(element);
        }
        for pill in &self.pills {
            if let Some(path) = pill.icon {
                if let Some(origin) = self.layout.position_for_index(pill.shown.start) {
                    pictures.push(inline::channel_icon(path, origin, line_height, window, cx));
                }
            }
        }
        pictures
    }
    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&gpui::InspectorElementId>,
        _bounds: Bounds<Pixels>,
        state: &mut (),
        prepaint: &mut Vec<gpui::AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let bounds = self.layout.bounds();
        for pill in &self.pills {
            for (left, right, top) in self.pill_segments(pill, window) {
                window.paint_quad(super::inline_pill(pill.tone, left, top, right, top + self.layout.line_height()));
            }
        }
        self.text.paint(id, inspector, bounds, state, &mut (), window, cx);
        for picture in prepaint.iter_mut() {
            picture.paint(window, cx);
        }
        let input = self.input.read(cx);
        let focus = input.focus_handle.clone();
        let caret = self.layout.position_for_index(input.content_to_shown(input.cursor_offset()));
        let scroll = input.multiline_scroll.clone();
        let dragging = input.is_selecting;
        let reveal_caret = input.reveal_caret;
        if focus.is_focused(window) && !dragging && reveal_caret {
            if let Some(caret) = caret {
                let viewport = scroll.bounds();
                let mut offset = scroll.offset();
                if caret.y < viewport.top() {
                    offset.y += viewport.top() - caret.y;
                } else if caret.y + self.layout.line_height() > viewport.bottom() {
                    offset.y -= caret.y + self.layout.line_height() - viewport.bottom();
                }
                offset.y = offset.y.min(px(0.0)).max(-scroll.max_offset().height);
                if offset != scroll.offset() {
                    scroll.set_offset(offset);
                    window.request_animation_frame();
                }
            }
        }
        if focus.is_focused(window) && super::caret_on(&self.input, cx) {
            if let Some(caret) = caret {
                window.paint_quad(fill(
                    Bounds::new(caret, size(px(1.0), self.layout.line_height())),
                    Theme::text_primary(),
                ));
            }
        }
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.input.clone()), cx);
        self.input.update(cx, |input, _| {
            input.last_multiline_layout = Some(self.layout.clone());
            input.last_bounds = Some(bounds);
            if focus.is_focused(window) && !dragging {
                input.reveal_caret = false;
            }
        });
    }
}
