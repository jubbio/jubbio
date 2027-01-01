//! Shared text input with an optional wrapped textarea. Typing, IME composition, caret movement, selection,
//! clipboard and Enter. Modelled on the `input` example of the GPUI repository.
use crate::theme::Theme;
use gpui::{
    actions, div, fill, point, prelude::*, px, relative, size, App, Bounds, ClipboardItem, Context, CursorStyle,
    Element, ElementId, ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    GlobalElementId, KeyBinding, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad,
    Pixels, Point, ShapedLine, SharedString, Style, TextRun, UTF16Selection, UnderlineStyle, Window,
};
use std::ops::Range;
mod multiline;
mod inline;
mod boundary;
mod context_menu;

#[derive(Default, PartialEq)]
pub(crate) struct MentionLabels {
    pub text: std::collections::HashMap<String, String>,
    pub icons: std::collections::HashMap<String, &'static str>,
}

actions!(
    text_input,
    [
        Escape,
        Backspace,
        Delete,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        SelectAll,
        Home,
        End,
        Paste,
        Cut,
        Copy,
        Enter,
        WordLeft,
        WordRight,
        BackspaceWord,
        DeleteWord,
        Up,
        Down,
        SelectUp,
        SelectDown
    ]
);

/// Emitted when Enter is pressed.
pub struct Submit;

/// Emitted when Escape is pressed.
pub struct Cancel;

impl EventEmitter<Cancel> for TextInput {}

impl EventEmitter<Submit> for TextInput {}

/// Emitted after every change of the text (typing, paste, cut, programmatic edits excluded).
pub struct Edited;

impl EventEmitter<Edited> for TextInput {}

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, Some("TextInput")),
        KeyBinding::new("delete", Delete, Some("TextInput")),
        KeyBinding::new("left", Left, Some("TextInput")),
        KeyBinding::new("right", Right, Some("TextInput")),
        KeyBinding::new("ctrl-left", WordLeft, Some("TextInput")),
        KeyBinding::new("ctrl-right", WordRight, Some("TextInput")),
        KeyBinding::new("alt-left", WordLeft, Some("TextInput")),
        KeyBinding::new("alt-right", WordRight, Some("TextInput")),
        KeyBinding::new("shift-left", SelectLeft, Some("TextInput")),
        KeyBinding::new("shift-right", SelectRight, Some("TextInput")),
        KeyBinding::new("secondary-a", SelectAll, Some("TextInput")),
        KeyBinding::new("secondary-v", Paste, Some("TextInput")),
        KeyBinding::new("secondary-c", Copy, Some("TextInput")),
        KeyBinding::new("secondary-x", Cut, Some("TextInput")),
        // `secondary` is Cmd on macOS and Ctrl elsewhere.
        KeyBinding::new("secondary-backspace", BackspaceWord, Some("TextInput")),
        KeyBinding::new("secondary-delete", DeleteWord, Some("TextInput")),
        KeyBinding::new("alt-backspace", BackspaceWord, Some("TextInput")),
        KeyBinding::new("alt-delete", DeleteWord, Some("TextInput")),
        KeyBinding::new("home", Home, Some("TextInput")),
        KeyBinding::new("end", End, Some("TextInput")),
        KeyBinding::new("enter", Enter, Some("TextInput")),
        KeyBinding::new("shift-enter", Enter, Some("TextInput")),
        KeyBinding::new("escape", Escape, Some("TextInput")),
        KeyBinding::new("up", Up, Some("TextInput")),
        KeyBinding::new("down", Down, Some("TextInput")),
        KeyBinding::new("shift-up", SelectUp, Some("TextInput")),
        KeyBinding::new("shift-down", SelectDown, Some("TextInput")),
    ]);
}

/// How long the caret stays on, then off.
const BLINK: std::time::Duration = std::time::Duration::from_millis(530);

/// The caret's blink: it starts "on" whenever the caret moves, the text changes or the field gets the focus.
#[derive(Clone, Copy)]
struct Blink {
    since: std::time::Instant,
    last_paint: std::time::Instant,
    /// Cursor, selection start and text length when the caret was last drawn.
    mark: (usize, usize, usize),
    /// A repaint is already waiting for the next phase.
    scheduled: bool,
}

/// Whether the caret of `input` is drawn in this frame. Schedules the repaint of the next phase (a focused field repaints twice a
/// second, nothing more).
fn caret_on(input: &Entity<TextInput>, cx: &mut App) -> bool {
    let now = std::time::Instant::now();
    let (on, schedule) = {
        let field = input.read(cx);
        let mark = (field.cursor_offset(), field.selected_range.start, field.content.len());
        let mut blink = field.blink.get();
        // moved, edited, or not drawn for a while (the field was not focused): start again with the caret on
        if blink.mark != mark || now.duration_since(blink.last_paint) > std::time::Duration::from_millis(1000) {
            blink.since = now;
            blink.mark = mark;
        }
        blink.last_paint = now;
        let on = (now.duration_since(blink.since).as_millis() / BLINK.as_millis()) % 2 == 0;
        let schedule = !blink.scheduled;
        blink.scheduled = true;
        field.blink.set(blink);
        (on, schedule)
    };
    if schedule {
        let weak = input.downgrade();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(BLINK).await;
            if let Some(input) = weak.upgrade() {
                let _ = input.update(cx, |field, cx| {
                    let mut blink = field.blink.get();
                    blink.scheduled = false;
                    field.blink.set(blink);
                    cx.notify();
                });
            }
        })
        .detach();
    }
    on
}

pub struct TextInput {
    blink: std::cell::Cell<Blink>,
    inline_emojis: bool,
    inline_cache: std::cell::RefCell<inline::Display>,
    inline_urls: std::collections::HashMap<String, (String, bool)>,
    /// Shown text of mention tokens (`<@42>` to `@Atlas`), composer only.
    mention_labels: MentionLabels,
    /// The same display without emoji images, for the wrapped editor.
    context_menu: Option<Entity<crate::ui::Menu>>,
    multiline: bool,
    submit_on_enter: bool,
    grow_multiline: bool,
    last_multiline_layout: Option<gpui::TextLayout>,
    multiline_scroll: gpui::ScrollHandle,
    reveal_caret: bool,
    focus_handle: FocusHandle,
    content: SharedString,
    placeholder: SharedString,
    /// When set, the text is drawn as dots.
    masked: bool,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    last_layout: Option<ShapedLine>,
    last_bounds: Option<Bounds<Pixels>>,
    /// Horizontal viewport offset for all single-line fields, including masked inputs.
    horizontal_offset: Pixels,
    is_selecting: bool,
    /// At most this many characters (Slint `max-len`).
    max_len: Option<usize>,
    max_bytes: Option<usize>,
    /// Keeps ASCII digits only (OTP boxes).
    digits_only: bool,
    char_filter: Option<fn(char) -> bool>,
    /// Lower-cases what is typed (the user name field).
    lowercase: bool,
    /// Alpha of the placeholder colour (Slint `text-muted.transparentize(0.4)` is 0.6).
    placeholder_alpha: f32,
    /// Font size in px (default 14).
    text_size: f32,
    /// Height of one line.
    multiline_height: f32,
    /// Height of the whole text area; without one it fills its field.
    box_height: Option<f32>,
    /// Text and placeholder colours when the field sits on a surface of its own (a profile theme).
    ink: Option<gpui::Rgba>,
    muted: Option<gpui::Rgba>,
}

impl TextInput {
    pub fn with_inline_emojis(mut self) -> Self { self.inline_emojis = true; self }

    pub fn set_inline_emoji_urls(&mut self, urls: std::collections::HashMap<String, (String, bool)>) {
        if self.inline_urls != urls {
            self.inline_urls = urls;
            *self.inline_cache.borrow_mut() = inline::Display::build(self.content.clone(), &self.inline_urls, &self.mention_labels, true);
        }
    }

    /// What `<@id>` / `<@&id>` / `<#id>` tokens are shown as in the composer (React's mention nodes).
    pub(crate) fn set_mention_labels(&mut self, labels: MentionLabels) {
        if self.mention_labels != labels {
            self.mention_labels = labels;
            *self.inline_cache.borrow_mut() = inline::Display::build(self.content.clone(), &self.inline_urls, &self.mention_labels, true);
        }
    }


    /// The single-line display (emoji images and mentions).
    fn inline_display(&self) -> std::cell::Ref<'_, inline::Display> {
        if self.inline_cache.borrow().source != self.content {
            *self.inline_cache.borrow_mut() = inline::Display::build(self.content.clone(), &self.inline_urls, &self.mention_labels, true);
        }
        self.inline_cache.borrow()
    }

    /// The display matching how the content is drawn right now.
    fn display(&self) -> std::cell::Ref<'_, inline::Display> {
        self.inline_display()
    }
    /// Wrap to the available field width; callers never need to insert display-only newlines.
    pub fn with_multiline(mut self) -> Self { self.multiline = true; self }
    /// Grow like a composer while keeping Enter as a newline in form fields.
    pub fn with_growing_multiline(mut self) -> Self {
        self.multiline = true;
        self.grow_multiline = true;
        self
    }
    /// Wrap and grow to at most six measured lines; Enter submits, Shift+Enter inserts a newline.
    /// The parent only allocates width, with no character-based height or button-padding guesses.
    pub fn with_composer_mode(mut self) -> Self {
        self.multiline = true;
        self.submit_on_enter = true;
        self
    }
    pub fn is_multiline(&self) -> bool { self.multiline }
    /// Where the wrapped text was last drawn.
    #[cfg(test)]
    pub(crate) fn drawn_text_bounds(&self) -> Option<Bounds<Pixels>> { self.last_multiline_layout.as_ref().map(|layout| layout.bounds()) }
    pub fn with_max_bytes(mut self, max: usize) -> Self { self.max_bytes = Some(max); self }

    /// Apply or toggle the raw Markdown delimiters used by the web toolbar.
    pub fn format_selection(&mut self, prefix: &str, suffix: &str, window: &mut Window, cx: &mut Context<Self>) {
        let mut range = self.selected_range.clone();
        let selected = self.content[range.clone()].to_owned();
        let line_start = suffix.is_empty() && matches!(prefix, "> " | "# " | "-# ");
        let (formatted, offset) = if line_start {
            let remove = selected.lines().all(|line| line.trim().is_empty() || line.starts_with(prefix));
            let formatted = selected.split('\n').map(|line| {
                if remove {
                    line.strip_prefix(prefix).unwrap_or(line).to_owned()
                } else if line.trim().is_empty() {
                    line.to_owned()
                } else {
                    format!("{prefix}{line}")
                }
            }).collect::<Vec<_>>().join("\n");
            let offset = formatted.len();
            (formatted, offset)
        } else if self.content[..range.start].ends_with(prefix) && self.content[range.end..].starts_with(suffix) {
            range.start -= prefix.len();
            range.end += suffix.len();
            let offset = selected.len();
            (selected, offset)
        } else {
            let offset = if selected.is_empty() { prefix.len() } else { prefix.len() + selected.len() + suffix.len() };
            (format!("{prefix}{selected}{suffix}"), offset)
        };
        if self.accept(&formatted, &range) != formatted { return; }
        let caret = range.start + offset;
        self.selected_range = range;
        self.replace_text_in_range(None, &formatted, window, cx);
        self.selected_range = caret..caret;
        self.selection_reversed = false;
        self.focus(window);
        cx.notify();
    }
    pub fn with_max_len(mut self, max: usize) -> Self {
        self.max_len = Some(max);
        self
    }

    pub fn set_max_len(&mut self, max: Option<usize>) {
        self.max_len = max;
    }

    pub fn with_digits_only(mut self) -> Self {
        self.digits_only = true;
        self
    }

    /// Only characters accepted by `keep` can be typed or pasted.
    pub fn with_char_filter(mut self, keep: fn(char) -> bool) -> Self {
        self.char_filter = Some(keep);
        self
    }

    pub fn with_lowercase(mut self) -> Self {
        self.lowercase = true;
        self
    }

    /// Line height of a multiline field (default 20), not the height of its box.
    pub fn with_multiline_height(mut self, height: f32) -> Self {
        self.multiline_height = height;
        self
    }

    /// Height of a multiline box. Text starts at its top and scrolls inside.
    pub fn with_box_height(mut self, height: f32) -> Self {
        self.box_height = Some(height);
        self
    }

    pub fn with_text_size(mut self, size: f32) -> Self {
        self.text_size = size;
        self
    }

    /// Own text and placeholder colours instead of the app theme tokens.
    pub fn with_colors(mut self, ink: gpui::Rgba, placeholder: gpui::Rgba) -> Self {
        self.ink = Some(ink);
        self.muted = Some(placeholder);
        self
    }

    pub fn with_placeholder_alpha(mut self, alpha: f32) -> Self {
        self.placeholder_alpha = alpha;
        self
    }

    /// Late-bound variant of [`TextInput::with_colors`] for surfaces whose theme is only
    /// known while rendering (the profile note editor).
    pub fn set_colors(&mut self, ink: gpui::Rgba, placeholder: gpui::Rgba) {
        self.ink = Some(ink);
        self.muted = Some(placeholder);
    }


    /// What the field accepts of `new_text` when `replacing` characters are removed first.
    fn accept(&self, new_text: &str, replacing: &Range<usize>) -> String {
        let mut text: String = new_text
            .chars()
            .filter(|c| !self.digits_only || c.is_ascii_digit())
            .filter(|c| self.char_filter.map_or(true, |keep| keep(*c)))
            .filter(|c| (*c != '\n' || self.multiline) && *c != '\r')
            .collect();
        if self.lowercase {
            text = text.to_lowercase();
        }
        if let Some(max) = self.max_len {
            let kept = self.content.chars().count() - self.content[replacing.clone()].chars().count();
            text = text.chars().take(max.saturating_sub(kept)).collect();
        }
        if let Some(max) = self.max_bytes {
            let kept = self.content.len() - replacing.len();
            let available = max.saturating_sub(kept);
            let mut end = text.len().min(available);
            while !text.is_char_boundary(end) { end -= 1; }
            text.truncate(end);
        }
        text
    }

    pub fn new(placeholder: impl Into<SharedString>, masked: bool, cx: &mut Context<Self>) -> Self {
        Self {
            blink: std::cell::Cell::new(Blink { since: std::time::Instant::now(), last_paint: std::time::Instant::now(), mark: (0, 0, 0), scheduled: false }),
            inline_emojis: false,
            inline_cache: Default::default(),
            inline_urls: Default::default(),
            mention_labels: Default::default(),
            context_menu: None,
            multiline: false,
            submit_on_enter: false,
            grow_multiline: false,
            last_multiline_layout: None,
            multiline_scroll: gpui::ScrollHandle::new(),
            reveal_caret: true,
            max_len: None,
            max_bytes: None,
            digits_only: false,
            char_filter: None,
            lowercase: false,
            placeholder_alpha: 1.0,
            text_size: 14.0,
            multiline_height: 20.0,
            box_height: None,
            ink: None,
            muted: None,
            focus_handle: cx.focus_handle().tab_stop(true),
            content: "".into(),
            placeholder: placeholder.into(),
            masked,
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            last_layout: None,
            last_bounds: None,
            horizontal_offset: px(0.0),
            is_selecting: false,
        }
    }

    pub fn focus(&self, window: &mut Window) {
        window.focus(&self.focus_handle);
    }

    pub(crate) fn focus_for_typing(&self, window: &mut Window, cx: &Context<Self>) {
        if let Some(bounds) = self.last_bounds {
            window.focus_for_input(&self.focus_handle, ElementInputHandler::new(bounds, cx.entity()), cx);
        }
    }

    pub fn is_focused(&self, window: &Window) -> bool {
        self.focus_handle.is_focused(window)
    }


    pub fn set_masked(&mut self, masked: bool, cx: &mut Context<Self>) {
        self.masked = masked;
        cx.notify();
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    pub fn set_placeholder(&mut self, placeholder: impl Into<SharedString>, cx: &mut Context<Self>) {
        let placeholder = placeholder.into();
        if self.placeholder != placeholder {
            self.placeholder = placeholder;
            cx.notify();
        }
    }

    /// Inserts `text` at the caret (replacing any selection), as typing it would.
    pub fn insert_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let range = self.selected_range.clone();
        let text = self.accept(text, &range);
        self.content = (self.content[..range.start].to_owned() + &text + &self.content[range.end..]).into();
        self.selected_range = range.start + text.len()..range.start + text.len();
        self.selection_reversed = false;
        self.marked_range = None;
        self.reveal_caret = true;
        cx.emit(Edited);
        cx.notify();
    }

    pub(crate) fn append_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let end = self.content.len();
        self.selected_range = end..end;
        self.insert_text(text, cx);
    }

    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.reveal_caret = true;
        self.content = text.to_owned().into();
        self.selected_range = text.len()..text.len();
        self.selection_reversed = false;
        self.marked_range = None;
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.reveal_caret = true;
        self.content = "".into();
        self.selected_range = 0..0;
        self.marked_range = None;
        cx.notify();
    }

    pub(crate) fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    pub(crate) fn has_selection(&self) -> bool {
        !self.selected_range.is_empty()
    }

    pub(crate) fn replace_completion(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        if self.content.get(range.clone()).is_none() || !self.selected_range.is_empty() || self.marked_range.is_some() {
            return;
        }
        self.selected_range = range;
        self.insert_text(text, cx);
    }

    fn move_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.reveal_caret = true;
        let offset = boundary::clamp(&self.content, offset);
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.reveal_caret = true;
        let offset = boundary::clamp(&self.content, offset);
        if self.selection_reversed {
            self.selected_range.start = offset;
        } else {
            self.selected_range.end = offset;
        }
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        cx.notify();
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        if self.inline_emojis {
            let display = self.display();
            if let Some((source, _)) = display.spans.iter().find(|(source, _)| source.start < offset && offset <= source.end) {
                return source.start;
            }
        }
        self.content.grapheme_indices_before(offset)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        if self.inline_emojis {
            let display = self.display();
            if let Some((source, _)) = display.spans.iter().find(|(source, _)| source.start <= offset && offset < source.end) {
                return source.end;
            }
        }
        self.content.grapheme_indices_after(offset)
    }

    fn word_before(&self, offset: usize) -> usize {
        let text = &self.content[..offset];
        let trimmed = text.trim_end();
        trimmed.rfind(char::is_whitespace).map_or(0, |at| at + 1)
    }

    fn word_after(&self, offset: usize) -> usize {
        let text = &self.content[offset..];
        let skipped = text.len() - text.trim_start().len();
        let rest = &text[skipped..];
        offset + skipped + rest.find(char::is_whitespace).unwrap_or(rest.len())
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.select_to(self.previous_boundary(self.cursor_offset()), cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn backspace_word(&mut self, _: &BackspaceWord, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.select_to(self.word_before(self.cursor_offset()), cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn delete_word(&mut self, _: &DeleteWord, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.select_to(self.word_after(self.cursor_offset()), cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.select_to(self.next_boundary(self.cursor_offset()), cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn left(&mut self, _: &Left, _: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.previous_boundary(self.cursor_offset()), cx);
        } else {
            self.move_to(self.selected_range.start, cx);
        }
    }

    fn right(&mut self, _: &Right, _: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.next_boundary(self.selected_range.end), cx);
        } else {
            self.move_to(self.selected_range.end, cx);
        }
    }

    fn word_left(&mut self, _: &WordLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.word_before(self.cursor_offset()), cx);
    }

    fn word_right(&mut self, _: &WordRight, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.word_after(self.cursor_offset()), cx);
    }

    fn select_left(&mut self, _: &SelectLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_boundary(self.cursor_offset()), cx);
    }

    fn select_right(&mut self, _: &SelectRight, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_boundary(self.cursor_offset()), cx);
    }

    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, cx);
        self.select_to(self.content.len(), cx);
    }

    fn home(&mut self, _: &Home, _: &mut Window, cx: &mut Context<Self>) {
        let start = if self.multiline { self.content[..self.cursor_offset()].rfind('\n').map_or(0, |at| at + 1) } else { 0 };
        self.move_to(start, cx);
    }

    fn end(&mut self, _: &End, _: &mut Window, cx: &mut Context<Self>) {
        let end = if self.multiline { let cursor = self.cursor_offset(); self.content[cursor..].find('\n').map_or(self.content.len(), |at| cursor + at) } else { self.content.len() };
        self.move_to(end, cx);
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let text = if self.multiline { text.replace("\r\n", "\n").replace('\r', "\n") } else { text.replace('\n', " ") };
            self.replace_text_in_range(None, &text, window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        self.copy_selection(cx);
    }

    pub(crate) fn copy_selection(&self, cx: &mut App) {
        if !self.selected_range.is_empty() && !self.masked {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() && !self.masked {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
            self.replace_text_in_range(None, "", window, cx);
        }
    }

    fn enter(&mut self, _: &Enter, window: &mut Window, cx: &mut Context<Self>) {
        if self.multiline && (!self.submit_on_enter || window.modifiers().shift) {
            self.replace_text_in_range(None, "\n", window, cx);
        } else if !window.modifiers().shift {
            cx.emit(Submit);
        }
    }

    fn move_vertical(&mut self, direction: f32, select: bool, cx: &mut Context<Self>) {
        let Some(layout) = &self.last_multiline_layout else { return; };
        let Some(position) = layout.position_for_index(self.content_to_shown(self.cursor_offset())) else { return; };
        let next = layout.closest_index_for_position(point(position.x, position.y + layout.line_height() * direction)).unwrap_or_else(|index| index);
        let next = self.shown_to_content(next).min(self.content.len());
        if select { self.select_to(next, cx); } else { self.move_to(next, cx); }
    }
    fn up(&mut self, _: &Up, _: &mut Window, cx: &mut Context<Self>) { self.move_vertical(-1.0, false, cx); }
    fn down(&mut self, _: &Down, _: &mut Window, cx: &mut Context<Self>) { self.move_vertical(1.0, false, cx); }
    fn select_up(&mut self, _: &SelectUp, _: &mut Window, cx: &mut Context<Self>) { self.move_vertical(-1.0, true, cx); }
    fn select_down(&mut self, _: &SelectDown, _: &mut Window, cx: &mut Context<Self>) { self.move_vertical(1.0, true, cx); }

    fn escape(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<Self>) {
        cx.emit(Cancel);
        // inside a dialog the key goes on to the dialog, which closes
        if jubbio_ui::focus::in_dialog(window, cx) {
            cx.propagate();
        }
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.is_selecting = true;
        window.focus(&self.focus_handle);
        // Prevent the click from bubbling to parent containers, which would
        // steal focus back to their own handle and immediately un-focus this input.
        cx.stop_propagation();
        let index = self.index_for_mouse_position(event.position);
        if event.click_count >= 3 {
            self.selected_range = 0..self.content.len();
            self.selection_reversed = false;
            self.reveal_caret = true;
            cx.notify();
        } else if event.click_count == 2 {
            let start = self.word_start_at(index);
            let end = self.word_end_at(index);
            self.selected_range = start..end;
            self.selection_reversed = false;
            self.reveal_caret = true;
            cx.notify();
        } else if event.modifiers.shift {
            self.select_to(index, cx);
        } else {
            self.move_to(index, cx);
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_selecting {
            self.select_to(self.index_for_mouse_position(event.position), cx);
        }
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        let Some(bounds) = self.last_bounds.as_ref() else {
            return 0;
        };
        let local = point(position.x - bounds.left(), position.y - bounds.top());
        // `TextLayout` works in window coordinates (its bounds are absolute), so the raw mouse position
        // must be passed. Single-line fields map x relative to their scrolled text origin.
        if let Some(layout) = self.last_multiline_layout.as_ref() {
            return self
                .shown_to_content(layout.closest_index_for_position(position).unwrap_or_else(|index| index))
                .min(self.content.len());
        }
        if self.content.is_empty() {
            return 0;
        }
        let Some(line) = self.last_layout.as_ref() else {
            return 0;
        };
        if !self.multiline {
            if position.y < bounds.top() {
                return 0;
            }
            if position.y > bounds.bottom() {
                return self.content.len();
            }
        }
        self.shown_to_content(line.closest_index_for_x(local.x + self.horizontal_offset))
    }

    fn word_start_at(&self, offset: usize) -> usize {
        word_span(&self.content, offset).start
    }

    fn word_end_at(&self, offset: usize) -> usize {
        word_span(&self.content, offset).end
    }

    // ---- masked text: the drawn string is dots, offsets are mapped back ----

    fn shown(&self) -> SharedString {
        if self.masked {
            "•".repeat(self.content.chars().count()).into()
        } else if self.inline_emojis {
            self.display().text.clone()
        } else {
            self.content.clone()
        }
    }

    fn content_to_shown(&self, offset: usize) -> usize {
        if self.masked {
            self.content[..offset].chars().count() * '•'.len_utf8()
        } else if self.inline_emojis {
            self.display().to_shown(offset)
        } else {
            offset
        }
    }

    fn shown_to_content(&self, offset: usize) -> usize {
        if self.masked {
            let chars = offset / '•'.len_utf8();
            self.content
                .char_indices()
                .nth(chars)
                .map_or(self.content.len(), |(at, _)| at)
        } else if self.inline_emojis {
            self.display().to_source(offset)
        } else {
            offset
        }
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8 = 0;
        let mut utf16 = 0;
        for ch in self.content.chars() {
            if utf16 >= offset {
                break;
            }
            utf16 += ch.len_utf16();
            utf8 += ch.len_utf8();
        }
        utf8
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16 = 0;
        let mut utf8 = 0;
        for ch in self.content.chars() {
            if utf8 >= offset {
                break;
            }
            utf8 += ch.len_utf8();
            utf16 += ch.len_utf16();
        }
        utf16
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range.start)..self.offset_from_utf16(range.end)
    }
}

/// The word (letters, digits and `_`) under `offset`; an empty range on whitespace/punctuation.
fn word_span(text: &str, offset: usize) -> Range<usize> {
    let offset = offset.min(text.len());
    let mut start = offset;
    while start > 0 {
        let Some((at, ch)) = text[..start].char_indices().next_back() else {
            break;
        };
        if !(ch.is_alphanumeric() || ch == '_') {
            break;
        }
        start = at;
    }
    let mut end = offset;
    while end < text.len() {
        let ch = text[end..].chars().next().expect("non-empty suffix");
        if !(ch.is_alphanumeric() || ch == '_') {
            break;
        }
        end += ch.len_utf8();
    }
    start..end
}

/// Grapheme steps without an extra dependency: a char is the unit, which keeps surrogate pairs and
/// combining marks apart only in rare cases.
trait Graphemes {
    fn grapheme_indices_before(&self, offset: usize) -> usize;
    fn grapheme_indices_after(&self, offset: usize) -> usize;
}

impl Graphemes for SharedString {
    fn grapheme_indices_before(&self, offset: usize) -> usize {
        self[..offset].char_indices().next_back().map_or(0, |(at, _)| at)
    }

    fn grapheme_indices_after(&self, offset: usize) -> usize {
        self[offset..]
            .chars()
            .next()
            .map_or(self.len(), |ch| offset + ch.len_utf8())
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked_range.as_ref().map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.marked_range = None;
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range| self.range_from_utf16(range))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        let new_text = self.accept(new_text, &range);
        let new_text = new_text.as_str();
        self.content = (self.content[..range.start].to_owned() + new_text + &self.content[range.end..]).into();
        self.selected_range = range.start + new_text.len()..range.start + new_text.len();
        self.selection_reversed = false;
        self.marked_range = None;
        self.reveal_caret = true;
        cx.emit(Edited);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range| self.range_from_utf16(range))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        let new_text = self.accept(new_text, &range);
        let new_text = new_text.as_str();
        self.content = (self.content[..range.start].to_owned() + new_text + &self.content[range.end..]).into();
        self.reveal_caret = true;
        cx.emit(Edited);
        self.marked_range = if new_text.is_empty() {
            None
        } else {
            Some(range.start..range.start + new_text.len())
        };
        self.selected_range = new_selected_range_utf16
            .as_ref()
            .map(|range| self.range_from_utf16(range))
            .map(|new| new.start + range.start..new.end + range.start)
            .unwrap_or_else(|| range.start + new_text.len()..range.start + new_text.len());
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        if let Some(layout) = &self.last_multiline_layout {
            let range = self.range_from_utf16(&range_utf16);
            let start = layout.position_for_index(self.content_to_shown(range.start))?;
            let end = layout.position_for_index(self.content_to_shown(range.end)).unwrap_or(start);
            return Some(Bounds::from_corners(start, point(end.x.max(start.x + px(1.0)), end.y + layout.line_height())));
        }
        let last_layout = self.last_layout.as_ref()?;
        let range = self.range_from_utf16(&range_utf16);
        Some(Bounds::from_corners(
            point(
                bounds.left() + last_layout.x_for_index(self.content_to_shown(range.start)) - self.horizontal_offset,
                bounds.top(),
            ),
            point(
                bounds.left() + last_layout.x_for_index(self.content_to_shown(range.end)) - self.horizontal_offset,
                bounds.bottom(),
            ),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        if let Some(layout) = &self.last_multiline_layout {
            let shown = layout.index_for_position(point).unwrap_or_else(|index| index);
            return Some(self.offset_to_utf16(self.shown_to_content(shown).min(self.content.len())));
        }
        let bounds = self.last_bounds?;
        bounds.localize(&point)?;
        let last_layout = self.last_layout.as_ref()?;
        let utf8 = self.shown_to_content(last_layout.index_for_x(point.x - bounds.left() + self.horizontal_offset)?);
        Some(self.offset_to_utf16(utf8))
    }
}

/// Use the same offset for painting, mouse hit testing, input methods and
/// selection. A short RTL line has a negative scroll offset (right inset).
fn aligned_offset(previous: Pixels, caret: Pixels, text_width: Pixels, viewport: Pixels, rtl: bool) -> Pixels {
    let space = (viewport - px(2.0)).max(px(0.0));
    if rtl && text_width < space {
        return text_width - space;
    }
    single_line_offset(previous, caret, text_width, viewport)
}

fn single_line_offset(previous: Pixels, caret: Pixels, text_width: Pixels, viewport: Pixels) -> Pixels {
    let visible = (viewport - px(2.0)).max(px(0.0));
    let max_offset = (text_width - visible).max(px(0.0));
    previous.max(caret - visible).min(caret).max(px(0.0)).min(max_offset)
}

struct TextElement {
    input: Entity<TextInput>,
}

fn inline_ink(tone: inline::Tone) -> gpui::Rgba {
    match tone {
        inline::Tone::Command | inline::Tone::Mention => Theme::accent_primary_text(),
        inline::Tone::Channel => crate::theme::tw::blue_400(),
    }
}

fn inline_pill(tone: inline::Tone, left: Pixels, top: Pixels, right: Pixels, bottom: Pixels) -> PaintQuad {
    let (background, inset, radius) = match tone {
        inline::Tone::Command => (Theme::accent_subtle(), px(0.0), px(6.0)),
        inline::Tone::Mention => (Theme::accent_subtle(), px(1.0), px(4.0)),
        inline::Tone::Channel => (crate::theme::alpha(crate::theme::tw::blue_500(), 0.25), px(1.0), px(4.0)),
    };
    fill(Bounds::from_corners(point(left, top + inset), point(right, bottom - inset)), background)
        .corner_radii(radius)
}

struct PrepaintState {
    pills: Vec<PaintQuad>,
    emojis: Vec<gpui::AnyElement>,
    line: Option<ShapedLine>,
    cursor: Option<PaintQuad>,
    selection: Option<PaintQuad>,
}

impl IntoElement for TextElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let input = self.input.read(cx);
        let selected_range = input.selected_range.clone();
        let cursor = input.cursor_offset();
        let empty = input.content.is_empty();
        let display_text: SharedString = if empty {
            input.placeholder.clone()
        } else {
            input.shown()
        };
        let color = if empty {
            input.muted.unwrap_or_else(|| crate::theme::alpha(Theme::text_muted(), input.placeholder_alpha))
        } else {
            input.ink.unwrap_or_else(Theme::text_primary)
        };
        let cursor_color = input.ink.unwrap_or_else(Theme::text_primary);
        let style = window.text_style();
        let styled: Vec<inline::Styled> = if !empty && input.inline_emojis && !input.masked && input.marked_range.is_none() {
            input.display().styled.clone()
        } else {
            Vec::new()
        };
        let run = TextRun {
            len: display_text.len(),
            font: style.font(),
            color: color.into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = if let Some(marked) = input.marked_range.as_ref().filter(|_| !empty) {
            let (start, end) = (input.content_to_shown(marked.start), input.content_to_shown(marked.end));
            vec![
                TextRun {
                    len: start,
                    ..run.clone()
                },
                TextRun {
                    len: end - start,
                    underline: Some(UnderlineStyle {
                        color: Some(run.color),
                        thickness: px(1.0),
                        wavy: false,
                    }),
                    ..run.clone()
                },
                TextRun {
                    len: display_text.len() - end,
                    ..run
                },
            ]
            .into_iter()
            .filter(|run| run.len > 0)
            .collect()
        } else if styled.is_empty() {
            vec![run]
        } else {
            // Inline labels share the text layout. Mention backgrounds are painted separately.
            let mut runs = Vec::new();
            let mut at = 0;
            for item in &styled {
                if item.shown.start > at { runs.push(TextRun { len: item.shown.start - at, ..run.clone() }); }
                let mut label = TextRun { len: item.shown.len(), color: inline_ink(item.tone).into(), ..run.clone() };
                if item.tone == inline::Tone::Command { label.font.weight = gpui::FontWeight::SEMIBOLD; }
                runs.push(label);
                at = item.shown.end;
            }
            if at < display_text.len() { runs.push(TextRun { len: display_text.len() - at, ..run.clone() }); }
            runs.retain(|run| run.len > 0);
            runs
        };
        let font_size = style.font_size.to_pixels(window.rem_size()) * gpui::text_scale();
        let rtl = !input.masked && crate::i18n::content_rtl(&display_text);
        let line = window.text_system().shape_line(display_text, font_size, &runs, None);
        let cursor_pos = line.x_for_index(input.content_to_shown(cursor));
        let horizontal_offset = aligned_offset(
            input.horizontal_offset,
            cursor_pos,
            line.width,
            bounds.size.width,
            rtl,
        );
        // Translate every painted item together: glyphs, selection, caret, mentions and emoji.
        let mut bounds = bounds;
        bounds.origin.x -= horizontal_offset;
        let (selection, cursor) = if selected_range.is_empty() {
            (
                None,
                Some(fill(
                    Bounds::new(
                        point(bounds.left() + cursor_pos, bounds.top()),
                        size(px(1.5), bounds.bottom() - bounds.top()),
                    ),
                    cursor_color,
                )),
            )
        } else {
            // In right-to-left text the selection starts at its right edge.
            let start = line.x_for_index(input.content_to_shown(selected_range.start));
            let end = line.x_for_index(input.content_to_shown(selected_range.end));
            (
                Some(fill(
                    Bounds::from_corners(
                        point(bounds.left() + start.min(end), bounds.top()),
                        point(bounds.left() + start.max(end), bounds.bottom()),
                    ),
                    Theme::selection(),
                )),
                None,
            )
        };
        let inline_emojis = if input.inline_emojis && !empty && !input.masked {
            input.inline_display().emojis.clone()
        } else { Vec::new() };
        let mut emojis = Vec::new();
        let mut images = crate::media::Images;
        for emoji in inline_emojis {
            if let Some(image) = images.get_fit_playing(&emoji.url, 20, emoji.animated, cx) {
                let (start, end) = (line.x_for_index(emoji.shown.start), line.x_for_index(emoji.shown.end));
                let (left, right) = (start.min(end), start.max(end));
                let mut element = crate::media::picture(image, format!("input-{}-{}", self.input.entity_id(), emoji.source.start))
                    .size(px(20.0)).object_fit(gpui::ObjectFit::Contain).into_any_element();
                element.prepaint_as_root(
                    point(bounds.left() + left + (right - left - px(20.0)) / 2.0, bounds.top() + (bounds.size.height - px(20.0)) / 2.0),
                    size(gpui::AvailableSpace::Definite(px(20.0)), gpui::AvailableSpace::Definite(px(20.0))), window, cx,
                );
                emojis.push(element);
            }
        }
        for item in &styled {
            if let Some(path) = item.icon {
                let origin = point(bounds.left() + line.x_for_index(item.shown.start), bounds.top());
                emojis.push(inline::channel_icon(path, origin, bounds.size.height, window, cx));
            }
        }
        let pills = styled
            .iter()
            .map(|item| {
                let (left, right) = (line.x_for_index(item.shown.start), line.x_for_index(item.shown.end));
                inline_pill(item.tone, bounds.left() + left, bounds.top(), bounds.left() + right, bounds.bottom())
            })
            .collect();
        self.input.update(cx, |input, _| input.horizontal_offset = horizontal_offset);
        PrepaintState {
            pills,
            emojis,
            line: Some(line),
            cursor,
            selection,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(&focus_handle, ElementInputHandler::new(bounds, self.input.clone()), cx);
        for pill in prepaint.pills.drain(..) {
            window.paint_quad(pill);
        }
        if let Some(selection) = prepaint.selection.take() {
            window.paint_quad(selection);
        }
        let line = prepaint.line.take().unwrap();
        let origin = point(bounds.left() - self.input.read(cx).horizontal_offset, bounds.top());
        let _ = line.paint(origin, window.line_height(), window, cx);
        for emoji in &mut prepaint.emojis { emoji.paint(window, cx); }
        if focus_handle.is_focused(window) {
            if let Some(cursor) = prepaint.cursor.take() {
                if caret_on(&self.input, cx) {
                    window.paint_quad(cursor);
                }
            }
        }
        self.input.update(cx, |input, _| {
            input.last_layout = Some(line);
            input.last_bounds = Some(bounds);
        });
    }
}

impl Render for TextInput {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Wrapping is based on measured width, never a character-count heuristic.
        let wrap = self.multiline;
        let grow = self.submit_on_enter || self.grow_multiline;
        // The selected command fills the line. Give it 4px above and below the text.
        let command = self.inline_emojis && self.content.starts_with('/')
            && self.display().styled.first().is_some_and(|s| s.tone == inline::Tone::Command);
        let line_height = px(if wrap { self.multiline_height } else { 20.0 }) + px(if command { 8.0 } else { 0.0 });
        if !wrap {
            self.last_multiline_layout = None;
        }
        let content: gpui::AnyElement = if wrap {
            div().id("multiline-scroll").w_full().min_w_0()
                .when(crate::i18n::rtl(), |field| {
                    let visible: &str = if self.content.is_empty() { self.placeholder.as_ref() } else { self.content.as_ref() };
                    if crate::i18n::content_rtl(visible) { field.text_right() } else { field.text_left() }
                })
                .flex().flex_col()
                // Composers grow from the actual wrapped text, up to six visible lines.
                // Fixed-height textareas fill the height supplied by their field instead.
                .when(grow, |d| d.min_h(px(20.0)).max_h(px(120.0)))
                // Field chrome owns padding; adding it here doubles textarea insets.
                .when(!grow, |d| d.h_full())
                .overflow_hidden().overflow_y_scroll().track_scroll(&self.multiline_scroll).whitespace_normal().text_color(self.ink.unwrap_or_else(Theme::text_secondary))
                .when(self.submit_on_enter && self.content.is_empty(), |d| d.whitespace_nowrap().text_ellipsis())
                .line_height(line_height).child(multiline::MultilineElement::new(cx.entity(), self)).into_any_element()
        } else { div().h(line_height).line_height(line_height).w_full().min_w_0().overflow_hidden().child(TextElement { input: cx.entity() }).into_any_element() };
        div()
            .flex()
            .flex_col()
            .when(wrap && !grow, |input| match self.box_height {
                Some(height) => input.h(px(height)).flex_none(),
                None => input.h_full().min_h_0(),
            })
            .when(self.multiline, |input| input.on_action(cx.listener(Self::up)).on_action(cx.listener(Self::down)).on_action(cx.listener(Self::select_up)).on_action(cx.listener(Self::select_down)))
            // the composer keeps Tab for the suggestions of the autocomplete: the kit does not bind Tab there
            .key_context(if self.submit_on_enter { "TextInput Composer" } else { "TextInput" })
            .track_focus(&self.focus_handle(cx))
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::backspace_word))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::delete_word))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::word_left))
            .on_action(cx.listener(Self::word_right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::enter))
            .on_action(cx.listener(Self::escape))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::open_context_menu))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .w_full()
            .min_w_0()
            .text_size(px(self.text_size))
            .child(content)
            .children(self.context_menu.clone())
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// The kit's `OtpInput` (jubbio-ui) drives this editor from its slot overlay.
impl jubbio_ui::otp::OtpEditor for TextInput {
    fn otp_text(&self) -> String {
        self.text().to_string()
    }

    fn otp_focused(&self, window: &Window) -> bool {
        self.is_focused(window)
    }

    fn otp_focus(&self, window: &mut Window) {
        self.focus(window)
    }
}

#[cfg(test)]
mod tests {
    use super::{single_line_offset, word_span};
    use gpui::px;

    #[test]
    fn arabic_input_offset_moves_glyphs_and_mouse_hit_test_together() {
        let right = super::aligned_offset(px(0.), px(18.), px(32.), px(100.), true);
        assert_eq!(right, px(-66.));
        assert_eq!(px(84.) + right, px(18.));
        assert_eq!(super::aligned_offset(right, px(24.), px(32.), px(100.), false), px(0.));
        assert_eq!(super::aligned_offset(right, px(150.), px(200.), px(100.), true), px(52.));
        assert_eq!(super::aligned_offset(px(52.), px(0.), px(0.), px(100.), true), px(-98.));
    }

    #[test]
    fn single_line_viewport_follows_caret_and_resets_after_deletion_or_resize() {
        assert_eq!(single_line_offset(px(0.0), px(300.0), px(300.0), px(100.0)), px(202.0));
        // Home / moving left reveals the start, End reveals the end again.
        assert_eq!(single_line_offset(px(202.0), px(0.0), px(300.0), px(100.0)), px(0.0));
        assert_eq!(single_line_offset(px(202.0), px(50.0), px(300.0), px(100.0)), px(50.0));
        assert_eq!(single_line_offset(px(202.0), px(30.0), px(30.0), px(100.0)), px(0.0));
        assert_eq!(single_line_offset(px(202.0), px(300.0), px(300.0), px(400.0)), px(0.0));
        assert_eq!(single_line_offset(px(0.0), px(30.0), px(30.0), px(0.0)), px(30.0));
    }

    #[gpui::test]
    fn a_tall_text_box_keeps_normal_lines_at_its_top(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            super::bind_keys(cx);
        });
        let (input, cx) = cx.add_window_view(|_, cx| {
            let mut input = super::TextInput::new("", false, cx).with_multiline().with_box_height(60.);
            input.set_text("neden", cx);
            input
        });
        cx.update(|window, cx| window.draw(cx).clear());
        let (text, view) = input.read_with(cx, |input, _| {
            (input.drawn_text_bounds().unwrap(), input.multiline_scroll.bounds())
        });
        assert_eq!(view.size.height, px(60.));
        assert_eq!((text.top(), text.size.height), (view.top(), px(20.)));
    }

    #[test]
    fn word_span_selects_the_word_under_the_pointer() {
        let text = "hello world_2!";
        assert_eq!(word_span(text, 0), 0..5);
        assert_eq!(word_span(text, 2), 0..5);
        assert_eq!(word_span(text, 6), 6..13);
        assert_eq!(word_span(text, 12), 6..13);
        assert_eq!(word_span(text, 13), 6..13);
        assert_eq!(word_span(text, text.len()), text.len()..text.len());
    }
}
