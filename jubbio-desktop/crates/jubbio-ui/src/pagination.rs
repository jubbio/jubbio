//! `Pagination` (components/ui/pagination.tsx): centred page links with the web's 36px buttons.

use crate::style::StyledExt;
use crate::theme::{radius, Theme};
use crate::{icon, Button, ButtonSize, ButtonVariant, SimpleTooltip};
use gpui::{
    div, prelude::*, px, App, ClickEvent, ElementId, IntoElement, SharedString, Window,
};
use std::rc::Rc;

type ChangeHandler = Rc<dyn Fn(&usize, &mut Window, &mut App)>;

/// The visible page items: `None` is the ellipsis (`MoreHorizontal`). `current` and the pages are
/// 1-based, like the web's `PaginationLink` labels.
pub fn page_items(current: usize, total: usize) -> Vec<Option<usize>> {
    if total == 0 {
        return Vec::new();
    }
    let current = current.clamp(1, total);
    if total <= 7 {
        return (1..=total).map(Some).collect();
    }
    if current <= 4 {
        let mut items: Vec<Option<usize>> = (1..=5).map(Some).collect();
        items.push(None);
        items.push(Some(total));
        return items;
    }
    if current >= total - 3 {
        let mut items = vec![Some(1), None];
        items.extend((total - 4..=total).map(Some));
        return items;
    }
    vec![
        Some(1),
        None,
        Some(current - 1),
        Some(current),
        Some(current + 1),
        None,
        Some(total),
    ]
}

#[derive(IntoElement)]
pub struct Pagination {
    id: ElementId,
    page: usize,
    pages: usize,
    more_label: SharedString,
    on_change: Option<ChangeHandler>,
}

impl Pagination {
    pub fn new(id: impl Into<ElementId>, page: usize, pages: usize) -> Self {
        Self {
            id: id.into(),
            page,
            pages,
            more_label: "More pages".into(),
            on_change: None,
        }
    }

    /// The accessible label of the ellipsis (the web's sr-only "More pages").
    pub fn more_label(mut self, more: impl Into<SharedString>) -> Self {
        self.more_label = more.into();
        self
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(&usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Pagination {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let total = self.pages;
        if total == 0 {
            return div().into_any_element();
        }
        let current = self.page.clamp(1, total);
        let handler = self.on_change;
        let link = |key: String, target: usize, active: bool| {
            let handler = handler.clone();
            let mut button = Button::new(ElementId::Name(SharedString::from(key)), target.to_string())
                .size(ButtonSize::Icon)
                .variant(if active { ButtonVariant::Outline } else { ButtonVariant::Ghost });
            if let Some(handler) = handler {
                button = button.on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    handler(&target, window, cx);
                });
            }
            button
        };
        let step = |key: String, path: &'static str, target: usize, disabled: bool| {
            let handler = handler.clone();
            let mut button = Button::icon_only(ElementId::Name(SharedString::from(key)), path)
                .size(ButtonSize::Icon)
                .variant(ButtonVariant::Ghost)
                .disabled(disabled);
            if let Some(handler) = handler {
                button = button.on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    handler(&target, window, cx);
                });
            }
            button
        };
        let mut content = div().flex().flex_row().items_center().gap(px(4.0));
        content = content.child(step(
            format!("{}-previous", self.id),
            "icons/lucide-chevron-left.svg",
            current.saturating_sub(1).max(1),
            current <= 1,
        ));
        for (index, item) in page_items(current, total).into_iter().enumerate() {
            match item {
                Some(page) => {
                    content = content.child(link(
                        format!("{}-page-{page}", self.id),
                        page,
                        page == current,
                    ));
                }
                None => {
                    content = content.child(
                        div()
                            .id(ElementId::Name(SharedString::from(format!(
                                "{}-more-{index}",
                                self.id
                            ))))
                            .size(px(36.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .radius(radius::MD)
                            .text_color(Theme::text_muted())
                            .child(icon("icons/lucide-more-horizontal.svg", 16.0, Theme::text_muted()))
                            .simple_tooltip(
                                SharedString::from(format!("{}-more-tip-{index}", self.id)),
                                self.more_label.clone(),
                            ),
                    );
                }
            }
        }
        content = content.child(step(
            format!("{}-next", self.id),
            "icons/lucide-chevron-right.svg",
            (current + 1).min(total),
            current >= total,
        ));
        div()
            .w_full()
            .flex()
            .justify_center()
            .child(content)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::page_items;

    #[test]
    fn shortest_run_has_no_ellipsis() {
        assert_eq!(page_items(1, 5), vec![Some(1), Some(2), Some(3), Some(4), Some(5)]);
        assert_eq!(page_items(3, 7), (1..=7).map(Some).collect::<Vec<_>>());
    }

    #[test]
    fn edges_and_middle_keep_the_first_and_last_page() {
        assert_eq!(page_items(1, 10), vec![Some(1), Some(2), Some(3), Some(4), Some(5), None, Some(10)]);
        assert_eq!(page_items(8, 10), vec![Some(1), None, Some(6), Some(7), Some(8), Some(9), Some(10)]);
        assert_eq!(page_items(5, 10), vec![Some(1), None, Some(4), Some(5), Some(6), None, Some(10)]);
    }

    #[test]
    fn empty_and_out_of_range_are_safe() {
        assert!(page_items(2, 0).is_empty());
        assert_eq!(page_items(99, 3), vec![Some(1), Some(2), Some(3)]);
    }
}
