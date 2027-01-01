//! `TabsList` + `TabsTrigger` (components/ui/tabs.tsx).
//!
//! List: `bg-muted h-9 w-fit rounded-lg p-[3px]`. Trigger: `flex-1 rounded-md border border-transparent
//! px-2 py-1 text-sm font-medium gap-1.5`; the active one is `bg-background shadow-sm` in the light
//! theme and `border-input bg-input/30 text-foreground` in the dark ones, where the others are
//! `text-muted-foreground`. The view draws the content of the selected tab itself.
//!
//! ```ignore
//! Tabs::new("settings-tabs", self.tab.clone())
//!     .tab("account", "Account")
//!     .tab("password", "Password")
//!     .on_change(cx.listener(|this, key: &SharedString, _, cx| {
//!         this.tab = key.clone();
//!         cx.notify();
//!     }))
//! ```
use crate::icon;
use crate::style::StyledExt;
use crate::theme::{alpha, radius, text, Theme};
use gpui::{div, prelude::*, px, App, ElementId, IntoElement, SharedString, Window};
use std::rc::Rc;

struct Tab {
    key: SharedString,
    label: SharedString,
    icon: Option<&'static str>,
    disabled: bool,
}

#[derive(IntoElement)]
pub struct Tabs {
    id: ElementId,
    selected: SharedString,
    tabs: Vec<Tab>,
    full_width: bool,
    settings_columns: Option<u16>,
    settings_min_height: f32,
    on_change: Option<Rc<dyn Fn(&SharedString, &mut Window, &mut App)>>,
}

impl Tabs {
    /// `selected` is the key of the active tab (`value`).
    pub fn new(id: impl Into<ElementId>, selected: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            selected: selected.into(),
            tabs: Vec::new(),
            full_width: false,
            settings_columns: None,
            settings_min_height: 36.,
            on_change: None,
        }
    }

    pub fn tab(mut self, key: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        self.tabs.push(Tab {
            key: key.into(),
            label: label.into(),
            icon: None,
            disabled: false,
        });
        self
    }

    /// A tab with a 16px icon before its label.
    pub fn tab_with_icon(
        mut self,
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        icon: &'static str,
    ) -> Self {
        self.tabs.push(Tab {
            key: key.into(),
            label: label.into(),
            icon: Some(icon),
            disabled: false,
        });
        self
    }

    /// Disables the tab added last (`disabled:opacity-50`).
    pub fn disabled(mut self) -> Self {
        if let Some(tab) = self.tabs.last_mut() {
            tab.disabled = true;
        }
        self
    }

    /// `w-full` instead of `w-fit`.
    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    /// Settings pages can wrap their tabs onto a second row at narrow widths.
    /// Keep the normal single-line style for the compact, inline tab lists.
    pub fn settings_grid(mut self, columns: u16) -> Self {
        self.settings_columns = Some(columns.max(1));
        self
    }

    /// The minimum height of one settings row, allowing translated labels to wrap.
    pub fn settings_min_height(mut self, height: f32) -> Self {
        self.settings_min_height = height;
        self
    }

    /// `onValueChange`: called with the key of the pressed tab.
    pub fn on_change(mut self, handler: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Tabs {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let dark = Theme::is_dark();
        let selected = self.selected;
        let handler = self.on_change;
        let transparent = alpha(Theme::input(), 0.0);
        let grid = self.settings_columns;
        div()
            .id(self.id)
            .map(|list| match grid {
                Some(cols) => list
                    .w_full()
                    .grid()
                    .grid_cols(cols)
                    .p(px(4.0))
                    .gap(px(4.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(Theme::border_default())
                    .bg(alpha(Theme::surface_inset(), 0.4)),
                None => list
                    .h(px(36.0))
                    .p(px(3.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .radius(radius::LG)
                    .bg(Theme::muted())
                    .map(|list| if self.full_width { list.w_full() } else { list.flex_none() }),
            })
            .children(self.tabs.into_iter().map(|tab| {
                let active = tab.key == selected;
                let ink = if grid.is_some() {
                    if active { Theme::accent_primary_text() } else { Theme::text_tertiary() }
                } else if active || !dark {
                    Theme::foreground()
                } else {
                    Theme::text_muted()
                };
                let handler = handler.clone().filter(|_| !tab.disabled && !active);
                let key = tab.key.clone();
                let selector = key.clone();
                div()
                    .id(ElementId::Name(tab.key.clone()))
                    .when(grid.is_some(), |d| d.debug_selector(move || selector.to_string()))
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .map(|trigger| match grid {
                        Some(_) => trigger
                            .min_w_0()
                            .min_h(px(self.settings_min_height))
                            .py(px(5.0))
                            .rounded(px(8.0))
                            .text_size(px(13.0))
                            .line_height(px(17.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_center()
                            .when(active, |t| t.bg(Theme::accent_subtle()))
                            .when(!tab.disabled && !active, |t| {
                                crate::focus::tabbable(t)
                                    .hover(|s| s.text_color(Theme::text_primary()).bg(Theme::interactive_hover()))
                            }),
                        None => trigger
                            .flex_1()
                            .h(px(29.0))
                            .radius(radius::MD)
                            .border_1()
                            .border_color(if active && dark { Theme::input() } else { transparent })
                            .when(active, |trigger| {
                                if dark {
                                    trigger.bg(alpha(Theme::input(), 0.3))
                                } else {
                                    trigger.bg(Theme::background())
                                }
                                .shadow_sm()
                            })
                            .text_px(text::SM)
                            .medium()
                            .whitespace_nowrap(),
                    })
                    .text_color(ink)
                    .when(tab.disabled, |trigger| trigger.opacity(0.5))
                    .when(!tab.disabled, |trigger| trigger.cursor_pointer())
                    .when_some(handler, |trigger, handler| {
                        trigger.on_click(move |_, window, cx| handler(&key, window, cx))
                    })
                    .when_some(tab.icon, |trigger, path| trigger.child(icon(path, 16.0, ink)))
                    .map(|trigger| {
                        if grid.is_some() {
                            trigger.child(div().min_w_0().child(tab.label))
                        } else {
                            trigger.child(tab.label)
                        }
                    })
            }))
    }
}
