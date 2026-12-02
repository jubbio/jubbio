//! `Table` and its parts (components/ui/table.tsx).
//!
//! GPUI has no `<table>` layout, so rows are flex rows and cells share the width equally. Give a
//! cell `.width()` when a column needs a fixed size.
//!
//! ```ignore
//! Table::new()
//!     .child(TableRow::header().child(TableHead::new("Name")).child(TableHead::new("Role")))
//!     .child(TableRow::new().child(TableCell::new().child("Ada")).child(TableCell::new().child("Admin")))
//! ```

use crate::style::StyledExt;
use crate::theme::{alpha, text, Theme};
use gpui::{
    div, prelude::*, px, AnyElement, App, Div, IntoElement, ParentElement, SharedString, Window,
};

#[derive(IntoElement)]
pub struct Table {
    children: Vec<AnyElement>,
}

impl Table {
    pub fn new() -> Self {
        Self { children: Vec::new() }
    }
}

impl Default for Table {
    fn default() -> Self {
        Self::new()
    }
}

impl ParentElement for Table {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Table {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div()
            .w_full()
            .flex()
            .flex_col()
            .text_px(text::SM)
            .text_color(Theme::text_primary())
            .children(self.children)
    }
}

#[derive(IntoElement)]
pub struct TableRow {
    header: bool,
    selected: bool,
    last: bool,
    children: Vec<AnyElement>,
}

impl TableRow {
    pub fn new() -> Self {
        Self { header: false, selected: false, last: false, children: Vec::new() }
    }

    /// The `<thead>` row: a bottom border before the body.
    pub fn header() -> Self {
        Self { header: true, ..Self::new() }
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// `[&_tr:last-child]:border-0` on the body.
    pub fn last(mut self, last: bool) -> Self {
        self.last = last;
        self
    }
}

impl ParentElement for TableRow {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for TableRow {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div()
            .w_full()
            .flex()
            .when(!self.last, |row| {
                row.border_b_1().border_color(Theme::border_default())
            })
            .when(self.selected, |row| row.bg(Theme::muted()))
            .when(!self.header, |row| {
                row.hover(|style| style.bg(alpha(Theme::muted(), 0.5)).cursor_pointer())
            })
            .children(self.children)
    }
}

#[derive(IntoElement)]
pub struct TableHead {
    label: SharedString,
    width: Option<f32>,
    children: Vec<AnyElement>,
}

impl TableHead {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self { label: label.into(), width: None, children: Vec::new() }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }
}

impl ParentElement for TableHead {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for TableHead {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let mut cell = div()
            .h(px(40.0))
            .px(px(8.0))
            .flex()
            .items_center()
            .text_left()
            .medium()
            .whitespace_nowrap()
            .text_color(Theme::text_primary());
        cell = match self.width {
            Some(width) => cell.w(px(width)).flex_none(),
            None => cell.flex_1().min_w_0(),
        };
        cell.child(self.label).children(self.children)
    }
}

#[derive(IntoElement)]
pub struct TableCell {
    width: Option<f32>,
    children: Vec<AnyElement>,
}

impl TableCell {
    pub fn new() -> Self {
        Self { width: None, children: Vec::new() }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }
}

impl Default for TableCell {
    fn default() -> Self {
        Self::new()
    }
}

impl ParentElement for TableCell {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for TableCell {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let mut cell = div()
            .p(px(8.0))
            .flex()
            .items_center()
            .whitespace_nowrap()
            .text_color(Theme::text_primary());
        cell = match self.width {
            Some(width) => cell.w(px(width)).flex_none(),
            None => cell.flex_1().min_w_0(),
        };
        cell.children(self.children)
    }
}

/// `TableFooter`: `bg-muted/50 border-t font-medium`.
pub fn table_footer() -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .border_t_1()
        .border_color(Theme::border_default())
        .bg(alpha(Theme::muted(), 0.5))
        .medium()
}

/// `TableCaption`: `text-muted-foreground mt-4 text-sm`.
pub fn table_caption(caption: impl Into<SharedString>) -> Div {
    div()
        .mt(px(16.0))
        .text_px(text::SM)
        .text_color(Theme::text_muted())
        .child(caption.into())
}
